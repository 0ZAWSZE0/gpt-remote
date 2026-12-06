use serde_json::{Value, json};
use service_supervisor::control::{ControlClient, control_pipe_name_for_runtime};
use service_supervisor::supervisor_recovery::{
    ControlFuture, ControlPortError, ControlPortErrorKind, RecoveryAction, RecoveryCoordinator,
    RecoveryOutcome, SupervisorControlPort,
};
use service_supervisor::task_scheduler::{TaskSchedulerPort, TaskSnapshot};
use std::fs;
use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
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

    fn spawn_external_gateway_with_stdin(&self) -> Child {
        Command::new("node")
            .arg(self.gateway_fixture())
            .env("GPT_REMOTE_PORT", self.gateway_port.to_string())
            .env("GPT_REMOTE_HOST", "127.0.0.1")
            .env("GPT_REMOTE_DATA_DIR", &self.gateway_data_dir)
            .env("GPT_REMOTE_FIXTURE_MODE", "healthy")
            .env("GPT_REMOTE_FIXTURE_LAUNCH_LOG", &self.launch_log)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn external Gateway fixture with stdin")
    }
}

struct PipeControl {
    pipe_name: String,
}

impl SupervisorControlPort for PipeControl {
    fn status(&self) -> ControlFuture<'_> {
        let pipe_name = self.pipe_name.clone();
        Box::pin(async move {
            let client = ControlClient::new(pipe_name).map_err(map_pipe_error)?;
            client.status().await.map_err(map_pipe_error)
        })
    }

    fn restart(&self, instance_id: &str) -> ControlFuture<'_> {
        let pipe_name = self.pipe_name.clone();
        let instance_id = instance_id.to_string();
        Box::pin(async move {
            let client = ControlClient::new(pipe_name).map_err(map_pipe_error)?;
            client.restart(&instance_id).await.map_err(map_pipe_error)
        })
    }

    fn shutdown(&self, instance_id: &str) -> ControlFuture<'_> {
        let pipe_name = self.pipe_name.clone();
        let instance_id = instance_id.to_string();
        Box::pin(async move {
            let client = ControlClient::new(pipe_name).map_err(map_pipe_error)?;
            client.shutdown(&instance_id).await.map_err(map_pipe_error)
        })
    }
}

fn map_pipe_error(error: anyhow::Error) -> ControlPortError {
    let text = format!("{error:#}");
    ControlPortError::new(
        if text.to_ascii_lowercase().contains("timeout")
            || text.to_ascii_lowercase().contains("timed out")
        {
            ControlPortErrorKind::Timeout
        } else {
            ControlPortErrorKind::Unavailable
        },
        text,
    )
}

struct SpawnTaskScheduler {
    environment: Arc<TestEnvironment>,
    spawned: Mutex<Option<RunningSupervisor>>,
    runs: AtomicUsize,
}

impl SpawnTaskScheduler {
    fn new(environment: Arc<TestEnvironment>) -> Self {
        Self {
            environment,
            spawned: Mutex::new(None),
            runs: AtomicUsize::new(0),
        }
    }
}

impl TaskSchedulerPort for SpawnTaskScheduler {
    fn register_or_update(&self) -> anyhow::Result<TaskSnapshot> {
        Ok(enabled_task_snapshot())
    }

    fn remove(&self) -> anyhow::Result<()> {
        Ok(())
    }

    fn run(&self) -> anyhow::Result<()> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let supervisor = self.environment.start();
        *self.spawned.lock().unwrap() = Some(supervisor);
        Ok(())
    }

    fn query(&self) -> anyhow::Result<Option<TaskSnapshot>> {
        Ok(Some(enabled_task_snapshot()))
    }

    fn set_logon_trigger_enabled(&self, _enabled: bool) -> anyhow::Result<TaskSnapshot> {
        Ok(enabled_task_snapshot())
    }
}

fn enabled_task_snapshot() -> TaskSnapshot {
    TaskSnapshot {
        task_path: "\\GPT Remote Operations\\test\\Service Supervisor".to_string(),
        user_id: "Owner".to_string(),
        logon_type: 3,
        run_level: 0,
        enabled: true,
        hidden: true,
        start_when_available: true,
        multiple_instances: 2,
        disallow_start_if_on_batteries: false,
        stop_if_going_on_batteries: false,
        execution_time_limit: "PT0S".to_string(),
        restart_count: 3,
        restart_interval: "PT1M".to_string(),
        trigger_type: 9,
        trigger_delay: "PT10S".to_string(),
        trigger_enabled: true,
        action_path: "test-supervisor.exe".to_string(),
        action_arguments: String::new(),
        action_working_directory: "C:\\test".to_string(),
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

    let stopped = stop_gateway(&client, port, &token).await;
    assert_eq!(stopped["status"], "succeeded", "{stopped}");
    let observation = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["lifecycleState"] == "stopped" && gateway["desiredState"] == "stopped",
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(observation["instanceKind"], Value::Null);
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

#[tokio::test]
async fn controlled_restart_uses_pipe_with_unresponsive_api_and_restores_children() {
    let environment = Arc::new(TestEnvironment::new("healthy"));
    let mut first = environment.start();
    let first_port = first.port();
    let first_token = first.token();
    let client = reqwest::Client::new();
    wait_for_gateway(
        &client,
        first_port,
        &first_token,
        |gateway| gateway["lifecycleState"] == "running" && gateway["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;
    wait_for_host(
        &client,
        first_port,
        &first_token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;

    let old_descriptor = first.wait_for_descriptor();
    let old_instance_id = old_descriptor["instanceId"]
        .as_str()
        .expect("old instance")
        .to_string();
    let old_gateway_pid = read_launch_log(&environment.launch_log)[0]["pid"]
        .as_u64()
        .expect("old gateway pid") as u32;
    let old_host_pid = read_launch_log(&environment.host_launch_log)[0]["pid"]
        .as_u64()
        .expect("old host pid") as u32;

    // Make the HTTP descriptor intentionally unusable. Recovery must use the fixed pipe,
    // not infer process identity or reach back through the API.
    let mut tampered = old_descriptor.clone();
    tampered["port"] = json!(1);
    fs::write(
        &environment.descriptor_path,
        serde_json::to_vec(&tampered).expect("serialize tampered descriptor"),
    )
    .expect("tamper descriptor port");

    let pipe_name =
        control_pipe_name_for_runtime(&environment.runtime_dir).expect("test control pipe name");
    let control = PipeControl {
        pipe_name: pipe_name.clone(),
    };
    let status = tokio::time::timeout(Duration::from_secs(3), control.status())
        .await
        .expect("control status timeout")
        .expect("control status");
    assert_eq!(status.instance_id, old_instance_id);

    let scheduler = SpawnTaskScheduler::new(environment.clone());
    let outcome = RecoveryCoordinator::new(&scheduler, &control, &environment.descriptor_path)
        .with_timeouts(Duration::from_secs(12), Duration::from_secs(8))
        .with_poll_interval(Duration::from_millis(20))
        .run(RecoveryAction::Restart)
        .await
        .expect("controlled restart through fixed pipe");

    let RecoveryOutcome::Restarted {
        previous_instance_id,
        instance_id,
    } = outcome
    else {
        panic!("expected a restarted outcome");
    };
    assert_eq!(previous_instance_id, old_instance_id);
    assert_ne!(instance_id, old_instance_id);
    assert_eq!(scheduler.runs.load(Ordering::SeqCst), 1);

    let (fresh_port, fresh_token, fresh_descriptor) = {
        let spawned = scheduler.spawned.lock().unwrap();
        let fresh = spawned
            .as_ref()
            .expect("replacement supervisor")
            .wait_for_descriptor();
        (
            fresh["port"].as_u64().unwrap() as u16,
            fresh["token"].as_str().unwrap().to_string(),
            fresh,
        )
    };
    assert_eq!(fresh_descriptor["instanceId"], instance_id);
    wait_for_gateway(
        &client,
        fresh_port,
        &fresh_token,
        |gateway| gateway["lifecycleState"] == "running" && gateway["healthState"] == "healthy",
        Duration::from_secs(8),
    )
    .await;
    wait_for_host(
        &client,
        fresh_port,
        &fresh_token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(8),
    )
    .await;
    wait_for_process_exit(old_gateway_pid).await;
    wait_for_process_exit(old_host_pid).await;
    assert!(read_launch_log(&environment.launch_log).len() >= 2);
    assert!(read_launch_log(&environment.host_launch_log).len() >= 2);

    // Keep the first supervisor alive until its child exit checks complete. Dropping it
    // after the replacement has been observed cannot stop the replacement process.
    first.stop();
}

async fn shutdown_supervisor_gracefully(supervisor: &mut RunningSupervisor, runtime_dir: &Path) {
    let descriptor = supervisor.wait_for_descriptor();
    let instance_id = descriptor["instanceId"]
        .as_str()
        .expect("Supervisor instance ID");
    let pipe_name = control_pipe_name_for_runtime(runtime_dir).expect("Supervisor control pipe");
    let control = PipeControl { pipe_name };
    control
        .shutdown(instance_id)
        .await
        .expect("graceful Supervisor shutdown");
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if supervisor
            .child
            .try_wait()
            .expect("Supervisor wait")
            .is_some()
        {
            return;
        }
        if Instant::now() >= deadline {
            panic!("Supervisor did not exit gracefully after control shutdown");
        }
        sleep(Duration::from_millis(25)).await;
    }
}

async fn submit_gateway_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    client_operation_id: &str,
    action: &str,
    confirmation: Option<&str>,
) -> (reqwest::StatusCode, Value) {
    let mut body = json!({
        "clientOperationId": client_operation_id,
        "action": action,
    });
    if let Some(confirmation) = confirmation {
        body["confirmation"] = json!(confirmation);
    }
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/services/gateway/operations"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&body)
        .send()
        .await
        .expect("submit Gateway operation");
    let status = response.status();
    let body = response
        .json::<Value>()
        .await
        .expect("Gateway operation JSON");
    (status, body)
}

async fn submit_gateway_operation_when_available(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    client_operation_id: &str,
    action: &str,
    confirmation: Option<&str>,
) -> (reqwest::StatusCode, Value) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (status, body) = submit_gateway_operation(
            client,
            port,
            token,
            client_operation_id,
            action,
            confirmation,
        )
        .await;
        if status != reqwest::StatusCode::CONFLICT
            || body["error"]["code"] != "operation_in_progress"
            || Instant::now() >= deadline
        {
            return (status, body);
        }
        sleep(Duration::from_millis(25)).await;
    }
}

async fn wait_for_fixture_health(port: u16) {
    let client = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("fixture client");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(response) = client
            .get(format!("http://127.0.0.1:{port}/api/health"))
            .send()
            .await
            && response.status().is_success()
        {
            let value = response.json::<Value>().await.expect("fixture health JSON");
            if value["service"] == "gpt-remote-gateway" {
                return;
            }
        }
        if Instant::now() >= deadline {
            panic!("external Gateway fixture did not expose its health endpoint");
        }
        sleep(Duration::from_millis(30)).await;
    }
}

#[cfg(windows)]
#[tokio::test]
async fn release_process_acceptance_emits_machine_readable_evidence() {
    let environment = TestEnvironment::new("ignore-shutdown");
    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    let initial = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
                && gateway["instanceKind"] == "managed"
        },
        Duration::from_secs(8),
    )
    .await;
    assert_eq!(initial["desiredState"], "running");
    let initial_launch =
        wait_for_launch_count(&environment.launch_log, 1, Duration::from_secs(5)).await;
    let initial_pid = initial_launch[0]["pid"]
        .as_u64()
        .expect("initial Gateway PID") as u32;

    let (status, stop) = submit_gateway_operation_when_available(
        &client,
        port,
        &token,
        "acceptance-timeout-stop",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop}");
    let timed_out = wait_for_terminal_operation(
        &client,
        port,
        &token,
        stop["id"].as_str().expect("stop operation ID"),
    )
    .await;
    assert_eq!(timed_out["status"], "stop-timed-out", "{timed_out}");
    let timeout_observation = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["lifecycleState"] == "stop-timed-out" && gateway["desiredState"] == "stopped"
        },
        Duration::from_secs(5),
    )
    .await;
    assert!(process_exists(initial_pid), "timeout must not force-stop");

    let (status, force) = submit_gateway_operation_when_available(
        &client,
        port,
        &token,
        "acceptance-timeout-force-stop",
        "force-stop",
        Some("force-stop:gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{force}");
    let forced = wait_for_terminal_operation(
        &client,
        port,
        &token,
        force["id"].as_str().expect("force operation ID"),
    )
    .await;
    assert_eq!(forced["status"], "succeeded", "{forced}");
    wait_for_process_exit(initial_pid).await;
    let forced_observation = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["lifecycleState"] == "stopped" && gateway["desiredState"] == "stopped",
        Duration::from_secs(5),
    )
    .await;

    fs::write(&environment.control_file, "healthy").expect("restore healthy fixture mode");
    let (status, start) = submit_gateway_operation_when_available(
        &client,
        port,
        &token,
        "acceptance-auto-recovery-start",
        "start",
        None,
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{start}");
    let started = wait_for_terminal_operation(
        &client,
        port,
        &token,
        start["id"].as_str().expect("start operation ID"),
    )
    .await;
    assert_eq!(started["status"], "succeeded", "{started}");
    let before_crash = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
                && gateway["instanceKind"] == "managed"
        },
        Duration::from_secs(8),
    )
    .await;
    let before_crash_instance = before_crash["instanceId"]
        .as_str()
        .expect("pre-crash instance ID")
        .to_string();
    let launches_before_crash = read_launch_log(&environment.launch_log).len();
    let before_crash_pid = read_launch_log(&environment.launch_log)
        .last()
        .and_then(|launch| launch["pid"].as_u64())
        .expect("pre-crash Gateway PID") as u32;
    fs::write(&environment.control_file, "exit-once").expect("arm one-shot crash mode");

    let recovered = wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| {
            gateway["lifecycleState"] == "running"
                && gateway["healthState"] == "healthy"
                && gateway["instanceKind"] == "managed"
                && gateway["instanceId"].as_str() != Some(before_crash_instance.as_str())
        },
        Duration::from_secs(10),
    )
    .await;
    wait_for_process_exit(before_crash_pid).await;
    let launches_after_recovery = wait_for_launch_count(
        &environment.launch_log,
        launches_before_crash + 1,
        Duration::from_secs(6),
    )
    .await;
    let recovered_pid = launches_after_recovery
        .last()
        .and_then(|launch| launch["pid"].as_u64())
        .expect("recovered Gateway PID") as u32;
    assert_ne!(recovered_pid, before_crash_pid);

    fs::write(&environment.control_file, "healthy").expect("restore healthy fixture mode");
    sleep(Duration::from_millis(80)).await;
    let (status, stop_managed) = submit_gateway_operation_when_available(
        &client,
        port,
        &token,
        "acceptance-unmanaged-prep-stop",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{stop_managed}");
    let managed_stopped = wait_for_terminal_operation(
        &client,
        port,
        &token,
        stop_managed["id"]
            .as_str()
            .expect("managed stop operation ID"),
    )
    .await;
    assert_eq!(managed_stopped["status"], "succeeded", "{managed_stopped}");
    wait_for_process_exit(recovered_pid).await;

    let mut external = environment.spawn_external_gateway_with_stdin();
    wait_for_fixture_health(environment.gateway_port).await;
    shutdown_supervisor_gracefully(&mut supervisor, &environment.runtime_dir).await;
    supervisor = environment.start();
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
        Duration::from_secs(8),
    )
    .await;
    let (rejected_status, rejected) = submit_gateway_operation(
        &client,
        port,
        &token,
        "acceptance-unmanaged-reject",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(
        rejected_status,
        reqwest::StatusCode::BAD_REQUEST,
        "{rejected}"
    );
    assert_eq!(rejected["error"]["code"], "unmanaged_instance_present");
    external
        .stdin
        .as_mut()
        .expect("external fixture stdin")
        .write_all(b"{\"type\":\"shutdown\"}\n")
        .expect("request external fixture shutdown");
    external.stdin.take();
    let external_status = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(status) = external.try_wait().expect("external fixture wait") {
                return status;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("external fixture graceful shutdown timeout");
    assert!(
        external_status.success(),
        "external fixture exit: {external_status}"
    );

    let commit = String::from_utf8_lossy(
        &Command::new("git")
            .args(["-C", env!("CARGO_MANIFEST_DIR"), "rev-parse", "HEAD"])
            .output()
            .expect("resolve source commit")
            .stdout,
    )
    .trim()
    .to_string();
    let evidence = json!({
        "schemaVersion": 1,
        "phase": "process-fixture",
        "commit": commit,
        "platform": "windows",
        "supervisorVersion": env!("CARGO_PKG_VERSION"),
        "scenarios": {
            "timeout": {
                "passed": true,
                "operationStatus": timed_out["status"],
                "processStillRunning": true,
                "processId": initial_pid,
                "lifecycleState": timeout_observation["lifecycleState"],
                "desiredState": timeout_observation["desiredState"],
            },
            "forceStop": {
                "passed": true,
                "operationStatus": forced["status"],
                "processId": initial_pid,
                "processStopped": true,
                "lifecycleState": forced_observation["lifecycleState"],
                "desiredState": forced_observation["desiredState"],
            },
            "autoRecovery": {
                "passed": true,
                "previousProcessId": before_crash_pid,
                "recoveredProcessId": recovered_pid,
                "previousInstanceId": before_crash_instance,
                "recoveredInstanceId": recovered["instanceId"],
                "launchCountBefore": launches_before_crash,
                "launchCountAfter": launches_after_recovery.len(),
                "lifecycleState": recovered["lifecycleState"],
                "healthState": recovered["healthState"],
                "instanceKind": recovered["instanceKind"],
            },
            "unmanagedDetection": {
                "passed": true,
                "instanceKind": unmanaged["instanceKind"],
                "lifecycleState": unmanaged["lifecycleState"],
                "healthState": unmanaged["healthState"],
                "controlStatus": rejected_status.as_u16(),
                "controlErrorCode": rejected["error"]["code"],
                "externalProcessStoppedGracefully": true,
            },
        },
    });
    let evidence_path = std::env::var_os("GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!(
                "gpt-remote-process-evidence-{}.json",
                std::process::id()
            ))
        });
    if let Some(parent) = evidence_path.parent() {
        fs::create_dir_all(parent).expect("create process evidence directory");
    }
    fs::write(
        &evidence_path,
        serde_json::to_vec_pretty(&evidence).expect("serialize process evidence"),
    )
    .expect("write process evidence");
    eprintln!("PROCESS_EVIDENCE={}", evidence_path.display());

    shutdown_supervisor_gracefully(&mut supervisor, &environment.runtime_dir).await;
}

#[tokio::test]
async fn shutdown_pipe_stops_managed_stack_gracefully_and_preserves_desired_state() {
    let environment = TestEnvironment::new("healthy");
    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["lifecycleState"] == "running" && gateway["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;
    wait_for_host(
        &client,
        port,
        &token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;

    let gateway_pid = read_launch_log(&environment.launch_log)[0]["pid"]
        .as_u64()
        .expect("gateway pid") as u32;
    let host_pid = read_launch_log(&environment.host_launch_log)[0]["pid"]
        .as_u64()
        .expect("host pid") as u32;

    shutdown_supervisor_gracefully(&mut supervisor, &environment.runtime_dir).await;

    wait_for_process_exit(gateway_pid).await;
    wait_for_process_exit(host_pid).await;

    let shutdown_record = environment
        .gateway_data_dir
        .join("gateway-fixture-shutdown.json");
    assert!(
        shutdown_record.exists(),
        "Gateway should receive graceful shutdown command before supervisor exits"
    );

    let store = service_supervisor::persistence::StateStore::open(
        &environment.data_dir.join("supervisor.sqlite"),
    )
    .expect("reopen SQLite state store");
    assert_eq!(
        store
            .desired(service_supervisor::operations_contract::ServiceId::Gateway)
            .expect("gateway desired state"),
        service_supervisor::operations_contract::DesiredState::Running
    );
    assert_eq!(
        store
            .desired(service_supervisor::operations_contract::ServiceId::HostAgent)
            .expect("host_agent desired state"),
        service_supervisor::operations_contract::DesiredState::Running
    );
    drop(store);

    let mut reopened = environment.start();
    let reopened_port = reopened.port();
    let reopened_token = reopened.token();
    wait_for_gateway(
        &client,
        reopened_port,
        &reopened_token,
        |gateway| gateway["lifecycleState"] == "running" && gateway["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;
    wait_for_host(
        &client,
        reopened_port,
        &reopened_token,
        |host| host["lifecycleState"] == "running" && host["healthState"] == "healthy",
        Duration::from_secs(6),
    )
    .await;

    shutdown_supervisor_gracefully(&mut reopened, &environment.runtime_dir).await;
}

#[tokio::test]
async fn shutdown_pipe_leaves_unmanaged_instances_untouched() {
    let environment = TestEnvironment::new("healthy");
    let mut external = environment.spawn_external_gateway();
    wait_for_launch_count(&environment.launch_log, 1, Duration::from_secs(5)).await;

    let mut supervisor = environment.start();
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_for_gateway(
        &client,
        port,
        &token,
        |gateway| gateway["instanceKind"] == "unmanaged" && gateway["lifecycleState"] == "running",
        Duration::from_secs(6),
    )
    .await;

    shutdown_supervisor_gracefully(&mut supervisor, &environment.runtime_dir).await;

    assert!(
        external
            .try_wait()
            .expect("check external gateway process")
            .is_none(),
        "Unmanaged Gateway instance must not be terminated on supervisor shutdown"
    );
    let _ = external.kill();
    let _ = external.wait();
}
