[CmdletBinding()]
param(
  [ValidateRange(1, 65535)]
  [int]$GatewayPort = 18787,
  [switch]$SkipBuild,
  [switch]$NoLaunch
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repoRoot = Split-Path -Parent $PSScriptRoot
$operationsRoot = Join-Path $env:LOCALAPPDATA 'GPT Remote Operations'
$runtimeDir = Join-Path $operationsRoot 'run'
$descriptorPath = Join-Path $runtimeDir 'supervisor-session.json'
$supervisorLogPath = Join-Path $operationsRoot 'logs\supervisor.log'
$supervisorExe = Join-Path $repoRoot 'apps\service-supervisor\target\release\gpt-remote-service-supervisor.exe'
$recoveryExe = Join-Path $repoRoot 'apps\service-supervisor\target\release\gpt-remote-operations-recovery.exe'
$hostAgentExe = Join-Path $repoRoot 'apps\host-agent\target\release\gpt-remote-host-agent.exe'
$gatewayEntrypoint = Join-Path $repoRoot 'apps\gateway\dist\index.js'
$passwordAdminEntrypoint = Join-Path $repoRoot 'apps\gateway\dist\cli\password-admin.js'
$webDist = Join-Path $repoRoot 'apps\web\dist'
$operationsExe = Join-Path $repoRoot 'apps\operations-app\build\windows\x64\runner\Release\gpt_remote_operations.exe'
$operationsWorkingDirectory = Split-Path -Parent $operationsExe
$healthUri = "http://127.0.0.1:$GatewayPort/api/health"

function Write-Step {
  param([Parameter(Mandatory = $true)][string]$Message)
  Write-Host "[rebuild-start] $Message"
}

function Resolve-CommandPath {
  param([Parameter(Mandatory = $true)][string[]]$Names)
  foreach ($name in $Names) {
    $command = Get-Command $name -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { return $command.Source }
  }
  throw "Required command was not found: $($Names -join ', ')"
}

function Invoke-Checked {
  param(
    [Parameter(Mandatory = $true)][string]$Label,
    [Parameter(Mandatory = $true)][string]$FilePath,
    [Parameter(Mandatory = $true)][string[]]$Arguments
  )

  Write-Step $Label
  & $FilePath @Arguments
  if ($LASTEXITCODE -ne 0) {
    throw "$Label failed with exit code $LASTEXITCODE"
  }
}

function Wait-ForExit {
  param(
    [Parameter(Mandatory = $true)][string]$ProcessName,
    [int]$TimeoutSeconds = 20
  )

  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  do {
    $remaining = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue)
    if ($remaining.Count -eq 0) { return }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)

  throw "$ProcessName did not stop within $TimeoutSeconds seconds"
}

function Stop-OperationsApplication {
  $applications = @(Get-Process -Name 'gpt_remote_operations' -ErrorAction SilentlyContinue)
  if ($applications.Count -eq 0) { return }

  Write-Step "Stopping Operations App (PID: $($applications.Id -join ', '))"
  foreach ($application in $applications) {
    Stop-Process -Id $application.Id -Force -ErrorAction SilentlyContinue
  }
  Wait-ForExit -ProcessName 'gpt_remote_operations' -TimeoutSeconds 10
}

function Stop-ServiceSupervisor {
  $supervisors = @(Get-Process -Name 'gpt-remote-service-supervisor' -ErrorAction SilentlyContinue)
  if ($supervisors.Count -eq 0) { return }

  Write-Step "Stopping Service Supervisor (PID: $($supervisors.Id -join ', '))"
  if (Test-Path -LiteralPath $recoveryExe -PathType Leaf) {
    try {
      $shutdown = Start-Process -FilePath $recoveryExe -ArgumentList 'shutdown' -WorkingDirectory (Split-Path -Parent $recoveryExe) -WindowStyle Hidden -Wait -PassThru
      if ($shutdown.ExitCode -ne 0) {
        Write-Warning "Graceful shutdown helper exited with code $($shutdown.ExitCode); falling back to process termination."
      }
    } catch {
      Write-Warning "Graceful shutdown helper failed: $($_.Exception.Message)"
    }
  }

  $deadline = (Get-Date).AddSeconds(20)
  do {
    $remaining = @(Get-Process -Name 'gpt-remote-service-supervisor' -ErrorAction SilentlyContinue)
    if ($remaining.Count -eq 0) { return }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)

  foreach ($supervisor in $remaining) {
    Stop-Process -Id $supervisor.Id -Force -ErrorAction SilentlyContinue
  }
  Wait-ForExit -ProcessName 'gpt-remote-service-supervisor' -TimeoutSeconds 10
}

function Stop-OrphanedDevelopmentChildren {
  $escapedGatewayEntrypoint = [regex]::Escape($gatewayEntrypoint)
  $escapedHostAgent = [regex]::Escape($hostAgentExe)
  $orphans = @(Get-CimInstance Win32_Process | Where-Object {
      ($_.Name -eq 'gpt-remote-host-agent.exe' -and $_.ExecutablePath -eq $hostAgentExe) -or
      ($_.Name -eq 'node.exe' -and $_.CommandLine -match $escapedGatewayEntrypoint)
    })

  if ($orphans.Count -eq 0) { return }
  Write-Step "Stopping orphaned development services (PID: $($orphans.ProcessId -join ', '))"
  foreach ($orphan in $orphans) {
    Stop-Process -Id $orphan.ProcessId -Force -ErrorAction SilentlyContinue
  }
}

function Assert-GatewayPortAvailable {
  $listeners = @(Get-NetTCPConnection -State Listen -LocalPort $GatewayPort -ErrorAction SilentlyContinue)
  if ($listeners.Count -eq 0) { return }

  $owners = @($listeners.OwningProcess | Sort-Object -Unique)
  $ownedByThisProject = $true
  foreach ($ownerPid in $owners) {
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$ownerPid" -ErrorAction SilentlyContinue
    if (-not $process -or $process.Name -ne 'node.exe' -or $process.CommandLine -notmatch [regex]::Escape($gatewayEntrypoint)) {
      $ownedByThisProject = $false
      break
    }
  }

  if (-not $ownedByThisProject) {
    throw "TCP port $GatewayPort is already in use by a process that is not this workspace's Gateway."
  }

  foreach ($ownerPid in $owners) {
    Stop-Process -Id $ownerPid -Force -ErrorAction SilentlyContinue
  }
  Start-Sleep -Milliseconds 500
}

Stop-OperationsApplication
Stop-ServiceSupervisor
Stop-OrphanedDevelopmentChildren
Assert-GatewayPortAvailable

if (-not $SkipBuild) {
  $pnpm = Resolve-CommandPath -Names @('pnpm.cmd', 'pnpm.exe', 'pnpm')
  $cargo = Resolve-CommandPath -Names @('cargo.exe', 'cargo')

  Push-Location $repoRoot
  try {
    Invoke-Checked -Label 'Building TypeScript packages' -FilePath $pnpm -Arguments @('build')
    Invoke-Checked -Label 'Building Service Supervisor' -FilePath $cargo -Arguments @('build', '--release', '--manifest-path', 'apps\service-supervisor\Cargo.toml')
    Invoke-Checked -Label 'Building Host Agent' -FilePath $cargo -Arguments @('build', '--release', '--manifest-path', 'apps\host-agent\Cargo.toml')
    Invoke-Checked -Label 'Building Operations App' -FilePath $pnpm -Arguments @('operations:build')
  } finally {
    Pop-Location
  }
}

$requiredArtifacts = @(
  $supervisorExe,
  $hostAgentExe,
  $gatewayEntrypoint,
  $passwordAdminEntrypoint,
  $webDist,
  $operationsExe
)
foreach ($artifact in $requiredArtifacts) {
  if (-not (Test-Path -LiteralPath $artifact)) {
    throw "Required artifact is missing after build: $artifact"
  }
}

$nodeExe = Resolve-CommandPath -Names @('node.exe', 'node')
New-Item -ItemType Directory -Path $runtimeDir -Force | Out-Null
New-Item -ItemType Directory -Path (Split-Path -Parent $supervisorLogPath) -Force | Out-Null

$env:GPT_REMOTE_OPERATIONS_RUNTIME_DIR = $runtimeDir
$env:GPT_REMOTE_OPERATIONS_DATA_DIR = Join-Path $operationsRoot 'data'
$env:GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR = Join-Path $operationsRoot 'gateway-data'
$env:GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR = Join-Path $operationsRoot 'host-agent-data'
$env:GPT_REMOTE_OPERATIONS_SUPERVISOR_LOG = $supervisorLogPath
$env:GPT_REMOTE_OPERATIONS_NODE = $nodeExe
$env:GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT = $gatewayEntrypoint
$env:GPT_REMOTE_OPERATIONS_GATEWAY_PASSWORD_ADMIN_ENTRYPOINT = $passwordAdminEntrypoint
$env:GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST = $webDist
$env:GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM = $hostAgentExe
$env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT = [string]$GatewayPort

Remove-Item -LiteralPath $descriptorPath -Force -ErrorAction SilentlyContinue
$launchStartedAt = (Get-Date).ToUniversalTime()
$operations = $null
$supervisor = $null

if (-not $NoLaunch) {
  Write-Step "Starting Operations App from $operationsExe"
  $operations = Start-Process -FilePath $operationsExe -WorkingDirectory $operationsWorkingDirectory -PassThru

  $windowDeadline = (Get-Date).AddSeconds(20)
  do {
    if ($operations.HasExited) {
      throw "Operations App exited during startup with code $($operations.ExitCode)."
    }
    $operations.Refresh()
    if ($operations.MainWindowHandle -ne 0) { break }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $windowDeadline)

  if ($operations.MainWindowHandle -eq 0) {
    throw 'Operations App did not create its main window within 20 seconds.'
  }
} else {
  Write-Step "Starting Service Supervisor from $supervisorExe"
  $supervisor = Start-Process -FilePath $supervisorExe -WorkingDirectory (Split-Path -Parent $supervisorExe) -WindowStyle Hidden -PassThru
}

$sessionDeadline = (Get-Date).AddSeconds(45)
$session = $null
do {
  if ($operations -and $operations.HasExited) {
    throw "Operations App exited before its Supervisor became ready. See $supervisorLogPath"
  }
  if ($supervisor -and $supervisor.HasExited) {
    throw "Service Supervisor exited during startup with code $($supervisor.ExitCode). See $supervisorLogPath"
  }

  if (Test-Path -LiteralPath $descriptorPath -PathType Leaf) {
    try {
      $candidate = Get-Content -LiteralPath $descriptorPath -Raw | ConvertFrom-Json
      $candidatePid = [int]$candidate.pid
      if ($NoLaunch) {
        if ($candidatePid -eq $supervisor.Id) { $session = $candidate }
      } else {
        $candidateProcess = Get-CimInstance Win32_Process -Filter "ProcessId=$candidatePid" -ErrorAction SilentlyContinue
        if ($candidateProcess -and $candidateProcess.ParentProcessId -eq $operations.Id) {
          $session = $candidate
        }
      }
    } catch {
      # The Supervisor writes the descriptor atomically; retry while startup is in progress.
    }
  }
  if ($session) { break }
  Start-Sleep -Milliseconds 250
} while ((Get-Date) -lt $sessionDeadline)

if (-not $session) {
  throw "The Supervisor did not publish a matching session descriptor. See $supervisorLogPath"
}

Write-Step "Waiting for Gateway health at $healthUri"
$healthDeadline = (Get-Date).AddSeconds(120)
$gatewayHealthy = $false
do {
  if ($operations -and $operations.HasExited) {
    throw "Operations App exited while waiting for Gateway health. See $supervisorLogPath"
  }
  if ($supervisor -and $supervisor.HasExited) {
    throw "Service Supervisor exited while waiting for Gateway health. See $supervisorLogPath"
  }
  try {
    $response = Invoke-WebRequest -Uri $healthUri -UseBasicParsing -TimeoutSec 3
    $health = $response.Content | ConvertFrom-Json
    if ($response.StatusCode -eq 200 -and $health.ok -eq $true -and $health.service -eq 'gpt-remote-gateway') {
      $gatewayHealthy = $true
      break
    }
  } catch {
    # Startup reconciliation can take several probe intervals.
  }
  Start-Sleep -Milliseconds 500
} while ((Get-Date) -lt $healthDeadline)

if (-not $gatewayHealthy) {
  $tail = Get-Content -LiteralPath $supervisorLogPath -Tail 60 -ErrorAction SilentlyContinue
  throw "Gateway did not become healthy within 120 seconds.`n$($tail -join [Environment]::NewLine)"
}

Write-Host ''
Write-Host 'GPT Remote is ready.'
Write-Host "  Gateway:    $healthUri"
Write-Host "  Supervisor: PID $($session.pid), port $($session.port)"
if ($operations) {
  Write-Host "  App:        PID $($operations.Id)"
}