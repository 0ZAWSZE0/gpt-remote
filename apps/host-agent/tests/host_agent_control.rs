#![cfg(windows)]

use reqwest::StatusCode;
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tempfile::TempDir;
use tokio::time::sleep;

const PROTOCOL_HEADER: &str = "x-operations-protocol-major";

struct RunningAgent {
    child: Child,
    _data: TempDir,
    port: u16,
    token: String,
    restart_state_file: PathBuf,
}

impl RunningAgent {
    fn start(mode: &str, restart_timeout_ms: u64) -> Self {
        let data = tempfile::tempdir().expect("Host Agent data directory");
        let port = free_port();
        let token = "test-management-token-abcdefghijklmnopqrstuvwxyz0123456789".to_string();
        let gateway_port = free_port();
        let restart_state_file = data.path().join("app-server-restart-state.json");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-host-agent"))
            .env("GPT_REMOTE_AGENT_DATA_DIR", data.path())
            .env(
                "GPT_REMOTE_GATEWAY_URL",
                format!("ws://127.0.0.1:{gateway_port}/ws/host"),
            )
            .env("GPT_REMOTE_CODEX_PATH", codex_fixture())
            .env("GPT_REMOTE_INSTANCE_ID", "host-agent-control-test-instance")
            .env("GPT_REMOTE_MANAGEMENT_PORT", port.to_string())
            .env("GPT_REMOTE_MANAGEMENT_TOKEN", &token)
            .env(
                "GPT_REMOTE_APP_SERVER_RESTART_TIMEOUT_MS",
                restart_timeout_ms.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_APP_SERVER_MODE", mode)
            .env(
                "GPT_REMOTE_FIXTURE_APP_SERVER_RESTART_STATE_FILE",
                &restart_state_file,
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn Host Agent");
        Self {
            child,
            _data: data,
            port,
            token,
            restart_state_file,
        }
    }

    async fn wait_for_health(&mut self, client: &reqwest::Client) {
        for _ in 0..160 {
            if let Some(status) = self.child.try_wait().expect("inspect Host Agent") {
                panic!("Host Agent exited before management health became available: {status}");
            }
            let response = match client
                .get(format!("http://127.0.0.1:{}/v1/health", self.port))
                .bearer_auth(&self.token)
                .header(PROTOCOL_HEADER, "1")
                .send()
                .await
            {
                Ok(response) => response,
                Err(_) => {
                    sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            if response.status() == StatusCode::OK {
                return;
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

async fn app_server_observation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
) -> reqwest::Response {
    client
        .get(format!("http://127.0.0.1:{port}/v1/app-server"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET nested app-server observation")
}

async fn wait_for_initialized(client: &reqwest::Client, port: u16, token: &str) -> Value {
    for _ in 0..160 {
        let response = app_server_observation(client, port, token).await;
        if response.status() == StatusCode::OK {
            let observation: Value = response.json().await.expect("app-server JSON");
            if observation["initializationState"] == "initialized" {
                return observation;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("nested app-server did not become initialized");
}

async fn submit_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    client_operation_id: &str,
    action: &str,
    confirmation: Option<&str>,
) -> (StatusCode, Value) {
    let response = client
        .post(format!("http://127.0.0.1:{port}/v1/app-server/operations"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": client_operation_id,
            "action": action,
            "confirmation": confirmation,
        }))
        .send()
        .await
        .expect("POST nested app-server operation");
    let status = response.status();
    let body = response.json::<Value>().await.expect("operation JSON");
    (status, body)
}

async fn wait_for_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    for _ in 0..240 {
        let response = client
            .get(format!(
                "http://127.0.0.1:{port}/v1/app-server/operations/{operation_id}"
            ))
            .bearer_auth(token)
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .expect("GET nested app-server operation");
        assert_eq!(response.status(), StatusCode::OK);
        let operation: Value = response.json().await.expect("operation JSON");
        if matches!(
            operation["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            return operation;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("nested app-server operation did not become terminal");
}

#[tokio::test]
async fn management_rejects_unsupported_app_server_actions_and_pid_control() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut agent = RunningAgent::start("healthy", 1_000);
    agent.wait_for_health(&client).await;
    let _ = wait_for_initialized(&client, agent.port, &agent.token).await;

    for (action, confirmation) in [
        ("start", None),
        ("stop", Some("codex-app-server")),
        ("force-stop", Some("force-stop:codex-app-server")),
    ] {
        let (status, error) = submit_operation(
            &client,
            agent.port,
            &agent.token,
            &format!("unsupported-{action}"),
            action,
            confirmation,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(error["error"]["code"], "operation_not_supported");
        assert!(
            error["error"]["remediation"]
                .as_str()
                .unwrap_or_default()
                .contains("Host Agent")
        );
    }

    let response = client
        .post(format!(
            "http://127.0.0.1:{}/v1/app-server/operations",
            agent.port
        ))
        .bearer_auth(&agent.token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": "pid-control-attempt",
            "action": "restart",
            "confirmation": "codex-app-server",
            "pid": 1234
        }))
        .send()
        .await
        .expect("POST PID-shaped app-server request");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let error: Value = response.json().await.expect("PID rejection JSON");
    assert_eq!(error["error"]["code"], "invalid_operation");

    let response = client
        .get(format!(
            "http://127.0.0.1:{}/v1/not-a-management-route",
            agent.port
        ))
        .bearer_auth(&agent.token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET unsupported management route");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let error: Value = response.json().await.expect("not-found JSON");
    assert_eq!(error["error"]["code"], "invalid_operation");
    assert!(
        error["error"]["remediation"]
            .as_str()
            .unwrap_or_default()
            .contains("/v1/app-server/logs")
    );
}

#[tokio::test]
async fn app_server_inspect_is_idempotent_and_restart_requires_confirmation() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut agent = RunningAgent::start("healthy", 1_000);
    agent.wait_for_health(&client).await;
    let _ = wait_for_initialized(&client, agent.port, &agent.token).await;

    let (status, inspect) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "inspect-app-server-001",
        "inspect",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{inspect}");
    assert_eq!(inspect["status"], "succeeded");
    let (status, duplicate) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "inspect-app-server-001",
        "inspect",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["id"], inspect["id"]);

    let (status, missing_confirmation) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-without-confirmation",
        "restart",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{missing_confirmation}");
    assert_eq!(
        missing_confirmation["error"]["code"],
        "confirmation_required"
    );
}

#[tokio::test]
async fn app_server_restart_is_serialized_and_reuses_an_idempotent_operation() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut agent = RunningAgent::start("delayed-exit", 2_000);
    agent.wait_for_health(&client).await;
    let before = wait_for_initialized(&client, agent.port, &agent.token).await;

    let (status, accepted) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-app-server-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    assert_eq!(accepted["status"], "running");

    let (status, duplicate) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-app-server-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{duplicate}");
    assert_eq!(duplicate["id"], accepted["id"]);

    let (status, conflict) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-app-server-conflict",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "operation_in_progress");

    let completed = wait_for_operation(
        &client,
        agent.port,
        &agent.token,
        accepted["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "succeeded", "{completed}");
    let after = wait_for_initialized(&client, agent.port, &agent.token).await;
    assert_ne!(after["instanceId"], before["instanceId"]);
    assert!(agent.restart_state_file.exists());
}

#[tokio::test]
async fn app_server_restart_timeout_keeps_the_old_generation_without_force_stopping_it() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut agent = RunningAgent::start("ignore-stdin-close", 250);
    agent.wait_for_health(&client).await;
    let before = wait_for_initialized(&client, agent.port, &agent.token).await;

    let (status, accepted) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-timeout-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let completed = wait_for_operation(
        &client,
        agent.port,
        &agent.token,
        accepted["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "stop-timed-out", "{completed}");
    assert!(
        completed["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Host Agent")
    );

    let observation: Value = app_server_observation(&client, agent.port, &agent.token)
        .await
        .json()
        .await
        .expect("timed-out app-server observation");
    assert_eq!(observation["lifecycleState"], "stop-timed-out");
    assert_eq!(observation["instanceId"], before["instanceId"]);
    assert!(
        agent
            .child
            .try_wait()
            .expect("inspect Host Agent")
            .is_none()
    );
}

#[tokio::test]
async fn app_server_restart_failure_is_reported_without_stopping_host_agent_management() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut agent = RunningAgent::start("fail-second-start", 2_000);
    agent.wait_for_health(&client).await;
    let _ = wait_for_initialized(&client, agent.port, &agent.token).await;

    let (status, accepted) = submit_operation(
        &client,
        agent.port,
        &agent.token,
        "restart-failure-001",
        "restart",
        Some("codex-app-server"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let completed = wait_for_operation(
        &client,
        agent.port,
        &agent.token,
        accepted["id"].as_str().unwrap(),
    )
    .await;
    assert_eq!(completed["status"], "failed", "{completed}");

    let observation: Value = app_server_observation(&client, agent.port, &agent.token)
        .await
        .json()
        .await
        .expect("failed app-server observation");
    assert_eq!(observation["lifecycleState"], "failed");
    assert_eq!(observation["healthState"], "unhealthy");
    assert_eq!(observation["failureCategory"], "app_server_start_failed");
    assert!(
        agent
            .child
            .try_wait()
            .expect("inspect Host Agent")
            .is_none()
    );
}
