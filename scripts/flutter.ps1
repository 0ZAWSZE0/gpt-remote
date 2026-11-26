[CmdletBinding()]
param(
  [ValidateSet('flutter', 'dart')]
  [string]$Tool = 'flutter',

  [Parameter(Position = 1, ValueFromRemainingArguments = $true)]
  [string[]]$ToolArguments = @()
)

$ErrorActionPreference = 'Stop'

function Suspend-GitRepositoryEnvironment {
  $names = @(
    'GIT_DIR',
    'GIT_WORK_TREE',
    'GIT_INDEX_FILE',
    'GIT_OBJECT_DIRECTORY',
    'GIT_ALTERNATE_OBJECT_DIRECTORIES',
    'GIT_COMMON_DIR',
    'GIT_NAMESPACE',
    'GIT_PREFIX'
  )
  $saved = @{}
  foreach ($name in $names) {
    $value = [Environment]::GetEnvironmentVariable($name, 'Process')
    if ($null -ne $value) {
      $saved[$name] = $value
      [Environment]::SetEnvironmentVariable($name, $null, 'Process')
    }
  }
  return $saved
}

function Restore-GitRepositoryEnvironment {
  param([hashtable]$Saved)

  foreach ($name in $Saved.Keys) {
    [Environment]::SetEnvironmentVariable($name, $Saved[$name], 'Process')
  }
}

$expectedFlutterVersion = '3.50.0'
$expectedDartVersion = '3.14.0'
$repositoryRoot = Split-Path -Parent $PSScriptRoot
$flutterRoot = if ($env:FLUTTER_ROOT) {
  $env:FLUTTER_ROOT
} else {
  'D:\tools\flutter'
}

$flutterExecutable = Join-Path $flutterRoot 'bin\flutter.bat'
$dartExecutable = Join-Path $flutterRoot 'bin\dart.bat'
if (-not (Test-Path -LiteralPath $flutterExecutable -PathType Leaf)) {
  throw "Pinned Flutter SDK was not found at '$flutterRoot'. Set FLUTTER_ROOT or install Flutter $expectedFlutterVersion at D:\tools\flutter."
}

$suspendedGitEnvironment = Suspend-GitRepositoryEnvironment
try {
  $versionOutput = & $flutterExecutable --version --machine
  $versionExitCode = $LASTEXITCODE
} finally {
  Restore-GitRepositoryEnvironment $suspendedGitEnvironment
}
if ($versionExitCode -ne 0) {
  throw "Unable to read the Flutter SDK version from '$flutterRoot'."
}
$versionText = $versionOutput -join [Environment]::NewLine
$jsonStart = $versionText.IndexOf('{')
$jsonEnd = $versionText.LastIndexOf('}')
if ($jsonStart -lt 0 -or $jsonEnd -le $jsonStart) {
  throw "Unable to parse the Flutter SDK version output from '$flutterRoot'."
}
try {
  $version = $versionText.Substring($jsonStart, $jsonEnd - $jsonStart + 1) | ConvertFrom-Json
} catch {
  throw "Unable to parse the Flutter SDK version output from '$flutterRoot'."
}
if ($version.frameworkVersion -ne $expectedFlutterVersion -or $version.dartSdkVersion -ne $expectedDartVersion) {
  throw "Expected Flutter $expectedFlutterVersion / Dart $expectedDartVersion, found Flutter $($version.frameworkVersion) / Dart $($version.dartSdkVersion)."
}

$env:FLUTTER_ROOT = $flutterRoot
$executable = if ($Tool -eq 'dart') { $dartExecutable } else { $flutterExecutable }
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
  throw "Pinned $Tool executable was not found at '$executable'."
}

$projectDirectory = Join-Path $repositoryRoot 'apps\operations-app'
if (-not (Test-Path -LiteralPath $projectDirectory -PathType Container)) {
  throw "Operations App directory was not found at '$projectDirectory'."
}

$suspendedGitEnvironment = Suspend-GitRepositoryEnvironment
Push-Location $projectDirectory
try {
  & $executable @ToolArguments
  $exitCode = $LASTEXITCODE
} finally {
  Pop-Location
  Restore-GitRepositoryEnvironment $suspendedGitEnvironment
}
exit $exitCode