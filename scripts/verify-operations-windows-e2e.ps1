[CmdletBinding()]
param(
  [string]$EvidencePath = $env:GPT_REMOTE_OPERATIONS_E2E_EVIDENCE,
  [string]$ProcessEvidencePath = $env:GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE,
  [string]$SummaryPath = $env:GPT_REMOTE_OPERATIONS_E2E_SUMMARY
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
function Get-Sha256 {
  param([Parameter(Mandatory = $true)][string]$Path)
  $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
  $sha = [Security.Cryptography.SHA256]::Create()
  try {
    return ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-', '').ToLowerInvariant()
  } finally {
    $sha.Dispose()
    $stream.Dispose()
  }
}
if ([string]::IsNullOrWhiteSpace($EvidencePath)) {
  Write-Warning 'Operations Windows E2E evidence was not supplied. Run scripts/smoke-install-windows.ps1 -KeepArtifacts and set GPT_REMOTE_OPERATIONS_E2E_EVIDENCE for release verification.'
  exit 0
}

$sensitivePatterns = @('"token"\s*:', '"password"\s*:', '"cookie"\s*:', '"authorization"\s*:', '"codexCredential"\s*:', 'S-1-5-21-')
$resolvedEvidencePath = [IO.Path]::GetFullPath($EvidencePath)
if (-not (Test-Path -LiteralPath $resolvedEvidencePath -PathType Leaf)) {
  throw "Operations Windows E2E evidence was not found: $resolvedEvidencePath"
}
$raw = Get-Content -LiteralPath $resolvedEvidencePath -Raw
foreach ($forbiddenPattern in $sensitivePatterns) {
  if ($raw -match $forbiddenPattern) { throw "Operations evidence contains forbidden sensitive material matching $forbiddenPattern" }
}
$evidence = $raw | ConvertFrom-Json
if ([int]$evidence.schemaVersion -lt 2) { throw 'Operations evidence schemaVersion must be 2 or newer.' }
$currentCommit = (& git -C $repoRoot rev-parse HEAD).Trim()
if ([string]$evidence.commit -ne $currentCommit) { throw "Operations evidence commit $($evidence.commit) does not match current HEAD $currentCommit." }
if ([string]$evidence.phase -ne 'fresh') { throw 'Operations evidence is not from the fresh-install phase.' }
if ([string]$evidence.shortcutAumid -ne 'GPTRemote.Operations') { throw 'Operations evidence does not use the production AUMID.' }
if ([string]$evidence.serviceSummary -ne 'healthy') { throw 'Operations evidence did not finish with a healthy Service Tree.' }
if (@($evidence.services).Count -ne 3) { throw 'Operations evidence does not include all three managed services.' }
if ($evidence.managementListenersLoopbackOnly -ne $true) { throw 'Operations evidence does not prove both management endpoints stayed loopback-only.' }
if ([string]$evidence.installerSha256 -notmatch '^[0-9a-f]{64}$') { throw 'Operations evidence has no valid installer SHA-256.' }

$requiredScenarios = @('start','stop','timeout','forceStop','autoRecovery','unmanagedDetection','nestedAppServerRestart','stackOrdering')
$passedScenarios = @{}
foreach ($property in $evidence.processScenarios.PSObject.Properties) {
  if ($property.Value.passed -eq $true) { $passedScenarios[$property.Name] = $true }
}

$processFixture = $null
$processEvidenceSha256 = $null
if ([string]::IsNullOrWhiteSpace($ProcessEvidencePath)) {
  $missingFromFresh = @($requiredScenarios | Where-Object { -not $passedScenarios.ContainsKey($_) })
  if ($missingFromFresh.Count -gt 0) {
    throw "Operations process-fixture evidence was not supplied; set GPT_REMOTE_OPERATIONS_PROCESS_EVIDENCE. Fresh evidence lacks: $($missingFromFresh -join ', ')."
  }
} else {
  $resolvedProcessEvidencePath = [IO.Path]::GetFullPath($ProcessEvidencePath)
  if (-not (Test-Path -LiteralPath $resolvedProcessEvidencePath -PathType Leaf)) {
    throw "Operations process-fixture evidence was not found: $resolvedProcessEvidencePath"
  }
  $processRaw = Get-Content -LiteralPath $resolvedProcessEvidencePath -Raw
  foreach ($forbiddenPattern in $sensitivePatterns) {
    if ($processRaw -match $forbiddenPattern) { throw "Operations process-fixture evidence contains forbidden sensitive material matching $forbiddenPattern" }
  }
  $processFixture = $processRaw | ConvertFrom-Json
  if ([int]$processFixture.schemaVersion -lt 1) { throw 'Operations process-fixture evidence schemaVersion must be 1 or newer.' }
  if ([string]$processFixture.commit -ne $currentCommit) { throw "Operations process-fixture evidence commit $($processFixture.commit) does not match current HEAD $currentCommit." }
  if ([string]$processFixture.platform -ne 'windows') { throw 'Operations process-fixture evidence is not from Windows.' }
  if ([string]$processFixture.phase -ne 'process-fixture') { throw 'Operations process-fixture evidence has an unexpected phase.' }
  if ([string]$processFixture.supervisorVersion -ne [string]$evidence.version) { throw 'Operations process-fixture Supervisor version does not match the installed suite.' }
  foreach ($property in $processFixture.scenarios.PSObject.Properties) {
    if ($property.Value.passed -eq $true) { $passedScenarios[$property.Name] = $true }
  }
  $processEvidenceSha256 = Get-Sha256 -Path $resolvedProcessEvidencePath
}

foreach ($scenario in $requiredScenarios) {
  if (-not $passedScenarios.ContainsKey($scenario)) {
    throw "Operations process evidence is missing or failed: $scenario"
  }
}

if ($evidence.firewall.before.available -and $evidence.firewall.after.available) {
  if ($evidence.firewall.before.profileHash -ne $evidence.firewall.after.profileHash -or $evidence.firewall.before.ruleHash -ne $evidence.firewall.after.ruleHash) {
    throw 'Operations evidence reports a Windows Firewall change.'
  }
}
if ($evidence.network.before.available -and $evidence.network.after.available) {
  foreach ($field in @('interfaceHash','routeHash','winHttpProxyHash','hklmKnownKeysHash')) {
    if ($evidence.network.before.$field -ne $evidence.network.after.$field) { throw "Operations evidence reports an unexpected network/host change: $field" }
  }
}

$screenshotPath = [string]$evidence.renderedScreenshot
if ([string]::IsNullOrWhiteSpace($screenshotPath)) { $screenshotPath = [string]$evidence.screenshot }
if ([string]::IsNullOrWhiteSpace($screenshotPath) -or -not (Test-Path -LiteralPath $screenshotPath -PathType Leaf)) {
  throw 'Operations evidence does not contain a readable Flutter-rendered screenshot.'
}
Add-Type -AssemblyName System.Drawing
$image = [System.Drawing.Image]::FromFile([IO.Path]::GetFullPath($screenshotPath))
try {
  if ($image.Width -lt 960 -or $image.Height -lt 600) { throw "Operations screenshot is too small: $($image.Width)x$($image.Height)" }
  $screenshotWidth = $image.Width
  $screenshotHeight = $image.Height
} finally {
  $image.Dispose()
}

$summary = [ordered]@{
  schemaVersion = 1
  commit = $currentCommit
  installerSha256 = [string]$evidence.installerSha256
  serviceSummary = [string]$evidence.serviceSummary
  processScenarios = $requiredScenarios
  processFixtureEvidenceSha256 = $processEvidenceSha256
  screenshot = [ordered]@{ path = $screenshotPath; width = $screenshotWidth; height = $screenshotHeight }
  firewallUnchanged = $true
  networkConfigurationUnchanged = $true
  managementListenersLoopbackOnly = $true
}
if ($SummaryPath) {
  $resolvedSummaryPath = [IO.Path]::GetFullPath($SummaryPath)
  New-Item -ItemType Directory -Path (Split-Path -Parent $resolvedSummaryPath) -Force | Out-Null
  $summary | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $resolvedSummaryPath
  Write-Host "OPERATIONS_E2E_SUMMARY=$resolvedSummaryPath"
}
Write-Host "OPERATIONS_WINDOWS_E2E_PASS commit=$currentCommit installer=$($summary.installerSha256) screenshot=${screenshotWidth}x${screenshotHeight}"