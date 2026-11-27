[CmdletBinding()]
param(
  [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'Programs\GPT Remote Operations'),
  [switch]$DeleteData,
  [switch]$ConfirmDeleteData
)

$ErrorActionPreference = 'Stop'
if ($DeleteData -and -not $ConfirmDeleteData) {
  throw 'Deleting local Operations data requires -ConfirmDeleteData. The default uninstall preserves all local data.'
}
if ($ConfirmDeleteData -and -not $DeleteData) {
  throw '-ConfirmDeleteData requires -DeleteData.'
}

$installRoot = [System.IO.Path]::GetFullPath($InstallRoot)
$dataRoot = Join-Path $env:LOCALAPPDATA 'GPT Remote Operations'
$recovery = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
$uninstaller = Join-Path $installRoot 'unins000.exe'

function Invoke-RecoveryHelper {
  param(
    [Parameter(Mandatory = $true)][string]$Verb,
    [string]$RequestPath
  )

  if (-not (Test-Path -LiteralPath $recovery -PathType Leaf)) {
    throw "The fixed recovery helper is missing at $recovery. No process was force-killed and local data remains intact."
  }

  $arguments = $Verb
  if ($RequestPath) {
    $arguments = $Verb + ' "' + $RequestPath + '"'
  }
  Write-Host "[uninstall] recovery $Verb"
  $process = Start-Process -FilePath $recovery -ArgumentList $arguments -WorkingDirectory $installRoot -Wait -PassThru -WindowStyle Hidden
  if ($process.ExitCode -ne 0) {
    throw "Recovery helper '$Verb' exited with code $($process.ExitCode). Uninstall aborted without force-killing any process; local data remains intact."
  }
}

if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
  $uninstallerArgs = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
  if ($DeleteData) {
    $uninstallerArgs += '/DELETEOPERATIONSDATA'
    $uninstallerArgs += '/CONFIRMDELETEDATA'
  }
  Write-Host "[uninstall] $uninstaller"
  $process = Start-Process -FilePath $uninstaller -ArgumentList $uninstallerArgs -Wait -PassThru -WindowStyle Hidden
  if ($process.ExitCode -ne 0) { throw "Uninstaller exited with code $($process.ExitCode)." }
} elseif (Test-Path -LiteralPath $recovery -PathType Leaf) {
  Invoke-RecoveryHelper -Verb shutdown
  Invoke-RecoveryHelper -Verb remove-app
  Invoke-RecoveryHelper -Verb remove

  if ($DeleteData) {
    $requestRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('GPTRemoteOperations-uninstall-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $requestRoot | Out-Null
    $requestPath = Join-Path $requestRoot 'delete-data-request.json'
    $resultPath = Join-Path $requestRoot 'delete-data-result.json'
    try {
      $request = [ordered]@{
        dataRoot = $dataRoot
        installRoot = $installRoot
        confirmed = $true
        resultPath = $resultPath
      }
      $json = $request | ConvertTo-Json -Depth 3
      $utf8NoBom = New-Object System.Text.UTF8Encoding -ArgumentList $false
      [System.IO.File]::WriteAllText($requestPath, $json, $utf8NoBom)
      Invoke-RecoveryHelper -Verb delete-operations-data -RequestPath $requestPath
    } finally {
      Remove-Item -LiteralPath $requestPath -Force -ErrorAction SilentlyContinue
      Remove-Item -LiteralPath $resultPath -Force -ErrorAction SilentlyContinue
      Remove-Item -LiteralPath ($resultPath + '.txt') -Force -ErrorAction SilentlyContinue
      Remove-Item -LiteralPath $requestRoot -Force -ErrorAction SilentlyContinue
    }
  }
  Write-Warning "No Inno uninstaller found under $installRoot; fixed-helper shutdown/login-task cleanup completed."
} elseif ($DeleteData) {
  throw "No installer uninstaller or fixed recovery helper was found under $installRoot. Local Operations data was preserved."
} else {
  Write-Warning "No installer uninstaller or fixed recovery helper was found under $installRoot; no local data was changed."
}

if ($DeleteData) {
  Write-Host 'Explicitly confirmed local Operations data deletion completed.'
} else {
  Write-Host 'Operational data was preserved under %LOCALAPPDATA%\GPT Remote Operations.'
}
