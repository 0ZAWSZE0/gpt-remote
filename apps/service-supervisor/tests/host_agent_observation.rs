use serde_json::Value;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;

const DESCRIPTOR_NAME: &str = "supervisor-session.json";
const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
    gateway_port: u16,
    host_management_port: u16,
    host_control_file: PathBuf,
    host_launch_file: PathBuf,
}

impl RunningSupervisor {
    fn start() -> Self {
        Self::start_with(&[])
    }

    fn start_with(extra_env: &[(&str, &str)]) -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures");
        let gateway_port = free_port();
        let host_management_port = free_port();
        let host_control_file = runtime_path.join("host-agent-fixture-control.txt");
        let host_launch_file = runtime_path.join("host-agent-fixture-launch.json");
        let mut command = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"));
        command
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
                gateway_port.to_string(),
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
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env("GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE", &host_control_file)
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE", &host_launch_file)
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy");
        for (name, value) in extra_env {
            command.env(name, value);
        }
        let child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            gateway_port,
            host_management_port,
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
        thread::sleep(Duration::from_millis(25));
    }
}

async fn get_services(client: &reqwest::Client, port: u16, token: &str) -> Value {
    let response = client
        .get(format!("http://127.0.0.1:{port}/v1/services"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET /v1/services");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    response.json().await.expect("services JSON")
}

fn service<'a>(snapshot: &'a Value, id: &str) -> &'a Value {
    snapshot["services"]
        .as_array()
        .expect("services array")
        .iter()
        .find(|service| service["serviceId"] == id)
        .unwrap_or_else(|| panic!("missing service {id}"))
}

#[tokio::test]
async fn supervisor_observes_healthy_host_agent_and_nested_app_server_independently() {
    let supervisor = RunningSupervisor::start();
    let supervisor_port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    let mut ready = None;
    for _ in 0..160 {
        let snapshot = get_services(&client, supervisor_port, &token).await;
        let host = service(&snapshot, "host-agent");
        let app = service(&snapshot, "codex-app-server");
        if host["healthState"] == "healthy"
            && host["gatewayConnectivity"] == "connected"
            && app["initializationState"] == "initialized"
            && app["healthState"] == "healthy"
        {
            ready = Some(snapshot);
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    let ready = ready.expect("Host Agent and nested app-server should become observable");
    assert_eq!(ready["summary"], "healthy");
    let host = service(&ready, "host-agent");
    let app = service(&ready, "codex-app-server");
    assert_eq!(host["parentServiceId"], Value::Null);
    assert_eq!(host["instanceKind"], "managed");
    assert_eq!(app["parentServiceId"], "host-agent");
    assert_eq!(app["instanceKind"], "managed");
    assert_eq!(app["restartPolicy"]["automatic"], false);
    assert_eq!(app["failureCategory"], Value::Null);

    let launch = wait_for_json(&supervisor.host_launch_file, Duration::from_secs(5));
    assert_eq!(launch["tokenPresent"], true);
    assert_eq!(
        launch["managementPort"].as_u64().unwrap(),
        supervisor.host_management_port as u64
    );
    assert!(
        launch["gatewayUrl"]
            .as_str()
            .unwrap_or_default()
            .contains(&supervisor.gateway_port.to_string())
    );

    supervisor.set_host_mode("disconnected-healthy");
    let mut disconnected = None;
    for _ in 0..160 {
        let snapshot = get_services(&client, supervisor_port, &token).await;
        let host = service(&snapshot, "host-agent");
        if host["gatewayConnectivity"] == "disconnected" {
            disconnected = Some(snapshot);
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    let disconnected = disconnected.expect("disconnected Gateway Connectivity should be observed");
    assert_eq!(disconnected["summary"], "degraded");
    let host = service(&disconnected, "host-agent");
    assert_eq!(host["healthState"], "healthy");
    assert_eq!(host["failureCategory"], Value::Null);

    supervisor.set_host_mode("connected-failed");
    let mut failed = None;
    for _ in 0..160 {
        let snapshot = get_services(&client, supervisor_port, &token).await;
        let host = service(&snapshot, "host-agent");
        let app = service(&snapshot, "codex-app-server");
        if host["healthState"] == "healthy"
            && host["gatewayConnectivity"] == "connected"
            && app["lifecycleState"] == "failed"
        {
            failed = Some(snapshot);
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    let failed = failed.expect("nested app-server failure should be observed");
    assert_eq!(failed["summary"], "degraded");
    let host = service(&failed, "host-agent");
    let app = service(&failed, "codex-app-server");
    assert_eq!(host["healthState"], "healthy");
    assert_eq!(app["healthState"], "unhealthy");
    assert_eq!(app["failureCategory"], "app_server_start_failed");

    for path in ["/v1/health", "/v1/app-server"] {
        let response = client
            .get(format!(
                "http://127.0.0.1:{}{path}",
                supervisor.gateway_port
            ))
            .send()
            .await
            .expect("Gateway management-path probe");
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn host_agent_health_rejects_a_foreign_instance_identity() {
    let supervisor = RunningSupervisor::start_with(&[(
        "GPT_REMOTE_FIXTURE_HOST_ADVERTISED_INSTANCE_ID",
        "foreign-host-agent-instance",
    )]);
    let supervisor_port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    let mut rejected = None;
    for _ in 0..160 {
        let snapshot = get_services(&client, supervisor_port, &token).await;
        let host = service(&snapshot, "host-agent");
        if host["healthState"] == "unhealthy"
            && host["failureCategory"] == "host_agent_invalid_response"
        {
            rejected = Some(snapshot);
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }

    let rejected = rejected.expect("Host Agent health must bind to the launched instance identity");
    assert_eq!(rejected["summary"], "unhealthy");
    let host = service(&rejected, "host-agent");
    let app = service(&rejected, "codex-app-server");
    assert_eq!(host["lifecycleState"], "running");
    assert_eq!(host["gatewayConnectivity"], "unknown");
    assert_eq!(app["failureCategory"], "host_agent_invalid_response");
}
