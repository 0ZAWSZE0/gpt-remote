[CmdletBinding()]
param(
  [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'Programs\GPT Remote Operations')
)

$ErrorActionPreference = 'Stop'
$installRoot = [System.IO.Path]::GetFullPath($InstallRoot)
$recovery = Join-Path $installRoot 'gpt-remote-operations-recovery.exe'
if (Test-Path -LiteralPath $recovery -PathType Leaf) {
  foreach ($verb in @('shutdown', 'remove-app', 'remove')) {
    Write-Host "[uninstall] recovery $verb"
    $p = Start-Process -FilePath $recovery -ArgumentList @($verb) -WorkingDirectory $installRoot -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne 0) {
      Write-Warning "Recovery helper '$verb' exited with code $($p.ExitCode); continuing so the uninstaller can finish cleanup."
    }
  }
}
$uninstaller = Join-Path $installRoot 'unins000.exe'
if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
  Write-Host "[uninstall] $uninstaller"
  $p = Start-Process -FilePath $uninstaller -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') -Wait -PassThru -WindowStyle Hidden
  if ($p.ExitCode -ne 0) { throw "Uninstaller exited with code $($p.ExitCode)." }
} else {
  Write-Warning "No Inno uninstaller found under $installRoot; the per-user tasks were removed above."
}
Write-Host 'Operational data was preserved under %LOCALAPPDATA%\GPT Remote Operations.'