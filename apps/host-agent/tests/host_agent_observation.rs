#![cfg(windows)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::StatusCode;
use serde_json::Value;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::sleep;

const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningAgent {
    child: Child,
    _data: TempDir,
    port: u16,
    token: String,
}

impl RunningAgent {
    fn start(codex_path: PathBuf, extra_env: &[(&str, String)]) -> Self {
        let data = tempfile::tempdir().expect("Host Agent data directory");
        let port = free_port();
        let token = "test-management-token-abcdefghijklmnopqrstuvwxyz0123456789".to_string();
        let gateway_port = free_port();
        let mut command = Command::new(env!("CARGO_BIN_EXE_gpt-remote-host-agent"));
        command
            .env("GPT_REMOTE_AGENT_DATA_DIR", data.path())
            .env(
                "GPT_REMOTE_GATEWAY_URL",
                format!("ws://127.0.0.1:{gateway_port}/ws/host"),
            )
            .env("GPT_REMOTE_CODEX_PATH", codex_path)
            .env("GPT_REMOTE_INSTANCE_ID", "host-agent-test-instance")
            .env("GPT_REMOTE_MANAGEMENT_PORT", port.to_string())
            .env("GPT_REMOTE_MANAGEMENT_TOKEN", &token)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (name, value) in extra_env {
            command.env(name, value);
        }
        let child = command.spawn().expect("spawn Host Agent");
        Self {
            child,
            _data: data,
            port,
            token,
        }
    }

    async fn wait_for_health(&mut self, client: &reqwest::Client) -> Value {
        for _ in 0..120 {
            if let Some(status) = self.child.try_wait().expect("inspect Host Agent") {
                panic!("Host Agent exited before management health became available: {status}");
            }
            let response = health_request(client, self.port, &self.token).await;
            if response.status() == StatusCode::OK {
                assert_eq!(response.headers()["cache-control"], "no-store");
                return response.json().await.expect("Host Agent health JSON");
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("Host Agent management health did not become available");
    }
}

impl Drop for RunningAgent {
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

fn codex_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("codex-fixture.cmd")
}

async fn health_request(client: &reqwest::Client, port: u16, token: &str) -> reqwest::Response {
    client
        .get(format!("http://127.0.0.1:{port}/v1/health"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET Host Agent health")
}

async fn app_server_logs_request(
    client: &reqwest::Client,
    port: u16,
    token: &str,
) -> reqwest::Response {
    client
        .get(format!(
            "http://127.0.0.1:{port}/v1/app-server/logs?after=0&limit=200"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET nested app-server log relay")
}

async fn app_server_request(client: &reqwest::Client, port: u16, token: &str) -> reqwest::Response {
    client
        .get(format!("http://127.0.0.1:{port}/v1/app-server"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET nested app-server observation")
}

async fn wait_for_initialized(client: &reqwest::Client, port: u16, token: &str) -> Value {
    for _ in 0..120 {
        let response = app_server_request(client, port, token).await;
        if response.status() == StatusCode::OK {
            let observation: Value = response.json().await.expect("app-server observation JSON");
            if observation["initializationState"] == "initialized" {
                return observation;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("nested app-server did not become initialized");
}

#[tokio::test]
async fn authenticated_management_reports_independent_connectivity_and_app_server_initialization() {
    let client = reqwest::Client::new();
    let mut agent = RunningAgent::start(codex_fixture(), &[]);
    let health = agent.wait_for_health(&client).await;
    assert_eq!(health["service"], "gpt-remote-host-agent");
    assert_eq!(health["instanceId"], "host-agent-test-instance");

    let app_server = wait_for_initialized(&client, agent.port, &agent.token).await;
    assert_eq!(app_server["lifecycleState"], "running");
    assert_eq!(app_server["healthState"], "healthy");
    assert_eq!(app_server["userAgent"], "codex-fixture/1.0.0");
    assert_eq!(app_server["serverCapabilities"]["threadEvents"], true);
    assert!(app_server["instanceId"].as_str().unwrap_or("").len() >= 32);
    assert!(
        agent
            .child
            .try_wait()
            .expect("inspect Host Agent")
            .is_none()
    );

    let mut connectivity = health["gatewayConnectivity"].clone();
    for _ in 0..120 {
        if connectivity == "disconnected" {
            break;
        }
        let response = health_request(&client, agent.port, &agent.token).await;
        if response.status() == StatusCode::OK {
            connectivity = response
                .json::<Value>()
                .await
                .expect("Host Agent health JSON")["gatewayConnectivity"]
                .clone();
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(connectivity, "disconnected");

    let unauthorized = client
        .get(format!("http://127.0.0.1:{}/v1/health", agent.port))
        .bearer_auth("wrong-token")
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("unauthorized health request");
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

    let browser = client
        .get(format!("http://127.0.0.1:{}/v1/health", agent.port))
        .bearer_auth(&agent.token)
        .header(PROTOCOL_HEADER, "1")
        .header("origin", "https://example.com")
        .send()
        .await
        .expect("browser Origin request");
    assert_eq!(browser.status(), StatusCode::FORBIDDEN);

    let incompatible = client
        .get(format!("http://127.0.0.1:{}/v1/app-server", agent.port))
        .bearer_auth(&agent.token)
        .header(PROTOCOL_HEADER, "2")
        .send()
        .await
        .expect("incompatible protocol request");
    assert_eq!(incompatible.status(), StatusCode::UPGRADE_REQUIRED);
}

#[tokio::test]
async fn missing_codex_is_reported_without_stopping_host_agent_management() {
    let client = reqwest::Client::new();
    let missing = std::env::temp_dir().join("gpt-remote-missing-codex.exe");
    let mut agent = RunningAgent::start(missing, &[]);
    let health = agent.wait_for_health(&client).await;
    assert_eq!(health["service"], "gpt-remote-host-agent");

    let mut failed = None;
    for _ in 0..120 {
        let response = app_server_request(&client, agent.port, &agent.token).await;
        if response.status() == StatusCode::OK {
            let observation: Value = response.json().await.expect("app-server JSON");
            if observation["initializationState"] == "failed" {
                failed = Some(observation);
                break;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    let failed = failed.expect("missing Codex CLI should be reported");
    assert_eq!(failed["lifecycleState"], "failed");
    assert_eq!(failed["healthState"], "unhealthy");
    assert_eq!(failed["failureCategory"], "codex_cli_missing");
    assert!(
        agent
            .child
            .try_wait()
            .expect("inspect Host Agent")
            .is_none()
    );

    let health = health_request(&client, agent.port, &agent.token).await;
    assert_eq!(health.status(), StatusCode::OK);
}

#[tokio::test]
async fn app_server_stderr_is_relayed_through_the_authenticated_management_endpoint() {
    let client = reqwest::Client::new();
    let mut agent = RunningAgent::start(codex_fixture(), &[]);
    let _ = agent.wait_for_health(&client).await;
    let _ = wait_for_initialized(&client, agent.port, &agent.token).await;

    let mut page = None;
    for _ in 0..120 {
        let response = app_server_logs_request(&client, agent.port, &agent.token).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value = response.json().await.expect("relay JSON");
        if body["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            page = Some(body);
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    let page = page.expect("app-server stderr relay should contain fixture output");
    let decoded = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["bytesBase64"].as_str())
        .flat_map(|value| STANDARD.decode(value.as_bytes()).expect("relay base64"))
        .collect::<Vec<_>>();
    let decoded = String::from_utf8_lossy(&decoded);
    assert!(page["highWaterSequence"].as_u64().unwrap() >= 1);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert!(!decoded.is_empty());
    assert!(decoded.contains('\n'));
    assert!(!decoded.contains("app-server-folded-secret"));
    assert!(decoded.contains("<redacted>"));
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| { item["hadInvalidUtf8"] == true })
    );
}

#[tokio::test]
async fn app_server_crash_is_reported_without_stopping_host_agent_management() {
    let client = reqwest::Client::new();
    let mut agent = RunningAgent::start(
        codex_fixture(),
        &[(
            "GPT_REMOTE_FIXTURE_APP_SERVER_MODE",
            "crash-after-init".to_string(),
        )],
    );
    let _ = agent.wait_for_health(&client).await;

    let mut crashed = None;
    for _ in 0..120 {
        let response = app_server_request(&client, agent.port, &agent.token).await;
        if response.status() == StatusCode::OK {
            let observation: Value = response.json().await.expect("app-server JSON");
            if observation["failureCategory"] == "app_server_crashed" {
                crashed = Some(observation);
                break;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    let crashed = crashed.expect("app-server crash should be reported");
    assert_eq!(crashed["initializationState"], "failed");
    assert_eq!(crashed["lifecycleState"], "failed");
    assert_eq!(crashed["healthState"], "unhealthy");
    assert!(
        agent
            .child
            .try_wait()
            .expect("inspect Host Agent")
            .is_none()
    );

    let health = health_request(&client, agent.port, &agent.token).await;
    assert_eq!(health.status(), StatusCode::OK);
}

#[tokio::test]
async fn host_agent_job_object_cleans_up_the_app_server_process_tree() {
    let client = reqwest::Client::new();
    let pids = std::env::temp_dir().join(format!(
        "gpt-remote-app-server-pids-{}.json",
        std::process::id()
    ));
    let _ = fs::remove_file(&pids);
    let mut agent = RunningAgent::start(
        codex_fixture(),
        &[
            ("GPT_REMOTE_FIXTURE_TREE", "1".to_string()),
            (
                "GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE",
                pids.display().to_string(),
            ),
        ],
    );
    let _ = agent.wait_for_health(&client).await;
    let _ = wait_for_initialized(&client, agent.port, &agent.token).await;

    let metadata = wait_for_json(&pids, Duration::from_secs(5));
    let app_server_pid = metadata["appServerPid"].as_u64().expect("app-server PID") as u32;
    let grandchild_pid = metadata["grandchildPid"].as_u64().expect("grandchild PID") as u32;
    assert_eq!(metadata["managementTokenPresent"], false);
    assert_eq!(metadata["managementPortPresent"], false);
    assert_eq!(metadata["supervisedPresent"], false);
    assert_eq!(metadata["hostInstanceIdPresent"], false);
    assert!(process_exists(app_server_pid));
    assert!(process_exists(grandchild_pid));

    drop(agent);
    wait_for_process_exit(app_server_pid).await;
    wait_for_process_exit(grandchild_pid).await;
    let _ = fs::remove_file(pids);
}

#[tokio::test]
async fn app_server_tracks_active_turns_and_resets_on_exit() {
    let control_dir = tempfile::tempdir().expect("turn control tempdir");
    let control_file = control_dir.path().join("turn-control.jsonl");
    let mut agent = RunningAgent::start(
        codex_fixture(),
        &[(
            "GPT_REMOTE_FIXTURE_TURN_CONTROL_FILE",
            control_file.display().to_string(),
        )],
    );
    let client = reqwest::Client::new();
    let _ = agent.wait_for_health(&client).await;

    let initial = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["lifecycleState"] == "running" && body["initializationState"] == "initialized"
    })
    .await;
    assert_eq!(initial["activeTurnCount"], 0);

    append_control_line(
        &control_file,
        r#"{"method":"turn/started","params":{"thread":{"id":"t1"},"turn":{"id":"turn-1"}}}"#,
    );
    let one_turn = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["activeTurnCount"] == 1
    })
    .await;
    assert_eq!(one_turn["activeTurnCount"], 1);

    append_control_line(
        &control_file,
        r#"{"method":"turn/started","params":{"threadId":"t2","turnId":"turn-2"}}"#,
    );
    let two_turns = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["activeTurnCount"] == 2
    })
    .await;
    assert_eq!(two_turns["activeTurnCount"], 2);

    append_control_line(
        &control_file,
        r#"{"method":"turn/completed","params":{"thread":{"id":"t1"},"turn":{"id":"turn-1"}}}"#,
    );
    let back_to_one = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["activeTurnCount"] == 1
    })
    .await;
    assert_eq!(back_to_one["activeTurnCount"], 1);

    append_control_line(
        &control_file,
        r#"{"method":"turn/interrupted","params":{"threadId":"t2","turnId":"turn-2"}}"#,
    );
    let back_to_zero = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["activeTurnCount"] == 0
    })
    .await;
    assert_eq!(back_to_zero["activeTurnCount"], 0);

    append_control_line(
        &control_file,
        r#"{"method":"turn/started","params":{"thread":{"id":"t3"},"turn":{"id":"turn-3"}}}"#,
    );
    wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["activeTurnCount"] == 1
    })
    .await;

    append_control_line(&control_file, "exit");
    let exited = wait_for_app_server_state(&client, agent.port, &agent.token, |body| {
        body["lifecycleState"] == "failed"
    })
    .await;
    assert_eq!(exited["activeTurnCount"], 0);
}

fn append_control_line(path: &Path, line: &str) {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open turn control file");
    writeln!(file, "{line}").expect("write turn control line");
}

async fn wait_for_app_server_state<F>(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    predicate: F,
) -> Value
where
    F: Fn(&Value) -> bool,
{
    for _ in 0..120 {
        let response = app_server_request(client, port, token).await;
        if response.status() == StatusCode::OK {
            let body: Value = response.json().await.expect("app-server JSON");
            if predicate(&body) {
                return body;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for expected GET /v1/app-server state");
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

async fn wait_for_process_exit(pid: u32) {
    for _ in 0..100 {
        if !process_exists(pid) {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("process {pid} remained alive after Host Agent Job Object cleanup");
}
