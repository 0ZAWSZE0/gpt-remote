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
$nodeArchiveSha256 = ([string]$product.node.archiveSha256).ToLowerInvariant()
if (-not $InstallerPath) {
  $InstallerPath = Join-Path $repoRoot "output\installer\GPT-Remote-Operations-$version-x64.exe"
}
$installerPath = [System.IO.Path]::GetFullPath($InstallerPath)
if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) {
  throw "Installer was not found at $installerPath. Run scripts\package-windows.ps1 first."
}
if (-not $TestRoot) {
  $TestRoot = Join-Path $repoRoot ('.scratch\installer-smoke-' + [guid]::NewGuid().ToString('N'))
}
$testRoot = [System.IO.Path]::GetFullPath($TestRoot)
if (Test-Path -LiteralPath $testRoot) {
  throw "Smoke test root already exists; choose a new disposable directory: $testRoot"
}
$installRoot = Join-Path $testRoot 'Programs\GPT Remote Operations'
$versionRoot = Join-Path $installRoot "versions\$version"
$localAppData = Join-Path $testRoot 'localappdata'
$appData = Join-Path $testRoot 'appdata'
$tempRoot = Join-Path $testRoot 'temp'
$operationalDataRoot = Join-Path $localAppData 'GPT Remote Operations'
$runtimeDir = Join-Path $operationalDataRoot 'run'
$uninstallPreserveSentinel = Join-Path $operationalDataRoot 'uninstall-preserve-sentinel.txt'
$dataDir = Join-Path $testRoot 'data'
$gatewayDataDir = Join-Path $testRoot 'gateway-data'
$hostAgentDataDir = Join-Path $testRoot 'host-agent-data'
$artifactDir = Join-Path $testRoot 'artifacts'
$fixtureDir = Join-Path $testRoot 'fixtures'
$descriptorPath = Join-Path $runtimeDir 'supervisor-session.json'
$nodePath = Join-Path $versionRoot 'node\node.exe'
$supervisorPath = Join-Path $versionRoot 'gpt-remote-service-supervisor.exe'
$recoveryPath = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
$appPath = Join-Path $versionRoot 'gpt_remote_operations.exe'
$systemRoot = $env:SystemRoot
$safePath = (@((Join-Path $systemRoot 'System32'), $systemRoot)) -join ';'
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$taskRoot = "\GPT Remote Operations\$sid"
$taskNames = @("$taskRoot\Service Supervisor", "$taskRoot\Operations App")
$programsRoot = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
if ([string]::IsNullOrWhiteSpace($programsRoot)) { throw 'The current user Programs folder is unavailable.' }
$shortcutPaths = @(
  (Join-Path $programsRoot 'GPT Remote Operations.lnk'),
  (Join-Path $programsRoot 'GPT Remote Operations Recovery.lnk')
)
$registryKeys = @(
  'HKCU:\Software\Classes\gptremote-recovery',
  'HKCU:\Software\Classes\AppUserModelId\GPTRemote.Operations',
  'HKCU:\Software\GPT Remote Operations'
)
$envNames = @(
  'LOCALAPPDATA','APPDATA','TEMP','TMP','PATH',
  'GPT_REMOTE_OPERATIONS_RUNTIME_DIR','GPT_REMOTE_OPERATIONS_DATA_DIR',
  'GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR','GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR',
  'GPT_REMOTE_OPERATIONS_GATEWAY_PORT','GPT_REMOTE_OPERATIONS_CONTROL_PIPE','GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS',
  'GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS','GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS','GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS','GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS','GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS',
  'GPT_REMOTE_OPERATIONS_CODEX_PATH','GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE','GPT_REMOTE_OPERATIONS_SMOKE_SCREENSHOT'
)
$originalEnvironment = @{}
foreach ($name in $envNames) { $originalEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
$supervisorProcess = $null
$appProcess = $null
$secondAppProcess = $null
$httpClient = $null
$webClient = $null
$gatewayClient = $null
$enrollmentApproved = $false
$uriStatus = $null
$uriDispatchProcessId = $null
$screenshotPath = Join-Path $artifactDir 'operations-app.png'
$renderedScreenshotPath = Join-Path $artifactDir 'operations-app-rendered.png'
$renderedScreenshot = $null
$firewallBefore = $null
$firewallAfter = $null
$success = $false

function Assert-Path {
  param([string]$Path, [string]$Kind = 'Leaf')
  if (-not (Test-Path -LiteralPath $Path -PathType $Kind)) { throw "Required $Kind is missing: $Path" }
}

function Wait-ForValue {
  param([scriptblock]$Probe, [string]$Label, [int]$TimeoutSeconds = 45)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $lastError = $null
  while ((Get-Date) -lt $deadline) {
    try {
      $value = & $Probe
      if ($null -ne $value) { return $value }
    } catch { $lastError = $_ }
    Start-Sleep -Milliseconds 150
  }
  $suffix = if ($lastError) { " Last error: $($lastError.Exception.Message)" } else { '' }
  throw "Timed out waiting for $Label.$suffix"
}

function Get-FreeLoopbackPort {
  $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
  try { $listener.Start(); return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
}

function Get-SupervisorJson {
  param([string]$Path)
  $uri = [Uri]::new("http://127.0.0.1:$($script:descriptor.port)$Path")
  $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Get, $uri)
  try {
    $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', [string]$script:descriptor.token)
    [void]$request.Headers.TryAddWithoutValidation('X-Operations-Protocol-Major', '1')
    $response = $script:httpClient.SendAsync($request).GetAwaiter().GetResult()
    try {
      $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      if (-not $response.IsSuccessStatusCode) { throw "Supervisor API $Path returned $([int]$response.StatusCode): $body" }
      if ([string]::IsNullOrWhiteSpace($body)) { return $null }
      return ($body | ConvertFrom-Json)
    } finally { $response.Dispose() }
  } finally { $request.Dispose() }
}

function Get-WebText {
  param([string]$Uri)
  $response = $script:webClient.GetAsync($Uri).GetAwaiter().GetResult()
  try {
    $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    if (-not $response.IsSuccessStatusCode) { throw "HTTP $Uri returned $([int]$response.StatusCode): $body" }
    return $body
  } finally { $response.Dispose() }
}

function New-GatewayClient {
  $handler = [System.Net.Http.HttpClientHandler]::new()
  $handler.UseProxy = $false
  $handler.UseCookies = $true
  $handler.CookieContainer = [System.Net.CookieContainer]::new()
  return [System.Net.Http.HttpClient]::new($handler)
}

function Invoke-GatewayJson {
  param([string]$Method, [string]$Path, $Body)
  $uri = [Uri]::new("http://127.0.0.1:$($env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT)$Path")
  $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::new($Method), $uri)
  try {
    if ($null -ne $Body) {
      $json = $Body | ConvertTo-Json -Compress
      $request.Content = [System.Net.Http.StringContent]::new($json, [Text.Encoding]::UTF8, 'application/json')
    }
    $response = $script:gatewayClient.SendAsync($request).GetAwaiter().GetResult()
    try {
      $bodyText = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      if (-not $response.IsSuccessStatusCode) { throw "Gateway API $Path returned $([int]$response.StatusCode): $bodyText" }
      if ([string]::IsNullOrWhiteSpace($bodyText)) { return $null }
      return ($bodyText | ConvertFrom-Json)
    } finally { $response.Dispose() }
  } finally { $request.Dispose() }
}

function Invoke-RecoveryUri {
  param([string]$Uri)
  $process = Start-Process -FilePath $Uri -PassThru
  if ($null -eq $process) { throw "Windows did not dispatch the registered recovery URI: $Uri" }
  try { $script:uriDispatchProcessId = $process.Id } finally { $process.Dispose() }
}

function Get-TaskXml {
  param([string]$TaskPath)
  $previous = $ErrorActionPreference
  try {
    $ErrorActionPreference = 'SilentlyContinue'
    $output = & (Join-Path $systemRoot 'System32\schtasks.exe') '/Query' '/TN' $TaskPath '/XML' 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    return ($output -join [Environment]::NewLine)
  } finally {
    $ErrorActionPreference = $previous
  }
}

function Get-ShortcutTarget {
  param([string]$ShortcutPath)
  $shell = New-Object -ComObject WScript.Shell
  try { return [string]$shell.CreateShortcut($ShortcutPath).TargetPath } finally { [System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell) | Out-Null }
}

function Get-ShortcutAppUserModelId {
  param([string]$ShortcutPath)
  $shell = New-Object -ComObject Shell.Application
  try {
    $folder = $shell.Namespace((Split-Path -Parent $ShortcutPath))
    if ($null -eq $folder) { return '' }
    $item = $folder.ParseName((Split-Path -Leaf $ShortcutPath))
    if ($null -eq $item) { return '' }
    return [string]$item.ExtendedProperty('System.AppUserModel.ID')
  } finally { [System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell) | Out-Null }
}

function Get-PeSubsystem {
  param([string]$Path)
  $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)
  $reader = [System.IO.BinaryReader]::new($stream)
  try {
    $stream.Position = 0x3c
    $peOffset = $reader.ReadInt32()
    $stream.Position = $peOffset + 0x5c
    return $reader.ReadUInt16()
  } finally { $reader.Dispose(); $stream.Dispose() }
}

function Get-FirewallSnapshot {
  try {
    $profiles = @(Get-NetFirewallProfile -ErrorAction Stop | Sort-Object Name | Select-Object Name,Enabled,DefaultInboundAction,DefaultOutboundAction)
    $rules = @(Get-NetFirewallRule -ErrorAction Stop | Sort-Object Name | Select-Object Name,Direction,Action,Enabled,Profile)
    $profileJson = $profiles | ConvertTo-Json -Compress -Depth 5
    $ruleJson = $rules | ConvertTo-Json -Compress -Depth 5
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
      $profileBytes = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($profileJson))
      $ruleBytes = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($ruleJson))
      return [ordered]@{ available = $true; profiles = $profiles; profileHash = ([BitConverter]::ToString($profileBytes)).Replace('-','').ToLowerInvariant(); ruleCount = $rules.Count; ruleHash = ([BitConverter]::ToString($ruleBytes)).Replace('-','').ToLowerInvariant() }
    } finally { $sha.Dispose() }
  } catch { return [ordered]@{ available = $false; error = $_.Exception.Message } }
}

function Wait-AppWindow {
  param($Process, [int]$TimeoutSeconds = 30)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "Operations App exited with code $($Process.ExitCode)." }
    if ($Process.MainWindowHandle -ne [IntPtr]::Zero) { return $Process }
    Start-Sleep -Milliseconds 200
  }
  throw 'Operations App did not create a visible window within the timeout.'
}

function Capture-AppWindow {
  param($Process, [string]$OutputPath)
  if (-not ('SmokeWindowNative' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class SmokeWindowNative {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int command);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
  }
  Add-Type -AssemblyName System.Drawing
  [void][SmokeWindowNative]::ShowWindow($Process.MainWindowHandle, 9)
  [void][SmokeWindowNative]::SetForegroundWindow($Process.MainWindowHandle)
  Start-Sleep -Milliseconds 2000
  $rect = New-Object SmokeWindowNative+RECT
  if (-not [SmokeWindowNative]::GetWindowRect($Process.MainWindowHandle, [ref]$rect)) { throw 'Could not read the Operations App window rectangle.' }
  $width = $rect.Right - $rect.Left
  $height = $rect.Bottom - $rect.Top
  if ($width -le 0 -or $height -le 0) { throw 'Operations App window has invalid dimensions.' }
  New-Item -ItemType Directory -Path (Split-Path -Parent $OutputPath) -Force | Out-Null
  $bitmap = [System.Drawing.Bitmap]::new($width, $height)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  try {
    $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bitmap.Size)
    $bitmap.Save($OutputPath, [System.Drawing.Imaging.ImageFormat]::Png)
  } finally { $graphics.Dispose(); $bitmap.Dispose() }
}

function Collect-UiEvidence {
  param($Process)
  $result = [ordered]@{ available = $false; names = @(); hasGateway = $false; hasHostAgent = $false; hasAppServer = $false }
  try {
    Add-Type -AssemblyName UIAutomationClient
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Process.MainWindowHandle)
    $elements = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $names = @()
    foreach ($element in $elements) {
      try { $name = [string]$element.Current.Name; if (-not [string]::IsNullOrWhiteSpace($name)) { $names += $name } } catch {}
    }
    $result.available = $true
    $result.names = $names
    $result.hasGateway = [bool]($names | Where-Object { $_ -match 'Gateway' } | Select-Object -First 1)
    $result.hasHostAgent = [bool]($names | Where-Object { $_ -match 'Host Agent' } | Select-Object -First 1)
    $result.hasAppServer = [bool]($names | Where-Object { $_ -match 'app-server' } | Select-Object -First 1)
  } catch { $result.error = $_.Exception.Message }
  return $result
}

function Wait-ForUiSnapshot {
  param($Process, [int]$TimeoutSeconds = 20)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $lastEvidence = $null
  while ((Get-Date) -lt $deadline) {
    $lastEvidence = Collect-UiEvidence -Process $Process
    if ($lastEvidence.available -and $lastEvidence.hasGateway -and $lastEvidence.hasHostAgent -and $lastEvidence.hasAppServer) { break }
    Start-Sleep -Milliseconds 250
  }
  if ($null -eq $lastEvidence) { $lastEvidence = Collect-UiEvidence -Process $Process }
  return $lastEvidence
}

function Stop-ExactProcess {
  param($Process)
  if ($null -eq $Process) { return }
  try { $Process.Refresh() } catch {}
  if (-not $Process.HasExited) { try { Stop-Process -Id $Process.Id -Force -ErrorAction Stop } catch {} }
}

try {
  New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
  foreach ($path in @($localAppData,$appData,$tempRoot,$runtimeDir,$dataDir,$gatewayDataDir,$hostAgentDataDir,$artifactDir,$fixtureDir)) { New-Item -ItemType Directory -Path $path -Force | Out-Null }

  if (Test-Path -LiteralPath (Join-Path $env:ProgramFiles 'GPT Remote Operations')) { throw 'Refusing smoke test because a Program Files installation already exists.' }
  if (${env:ProgramFiles(x86)} -and (Test-Path -LiteralPath (Join-Path ${env:ProgramFiles(x86)} 'GPT Remote Operations'))) { throw 'Refusing smoke test because a Program Files (x86) installation already exists.' }
  foreach ($shortcut in $shortcutPaths) { if (Test-Path -LiteralPath $shortcut) { throw "Refusing to overwrite an existing shortcut: $shortcut" } }
  foreach ($key in $registryKeys) { if (Test-Path -LiteralPath $key) { throw "Refusing to overwrite an existing registry identity: $key" } }
  foreach ($taskPath in $taskNames) { if (Get-TaskXml -TaskPath $taskPath) { throw "Refusing to overwrite an existing Task Scheduler task: $taskPath" } }

  $env:LOCALAPPDATA = $localAppData
  $env:APPDATA = $appData
  $env:TEMP = $tempRoot
  $env:TMP = $tempRoot
  $env:PATH = $safePath
  foreach ($name in @('GPT_REMOTE_OPERATIONS_RUNTIME_DIR','GPT_REMOTE_OPERATIONS_DATA_DIR','GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR','GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR','GPT_REMOTE_OPERATIONS_CODEX_PATH')) { [Environment]::SetEnvironmentVariable($name, $null, 'Process') }
  $nodeOnPath = @(Get-Command node.exe -ErrorAction SilentlyContinue).Count -gt 0
  $cargoOnPath = @(Get-Command cargo.exe -ErrorAction SilentlyContinue).Count -gt 0
  if ($nodeOnPath -or $cargoOnPath) { throw "Smoke PATH unexpectedly contains runtime tools: node=$nodeOnPath rust=$cargoOnPath" }

  $firewallBefore = Get-FirewallSnapshot
  if ($firewallBefore.available) { $firewallBefore | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $artifactDir 'firewall-before.json') }
  $installerArgs = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART', ('/DIR="' + $installRoot + '"')) -join ' '; $installer = Start-Process -FilePath $installerPath -ArgumentList $installerArgs -WorkingDirectory $testRoot -WindowStyle Hidden -Wait -PassThru
  if ($installer.ExitCode -ne 0) { throw "Installer exited with code $($installer.ExitCode)." }
  Start-Sleep -Milliseconds 500

  $requiredPaths = [ordered]@{
    supervisor = $supervisorPath
    recovery = $recoveryPath
    app = $appPath
    activeVersion = (Join-Path $installRoot 'active-version.json')
    gatewayEntrypoint = (Join-Path $versionRoot 'gateway\dist\index.js')
    betterSqlite = (Join-Path $versionRoot 'gateway\node_modules\better-sqlite3\prebuilds\win32-x64.node')
    argon2 = (Join-Path $versionRoot 'gateway\node_modules\@node-rs\argon2-win32-x64-msvc\argon2.win32-x64-msvc.node')
    hostAgent = (Join-Path $versionRoot 'host-agent\gpt-remote-host-agent.exe')
    node = (Join-Path $versionRoot 'node\node.exe')
    web = (Join-Path $versionRoot 'web\dist\index.html')
    readiness = (Join-Path $versionRoot 'scripts\Test-LanReadiness.ps1')
  }
  foreach ($name in $requiredPaths.Keys) {
    $required = [string]$requiredPaths[$name]
    if ([string]::IsNullOrWhiteSpace($required)) { throw "Required path '$name' resolved to empty." }
    Assert-Path -Path $required
  }

  $activeVersion = Get-Content -LiteralPath (Join-Path $installRoot 'active-version.json') -Raw | ConvertFrom-Json
  if ($activeVersion.version -ne $version -or $activeVersion.path -ne "versions/$version") { throw 'Installed active-version.json is inconsistent.' }
  $manifest = Get-Content -LiteralPath (Join-Path $versionRoot 'install-manifest.json') -Raw | ConvertFrom-Json
  if ($manifest.version -ne $version -or $manifest.productId -ne [string]$product.productId) { throw 'Installed manifest identity is inconsistent.' }
  if ($manifest.nodeArchiveSha256 -ne $nodeArchiveSha256) { throw 'Installed Node archive checksum identity is inconsistent.' }
  if ((Get-PeSubsystem $supervisorPath) -ne 2 -or (Get-PeSubsystem $recoveryPath) -ne 2) { throw 'Installed Supervisor or recovery helper is not a GUI-subsystem binary.' }

  $uriKey = Get-ItemProperty -LiteralPath 'HKCU:\Software\Classes\gptremote-recovery'
  if ($uriKey.'URL Protocol' -ne '') { throw 'Recovery URI protocol registration is invalid.' }
  $uriCommand = (Get-ItemProperty -LiteralPath 'HKCU:\Software\Classes\gptremote-recovery\shell\open\command').'(default)'
  if ($uriCommand -notmatch [regex]::Escape($recoveryPath) -or $uriCommand -notmatch '%1') { throw 'Recovery URI command is invalid.' }
  $aumid = Get-ItemProperty -LiteralPath 'HKCU:\Software\Classes\AppUserModelId\GPTRemote.Operations'
  if ($aumid.DisplayName -ne 'GPT Remote Operations') { throw 'AUMID display identity is missing.' }
  foreach ($shortcut in $shortcutPaths) { if ([string]::IsNullOrWhiteSpace($shortcut)) { throw 'Start Menu shortcut path resolved to empty.' }; Assert-Path -Path $shortcut }
  if ((Get-ShortcutTarget $shortcutPaths[0]) -ne $appPath) { throw 'Start Menu application shortcut does not target the installed Operations App.' }
  foreach ($shortcut in $shortcutPaths) {
    $shortcutAumid = Get-ShortcutAppUserModelId $shortcut
    if ($shortcutAumid -ne [string]$product.productId) { throw "Start Menu shortcut has the wrong AppUserModelID: $shortcut -> '$shortcutAumid'" }
  }
  foreach ($taskPath in $taskNames) {
    $taskXml = Get-TaskXml -TaskPath $taskPath
    if (-not $taskXml) { throw "Task Scheduler task is missing: $taskPath" }
    if ($taskPath -like '*Service Supervisor' -and $taskXml -notmatch [regex]::Escape($supervisorPath)) { throw 'Supervisor task does not target the active version.' }
    if ($taskPath -like '*Operations App' -and $taskXml -notmatch [regex]::Escape($appPath)) { throw 'Operations App task does not target the active version.' }
    foreach ($requiredXml in @('<LogonType>InteractiveToken</LogonType>', '<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>', '<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>', '<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>', '<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>')) {
      if ($taskXml -notmatch [regex]::Escape($requiredXml)) { throw "Task policy is missing $requiredXml for $taskPath" }
    }
    if ($taskXml -match '<RunLevel>HighestAvailable</RunLevel>') { throw "Task requests elevation for $taskPath" }
  }

  Copy-Item -LiteralPath (Join-Path $repoRoot 'apps\host-agent\tests\fixtures\app-server-fixture.mjs') -Destination (Join-Path $fixtureDir 'app-server-fixture.mjs') -Force
  $fixtureCommandPath = Join-Path $fixtureDir 'codex-fixture.cmd'
  $fixtureCommand = '@echo off' + [Environment]::NewLine + '"' + $nodePath + '" "%~dp0app-server-fixture.mjs" %*' + [Environment]::NewLine
  [IO.File]::WriteAllText($fixtureCommandPath, $fixtureCommand, [Text.UTF8Encoding]::new($false))
  $env:GPT_REMOTE_OPERATIONS_RUNTIME_DIR = $runtimeDir
  $env:GPT_REMOTE_OPERATIONS_DATA_DIR = $dataDir
  $env:GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR = $gatewayDataDir
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR = $hostAgentDataDir
  $env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT = [string](Get-FreeLoopbackPort)
  $env:GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS = '100'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS = '50'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS = '500'
  $env:GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS = '2000'
  $env:GPT_REMOTE_OPERATIONS_CONTROL_PIPE = '\\.\pipe\GPTRemoteOperations.Smoke.' + [guid]::NewGuid().ToString('N')
  $env:GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS = '10000'
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS = '10000'
  $env:GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS = '500'
  $env:GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS = '500'
  $env:GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS = '1000'
  $env:GPT_REMOTE_OPERATIONS_CODEX_PATH = $fixtureCommandPath
  $env:GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE = (Join-Path $artifactDir 'app-server-fixture.json')
  $env:GPT_REMOTE_OPERATIONS_SMOKE_SCREENSHOT = $renderedScreenshotPath

  $handler = [System.Net.Http.HttpClientHandler]::new(); $handler.UseProxy = $false
  $httpClient = [System.Net.Http.HttpClient]::new($handler)
  $webHandler = [System.Net.Http.HttpClientHandler]::new(); $webHandler.UseProxy = $false
  $webClient = [System.Net.Http.HttpClient]::new($webHandler)
  $supervisorProcess = Start-Process -FilePath $supervisorPath -WorkingDirectory $versionRoot -WindowStyle Hidden -PassThru
  $script:descriptor = Wait-ForValue -Label 'Supervisor session descriptor' -TimeoutSeconds 30 -Probe {
    if (Test-Path -LiteralPath $descriptorPath -PathType Leaf) {
      try { $value = Get-Content -LiteralPath $descriptorPath -Raw | ConvertFrom-Json; if ($value.port -and $value.token -and $value.instanceId) { return $value } } catch {}
    }
    $supervisorProcess.Refresh()
    if ($supervisorProcess.HasExited) { throw "Supervisor exited with code $($supervisorProcess.ExitCode)." }
    return $null
  }
  $session = Get-SupervisorJson -Path '/v1/session'
  if ($session.protocolMajor -ne 1 -or $session.instanceId -ne $script:descriptor.instanceId) { throw 'Supervisor session handshake is inconsistent.' }
  $recoveryStatusPath = Join-Path $runtimeDir 'supervisor-recovery-status.json'
  $previousUriUpdatedAt = if (Test-Path -LiteralPath $recoveryStatusPath -PathType Leaf) { (Get-Content -LiteralPath $recoveryStatusPath -Raw | ConvertFrom-Json).updatedAt } else { $null }
  Invoke-RecoveryUri -Uri 'gptremote-recovery://start'
  $uriStatus = Wait-ForValue -Label 'registered recovery URI status' -TimeoutSeconds 20 -Probe {
    if (Test-Path -LiteralPath $recoveryStatusPath -PathType Leaf) {
      $candidate = Get-Content -LiteralPath $recoveryStatusPath -Raw | ConvertFrom-Json
      if ($candidate.action -eq 'start' -and $candidate.state -eq 'succeeded' -and $candidate.updatedAt -ne $previousUriUpdatedAt) { return $candidate }
      if ($candidate.action -eq 'start' -and $candidate.state -eq 'failed' -and $candidate.updatedAt -ne $previousUriUpdatedAt) { throw "Registered recovery URI failed: $($candidate.code): $($candidate.message)" }
    }
    return $null
  }
  $gatewayHealth = Wait-ForValue -Label 'Gateway HTTP health' -TimeoutSeconds 30 -Probe {
    try {
      $body = Get-WebText -Uri ("http://127.0.0.1:$($env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT)/api/health")
      $candidate = $body | ConvertFrom-Json
      if ($candidate.ok -eq $true -and $candidate.service -eq 'gpt-remote-gateway') { return $candidate }
    } catch {}
    return $null
  }
  $gatewayClient = New-GatewayClient
  $setupStatus = Get-WebText -Uri ("http://127.0.0.1:$($env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT)/api/setup/status") | ConvertFrom-Json
  if ($setupStatus.configured -eq $true) { throw 'Fresh smoke Gateway unexpectedly already has an Owner.' }
  $bootstrapTokenPath = Join-Path $gatewayDataDir 'bootstrap-token'
  $bootstrapToken = Wait-ForValue -Label 'Gateway bootstrap token' -TimeoutSeconds 15 -Probe {
    if (Test-Path -LiteralPath $bootstrapTokenPath -PathType Leaf) {
      $value = (Get-Content -LiteralPath $bootstrapTokenPath -Raw).Trim()
      if ($value.Length -ge 16) { return $value }
    }
    return $null
  }
  $ownerPassword = [guid]::NewGuid().ToString('N')
  $setup = Invoke-GatewayJson -Method POST -Path '/api/setup' -Body @{ token = $bootstrapToken; password = $ownerPassword }
  if ($setup.ok -ne $true) { throw 'Gateway Owner setup did not succeed.' }
  $enrollmentCodePath = Join-Path $hostAgentDataDir 'enrollment-code.txt'
  $enrollmentCode = Wait-ForValue -Label 'Host Agent enrollment code' -TimeoutSeconds 30 -Probe {
    if (Test-Path -LiteralPath $enrollmentCodePath -PathType Leaf) {
      $value = (Get-Content -LiteralPath $enrollmentCodePath -Raw).Trim()
      if ($value.Length -ge 4) { return $value }
    }
    return $null
  }
  $enrollment = Invoke-GatewayJson -Method POST -Path '/api/hosts/enroll' -Body @{ code = $enrollmentCode }
  if ($null -eq $enrollment.host) { throw 'Gateway did not approve the fresh Host Agent enrollment.' }
  $enrollmentApproved = $true
  $snapshot = Wait-ForValue -Label 'healthy service tree' -TimeoutSeconds 45 -Probe {
    $candidate = Get-SupervisorJson -Path '/v1/services'
    $gateway = @($candidate.services | Where-Object { $_.serviceId -eq 'gateway' }) | Select-Object -First 1
    $hostAgent = @($candidate.services | Where-Object { $_.serviceId -eq 'host-agent' }) | Select-Object -First 1
    $appServer = @($candidate.services | Where-Object { $_.serviceId -eq 'codex-app-server' }) | Select-Object -First 1
    if ($candidate.summary -eq 'healthy' -and $gateway.healthState -eq 'healthy' -and $hostAgent.healthState -eq 'healthy' -and $appServer.healthState -eq 'healthy') { return $candidate }
    return $null
  }
  if (@($snapshot.services).Count -ne 3) { throw 'Service Tree does not contain the three expected services.' }
  if ($gatewayHealth.service -ne 'gpt-remote-gateway') { throw 'Gateway health identity is invalid.' }
  $webBody = Get-WebText -Uri ("http://127.0.0.1:$($env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT)/")
  if ($webBody -notmatch '<div id="root"') { throw 'Packaged Web Control Plane did not serve the SPA entry point.' }

  $appProcess = Start-Process -FilePath $appPath -WorkingDirectory $versionRoot -PassThru
  $appProcess = Wait-AppWindow -Process $appProcess
  $uiEvidence = Wait-ForUiSnapshot -Process $appProcess
  $renderedScreenshot = Wait-ForValue -Label 'Flutter-rendered Operations App screenshot' -TimeoutSeconds 30 -Probe {
    if ((Test-Path -LiteralPath $renderedScreenshotPath -PathType Leaf) -and ((Get-Item -LiteralPath $renderedScreenshotPath).Length -gt 0)) { return $renderedScreenshotPath }
    return $null
  }
  Start-Sleep -Seconds 2
  try { Capture-AppWindow -Process $appProcess -OutputPath $screenshotPath } catch { Write-Warning "Screenshot capture failed: $($_.Exception.Message)" }
  $secondAppProcess = Start-Process -FilePath $appPath -WorkingDirectory $versionRoot -PassThru
  $secondDeadline = (Get-Date).AddSeconds(15)
  while ((Get-Date) -lt $secondDeadline) { $secondAppProcess.Refresh(); if ($secondAppProcess.HasExited) { break }; Start-Sleep -Milliseconds 200 }
  $secondAppProcess.Refresh()
  if (-not $secondAppProcess.HasExited) { throw 'A second Operations App instance remained alive; single-instance enforcement failed.' }
  if ($appProcess.HasExited) { throw 'The first Operations App instance exited after a duplicate launch.' }
  if ($appProcess.MainWindowTitle -notmatch 'GPT Remote Operations') { throw "Operations App window title is not the expected product title: $($appProcess.MainWindowTitle)" }

  $firewallAfter = Get-FirewallSnapshot
  if ($firewallBefore.available -and $firewallAfter.available -and ($firewallBefore.profileHash -ne $firewallAfter.profileHash -or $firewallBefore.ruleCount -ne $firewallAfter.ruleCount -or $firewallBefore.ruleHash -ne $firewallAfter.ruleHash)) { throw 'Windows Firewall profile/rule state changed during install or launch.' }
  if (Test-Path -LiteralPath (Join-Path $env:ProgramFiles 'GPT Remote Operations')) { throw 'Installer wrote to Program Files.' }
  if (${env:ProgramFiles(x86)} -and (Test-Path -LiteralPath (Join-Path ${env:ProgramFiles(x86)} 'GPT Remote Operations'))) { throw 'Installer wrote to Program Files (x86).' }

  $evidence = [ordered]@{
    installer = $installerPath
    installerSha256 = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
    installRoot = $installRoot
    version = $version
    nodeVersion = (& $nodePath --version).Trim()
    nodeOnPath = $nodeOnPath
    cargoOnPath = $cargoOnPath
    noProgramFilesWrite = $true
    taskPaths = $taskNames
    taskPolicyChecked = $true
    shortcuts = $shortcutPaths
    shortcutAumid = [string]$product.productId
    uriCommand = $uriCommand
    uriInvocation = [ordered]@{ mode = 'registered-uri-shell-execute'; dispatchProcessId = $uriDispatchProcessId; status = $uriStatus }
    session = $session
    enrollmentApproved = $enrollmentApproved
    serviceSummary = $snapshot.summary
    services = @($snapshot.services | Select-Object serviceId, lifecycleState, healthState, initializationState, instanceKind, instanceId)
    gatewayHealth = $gatewayHealth
    appWindowTitle = $appProcess.MainWindowTitle
    singleInstance = $true
    uiAutomation = $uiEvidence
    screenshot = $renderedScreenshot
    windowCaptureScreenshot = if (Test-Path -LiteralPath $screenshotPath) { $screenshotPath } else { $null }
    firewall = [ordered]@{ before = $firewallBefore; after = $firewallAfter }
  }
  $evidence | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $artifactDir 'evidence.json')
  $success = $true
  Write-Host 'SMOKE_PASS'
  Write-Host "INSTALLER=$installerPath"
  Write-Host "INSTALLER_SHA256=$($evidence.installerSha256)"
  Write-Host "INSTALL_ROOT=$installRoot"
  Write-Host "SERVICES=$($evidence.serviceSummary)"
  Write-Host "APP_WINDOW=$($appProcess.MainWindowTitle)"
  Write-Host "SCREENSHOT=$renderedScreenshot"
  Write-Host "EVIDENCE=$(Join-Path $artifactDir 'evidence.json')"
} finally {
  Stop-ExactProcess $secondAppProcess
  Stop-ExactProcess $appProcess
  if (Test-Path -LiteralPath $recoveryPath -PathType Leaf) {
    foreach ($verb in @('shutdown','remove-app','remove')) {
      try {
        $cleanup = Start-Process -FilePath $recoveryPath -ArgumentList @($verb) -WorkingDirectory $installRoot -WindowStyle Hidden -Wait -PassThru
        if ($cleanup.ExitCode -ne 0) { Write-Warning "Recovery cleanup '$verb' exited $($cleanup.ExitCode)." }
      } catch { Write-Warning "Recovery cleanup '$verb' failed: $($_.Exception.Message)" }
    }
  }
  Stop-ExactProcess $supervisorProcess
  Start-Sleep -Milliseconds 500
  $uninstaller = Join-Path $installRoot 'unins000.exe'
  $uninstallerWasPresent = Test-Path -LiteralPath $uninstaller -PathType Leaf
  $operationalDataPreserved = $false
  if ($uninstallerWasPresent) {
    New-Item -ItemType Directory -Path $operationalDataRoot -Force | Out-Null
    [System.IO.File]::WriteAllText($uninstallPreserveSentinel, 'preserve-local-operations-data', [System.Text.UTF8Encoding]::new($false))
    try {
      $uninstall = Start-Process -FilePath $uninstaller -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') -WorkingDirectory $installRoot -WindowStyle Hidden -Wait -PassThru
      if ($uninstall.ExitCode -ne 0) { Write-Warning "Uninstaller cleanup exited $($uninstall.ExitCode)." }
    } catch { Write-Warning "Uninstaller cleanup failed: $($_.Exception.Message)" }
    $operationalDataPreserved = Test-Path -LiteralPath $uninstallPreserveSentinel -PathType Leaf
    if (-not $operationalDataPreserved) { Write-Warning 'Default uninstall removed local Operations data.' }
  }

  foreach ($taskPath in $taskNames) {
    if (Get-TaskXml -TaskPath $taskPath) {
      try { & (Join-Path $systemRoot 'System32\schtasks.exe') '/Delete' '/TN' $taskPath '/F' 2>$null | Out-Null } catch { Write-Warning "Could not remove task ${taskPath}: $($_.Exception.Message)" }
    }
  }
  foreach ($shortcut in $shortcutPaths) {
    if (Test-Path -LiteralPath $shortcut) {
      try { if ((Get-ShortcutTarget $shortcut) -like "$testRoot*") { Remove-Item -LiteralPath $shortcut -Force -ErrorAction Stop } } catch { Write-Warning "Could not clean shortcut ${shortcut}: $($_.Exception.Message)" }
    }
  }
  foreach ($key in $registryKeys) {
    if (Test-Path -LiteralPath $key) {
      try { Remove-Item -LiteralPath $key -Recurse -Force -ErrorAction Stop } catch { Write-Warning "Could not clean registry key ${key}: $($_.Exception.Message)" }
    }
  }
  $cleanupEvidence = [ordered]@{
    tasks = @($taskNames | ForEach-Object { [ordered]@{ path = $_; present = [bool](Get-TaskXml -TaskPath $_) } })
    shortcuts = @($shortcutPaths | ForEach-Object { [ordered]@{ path = $_; present = (Test-Path -LiteralPath $_) } })
    registry = @($registryKeys | ForEach-Object { [ordered]@{ path = $_; present = (Test-Path -LiteralPath $_) } })
    installRootPresent = (Test-Path -LiteralPath $installRoot)
    operationalDataPreserved = $operationalDataPreserved
  }
  if (Test-Path -LiteralPath $artifactDir -PathType Container) {
    $cleanupEvidence | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $artifactDir 'cleanup.json')
  }
  if ($httpClient) { $httpClient.Dispose() }
  if ($webClient) { $webClient.Dispose() }
  if ($gatewayClient) { $gatewayClient.Dispose() }
  if (-not $KeepArtifacts -and (Test-Path -LiteralPath $testRoot)) {
    $resolvedTestRoot = [IO.Path]::GetFullPath($testRoot).TrimEnd('\') + '\'
    $resolvedWorkspace = [IO.Path]::GetFullPath($repoRoot).TrimEnd('\') + '\'
    if (-not $resolvedTestRoot.StartsWith($resolvedWorkspace, [StringComparison]::OrdinalIgnoreCase) -or $resolvedTestRoot -notmatch '\\\.scratch\\installer-smoke-[0-9a-f]+\\?$') { throw 'Refusing to remove a test root outside the expected workspace scratch path.' }
    Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
  foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $originalEnvironment[$name], 'Process') }
  $cleanupProblems = @()
  if ($cleanupEvidence.installRootPresent) { $cleanupProblems += "install root remains: $installRoot" }
  if (@($cleanupEvidence.tasks | Where-Object { $_.present }).Count -gt 0) { $cleanupProblems += 'login tasks remain' }
  if (@($cleanupEvidence.shortcuts | Where-Object { $_.present }).Count -gt 0) { $cleanupProblems += 'shortcuts remain' }
  if (@($cleanupEvidence.registry | Where-Object { $_.present }).Count -gt 0) { $cleanupProblems += 'registry identities remain' }
  if ($uninstallerWasPresent -and -not $operationalDataPreserved) { $cleanupProblems += 'default uninstall deleted operational data' }
  if ($success -and $cleanupProblems.Count -gt 0) { throw ('Smoke cleanup left: ' + ($cleanupProblems -join '; ')) }
  if ($success) { Write-Host 'SMOKE_CLEANUP_COMPLETE' }
}
