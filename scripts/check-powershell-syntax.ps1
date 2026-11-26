$ErrorActionPreference = "Stop"

$powerShellFiles = Get-ChildItem -LiteralPath $PSScriptRoot -File |
  Where-Object { $_.Extension -eq ".ps1" -or $_.Extension -eq ".psm1" } |
  Sort-Object Name
$failed = $false
$repositoryRoot = Split-Path -Parent $PSScriptRoot

foreach ($script in $powerShellFiles) {
  $tokens = $null
  $errors = $null
  [System.Management.Automation.Language.Parser]::ParseFile(
    $script.FullName,
    [ref]$tokens,
    [ref]$errors
  ) | Out-Null

  if ($errors.Count -eq 0) {
    Write-Host "PowerShell syntax OK: $($script.Name)"
    continue
  }

  $failed = $true
  foreach ($parseError in $errors) {
    $line = $parseError.Extent.StartLineNumber
    $column = $parseError.Extent.StartColumnNumber
    $relativePath = $script.FullName.Substring($repositoryRoot.Length + 1)
    [Console]::Error.WriteLine(
      "${relativePath}:${line}:${column}: $($parseError.Message)"
    )
  }
}

if ($failed) {
  Write-Host "PowerShell syntax check failed."
  exit 1
}

Write-Host "PowerShell syntax check passed: $($powerShellFiles.Count) files."
