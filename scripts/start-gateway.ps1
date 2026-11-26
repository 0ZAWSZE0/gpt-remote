$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not (Test-Path "node_modules")) {
  pnpm install
}

pnpm prepare:protocol
pnpm --dir apps/web build
pnpm --dir apps/gateway build

# The Gateway serves the built Web Control Plane and listens on all LAN interfaces.
if (-not $env:GPT_REMOTE_HOST) {
  $env:GPT_REMOTE_HOST = "0.0.0.0"
}
if (-not $env:GPT_REMOTE_PORT) {
  $env:GPT_REMOTE_PORT = "8787"
}
pnpm --dir apps/gateway start