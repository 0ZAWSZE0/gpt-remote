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
$sourceCommit = (& git -C $repoRoot rev-parse HEAD).Trim()
if ($sourceCommit -notmatch '^[0-9a-f]{40}$') { throw "Could not resolve the source commit: $sourceCommit" }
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
$gatewayControlFile = Join-Path $fixtureDir 'gateway-control.txt'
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
  'GPT_REMOTE_OPERATIONS_RECOVERY_DELAYS_MS','GPT_REMOTE_OPERATIONS_RECOVERY_WINDOW_MS','GPT_REMOTE_OPERATIONS_RECOVERY_HEALTHY_RESET_MS',
  'GPT_REMOTE_OPERATIONS_CODEX_PATH','GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE','GPT_REMOTE_OPERATIONS_SMOKE_SCREENSHOT',
  'GPT_REMOTE_FIXTURE_MODE','GPT_REMOTE_FIXTURE_CONTROL_FILE'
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
$runStartedAt = (Get-Date).ToUniversalTime().ToString('o')
$processEvidence = [ordered]@{}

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

function Get-GatewayProcessId {
  $connections = @(Get-NetTCPConnection -LocalPort ([int]$env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT) -State Listen -ErrorAction Stop)
  $processIds = @($connections | Select-Object -ExpandProperty OwningProcess -Unique)
  if ($processIds.Count -ne 1) { throw "Expected one listener owner for the installed Gateway, found $($processIds.Count)." }
  return [int]$processIds[0]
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

function Invoke-SupervisorJson {
  param(
    [string]$Method,
    [string]$Path,
    $Body
  )
  $uri = [Uri]::new("http://127.0.0.1:$($script:descriptor.port)$Path")
  $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::new($Method), $uri)
  try {
    $request.Headers.Authorization = [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', [string]$script:descriptor.token)
    [void]$request.Headers.TryAddWithoutValidation('X-Operations-Protocol-Major', '1')
    if ($null -ne $Body) {
      $json = $Body | ConvertTo-Json -Compress -Depth 8
      $request.Content = [System.Net.Http.StringContent]::new($json, [Text.Encoding]::UTF8, 'application/json')
    }
    $response = $script:httpClient.SendAsync($request).GetAwaiter().GetResult()
    try {
      $bodyText = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      $parsed = if ([string]::IsNullOrWhiteSpace($bodyText)) { $null } else { $bodyText | ConvertFrom-Json }
      return [ordered]@{ statusCode = [int]$response.StatusCode; body = $parsed }
    } finally {
      $response.Dispose()
    }
  } finally {
    $request.Dispose()
  }
}

function Get-ServiceObservation {
  param([string]$ServiceId)
  $snapshot = Get-SupervisorJson -Path '/v1/services'
  return @($snapshot.services | Where-Object { $_.serviceId -eq $ServiceId }) | Select-Object -First 1
}

function Wait-ServiceObservation {
  param([string]$ServiceId, [scriptblock]$Predicate, [string]$Label, [int]$TimeoutSeconds = 45)
  return Wait-ForValue -Label $Label -TimeoutSeconds $TimeoutSeconds -Probe {
    $candidate = Get-ServiceObservation -ServiceId $ServiceId
    if ($null -ne $candidate -and (& $Predicate $candidate)) { return $candidate }
    return $null
  }
}

function Wait-OperationCompletion {
  param([string]$OperationId, [int]$TimeoutSeconds = 60)
  return Wait-ForValue -Label "operation $OperationId completion" -TimeoutSeconds $TimeoutSeconds -Probe {
    $result = Invoke-SupervisorJson -Method GET -Path ('/v1/operations/' + $OperationId)
    if ($result.statusCode -ne 200) { throw "Operation lookup returned HTTP $($result.statusCode)." }
    $status = [string]$result.body.status
    if ($status -in @('succeeded','failed','stop-timed-out','waiting-for-user-choice')) { return $result.body }
    return $null
  }
}

function Submit-ServiceOperation {
  param([string]$ServiceId, [string]$Action, $Confirmation)
  $clientOperationId = 'smoke-' + $Action + '-' + [guid]::NewGuid().ToString('N')
  $body = [ordered]@{ clientOperationId = $clientOperationId; action = $Action }
  if ($null -ne $Confirmation) { $body.confirmation = [string]$Confirmation }
  return Invoke-SupervisorJson -Method POST -Path ('/v1/services/' + $ServiceId + '/operations') -Body $body
}

function Submit-StackOperation {
  param([string]$Action)
  $clientOperationId = 'smoke-' + $Action + '-' + [guid]::NewGuid().ToString('N')
  $body = [ordered]@{ clientOperationId = $clientOperationId; action = $Action; confirmation = $Action }
  return Invoke-SupervisorJson -Method POST -Path '/v1/stack/operations' -Body $body
}

function Wait-ProcessAbsent {
  param([int]$ProcessId, [int]$TimeoutSeconds = 20)
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    if ($null -eq (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)) { return $true }
    Start-Sleep -Milliseconds 100
  }
  return $false
}

function Read-JsonFile {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
  return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
}

function Start-UnmanagedGateway {
  $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
  $startInfo.FileName = $nodePath
  [void]$startInfo.ArgumentList.Add((Join-Path $repoRoot 'apps\service-supervisor\tests\fixtures\gateway-fixture.mjs'))
  $startInfo.WorkingDirectory = $repoRoot
  $startInfo.UseShellExecute = $false
  $startInfo.CreateNoWindow = $true
  $startInfo.RedirectStandardInput = $true
  $startInfo.RedirectStandardOutput = $true
  $startInfo.RedirectStandardError = $true
  $startInfo.Environment['GPT_REMOTE_FIXTURE_MODE'] = 'healthy'
  $startInfo.Environment['GPT_REMOTE_FIXTURE_CONTROL_FILE'] = $gatewayControlFile
  $process = [System.Diagnostics.Process]::new()
  $process.StartInfo = $startInfo
  if (-not $process.Start()) { throw 'Could not start the unmanaged Gateway fixture.' }
  return $process
}

function Stop-FixtureGracefully {
  param($Process)
  if ($null -eq $Process) { return }
  try {
    $Process.StandardInput.WriteLine('{"type":"shutdown"}')
    $Process.StandardInput.Flush()
    $Process.StandardInput.Close()
    if (-not $Process.WaitForExit(10000)) { throw 'Fixture did not exit after its graceful stdin shutdown request.' }
  } finally {
    $Process.Dispose()
  }
}

function Get-StackStepOrder {
  param($Operation)
  return @($Operation.stack.steps | ForEach-Object { [string]$_.serviceId })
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

function Get-TextSha256 {
  param([string]$Text)
  $sha = [System.Security.Cryptography.SHA256]::Create()
  try {
    $bytes = [Text.Encoding]::UTF8.GetBytes($Text)
    return ([BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-', '').ToLowerInvariant()
  } finally {
    $sha.Dispose()
  }
}

function Get-NetworkSnapshot {
  try {
    $interfaces = @(Get-NetIPAddress -AddressFamily IPv4,IPv6 -ErrorAction Stop | Sort-Object InterfaceIndex,AddressFamily,IPAddress | Select-Object InterfaceIndex,AddressFamily,IPAddress,PrefixLength,AddressState)
    $routes = @(Get-NetRoute -ErrorAction Stop | Sort-Object InterfaceIndex,DestinationPrefix,NextHop | Select-Object InterfaceIndex,DestinationPrefix,NextHop,RouteMetric)
    $listeners = @(Get-NetTCPConnection -State Listen -ErrorAction Stop | Sort-Object LocalAddress,LocalPort | Select-Object LocalAddress,LocalPort,OwningProcess)
    $nonLoopbackListeners = @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') })
    $winHttpProxy = (& (Join-Path $systemRoot 'System32\netsh.exe') winhttp show proxy 2>&1) -join "`n"
    $hklmKeys = @(
      'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
      'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
      'HKLM:\SOFTWARE\Classes\AppUserModelId',
      'HKLM:\SOFTWARE\GPT Remote Operations'
    )
    $hklm = [ordered]@{}
    foreach ($key in $hklmKeys) {
      if (Test-Path -LiteralPath $key) {
        $children = @(Get-ChildItem -LiteralPath $key -ErrorAction Stop | Sort-Object Name | Select-Object -ExpandProperty Name)
        $hklm[$key] = [ordered]@{ present = $true; childCount = $children.Count; childNamesHash = Get-TextSha256 -Text ($children -join "`n") }
      } else {
        $hklm[$key] = [ordered]@{ present = $false; childCount = 0; childNamesHash = Get-TextSha256 -Text '' }
      }
    }
    return [ordered]@{
      available = $true
      interfaceHash = Get-TextSha256 -Text ($interfaces | ConvertTo-Json -Compress -Depth 4)
      routeHash = Get-TextSha256 -Text ($routes | ConvertTo-Json -Compress -Depth 4)
      winHttpProxyHash = Get-TextSha256 -Text $winHttpProxy
      hklmKnownKeysHash = Get-TextSha256 -Text ($hklm | ConvertTo-Json -Compress -Depth 6)
      hklmKnownKeys = $hklm
      listenerCount = $listeners.Count
      nonLoopbackListenerCount = $nonLoopbackListeners.Count
    }
  } catch {
    return [ordered]@{ available = $false; error = $_.Exception.Message }
  }
}

function Get-ManagementListenerAudit {
  $listeners = @(Get-NetTCPConnection -State Listen -ErrorAction Stop | Select-Object LocalAddress,LocalPort,OwningProcess)
  $paths = @{}
  foreach ($processId in @($listeners | Select-Object -ExpandProperty OwningProcess -Unique)) {
    $process = Get-Process -Id $processId -ErrorAction SilentlyContinue
    if ($process -and $process.Path) { $paths[[int]$processId] = [string]$process.Path }
  }
  $installPrefix = [IO.Path]::GetFullPath($installRoot).TrimEnd('\') + '\'
  $managementListeners = @($listeners | Where-Object {
    $processPath = $paths[[int]$_.OwningProcess]
    $processPath -and [IO.Path]::GetFullPath($processPath).StartsWith($installPrefix, [StringComparison]::OrdinalIgnoreCase) -and (Split-Path -Leaf $processPath) -in @('gpt-remote-service-supervisor.exe', 'gpt-remote-host-agent.exe')
  } | ForEach-Object {
    $processPath = $paths[[int]$_.OwningProcess]
    [ordered]@{
      localAddress = [string]$_.LocalAddress
      localPort = [int]$_.LocalPort
      processName = Split-Path -Leaf $processPath
    }
  })
  $nonLoopback = @($managementListeners | Where-Object { $_.localAddress -notin @('127.0.0.1','::1') })
  return [ordered]@{
    checked = $true
    listenerCount = $managementListeners.Count
    nonLoopbackListenerCount = $nonLoopback.Count
    loopbackOnly = ($nonLoopback.Count -eq 0 -and $managementListeners.Count -ge 2)
    listeners = $managementListeners
  }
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

function Close-ExactProcess {
  param($Process)
  if ($null -eq $Process) { return $true }
  try { $Process.Refresh() } catch { return $true }
  if ($Process.HasExited) { return $true }
  try {
    if ($Process.MainWindowHandle -ne [IntPtr]::Zero) { [void]$Process.CloseMainWindow() }
    if ($Process.WaitForExit(10000)) { return $true }
  } catch {}
  Write-Warning "Process $($Process.Id) did not close gracefully; leaving it for recovery/uninstall cleanup."
  return $false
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
  $networkBefore = Get-NetworkSnapshot
  if ($firewallBefore.available) { $firewallBefore | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $artifactDir 'firewall-before.json') }
  if ($networkBefore.available) { $networkBefore | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $artifactDir 'network-before.json') }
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
  Copy-Item -LiteralPath (Join-Path $repoRoot 'apps\service-supervisor\tests\fixtures\gateway-fixture.mjs') -Destination (Join-Path $fixtureDir 'gateway-fixture.mjs') -Force
  [IO.File]::WriteAllText($gatewayControlFile, 'healthy', [Text.UTF8Encoding]::new($false))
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
  $env:GPT_REMOTE_OPERATIONS_RECOVERY_DELAYS_MS = '250,500,1000'
  $env:GPT_REMOTE_OPERATIONS_RECOVERY_WINDOW_MS = '5000'
  $env:GPT_REMOTE_OPERATIONS_RECOVERY_HEALTHY_RESET_MS = '2000'
  $env:GPT_REMOTE_FIXTURE_MODE = 'healthy'
  $env:GPT_REMOTE_FIXTURE_CONTROL_FILE = $gatewayControlFile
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

  $initialGatewayPid = Get-GatewayProcessId
  if ($initialGatewayPid -le 0) { throw 'Installed Gateway listener did not expose an owning process.' }

  $stopSubmitted = Submit-ServiceOperation -ServiceId 'gateway' -Action 'stop' -Confirmation 'gateway'
  if ($stopSubmitted.statusCode -ne 202) { throw "Gateway graceful stop was rejected with HTTP $($stopSubmitted.statusCode)." }
  $stopOperation = Wait-OperationCompletion -OperationId ([string]$stopSubmitted.body.id)
  if ($stopOperation.status -ne 'succeeded') { throw "Gateway graceful stop returned $($stopOperation.status)." }
  if (-not (Wait-ProcessAbsent -ProcessId $initialGatewayPid -TimeoutSeconds 20)) { throw 'Gateway process remained after graceful stop.' }
  $stoppedObservation = Wait-ServiceObservation -ServiceId 'gateway' -Label 'stopped Gateway observation' -TimeoutSeconds 20 -Predicate { param($service) $service.lifecycleState -eq 'stopped' }
  $processEvidence['stop'] = [ordered]@{
    passed = $true
    operationStatus = $stopOperation.status
    previousProcessId = $initialGatewayPid
    processStopped = $true
    lifecycleState = $stoppedObservation.lifecycleState
    desiredState = $stoppedObservation.desiredState
  }

  $startSubmitted = Submit-ServiceOperation -ServiceId 'gateway' -Action 'start' -Confirmation $null
  if ($startSubmitted.statusCode -ne 202) { throw "Gateway start was rejected with HTTP $($startSubmitted.statusCode)." }
  $startOperation = Wait-OperationCompletion -OperationId ([string]$startSubmitted.body.id)
  if ($startOperation.status -ne 'succeeded') { throw "Gateway start returned $($startOperation.status)." }
  $startedGateway = Wait-ServiceObservation -ServiceId 'gateway' -Label 'started Gateway observation' -TimeoutSeconds 45 -Predicate { param($service) $service.lifecycleState -eq 'running' -and $service.healthState -eq 'healthy' }
  $startedGatewayPid = Get-GatewayProcessId
  if ($startedGatewayPid -le 0 -or $startedGatewayPid -eq $initialGatewayPid) { throw 'Gateway start did not create a distinct live process.' }
  $processEvidence['start'] = [ordered]@{
    passed = $true
    operationStatus = $startOperation.status
    previousProcessId = $initialGatewayPid
    newProcessId = $startedGatewayPid
    lifecycleState = $startedGateway.lifecycleState
    healthState = $startedGateway.healthState
    desiredState = $startedGateway.desiredState
  }

  $forceSubmitted = Submit-ServiceOperation -ServiceId 'gateway' -Action 'force-stop' -Confirmation 'force-stop:gateway'
  if ($forceSubmitted.statusCode -ne 202) { throw "Gateway force stop was rejected with HTTP $($forceSubmitted.statusCode)." }
  $forceOperation = Wait-OperationCompletion -OperationId ([string]$forceSubmitted.body.id)
  if ($forceOperation.status -ne 'succeeded') { throw "Gateway force stop returned $($forceOperation.status)." }
  if (-not (Wait-ProcessAbsent -ProcessId $startedGatewayPid -TimeoutSeconds 20)) { throw 'Gateway process remained after confirmed force stop.' }
  $forcedObservation = Wait-ServiceObservation -ServiceId 'gateway' -Label 'Gateway forced-stopped observation' -TimeoutSeconds 20 -Predicate { param($service) $service.lifecycleState -eq 'stopped' }
  $processEvidence['forceStop'] = [ordered]@{
    passed = $true
    operationStatus = $forceOperation.status
    rootProcessId = $startedGatewayPid
    rootProcessStopped = $true
    lifecycleState = $forcedObservation.lifecycleState
    desiredState = $forcedObservation.desiredState
  }

  $afterForceStartSubmitted = Submit-ServiceOperation -ServiceId 'gateway' -Action 'start' -Confirmation $null
  if ($afterForceStartSubmitted.statusCode -ne 202) { throw "Gateway post-force start was rejected with HTTP $($afterForceStartSubmitted.statusCode)." }
  $afterForceStartOperation = Wait-OperationCompletion -OperationId ([string]$afterForceStartSubmitted.body.id)
  if ($afterForceStartOperation.status -ne 'succeeded') { throw "Gateway post-force start returned $($afterForceStartOperation.status)." }
  [void](Wait-ServiceObservation -ServiceId 'gateway' -Label 'Gateway after force-stop restart' -TimeoutSeconds 45 -Predicate { param($service) $service.lifecycleState -eq 'running' -and $service.healthState -eq 'healthy' })
  $beforeRestartPid = Get-GatewayProcessId

  $restartSubmitted = Submit-ServiceOperation -ServiceId 'gateway' -Action 'restart' -Confirmation 'gateway'
  if ($restartSubmitted.statusCode -ne 202) { throw "Gateway restart was rejected with HTTP $($restartSubmitted.statusCode)." }
  $restartOperation = Wait-OperationCompletion -OperationId ([string]$restartSubmitted.body.id)
  if ($restartOperation.status -ne 'succeeded') { throw "Gateway restart returned $($restartOperation.status)." }
  if (-not (Wait-ProcessAbsent -ProcessId $beforeRestartPid -TimeoutSeconds 20)) { throw 'Previous Gateway process remained after restart.' }
  $afterRestart = Wait-ServiceObservation -ServiceId 'gateway' -Label 'Gateway after restart' -TimeoutSeconds 45 -Predicate { param($service) $service.lifecycleState -eq 'running' -and $service.healthState -eq 'healthy' }
  $afterRestartPid = Get-GatewayProcessId
  if ($afterRestartPid -le 0 -or $afterRestartPid -eq $beforeRestartPid) { throw 'Gateway restart did not create a distinct live process.' }
  $processEvidence['restart'] = [ordered]@{
    passed = $true
    operationStatus = $restartOperation.status
    previousProcessId = $beforeRestartPid
    newProcessId = $afterRestartPid
    lifecycleState = $afterRestart.lifecycleState
    healthState = $afterRestart.healthState
  }

  $appServerPidFile = $env:GPT_REMOTE_FIXTURE_APP_SERVER_PID_FILE
  $appServerBefore = Wait-ForValue -Label 'app-server PID before nested restart' -TimeoutSeconds 30 -Probe { $candidate = Read-JsonFile -Path $appServerPidFile; if ($candidate -and [int]$candidate.appServerPid -gt 0) { return $candidate }; return $null }
  $appServerBeforePid = [int]$appServerBefore.appServerPid
  $nestedRestartSubmitted = Submit-ServiceOperation -ServiceId 'codex-app-server' -Action 'restart' -Confirmation 'codex-app-server'
  if ($nestedRestartSubmitted.statusCode -ne 202) { throw "Nested app-server restart was rejected with HTTP $($nestedRestartSubmitted.statusCode)." }
  $nestedRestartOperation = Wait-OperationCompletion -OperationId ([string]$nestedRestartSubmitted.body.id) -TimeoutSeconds 90
  if ($nestedRestartOperation.status -ne 'succeeded') { throw "Nested app-server restart returned $($nestedRestartOperation.status)." }
  $appServerAfter = Wait-ForValue -Label 'app-server PID after nested restart' -TimeoutSeconds 30 -Probe { $candidate = Read-JsonFile -Path $appServerPidFile; if ($candidate -and [int]$candidate.appServerPid -ne $appServerBeforePid) { return $candidate }; return $null }
  $appServerObservation = Wait-ServiceObservation -ServiceId 'codex-app-server' -Label 'app-server after nested restart' -TimeoutSeconds 45 -Predicate { param($service) $service.lifecycleState -eq 'running' -and $service.healthState -eq 'healthy' -and $service.initializationState -eq 'initialized' }
  $processEvidence['nestedAppServerRestart'] = [ordered]@{
    passed = $true
    operationStatus = $nestedRestartOperation.status
    previousProcessId = $appServerBeforePid
    newProcessId = [int]$appServerAfter.appServerPid
    lifecycleState = $appServerObservation.lifecycleState
    healthState = $appServerObservation.healthState
    initializationState = $appServerObservation.initializationState
  }

  $stopAllSubmitted = Submit-StackOperation -Action 'stop-all'
  if ($stopAllSubmitted.statusCode -ne 202) { throw "Stop all was rejected with HTTP $($stopAllSubmitted.statusCode)." }
  $stopAllOperation = Wait-OperationCompletion -OperationId ([string]$stopAllSubmitted.body.id) -TimeoutSeconds 90
  if ($stopAllOperation.status -ne 'succeeded') { throw "Stop all returned $($stopAllOperation.status)." }
  $stopAllOrder = Get-StackStepOrder -Operation $stopAllOperation
  $startAllSubmitted = Submit-StackOperation -Action 'start-all'
  if ($startAllSubmitted.statusCode -ne 202) { throw "Start all was rejected with HTTP $($startAllSubmitted.statusCode)." }
  $startAllOperation = Wait-OperationCompletion -OperationId ([string]$startAllSubmitted.body.id) -TimeoutSeconds 120
  if ($startAllOperation.status -ne 'succeeded') { throw "Start all returned $($startAllOperation.status)." }
  $startAllOrder = Get-StackStepOrder -Operation $startAllOperation
  $snapshot = Wait-ForValue -Label 'healthy service tree after stack ordering evidence' -TimeoutSeconds 60 -Probe {
    $candidate = Get-SupervisorJson -Path '/v1/services'
    if ($candidate.summary -eq 'healthy' -and @($candidate.services).Count -eq 3) { return $candidate }
    return $null
  }
  $processEvidence['stackOrdering'] = [ordered]@{
    passed = $true
    stopAllStatus = $stopAllOperation.status
    stopAllServiceOrder = $stopAllOrder
    startAllStatus = $startAllOperation.status
    startAllServiceOrder = $startAllOrder
    finalSummary = $snapshot.summary
  }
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
  $networkAfter = Get-NetworkSnapshot
  if ($firewallBefore.available -and $firewallAfter.available -and ($firewallBefore.profileHash -ne $firewallAfter.profileHash -or $firewallBefore.ruleCount -ne $firewallAfter.ruleCount -or $firewallBefore.ruleHash -ne $firewallAfter.ruleHash)) { throw 'Windows Firewall profile/rule state changed during install or launch.' }
  if ($networkBefore.available -and $networkAfter.available) {
    foreach ($field in @('interfaceHash','routeHash','winHttpProxyHash','hklmKnownKeysHash')) {
      if ($networkBefore[$field] -ne $networkAfter[$field]) { throw "Read-only network/host snapshot changed unexpectedly: $field" }
    }
    $networkAfter | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $artifactDir 'network-after.json')
  }
  $managementListenerAudit = Get-ManagementListenerAudit
  $managementListenerAudit | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $artifactDir 'management-listeners-after.json')
  if (-not $managementListenerAudit.loopbackOnly) { throw 'The Supervisor or Host Agent management endpoint was not loopback-only.' }
  $gatewayListener = @(Get-NetTCPConnection -LocalPort ([int]$env:GPT_REMOTE_OPERATIONS_GATEWAY_PORT) -State Listen -ErrorAction Stop)
  if ($gatewayListener.Count -eq 0) { throw 'The packaged Gateway did not expose its health listener.' }
  $gatewayListenerEvidence = @($gatewayListener | Sort-Object LocalAddress,LocalPort | Select-Object LocalAddress,LocalPort)
  if (Test-Path -LiteralPath (Join-Path $env:ProgramFiles 'GPT Remote Operations')) { throw 'Installer wrote to Program Files.' }
  if (${env:ProgramFiles(x86)} -and (Test-Path -LiteralPath (Join-Path ${env:ProgramFiles(x86)} 'GPT Remote Operations'))) { throw 'Installer wrote to Program Files (x86).' }

  $evidence = [ordered]@{
    schemaVersion = 2
    phase = 'fresh'
    commit = $sourceCommit
    startedAt = $runStartedAt
    finishedAt = (Get-Date).ToUniversalTime().ToString('o')
    osBuild = [Environment]::OSVersion.Version.ToString()
    installer = $installerPath
    installerSha256 = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
    installRoot = $installRoot
    version = $version
    nodeVersion = (& $nodePath --version).Trim()
    nodeOnPath = $nodeOnPath
    cargoOnPath = $cargoOnPath
    noProgramFilesWrite = $true
    noForceKillUsed = $true
    taskNames = @('Service Supervisor', 'Operations App')
    taskPolicyChecked = $true
    shortcutNames = @($shortcutPaths | ForEach-Object { Split-Path -Leaf $_ })
    shortcutAumid = [string]$product.productId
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
    renderedScreenshot = $renderedScreenshot
    windowCaptureScreenshot = if (Test-Path -LiteralPath $screenshotPath) { $screenshotPath } else { $null }
    processScenarios = $processEvidence
    gatewayListener = $gatewayListenerEvidence
    managementListenersLoopbackOnly = $managementListenerAudit.loopbackOnly
    managementListenerAudit = $managementListenerAudit
    firewall = [ordered]@{ before = $firewallBefore; after = $firewallAfter }
    network = [ordered]@{ before = $networkBefore; after = $networkAfter }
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
  [void](Close-ExactProcess $secondAppProcess)
  [void](Close-ExactProcess $appProcess)
  if (Test-Path -LiteralPath $recoveryPath -PathType Leaf) {
    foreach ($verb in @('shutdown','remove-app','remove')) {
      try {
        $cleanup = Start-Process -FilePath $recoveryPath -ArgumentList @($verb) -WorkingDirectory $installRoot -WindowStyle Hidden -Wait -PassThru
        if ($cleanup.ExitCode -ne 0) { Write-Warning "Recovery cleanup '$verb' exited $($cleanup.ExitCode)." }
      } catch { Write-Warning "Recovery cleanup '$verb' failed: $($_.Exception.Message)" }
    }
  }
  [void](Close-ExactProcess $supervisorProcess)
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
