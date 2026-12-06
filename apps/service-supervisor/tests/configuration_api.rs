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

struct RunningSupervisor {
    child: Child,
    _runtime: TempDir,
    descriptor_path: PathBuf,
    control_file: PathBuf,
    gateway_data_dir: PathBuf,
}

impl RunningSupervisor {
    fn start() -> Self {
        let runtime = tempfile::tempdir().expect("runtime directory");
        let runtime_path = runtime.path().to_path_buf();
        let gateway_data_dir = runtime_path.join("gateway-data");
        let control_file = runtime_path.join("gateway-fixture-control.txt");
        let launch_log = runtime_path.join("gateway-fixture-launch.log");
        let gateway_port = free_port();
        let entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("gateway-fixture.mjs");
        let password_admin_entrypoint = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("password-admin-fixture.mjs");
        let child = Command::new(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"))
            .env("GPT_REMOTE_OPERATIONS_RUNTIME_DIR", &runtime_path)
            .env("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT", &entrypoint)
            .env(
                "GPT_REMOTE_OPERATIONS_GATEWAY_PASSWORD_ADMIN_ENTRYPOINT",
                &password_admin_entrypoint,
            )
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
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS", "40")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS", "150")
            .env("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", "2000")
            .env("GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS", "1000")
            .env("GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS", "400")
            .env("GPT_REMOTE_FIXTURE_CONTROL_FILE", &control_file)
            .env("GPT_REMOTE_FIXTURE_LAUNCH_LOG", &launch_log)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn supervisor");
        Self {
            child,
            _runtime: runtime,
            descriptor_path: runtime_path.join(DESCRIPTOR_NAME),
            control_file,
            gateway_data_dir,
        }
    }

    fn set_fixture_mode(&self, mode: &str) {
        fs::write(&self.control_file, mode).expect("write fixture mode");
    }

    fn port(&self) -> u16 {
        self.descriptor()["port"].as_u64().unwrap() as u16
    }

    fn token(&self) -> String {
        self.descriptor()["token"].as_str().unwrap().to_string()
    }

    fn descriptor(&self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(contents) = fs::read_to_string(&self.descriptor_path)
                && let Ok(value) = serde_json::from_str::<Value>(&contents)
            {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for descriptor"
            );
            thread::sleep(Duration::from_millis(25));
        }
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
    listener.local_addr().unwrap().port()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

async fn wait_for_gateway(supervisor: &RunningSupervisor) {
    let client = client();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let response = client
            .get(format!(
                "http://127.0.0.1:{}/v1/services/gateway",
                supervisor.port()
            ))
            .bearer_auth(supervisor.token())
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await;
        if let Ok(response) = response
            && response.status().is_success()
        {
            let body: Value = response.json().await.unwrap();
            if body["lifecycleState"] == "running" && body["healthState"] == "healthy" {
                // The bootstrap start future releases the operation gate just after
                // the final health transition is published.
                sleep(Duration::from_millis(100)).await;
                return;
            }
        }
        assert!(Instant::now() < deadline, "gateway did not become healthy");
        sleep(Duration::from_millis(50)).await;
    }
}

async fn get_configuration(supervisor: &RunningSupervisor) -> reqwest::Response {
    get_service_configuration(supervisor, "gateway").await
}

async fn get_service_configuration(
    supervisor: &RunningSupervisor,
    service: &str,
) -> reqwest::Response {
    client()
        .get(format!(
            "http://127.0.0.1:{}/v1/services/{service}/configuration",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap()
}

async fn wait_for_rollback_audit(supervisor: &RunningSupervisor, operation_id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let audit: Value = client()
            .get(format!(
                "http://127.0.0.1:{}/v1/services/gateway/audit?action=rollback&outcome=succeeded&operationId={operation_id}",
                supervisor.port()
            ))
            .bearer_auth(supervisor.token())
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if audit["items"]
            .as_array()
            .is_some_and(|items| items.len() == 1)
        {
            return audit;
        }
        assert!(
            Instant::now() < deadline,
            "rollback Audit Entry was not persisted: {audit}"
        );
        sleep(Duration::from_millis(25)).await;
    }
}

async fn put_configuration(supervisor: &RunningSupervisor, body: Value) -> reqwest::Response {
    put_service_configuration(supervisor, "gateway", body).await
}

async fn put_service_configuration(
    supervisor: &RunningSupervisor,
    service: &str,
    body: Value,
) -> reqwest::Response {
    client()
        .put(format!(
            "http://127.0.0.1:{}/v1/services/{service}/configuration",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn configuration_api_rejects_unknown_and_partial_fields_then_saves_complete_pending_revision()
{
    let supervisor = RunningSupervisor::start();
    wait_for_gateway(&supervisor).await;
    let initial = get_configuration(&supervisor).await;
    assert_eq!(initial.status(), reqwest::StatusCode::OK);
    let initial: Value = initial.json().await.unwrap();
    let initial_port = initial["active"]["gateway"]["port"].as_u64().unwrap();
    let candidate_port = free_port();

    let unknown = put_configuration(
        &supervisor,
        json!({
            "port": candidate_port,
            "dataDirectory": "C:\\Temp\\candidate",
            "arguments": ["--arbitrary"]
        }),
    )
    .await;
    assert_eq!(unknown.status(), reqwest::StatusCode::BAD_REQUEST);
    let unknown: Value = unknown.json().await.unwrap();
    assert_eq!(unknown["error"]["code"], "invalid_configuration");

    let partial = put_configuration(&supervisor, json!({ "port": candidate_port })).await;
    assert_eq!(partial.status(), reqwest::StatusCode::BAD_REQUEST);
    let partial: Value = partial.json().await.unwrap();
    assert_eq!(partial["error"]["code"], "invalid_configuration");

    let saved = put_configuration(
        &supervisor,
        json!({
            "port": candidate_port,
            "dataDirectory": "C:\\Temp\\gpt-remote-candidate"
        }),
    )
    .await;
    assert_eq!(saved.status(), reqwest::StatusCode::OK);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["pending"]["gateway"]["port"], candidate_port);
    assert_eq!(saved["active"]["gateway"]["port"], initial_port);
    assert_eq!(saved["restartRequired"], true);

    let persisted = get_configuration(&supervisor).await;
    let persisted: Value = persisted.json().await.unwrap();
    assert_eq!(persisted["pending"]["gateway"]["port"], candidate_port);
    assert_eq!(persisted["active"]["gateway"]["port"], initial_port);
}

#[tokio::test]
async fn global_settings_api_rejects_public_lan_address_and_persists_only_allowlisted_fields() {
    let supervisor = RunningSupervisor::start();
    let client = client();
    let base = format!("http://127.0.0.1:{}/v1/settings", supervisor.port());

    let unknown = client
        .put(&base)
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "healthIntervalSeconds": 5,
            "logRetentionDays": 7,
            "lanAddress": "192.168.1.20",
            "supervisorLoginStart": true,
            "operationsAppLoginStart": false,
            "environment": {"ARBITRARY": "value"}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), reqwest::StatusCode::BAD_REQUEST);

    let public = client
        .put(&base)
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 3,
            "lanAddress": "8.8.8.8",
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(public.status(), reqwest::StatusCode::BAD_REQUEST);
    let public: Value = public.json().await.unwrap();
    assert_eq!(public["error"]["code"], "invalid_configuration");

    let saved = client
        .put(&base)
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 3,
            "lanAddress": "192.168.1.20",
            "supervisorLoginStart": false,
            "operationsAppLoginStart": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), reqwest::StatusCode::OK);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["revision"], 2);
    assert_eq!(saved["settings"]["healthIntervalSeconds"], 30);
    assert_eq!(saved["settings"]["lanAddress"], "192.168.1.20");
    assert_eq!(saved["settings"]["operationsAppLoginStart"], true);
    assert_eq!(saved["effects"]["healthInterval"]["status"], "unsupported");
    assert_eq!(saved["effects"]["logRetention"]["status"], "applied");
    assert!(
        saved["effects"]["logRetention"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("3 days"))
    );

    let persisted: Value = client
        .get(&base)
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(persisted, saved);
}

async fn submit_operation(
    supervisor: &RunningSupervisor,
    client_operation_id: &str,
    action: &str,
) -> Value {
    let response = client()
        .post(format!(
            "http://127.0.0.1:{}/v1/services/gateway/operations",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({
            "clientOperationId": client_operation_id,
            "action": action,
            "confirmation": "gateway",
        }))
        .send()
        .await
        .expect("submit operation");
    assert_eq!(response.status(), reqwest::StatusCode::ACCEPTED);
    response.json().await.expect("operation JSON")
}

async fn wait_for_terminal_operation(supervisor: &RunningSupervisor, operation: &Value) -> Value {
    let operation_id = operation["id"].as_str().expect("operation ID");
    for _ in 0..240 {
        let response = client()
            .get(format!(
                "http://127.0.0.1:{}/v1/operations/{operation_id}",
                supervisor.port()
            ))
            .bearer_auth(supervisor.token())
            .header(PROTOCOL_HEADER, "1")
            .send()
            .await
            .expect("GET operation");
        let body: Value = response.json().await.expect("operation state");
        if matches!(
            body["status"].as_str(),
            Some("succeeded" | "failed" | "cancelled" | "stop-timed-out")
        ) {
            return body;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("operation did not reach a terminal state");
}

fn read_launch(data_dir: &Path) -> Value {
    let path = data_dir.join("gateway-fixture-launch.json");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(contents) = fs::read(&path)
            && let Ok(value) = serde_json::from_slice::<Value>(&contents)
        {
            return value;
        }
        assert!(Instant::now() < deadline, "fixture launch not written");
        thread::sleep(Duration::from_millis(25));
    }
}

#[tokio::test]
async fn restart_applies_pending_configuration_and_promotes_last_known_good() {
    let supervisor = RunningSupervisor::start();
    wait_for_gateway(&supervisor).await;
    let initial: Value = get_configuration(&supervisor).await.json().await.unwrap();
    let initial_port = initial["active"]["gateway"]["port"].as_u64().unwrap();

    let candidate_port = free_port();
    let candidate_data = supervisor
        .gateway_data_dir
        .parent()
        .unwrap()
        .join("successfully-applied-gateway-data");
    let saved = put_configuration(
        &supervisor,
        json!({
            "port": candidate_port,
            "dataDirectory": candidate_data.display().to_string()
        }),
    )
    .await;
    assert_eq!(saved.status(), reqwest::StatusCode::OK);

    let operation = submit_operation(&supervisor, "apply-config-success-001", "restart").await;
    let applied = wait_for_terminal_operation(&supervisor, &operation).await;
    assert_eq!(applied["status"], "succeeded", "{applied}");

    let configuration: Value = get_configuration(&supervisor).await.json().await.unwrap();
    assert!(configuration["pending"].is_null());
    assert_eq!(
        configuration["active"]["gateway"]["port"], candidate_port,
        "initial port was {initial_port}"
    );
    assert_eq!(configuration["applied"]["gateway"]["port"], candidate_port);
    assert_eq!(
        configuration["lastKnownGood"]["gateway"]["port"],
        candidate_port
    );
    assert_eq!(configuration["restartRequired"], false);
    assert_eq!(configuration["rollbackAvailable"], false);
    assert!(configuration["failedAttempt"].is_null());
    assert_eq!(
        read_launch(&candidate_data)["port"].as_u64().unwrap(),
        u64::from(candidate_port)
    );
}

#[tokio::test]
async fn restart_applies_pending_configuration_retains_failed_health_and_rolls_back_explicitly() {
    let supervisor = RunningSupervisor::start();
    wait_for_gateway(&supervisor).await;
    let initial: Value = get_configuration(&supervisor).await.json().await.unwrap();
    let original_port = initial["active"]["gateway"]["port"].as_u64().unwrap() as u16;
    let original_data = initial["active"]["gateway"]["dataDirectory"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        PathBuf::from(&original_data),
        supervisor.gateway_data_dir,
        "fixture launch data directory should match seeded configuration"
    );

    let candidate_port = free_port();
    let candidate_data = supervisor
        .gateway_data_dir
        .parent()
        .unwrap()
        .join("configured-gateway-data");
    let saved = put_configuration(
        &supervisor,
        json!({
            "port": candidate_port,
            "dataDirectory": candidate_data.display().to_string()
        }),
    )
    .await;
    assert_eq!(saved.status(), reqwest::StatusCode::OK);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["restartRequired"], true);

    supervisor.set_fixture_mode("not-ok");
    let operation = submit_operation(&supervisor, "apply-config-001", "restart").await;
    let failed = wait_for_terminal_operation(&supervisor, &operation).await;
    assert_eq!(failed["status"], "failed", "{failed}");

    let failed_configuration: Value = get_configuration(&supervisor).await.json().await.unwrap();
    assert_eq!(
        failed_configuration["active"]["gateway"]["port"],
        candidate_port
    );
    assert_eq!(
        failed_configuration["pending"]["gateway"]["port"],
        candidate_port
    );
    assert_eq!(
        failed_configuration["applied"]["gateway"]["port"],
        original_port
    );
    assert_eq!(
        failed_configuration["lastKnownGood"]["gateway"]["port"],
        original_port
    );
    assert_eq!(failed_configuration["restartRequired"], false);
    assert_eq!(failed_configuration["rollbackAvailable"], true);
    assert_eq!(failed_configuration["failedAttempt"]["status"], "failed");
    assert_eq!(
        failed_configuration["failedAttempt"]["failureCategory"],
        "gateway_invalid_response"
    );
    assert_eq!(
        read_launch(&candidate_data)["port"].as_u64().unwrap(),
        u64::from(candidate_port)
    );

    supervisor.set_fixture_mode("healthy");
    let rollback = submit_operation(&supervisor, "rollback-config-001", "rollback").await;
    let rolled_back = wait_for_terminal_operation(&supervisor, &rollback).await;
    assert_eq!(rolled_back["status"], "succeeded", "{rolled_back}");

    let operation_id = rolled_back["id"].as_str().unwrap();
    let audit = wait_for_rollback_audit(&supervisor, operation_id).await;
    assert_eq!(audit["items"][0]["action"], "rollback");
    assert_eq!(audit["items"][0]["severity"], "high");
    assert_eq!(audit["items"][0]["operationId"], operation_id);

    let recovered: Value = get_configuration(&supervisor).await.json().await.unwrap();
    assert!(recovered["pending"].is_null());
    assert_eq!(recovered["active"]["gateway"]["port"], original_port);
    assert_eq!(recovered["applied"]["gateway"]["port"], original_port);
    assert_eq!(recovered["lastKnownGood"]["gateway"]["port"], original_port);
    assert_eq!(recovered["restartRequired"], false);
    assert_eq!(recovered["rollbackAvailable"], false);
    assert!(recovered["failedAttempt"].is_null());
    assert_eq!(
        read_launch(Path::new(&original_data))["port"]
            .as_u64()
            .unwrap(),
        u64::from(original_port)
    );
}

#[tokio::test]
async fn host_agent_configuration_accepts_only_display_name_and_existing_codex_path() {
    let supervisor = RunningSupervisor::start();
    let initial = get_service_configuration(&supervisor, "host-agent").await;
    assert_eq!(initial.status(), reqwest::StatusCode::OK);
    let initial: Value = initial.json().await.unwrap();
    assert_eq!(initial["serviceId"], "host-agent");
    assert_eq!(initial["active"]["serviceId"], "host-agent");
    let codex_path = std::env::current_exe()
        .expect("test executable path")
        .display()
        .to_string();

    let unknown = put_service_configuration(
        &supervisor,
        "host-agent",
        json!({
            "displayName": "Owner desktop",
            "codexCliPath": codex_path,
            "arguments": ["--arbitrary"]
        }),
    )
    .await;
    assert_eq!(unknown.status(), reqwest::StatusCode::BAD_REQUEST);
    let unknown: Value = unknown.json().await.unwrap();
    assert_eq!(unknown["error"]["code"], "invalid_configuration");

    let valid = put_service_configuration(
        &supervisor,
        "host-agent",
        json!({
            "displayName": "Owner desktop",
            "codexCliPath": codex_path
        }),
    )
    .await;
    assert_eq!(valid.status(), reqwest::StatusCode::OK);
    let valid: Value = valid.json().await.unwrap();
    assert_eq!(
        valid["pending"]["hostAgent"]["displayName"],
        "Owner desktop"
    );
    assert_eq!(valid["pending"]["hostAgent"]["codexCliPath"], codex_path);
}

async fn get_gateway_password(supervisor: &RunningSupervisor) -> reqwest::Response {
    client()
        .get(format!(
            "http://127.0.0.1:{}/v1/gateway/password",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .send()
        .await
        .unwrap()
}

async fn put_gateway_password(
    supervisor: &RunningSupervisor,
    new_password: &str,
) -> reqwest::Response {
    client()
        .put(format!(
            "http://127.0.0.1:{}/v1/gateway/password",
            supervisor.port()
        ))
        .bearer_auth(supervisor.token())
        .header(PROTOCOL_HEADER, "1")
        .json(&json!({ "newPassword": new_password }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn gateway_password_is_only_a_bounded_local_operation() {
    let supervisor = RunningSupervisor::start();

    let initial = get_gateway_password(&supervisor).await;
    assert_eq!(initial.status(), reqwest::StatusCode::OK);
    let initial: Value = initial.json().await.unwrap();
    assert_eq!(initial, json!({ "configured": false, "password": null }));

    let initial_set = put_gateway_password(&supervisor, "first-owner-password").await;
    assert_eq!(initial_set.status(), reqwest::StatusCode::OK);
    let initial_set: Value = initial_set.json().await.unwrap();
    assert_eq!(
        initial_set,
        json!({ "configured": true, "password": "first-owner-password" })
    );

    let configured = get_gateway_password(&supervisor).await;
    assert_eq!(configured.status(), reqwest::StatusCode::OK);
    let configured: Value = configured.json().await.unwrap();
    assert_eq!(
        configured,
        json!({ "configured": true, "password": "first-owner-password" })
    );

    let updated = put_gateway_password(&supervisor, "second-owner-password").await;
    assert_eq!(updated.status(), reqwest::StatusCode::OK);
    let updated: Value = updated.json().await.unwrap();
    assert_eq!(
        updated,
        json!({ "configured": true, "password": "second-owner-password" })
    );
}
