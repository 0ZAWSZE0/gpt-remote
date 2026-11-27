[CmdletBinding()]
param(
  [string]$InstallerPath,
  [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'Programs\GPT Remote Operations'),
  [string]$LegacyGatewayData,
  [switch]$ConfirmLegacyGatewayMigration,
  [switch]$LaunchOperationsApp
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$product = Get-Content -LiteralPath (Join-Path $repoRoot 'packaging\product.json') -Raw | ConvertFrom-Json
$version = [string]$product.version
if ($LegacyGatewayData -and -not $ConfirmLegacyGatewayMigration) {
  throw 'Legacy Gateway migration requires -ConfirmLegacyGatewayMigration. The source is copied read-only and is never modified or deleted.'
}
if ($ConfirmLegacyGatewayMigration -and -not $LegacyGatewayData) {
  throw '-ConfirmLegacyGatewayMigration requires -LegacyGatewayData with the folder containing gpt-remote.db.'
}
if (-not $InstallerPath) {
  $InstallerPath = Join-Path $repoRoot "output\installer\GPT-Remote-Operations-$version-x64.exe"
}
if (-not (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
  throw "Installer was not found at $InstallerPath. Run scripts\package-windows.ps1 first."
}
$installRoot = [System.IO.Path]::GetFullPath($InstallRoot)
$arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', ('/DIR="' + $installRoot + '"'))
if ($LegacyGatewayData) {
  $source = [System.IO.Path]::GetFullPath($LegacyGatewayData)
  if (-not (Test-Path -LiteralPath (Join-Path $source 'gpt-remote.db') -PathType Leaf)) {
    throw "Legacy Gateway data was not found at $source. Choose the folder containing gpt-remote.db."
  }
  $arguments += ('/LegacyGatewayData="' + $source + '"')
  $arguments += '/MigrateLegacyGatewayData=1'
  $arguments += '/ConfirmLegacyGatewayMigration=1'
}
$installerArgs = $arguments -join ' '
Write-Host "[install] $InstallerPath -> $installRoot"
$process = Start-Process -FilePath (Resolve-Path -LiteralPath $InstallerPath).Path -ArgumentList $installerArgs -Wait -PassThru -WindowStyle Hidden
if ($process.ExitCode -ne 0) {
  throw "Installer exited with code $($process.ExitCode). Check the installer log under %TEMP% and supervisor-recovery-status.json."
}
$action = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
$app = Join-Path $installRoot "versions\$version\gpt_remote_operations.exe"
if (-not (Test-Path -LiteralPath $action -PathType Leaf)) { throw "Installed recovery helper is missing: $action" }
if (-not (Test-Path -LiteralPath $app -PathType Leaf)) { throw "Installed Operations App is missing: $app" }
Write-Host "INSTALL_ROOT=$installRoot"
Write-Host "RECOVERY=$action"
Write-Host "APP=$app"
if ($LaunchOperationsApp) {
  Start-Process -FilePath $app -WorkingDirectory (Split-Path -Parent $app) | Out-Null
}
