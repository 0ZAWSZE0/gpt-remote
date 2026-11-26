use crate::app_server_manager::AppServerManager;
use crate::config::ManagementConfig;
use crate::connectivity::GatewayConnectivityState;
use crate::operations_contract::{
    ApiError, AppServerObservation, ErrorEnvelope, HOST_AGENT_APP_SERVER_PATH,
    HOST_AGENT_HEALTH_PATH, HOST_AGENT_SERVICE_IDENTITY, HostAgentHealth, PROTOCOL_MAJOR,
    PROTOCOL_MAJOR_HEADER, PROTOCOL_VERSION,
};
use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, ORIGIN};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{SecondsFormat, Utc};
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

pub async fn run(config: ManagementConfig, management: ManagementState) -> Result<()> {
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
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("serve Host Agent management endpoint")
}

fn router(state: ApiState) -> Router {
    Router::new()
        .route(HOST_AGENT_HEALTH_PATH, get(get_health))
        .route(HOST_AGENT_APP_SERVER_PATH, get(get_app_server))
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

async fn get_app_server(State(state): State<ApiState>) -> Response {
    let observation: AppServerObservation = state.management.app_server.observation();
    json_no_store(observation)
}

async fn not_found() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "invalid_operation",
        "The requested Host Agent management endpoint does not exist.",
        Some("Only health and app-server observation are available."),
    )
}

fn json_no_store<T: serde::Serialize>(body: T) -> Response {
    let mut response = Json(body).into_response();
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

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
