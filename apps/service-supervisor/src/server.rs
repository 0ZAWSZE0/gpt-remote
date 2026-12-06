use crate::config::SupervisorConfig;
use crate::configuration::{parse_global_settings, parse_service_configuration};
use crate::control::{ControlAction, start_control_server_for_runtime};
use crate::coordinator::{OperationRejection, ServiceRuntimeCoordinator, SubmittedOperation};
use crate::definition::ServiceDefinition;
use crate::descriptor::DescriptorGuard;
use crate::gateway_password::{GatewayPasswordRuntime, GatewayPasswordRuntimeError};
use crate::instance::InstanceGuard;
use crate::network_readiness::{
    NetworkReadinessError, NetworkReadinessRuntime, PowerShellPreflight,
};
use crate::notifications::NotificationDispatcher;
use crate::observation::ObservationStore;
use crate::operations_contract::{
    ApiError, AuditOutcome, AuditSeverity, ErrorEnvelope, EventEnvelope, EventSeverity, EventType,
    FailureCategory, GATEWAY_PASSWORD_PATH, GatewayConfiguration, GatewayPasswordUpdateRequest,
    GlobalSettings, HostAgentConfiguration, LifecycleState, OperationAction,
    OperationCancelRequest, PROTOCOL_MAJOR, PROTOCOL_MAJOR_HEADER, PROTOCOL_VERSION,
    ServiceEventKind, ServiceId, ServiceOperationRequest, SessionDescriptor, SessionHandshake,
    StackChoiceRequest,
};
use crate::persistence::{AuditEntryQuery, LogExcerptQuery, ServiceEventQuery, StateStore};
use crate::runtime::RuntimeTasks;
use crate::settings::{EffectiveHealthSchedule, HealthSchedule, SettingsRuntime};
use crate::stack::SubmittedStackOperation;
use crate::task_scheduler::{
    TaskSchedulerPort, TaskSpec, WindowsTaskScheduler, cleanup_retired_supervisor_task,
};
use anyhow::{Context, Result};
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, ORIGIN};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{SecondsFormat, Utc};
use futures_util::{SinkExt, StreamExt};
use rand::RngCore;
use rand::rngs::OsRng;
use serde::Deserialize;
use serde_json::Value;
use std::net::{Ipv4Addr, TcpListener as StdTcpListener};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Clone)]
struct ApiState {
    token: Arc<str>,
    handshake: SessionHandshake,
    observations: ObservationStore,
    runtime: ServiceRuntimeCoordinator,
    settings: SettingsRuntime,
    network_readiness: NetworkReadinessRuntime,
    state_store: StateStore,
    gateway_password: GatewayPasswordRuntime,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
}

#[derive(Deserialize)]
struct EventsQuery {
    after: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServiceEventHistoryQuery {
    after: Option<u64>,
    limit: Option<usize>,
    severity: Option<EventSeverity>,
    failure_category: Option<FailureCategory>,
    kind: Option<ServiceEventKind>,
    operation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditHistoryQuery {
    after: Option<u64>,
    limit: Option<usize>,
    severity: Option<AuditSeverity>,
    outcome: Option<AuditOutcome>,
    action: Option<OperationAction>,
    operation_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LogHistoryQuery {
    after: Option<u64>,
    limit: Option<usize>,
    max_bytes: Option<usize>,
}

pub async fn run(config: SupervisorConfig) -> Result<()> {
    let _instance = InstanceGuard::acquire(&config.runtime_dir)?;
    let state_store = StateStore::open(&config.data_dir)?;
    state_store.fail_interrupted_stack_operations()?;
    state_store.fail_interrupted_service_operations()?;
    bootstrap_configuration(&config, &state_store)?;
    state_store.mark_interrupted_configuration_attempts()?;
    let health_schedule = HealthSchedule::from_config(
        EffectiveHealthSchedule {
            probe_interval: config.health.interval,
            stale_after: config.health.stale_after,
        },
        config.health.timeout,
        config.health.stale_after,
    );
    match TaskSpec::production() {
        Ok(spec) => {
            let scheduler = WindowsTaskScheduler::new(spec);
            match cleanup_retired_supervisor_task(&scheduler) {
                Ok(true) => {
                    info!("Removed retired Service Supervisor Task Scheduler logon task");
                }
                Ok(false) => {}
                Err(error) => {
                    warn!(%error, "Failed to clean up retired Service Supervisor login task");
                }
            }
        }
        Err(error) => {
            warn!(%error, "Supervisor login task cleanup skipped");
        }
    }
    let supervisor_task: Option<Arc<dyn TaskSchedulerPort>> = None;
    let operations_app_task = match TaskSpec::operations_app_production() {
        Ok(spec) => Some(Arc::new(WindowsTaskScheduler::new(spec)) as Arc<dyn TaskSchedulerPort>),
        Err(error) => {
            warn!(%error, "Operations App login task adapter is unavailable");
            None
        }
    };
    let settings = if std::env::var_os("GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS").is_some() {
        SettingsRuntime::new_with_external_health_override(
            state_store.clone(),
            health_schedule.clone(),
            supervisor_task,
            operations_app_task,
        )?
    } else {
        SettingsRuntime::new(
            state_store.clone(),
            health_schedule.clone(),
            supervisor_task,
            operations_app_task,
        )?
    };
    state_store.mark_interrupted_notifications_unknown(
        u64::try_from(Utc::now().timestamp_millis().max(0)).unwrap_or_default(),
    )?;
    let notification_dispatcher = Arc::new(NotificationDispatcher::production(state_store.clone()));

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .context("bind Service Supervisor to a random loopback port")?;
    let address = listener
        .local_addr()
        .context("read Service Supervisor loopback address")?;

    let token = generate_session_token();
    let started_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let descriptor = SessionDescriptor {
        protocol_version: PROTOCOL_VERSION.to_string(),
        protocol_major: PROTOCOL_MAJOR,
        instance_id: Uuid::new_v4().to_string(),
        pid: std::process::id(),
        port: address.port(),
        token: token.clone(),
        started_at: started_at.clone(),
    };
    let _descriptor = DescriptorGuard::publish(&config.runtime_dir, &descriptor)?;
    let (_control_server, control_actions) =
        start_control_server_for_runtime(descriptor.instance_id.clone(), &config.runtime_dir)?;

    let handshake = SessionHandshake {
        protocol_version: descriptor.protocol_version.clone(),
        protocol_major: descriptor.protocol_major,
        instance_id: descriptor.instance_id.clone(),
        supervisor_version: env!("CARGO_PKG_VERSION").to_string(),
        pid: descriptor.pid,
        started_at: descriptor.started_at.clone(),
    };
    let host_management_port = match config.host_agent.management_port {
        Some(port) => port,
        None => free_loopback_port()?,
    };
    let host_management_token = generate_session_token();
    state_store.register_redaction_secrets([token.as_str(), host_management_token.as_str()]);
    let observations = ObservationStore::try_with_state_and_notifications(
        vec![
            ServiceDefinition::gateway(&config),
            ServiceDefinition::host_agent(&config, host_management_port, &host_management_token),
            ServiceDefinition::observed_app_server(),
        ],
        state_store.clone(),
        notification_dispatcher,
    )?;
    observations.load_stack_operations(state_store.stack_operations()?);
    observations.load_service_operations(state_store.service_operations()?);
    let network_readiness = NetworkReadinessRuntime::new(
        state_store.clone(),
        observations.clone(),
        Arc::new(PowerShellPreflight::production()),
    );
    let runtime = ServiceRuntimeCoordinator::start(
        &config,
        observations.clone(),
        state_store.clone(),
        host_management_port,
        &host_management_token,
        health_schedule,
    );
    let gateway_password = GatewayPasswordRuntime::new(
        config.gateway.node_program.clone(),
        config.gateway.password_admin_entrypoint.clone(),
        config.gateway.data_dir.clone(),
    );
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let state = ApiState {
        token: Arc::from(token),
        handshake,
        observations: observations.clone(),
        runtime: runtime.clone(),
        settings,
        network_readiness,
        state_store: state_store.clone(),
        gateway_password,
        shutdown_rx,
    };
    let router = router(state);
    let runtime_tasks = RuntimeTasks::start(
        &config,
        observations,
        state_store,
        runtime.gateway_runtime(),
        runtime.host_agent_runtime(),
    )
    .await;

    info!(
        address = %address,
        descriptor = %config.runtime_dir.join(crate::descriptor::DESCRIPTOR_FILE_NAME).display(),
        "Service Supervisor listening"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal(control_actions, shutdown_tx))
        .await
        .context("serve Service Supervisor API")?;

    drop(runtime_tasks);
    runtime.shutdown_managed_stack().await;

    Ok(())
}

fn router(state: ApiState) -> Router {
    Router::new()
        .route("/v1/session", get(get_session))
        .route("/v1/services", get(get_services))
        .route("/v1/services/{id}", get(get_service))
        .route(
            "/v1/services/{id}/operations",
            post(submit_service_operation),
        )
        .route("/v1/operations/{id}", get(get_operation))
        .route("/v1/operations/{id}/cancel", post(cancel_operation))
        .route("/v1/operations/{id}/choice", post(choose_stack_operation))
        .route("/v1/stack/operations", post(submit_stack_operation))
        .route(
            "/v1/services/{id}/configuration",
            get(get_service_configuration).put(put_service_configuration),
        )
        .route(
            "/v1/settings",
            get(get_global_settings).put(put_global_settings),
        )
        .route(
            GATEWAY_PASSWORD_PATH,
            get(get_gateway_password).put(put_gateway_password),
        )
        .route("/v1/network-readiness/check", post(check_network_readiness))
        .route(
            "/v1/network-readiness/latest",
            get(get_latest_network_readiness),
        )
        .route("/v1/services/{id}/events", get(get_service_events))
        .route("/v1/services/{id}/audit", get(get_audit_entries))
        .route("/v1/services/{id}/logs", get(get_service_logs))
        .route("/v1/events", get(events_socket))
        .fallback(not_found)
        .with_state(state.clone())
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn_with_state(state, authorize))
}

async fn authorize(State(state): State<ApiState>, request: Request, next: Next) -> Response {
    if request.headers().contains_key(ORIGIN) {
        return error_response(
            StatusCode::FORBIDDEN,
            "not_authorized",
            "Browser Origin requests are not authorized.",
            Some("Open the Operations App instead of a browser page."),
        );
    }

    let supplied_token = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));

    let authorized = supplied_token
        .map(|supplied| bool::from(supplied.as_bytes().ct_eq(state.token.as_bytes())))
        .unwrap_or(false);
    if !authorized {
        return error_response(
            StatusCode::UNAUTHORIZED,
            "not_authorized",
            "A valid Supervisor session bearer token is required.",
            Some("Restart the Service Supervisor and retry from the Operations App."),
        );
    }

    let compatible_major = request
        .headers()
        .get(PROTOCOL_MAJOR_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u16>().ok())
        == Some(PROTOCOL_MAJOR);
    if !compatible_major {
        return error_response(
            StatusCode::UPGRADE_REQUIRED,
            "protocol_incompatible",
            "The Service Supervisor does not support this operations protocol major.",
            Some("Install matching Operations App and Service Supervisor versions."),
        );
    }

    next.run(request).await
}

async fn get_session(State(state): State<ApiState>) -> Response {
    json_no_store(state.handshake)
}

async fn get_services(State(state): State<ApiState>) -> Response {
    json_no_store(state.observations.snapshot())
}

async fn get_service(Path(id): Path<String>, State(state): State<ApiState>) -> Response {
    let service_id = match parse_service_id(&id) {
        Some(service_id) => service_id,
        None => {
            return error_response(
                StatusCode::NOT_FOUND,
                "service_not_found",
                "The requested Managed Service does not exist.",
                Some("Use a Managed Service ID from GET /v1/services."),
            );
        }
    };
    match state.observations.service(service_id) {
        Some(observation) => json_no_store(observation),
        None => error_response(
            StatusCode::NOT_FOUND,
            "service_not_found",
            "The requested Managed Service is not currently registered.",
            Some("Refresh the Service Tree and retry."),
        ),
    }
}

async fn get_service_configuration(
    Path(id): Path<String>,
    State(state): State<ApiState>,
) -> Response {
    let Some(service_id) = parse_service_id(&id) else {
        return error_response(
            StatusCode::NOT_FOUND,
            "service_not_found",
            "The requested Managed Service does not exist.",
            Some("Use a Managed Service ID from GET /v1/services."),
        );
    };
    if service_id == ServiceId::CodexAppServer {
        return error_response(
            StatusCode::BAD_REQUEST,
            "operation_not_supported",
            "Codex app-server has no independent Service Configuration.",
            Some("Edit the Host Agent Codex CLI path instead."),
        );
    }
    let runtime = match service_id {
        ServiceId::Gateway => state.runtime.gateway_runtime(),
        ServiceId::HostAgent => state.runtime.host_agent_runtime(),
        ServiceId::CodexAppServer => unreachable!("app-server configuration handled above"),
    };
    match runtime.configuration_state(service_id, service_is_live(&state, service_id)) {
        Ok(configuration) => json_no_store(configuration),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Could not read Service Configuration: {error:#}"),
            Some("Restart the Service Supervisor and retry."),
        ),
    }
}

async fn put_service_configuration(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    request: Result<Json<Value>, JsonRejection>,
) -> Response {
    let Some(service_id) = parse_service_id(&id) else {
        return error_response(
            StatusCode::NOT_FOUND,
            "service_not_found",
            "The requested Managed Service does not exist.",
            Some("Use a Managed Service ID from GET /v1/services."),
        );
    };
    if service_id == ServiceId::CodexAppServer {
        return error_response(
            StatusCode::BAD_REQUEST,
            "operation_not_supported",
            "Codex app-server has no independent Service Configuration.",
            Some("Edit the Host Agent Codex CLI path instead."),
        );
    }
    if state
        .observations
        .service(service_id)
        .is_some_and(|observation| observation.current_operation_id.is_some())
    {
        return error_response(
            StatusCode::CONFLICT,
            "operation_in_progress",
            "Configuration cannot be changed while a Service Operation is in progress.",
            Some("Wait for the current operation to finish, refresh, and retry."),
        );
    }
    let Json(value) = match request {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_configuration",
                "The Service Configuration request body is not valid JSON.",
                Some("Use only the documented Service Configuration fields and retry."),
            );
        }
    };
    let configuration = match parse_service_configuration(service_id, value) {
        Ok(configuration) => configuration,
        Err(error) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_configuration",
                &error.message,
                Some(error.remediation),
            );
        }
    };
    let runtime = match service_id {
        ServiceId::Gateway => state.runtime.gateway_runtime(),
        ServiceId::HostAgent => state.runtime.host_agent_runtime(),
        ServiceId::CodexAppServer => unreachable!("app-server configuration handled above"),
    };
    match runtime.save_pending_configuration(configuration, service_is_live(&state, service_id)) {
        Ok(configuration) => json_no_store(configuration),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Could not persist Pending Configuration: {error:#}"),
            Some("Restart the Service Supervisor and retry."),
        ),
    }
}

async fn get_global_settings(State(state): State<ApiState>) -> Response {
    let runtime = state.settings.clone();
    match tokio::task::spawn_blocking(move || runtime.get()).await {
        Ok(Ok(settings)) => json_no_store(settings),
        Ok(Err(error)) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Could not read global settings: {error:#}"),
            Some("Restart the Service Supervisor and retry."),
        ),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Global settings worker failed: {error}"),
            Some("Restart the Service Supervisor and retry."),
        ),
    }
}

async fn put_global_settings(
    State(state): State<ApiState>,
    request: Result<Json<Value>, JsonRejection>,
) -> Response {
    let Json(value) = match request {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_configuration",
                "The global settings request body is not valid JSON.",
                Some("Use only the documented global setting fields and retry."),
            );
        }
    };
    let settings = match parse_global_settings(value) {
        Ok(settings) => settings,
        Err(error) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_configuration",
                &error.message,
                Some(error.remediation),
            );
        }
    };
    let runtime = state.settings.clone();
    match tokio::task::spawn_blocking(move || runtime.save(settings)).await {
        Ok(Ok(settings)) => json_no_store(settings),
        Ok(Err(error)) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Could not persist global settings: {error:#}"),
            Some("Restart the Service Supervisor and retry."),
        ),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_configuration",
            &format!("Global settings worker failed: {error}"),
            Some("Restart the Service Supervisor and retry."),
        ),
    }
}

async fn get_gateway_password(State(state): State<ApiState>) -> Response {
    let data_dir = match gateway_password_data_dir(&state) {
        Ok(data_dir) => data_dir,
        Err(error) => {
            tracing::error!(%error, "Gateway password data directory lookup failed");
            return gateway_password_error_response(GatewayPasswordRuntimeError {
                code: "gateway_password_unavailable",
                message: "The Gateway password database is unavailable.",
                unavailable: true,
            });
        }
    };
    match state.gateway_password.status(&data_dir).await {
        Ok(status) => json_no_store(status),
        Err(error) => gateway_password_error_response(error),
    }
}

async fn put_gateway_password(
    State(state): State<ApiState>,
    request: Result<Json<Value>, JsonRejection>,
) -> Response {
    let Json(value) = match request {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_password_payload",
                "The password update request body is not valid JSON.",
                Some("Use a newPassword value from 8 to 256 characters and retry."),
            );
        }
    };
    let request = match serde_json::from_value::<GatewayPasswordUpdateRequest>(value) {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_password_payload",
                "The password update request is invalid.",
                Some("Use a new password from 8 to 256 characters."),
            );
        }
    };
    let new_length = request.new_password.chars().count();
    if new_length < 8 {
        return error_response(
            StatusCode::BAD_REQUEST,
            "password_too_short",
            "Use at least 8 characters.",
            Some("Choose a longer Web login password and retry."),
        );
    }
    if new_length > 256 {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_password_payload",
            "A password field is too long.",
            Some("Use a new password from 8 to 256 characters."),
        );
    }
    let data_dir = match gateway_password_data_dir(&state) {
        Ok(data_dir) => data_dir,
        Err(error) => {
            tracing::error!(%error, "Gateway password data directory lookup failed");
            return gateway_password_error_response(GatewayPasswordRuntimeError {
                code: "gateway_password_unavailable",
                message: "The Gateway password database is unavailable.",
                unavailable: true,
            });
        }
    };
    match state.gateway_password.update(&data_dir, &request).await {
        Ok(status) => json_no_store(status),
        Err(error) => gateway_password_error_response(error),
    }
}

fn gateway_password_data_dir(state: &ApiState) -> Result<std::path::PathBuf> {
    let active = state
        .state_store
        .active_configuration(ServiceId::Gateway)?
        .and_then(|revision| revision.gateway)
        .map(|configuration| std::path::PathBuf::from(configuration.data_directory));
    Ok(state.gateway_password.effective_data_dir(active))
}

fn gateway_password_error_response(error: GatewayPasswordRuntimeError) -> Response {
    let status = if error.unavailable {
        StatusCode::SERVICE_UNAVAILABLE
    } else if matches!(
        error.code,
        "invalid_password_payload" | "invalid_current_password" | "password_too_short"
    ) {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let remediation = if error.unavailable {
        "Confirm the installed Gateway helper is present, then restart the Service Supervisor and retry."
    } else if error.code == "password_too_short" {
        "Choose a new password with at least 8 characters."
    } else {
        "Check the password field, then retry."
    };
    error_response(status, error.code, error.message, Some(remediation))
}

async fn check_network_readiness(State(state): State<ApiState>) -> Response {
    let runtime = state.network_readiness.clone();
    match runtime.check().await {
        Ok(result) => json_no_store(result),
        Err(error) => network_readiness_error_response(error),
    }
}

async fn get_latest_network_readiness(State(state): State<ApiState>) -> Response {
    match state.network_readiness.latest() {
        Ok(result) => json_no_store(result),
        Err(error) => network_readiness_error_response(error),
    }
}

fn network_readiness_error_response(error: NetworkReadinessError) -> Response {
    error_response(
        if error.unavailable {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::BAD_REQUEST
        },
        error.code,
        &error.message,
        Some(error.remediation),
    )
}

async fn submit_service_operation(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    request: Result<Json<ServiceOperationRequest>, JsonRejection>,
) -> Response {
    let Json(request) = match request {
        Ok(request) => request,
        Err(_rejection) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_operation",
                "The Service Operation request body is invalid.",
                Some("Use the ServiceOperationRequest schema and retry."),
            );
        }
    };
    let Some(service_id) = parse_service_id(&id) else {
        return error_response(
            StatusCode::NOT_FOUND,
            "service_not_found",
            "The requested Managed Service does not exist.",
            Some("Use a Managed Service ID from GET /v1/services."),
        );
    };
    if !valid_client_operation_id(&request.client_operation_id) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_operation",
            "clientOperationId must be 1-128 ASCII letters, digits, '.', '_', ':' or '-'.",
            Some("Generate a new client operation ID and retry."),
        );
    }
    if let Some(response) = validate_confirmation(service_id, &request) {
        return response;
    }
    match state
        .runtime
        .submit_operation(
            service_id,
            &request.client_operation_id,
            request.action,
            request.confirmation.as_deref(),
        )
        .await
    {
        Ok(SubmittedOperation::Accepted(operation)) => {
            json_no_store_status(StatusCode::ACCEPTED, operation)
        }
        Ok(SubmittedOperation::Duplicate(operation)) => json_no_store(operation),
        Err(rejection) => operation_rejection_response(rejection),
    }
}

async fn submit_stack_operation(
    State(state): State<ApiState>,
    request: Result<Json<ServiceOperationRequest>, JsonRejection>,
) -> Response {
    let Json(request) = match request {
        Ok(request) => request,
        Err(_rejection) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_operation",
                "The Stack Operation request body is invalid.",
                Some("Use the ServiceOperationRequest schema and retry."),
            );
        }
    };
    if !valid_client_operation_id(&request.client_operation_id) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_operation",
            "clientOperationId must be 1-128 ASCII letters, digits, '.', '_', ':' or '-'.",
            Some("Generate a new client operation ID and retry."),
        );
    }
    match state
        .runtime
        .submit_stack_operation(
            &request.client_operation_id,
            request.action,
            request.confirmation.as_deref(),
        )
        .await
    {
        Ok(SubmittedStackOperation::Accepted(operation)) => {
            json_no_store_status(StatusCode::ACCEPTED, operation)
        }
        Ok(SubmittedStackOperation::Duplicate(operation)) => json_no_store(operation),
        Err(rejection) => operation_rejection_response(rejection),
    }
}

async fn choose_stack_operation(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    request: Result<Json<StackChoiceRequest>, JsonRejection>,
) -> Response {
    let Json(request) = match request {
        Ok(request) => request,
        Err(_rejection) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_operation",
                "The Stack Operation choice body is invalid.",
                Some("Use the StackChoiceRequest schema and retry."),
            );
        }
    };
    match state
        .runtime
        .choose_stack_operation(&id, request.choice, &request.confirmation)
        .await
    {
        Ok(operation) => json_no_store(operation),
        Err(rejection) => stack_operation_rejection_response(rejection),
    }
}

async fn get_operation(Path(id): Path<String>, State(state): State<ApiState>) -> Response {
    match state.observations.operation(&id) {
        Some(operation) => json_no_store(operation),
        None => error_response(
            StatusCode::NOT_FOUND,
            "stale_operation",
            "The requested Service Operation is not available in this Supervisor session.",
            Some("Refresh the Service Tree and submit a new operation if needed."),
        ),
    }
}

async fn cancel_operation(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    request: Result<Json<OperationCancelRequest>, JsonRejection>,
) -> Response {
    if request.is_err() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_operation",
            "The cancel request body is invalid.",
            Some("Send an empty JSON object and retry."),
        );
    }
    match state.runtime.cancel_operation(&id).await {
        Ok(operation) => json_no_store(operation),
        Err(rejection) => operation_rejection_response(rejection),
    }
}

async fn get_service_logs(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    query: Result<Query<LogHistoryQuery>, QueryRejection>,
) -> Response {
    let Some(service_id) = parse_service_id(&id) else {
        return service_not_found_response();
    };
    let Query(query) = match query {
        Ok(query) => query,
        Err(_) => return invalid_log_query_response(),
    };
    let limit = query.limit.unwrap_or(200);
    let max_bytes = query.max_bytes.unwrap_or(65_536);
    if !(1..=1000).contains(&limit) || !(1..=262_144).contains(&max_bytes) {
        return invalid_log_query_response();
    }
    match state.observations.log_excerpts_page(&LogExcerptQuery {
        service_id,
        after: query.after.unwrap_or(0),
        limit,
        max_bytes,
    }) {
        Ok(page) => json_no_store(page),
        Err(error) => history_failure_response(error),
    }
}

fn invalid_log_query_response() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "invalid_operation",
        "Log query bounds are invalid.",
        Some("Use limit 1-1000, maxBytes 1-262144, and a non-negative cursor."),
    )
}

async fn get_service_events(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    query: Result<Query<ServiceEventHistoryQuery>, QueryRejection>,
) -> Response {
    let Some(service_id) = parse_service_id(&id) else {
        return service_not_found_response();
    };
    let Query(query) = match query {
        Ok(query) => query,
        Err(_) => return invalid_history_query_response(),
    };
    let Some(limit) = history_limit(query.limit) else {
        return invalid_history_limit_response();
    };
    let request = ServiceEventQuery {
        service_id,
        after: query.after.unwrap_or(0),
        limit,
        severity: query.severity,
        failure_category: query.failure_category,
        kind: query.kind,
        operation_id: query.operation_id,
    };
    match state.observations.service_events_page(&request) {
        Ok(page) => json_no_store(page),
        Err(error) => history_failure_response(error),
    }
}

async fn get_audit_entries(
    Path(id): Path<String>,
    State(state): State<ApiState>,
    query: Result<Query<AuditHistoryQuery>, QueryRejection>,
) -> Response {
    let Some(service_id) = parse_service_id(&id) else {
        return service_not_found_response();
    };
    let Query(query) = match query {
        Ok(query) => query,
        Err(_) => return invalid_history_query_response(),
    };
    let Some(limit) = history_limit(query.limit) else {
        return invalid_history_limit_response();
    };
    let request = AuditEntryQuery {
        service_id,
        after: query.after.unwrap_or(0),
        limit,
        severity: query.severity,
        outcome: query.outcome,
        action: query.action,
        operation_id: query.operation_id,
    };
    match state.observations.audit_entries_page(&request) {
        Ok(page) => json_no_store(page),
        Err(error) => history_failure_response(error),
    }
}

async fn events_socket(
    websocket: WebSocketUpgrade,
    Query(query): Query<EventsQuery>,
    State(state): State<ApiState>,
) -> Response {
    websocket.on_upgrade(move |socket| stream_events(socket, state, query.after))
}

async fn stream_events(socket: WebSocket, state: ApiState, after: Option<u64>) {
    let (snapshot, _sequence, replay, mut receiver) = state.observations.subscribe(after);
    let snapshot = EventEnvelope {
        protocol_version: PROTOCOL_VERSION.to_string(),
        protocol_major: PROTOCOL_MAJOR,
        sequence: 0,
        event_type: EventType::Snapshot,
        payload: serde_json::to_value(snapshot).expect("serialize Service Tree snapshot"),
    };

    let (mut sender, mut incoming) = socket.split();
    if send_envelope(&mut sender, &snapshot).await.is_err() {
        return;
    }
    for envelope in replay {
        if send_envelope(&mut sender, &envelope).await.is_err() {
            return;
        }
    }

    let outgoing = async move {
        loop {
            match receiver.recv().await {
                Ok(envelope) => {
                    if send_envelope(&mut sender, &envelope).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    };
    let closed = async move {
        while let Some(Ok(message)) = incoming.next().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
    };
    let mut shutdown_rx = state.shutdown_rx.clone();
    tokio::select! {
        _ = outgoing => {}
        _ = closed => {}
        _ = async {
            while !*shutdown_rx.borrow() {
                if shutdown_rx.changed().await.is_err() {
                    break;
                }
            }
        } => {}
    }
}

async fn send_envelope(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    envelope: &EventEnvelope,
) -> Result<(), axum::Error> {
    let encoded = serde_json::to_string(envelope).expect("serialize operations event envelope");
    sender.send(Message::Text(encoded.into())).await
}

async fn not_found() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "invalid_operation",
        "The requested operations endpoint does not exist.",
        Some("Install matching Operations App and Service Supervisor versions."),
    )
}

fn json_no_store<T: serde::Serialize>(body: T) -> Response {
    json_no_store_status(StatusCode::OK, body)
}

fn json_no_store_status<T: serde::Serialize>(status: StatusCode, body: T) -> Response {
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn error_response(
    status: StatusCode,
    code: &str,
    message: &str,
    remediation: Option<&str>,
) -> Response {
    let body = ErrorEnvelope {
        error: ApiError {
            code: code.to_string(),
            message: message.to_string(),
            remediation: remediation.map(str::to_string),
        },
    };
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn history_limit(limit: Option<usize>) -> Option<usize> {
    let limit = limit.unwrap_or(50);
    (1..=200).contains(&limit).then_some(limit)
}

fn invalid_history_limit_response() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "invalid_operation",
        "History limit must be between 1 and 200.",
        Some("Choose a page size between 1 and 200 and retry."),
    )
}

fn invalid_history_query_response() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "invalid_operation",
        "The history query contains an unsupported filter value.",
        Some("Use values from the operations protocol and retry."),
    )
}

fn history_failure_response(error: anyhow::Error) -> Response {
    tracing::error!(%error, "operations history query failed");
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "supervisor_unavailable",
        "The Service Supervisor could not read durable operations history.",
        Some("Retry after confirming the local Supervisor data directory is writable."),
    )
}

fn service_not_found_response() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "service_not_found",
        "The requested Managed Service does not exist.",
        Some("Use a Managed Service ID from GET /v1/services."),
    )
}

fn service_is_live(state: &ApiState, service_id: ServiceId) -> bool {
    state
        .observations
        .service(service_id)
        .is_some_and(|observation| {
            observation.instance_kind.is_some()
                || matches!(
                    observation.lifecycle_state,
                    LifecycleState::Starting | LifecycleState::Running | LifecycleState::Stopping
                )
        })
}

fn bootstrap_configuration(config: &SupervisorConfig, state_store: &StateStore) -> Result<()> {
    let display_name = config
        .host_agent
        .display_name
        .clone()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "GPT Remote Host".to_string());
    let health_interval_seconds = config.health.interval.as_secs().clamp(5, 60) as u16;
    state_store.bootstrap_configuration(
        GatewayConfiguration {
            port: config.gateway.port,
            data_directory: config.gateway.data_dir.display().to_string(),
        },
        HostAgentConfiguration {
            display_name,
            codex_cli_path: config.host_agent.codex_path.display().to_string(),
        },
        GlobalSettings {
            health_interval_seconds,
            log_retention_days: 7,
            lan_address: None,
            supervisor_login_start: true,
            operations_app_login_start: false,
        },
    )
}

fn parse_service_id(value: &str) -> Option<ServiceId> {
    match value {
        "gateway" => Some(ServiceId::Gateway),
        "host-agent" => Some(ServiceId::HostAgent),
        "codex-app-server" => Some(ServiceId::CodexAppServer),
        _ => None,
    }
}

fn valid_client_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

fn validate_confirmation(
    service_id: ServiceId,
    request: &ServiceOperationRequest,
) -> Option<Response> {
    if matches!(
        request.action,
        crate::operations_contract::OperationAction::StartAll
            | crate::operations_contract::OperationAction::StopAll
    ) {
        // The coordinator owns the stable route-specific unsupported-action explanation.
        return None;
    }
    if service_id == ServiceId::CodexAppServer
        && !matches!(
            request.action,
            crate::operations_contract::OperationAction::Inspect
                | crate::operations_contract::OperationAction::Restart
        )
    {
        // The operation coordinator owns the stable unsupported-action explanation.
        return None;
    }
    let service_wire = match service_id {
        ServiceId::Gateway => "gateway",
        ServiceId::HostAgent => "host-agent",
        ServiceId::CodexAppServer => "codex-app-server",
    };
    let valid = match request.action {
        crate::operations_contract::OperationAction::Start
        | crate::operations_contract::OperationAction::Inspect => request.confirmation.is_none(),
        crate::operations_contract::OperationAction::Stop
        | crate::operations_contract::OperationAction::Restart
        | crate::operations_contract::OperationAction::Rollback => {
            request.confirmation.as_deref() == Some(service_wire)
        }
        crate::operations_contract::OperationAction::ForceStop => {
            request.confirmation.as_deref() == Some(&format!("force-stop:{service_wire}"))
        }
        crate::operations_contract::OperationAction::StartAll
        | crate::operations_contract::OperationAction::StopAll => false,
    };
    if valid {
        return None;
    }
    Some(error_response(
        StatusCode::BAD_REQUEST,
        "confirmation_required",
        "The Service Operation requires the exact confirmation value for this action and service.",
        Some("Complete the confirmation in the Operations App and retry."),
    ))
}

fn operation_rejection_response(rejection: OperationRejection) -> Response {
    let status = match rejection.code {
        "operation_in_progress" | "operation_terminal" | "operation_too_late" => {
            StatusCode::CONFLICT
        }
        "operation_not_found" | "service_not_found" => StatusCode::NOT_FOUND,
        _ => StatusCode::BAD_REQUEST,
    };
    error_response(
        status,
        rejection.code,
        &rejection.message,
        Some(rejection.remediation),
    )
}

fn stack_operation_rejection_response(rejection: OperationRejection) -> Response {
    let status = match rejection.code {
        "operation_in_progress" | "force_stop_required" | "unmanaged_instance_present" => {
            StatusCode::CONFLICT
        }
        "service_not_found" => StatusCode::NOT_FOUND,
        _ => StatusCode::BAD_REQUEST,
    };
    error_response(
        status,
        rejection.code,
        &rejection.message,
        Some(rejection.remediation),
    )
}

fn free_loopback_port() -> Result<u16> {
    let listener = StdTcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .context("bind a temporary Host Agent management port")?;
    listener
        .local_addr()
        .map(|address| address.port())
        .context("read Host Agent management port")
}

fn generate_session_token() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

async fn shutdown_signal(
    mut control_actions: tokio::sync::mpsc::UnboundedReceiver<ControlAction>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
) {
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Service Supervisor received Ctrl+C");
        }
        action = control_actions.recv() => {
            match action {
                Some(ControlAction::Shutdown) => info!("Service Supervisor received fixed shutdown control request"),
                Some(ControlAction::Restart) => info!("Service Supervisor received fixed restart control request"),
                None => warn!("Service Supervisor control pipe closed before a shutdown request"),
            }
        }
    }
    let _ = shutdown_tx.send(true);
}
