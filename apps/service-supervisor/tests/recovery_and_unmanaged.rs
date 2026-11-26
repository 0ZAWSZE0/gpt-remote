use serde_json::{Value, json};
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

struct TestEnvironment {
    _root: TempDir,
    descriptor_path: PathBuf,
    data_dir: PathBuf,
    gateway_data_dir: PathBuf,
    control_file: PathBuf,
    launch_log: PathBuf,
    gateway_port: u16,
    host_management_port: u16,
    fixture_mode: &'static str,
    runtime_dir: PathBuf,
    host_control_file: PathBuf,
    host_launch_file: PathBuf,
    host_launch_log: PathBuf,
}

struct RunningSupervisor {
    child: Child,
    descriptor_path: PathBuf,
}

impl TestEnvironment {
    fn new(fixture_mode: &'static str) -> Self {
        let root = tempfile::tempdir().expect("test root");
        let path = root.path().to_path_buf();
        Self {
            runtime_dir: path.join("run"),
            descriptor_path: path.join("run").join(DESCRIPTOR_NAME),
            data_dir: path.join("operations-data"),
            gateway_data_dir: path.join("gateway-data"),
            control_file: path.join("gateway-control.txt"),
            launch_log: path.join("gateway-launch.log"),
            gateway_port: free_port(),
            host_management_port: free_port(),
            fixture_mode,
            host_control_file: path.join("host-control.txt"),
            host_launch_file: path.join("host-launch.json"),
            host_launch_log: path.join("host-launch.log"),
            _root: root,
        }
    }

    fn gateway_fixture(&self) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs")
    }

    fn host_fixture(&self) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("host-agent-fixture.mjs")
    }

    fn start(&self) -> RunningSupervisor {
        self.start_with_extra_env(&[])
    }

    fn start_with_extra_env(&self, extra: &[(&str, &str)]) -> RunningSupervisor {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"));
        command
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &self.runtime_dir)
            .env("GPT_REMOTE_OPERATIONS_DATA_DIR", &self.data_dir)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT",
                self.gateway_fixture(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR",
                &self.gateway_data_dir,
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST",
                self.runtime_dir.join("web-dist"),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PORT",
                self.gateway_port.to_string(),
            )
            .env("GPT_REMOTE_OPERATIONS_NODE", "node")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM", "node")
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_ENTRYPOINT",
                self.host_fixture(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_MANAGEMENT_PORT",
                self.host_management_port.to_string(),
            )
            .env(
                "GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR",
                self.runtime_dir.join("host-data"),
            )
            .env("GPT_REMOTE_OPERATIONS_CODEX_PATH", "codex")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "125")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "1500")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "1000")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_OPERATIONS_RECOVERY_DELAYS_MS", "30,40,50")
            .env("GPT_REMOTE_OPERATIONS_RECOVERY_WINDOW_MS", "5000")
            .env("GPT_REMOTE_OPERATIONS_RECOVERY_HEALTHY_RESET_MS", "5000")
            .env("GPT_REMOTE_FIXTURE_MODE", self.fixture_mode)
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &self.control_file)
            .env("GPT_REMOTE_FIXTURE_LAUNCH_LOG", &self.launch_log)
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env(
                "GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE",
                &self.host_control_file,
            )
            .env(
                "GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE",
                &self.host_launch_file,
            )
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_LOG", &self.host_launch_log)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        for (name, value) in extra {
            command.env(name, value);
        }
        let child = command.spawn().expect("spawn Service Supervisor");
        RunningSupervisor {
            child,
            descriptor_path: self.descriptor_path.clone(),
        }
    }

    fn set_host_mode(&self, mode: &str) {
        fs::write(&self.host_control_file, mode).expect("write Host Agent fixture control mode");
    }

    fn spawn_external_host_agent(&self) -> Child {
        Command::new("node")
            .arg(self.host_fixture())
            .env(
                "GPT_REMOTE_MANAGEMENT_PORT",
                self.host_management_port.to_string(),
            )
            .env("GPT_REMOTE_MANAGEMENT_TOKEN", "external-host-token")
            .env("GPT_REMOTE_INSTANCE_ID", "external-host-instance")
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_LOG", &self.host_launch_log)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn external Host Agent fixture")
    }

    fn spawn_external_gateway(&self) -> Child {
        Command::new("node")
            .arg(self.gateway_fixture())
            .env("GPT_REMOTE_PORT", self.gateway_port.to_string())
            .env("GPT_REMOTE_HOST", "127.0.0.1")
            .env("GPT_REMOTE_DATA_DIR", &self.gateway_data_dir)
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy")
            .env("GPT_REMOTE_FIXTURE_LAUNCH_LOG", &self.launch_log)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn external Gateway fixture")
    }
}
impl RunningSupervisor {
    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.descriptor_path);
    }

    fn wait_for_descriptor(&self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(contents) = fs::read_to_string(&self.descriptor_path)
                && let Ok(value) = serde_json::from_str::<Value>(&contents)
            {
                return value;
            }
            if Instant::now() >= deadline {
                panic!("Supervisor descriptor was not published");
            }
            thread::sleep(Duration::from_millis(20));
        }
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
}

impl Drop for RunningSupervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn free_port() -> u16 {
    let listener = StdTcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind free port");
    listener.local_addr().expect("free port address").port()
}

fn read_launch_log(path: &Path) -> Vec<Value> {
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    contents
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect()
}

async fn wait_for_launch_count(path: &Path, expected: usize, timeout: Duration) -> Vec<Value> {
    let deadline = Instant::now() + timeout;
    loop {
        let launches = read_launch_log(path);
        if launches.len() >= expected {
            return launches;
        }
        if Instant::now() >= deadline {
            panic!(
                "expected at least {expected} gateway launches, got {}",
                launches.len()
            );
        }
        sleep(Duration::from_millis(25)).await;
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
        .json::<Value>()
        .await
        .expect("services JSON")
}

fn service<'a>(snapshot: &'a Value, id: &str) -> &'a Value {
    snapshot["services"]
        .as_array()
        .expect("services array")
        .iter()
        .find(|service| service["serviceId"] == id)
        .expect("service in snapshot")
}

async fn wait_for_gateway(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    predicate: impl Fn(&Value) -> bool,
    timeout: Duration,
) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        let snapshot = get_services(client, port, token).await;
        let gateway = service(&snapshot, "gateway").clone();
        if predicate(&gateway) {
            return gateway;
        }
        if Instant::now() >= deadline {
            panic!("Gateway did not reach expected state: {gateway}");
        }
        sleep(Duration::from_millis(30)).await;
    }
}

async fn wait_for_host(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    predicate: impl Fn(&Value) -> bool,
    timeout: Duration,
) -> Value {
    let deadline = Instant::now() + timeout;
    loop {
        let snapshot = get_services(client, port, token).await;
        let host = service(&snapshot, "host-agent").clone();
        if predicate(&host) {
            return host;
        }
        if Instant::now() >= deadline {
            panic!("Host Agent did not reach expected state: {host}");
        }
        sleep(Duration::from_millis(30)).await;
    }
}

async fn stop_gateway(client: &reqwest::Client, port: u16, token: &str) -> Value {
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/services/gateway/operations"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": "owner-stop-recovery-test",
            "action": "stop",
            "confirmation": "gateway",
        }))
        .send()
        .await
        .expect("submit stop operation");
    assert_eq!(response.status(), reqwest::StatusCode::ACCEPTED);
    let operation = response.json::<Value>().await.expect("stop operation JSON");
    wait_for_terminal_operation(client, port, token, operation["id"].as_str().unwrap()).await
}

async fn wait_for_terminal_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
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
        if Instant::now() >= deadline {
            panic!("operation did not become terminal: {operation}");
        }
        sleep(Duration::from_millis(30)).await;
    }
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
    for _ in 0..200 {
        if !process_exists(pid) {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("process {pid} remained alive");
}
#[tokio::test]
async fn supervisor_restart_restores_persisted_running_desired_state() {
    let environment = TestEnvironment::new("healthy");
    let mut first = environment.start();
    let port = first.port();
    let token = first.token();
    let client = reqwest::Client::new();
    let first_observation = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
                && gateway["instanceKind"] == "managed"
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(first_observation["desiredState"], "running");
    let first_launches =
        wait_for_launch_count(&environment.launch_log, 1, Duration::from_secs(5)).await;
    let first_pid = first_launches[0]["pid"].as_u64().unwrap() as u32;
    wait_for_launch_count(&environment.host_launch_log, 1, Duration::from_secs(5)).await;

    first.stop();
    wait_for_process_exit(first_pid).await;

    let mut second = environment.start();
    let second_port = second.port();
    let second_token = second.token();
    let restored = wait_for_gateway(
        &client,
        second_port,
        &second_token,
        |gateway| {
            gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
                && gateway["instanceKind"] == "managed"
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(restored["desiredState"], "running");
    let launches = wait_for_launch_count(&environment.launch_log, 2, Duration::from_secs(5)).await;
    assert_eq!(launches.len(), 2);
    wait_for_launch_count(&environment.host_launch_log, 2, Duration::from_secs(5)).await;
    second.stop();
}

#[tokio::test]
async fn owner_stop_is_persisted_and_never_auto_restarts_after_supervisor_restart() {
    let environment = TestEnvironment::new("healthy");
    let mut first = environment.start();
    let port = first.port();
    let token = first.token();
    let client = reqwest::Client::new();
    wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["lifecycleState"] == "running" && gateway["healthState"] == "healthy",
        Duration::from_secs(5),
    )
    .await;
    let launches = wait_for_launch_count(&environment.launch_log, 1, Duration::from_secs(5)).await;
    let pid = launches[0]["pid"].as_u64().unwrap() as u32;
    // The bootstrap health transition is published just before its mutation guard is released.
    sleep(Duration::from_millis(100)).await;

    let stopped = stop_gateway(&client, port, &token).await;
    assert_eq!(stopped["status"], "succeeded", "{stopped}");
    let stopped_observation = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["lifecycleState"] == "stopped" && gateway["desiredState"] == "stopped",
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(stopped_observation["instanceKind"], Value::Null);

    first.stop();
    wait_for_process_exit(pid).await;

    let mut second = environment.start();
    let second_port = second.port();
    let second_token = second.token();
    let after_restart = wait_for_gateway(
        &client,
        second_port,
        &second_token,
        |gateway| gateway["lifecycleState"] == "stopped" && gateway["desiredState"] == "stopped",
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(after_restart["instanceKind"], Value::Null);
    sleep(Duration::from_millis(250)).await;
    assert_eq!(read_launch_log(&environment.launch_log).len(), 1);
    second.stop();
}

#[tokio::test]
async fn external_gateway_is_unmanaged_never_adopted_or_duplicated() {
    let environment = TestEnvironment::new("healthy");
    let mut external = environment.spawn_external_gateway();
    let launches = wait_for_launch_count(&environment.launch_log, 1, Duration::from_secs(5)).await;
    let external_pid = launches[0]["pid"].as_u64().unwrap() as u32;
    assert!(process_exists(external_pid));

    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    let unmanaged = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["instanceKind"] == "unmanaged"
                && gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(unmanaged["desiredState"], "running");
    assert_eq!(read_launch_log(&environment.launch_log).len(), 1);
    assert!(process_exists(external_pid));

    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/services/gateway/operations"
        ))
        .bearer_auth(&token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": "reject-unmanaged-stop",
            "action": "stop",
            "confirmation": "gateway",
        }))
        .send()
        .await
        .expect("reject unmanaged control");
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "unmanaged_instance_present"
    );
    assert!(process_exists(external_pid));

    supervisor.stop();
    let _ = external.kill();
    let _ = external.wait();
}

#[tokio::test]
async fn bounded_recovery_stops_after_three_attempts_without_duplicate_instances() {
    let environment = TestEnvironment::new("exit");
    let mut supervisor = environment.start();
    let launches = wait_for_launch_count(&environment.launch_log, 4, Duration::from_secs(8)).await;
    assert_eq!(launches.len(), 4);
    sleep(Duration::from_millis(300)).await;
    assert_eq!(read_launch_log(&environment.launch_log).len(), 4);

    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    let gateway = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["desiredState"] == "running"
                && gateway["lifecycleState"] == "failed"
                && gateway["instanceKind"] == Value::Null
        },
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(gateway["desiredState"], "running");
    supervisor.stop();
}

#[tokio::test]
async fn host_agent_recovers_after_an_unexpected_exit_but_nested_app_server_does_not_restart() {
    let environment = TestEnvironment::new("healthy");
    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_host(
        &client,
        port,
        &token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;
    let first_launches =
        wait_for_launch_count(&environment.host_launch_log, 1, Duration::from_secs(5)).await;
    let first_pid = first_launches[0]["pid"].as_u64().unwrap() as u32;
    environment.set_host_mode("exit-once");

    wait_for_process_exit(first_pid).await;
    let recovered = wait_for_host(
        &client,
        port,
        &token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;
    assert_eq!(recovered["instanceKind"], "managed");
    assert!(
        wait_for_launch_count(&environment.host_launch_log, 2, Duration::from_secs(5))
            .await
            .len()
            >= 2
    );
    let snapshot = get_services(&client, port, &token).await;
    let app_server = service(&snapshot, "codex-app-server");
    assert_eq!(app_server["restartPolicy"]["automatic"], false);
    supervisor.stop();
}

#[tokio::test]
async fn external_host_agent_is_unmanaged_and_never_duplicated() {
    let environment = TestEnvironment::new("healthy");
    let mut external = environment.spawn_external_host_agent();
    wait_for_launch_count(&environment.host_launch_log, 1, Duration::from_secs(5)).await;

    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    let unmanaged = wait_for_host(
        &client,
        port,
        &token,
        |host| host["instanceKind"] == "unmanaged" && host["lifecycleState"] == "running",
        Duration::from_secs(6),
    )
    .await;
    assert_eq!(unmanaged["healthState"], "unknown");
    sleep(Duration::from_millis(150)).await;
    assert_eq!(read_launch_log(&environment.host_launch_log).len(), 1);
    supervisor.stop();
    let _ = external.kill();
    let _ = external.wait();
}
