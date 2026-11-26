$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $env:GPT_REMOTE_GATEWAY_URL) {
  $env:GPT_REMOTE_GATEWAY_URL = "ws://127.0.0.1:8787/ws/host"
}
if (-not $env:RUST_LOG) {
  $env:RUST_LOG = "info"
}

cargo run --manifest-path apps/host-agent/Cargo.toml