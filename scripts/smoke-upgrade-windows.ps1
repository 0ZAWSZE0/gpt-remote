[CmdletBinding()]
param(
  [string]$InstallerA,
  [string]$InstallerB,
  [string]$FailureInstallerB,
  [string]$InterruptionInstallerB,
  [string]$TestRoot,
  [switch]$KeepArtifacts
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Net.Http
$repoRoot = Split-Path -Parent $PSScriptRoot
$product = Get-Content -LiteralPath (Join-Path $repoRoot 'packaging\product.json') -Raw | ConvertFrom-Json
$versionA = [string]$product.version
if (-not $InstallerA) { $InstallerA = Join-Path $repoRoot "output\installer\GPT-Remote-Operations-$versionA-x64.exe" }
if (-not $InstallerB) { throw '-InstallerB is required.' }
if (-not $FailureInstallerB) { throw '-FailureInstallerB is required.' }
foreach ($candidate in @($InstallerA,$InstallerB,$FailureInstallerB) + @($InterruptionInstallerB | Where-Object { $_ })) { if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) { throw "Installer was not found: $candidate" } }
$installerA = [IO.Path]::GetFullPath($InstallerA)
$installerB = [IO.Path]::GetFullPath($InstallerB)
$failureInstallerB = [IO.Path]::GetFullPath($FailureInstallerB)
$interruptionInstallerB = if ($InterruptionInstallerB) { [IO.Path]::GetFullPath($InterruptionInstallerB) } else { $null }
$versionB = [regex]::Match((Split-Path -Leaf $installerB), 'GPT-Remote-Operations-(.+)-x64\.exe$').Groups[1].Value
if ($versionB -notmatch '^\d+\.\d+\.\d+$' -or $versionB -eq $versionA) { throw "Could not resolve a distinct release B version from $installerB." }
if (-not $TestRoot) { $TestRoot = Join-Path $repoRoot ('.scratch\upgrade-acceptance-' + [guid]::NewGuid().ToString('N')) }
$testRoot = [IO.Path]::GetFullPath($TestRoot)
if (Test-Path -LiteralPath $testRoot) { throw "Upgrade acceptance root already exists: $testRoot" }

$installRoot = Join-Path $testRoot 'Programs\GPT Remote Operations'
$localAppData = Join-Path $testRoot 'localappdata'
$appData = Join-Path $testRoot 'appdata'
$tempRoot = Join-Path $testRoot 'temp'
$dataRoot = Join-Path $localAppData 'GPT Remote Operations'
$operationsDataDir = Join-Path $dataRoot 'data'
$runtimeDir = Join-Path $dataRoot 'run'
$descriptorPath = Join-Path $runtimeDir 'supervisor-session.json'
$artifactDir = Join-Path $testRoot 'artifacts'
$fixtureDir = Join-Path $testRoot 'fixtures'
$appServerPidFile = Join-Path $artifactDir 'app-server-fixture.json'
$upgradeStatePath = Join-Path $dataRoot 'upgrade-state.json'
$ambientNode = (Get-Command node.exe -ErrorAction Stop).Source
$commit = (& git -C $repoRoot rev-parse HEAD).Trim()
$systemRoot = $env:SystemRoot
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$taskRoot = "\GPT Remote Operations\$sid"
$taskNames = @("$taskRoot\Service Supervisor", "$taskRoot\Operations App")
$httpClient = $null
$originalEnvironment = @{}
$launchEnvironmentNames = @(
  'GPT_REMOTE_OPERATIONS_RUNTIME_DIR','GPT_REMOTE_OPERATIONS_CONTROL_PIPE','GPT_REMOTE_OPERATIONS_DATA_DIR',
  'GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR','GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR',
  'GPT_REMOTE_OPERATIONS_GATEWAY_PORT','GPT_REMOTE_OPERATIONS_CODEX_PATH',
  'GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE','GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS',
  'GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS','GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS','GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS','GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS'
)
foreach ($name in @('LOCALAPPDATA','APPDATA','TEMP','TMP','PATH') + $launchEnvironmentNames) {
  $originalEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
$userEnvironmentBackup = @{}
$userEnvironmentKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
if ($null -eq $userEnvironmentKey) { throw 'The current-user environment registry key is unavailable.' }
foreach ($name in $launchEnvironmentNames) {
  try {
    $kind = $userEnvironmentKey.GetValueKind($name)
    $value = $userEnvironmentKey.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $userEnvironmentBackup[$name] = [ordered]@{ present = $true; kind = $kind; value = $value }
  } catch [System.IO.IOException] {
    $userEnvironmentBackup[$name] = [ordered]@{ present = $false; kind = $null; value = $null }
  }
}

function Wait-ForValue {
  param([scriptblock]$Probe, [string]$Label, [int]$TimeoutSeconds = 60)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $lastError = $null
  while ((Get-Date) -lt $deadline) {
    try { $value = & $Probe; if ($null -ne $value) { return $value } } catch { $lastError = $_ }
    Start-Sleep -Milliseconds 150
  }
  $suffix = if ($lastError) { " Last error: $($lastError.Exception.Message)" } else { '' }
  throw "Timed out waiting for $Label.$suffix"
}

function Invoke-Installer {
  param([string]$Path)
  $start = [Diagnostics.ProcessStartInfo]::new()
  $start.FileName = $Path
  $start.UseShellExecute = $false
  $start.CreateNoWindow = $true
  foreach ($argument in @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/DIR=' + $installRoot))) { [void]$start.ArgumentList.Add($argument) }
  $process = [Diagnostics.Process]::Start($start)
  if (-not $process.WaitForExit(300000)) { throw "Installer timed out: $Path" }
  return $process.ExitCode
}

function Read-Descriptor {
  if (-not (Test-Path -LiteralPath $descriptorPath -PathType Leaf)) { return $null }
  try { return Get-Content -LiteralPath $descriptorPath -Raw | ConvertFrom-Json } catch { return $null }
}

function Get-SupervisorJson {
  param([string]$Path)
  $descriptor = Read-Descriptor
  if ($null -eq $descriptor) { throw 'Supervisor descriptor is unavailable.' }
  $uri = [Uri]::new("http://127.0.0.1:$($descriptor.port)$Path")
  $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Get, $uri)
  try {
    $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', [string]$descriptor.token)
    [void]$request.Headers.TryAddWithoutValidation('X-Operations-Protocol-Major','1')
    $response = $httpClient.SendAsync($request).GetAwaiter().GetResult()
    try {
      $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      if (-not $response.IsSuccessStatusCode) { throw "Supervisor API $Path returned $([int]$response.StatusCode): $body" }
      return $body | ConvertFrom-Json
    } finally { $response.Dispose() }
  } finally { $request.Dispose() }
}

function Invoke-SupervisorOperation {
  param([string]$ServiceId,[string]$Action,[string]$Confirmation)
  $descriptor = Read-Descriptor
  $uri = [Uri]::new("http://127.0.0.1:$($descriptor.port)/v1/services/$ServiceId/operations")
  $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $uri)
  try {
    $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', [string]$descriptor.token)
    [void]$request.Headers.TryAddWithoutValidation('X-Operations-Protocol-Major','1')
    $body = [ordered]@{ clientOperationId = 'upgrade-' + $Action + '-' + [guid]::NewGuid().ToString('N'); action = $Action; confirmation = $Confirmation } | ConvertTo-Json -Compress
    $request.Content = [System.Net.Http.StringContent]::new($body, [Text.Encoding]::UTF8, 'application/json')
    $response = $httpClient.SendAsync($request).GetAwaiter().GetResult()
    try {
      $responseBody = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      if (-not $response.IsSuccessStatusCode) { throw "Operation $Action/$ServiceId returned $([int]$response.StatusCode): $responseBody" }
      return $responseBody | ConvertFrom-Json
    } finally { $response.Dispose() }
  } finally { $request.Dispose() }
}

function Wait-Operation {
  param([string]$OperationId)
  return Wait-ForValue -Label "operation $OperationId" -TimeoutSeconds 90 -Probe {
    $operation = Get-SupervisorJson -Path ('/v1/operations/' + $OperationId)
    if ($operation.status -in @('succeeded','failed','stop-timed-out','waiting-for-user-choice')) { return $operation }
    return $null
  }
}

function Wait-GatewayRunning {
  param([string]$Token)
  return Wait-ForValue -Label 'Gateway running after suite activation' -TimeoutSeconds 90 -Probe {
    $candidate = Read-Descriptor
    if ($null -eq $candidate -or $candidate.instanceId -eq $Token) { return $null }
    try {
      $services = Get-SupervisorJson -Path '/v1/services'
      $gateway = @($services.services | Where-Object { $_.serviceId -eq 'gateway' }) | Select-Object -First 1
      if ($gateway.lifecycleState -eq 'running' -and $gateway.healthState -eq 'healthy') { return [ordered]@{ descriptor = $candidate; services = $services } }
    } catch {}
    return $null
  }
}

function Get-ActiveVersion {
  $path = Join-Path $installRoot 'active-version.json'
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
  return Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
}

function Get-TaskXml {
  $output = & (Join-Path $systemRoot 'System32\schtasks.exe') '/Query' '/TN' $taskNames[0] '/XML' 2>$null
  if ($LASTEXITCODE -ne 0) { return $null }
  return ($output -join "`n")
}

function Assert-ManifestIntegrity {
  param([string]$Version)
  $root = Join-Path $installRoot "versions\$Version"
  $manifest = Get-Content -LiteralPath (Join-Path $root 'install-manifest.json') -Raw | ConvertFrom-Json
  foreach ($artifact in $manifest.artifacts) {
    $path = Join-Path $root ($artifact.path -replace '/', '\')
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Manifest artifact is missing: $($artifact.path)" }
    $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -ne $artifact.sha256) { throw "Manifest hash mismatch: $($artifact.path)" }
  }
  return [ordered]@{ version = [string]$manifest.version; artifactCount = @($manifest.artifacts).Count; manifestSha256 = (Get-FileHash -LiteralPath (Join-Path $root 'install-manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant() }
}

function Read-DesiredStates {
  $inspectionText = & $ambientNode (Join-Path $repoRoot 'scripts\gateway-data-fixture.mjs') inspect-supervisor --database (Join-Path $operationsDataDir 'supervisor.db')
  if ($LASTEXITCODE -ne 0) { throw 'Could not inspect Supervisor Desired State.' }
  return ($inspectionText | ConvertFrom-Json)
}

function Assert-RestoredDesiredState {
  param([string]$Label)
  $desired = Read-DesiredStates
  $gateway = @($desired.desiredStates | Where-Object { $_.service_id -eq 'gateway' }) | Select-Object -First 1
  $hostAgent = @($desired.desiredStates | Where-Object { $_.service_id -eq 'host-agent' }) | Select-Object -First 1
  if ($gateway.desired_state -ne 'running' -or $hostAgent.desired_state -ne 'stopped') { throw "$Label did not restore Gateway=running, Host Agent=stopped." }
  $services = Get-SupervisorJson -Path '/v1/services'
  $observedGateway = @($services.services | Where-Object { $_.serviceId -eq 'gateway' }) | Select-Object -First 1
  $observedHost = @($services.services | Where-Object { $_.serviceId -eq 'host-agent' }) | Select-Object -First 1
  if ($observedGateway.desiredState -ne 'running' -or $observedHost.desiredState -ne 'stopped') { throw "$Label observation Desired State mismatch." }
  return [ordered]@{ gateway = $observedGateway.desiredState; hostAgent = $observedHost.desiredState }
}

try {
  New-Item -ItemType Directory -Path $localAppData,$appData,$tempRoot,$artifactDir,$fixtureDir -Force | Out-Null
  $env:LOCALAPPDATA = $localAppData
  $env:APPDATA = $appData
  $env:TEMP = $tempRoot
  $env:TMP = $tempRoot
  $env:PATH = (@((Join-Path $systemRoot 'System32'), $systemRoot) -join ';')
  $fixtureCommandPath = Join-Path $fixtureDir 'codex-fixture.cmd'
  $fixtureModule = Join-Path $fixtureDir 'app-server-fixture.mjs'
  Copy-Item -LiteralPath (Join-Path $repoRoot 'apps\host-agent\tests\fixtures\app-server-fixture.mjs') -Destination $fixtureModule -Force
  [IO.File]::WriteAllText($fixtureCommandPath, '@echo off' + [Environment]::NewLine + '"' + $ambientNode + '" "%~dp0app-server-fixture.mjs" %*' + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
  $env:GPT_REMOTE_OPERATIONS_CODEX_PATH = $fixtureCommandPath
  $env:GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE = $appServerPidFile
  $env:GPT_REMOTE_OPERATIONS_RUNTIME_DIR = $runtimeDir
  $env:GPT_REMOTE_OPERATIONS_CONTROL_PIPE = '\\.\pipe\GPTRemoteOperations.Upgrade.' + [guid]::NewGuid().ToString('N')
  $env:GPT_REMOTE_OPERATIONS_DATA_DIR = Join-Path $dataRoot 'data'
  $env:GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR = Join-Path $dataRoot 'gateway-data'
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR = Join-Path $dataRoot 'host-agent-data'
  $env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT = [string]({ $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0); try{$listener.Start();return ([Net.IPEndPoint]$listener.LocalEndpoint).Port}finally{$listener.Stop()} }.Invoke())
  $env:GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS = '100'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS = '50'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS = '500'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS = '2000'
  $env:GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS = '15000'
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS = '15000'
  $env:GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS = '1500'
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS = '1500'
  foreach ($name in $launchEnvironmentNames) {
    $userEnvironmentKey.SetValue($name, [Environment]::GetEnvironmentVariable($name, 'Process'), [Microsoft.Win32.RegistryValueKind]::String)
  }
  $userEnvironmentKey.Flush()
  $handler = [System.Net.Http.HttpClientHandler]::new(); $handler.UseProxy = $false
  $httpClient = [System.Net.Http.HttpClient]::new($handler)

  $installACode = Invoke-Installer -Path $installerA
  if ($installACode -ne 0) { throw "Installer A exited with $installACode." }
  $initial = Read-Descriptor
  if ($null -eq $initial) {
    $supervisorAExecutable = Join-Path $installRoot "versions\$versionA\gpt-remote-service-supervisor.exe"
    $supervisorAVersionRoot = Split-Path -Parent $supervisorAExecutable
    $supervisorAStdout = Join-Path $artifactDir 'supervisor-a.stdout.log'
    $supervisorAStderr = Join-Path $artifactDir 'supervisor-a.stderr.log'
    $manualSupervisorA = Start-Process -FilePath $supervisorAExecutable -WorkingDirectory $supervisorAVersionRoot -WindowStyle Hidden -RedirectStandardOutput $supervisorAStdout -RedirectStandardError $supervisorAStderr -PassThru
    $initial = Wait-ForValue -Label 'Supervisor A descriptor' -TimeoutSeconds 60 -Probe {
      $candidate = Read-Descriptor
      if ($candidate) { return $candidate }
      $manualSupervisorA.Refresh()
      if ($manualSupervisorA.HasExited) { throw "Supervisor A exited with code $($manualSupervisorA.ExitCode)." }
      return $null
    }
  }
  $services = Wait-ForValue -Label 'healthy three-service tree under A' -TimeoutSeconds 90 -Probe {
    try {
      $candidate = Get-SupervisorJson -Path '/v1/services'
      $candidateGateway = @($candidate.services | Where-Object { $_.serviceId -eq 'gateway' }) | Select-Object -First 1
      if (@($candidate.services).Count -eq 3 -and $candidateGateway.lifecycleState -eq 'running' -and $candidateGateway.healthState -eq 'healthy') { return $candidate }
    } catch {}
    return $null
  }
  $gatewayA = @($services.services | Where-Object { $_.serviceId -eq 'gateway' }) | Select-Object -First 1
  if ($gatewayA.lifecycleState -ne 'running' -or $gatewayA.healthState -ne 'healthy') { throw 'Installer A did not start a healthy Gateway.' }
  $activeA = Get-ActiveVersion
  if ($activeA.version -ne $versionA) { throw 'Installer A active version is inconsistent.' }
  $hostAgentA = @($services.services | Where-Object { $_.serviceId -eq 'host-agent' }) | Select-Object -First 1
  if ($hostAgentA.lifecycleState -eq 'stopped' -and $hostAgentA.desiredState -eq 'stopped') {
    $hostStopResult = [ordered]@{ status = 'already-stopped' }
  } else {
    $hostStop = Invoke-SupervisorOperation -ServiceId 'host-agent' -Action 'stop' -Confirmation 'host-agent'
    $hostStopResult = Wait-Operation -OperationId ([string]$hostStop.id)
    if ($hostStopResult.status -ne 'succeeded') { throw "Initial Host Agent stop returned $($hostStopResult.status)." }
  }
  $desiredBefore = Assert-RestoredDesiredState -Label 'Version A preparation'
  [IO.File]::WriteAllText((Join-Path $dataRoot 'upgrade-data-marker.txt'), 'must-survive-a-to-b', [Text.UTF8Encoding]::new($false))
  $dataMarkerHash = (Get-FileHash -LiteralPath (Join-Path $dataRoot 'upgrade-data-marker.txt') -Algorithm SHA256).Hash.ToLowerInvariant()
  $supervisorAPid = [int]$initial.pid
  $taskXmlA = Get-TaskXml
  $taskAPattern = 'versions[/\\]' + [regex]::Escape($versionA) + '[/\\]gpt-remote-service-supervisor\.exe'
  if (-not $taskXmlA -or $taskXmlA -notmatch $taskAPattern) { throw 'Task A does not target the active A Supervisor.' }

  $interruptionEvidence = $null
  if ($interruptionInstallerB) {
    $interruptionExitCode = Invoke-Installer -Path $interruptionInstallerB
    if ($interruptionExitCode -eq 0) { throw 'Post-shutdown interruption installer unexpectedly succeeded.' }
    $interruptionRecovered = Wait-GatewayRunning -Token ([string]$initial.instanceId)
    $interruptionActive = Get-ActiveVersion
    if ($interruptionActive.version -ne $versionA) { throw 'Interrupted upgrade changed the active version.' }
    $interruptionTaskXml = Get-TaskXml
    if ($interruptionTaskXml -notmatch $taskAPattern) { throw 'Interrupted upgrade did not retain the A task action.' }
    $interruptionDesired = Assert-RestoredDesiredState -Label 'Interrupted upgrade recovery'
    $interruptionState = Wait-ForValue -Label 'preserved pre-activation rollback state' -TimeoutSeconds 30 -Probe { if (Test-Path -LiteralPath $upgradeStatePath -PathType Leaf) { $candidate = Get-Content -LiteralPath $upgradeStatePath -Raw | ConvertFrom-Json; if ($candidate.phase -eq 'backup_complete') { return $candidate } }; return $null }
    if ((Get-FileHash -LiteralPath (Join-Path $dataRoot 'upgrade-data-marker.txt') -Algorithm SHA256).Hash.ToLowerInvariant() -ne $dataMarkerHash) { throw 'Interrupted upgrade changed the operational data marker.' }
    $interruptionEvidence = [ordered]@{
      sha256 = (Get-FileHash -LiteralPath $interruptionInstallerB -Algorithm SHA256).Hash.ToLowerInvariant()
      version = $versionB
      exitCode = $interruptionExitCode
      injection = 'post-shutdown'
      activeVersion = $interruptionActive.version
      taskTargetVersion = $versionA
      upgradedProcessDescriptor = $interruptionRecovered.descriptor.instanceId
      desiredState = $interruptionDesired
      rollbackPhase = $interruptionState.phase
      noForceKill = $true
    }
  }

  $failureExitCode = Invoke-Installer -Path $failureInstallerB
  $rollback = Wait-GatewayRunning -Token ([string]$initial.instanceId)
  $activeAfterFailure = Get-ActiveVersion
  if ($activeAfterFailure.version -ne $versionA) { throw 'Activation failure did not restore the previous active version.' }
  if ($null -eq (Get-Process -Id $supervisorAPid -ErrorAction SilentlyContinue)) { } else { throw 'Old Supervisor A process survived the upgrade shutdown path.' }
  $failureState = Wait-ForValue -Label 'rollback upgrade state' -TimeoutSeconds 30 -Probe { if (Test-Path -LiteralPath $upgradeStatePath -PathType Leaf) { $candidate = Get-Content -LiteralPath $upgradeStatePath -Raw | ConvertFrom-Json; if ($candidate.phase -eq 'rolled_back') { return $candidate } }; return $null }
  $taskXmlAfterFailure = Get-TaskXml
  if ($taskXmlAfterFailure -notmatch $taskAPattern) { throw 'Rollback did not restore the A task action.' }
  $desiredAfterFailure = Assert-RestoredDesiredState -Label 'Rollback'
  if ((Get-FileHash -LiteralPath (Join-Path $dataRoot 'upgrade-data-marker.txt') -Algorithm SHA256).Hash.ToLowerInvariant() -ne $dataMarkerHash) { throw 'Rollback changed the operational data marker.' }

  $normalExitCode = Invoke-Installer -Path $installerB
  if ($normalExitCode -ne 0) { throw "Version B installer exited with $normalExitCode." }
  $upgraded = Wait-GatewayRunning -Token ([string]$rollback.descriptor.instanceId)
  $activeB = Get-ActiveVersion
  if ($activeB.version -ne $versionB) { throw 'Normal upgrade did not activate version B.' }
  $taskXmlB = Get-TaskXml
  $taskBPattern = 'versions[/\\]' + [regex]::Escape($versionB) + '[/\\]gpt-remote-service-supervisor\.exe'
  if ($taskXmlB -notmatch $taskBPattern) { throw 'Upgrade did not re-register the task to version B.' }
  $desiredAfterUpgrade = Assert-RestoredDesiredState -Label 'Normal upgrade'
  $activatedState = Wait-ForValue -Label 'activated upgrade state' -TimeoutSeconds 30 -Probe { if (Test-Path -LiteralPath $upgradeStatePath -PathType Leaf) { $candidate = Get-Content -LiteralPath $upgradeStatePath -Raw | ConvertFrom-Json; if ($candidate.phase -eq 'activated') { return $candidate } }; return $null }
  $manifestA = Assert-ManifestIntegrity -Version $versionA
  $manifestB = Assert-ManifestIntegrity -Version $versionB
  if (-not (Test-Path -LiteralPath (Join-Path $installRoot "versions\$versionA") -PathType Container) -or -not (Test-Path -LiteralPath (Join-Path $installRoot "versions\$versionB") -PathType Container)) { throw 'Upgrade did not retain both version payloads.' }
  if ((Get-FileHash -LiteralPath (Join-Path $dataRoot 'upgrade-data-marker.txt') -Algorithm SHA256).Hash.ToLowerInvariant() -ne $dataMarkerHash) { throw 'Normal upgrade changed the operational data marker.' }

  $evidence = [ordered]@{
    schemaVersion = 1
    phase = 'upgrade'
    commit = $commit
    osBuild = [Environment]::OSVersion.Version.ToString()
    installerA = [ordered]@{ sha256 = (Get-FileHash -LiteralPath $installerA -Algorithm SHA256).Hash.ToLowerInvariant(); version = $versionA; exitCode = $installACode }
    installerB = [ordered]@{ sha256 = (Get-FileHash -LiteralPath $installerB -Algorithm SHA256).Hash.ToLowerInvariant(); version = $versionB; exitCode = $normalExitCode }
    failureInstallerB = [ordered]@{ sha256 = (Get-FileHash -LiteralPath $failureInstallerB -Algorithm SHA256).Hash.ToLowerInvariant(); version = $versionB; exitCode = $failureExitCode; injection = 'activation' }
    gracefulStop = [ordered]@{ oldSupervisorPidAbsent = $true; descriptorReplaced = $true }
    versionReplacement = [ordered]@{ activeBefore = $versionA; activeAfterFailure = $activeAfterFailure.version; activeAfterSuccess = $activeB.version; bothVersionPayloadsPresent = $true; manifestA = $manifestA; manifestB = $manifestB }
    taskReRegistration = [ordered]@{ beforeTargetVersion = $versionA; afterFailureTargetVersion = $versionA; afterSuccessTargetVersion = $versionB }
    desiredState = [ordered]@{ before = $desiredBefore; afterFailure = $desiredAfterFailure; afterSuccess = $desiredAfterUpgrade }
    rollback = [ordered]@{ phase = $failureState.phase; activeVersion = $activeAfterFailure.version; recovered = $true }
    activation = [ordered]@{ phase = $activatedState.phase; previousVersion = $versionA; activeVersion = $versionB }
    dataMarker = [ordered]@{ sha256 = $dataMarkerHash; preserved = $true }
    taskNames = @('Service Supervisor', 'Operations App')
  }
  if ($null -ne $interruptionEvidence) { $evidence.interruption = $interruptionEvidence }
  $evidence | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $artifactDir 'evidence.json')
  Write-Host 'UPGRADE_ACCEPTANCE_PASS'
  Write-Host "INSTALLER_A_SHA256=$($evidence.installerA.sha256)"
  Write-Host "INSTALLER_B_SHA256=$($evidence.installerB.sha256)"
  Write-Host "FAILURE_INSTALLER_B_SHA256=$($evidence.failureInstallerB.sha256)"
  Write-Host 'UPGRADE_FAILURE_ROLLBACK=true'
  if ($null -ne $interruptionEvidence) { Write-Host 'UPGRADE_INTERRUPTION_RESTART=true' }
  Write-Host 'UPGRADE_SUCCESS_AND_DESIRED_STATE=true'
  Write-Host "EVIDENCE=$(Join-Path $artifactDir 'evidence.json')"
} finally {
  $recovery = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
  $uninstaller = Join-Path $installRoot 'unins000.exe'
  if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
    try {
      $start = [Diagnostics.ProcessStartInfo]::new()
      $start.FileName = $uninstaller
      $start.UseShellExecute = $false
      $start.CreateNoWindow = $true
      foreach ($argument in @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/DELETEOPERATIONSDATA','/CONFIRMDELETEDATA')) { [void]$start.ArgumentList.Add($argument) }
      $process = [Diagnostics.Process]::Start($start)
      [void]$process.WaitForExit(180000)
    } catch { Write-Warning "Upgrade cleanup uninstall failed: $($_.Exception.Message)" }
  } elseif (Test-Path -LiteralPath $recovery -PathType Leaf) {
    foreach ($verb in @('shutdown','remove-app','remove')) {
      try { $process = Start-Process -FilePath $recovery -ArgumentList @($verb) -WorkingDirectory $installRoot -WindowStyle Hidden -Wait -PassThru; if ($process.ExitCode -ne 0) { Write-Warning "Upgrade cleanup helper $verb exited $($process.ExitCode)." } } catch { Write-Warning "Upgrade cleanup helper $verb failed: $($_.Exception.Message)" }
    }
  }
  if ($httpClient) { $httpClient.Dispose() }
  foreach ($name in $originalEnvironment.Keys) { [Environment]::SetEnvironmentVariable($name, $originalEnvironment[$name], 'Process') }
  if ($null -ne $userEnvironmentKey) {
    foreach ($name in $launchEnvironmentNames) {
      $backup = $userEnvironmentBackup[$name]
      if ($backup.present) { $userEnvironmentKey.SetValue($name, $backup.value, $backup.kind) } else { $userEnvironmentKey.DeleteValue($name, $false) }
    }
    $userEnvironmentKey.Flush()
    $userEnvironmentKey.Dispose()
  }
  if (-not $KeepArtifacts -and (Test-Path -LiteralPath $testRoot)) {
    $resolved = [IO.Path]::GetFullPath($testRoot).TrimEnd('\') + '\'
    $workspace = [IO.Path]::GetFullPath($repoRoot).TrimEnd('\') + '\'
    if (-not $resolved.StartsWith($workspace, [StringComparison]::OrdinalIgnoreCase) -or $resolved -notmatch '\\\.scratch\\upgrade-acceptance-[0-9a-f]+\\?$') { throw 'Refusing to remove upgrade evidence outside the expected scratch path.' }
    Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
}
