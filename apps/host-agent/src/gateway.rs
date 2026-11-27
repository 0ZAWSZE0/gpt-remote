use crate::app_server::{AppEvent, RpcError};
use crate::app_server_manager::AppServerManager;
use crate::config::AgentConfig;
use crate::connectivity::GatewayConnectivityState;
use crate::operations_contract::GatewayConnectivity;
use crate::state::AgentIdentity;
use anyhow::{Context, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, mpsc};
use tokio::time::sleep;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

const AGENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RPC_WAIT: Duration = Duration::from_secs(120);

pub async fn run(
    config: AgentConfig,
    identity: Arc<Mutex<AgentIdentity>>,
    app_server: Arc<AppServerManager>,
    connectivity: GatewayConnectivityState,
) -> Result<()> {
    let mut backoff = Duration::from_secs(1);
    loop {
        match connect_once(&config, &identity, &app_server, &connectivity).await {
            Ok(()) => {
                backoff = Duration::from_secs(1);
                warn!("gateway connection closed; reconnecting");
            }
            Err(error) => {
                warn!(%error, "gateway connection failed");
            }
        }
        connectivity.set(GatewayConnectivity::Disconnected);
        sleep(backoff).await;
        backoff = std::cmp::min(backoff.saturating_mul(2), Duration::from_secs(30));
    }
}

async fn connect_once(
    config: &AgentConfig,
    identity: &Arc<Mutex<AgentIdentity>>,
    app_server: &Arc<AppServerManager>,
    connectivity: &GatewayConnectivityState,
) -> Result<()> {
    info!(url = %config.gateway_url, "connecting to Gateway");
    let (websocket, _) = connect_async(&config.gateway_url)
        .await
        .context("connect to Gateway websocket")?;
    let (mut sink, mut stream) = websocket.split();
    let (outbound_tx, mut outbound_rx) = mpsc::channel::<Message>(1024);

    let writer = tokio::spawn(async move {
        while let Some(message) = outbound_rx.recv().await {
            if let Err(error) = sink.send(message).await {
                warn!(%error, "Gateway write failed");
                break;
            }
        }
    });

    let (public_key, host_id, host_name, enrolled) = {
        let identity = identity.lock().await;
        (
            identity.public_key_base64url(),
            identity.host_id().to_string(),
            identity.host_name().to_string(),
            identity.enrolled(),
        )
    };

    if enrolled {
        send_json(
            &outbound_tx,
            json!({
                "type": "host.hello",
                "hostId": host_id,
                "publicKey": public_key,
                "agentVersion": AGENT_VERSION,
                "platform": std::env::consts::OS,
                "capabilities": capabilities()
            }),
        )
        .await?;
    } else {
        let (code, code_hash) = identity.lock().await.create_enrollment_code()?;
        let _ = code;
        info!("Host enrollment code created; the one-time code is not logged.");
        send_json(
            &outbound_tx,
            json!({
                "type": "enroll.begin",
                "hostId": host_id,
                "name": host_name,
                "codeHash": code_hash,
                "publicKey": public_key,
                "agentVersion": AGENT_VERSION,
                "platform": std::env::consts::OS,
                "capabilities": capabilities()
            }),
        )
        .await?;
    }

    let mut events = app_server.subscribe();
    let mut authenticated = false;

    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(incoming) = incoming else { break; };
                let message = incoming.context("read Gateway websocket")?;
                let Message::Text(text) = message else { continue; };
                let value: Value = serde_json::from_str(text.as_str()).context("parse Gateway message")?;
                let kind = value.get("type").and_then(Value::as_str).unwrap_or_default();
                match kind {
                    "enroll.pending" => {
                        let expires_at = value.get("expiresAt").and_then(Value::as_i64).unwrap_or(0);
                        info!(expires_at, "waiting for Owner to approve Host enrollment");
                    }
                    "enroll.approved" => {
                        info!("Host enrollment approved; waiting for authentication challenge");
                    }
                    "challenge" => {
                        let nonce = value.get("nonce").and_then(Value::as_str).unwrap_or_default();
                        let signature = identity.lock().await.sign_base64url(nonce.as_bytes());
                        send_json(&outbound_tx, json!({"type": "auth.signature", "signature": signature})).await?;
                    }
                    "auth.ok" => {
                        authenticated = true;
                        connectivity.set(GatewayConnectivity::Connected);
                        if !identity.lock().await.enrolled() {
                            identity.lock().await.mark_enrolled()?;
                        }
                        info!("Host authenticated with Gateway");
                    }
                    "rpc.request" => {
                        let request_id = value.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
                        let method = value.get("method").and_then(Value::as_str).unwrap_or_default().to_string();
                        let params = value.get("params").cloned().unwrap_or(Value::Null);
                        let app_server = Arc::clone(app_server);
                        let outbound_tx = outbound_tx.clone();
                        tokio::spawn(async move {
                            let result = match app_server.server() {
                                Some(server) => server.request_result(&method, params, RPC_WAIT).await,
                                None => Err(RpcError {
                                    code: -32001,
                                    message: "nested Codex app-server is not available".to_string(),
                                    data: None,
                                }),
                            };
                            let response = match result {
                                Ok(value) => json!({"type": "rpc.response", "id": request_id, "result": value}),
                                Err(error) => json!({"type": "rpc.response", "id": request_id, "error": error}),
                            };
                            let _ = send_json(&outbound_tx, response).await;
                        });
                    }
                    "server.response" => {
                        let request_id = value.get("id").and_then(Value::as_str).unwrap_or_default();
                        let result = value.get("result").cloned();
                        let error = value.get("error").and_then(|raw| serde_json::from_value::<RpcError>(raw.clone()).ok());
                        let Some(server) = app_server.server() else {
                            warn!("ignored approval response because the nested app-server is unavailable");
                            continue;
                        };
                        if let Err(send_error) = server.send_server_response(request_id, result, error).await {
                            warn!(%send_error, "failed to send approval response to app-server");
                        }
                    }
                    "server.request.resolved" => {}
                    "ping" => {
                        let nonce = value.get("nonce").and_then(Value::as_str).unwrap_or_default();
                        send_json(&outbound_tx, json!({"type": "pong", "nonce": nonce})).await?;
                    }
                    "error" => {
                        let code = value.get("code").and_then(Value::as_str).unwrap_or("unknown");
                        let message = value.get("message").and_then(Value::as_str).unwrap_or("Gateway error");
                        warn!(code, message, "Gateway returned an error");
                        if code == "host_unknown" || code == "already_enrolled" || code == "bad_signature" || code == "incompatible" {
                            return Err(anyhow!("Gateway rejected Host identity: {message}"));
                        }
                    }
                    other => {
                        warn!(kind = other, "unknown Gateway message");
                    }
                }
            }
            event = events.recv() => {
                if !authenticated {
                    continue;
                }
                match event {
                    Ok(AppEvent::Notification { method, params }) => {
                        send_json(&outbound_tx, json!({"type": "notification", "method": method, "params": params})).await?;
                    }
                    Ok(AppEvent::ServerRequest { id, method, params }) => {
                        send_json(&outbound_tx, json!({"type": "server.request", "id": id, "method": method, "params": params})).await?;
                    }
                    Ok(AppEvent::Exited { status }) => {
                        warn!(status, "nested app-server exited; Gateway connectivity remains active");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        error!(skipped, "app-server event subscriber lagged");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        warn!("app-server event stream closed; Gateway RPC relay is unavailable");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        }
    }

    drop(outbound_tx);
    let _ = writer.await;
    connectivity.set(GatewayConnectivity::Disconnected);
    Ok(())
}

async fn send_json(tx: &mpsc::Sender<Message>, value: Value) -> Result<()> {
    tx.send(Message::Text(value.to_string().into()))
        .await
        .map_err(|_| anyhow!("Gateway writer channel closed"))
}

fn capabilities() -> Vec<&'static str> {
    vec![
        "app-server.initialize",
        "app-server.rpc",
        "approval",
        "event.stream",
        "lease",
    ]
}

#[cfg(test)]
mod tests {
    use super::capabilities;

    #[test]
    fn gateway_capabilities_do_not_expose_management_routes() {
        let capabilities = capabilities();
        assert!(!capabilities.iter().any(|capability| {
            capability.contains("management")
                || capability.contains("app-server.operation")
                || capability.contains("health")
        }));
    }
}
