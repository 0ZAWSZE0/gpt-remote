use futures_util::StreamExt;
use serde_json::{Value, json};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
    host_control_file: PathBuf,
    host_launch_file: PathBuf,
}

impl RunningSupervisor {
    fn start(app_server_restart_mode: &str) -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures");
        let host_management_port = free_port();
        let host_control_file = runtime_path.join("host-agent-fixture-control.txt");
        let host_launch_file = runtime_path.join("host-agent-fixture-launch.json");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_path)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT",
                fixture_dir.join("gateway-fixture.mjs"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR",
                runtime_path.join("gateway-data"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                runtime_path.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                free_port().to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM", "node")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_ENTRYPOINT",
                fixture_dir.join("host-agent-fixture.mjs"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR",
                runtime_path.join("host-agent-data"),
            )
            .env("GPT_REMOTE_OPERATIONS_CODEX_PATH", "codex")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_MANAGEMENT_PORT",
                host_management_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS", "800")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS", "300")
            .env("GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS", "300")
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env("GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE", &host_control_file)
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE", &host_launch_file)
            .env(
                "GPT_REMOTE_FIXTURE_APP_SERVER_RESTART_MODE",
                app_server_restart_mode,
            )
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            host_control_file,
            host_launch_file,
        }
    }

    fn descriptor(&self) -> Value {
        wait_for_json(&self.descriptor_path, Duration::from_secs(10))
    }

    fn port(&self) -> u16 {
        self.descriptor()["port"].as_u64().expect("Supervisor port") as u16
    }

    fn token(&self) -> String {
        self.descriptor()["token"]
            .as_str()
            .expect("Supervisor token")
            .to_string()
    }

    fn set_host_mode(&self, mode: &str) {
        fs::write(&self.host_control_file, mode).expect("write Host Agent fixture mode");
    }
}

impl Drop for RunningSupervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind free loopback port");
    listener.local_addr().expect("free port address").port()
}

fn wait_for_json(path: &Path, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str(&contents)
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

async fn get_services(client: &reqwest::Client, port: u16, token: &str) -> Value {
    client
        .get(format!("http://127.0.0.1:{port}/v1/services"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET services")
        .json()
        .await
        .expect("service snapshot JSON")
}

fn service<'a>(snapshot: &'a Value, id: &str) -> &'a Value {
    snapshot["services"]
        .as_array()
        .expect("services array")
        .iter()
        .find(|service| service["serviceId"] == id)
        .unwrap_or_else(|| panic!("missing service {id}"))
}

async fn wait_ready(client: &reqwest::Client, port: u16, token: &str) -> Value {
    let mut stable_ready_polls = 0;
    for _ in 0..240 {
        let snapshot = get_services(client, port, token).await;
        let host = service(&snapshot, "host-agent");
        let app = service(&snapshot, "codex-app-server");
        if host["healthState"] == "healthy"
            && host["gatewayConnectivity"] == "connected"
            && app["healthState"] == "healthy"
        {
            stable_ready_polls += 1;
            if stable_ready_polls >= 4 {
                // Startup reconciliation publishes healthy evidence just before it
                // releases the Host Agent operation gate. Let that boot task settle
                // so the first explicit operation is not mistaken for a conflict.
                sleep(Duration::from_millis(250)).await;
                return snapshot;
            }
        } else {
            stable_ready_polls = 0;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("Host Agent and app-server did not become ready");
}

async fn submit_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    service_id: &str,
    client_operation_id: &str,
    action: &str,
    confirmation: Option<&str>,
) -> (reqwest::StatusCode, Value) {
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/services/{service_id}/operations"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": client_operation_id,
            "action": action,
            "confirmation": confirmation,
        }))
        .send()
        .await
        .expect("POST Service Operation");
    let status = response.status();
    let body = response.json().await.expect("operation JSON");
    (status, body)
}

async fn wait_for_terminal_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    for _ in 0..320 {
        let operation = client
            .get(format!(
                "http://127.0.0.1:{port}/v1/operations/{operation_id}"
            ))
            .bearer_auth(token)
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .expect("GET operation")
            .json::<Value>()
            .await
            .expect("operation JSON");
        if matches!(
            operation["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            return operation;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("operation did not become terminal");
}

async fn wait_for_service(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    id: &str,
    predicate: impl Fn(&Value) -> bool,
) -> Value {
    for _ in 0..240 {
        let snapshot = get_services(client, port, token).await;
        let observed = service(&snapshot, id).clone();
        if predicate(&observed) {
            return observed;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("service {id} did not reach the expected state");
}

async fn replay_audit_entry(
    supervisor: &RunningSupervisor,
    client_operation_id: &str,
    service_id: &str,
) -> Value {
    let mut request = format!("ws://127.0.0.1:{}/v1/events?after=0", supervisor.port())
        .into_client_request()
        .expect("websocket request");
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {}", supervisor.token()).parse().unwrap(),
    );
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (mut websocket, _) = tokio_tungstenite::connect_async(request)
        .await
        .expect("connect event stream");
    let mut last_sequence = 0;
    let mut terminal_operation_sequence = 0;
    let mut service_event_sequence = 0;
    for _ in 0..1000 {
        let message = tokio::time::timeout(Duration::from_secs(2), websocket.next())
            .await
            .expect("timed out waiting for event")
            .expect("event stream closed")
            .expect("event message");
        let tokio_tungstenite::tungstenite::Message::Text(text) = message else {
            continue;
        };
        let envelope: Value = serde_json::from_str(text.as_ref()).expect("event JSON");
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        if envelope["type"] == "snapshot" {
            last_sequence = sequence;
            continue;
        }
        assert!(sequence > last_sequence, "event sequences must be ordered");
        last_sequence = sequence;
        if envelope["type"] == "operation"
            && envelope["payload"]["clientOperationId"] == client_operation_id
            && matches!(
                envelope["payload"]["status"].as_str(),
                Some("succeeded" | "failed" | "stop-timed-out")
            )
        {
            terminal_operation_sequence = sequence;
        }
        if envelope["type"] == "service.event" && envelope["payload"]["serviceId"] == service_id {
            service_event_sequence = sequence;
        }
        if envelope["type"] == "audit.entry"
            && envelope["payload"]["clientOperationId"] == client_operation_id
        {
            assert!(sequence > terminal_operation_sequence);
            assert!(service_event_sequence > 0);
            assert!(service_event_sequence < sequence);
            return envelope["payload"].clone();
        }
    }
    panic!("audit entry for {client_operation_id} was not replayed");
}

#[tokio::test]
async fn host_agent_supports_stop_start_and_restart_with_new_managed_instances() {
    let supervisor = RunningSupervisor::start("success");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let ready = wait_ready(&client, supervisor.port(), &supervisor.token()).await;
    let first_instance = service(&ready, "host-agent")["instanceId"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, stop) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-stop-001",
        "stop",
        Some("host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");
    let stopped = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        stop["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(stopped["status"], "succeeded", "{stopped}");
    let observation = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        |service| service["lifecycleState"] == "stopped",
    )
    .await;
    assert_eq!(observation["desiredState"], "stopped");

    let (status, start) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-start-001",
        "start",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{start}");
    let started = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        start["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(started["status"], "succeeded", "{started}");
    let second = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        |service| {
            service["healthState"] == "healthy" && service["instanceId"] != first_instance.as_str()
        },
    )
    .await;
    let second_instance = second["instanceId"].as_str().unwrap().to_string();

    let (status, restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-restart-001",
        "restart",
        Some("host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{restart}");
    let restarted = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        restart["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(restarted["status"], "succeeded", "{restarted}");
    let third = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        |service| {
            service["healthState"] == "healthy" && service["instanceId"] != second_instance.as_str()
        },
    )
    .await;
    assert_eq!(third["desiredState"], "running");
}

#[tokio::test]
async fn host_agent_stop_timeout_requires_confirmed_force_stop() {
    let supervisor = RunningSupervisor::start("success");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let _ = wait_ready(&client, supervisor.port(), &supervisor.token()).await;
    let launch = wait_for_json(&supervisor.host_launch_file, Duration::from_secs(5));
    let host_pid = launch["pid"].as_u64().unwrap() as u32;
    supervisor.set_host_mode("ignore-shutdown");

    let (status, stop) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-stop-timeout-001",
        "stop",
        Some("host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");
    let timed_out = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        stop["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(timed_out["status"], "stop-timed-out", "{timed_out}");
    assert!(process_exists(host_pid));

    let (status, restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-restart-after-timeout",
        "restart",
        Some("host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{restart}");
    assert_eq!(restart["error"]["code"], "force_stop_required");

    let (status, force) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-force-stop-001",
        "force-stop",
        Some("force-stop:host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{force}");
    let forced = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        force["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(forced["status"], "succeeded", "{forced}");
    wait_for_process_exit(host_pid).await;
    let audit = replay_audit_entry(&supervisor, "host-agent-force-stop-001", "host-agent").await;
    assert_eq!(audit["serviceId"], "host-agent");
    assert_eq!(audit["action"], "force-stop");
    assert_eq!(audit["outcome"], "succeeded");
}

#[tokio::test]
async fn app_server_restart_is_confirmed_serialized_and_audited() {
    let supervisor = RunningSupervisor::start("success");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let before = wait_ready(&client, supervisor.port(), &supervisor.token()).await;
    let old_instance = service(&before, "codex-app-server")["instanceId"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, missing_confirmation) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-restart-missing-confirmation",
        "restart",
        None,
    )
    .await;
    assert_eq!(
        status,
        reqwest::StatusCode::BAD_REQUEST,
        "{missing_confirmation}"
    );
    assert_eq!(
        missing_confirmation["error"]["code"],
        "confirmation_required"
    );

    for (action, confirmation) in [("start", None), ("stop", None), ("force-stop", None)] {
        let (status, direct) = submit_operation(
            &client,
            supervisor.port(),
            &supervisor.token(),
            "codex-app-server",
            &format!("app-server-direct-{action}"),
            action,
            confirmation,
        )
        .await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{direct}");
        assert_eq!(direct["error"]["code"], "operation_not_supported");
        assert!(
            direct["error"]["remediation"]
                .as_str()
                .unwrap_or_default()
                .contains("Host Agent")
        );
    }

    let (status, restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-restart-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{restart}");
    let (status, duplicate) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-restart-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["id"], restart["id"]);
    let (status, conflict) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-restart-conflict",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "operation_in_progress");

    let completed = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        restart["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "succeeded", "{completed}");
    let after = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        |service| {
            service["healthState"] == "healthy" && service["instanceId"] != old_instance.as_str()
        },
    )
    .await;
    assert_eq!(after["desiredState"], "running");
    let audit = replay_audit_entry(&supervisor, "app-server-restart-001", "codex-app-server").await;
    assert_eq!(audit["serviceId"], "codex-app-server");
    assert_eq!(audit["action"], "restart");
    assert_eq!(audit["outcome"], "succeeded");

    let pid_response = client
        .post(format!(
            "http://127.0.0.1:{}/v1/services/codex-app-server/operations",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": "app-server-pid-control",
            "action": "restart",
            "confirmation": "codex-app-server",
            "pid": 4242
        }))
        .send()
        .await
        .expect("POST PID-shaped request");
    assert_eq!(pid_response.status(), reqwest::StatusCode::BAD_REQUEST);
    let pid_error: Value = pid_response.json().await.expect("PID rejection JSON");
    assert_eq!(pid_error["error"]["code"], "invalid_operation");
}

#[tokio::test]
async fn app_server_restart_timeout_keeps_the_old_generation_and_offers_host_agent_recovery() {
    let supervisor = RunningSupervisor::start("timeout");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let before = wait_ready(&client, supervisor.port(), &supervisor.token()).await;
    let old_instance = service(&before, "codex-app-server")["instanceId"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-timeout-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{restart}");
    let completed = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        restart["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "stop-timed-out", "{completed}");
    let app = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        |service| service["lifecycleState"] == "stop-timed-out",
    )
    .await;
    assert_eq!(app["instanceId"], old_instance);
    let audit = replay_audit_entry(&supervisor, "app-server-timeout-001", "codex-app-server").await;
    assert_eq!(audit["outcome"], "failed");

    let (status, host_restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "host-agent",
        "host-agent-recovery-restart-001",
        "restart",
        Some("host-agent"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{host_restart}");
    let recovered = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        host_restart["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(recovered["status"], "succeeded", "{recovered}");
}

#[tokio::test]
async fn app_server_restart_failure_is_visible_and_audited() {
    let supervisor = RunningSupervisor::start("failure");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let _ = wait_ready(&client, supervisor.port(), &supervisor.token()).await;

    let (status, restart) = submit_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        "app-server-failure-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{restart}");
    let completed = wait_for_terminal_operation(
        &client,
        supervisor.port(),
        &supervisor.token(),
        restart["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "failed", "{completed}");
    let app = wait_for_service(
        &client,
        supervisor.port(),
        &supervisor.token(),
        "codex-app-server",
        |service| service["lifecycleState"] == "failed",
    )
    .await;
    assert_eq!(app["healthState"], "unhealthy");
    assert_eq!(app["failureCategory"], "app_server_start_failed");
    let host = service(
        &get_services(&client, supervisor.port(), &supervisor.token()).await,
        "host-agent",
    )
    .clone();
    assert_eq!(host["healthState"], "healthy");
    let audit = replay_audit_entry(&supervisor, "app-server-failure-001", "codex-app-server").await;
    assert_eq!(audit["outcome"], "failed");
}

#[cfg(windows)]
fn process_exists(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        false
    } else {
        unsafe { CloseHandle(process) };
        true
    }
}

#[cfg(not(windows))]
fn process_exists(_pid: u32) -> bool {
    false
}

async fn wait_for_process_exit(pid: u32) {
    for _ in 0..120 {
        if !process_exists(pid) {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("process {pid} remained alive");
}
