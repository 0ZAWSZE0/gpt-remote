use crate::operations_contract::{GatewayPasswordStatus, GatewayPasswordUpdateRequest};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const ADMIN_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ADMIN_RESPONSE_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug)]
pub struct GatewayPasswordRuntime {
    node_program: PathBuf,
    admin_entrypoint: PathBuf,
    default_data_dir: PathBuf,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GatewayPasswordRuntimeError {
    pub code: &'static str,
    pub message: &'static str,
    pub unavailable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminResponse {
    ok: bool,
    status: Option<GatewayPasswordStatus>,
    error: Option<AdminFailure>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminFailure {
    code: String,
}

impl GatewayPasswordRuntime {
    pub fn new(
        node_program: PathBuf,
        admin_entrypoint: PathBuf,
        default_data_dir: PathBuf,
    ) -> Self {
        Self {
            node_program,
            admin_entrypoint,
            default_data_dir,
        }
    }

    pub fn effective_data_dir(&self, data_dir: Option<PathBuf>) -> PathBuf {
        data_dir.unwrap_or_else(|| self.default_data_dir.clone())
    }

    pub async fn status(
        &self,
        data_dir: &Path,
    ) -> Result<GatewayPasswordStatus, GatewayPasswordRuntimeError> {
        self.invoke("status", data_dir, None, "gateway_password_unavailable")
            .await
    }

    pub async fn update(
        &self,
        data_dir: &Path,
        request: &GatewayPasswordUpdateRequest,
    ) -> Result<GatewayPasswordStatus, GatewayPasswordRuntimeError> {
        self.invoke(
            "set",
            data_dir,
            Some(request),
            "gateway_password_update_failed",
        )
        .await
    }

    async fn invoke(
        &self,
        command_name: &str,
        data_dir: &Path,
        request: Option<&GatewayPasswordUpdateRequest>,
        fallback_code: &'static str,
    ) -> Result<GatewayPasswordStatus, GatewayPasswordRuntimeError> {
        let mut command = Command::new(&self.node_program);
        command
            .arg(&self.admin_entrypoint)
            .arg(command_name)
            .env("GPT_REMOTE_DATA_DIR", data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = command.spawn().map_err(|_| GatewayPasswordRuntimeError {
            code: "gateway_password_unavailable",
            message: "The local Gateway password helper could not be started.",
            unavailable: true,
        })?;

        let input = match request {
            Some(request) => {
                serde_json::to_vec(request).map_err(|_| GatewayPasswordRuntimeError {
                    code: "gateway_password_update_failed",
                    message: "The password update request could not be prepared.",
                    unavailable: false,
                })?
            }
            None => Vec::new(),
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&input).await;
            let _ = stdin.shutdown().await;
        }

        let output = match tokio::time::timeout(ADMIN_TIMEOUT, child.wait_with_output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(_)) | Err(_) => {
                return Err(GatewayPasswordRuntimeError {
                    code: fallback_code,
                    message: "The local Gateway password helper did not complete.",
                    unavailable: true,
                });
            }
        };
        if output.stdout.len() > MAX_ADMIN_RESPONSE_BYTES {
            return Err(GatewayPasswordRuntimeError {
                code: fallback_code,
                message: "The local Gateway password helper returned an invalid response.",
                unavailable: false,
            });
        }

        let response = match serde_json::from_slice::<AdminResponse>(&output.stdout) {
            Ok(response) => response,
            Err(_) => {
                return Err(GatewayPasswordRuntimeError {
                    code: fallback_code,
                    message: "The local Gateway password helper returned an invalid response.",
                    unavailable: false,
                });
            }
        };
        if response.ok {
            return response.status.ok_or(GatewayPasswordRuntimeError {
                code: fallback_code,
                message: "The local Gateway password helper omitted its status.",
                unavailable: false,
            });
        }

        let failure = response.error.ok_or(GatewayPasswordRuntimeError {
            code: fallback_code,
            message: "The local Gateway password helper rejected the request.",
            unavailable: false,
        })?;
        Err(map_admin_failure(failure, fallback_code))
    }
}

fn map_admin_failure(
    failure: AdminFailure,
    fallback_code: &'static str,
) -> GatewayPasswordRuntimeError {
    match failure.code.as_str() {
        "invalid_password_payload" => GatewayPasswordRuntimeError {
            code: "invalid_password_payload",
            message: "Use a valid new password.",
            unavailable: false,
        },
        "invalid_current_password" => GatewayPasswordRuntimeError {
            code: "invalid_current_password",
            message: "The current Owner password is incorrect.",
            unavailable: false,
        },
        "password_too_short" => GatewayPasswordRuntimeError {
            code: "password_too_short",
            message: "Use at least 8 characters.",
            unavailable: false,
        },
        "gateway_password_unavailable" => GatewayPasswordRuntimeError {
            code: "gateway_password_unavailable",
            message: "The Gateway password database is unavailable.",
            unavailable: true,
        },
        _ => GatewayPasswordRuntimeError {
            code: fallback_code,
            message: "The Gateway password could not be updated.",
            unavailable: false,
        },
    }
}
