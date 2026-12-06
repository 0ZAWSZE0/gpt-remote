use futures_util::StreamExt;
use serde_json::{Value, json};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
    gateway_data_dir: PathBuf,
    control_file: PathBuf,
    gateway_port: u16,
    entrypoint: PathBuf,
    options: SupervisorOptions,
}

#[derive(Clone, Copy)]
struct SupervisorOptions {
    fixture_mode: &'static str,
    health_timeout_ms: u64,
    health_stale_ms: u64,
    start_timeout_ms: u64,
    stop_timeout_ms: u64,
    mutation_delay_ms: u64,
}

impl Default for SupervisorOptions {
    fn default() -> Self {
        Self {
            fixture_mode: "healthy",
            health_timeout_ms: 100,
            health_stale_ms: 2_000,
            start_timeout_ms: 600,
            stop_timeout_ms: 300,
            mutation_delay_ms: 0,
        }
    }
}

impl RunningSupervisor {
    fn start() -> Self {
        Self::start_with(SupervisorOptions::default())
    }

    fn start_with(options: SupervisorOptions) -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let gateway_data_dir = runtime_path.join("gateway-data");
        let control_file = runtime_path.join("gateway-fixture-control.txt");
        let gateway_port = free_port();
        let entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_path)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", &entrypoint)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR", &gateway_data_dir)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                runtime_path.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS",
                options.health_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS",
                options.health_stale_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS",
                options.start_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS",
                options.stop_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_MUTATION_DELAY_MS",
                options.mutation_delay_ms.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_MODE", options.fixture_mode)
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &control_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            gateway_data_dir,
            control_file,
            gateway_port,
            entrypoint,
            options,
        }
    }

    fn set_fixture_mode(&self, mode: &str) {
        fs::write(&self.control_file, mode).expect("write fixture control mode");
    }

    fn port(&self) -> u16 {
        self.wait_for_descriptor()["port"]
            .as_u64()
            .expect("Supervisor port") as u16
    }

    fn token(&self) -> String {
        self.wait_for_descriptor()["token"]
            .as_str()
            .expect("Supervisor token")
            .to_string()
    }

    fn wait_for_descriptor(&self) -> Value {
        wait_for_descriptor(&self.descriptor_path, Duration::from_secs(10))
    }

    fn restart_preserving_state(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.descriptor_path);
        let runtime_path = self._runtime.path();
        self.child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", runtime_path)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", &self.entrypoint)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR",
                &self.gateway_data_dir,
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                runtime_path.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                self.gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS",
                self.options.health_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS",
                self.options.health_stale_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS",
                self.options.start_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS",
                self.options.stop_timeout_ms.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_MUTATION_DELAY_MS",
                self.options.mutation_delay_ms.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_MODE", self.options.fixture_mode)
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &self.control_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("restart supervisor");
        self.wait_for_descriptor();
    }
}

impl Drop for RunningSupervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.descriptor_path);
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind free port");
    listener.local_addr().expect("free port address").port()
}

fn wait_for_descriptor(path: &Path, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[tokio::test]
async fn stop_uses_fixed_shutdown_command_and_idempotent_retry_returns_same_operation() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;
    let launch = read_launch(&supervisor.gateway_data_dir);
    let gateway_pid = launch["pid"].as_u64().expect("fixture pid") as u32;

    let mut websocket = connect_events(port, &token, Some(0)).await;
    let snapshot = next_json(&mut websocket).await;
    let mut last_sequence = snapshot["sequence"].as_u64().expect("snapshot sequence");

    let (status, first) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "stop-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{first}");
    assert_eq!(first["status"], "running");
    assert_eq!(first["serviceId"], "gateway");

    let (status, duplicate) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "stop-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["id"], first["id"]);
    assert_eq!(duplicate["clientOperationId"], "stop-001");

    let (status, mismatch) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "stop-001",
        "restart",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{mismatch}");
    assert_eq!(mismatch["error"]["code"], "invalid_operation");

    let completed =
        wait_for_terminal_operation(&client, port, &token, first["id"].as_str().unwrap()).await;
    assert_eq!(completed["status"], "succeeded", "{completed}");
    wait_for_process_exit(gateway_pid).await;

    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "stopped");
    assert_eq!(observation["desiredState"], "stopped");
    assert_eq!(observation["instanceKind"], Value::Null);

    let marker: Value = serde_json::from_slice(
        &fs::read(
            supervisor
                .gateway_data_dir
                .join("gateway-fixture-shutdown.json"),
        )
        .expect("fixture shutdown marker"),
    )
    .expect("shutdown marker JSON");
    assert_eq!(marker["command"], "shutdown");
    assert_eq!(marker["accepted"], true);

    let mut operation_events = 0;
    let mut saw_stop_observation = false;
    for _ in 0..120 {
        let envelope = next_json(&mut websocket).await;
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        assert!(sequence > last_sequence, "sequences must be ordered");
        last_sequence = sequence;
        if envelope["type"] == "operation" {
            operation_events += 1;
        }
        if envelope["type"] == "service.observation"
            && envelope["payload"]["lifecycleState"] == "stopped"
        {
            saw_stop_observation = true;
        }
        if operation_events >= 2 && saw_stop_observation {
            break;
        }
    }
    assert!(
        operation_events >= 2,
        "operation progress and result must stream"
    );
    assert!(saw_stop_observation, "stopped observation must stream");
}

#[tokio::test]
async fn interrupted_service_operation_is_failed_after_restart_and_same_client_id_never_reexecutes()
{
    let mut supervisor = RunningSupervisor::start_with(SupervisorOptions {
        stop_timeout_ms: 5_000,
        ..SupervisorOptions::default()
    });
    let client = reqwest::Client::new();
    let port = supervisor.port();
    let token = supervisor.token();
    wait_for_gateway_health(&client, port, &token, "healthy").await;
    supervisor.set_fixture_mode("ignore-shutdown");

    let (status, operation) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "interrupted-stop-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{operation}");
    assert_eq!(operation["status"], "running");
    let shutdown_marker = supervisor
        .gateway_data_dir
        .join("gateway-fixture-shutdown.json");
    for _ in 0..120 {
        if shutdown_marker.is_file() {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert!(
        shutdown_marker.is_file(),
        "the operation must reach the process mutation boundary before restart"
    );

    supervisor.restart_preserving_state();
    let restarted_port = supervisor.port();
    let restarted_token = supervisor.token();
    let persisted = client
        .get(format!(
            "http://127.0.0.1:{restarted_port}/v1/operations/{}",
            operation["id"].as_str().unwrap()
        ))
        .bearer_auth(&restarted_token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET interrupted operation")
        .json::<Value>()
        .await
        .expect("interrupted operation JSON");
    assert_eq!(persisted["status"], "failed");
    assert_eq!(persisted["id"], operation["id"]);
    assert!(
        persisted["message"]
            .as_str()
            .is_some_and(|message| message.contains("Supervisor restarted"))
    );

    let (duplicate_status, duplicate) = submit_operation(
        &client,
        restarted_port,
        &restarted_token,
        "gateway",
        "interrupted-stop-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(duplicate_status, reqwest::StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["id"], operation["id"]);
    assert_eq!(duplicate["status"], "failed");
}

#[tokio::test]
async fn cancel_accepts_only_pre_mutation_operations_and_distinguishes_terminal_too_late_and_unknown()
 {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        stop_timeout_ms: 5_000,
        mutation_delay_ms: 500,
        fixture_mode: "ignore-shutdown",
        ..SupervisorOptions::default()
    });
    let client = reqwest::Client::new();
    let port = supervisor.port();
    let token = supervisor.token();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let (status, cancellable) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "cancel-before-mutation-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{cancellable}");
    let (status, cancelled) =
        cancel_operation(&client, port, &token, cancellable["id"].as_str().unwrap()).await;
    assert_eq!(status, reqwest::StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    sleep(Duration::from_millis(700)).await;
    assert_eq!(
        get_gateway(&client, port, &token).await["lifecycleState"],
        "running"
    );

    let (status, terminal) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "cancel-terminal-001",
        "inspect",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{terminal}");
    let (status, terminal_rejection) =
        cancel_operation(&client, port, &token, terminal["id"].as_str().unwrap()).await;
    assert_eq!(
        status,
        reqwest::StatusCode::CONFLICT,
        "{terminal_rejection}"
    );
    assert_eq!(terminal_rejection["error"]["code"], "operation_terminal");

    let shutdown_marker = supervisor
        .gateway_data_dir
        .join("gateway-fixture-shutdown.json");
    let _ = fs::remove_file(&shutdown_marker);
    let (status, too_late) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "cancel-too-late-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{too_late}");
    for _ in 0..160 {
        if shutdown_marker.is_file() {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert!(
        shutdown_marker.is_file(),
        "test must reach the irreversible boundary"
    );
    let (status, late_rejection) =
        cancel_operation(&client, port, &token, too_late["id"].as_str().unwrap()).await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{late_rejection}");
    assert_eq!(late_rejection["error"]["code"], "operation_too_late");

    let (status, unknown_rejection) =
        cancel_operation(&client, port, &token, "operation-does-not-exist").await;
    assert_eq!(
        status,
        reqwest::StatusCode::NOT_FOUND,
        "{unknown_rejection}"
    );
    assert_eq!(unknown_rejection["error"]["code"], "operation_not_found");
}

#[tokio::test]
async fn start_and_restart_succeed_only_after_a_new_healthy_instance_is_observed() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let (status, stop) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "restart-test-stop-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");
    wait_for_terminal_operation(&client, port, &token, stop["id"].as_str().unwrap()).await;

    let (status, start) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "restart-test-start-001",
        "start",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{start}");
    assert_eq!(start["status"], "running");
    let started =
        wait_for_terminal_operation(&client, port, &token, start["id"].as_str().unwrap()).await;
    assert_eq!(started["status"], "succeeded", "{started}");
    let after_start = get_gateway(&client, port, &token).await;
    assert_eq!(after_start["lifecycleState"], "running");
    assert_eq!(after_start["healthState"], "healthy");
    let first_instance = after_start["instanceId"].as_str().unwrap().to_string();

    let (status, restart) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "restart-test-restart-001",
        "restart",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{restart}");
    assert_eq!(restart["status"], "running");
    let restarted =
        wait_for_terminal_operation(&client, port, &token, restart["id"].as_str().unwrap()).await;
    assert_eq!(restarted["status"], "succeeded", "{restarted}");
    let after_restart = get_gateway(&client, port, &token).await;
    assert_eq!(after_restart["lifecycleState"], "running");
    assert_eq!(after_restart["healthState"], "healthy");
    assert_ne!(
        after_restart["instanceId"].as_str().unwrap(),
        first_instance
    );
}

#[tokio::test]
async fn conflicting_operation_stop_timeout_and_force_stop_are_distinct_and_audited() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        fixture_mode: "ignore-shutdown",
        stop_timeout_ms: 250,
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;
    let gateway_pid = read_launch(&supervisor.gateway_data_dir)["pid"]
        .as_u64()
        .expect("fixture pid") as u32;

    let (status, stop) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "stop-timeout-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");

    let (status, inspect) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "inspect-during-stop-001",
        "inspect",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{inspect}");
    assert_eq!(inspect["status"], "succeeded");
    let during_stop = get_gateway(&client, port, &token).await;
    assert_eq!(during_stop["currentOperationId"], stop["id"]);

    let (status, conflict) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "restart-conflict-001",
        "restart",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "operation_in_progress");

    let stopped =
        wait_for_terminal_operation(&client, port, &token, stop["id"].as_str().unwrap()).await;
    assert_eq!(stopped["status"], "stop-timed-out", "{stopped}");
    assert!(
        process_exists(gateway_pid),
        "normal stop must not kill after timeout"
    );
    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "stop-timed-out");
    assert_eq!(observation["desiredState"], "stopped");

    let (status, force_first) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "restart-after-timeout-001",
        "restart",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{force_first}");
    assert_eq!(force_first["error"]["code"], "force_stop_required");

    let (status, missing_confirmation) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "force-missing-confirmation-001",
        "force-stop",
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

    let (status, force) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "force-001",
        "force-stop",
        Some("force-stop:gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{force}");
    let forced =
        wait_for_terminal_operation(&client, port, &token, force["id"].as_str().unwrap()).await;
    assert_eq!(forced["status"], "succeeded", "{forced}");
    wait_for_process_exit(gateway_pid).await;
    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "stopped");
    assert_eq!(observation["desiredState"], "stopped");

    let audit = replay_audit_entry(port, &token, "force-001").await;
    assert_eq!(audit["severity"], "high");
    assert_eq!(audit["operationId"], force["id"]);
    assert_eq!(audit["action"], "force-stop");
    assert_eq!(audit["outcome"], "succeeded");
    assert!(audit["sequence"].as_u64().unwrap_or(0) > 0);
}

#[tokio::test]
async fn force_stop_terminates_the_managed_gateway_job_and_descendant_tree() {
    let supervisor = RunningSupervisor::start_with(SupervisorOptions {
        fixture_mode: "tree",
        ..SupervisorOptions::default()
    });
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;
    let launch = read_launch(&supervisor.gateway_data_dir);
    let gateway_pid = launch["pid"].as_u64().expect("fixture pid") as u32;
    let descendant_pid = launch["grandchildPid"]
        .as_u64()
        .expect("fixture descendant pid") as u32;
    assert!(process_exists(gateway_pid));
    assert!(process_exists(descendant_pid));

    let (status, force) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "force-tree-001",
        "force-stop",
        Some("force-stop:gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{force}");
    let forced =
        wait_for_terminal_operation(&client, port, &token, force["id"].as_str().unwrap()).await;
    assert_eq!(forced["status"], "succeeded", "{forced}");
    wait_for_process_exit(gateway_pid).await;
    wait_for_process_exit(descendant_pid).await;
}

#[tokio::test]
async fn failed_start_timeout_leaves_the_process_running_without_claiming_success() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;

    let (status, stop) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "stop-for-start-timeout-001",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");
    wait_for_terminal_operation(&client, port, &token, stop["id"].as_str().unwrap()).await;

    supervisor.set_fixture_mode("invalid-identity");
    let (status, start) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "start-timeout-001",
        "start",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{start}");

    let failed =
        wait_for_terminal_operation(&client, port, &token, start["id"].as_str().unwrap()).await;
    assert_eq!(failed["status"], "failed", "{failed}");
    // Terminal persistence is visible before the failed start future releases
    // the service mutation gate.
    sleep(Duration::from_millis(100)).await;
    assert!(
        failed["message"]
            .as_str()
            .unwrap_or_default()
            .contains("60-second health window")
            || failed["message"]
                .as_str()
                .unwrap_or_default()
                .contains("health window"),
        "failed operation must explain the health timeout: {failed}"
    );
    let observation = get_gateway(&client, port, &token).await;
    assert_eq!(observation["lifecycleState"], "running");
    assert_eq!(observation["healthState"], "unhealthy");
    assert_eq!(observation["desiredState"], "stopped");
    assert_eq!(observation["instanceKind"], "managed");

    let launch = read_launch(&supervisor.gateway_data_dir);
    let gateway_pid = launch["pid"].as_u64().expect("fixture pid") as u32;
    assert!(
        process_exists(gateway_pid),
        "health timeout must not kill the process"
    );

    let (status, force) = submit_operation(
        &client,
        port,
        &token,
        "gateway",
        "force-cleanup-001",
        "force-stop",
        Some("force-stop:gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{force}");
    wait_for_terminal_operation(&client, port, &token, force["id"].as_str().unwrap()).await;
}

#[tokio::test]
async fn control_routes_remain_failure_closed_and_require_exact_confirmation() {
    let supervisor = RunningSupervisor::start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway_health(&client, port, &token, "healthy").await;
    let url = format!("http://127.0.0.1:{port}/v1/services/gateway/operations");
    let body = json!({
        "clientOperationId": "auth-check-001",
        "action": "stop",
        "confirmation": "gateway"
    });

    let missing = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .expect("missing auth");
    assert_eq!(missing.status(), reqwest::StatusCode::UNAUTHORIZED);

    let wrong = client
        .post(&url)
        .bearer_auth("wrong-token")
        .header(PROTOCOL_HEADER, "1")
        .json(&body)
        .send()
        .await
        .expect("wrong token");
    assert_eq!(wrong.status(), reqwest::StatusCode::UNAUTHORIZED);

    let origin = client
        .post(&url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .header("origin", "https://example.com")
        .json(&body)
        .send()
        .await
        .expect("origin");
    assert_eq!(origin.status(), reqwest::StatusCode::FORBIDDEN);

    let protocol = client
        .post(&url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "2")
        .json(&body)
        .send()
        .await
        .expect("protocol");
    assert_eq!(protocol.status(), reqwest::StatusCode::UPGRADE_REQUIRED);

    let unconfirmed = client
        .post(&url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": "unconfirmed-001",
            "action": "stop",
            "confirmation": null
        }))
        .send()
        .await
        .expect("unconfirmed");
    assert_eq!(unconfirmed.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        unconfirmed.json::<Value>().await.expect("error")["error"]["code"],
        "confirmation_required"
    );

    let malformed = client
        .post(&url)
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .header("content-type", "application/json")
        .body("{")
        .send()
        .await
        .expect("malformed body");
    assert_eq!(malformed.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        malformed.json::<Value>().await.expect("malformed error")["error"]["code"],
        "invalid_operation"
    );
}

async fn submit_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    service: &str,
    client_operation_id: &str,
    action: &str,
    confirmation: Option<&str>,
) -> (reqwest::StatusCode, Value) {
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/services/{service}/operations"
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
        .expect("submit operation");
    let status = response.status();
    let body = response.json().await.expect("operation response JSON");
    (status, body)
}

async fn cancel_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> (reqwest::StatusCode, Value) {
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/operations/{operation_id}/cancel"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({}))
        .send()
        .await
        .expect("cancel operation");
    let status = response.status();
    let body = response.json().await.expect("cancel response JSON");
    (status, body)
}

async fn wait_for_terminal_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    for _ in 0..120 {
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
    panic!("operation {operation_id} did not reach a terminal state");
}

async fn get_gateway(client: &reqwest::Client, port: u16, token: &str) -> Value {
    client
        .get(format!("http://127.0.0.1:{port}/v1/services/gateway"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET Gateway")
        .json::<Value>()
        .await
        .expect("Gateway observation JSON")
}

async fn wait_for_gateway_health(client: &reqwest::Client, port: u16, token: &str, expected: &str) {
    for _ in 0..160 {
        let observation = get_gateway(client, port, token).await;
        if observation["healthState"] == expected {
            // The health transition is published before the bootstrap start
            // future releases the mutation gate.
            sleep(Duration::from_millis(75)).await;
            return;
        }
        sleep(Duration::from_millis(40)).await;
    }
    panic!("Gateway did not reach health state {expected}");
}

fn read_launch(data_dir: &Path) -> Value {
    serde_json::from_slice(
        &fs::read(data_dir.join("gateway-fixture-launch.json")).expect("fixture launch metadata"),
    )
    .expect("launch metadata JSON")
}

async fn connect_events(
    port: u16,
    token: &str,
    after: Option<u64>,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let query = after
        .map(|cursor| format!("?after={cursor}"))
        .unwrap_or_default();
    let mut request = format!("ws://127.0.0.1:{port}/v1/events{query}")
        .into_client_request()
        .expect("websocket request");
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().unwrap());
    let (websocket, response) = connect_async(request)
        .await
        .expect("connect events websocket");
    assert_eq!(response.status(), 101);
    websocket
}

async fn next_json(
    websocket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(2), websocket.next())
            .await
            .expect("timed out waiting for websocket event")
            .expect("websocket closed")
            .expect("websocket message");
        match message {
            Message::Text(text) => return serde_json::from_str(text.as_ref()).expect("event JSON"),
            Message::Ping(_) | Message::Pong(_) => {}
            other => panic!("unexpected websocket message: {other:?}"),
        }
    }
}

async fn replay_audit_entry(port: u16, token: &str, client_operation_id: &str) -> Value {
    let mut websocket = connect_events(port, token, Some(0)).await;
    assert_eq!(next_json(&mut websocket).await["type"], "snapshot");
    for _ in 0..200 {
        let envelope = next_json(&mut websocket).await;
        if envelope["type"] == "audit.entry"
            && envelope["payload"]["clientOperationId"] == client_operation_id
        {
            assert_eq!(envelope["sequence"], envelope["payload"]["sequence"]);
            return envelope["payload"].clone();
        }
    }
    panic!("audit entry for {client_operation_id} was not replayed");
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
