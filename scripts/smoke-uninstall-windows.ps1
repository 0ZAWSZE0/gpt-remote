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
if (-not $InstallerPath) {
  $InstallerPath = Join-Path $repoRoot "output\installer\GPT-Remote-Operations-$version-x64.exe"
}
$installerPath = [System.IO.Path]::GetFullPath($InstallerPath)
if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) {
  throw "Installer was not found at $installerPath."
}
if (-not $TestRoot) {
  $TestRoot = Join-Path $repoRoot ('.scratch\uninstall-smoke-' + [guid]::NewGuid().ToString('N'))
}
$testRoot = [System.IO.Path]::GetFullPath($TestRoot)
if (Test-Path -LiteralPath $testRoot) {
  throw "Uninstall smoke root already exists: $testRoot"
}
$installRoot = Join-Path $testRoot 'Programs\GPT Remote Operations'
$localAppData = Join-Path $testRoot 'localappdata'
$appData = Join-Path $testRoot 'appdata'
$tempRoot = Join-Path $testRoot 'temp'
$dataRoot = Join-Path $localAppData 'GPT Remote Operations'
$preserveSentinel = Join-Path $dataRoot 'preserve\preserve-sentinel.txt'
$deleteSentinel = Join-Path $dataRoot 'delete\delete-sentinel.txt'
$codexHome = Join-Path $testRoot 'profile\.codex'
$codexSentinel = Join-Path $codexHome 'auth.json'
$artifactDir = Join-Path $testRoot 'artifacts'
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$taskRoot = "\GPT Remote Operations\$sid"
$taskNames = @("$taskRoot\Service Supervisor", "$taskRoot\Operations App")
$registryKeys = @(
  'HKCU:\Software\Classes\gptremote-recovery',
  'HKCU:\Software\Classes\AppUserModelId\GPTRemote.Operations',
  'HKCU:\Software\GPT Remote Operations'
)
$envNames = @('LOCALAPPDATA','APPDATA','TEMP','TMP','PATH')
$originalEnvironment = @{}
foreach ($name in $envNames) { $originalEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
$success = $false

function Get-TaskPresent {
  param([string]$TaskPath)
  $previous = $ErrorActionPreference
  try {
    $ErrorActionPreference = 'SilentlyContinue'
    & (Join-Path $env:SystemRoot 'System32\schtasks.exe') '/Query' '/TN' $TaskPath /FO LIST 2>$null | Out-Null
    return $LASTEXITCODE -eq 0
  } finally {
    $ErrorActionPreference = $previous
  }
}

function Invoke-Installer {
  $arguments = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/DIR="' + $installRoot + '"')) -join ' '
  $process = Start-Process -FilePath $installerPath -ArgumentList $arguments -WorkingDirectory $testRoot -WindowStyle Hidden -Wait -PassThru
  if ($process.ExitCode -ne 0) { throw "Installer exited with code $($process.ExitCode)." }
}

function Invoke-UninstallWrapper {
  param([string[]]$ExtraArguments = @())
  $uninstallScript = Join-Path $repoRoot 'scripts\uninstall-windows.ps1'
  $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + $uninstallScript + '" -InstallRoot "' + $installRoot + '"'
  if ($ExtraArguments.Count -gt 0) { $arguments += ' ' + ($ExtraArguments -join ' ') }
  $process = Start-Process -FilePath 'powershell' -ArgumentList $arguments -WorkingDirectory $repoRoot -WindowStyle Hidden -Wait -PassThru
  if ($process.ExitCode -ne 0) { throw "Uninstall wrapper exited with code $($process.ExitCode)." }
}

try {
  New-Item -ItemType Directory -Path $localAppData,$appData,$tempRoot,$artifactDir,$codexHome -Force | Out-Null
  $env:LOCALAPPDATA = $localAppData
  $env:APPDATA = $appData
  $env:TEMP = $tempRoot
  $env:TMP = $tempRoot
  $env:PATH = (@((Join-Path $env:SystemRoot 'System32'), $env:SystemRoot) -join ';')

  Invoke-Installer
  foreach ($required in @(
    (Join-Path $installRoot 'active-version.json'),
    (Join-Path $installRoot 'gpt-remote-operations-recovery.exe'),
    (Join-Path $installRoot "versions\$version\gpt-remote-service-supervisor.exe")
  )) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw "Installed file is missing before uninstall: $required" }
  }
  New-Item -ItemType Directory -Path (Split-Path -Parent $preserveSentinel) -Force | Out-Null
  [System.IO.File]::WriteAllText($preserveSentinel, 'preserve-operations-data', [System.Text.UTF8Encoding]::new($false))
  [System.IO.File]::WriteAllText($codexSentinel, 'preserve-codex-data', [System.Text.UTF8Encoding]::new($false))

  Invoke-UninstallWrapper
  $preservationPassed = (Test-Path -LiteralPath $preserveSentinel -PathType Leaf) -and (Test-Path -LiteralPath $codexSentinel -PathType Leaf)
  if (-not $preservationPassed) { throw 'Default uninstall did not preserve operational data and external Codex data.' }
  $defaultInstallRemoved = -not (Test-Path -LiteralPath $installRoot)
  $defaultTasksRemoved = -not (@($taskNames | Where-Object { Get-TaskPresent $_ }).Count -gt 0)
  $defaultRegistryRemoved = -not (@($registryKeys | Where-Object { Test-Path -LiteralPath $_ }).Count -gt 0)
  if (-not $defaultInstallRemoved) { throw 'Default uninstall left the application install root in place.' }
  if (-not $defaultTasksRemoved) { throw 'Default uninstall left login tasks registered.' }
  if (-not $defaultRegistryRemoved) { throw 'Default uninstall left registered identities in HKCU.' }

  Invoke-Installer
  New-Item -ItemType Directory -Path (Split-Path -Parent $deleteSentinel) -Force | Out-Null
  [System.IO.File]::WriteAllText($deleteSentinel, 'delete-operations-data', [System.Text.UTF8Encoding]::new($false))

  Invoke-UninstallWrapper -ExtraArguments @('-DeleteData','-ConfirmDeleteData')
  $deletionPassed = -not (Test-Path -LiteralPath $dataRoot)
  $codexPreserved = Test-Path -LiteralPath $codexSentinel -PathType Leaf
  $installRemoved = -not (Test-Path -LiteralPath $installRoot)
  $tasksRemoved = -not (@($taskNames | Where-Object { Get-TaskPresent $_ }).Count -gt 0)
  $registryRemoved = -not (@($registryKeys | Where-Object { Test-Path -LiteralPath $_ }).Count -gt 0)
  if (-not $deletionPassed) { throw 'Explicit uninstall deletion left the operations data root in place.' }
  if (-not $codexPreserved) { throw 'Explicit uninstall deletion removed Codex CLI data outside the operations data root.' }
  if (-not $installRemoved) { throw 'Uninstall left the application install root in place.' }
  if (-not $tasksRemoved) { throw 'Uninstall left login tasks registered.' }
  if (-not $registryRemoved) { throw 'Uninstall left registered identities in HKCU.' }

  $evidence = [ordered]@{
    installer = $installerPath
    installerSha256 = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
    testRoot = $testRoot
    installRoot = $installRoot
    dataRoot = $dataRoot
    version = $version
    defaultUninstall = [ordered]@{
      operationalDataPreserved = $preservationPassed
      externalCodexDataPreserved = (Test-Path -LiteralPath $codexSentinel -PathType Leaf)
      installRootRemoved = $defaultInstallRemoved
      tasksRemoved = $defaultTasksRemoved
      registryRemoved = $defaultRegistryRemoved
    }
    explicitDeleteUninstall = [ordered]@{
      deleteData = $true
      confirmDeleteData = $true
      operationsDataRootRemoved = $deletionPassed
      externalCodexDataPreserved = $codexPreserved
      installRootRemoved = $installRemoved
      tasksRemoved = $tasksRemoved
      registryRemoved = $registryRemoved
    }
  }
  $evidence | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $artifactDir 'evidence.json')
  $success = $true
  Write-Host 'UNINSTALL_SMOKE_PASS'
  Write-Host "INSTALLER=$installerPath"
  Write-Host "INSTALLER_SHA256=$($evidence.installerSha256)"
  Write-Host 'DEFAULT_UNINSTALL_PRESERVED=true'
  Write-Host 'EXPLICIT_DELETE_REMOVED_DATA=true'
  Write-Host "EVIDENCE=$(Join-Path $artifactDir 'evidence.json')"
} finally {
  foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $originalEnvironment[$name], 'Process') }
  if (-not $KeepArtifacts -and (Test-Path -LiteralPath $testRoot)) {
    $resolvedTestRoot = [IO.Path]::GetFullPath($testRoot).TrimEnd('\') + '\'
    $resolvedWorkspace = [IO.Path]::GetFullPath($repoRoot).TrimEnd('\') + '\'
    if (-not $resolvedTestRoot.StartsWith($resolvedWorkspace, [StringComparison]::OrdinalIgnoreCase) -or $resolvedTestRoot -notmatch '\\.scratch\uninstall-smoke-[0-9a-f]+\?$') {
      throw 'Refusing to remove an uninstall smoke root outside the expected workspace scratch path.'
    }
    Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
  if ($success) { Write-Host 'UNINSTALL_SMOKE_CLEANUP_COMPLETE' }
}
