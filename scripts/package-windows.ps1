[CmdletBinding()]
param(
  [switch]$SkipBuild,
  [switch]$ProvisionInno,
  [switch]$DryRun,
  [switch]$NoDownload,
  [ValidateSet('manifest','post-shutdown','activation')]
  [string]$FailAt,
  [switch]$AllowUnsafeTestRelease,
  [string]$OutputRoot,
  [string]$DryRunPath
)

$ErrorActionPreference = 'Stop'

# pnpm may verify the workspace before running a script. Keep that check
# non-interactive and do not let an inherited production flag strip build tools.
$env:CI = 'true'
$env:PNPM_CONFIG_PRODUCTION = 'false'
$env:npm_config_production = 'false'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $OutputRoot) { $OutputRoot = Join-Path $repoRoot 'output' }
$productPath = Join-Path $repoRoot 'packaging\product.json'
$product = Get-Content -LiteralPath $productPath -Raw | ConvertFrom-Json
$version = [string]$product.version
$packageVersion = (Get-Content -LiteralPath (Join-Path $repoRoot 'package.json') -Raw | ConvertFrom-Json).version
$gatewayVersion = (Get-Content -LiteralPath (Join-Path $repoRoot 'apps\gateway\package.json') -Raw | ConvertFrom-Json).version
$supervisorVersion = [regex]::Match((Get-Content -LiteralPath (Join-Path $repoRoot 'apps\service-supervisor\Cargo.toml') -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$hostAgentVersion = [regex]::Match((Get-Content -LiteralPath (Join-Path $repoRoot 'apps\host-agent\Cargo.toml') -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$flutterVersionMatch = [regex]::Match((Get-Content -LiteralPath (Join-Path $repoRoot 'apps\operations-app\pubspec.yaml') -Raw), '(?m)^version:\s*([^+:\s]+)')
$operationsAppVersion = $flutterVersionMatch.Groups[1].Value
if (@($packageVersion, $gatewayVersion, $supervisorVersion, $hostAgentVersion, $operationsAppVersion) | Where-Object { $_ -ne $version }) {
  throw "Suite version mismatch. product.json=$version package.json=$packageVersion gateway=$gatewayVersion supervisor=$supervisorVersion host-agent=$hostAgentVersion operations-app=$operationsAppVersion"
}
$nodeVersion = [string]$product.node.version
$nodeSha256 = ([string]$product.node.archiveSha256).ToLowerInvariant()
$nodeDownloadUrl = [string]$product.node.downloadUrl
$outputRoot = [System.IO.Path]::GetFullPath($OutputRoot)
$stageRoot = Join-Path $outputRoot 'windows\stage'
$payloadRoot = Join-Path $stageRoot ('versions\' + $version)
$cacheRoot = Join-Path $outputRoot 'cache'
$installerRoot = Join-Path $outputRoot 'installer'
$installerName = "GPT-Remote-Operations-$version-x64.exe"
$installerPath = Join-Path $installerRoot $installerName
$installerShaPath = "$installerPath.sha256"

if ($FailAt -and -not $AllowUnsafeTestRelease) {
  throw 'Failure injection is only allowed for an explicit test release using -AllowUnsafeTestRelease. Production packaging must not compile a failure seam.'
}

function Invoke-Checked {
  param(
    [Parameter(Mandatory = $true)][string]$Label,
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Arguments
  )
  Write-Host ("[package] {0}: {1} {2}" -f $Label, $Executable, ($Arguments -join ' '))
  & $Executable @Arguments
  if ($LASTEXITCODE -ne 0) {
    throw "$Label failed with exit code $LASTEXITCODE"
  }
}

function Reset-OutputDirectory {
  param([Parameter(Mandatory = $true)][string]$Path)
  $fullPath = [System.IO.Path]::GetFullPath($Path)
  $allowedRoot = [System.IO.Path]::GetFullPath($outputRoot).TrimEnd('\') + '\'
  if (-not $fullPath.StartsWith($allowedRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing to reset a path outside the configured output root: $fullPath"
  }
  if (Test-Path -LiteralPath $fullPath) {
    Remove-Item -LiteralPath $fullPath -Recurse -Force
  }
  New-Item -ItemType Directory -Path $fullPath -Force | Out-Null
}

function Copy-Tree {
  param(
    [Parameter(Mandatory = $true)][string]$Source,
    [Parameter(Mandatory = $true)][string]$Destination
  )
  if (-not (Test-Path -LiteralPath $Source)) {
    throw "Packaging source is missing: $Source"
  }
  & node (Join-Path $repoRoot 'scripts\copy-tree.mjs') $Source $Destination
  if ($LASTEXITCODE -ne 0) {
    throw "Copying $Source to $Destination failed"
  }
}

function Find-InnoCompiler {
  $candidates = @()
  if ($env:INNO_SETUP_COMPILER) { $candidates += $env:INNO_SETUP_COMPILER }
  $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
  if ($command) { $candidates += $command.Source }
  $candidates += (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
  $candidates += 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
  $candidates += 'C:\Program Files\Inno Setup 6\ISCC.exe'
  foreach ($candidate in $candidates | Select-Object -Unique) {
    if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
      return (Resolve-Path -LiteralPath $candidate).Path
    }
  }
  return $null
}

function Get-InnoCompiler {
  $existing = Find-InnoCompiler
  if ($existing) { return $existing }

  $remediation = 'Install the pinned user-local compiler with: winget install --id JRSoftware.InnoSetup --exact --scope user'
  if (-not $ProvisionInno) {
    throw "Inno Setup compiler is unavailable. $remediation"
  }
  Invoke-Checked -Label 'provision Inno Setup' -Executable winget -Arguments @(
    'install', '--id', 'JRSoftware.InnoSetup', '--exact', '--scope', 'user', '--silent',
    '--accept-package-agreements', '--accept-source-agreements'
  )
  $installed = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
  if (-not (Test-Path -LiteralPath $installed -PathType Leaf)) {
    throw "Inno Setup was provisioned but ISCC.exe was not found at $installed. $remediation"
  }
  return $installed
}
if ($DryRun) {
  $nodeZipPath = Join-Path $cacheRoot ("node-v$nodeVersion-win-x64.zip")
  $compiler = Find-InnoCompiler
  $resolved = [ordered]@{
    schemaVersion = 1
    productId = [string]$product.productId
    productName = [string]$product.productName
    version = $version
    outputRoot = $outputRoot
    stageRoot = $stageRoot
    payloadRoot = $payloadRoot
    installerPath = $installerPath
    installerShaPath = $installerShaPath
    failAt = if ($FailAt) { $FailAt } else { $null }
    testFailureSeam = [bool]$FailAt
    node = [ordered]@{
      version = $nodeVersion
      archiveSha256 = $nodeSha256
      downloadUrl = $nodeDownloadUrl
      cachePath = $nodeZipPath
      cachePresent = (Test-Path -LiteralPath $nodeZipPath -PathType Leaf)
    }
    inno = [ordered]@{
      compiler = $compiler
      available = [bool]$compiler
      provisionRequested = [bool]$ProvisionInno
    }
    releaseInputs = @(
      'package.json',
      'apps/gateway/package.json',
      'apps/service-supervisor/Cargo.toml',
      'apps/host-agent/Cargo.toml',
      'apps/operations-app/pubspec.yaml',
      'packaging/product.json',
      'packaging/GPTRemoteOperations.iss'
    )
  }
  $json = $resolved | ConvertTo-Json -Depth 6
  if ($DryRunPath) {
    $resolvedDryRunPath = [System.IO.Path]::GetFullPath($DryRunPath)
    $dryRunParent = Split-Path -Parent $resolvedDryRunPath
    if ($dryRunParent) { New-Item -ItemType Directory -Path $dryRunParent -Force | Out-Null }
    [System.IO.File]::WriteAllText($resolvedDryRunPath, $json, [System.Text.UTF8Encoding]::new($false))
    Write-Host "DRY_RUN=$resolvedDryRunPath"
  }
  Write-Output $json
  return
}


New-Item -ItemType Directory -Path $outputRoot -Force | Out-Null
New-Item -ItemType Directory -Path $cacheRoot -Force | Out-Null
Reset-OutputDirectory $stageRoot
New-Item -ItemType Directory -Path $payloadRoot -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $payloadRoot 'host-agent') -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $payloadRoot 'node') -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $payloadRoot 'scripts') -Force | Out-Null

$nodeZip = Join-Path $cacheRoot ("node-v$nodeVersion-win-x64.zip")
if ($NoDownload -and -not (Test-Path -LiteralPath $nodeZip -PathType Leaf)) {
  throw "Pinned Node archive is missing under -NoDownload: $nodeZip. Provision the pinned archive first or rerun without -NoDownload."
}
if (-not $SkipBuild) {
  Invoke-Checked -Label 'operations protocol build' -Executable pnpm -Arguments @('prepare:protocol')
  Invoke-Checked -Label 'gateway build' -Executable pnpm -Arguments @('--filter', '@gpt-remote/gateway', 'build')
  Invoke-Checked -Label 'web build' -Executable pnpm -Arguments @('--filter', '@gpt-remote/web', 'build')
  Invoke-Checked -Label 'supervisor release build' -Executable cargo -Arguments @(
    'build', '--manifest-path', 'apps/service-supervisor/Cargo.toml', '--release', '--bins'
  )
  Invoke-Checked -Label 'host agent release build' -Executable cargo -Arguments @(
    'build', '--manifest-path', 'apps/host-agent/Cargo.toml', '--release'
  )
  Invoke-Checked -Label 'Flutter pub get' -Executable powershell -Arguments @(
    '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
    'scripts/flutter.ps1', '-Tool', 'flutter', 'pub', 'get', '--enforce-lockfile'
  )
  Invoke-Checked -Label 'Flutter release build' -Executable powershell -Arguments @(
    '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
    'scripts/flutter.ps1', '-Tool', 'flutter', 'build', 'windows', '--release', '--no-pub'
  )
}

$flutterRelease = Join-Path $repoRoot 'apps\operations-app\build\windows\x64\runner\Release'
$supervisorBinary = Join-Path $repoRoot 'apps\service-supervisor\target\release\gpt-remote-service-supervisor.exe'
$recoveryBinary = Join-Path $repoRoot 'apps\service-supervisor\target\release\gpt-remote-operations-recovery.exe'
$hostAgentBinary = Join-Path $repoRoot 'apps\host-agent\target\release\gpt-remote-host-agent.exe'
$gatewayDist = Join-Path $repoRoot 'apps\gateway\dist'
$webDist = Join-Path $repoRoot 'apps\web\dist'

foreach ($required in @($flutterRelease, $supervisorBinary, $recoveryBinary, $hostAgentBinary, $gatewayDist, $webDist)) {
  if (-not (Test-Path -LiteralPath $required)) {
    throw "Required release artifact is missing: $required (omit -SkipBuild to rebuild it)"
  }
}

Copy-Tree -Source $flutterRelease -Destination $payloadRoot
Copy-Tree -Source $hostAgentBinary -Destination (Join-Path $payloadRoot 'host-agent\gpt-remote-host-agent.exe')
Copy-Item -LiteralPath $supervisorBinary -Destination (Join-Path $payloadRoot 'gpt-remote-service-supervisor.exe') -Force
Copy-Tree -Source $webDist -Destination (Join-Path $payloadRoot 'web\dist')

foreach ($scriptName in @('Test-LanReadiness.ps1', 'lan-readiness.psm1', 'lan-readiness-report.psm1', 'lan-network.psm1', 'lan-firewall.psm1')) {
  $sourceScript = Join-Path $repoRoot ('scripts\' + $scriptName)
  if (-not (Test-Path -LiteralPath $sourceScript -PathType Leaf)) {
    throw "Required Network Readiness script is missing: $sourceScript"
  }
  Copy-Item -LiteralPath $sourceScript -Destination (Join-Path $payloadRoot ('scripts\' + $scriptName)) -Force
}

$nodeZip = Join-Path $cacheRoot ("node-v$nodeVersion-win-x64.zip")
if (Test-Path -LiteralPath $nodeZip -PathType Leaf) {
  $existingHash = (Get-FileHash -LiteralPath $nodeZip -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($existingHash -ne $nodeSha256) {
    Write-Warning "Cached Node archive has the wrong checksum; downloading it again."
    [System.IO.File]::Delete($nodeZip)
  }
}
if (-not (Test-Path -LiteralPath $nodeZip -PathType Leaf)) {
  if ($NoDownload) { throw "Pinned Node archive is missing under -NoDownload: $nodeZip. Provision the pinned archive first or rerun without -NoDownload." }
  Write-Host "[package] download pinned Node $nodeVersion"
  $partialArchive = "$nodeZip.partial"
  [System.IO.File]::Delete($partialArchive)
  for ($attempt = 1; $attempt -le 3; $attempt++) {
    try {
      Invoke-WebRequest -Uri $nodeDownloadUrl -OutFile $partialArchive -UseBasicParsing
      break
    } catch {
      if ($attempt -eq 3) { throw }
      Write-Warning "Node archive download attempt $attempt failed; retrying."
      Start-Sleep -Seconds 2
    }
  }
  $downloadedHash = (Get-FileHash -LiteralPath $partialArchive -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($downloadedHash -ne $nodeSha256) {
    [System.IO.File]::Delete($partialArchive)
    throw "Downloaded Node archive checksum mismatch. Expected $nodeSha256, got $downloadedHash."
  }
  Move-Item -LiteralPath $partialArchive -Destination $nodeZip
}
$nodeHash = (Get-FileHash -LiteralPath $nodeZip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($nodeHash -ne $nodeSha256) {
  throw "Pinned Node archive checksum mismatch. Expected $nodeSha256, got $nodeHash."
}
$nodeExtract = Join-Path $cacheRoot ("node-v$nodeVersion-extract")
Reset-OutputDirectory $nodeExtract
Expand-Archive -LiteralPath $nodeZip -DestinationPath $nodeExtract -Force
$nodeExecutable = Join-Path $nodeExtract "node-v$nodeVersion-win-x64\node.exe"
if (-not (Test-Path -LiteralPath $nodeExecutable -PathType Leaf)) {
  throw "Pinned Node archive did not contain node.exe at the expected path."
}
$reportedNodeVersion = (& $nodeExecutable --version).Trim()
if ($reportedNodeVersion -ne "v$nodeVersion") {
  throw "Pinned Node archive reported $reportedNodeVersion instead of v$nodeVersion."
}
Copy-Item -LiteralPath $nodeExecutable -Destination (Join-Path $payloadRoot 'node\node.exe') -Force
$nodeLicense = Join-Path $nodeExtract "node-v$nodeVersion-win-x64\LICENSE"
if (Test-Path -LiteralPath $nodeLicense) {
  Copy-Item -LiteralPath $nodeLicense -Destination (Join-Path $payloadRoot 'node\LICENSE') -Force
}

$deployRoot = Join-Path $cacheRoot 'gateway-deploy'
Reset-OutputDirectory $deployRoot
try {
  $env:npm_config_ignore_scripts = 'true'
  Invoke-Checked -Label 'gateway production dependency deployment' -Executable pnpm -Arguments @(
    '--config.node-linker=hoisted',
    '--filter', '@gpt-remote/gateway', 'deploy', '--prod', '--legacy', '--ignore-scripts', $deployRoot
  )
} finally {
  Remove-Item Env:\npm_config_ignore_scripts -ErrorAction SilentlyContinue
}
$gatewayEntrypoint = Join-Path $deployRoot 'dist\index.js'
$betterSqlitePrebuild = Join-Path $deployRoot 'node_modules\better-sqlite3\prebuilds\win32-x64.node'
$argon2Prebuild = Join-Path $deployRoot 'node_modules\@node-rs\argon2-win32-x64-msvc\argon2.win32-x64-msvc.node'
foreach ($required in @($gatewayEntrypoint, $betterSqlitePrebuild, $argon2Prebuild)) {
  if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
    throw "Production Gateway deployment is missing a required runtime artifact: $required"
  }
}
Copy-Tree -Source $deployRoot -Destination (Join-Path $payloadRoot 'gateway')
$gatewayRuntimeData = Join-Path $payloadRoot 'gateway\data'
if (Test-Path -LiteralPath $gatewayRuntimeData) {
  Remove-Item -LiteralPath $gatewayRuntimeData -Recurse -Force
}
$forbiddenPayloadPaths = @(
  (Join-Path $payloadRoot 'gateway\data'),
  (Join-Path $payloadRoot 'gateway\.env'),
  (Join-Path $payloadRoot 'gateway\.env.local')
)
foreach ($forbiddenPath in $forbiddenPayloadPaths) {
  if (Test-Path -LiteralPath $forbiddenPath) {
    throw "Refusing to package local runtime data: $forbiddenPath"
  }
}

Copy-Item -LiteralPath $recoveryBinary -Destination (Join-Path $payloadRoot 'gpt-remote-operations-recovery.exe') -Force
$recoveryDestination = Join-Path $stageRoot 'gpt-remote-operations-recovery.exe'
Copy-Item -LiteralPath $recoveryBinary -Destination $recoveryDestination -Force
Copy-Item -LiteralPath $productPath -Destination (Join-Path $stageRoot 'product.json') -Force

$activeVersion = [ordered]@{
  version = $version
  path = "versions/$version"
  protocolMajor = [int]$product.protocolMajor
}
$activeVersion | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $stageRoot 'active-version.json') -NoNewline

$supervisorPersistencePath = Join-Path $repoRoot 'apps\service-supervisor\src\persistence.rs'
$supervisorPersistence = Get-Content -LiteralPath $supervisorPersistencePath -Raw
$migrationBlock = [regex]::Match(
  $supervisorPersistence,
  'const MIGRATIONS:\s*&\[\(i64, &str\)\]\s*=\s*&\[(?<body>[\s\S]*?)\n\];'
)
if (-not $migrationBlock.Success) {
  throw "Could not derive the Supervisor schema version from $supervisorPersistencePath"
}
$migrationVersions = [regex]::Matches($migrationBlock.Groups['body'].Value, '(?m)^\s*\(\s*(\d+)\s*,') | ForEach-Object {
  [int]$_.Groups[1].Value
}
if ($migrationVersions.Count -eq 0) {
  throw "No Supervisor migrations were found in $supervisorPersistencePath"
}
$supervisorSchemaVersion = ($migrationVersions | Measure-Object -Maximum).Maximum
$gatewayMigrationDirectory = Join-Path $repoRoot 'apps\gateway\drizzle'
# Hash 0000_initial.sql and every later packaged Drizzle migration in order.
$gatewayMigrations = @(Get-ChildItem -LiteralPath $gatewayMigrationDirectory -Filter '*.sql' -File | Sort-Object Name | ForEach-Object {
  [ordered]@{
    tag = $_.BaseName
    sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  }
})

$artifacts = @()
Get-ChildItem -LiteralPath $payloadRoot -Recurse -File | Sort-Object FullName | ForEach-Object {
  if ($_.Name -ne 'install-manifest.json') {
    $relative = $_.FullName.Substring($payloadRoot.Length + 1).Replace('\', '/')
    $artifacts += [ordered]@{
      path = $relative
      size = $_.Length
      sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
  }
}
$manifest = [ordered]@{
  schemaVersion = 1
  productId = [string]$product.productId
  productName = [string]$product.productName
  version = $version
  protocolMajor = [int]$product.protocolMajor
  nodeVersion = $nodeVersion
  nodeArchiveSha256 = $nodeSha256
  supervisorSchemaVersion = $supervisorSchemaVersion
  gatewayMigrations = @($gatewayMigrations)
  artifacts = $artifacts
}
$manifestPath = Join-Path $payloadRoot 'install-manifest.json'
$manifestJson = $manifest | ConvertTo-Json -Depth 6
$utf8NoBom = New-Object System.Text.UTF8Encoding -ArgumentList $false
[System.IO.File]::WriteAllText($manifestPath, $manifestJson, $utf8NoBom)

$iscc = Get-InnoCompiler
New-Item -ItemType Directory -Path $installerRoot -Force | Out-Null
$iss = Join-Path $repoRoot 'packaging\GPTRemoteOperations.iss'
$isccArgs = @(
  "/DStageRoot=$stageRoot",
  "/DProductVersion=$version",
  "/O$installerRoot",
  "/FGPT-Remote-Operations-$version-x64"
)
if ($FailAt -eq 'manifest') { $isccArgs += '/DFAIL_AT_MANIFEST=1' }
if ($FailAt -eq 'post-shutdown') { $isccArgs += '/DFAIL_AT_POST_SHUTDOWN=1' }
if ($FailAt -eq 'activation') { $isccArgs += '/DFAIL_AT_ACTIVATION=1' }
$isccArgs += $iss
Invoke-Checked -Label 'Inno Setup compiler' -Executable $iscc -Arguments $isccArgs
if (-not (Test-Path -LiteralPath $installerPath -PathType Leaf)) {
  throw "Inno Setup completed without producing $installerPath"
}
$installerHash = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath $installerShaPath -Value ("$installerHash  $installerName") -NoNewline
Write-Host "INSTALLER=$installerPath"
Write-Host "SHA256=$installerHash"
Write-Host "STAGE=$stageRoot"
