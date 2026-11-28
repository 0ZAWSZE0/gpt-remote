use futures_util::StreamExt;
use serde_json::{Value, json};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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
    host_control_file: PathBuf,
    host_launch_file: PathBuf,
}

impl RunningSupervisor {
    fn start(gateway_mode: &str) -> Self {
        Self::start_with_options(gateway_mode, None, 0)
    }

    fn start_with(gateway_mode: &str, host_advertised_instance_id: Option<&str>) -> Self {
        Self::start_with_options(gateway_mode, host_advertised_instance_id, 0)
    }

    fn start_with_options(
        gateway_mode: &str,
        host_advertised_instance_id: Option<&str>,
        mutation_delay_ms: u64,
    ) -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures");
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
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "350")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS", "350")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env(
                "GPT_REMOTE_OPERATIONS_MUTATION_DELAY_MS",
                mutation_delay_ms.to_string(),
            )
            .env("GPT_REMOTE_FIXTURE_MODE", gateway_mode)
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env("GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE", &host_control_file)
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE", &host_launch_file);
        if let Some(advertised_instance_id) = host_advertised_instance_id {
            command.env(
                "GPT_REMOTE_FIXTURE_HOST_ADVERTISED_INSTANCE_ID",
                advertised_instance_id,
            );
        }
        let child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        let supervisor = Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            host_control_file,
            host_launch_file,
        };
        supervisor.wait_for_descriptor();
        supervisor
    }

    fn wait_for_descriptor(&self) -> Value {
        wait_for_json(&self.descriptor_path, Duration::from_secs(10))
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

    fn set_host_mode(&self, mode: &str) {
        fs::write(&self.host_control_file, mode).expect("write Host Agent fixture mode");
    }
}

#[tokio::test]
async fn stack_operation_can_be_cancelled_before_the_first_process_mutation() {
    let supervisor = RunningSupervisor::start_with_options("healthy", None, 500);
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_ready(&client, port, &token).await;

    let (status, accepted) = submit_stack(
        &client,
        port,
        &token,
        "cancel-stop-all-before-mutation",
        "stop-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let operation_id = accepted["id"].as_str().expect("operation id");

    let (status, cancelled) = cancel_operation(&client, port, &token, operation_id).await;
    assert_eq!(status, reqwest::StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled", "{cancelled}");

    sleep(Duration::from_millis(700)).await;
    let completed = wait_terminal(&client, port, &token, operation_id).await;
    assert_eq!(completed["status"], "cancelled", "{completed}");
    let snapshot = get_services(&client, port, &token).await;
    assert_eq!(service(&snapshot, "gateway")["lifecycleState"], "running");
    assert_eq!(
        service(&snapshot, "host-agent")["lifecycleState"],
        "running"
    );
    assert_eq!(service(&snapshot, "gateway")["desiredState"], "running");
    assert_eq!(service(&snapshot, "host-agent")["desiredState"], "running");
}

#[tokio::test]
async fn stack_operation_reports_too_late_after_the_first_mutation_is_claimed() {
    let supervisor = RunningSupervisor::start_with_options("healthy", None, 500);
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_ready(&client, port, &token).await;

    let (status, accepted) = submit_stack(
        &client,
        port,
        &token,
        "too-late-stop-all-after-claim",
        "stop-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let operation_id = accepted["id"].as_str().expect("operation id");

    let mut mutation_started = false;
    for _ in 0..80 {
        let operation = get_operation(&client, port, &token, operation_id).await;
        if operation["stack"]["steps"][0]["status"] == "running" {
            mutation_started = true;
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert!(
        mutation_started,
        "test must observe the first process mutation being claimed"
    );

    let (status, rejection) = cancel_operation(&client, port, &token, operation_id).await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{rejection}");
    assert_eq!(rejection["error"]["code"], "operation_too_late");
    wait_terminal(&client, port, &token, operation_id).await;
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
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

async fn submit_stack(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    client_operation_id: &str,
    action: &str,
) -> (reqwest::StatusCode, Value) {
    let response = client
        .post(format!("http://127.0.0.1:{port}/v1/stack/operations"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": client_operation_id,
            "action": action,
            "confirmation": action,
        }))
        .send()
        .await
        .expect("POST Stack Operation");
    let status = response.status();
    let body = response.json().await.expect("Stack Operation JSON");
    (status, body)
}

async fn get_operation(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    client
        .get(format!(
            "http://127.0.0.1:{port}/v1/operations/{operation_id}"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET Stack Operation")
        .error_for_status()
        .expect("successful Stack Operation lookup")
        .json()
        .await
        .expect("Stack Operation JSON")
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
        .expect("POST cancel Service Operation");
    let status = response.status();
    let body = response.json().await.expect("cancel response JSON");
    (status, body)
}

async fn get_audit_entries(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    service_id: &str,
    operation_id: &str,
) -> Value {
    client
        .get(format!(
            "http://127.0.0.1:{port}/v1/services/{service_id}/audit"
        ))
        .query(&[("operationId", operation_id), ("limit", "200")])
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET durable Audit history")
        .error_for_status()
        .expect("successful Audit history lookup")
        .json()
        .await
        .expect("Audit history JSON")
}

async fn wait_terminal(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
) -> Value {
    let mut last = Value::Null;
    for _ in 0..240 {
        let operation = get_operation(client, port, token, operation_id).await;
        if matches!(
            operation["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            return operation;
        }
        last = operation;
        sleep(Duration::from_millis(25)).await;
    }
    panic!("Stack Operation did not reach a terminal state: {last}");
}

#[tokio::test]
async fn start_all_stops_at_a_failed_gateway_prerequisite() {
    let supervisor = RunningSupervisor::start("not-ok");
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    // Let startup reconciliation release the Gateway claim after its own health timeout.
    sleep(Duration::from_millis(1_500)).await;

    let (status, accepted) = submit_stack(
        &client,
        port,
        &token,
        "start-all-prerequisite-failure",
        "start-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    assert_eq!(accepted["serviceId"], Value::Null);
    assert_eq!(accepted["stack"]["steps"][0]["stepId"], "gateway-start");

    let completed = wait_terminal(
        &client,
        port,
        &token,
        accepted["id"].as_str().expect("operation id"),
    )
    .await;
    assert_eq!(completed["status"], "failed", "{completed}");
    let steps = completed["stack"]["steps"].as_array().expect("stack steps");
    assert_eq!(steps[0]["status"], "failed", "{completed}");
    assert_eq!(steps[0]["reasonCode"], "health_timeout");
    assert_eq!(steps[1]["status"], "skipped", "{completed}");
    assert_eq!(steps[1]["reasonCode"], "prerequisite_failed");
    assert_eq!(steps[2]["status"], "skipped", "{completed}");
    assert!(!supervisor.host_launch_file.exists());
}

async fn get_services(client: &reqwest::Client, port: u16, token: &str) -> Value {
    client
        .get(format!("http://127.0.0.1:{port}/v1/services"))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .expect("GET services")
        .error_for_status()
        .expect("successful services lookup")
        .json()
        .await
        .expect("services JSON")
}

fn service<'a>(snapshot: &'a Value, id: &str) -> &'a Value {
    snapshot["services"]
        .as_array()
        .expect("services array")
        .iter()
        .find(|candidate| candidate["serviceId"] == id)
        .unwrap_or_else(|| panic!("missing service {id}"))
}

#[tokio::test]
async fn start_all_preserves_successful_gateway_progress_when_host_agent_fails() {
    let supervisor = RunningSupervisor::start_with("healthy", Some("foreign-host-agent"));
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();

    // Let startup reconciliation finish its failed Host Agent health attempt.
    sleep(Duration::from_millis(1_500)).await;

    let (status, accepted) = submit_stack(
        &client,
        port,
        &token,
        "start-all-partial-progress",
        "start-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let completed = wait_terminal(
        &client,
        port,
        &token,
        accepted["id"].as_str().expect("operation id"),
    )
    .await;
    assert_eq!(completed["status"], "failed", "{completed}");
    let steps = completed["stack"]["steps"].as_array().expect("stack steps");
    assert_eq!(steps[0]["status"], "succeeded", "{completed}");
    assert_eq!(steps[1]["status"], "failed", "{completed}");
    assert_eq!(steps[1]["reasonCode"], "health_timeout");
    assert_eq!(steps[2]["status"], "skipped", "{completed}");

    let snapshot = get_services(&client, port, &token).await;
    let gateway = service(&snapshot, "gateway");
    assert_eq!(gateway["lifecycleState"], "running");
    assert_eq!(gateway["healthState"], "healthy");
    assert_eq!(gateway["desiredState"], "running");
    assert!(supervisor.host_launch_file.exists());
}

async fn wait_ready(client: &reqwest::Client, port: u16, token: &str) -> Value {
    let mut consecutive_ready = 0;
    for _ in 0..240 {
        let snapshot = get_services(client, port, token).await;
        let gateway = service(&snapshot, "gateway");
        let host = service(&snapshot, "host-agent");
        let app = service(&snapshot, "codex-app-server");
        if gateway["healthState"] == "healthy"
            && host["healthState"] == "healthy"
            && app["healthState"] == "healthy"
        {
            consecutive_ready += 1;
            if consecutive_ready >= 3 {
                return snapshot;
            }
        } else {
            consecutive_ready = 0;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("service stack did not become ready");
}

async fn wait_status(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
    expected: &str,
) -> Value {
    for _ in 0..240 {
        let operation = get_operation(client, port, token, operation_id).await;
        if operation["status"] == expected {
            return operation;
        }
        if matches!(
            operation["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            panic!(
                "operation reached {} while waiting for {expected}: {operation}",
                operation["status"]
            );
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for operation status {expected}");
}

async fn choose(
    client: &reqwest::Client,
    port: u16,
    token: &str,
    operation_id: &str,
    choice: &str,
    confirmation: &str,
) -> (reqwest::StatusCode, Value) {
    let response = client
        .post(format!(
            "http://127.0.0.1:{port}/v1/operations/{operation_id}/choice"
        ))
        .bearer_auth(token)
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "choice": choice,
            "confirmation": confirmation,
        }))
        .send()
        .await
        .expect("POST Stack Operation choice");
    let status = response.status();
    let body = response.json().await.expect("choice JSON");
    (status, body)
}

async fn submit_service_operation(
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
    let body = response.json().await.expect("Service Operation JSON");
    (status, body)
}

#[tokio::test]
async fn stack_operation_rejects_a_service_operation_client_id_reuse() {
    let supervisor = RunningSupervisor::start("healthy");
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_ready(&client, port, &token).await;

    let (status, inspected) = submit_service_operation(
        &client,
        port,
        &token,
        "gateway",
        "shared-client-operation-id",
        "inspect",
        None,
    )
    .await;
    assert!(status.is_success(), "{inspected}");

    let (status, rejected) = submit_stack(
        &client,
        port,
        &token,
        "shared-client-operation-id",
        "stop-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{rejected}");
    assert_eq!(rejected["error"]["code"], "invalid_operation", "{rejected}");
}

#[tokio::test]
async fn stop_all_timeout_waits_for_force_choice_and_blocks_service_operations() {
    let supervisor = RunningSupervisor::start("healthy");
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_ready(&client, port, &token).await;
    supervisor.set_host_mode("ignore-shutdown");
    let mut websocket = connect_events(port, &token, Some(0)).await;
    next_json(&mut websocket).await;

    let (status, accepted) =
        submit_stack(&client, port, &token, "stop-all-force-choice", "stop-all").await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let operation_id = accepted["id"].as_str().expect("operation id");
    let waiting = wait_status(
        &client,
        port,
        &token,
        operation_id,
        "waiting-for-user-choice",
    )
    .await;
    assert_eq!(
        waiting["stack"]["currentStepId"], "host-agent-stop",
        "{waiting}"
    );
    assert_eq!(
        waiting["stack"]["steps"][0]["status"], "stop-timed-out",
        "{waiting}"
    );
    assert_eq!(
        waiting["stack"]["steps"][1]["status"], "stop-timed-out",
        "{waiting}"
    );
    assert_eq!(
        waiting["stack"]["steps"][2]["status"], "pending",
        "{waiting}"
    );
    assert_eq!(
        waiting["stack"]["choice"]["reason"],
        "host-agent-stop-timeout"
    );
    assert_eq!(
        waiting["stack"]["choice"]["options"],
        json!(["force-stop", "continue-without-gateway"])
    );

    let snapshot = get_services(&client, port, &token).await;
    assert_eq!(service(&snapshot, "gateway")["lifecycleState"], "running");
    assert_eq!(service(&snapshot, "gateway")["desiredState"], "running");
    assert_eq!(
        service(&snapshot, "gateway")["currentOperationId"],
        operation_id
    );
    assert_eq!(
        service(&snapshot, "host-agent")["currentOperationId"],
        operation_id
    );

    let (status, conflict) = submit_service_operation(
        &client,
        port,
        &token,
        "gateway",
        "gateway-stop-during-stack",
        "stop",
        Some("gateway"),
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "operation_in_progress");

    let (status, duplicate_stack) =
        submit_stack(&client, port, &token, "stop-all-force-choice", "stop-all").await;
    assert_eq!(status, reqwest::StatusCode::OK, "{duplicate_stack}");
    assert_eq!(duplicate_stack["id"], operation_id);

    let (status, choice_response) = choose(
        &client,
        port,
        &token,
        operation_id,
        "force-stop",
        "force-stop:host-agent",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK, "{choice_response}");
    let completed = wait_terminal(&client, port, &token, operation_id).await;
    assert_eq!(completed["status"], "succeeded", "{completed}");
    let steps = completed["stack"]["steps"].as_array().expect("stack steps");
    assert_eq!(steps[0]["status"], "succeeded", "{completed}");
    assert_eq!(steps[0]["forced"], true);
    assert_eq!(steps[1]["status"], "succeeded", "{completed}");
    assert_eq!(steps[1]["forced"], true);
    assert_eq!(steps[2]["status"], "succeeded", "{completed}");

    let mut audits = Vec::new();
    let mut last_sequence = 0;
    for _ in 0..200 {
        let envelope = next_json(&mut websocket).await;
        let sequence = envelope["sequence"].as_u64().expect("event sequence");
        assert!(sequence > last_sequence, "event sequences must be ordered");
        last_sequence = sequence;
        if envelope["type"] == "audit.entry" {
            audits.push(envelope["payload"].clone());
            if audits.len() == 3 {
                break;
            }
        }
    }
    assert_eq!(audits.len(), 3, "missing ordered stack audits: {audits:?}");
    assert_eq!(audits[0]["serviceId"], "host-agent", "{audits:?}");
    assert_eq!(audits[0]["outcome"], "failed", "{audits:?}");
    assert_eq!(audits[1]["serviceId"], "host-agent", "{audits:?}");
    assert_eq!(audits[1]["outcome"], "succeeded", "{audits:?}");
    assert_eq!(audits[2]["serviceId"], "gateway", "{audits:?}");
    assert_eq!(audits[2]["outcome"], "succeeded", "{audits:?}");
    assert!(audits.iter().all(|audit| audit["action"] == "stop-all"));

    let host_audits = get_audit_entries(&client, port, &token, "host-agent", operation_id).await;
    let host_items = host_audits["items"]
        .as_array()
        .expect("Host Agent audit items");
    assert_eq!(host_items.len(), 2, "{host_audits}");
    assert_eq!(host_items[0]["sequence"], audits[0]["sequence"]);
    assert_eq!(host_items[1]["sequence"], audits[1]["sequence"]);
    assert_eq!(host_items[0]["action"], "stop-all", "{host_audits}");
    assert_eq!(host_items[0]["outcome"], "failed", "{host_audits}");
    assert_eq!(host_items[1]["outcome"], "succeeded", "{host_audits}");

    let gateway_audits = get_audit_entries(&client, port, &token, "gateway", operation_id).await;
    let gateway_items = gateway_audits["items"]
        .as_array()
        .expect("Gateway audit items");
    assert_eq!(gateway_items.len(), 1, "{gateway_audits}");
    assert_eq!(gateway_items[0]["sequence"], audits[2]["sequence"]);
    assert_eq!(gateway_items[0]["action"], "stop-all", "{gateway_audits}");
    assert_eq!(gateway_items[0]["outcome"], "succeeded", "{gateway_audits}");

    let snapshot = get_services(&client, port, &token).await;
    for id in ["gateway", "host-agent"] {
        let observation = service(&snapshot, id);
        assert_eq!(
            observation["lifecycleState"], "stopped",
            "{id}: {observation}"
        );
        assert_eq!(
            observation["desiredState"], "stopped",
            "{id}: {observation}"
        );
        assert_eq!(
            observation["currentOperationId"],
            Value::Null,
            "{id}: {observation}"
        );
    }
}

#[tokio::test]
async fn stop_all_can_continue_without_stopping_gateway_after_host_timeout() {
    let supervisor = RunningSupervisor::start("healthy");
    let port = supervisor.port();
    let token = supervisor.token();
    let client = reqwest::Client::new();
    wait_ready(&client, port, &token).await;
    supervisor.set_host_mode("ignore-shutdown");

    let (status, accepted) = submit_stack(
        &client,
        port,
        &token,
        "stop-all-continue-choice",
        "stop-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let operation_id = accepted["id"].as_str().expect("operation id");
    wait_status(
        &client,
        port,
        &token,
        operation_id,
        "waiting-for-user-choice",
    )
    .await;

    let (status, choice_response) = choose(
        &client,
        port,
        &token,
        operation_id,
        "continue-without-gateway",
        "continue-without-gateway",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK, "{choice_response}");
    let completed = wait_terminal(&client, port, &token, operation_id).await;
    assert_eq!(completed["status"], "stop-timed-out", "{completed}");
    let steps = completed["stack"]["steps"].as_array().expect("stack steps");
    assert_eq!(steps[0]["status"], "stop-timed-out", "{completed}");
    assert_eq!(steps[1]["status"], "stop-timed-out", "{completed}");
    assert_eq!(steps[2]["status"], "skipped", "{completed}");
    assert_eq!(steps[2]["reasonCode"], "host_agent_stop_timed_out");

    let snapshot = get_services(&client, port, &token).await;
    let gateway = service(&snapshot, "gateway");
    assert_eq!(gateway["lifecycleState"], "running");
    assert_eq!(gateway["desiredState"], "running");
    assert_eq!(gateway["currentOperationId"], Value::Null);
    let host = service(&snapshot, "host-agent");
    assert_eq!(host["lifecycleState"], "stop-timed-out");
    assert_eq!(host["desiredState"], "stopped");
    assert_eq!(host["currentOperationId"], Value::Null);

    let (status, duplicate_choice) = choose(
        &client,
        port,
        &token,
        operation_id,
        "continue-without-gateway",
        "continue-without-gateway",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK, "{duplicate_choice}");
    assert_eq!(duplicate_choice["status"], "stop-timed-out");

    let (status, late_choice) = choose(
        &client,
        port,
        &token,
        operation_id,
        "force-stop",
        "force-stop:host-agent",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::CONFLICT, "{late_choice}");
}

struct RawSupervisor {
    child: Child,
}

impl RawSupervisor {
    fn spawn(runtime_path: &Path, gateway_mode: &str) -> Self {
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures");
        let host_management_port = free_port();
        let host_control_file = runtime_path.join("host-agent-fixture-control.txt");
        let host_launch_file = runtime_path.join("host-agent-fixture-launch.json");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", runtime_path)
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
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS", "500")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS", "250")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "100")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "500")
            .env("GPT_REMOTE_FIXTURE_MODE", gateway_mode)
            .env("GPT_REMOTE_FIXTURE_HOST_MODE", "connected-healthy")
            .env("GPT_REMOTE_FIXTURE_HOST_CONTROL_FILE", &host_control_file)
            .env("GPT_REMOTE_FIXTURE_HOST_LAUNCH_FILE", &host_launch_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn restarted supervisor");
        Self { child }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for RawSupervisor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for_descriptor_token(path: &Path, previous_token: Option<&str>) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(contents) = fs::read_to_string(path)
            && let Ok(value) = serde_json::from_str::<Value>(&contents)
            && previous_token.is_none_or(|previous| value["token"].as_str() != Some(previous))
        {
            return value;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for fresh Supervisor descriptor at {}",
                path.display()
            );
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

#[tokio::test]
async fn interrupted_stop_all_is_failed_on_restart_and_a_new_start_all_recovers_the_stack() {
    let runtime = tempfile::tempdir().expect("restart runtime");
    let runtime_path = runtime.path().to_path_buf();
    let descriptor_path = runtime_path.join(DESCRIPTOR_NAME);
    let host_control_file = runtime_path.join("host-agent-fixture-control.txt");
    let host_launch_file = runtime_path.join("host-agent-fixture-launch.json");

    let mut first = RawSupervisor::spawn(&runtime_path, "healthy");
    let first_descriptor = wait_for_descriptor_token(&descriptor_path, None);
    let first_port = first_descriptor["port"].as_u64().expect("first port") as u16;
    let first_token = first_descriptor["token"]
        .as_str()
        .expect("first token")
        .to_string();
    let client = reqwest::Client::new();
    wait_ready(&client, first_port, &first_token).await;
    fs::write(&host_control_file, "ignore-shutdown").expect("set Host Agent timeout mode");

    let (status, accepted) = submit_stack(
        &client,
        first_port,
        &first_token,
        "interrupted-stop-all",
        "stop-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{accepted}");
    let interrupted_id = accepted["id"].as_str().expect("operation id").to_string();
    wait_status(
        &client,
        first_port,
        &first_token,
        &interrupted_id,
        "waiting-for-user-choice",
    )
    .await;
    let first_audit = get_audit_entries(
        &client,
        first_port,
        &first_token,
        "host-agent",
        &interrupted_id,
    )
    .await;
    let first_audit_items = first_audit["items"]
        .as_array()
        .expect("first Audit history items");
    assert_eq!(first_audit_items.len(), 1, "{first_audit}");
    assert_eq!(first_audit_items[0]["action"], "stop-all", "{first_audit}");
    assert_eq!(first_audit_items[0]["outcome"], "failed", "{first_audit}");
    let first_audit_sequence = first_audit_items[0]["sequence"]
        .as_u64()
        .expect("first Audit sequence");
    let host_pid = wait_for_json(&host_launch_file, Duration::from_secs(5))["pid"]
        .as_u64()
        .expect("Host Agent pid") as u32;
    let gateway_pid = wait_for_json(
        &runtime_path
            .join("gateway-data")
            .join("gateway-fixture-launch.json"),
        Duration::from_secs(5),
    )["pid"]
        .as_u64()
        .expect("Gateway pid") as u32;

    first.kill();
    wait_for_process_exit(host_pid).await;
    wait_for_process_exit(gateway_pid).await;

    let mut second = RawSupervisor::spawn(&runtime_path, "healthy");
    let second_descriptor = wait_for_descriptor_token(&descriptor_path, Some(&first_token));
    let second_port = second_descriptor["port"].as_u64().expect("second port") as u16;
    let second_token = second_descriptor["token"]
        .as_str()
        .expect("second token")
        .to_string();

    let recovered_audit = get_audit_entries(
        &client,
        second_port,
        &second_token,
        "host-agent",
        &interrupted_id,
    )
    .await;
    let recovered_audit_items = recovered_audit["items"]
        .as_array()
        .expect("recovered Audit history items");
    assert_eq!(recovered_audit_items.len(), 1, "{recovered_audit}");
    assert_eq!(
        recovered_audit_items[0]["sequence"], first_audit_sequence,
        "{recovered_audit}"
    );
    assert_eq!(recovered_audit_items[0]["action"], "stop-all");
    assert_eq!(recovered_audit_items[0]["outcome"], "failed");

    let recovered_old = wait_status(
        &client,
        second_port,
        &second_token,
        &interrupted_id,
        "failed",
    )
    .await;
    assert_eq!(
        recovered_old["stack"]["choice"],
        Value::Null,
        "{recovered_old}"
    );
    assert_eq!(
        recovered_old["stack"]["steps"][2]["reasonCode"], "supervisor_restarted",
        "{recovered_old}"
    );

    // Let startup reconciliation finish and release both root Service Operation gates.
    for _ in 0..240 {
        let snapshot = get_services(&client, second_port, &second_token).await;
        let gateway = service(&snapshot, "gateway");
        let host_agent = service(&snapshot, "host-agent");
        if gateway["healthState"] == "healthy"
            && host_agent["healthState"] == "healthy"
            && gateway["currentOperationId"].is_null()
            && host_agent["currentOperationId"].is_null()
        {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }

    let (status, replacement) = submit_stack(
        &client,
        second_port,
        &second_token,
        "recover-with-start-all",
        "start-all",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::ACCEPTED, "{replacement}");
    let completed = wait_terminal(
        &client,
        second_port,
        &second_token,
        replacement["id"].as_str().expect("replacement id"),
    )
    .await;
    assert_eq!(completed["status"], "succeeded", "{completed}");
    let snapshot = get_services(&client, second_port, &second_token).await;
    assert_eq!(service(&snapshot, "gateway")["healthState"], "healthy");
    assert_eq!(service(&snapshot, "host-agent")["healthState"], "healthy");
    assert_eq!(
        service(&snapshot, "codex-app-server")["healthState"],
        "healthy"
    );

    second.kill();
}

async fn connect_events(
    port: u16,
    token: &str,
    after: Option<u64>,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let path = after.map_or_else(
        || "/v1/events".to_string(),
        |sequence| format!("/v1/events?after={sequence}"),
    );
    let mut request = format!("ws://127.0.0.1:{port}{path}")
        .into_client_request()
        .expect("WebSocket request");
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {token}")
            .parse()
            .expect("authorization header"),
    );
    request
        .headers_mut()
        .insert(PROTOCOL_HEADER, "1".parse().expect("protocol header"));
    connect_async(request)
        .await
        .expect("connect Supervisor events")
        .0
}

async fn next_json(
    websocket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(5), websocket.next())
        .await
        .expect("event timeout")
        .expect("event stream ended")
        .expect("event stream error");
    match message {
        Message::Text(text) => serde_json::from_str(&text).expect("event JSON"),
        other => panic!("unexpected event message: {other:?}"),
    }
}
