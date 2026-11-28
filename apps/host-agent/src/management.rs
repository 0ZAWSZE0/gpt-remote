use crate::app_server_manager::{
    AppServerManager, AppServerOperationRejection, SubmittedAppServerOperation,
};
use crate::config::ManagementConfig;
use crate::connectivity::GatewayConnectivityState;
use crate::operations_contract::{
    ApiError, AppServerObservation, ErrorEnvelope, HOST_AGENT_APP_SERVER_LOGS_PATH,
    HOST_AGENT_APP_SERVER_OPERATION_PATH_PREFIX, HOST_AGENT_APP_SERVER_OPERATIONS_PATH,
    HOST_AGENT_APP_SERVER_PATH, HOST_AGENT_HEALTH_PATH, HOST_AGENT_SERVICE_IDENTITY,
    HostAgentHealth, OperationAction, PROTOCOL_MAJOR, PROTOCOL_MAJOR_HEADER, PROTOCOL_VERSION,
    ServiceOperationRequest,
};
use anyhow::{Context, Result};
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, ORIGIN};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{SecondsFormat, Utc};
use serde::Deserialize;
use std::future::Future;
use std::net::Ipv4Addr;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tracing::info;

#[derive(Clone)]
pub struct ManagementState {
    instance_id: String,
    agent_version: String,
    connectivity: GatewayConnectivityState,
    app_server: std::sync::Arc<AppServerManager>,
}

impl ManagementState {
    pub fn new(
        instance_id: String,
        agent_version: String,
        connectivity: GatewayConnectivityState,
        app_server: std::sync::Arc<AppServerManager>,
    ) -> Self {
        Self {
            instance_id,
            agent_version,
            connectivity,
            app_server,
        }
    }
}

#[derive(Clone)]
struct ApiState {
    token: String,
    management: ManagementState,
}

#[derive(Deserialize)]
struct LogRelayQuery {
    after: Option<u64>,
    limit: Option<usize>,
}

pub async fn run<F>(
    config: ManagementConfig,
    management: ManagementState,
    shutdown: F,
) -> Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, config.port))
        .await
        .context("bind Host Agent management endpoint to 127.0.0.1")?;
    let address = listener
        .local_addr()
        .context("read Host Agent management address")?;
    let state = ApiState {
        token: config.token,
        management,
    };
    info!(address = %address, "Host Agent management endpoint listening");

    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await
        .context("serve Host Agent management endpoint")
}

fn router(state: ApiState) -> Router {
    Router::new()
        .route(HOST_AGENT_HEALTH_PATH, get(get_health))
        .route(HOST_AGENT_APP_SERVER_PATH, get(get_app_server))
        .route(HOST_AGENT_APP_SERVER_LOGS_PATH, get(get_app_server_logs))
        .route(
            HOST_AGENT_APP_SERVER_OPERATIONS_PATH,
            post(submit_app_server_operation),
        )
        .route(
            &format!("{HOST_AGENT_APP_SERVER_OPERATION_PATH_PREFIX}{{id}}"),
            get(get_app_server_operation),
        )
        .fallback(not_found)
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(state, authorize))
}

async fn authorize(State(state): State<ApiState>, request: Request, next: Next) -> Response {
    if request.headers().contains_key(ORIGIN) {
        return error_response(
            StatusCode::FORBIDDEN,
            "not_authorized",
            "Browser Origin requests are not authorized.",
            Some("Use the Service Supervisor management client."),
        );
    }

    let supplied = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let authorized = supplied.is_some_and(|supplied| {
        supplied.len() == state.token.len()
            && bool::from(supplied.as_bytes().ct_eq(state.token.as_bytes()))
    });
    if !authorized {
        return error_response(
            StatusCode::UNAUTHORIZED,
            "not_authorized",
            "A valid Supervisor management token is required.",
            Some("Restart the Host Agent from the Service Supervisor."),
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
            "The Host Agent management protocol major is incompatible.",
            Some("Install matching Host Agent and Service Supervisor versions."),
        );
    }

    next.run(request).await
}

async fn get_health(State(state): State<ApiState>) -> Response {
    json_no_store(HostAgentHealth {
        protocol_version: PROTOCOL_VERSION.to_string(),
        protocol_major: PROTOCOL_MAJOR,
        service: HOST_AGENT_SERVICE_IDENTITY.to_string(),
        instance_id: state.management.instance_id.clone(),
        agent_version: state.management.agent_version.clone(),
        gateway_connectivity: state.management.connectivity.get(),
        checked_at: timestamp(),
    })
}

async fn get_app_server_logs(
    State(state): State<ApiState>,
    query: Result<Query<LogRelayQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(query) = match query {
        Ok(query) => query,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_operation",
                "The app-server log relay query is invalid.",
                Some("Use after >= 0 and limit 1-1000."),
            );
        }
    };
    let limit = query.limit.unwrap_or(200);
    if !(1..=1000).contains(&limit) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_operation",
            "The app-server log relay limit must be between 1 and 1000.",
            Some("Choose a page size between 1 and 1000 and retry."),
        );
    }
    json_no_store(
        state
            .management
            .app_server
            .log_page(query.after.unwrap_or(0), limit),
    )
}

async fn get_app_server(State(state): State<ApiState>) -> Response {
    let observation: AppServerObservation = state.management.app_server.observation();
    json_no_store(observation)
}

async fn submit_app_server_operation(
    State(state): State<ApiState>,
    request: Result<Json<ServiceOperationRequest>, JsonRejection>,
) -> Response {
    let Json(request) = match request {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_operation",
                "The nested app-server operation request body is invalid.",
                Some("Use the ServiceOperationRequest schema without PID or process selectors."),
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
    if let Some(response) = validate_confirmation(&request) {
        return response;
    }
    match state
        .management
        .app_server
        .submit_operation(&request.client_operation_id, request.action)
        .await
    {
        Ok(SubmittedAppServerOperation::Accepted(operation)) => {
            json_no_store_status(StatusCode::ACCEPTED, operation)
        }
        Ok(SubmittedAppServerOperation::Duplicate(operation)) => json_no_store(operation),
        Err(rejection) => operation_rejection_response(rejection),
    }
}

async fn get_app_server_operation(
    Path(id): Path<String>,
    State(state): State<ApiState>,
) -> Response {
    match state.management.app_server.operation(&id) {
        Some(operation) => json_no_store(operation),
        None => error_response(
            StatusCode::NOT_FOUND,
            "stale_operation",
            "The requested nested app-server operation is not available in this Host Agent generation.",
            Some("Inspect the app-server state and submit a new operation if needed."),
        ),
    }
}

async fn not_found() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "invalid_operation",
        "The requested Host Agent management endpoint is not part of the fixed loopback surface.",
        Some(
            "Use GET /v1/health, GET /v1/app-server, GET /v1/app-server/logs, POST /v1/app-server/operations, or GET /v1/app-server/operations/{id}.",
        ),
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

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn valid_client_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

fn validate_confirmation(request: &ServiceOperationRequest) -> Option<Response> {
    let valid = match request.action {
        OperationAction::Inspect => request.confirmation.is_none(),
        OperationAction::Restart => request.confirmation.as_deref() == Some("codex-app-server"),
        _ => return None,
    };
    if valid {
        return None;
    }
    Some(error_response(
        StatusCode::BAD_REQUEST,
        "confirmation_required",
        "The nested app-server operation requires the exact confirmation value.",
        Some("Confirm app-server restart in the Operations App and retry."),
    ))
}

fn operation_rejection_response(rejection: AppServerOperationRejection) -> Response {
    let status = match rejection.code {
        "operation_in_progress" => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    };
    error_response(
        status,
        rejection.code,
        &rejection.message,
        Some(rejection.remediation),
    )
}
