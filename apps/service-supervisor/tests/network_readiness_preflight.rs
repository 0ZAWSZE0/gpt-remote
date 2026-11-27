use service_supervisor::network_readiness::{PowerShellPreflight, PreflightPort};
use service_supervisor::operations_contract::NetworkReadinessInput;
use std::fs;
use std::time::Duration;
use tokio::time::timeout;

#[tokio::test]
async fn oversized_preflight_output_is_bounded_and_terminated_early() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let script = directory.path().join("flood.ps1");
    fs::write(
        &script,
        r#"param(
  [string]$LanAddress,
  [int]$Port,
  [int]$TimeoutSeconds,
  [string]$OutputFormat
)
$chunk = 'x' * 8192
for ($index = 0; $index -lt 64; $index++) {
  [Console]::Out.Write($chunk)
}
Start-Sleep -Seconds 20
"#,
    )
    .expect("write flood fixture");

    let preflight = PowerShellPreflight::new(script);
    let result = timeout(
        Duration::from_secs(10),
        preflight.check(NetworkReadinessInput {
            lan_address: "192.168.1.20".to_string(),
            gateway_port: 8787,
        }),
    )
    .await
    .expect("oversized output should be terminated before the process finishes")
    .expect_err("oversized output must be rejected");

    assert!(
        result.message.contains("bounded"),
        "unexpected error: {}",
        result.message
    );
}

#[tokio::test]
async fn non_pass_preflight_checks_require_remediation() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let script = directory.path().join("missing-remediation.ps1");
    fs::write(
        &script,
        r#"param(
  [string]$LanAddress,
  [int]$Port,
  [int]$TimeoutSeconds,
  [string]$OutputFormat
)
$report = [pscustomobject]@{
  schemaVersion = 1
  checkedAt = [DateTimeOffset]::UtcNow.ToString("o")
  input = [pscustomobject]@{ lanAddress = $LanAddress; gatewayPort = $Port }
  overall = "fail"
  privilege = "standard"
  checks = @(
    [pscustomobject]@{
      id = "listener"
      status = "fail"
      failureCategory = "listener_missing"
      summary = "No Gateway listener was found."
      evidence = @{}
      nextActions = @()
    }
  )
}
Write-Output ($report | ConvertTo-Json -Depth 20 -Compress)
"#,
    )
    .expect("write missing-remediation fixture");

    let preflight = PowerShellPreflight::new(script);
    let error = preflight
        .check(NetworkReadinessInput {
            lan_address: "192.168.1.20".to_string(),
            gateway_port: 8787,
        })
        .await
        .expect_err("non-pass checks without remediation must be rejected");

    assert!(
        error.message.contains("remediation action"),
        "unexpected error: {}",
        error.message
    );
}
