[CmdletBinding()]
param(
  [string]$InstallerPath,
  [string]$TestRoot,
  [switch]$KeepArtifacts
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$product = Get-Content -LiteralPath (Join-Path $repoRoot 'packaging\product.json') -Raw | ConvertFrom-Json
$version = [string]$product.version
if (-not $InstallerPath) { $InstallerPath = Join-Path $repoRoot "output\installer\GPT-Remote-Operations-$version-x64.exe" }
$installerPath = [IO.Path]::GetFullPath($InstallerPath)
if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) { throw "Installer was not found at $installerPath." }
if (-not $TestRoot) { $TestRoot = Join-Path $repoRoot ('.scratch\migration-acceptance-' + [guid]::NewGuid().ToString('N')) }
$testRoot = [IO.Path]::GetFullPath($TestRoot)
if (Test-Path -LiteralPath $testRoot) { throw "Migration acceptance root already exists: $testRoot" }

$installRoot = Join-Path $testRoot 'Programs\GPT Remote Operations'
$localAppData = Join-Path $testRoot 'localappdata'
$appData = Join-Path $testRoot 'appdata'
$tempRoot = Join-Path $testRoot 'temp'
$dataRoot = Join-Path $localAppData 'GPT Remote Operations'
$legacySource = Join-Path $testRoot 'legacy-gateway-data'
$fixtureReady = Join-Path $testRoot 'legacy-ready.json'
$artifactDir = Join-Path $testRoot 'artifacts'
$ambientNode = (Get-Command node.exe -ErrorAction Stop).Source
$commit = (& git -C $repoRoot rev-parse HEAD).Trim()
$fixtureTool = Join-Path $repoRoot 'scripts\gateway-data-fixture.mjs'
$writer = $null
$originalEnvironment = @{}
foreach ($name in @('LOCALAPPDATA','APPDATA','TEMP','TMP','PATH')) {
  $originalEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}

function Invoke-Installer {
  param([string[]]$Arguments)
  $start = [Diagnostics.ProcessStartInfo]::new()
  $start.FileName = $installerPath
  $start.UseShellExecute = $false
  $start.CreateNoWindow = $true
  foreach ($argument in $Arguments) { [void]$start.ArgumentList.Add($argument) }
  $process = [Diagnostics.Process]::Start($start)
  if (-not $process.WaitForExit(180000)) { throw 'Installer did not finish within three minutes.' }
  return $process.ExitCode
}

function Get-HashIfPresent {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
  $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
  $sha = [Security.Cryptography.SHA256]::Create()
  try {
    return ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-', '').ToLowerInvariant()
  } finally {
    $sha.Dispose()
    $stream.Dispose()
  }
}

function Assert-SourceUnchanged {
  param([hashtable]$Before)
  foreach ($entry in $Before.GetEnumerator()) {
    $after = Get-HashIfPresent -Path $entry.Key
    if ($after -ne $entry.Value) { throw "Legacy migration source changed: $($entry.Key)" }
  }
}

function Remove-TestInstallRoot {
  if (-not (Test-Path -LiteralPath $installRoot)) { return }
  $resolved = [IO.Path]::GetFullPath($installRoot).TrimEnd('\') + '\'
  $allowed = [IO.Path]::GetFullPath($testRoot).TrimEnd('\') + '\'
  if (-not $resolved.StartsWith($allowed, [StringComparison]::OrdinalIgnoreCase)) { throw "Refusing to remove install root outside test root: $resolved" }
  Remove-Item -LiteralPath $installRoot -Recurse -Force
}

try {
  New-Item -ItemType Directory -Path $localAppData,$appData,$tempRoot,$artifactDir -Force | Out-Null
  $env:LOCALAPPDATA = $localAppData
  $env:APPDATA = $appData
  $env:TEMP = $tempRoot
  $env:TMP = $tempRoot
  $env:PATH = (@((Join-Path $env:SystemRoot 'System32'), $env:SystemRoot) -join ';')

  $writerStart = [Diagnostics.ProcessStartInfo]::new()
  $writerStart.FileName = $ambientNode
  foreach ($argument in @($fixtureTool,'hold-legacy','--source',$legacySource,'--ready-file',$fixtureReady)) { [void]$writerStart.ArgumentList.Add($argument) }
  $writerStart.UseShellExecute = $false
  $writerStart.CreateNoWindow = $true
  $writerStart.RedirectStandardInput = $true
  $writerStart.RedirectStandardOutput = $true
  $writerStart.RedirectStandardError = $true
  $writer = [Diagnostics.Process]::Start($writerStart)
  $deadline = (Get-Date).AddSeconds(30)
  while ((Get-Date) -lt $deadline -and -not (Test-Path -LiteralPath $fixtureReady -PathType Leaf)) {
    if ($writer.HasExited) { throw "Legacy fixture writer exited with code $($writer.ExitCode): $($writer.StandardError.ReadToEnd())" }
    Start-Sleep -Milliseconds 100
  }
  if (-not (Test-Path -LiteralPath $fixtureReady -PathType Leaf)) { throw 'Legacy fixture did not become ready.' }
  $fixture = Get-Content -LiteralPath $fixtureReady -Raw | ConvertFrom-Json
  $sourceBefore = @{}
  foreach ($path in @($fixture.database,$fixture.wal,(Join-Path $legacySource 'bootstrap-token'))) {
    if (Test-Path -LiteralPath $path -PathType Leaf) { $sourceBefore[$path] = Get-HashIfPresent -Path $path }
  }

  $dialArgs = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/DIR=' + $installRoot),('/LegacyGatewayData=' + $legacySource),'/MigrateLegacyGatewayData=1')
  $rejectExitCode = Invoke-Installer -Arguments $dialArgs
  Assert-SourceUnchanged -Before $sourceBefore
  $rejectedDestinationExists = Test-Path -LiteralPath (Join-Path $dataRoot 'gateway-data')
  if ($rejectExitCode -eq 0) { throw 'Installer accepted legacy migration without explicit confirmation.' }
  if ($rejectedDestinationExists) { throw 'Default-rejected legacy migration created a destination.' }
  Remove-TestInstallRoot

  $acceptArgs = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/DIR=' + $installRoot),('/LegacyGatewayData=' + $legacySource),'/MigrateLegacyGatewayData=1','/ConfirmLegacyGatewayMigration=1')
  $acceptExitCode = Invoke-Installer -Arguments $acceptArgs
  if ($acceptExitCode -ne 0) { throw "Explicit legacy migration installer exited with $acceptExitCode." }
  Assert-SourceUnchanged -Before $sourceBefore
  $destinationDatabase = Join-Path $dataRoot 'gateway-data\gpt-remote.db'
  if (-not (Test-Path -LiteralPath $destinationDatabase -PathType Leaf)) { throw 'Explicit migration did not create the destination Gateway database.' }
  $inspectionText = & $ambientNode $fixtureTool inspect --database $destinationDatabase
  if ($LASTEXITCODE -ne 0) { throw 'Could not inspect the migrated Gateway database.' }
  $inspection = $inspectionText | ConvertFrom-Json
  if ($inspection.walOnlyMarker -ne 'present') { throw 'Migrated database omitted the committed WAL-only row.' }
  $receiptPath = Join-Path $dataRoot 'migration-receipt.json'
  if (-not (Test-Path -LiteralPath $receiptPath -PathType Leaf)) { throw 'Migration receipt is missing.' }
  $receipt = Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
  if ($receipt.sourceModified -ne $false) { throw 'Migration receipt reports a modified source.' }
  if ($receipt.walRowsIncluded -ne $true) { throw 'Migration receipt does not report WAL rows included.' }
  $sourceAfter = @{}
  foreach ($path in $sourceBefore.Keys) { $sourceAfter[$path] = Get-HashIfPresent -Path $path }

  $evidence = [ordered]@{
    schemaVersion = 1
    phase = 'migration'
    commit = $commit
    installerSha256 = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
    version = $version
    osBuild = [Environment]::OSVersion.Version.ToString()
    defaultReject = [ordered]@{
      exitCode = $rejectExitCode
      rejected = ($rejectExitCode -ne 0)
      destinationCreated = $rejectedDestinationExists
      sourceUnchanged = $true
    }
    explicitAccept = [ordered]@{
      exitCode = $acceptExitCode
      succeeded = $true
      sourceUnchanged = $true
      walRowsIncluded = [bool]$receipt.walRowsIncluded
      receiptSourceModified = [bool]$receipt.sourceModified
      migrationCount = [int]$inspection.migrationCount
      walOnlyMarker = [string]$inspection.walOnlyMarker
    }
    sourceHashes = [ordered]@{ before = $sourceBefore; after = $sourceAfter }
    receiptSha256 = (Get-FileHash -LiteralPath $receiptPath -Algorithm SHA256).Hash.ToLowerInvariant()
    destinationDatabaseSha256 = (Get-FileHash -LiteralPath $destinationDatabase -Algorithm SHA256).Hash.ToLowerInvariant()
  }
  $evidence | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $artifactDir 'evidence.json')
  Write-Host 'MIGRATION_ACCEPTANCE_PASS'
  Write-Host "INSTALLER_SHA256=$($evidence.installerSha256)"
  Write-Host 'DEFAULT_REJECT=true'
  Write-Host 'EXPLICIT_ACCEPT=true'
  Write-Host 'SOURCE_UNCHANGED=true'
  Write-Host "EVIDENCE=$(Join-Path $artifactDir 'evidence.json')"
} finally {
  if ($writer -and -not $writer.HasExited) {
    try { $writer.StandardInput.WriteLine('close'); $writer.StandardInput.Flush(); $writer.StandardInput.Close(); [void]$writer.WaitForExit(10000) } catch {}
  }
  if ($writer) { $writer.Dispose() }
  $recovery = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
  $uninstaller = Join-Path $installRoot 'unins000.exe'
  if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
    try {
      $cleanup = [Diagnostics.ProcessStartInfo]::new()
      $cleanup.FileName = $uninstaller
      $cleanup.UseShellExecute = $false
      $cleanup.CreateNoWindow = $true
      foreach ($argument in @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/DELETEOPERATIONSDATA','/CONFIRMDELETEDATA')) { [void]$cleanup.ArgumentList.Add($argument) }
      $process = [Diagnostics.Process]::Start($cleanup)
      [void]$process.WaitForExit(120000)
    } catch {}
  } elseif (Test-Path -LiteralPath $recovery -PathType Leaf) {
    foreach ($verb in @('shutdown','remove-app','remove')) {
      try {
        $process = Start-Process -FilePath $recovery -ArgumentList @($verb) -WorkingDirectory $installRoot -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) { Write-Warning "Migration cleanup helper $verb exited $($process.ExitCode)." }
      } catch { Write-Warning "Migration cleanup helper $verb failed: $($_.Exception.Message)" }
    }
  }
  foreach ($name in $originalEnvironment.Keys) { [Environment]::SetEnvironmentVariable($name, $originalEnvironment[$name], 'Process') }
  if (-not $KeepArtifacts -and (Test-Path -LiteralPath $testRoot)) {
    $resolved = [IO.Path]::GetFullPath($testRoot).TrimEnd('\') + '\'
    $workspace = [IO.Path]::GetFullPath($repoRoot).TrimEnd('\') + '\'
    if (-not $resolved.StartsWith($workspace, [StringComparison]::OrdinalIgnoreCase) -or $resolved -notmatch '\\\.scratch\\migration-acceptance-[0-9a-f]+\\?$') { throw 'Refusing to remove migration evidence outside the expected scratch path.' }
    Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
}