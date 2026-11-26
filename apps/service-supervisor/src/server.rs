use crate::config::SupervisorConfig;
use crate::descriptor::DescriptorGuard;
use crate::instance::InstanceGuard;
use crate::operations_contract::{
    ApiError, ErrorEnvelope, PROTOCOL_MAJOR, PROTOCOL_MAJOR_HEADER, PROTOCOL_VERSION,
    SessionDescriptor, SessionHandshake,
};
use anyhow::{Context, Result};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, ORIGIN};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{SecondsFormat, Utc};
use rand::RngCore;
use rand::rngs::OsRng;
use std::net::Ipv4Addr;
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tracing::info;
use uuid::Uuid;

#[derive(Clone)]
struct ApiState {
    token: Arc<str>,
    handshake: SessionHandshake,
}

pub async fn run(config: SupervisorConfig) -> Result<()> {
    let _instance = InstanceGuard::acquire(&config.runtime_dir)?;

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

    let handshake = SessionHandshake {
        protocol_version: descriptor.protocol_version.clone(),
        protocol_major: descriptor.protocol_major,
        instance_id: descriptor.instance_id.clone(),
        supervisor_version: env!("CARGO_PKG_VERSION").to_string(),
        pid: descriptor.pid,
        started_at: descriptor.started_at.clone(),
    };
    let state = ApiState {
        token: Arc::from(token),
        handshake,
    };
    let router = router(state);

    info!(
        address = %address,
        descriptor = %config.runtime_dir.join(crate::descriptor::DESCRIPTOR_FILE_NAME).display(),
        "Service Supervisor listening"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("serve Service Supervisor API")?;

    Ok(())
}

fn router(state: ApiState) -> Router {
    Router::new()
        .route("/v1/session", get(get_session))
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
    let mut response = Json(state.handshake).into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

async fn not_found() -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "invalid_operation",
        "The requested operations endpoint does not exist.",
        Some("Install matching Operations App and Service Supervisor versions."),
    )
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

fn generate_session_token() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
