param(
  [switch]$Remove,
  [ValidateRange(1, 65535)]
  [int]$Port = 8787
)

$ErrorActionPreference = "Stop"
Import-Module (Join-Path $PSScriptRoot "lan-readiness.psm1") -Force

$ruleName = Get-GptRemoteFirewallRuleName -Port $Port
$identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object System.Security.Principal.WindowsPrincipal($identity)
$isAdministrator = $principal.IsInRole(
  [System.Security.Principal.WindowsBuiltInRole]::Administrator
)

if (-not $isAdministrator) {
  Write-Host "Administrator privileges are required to change Windows Firewall rules."
  Write-Host "Open PowerShell as Administrator and run this command again."
  exit 1
}

try {
  $snapshot = Get-GptRemoteFirewallSnapshot -Port $Port
  if ($snapshot.queryError) {
    throw $snapshot.queryError
  }

  if ($Remove) {
    if ($snapshot.rules.Count -eq 0) {
      Write-Host "Firewall rule does not exist: $ruleName"
      exit 0
    }

    Remove-NetFirewallRule -DisplayName $ruleName
    Write-Host "Removed firewall rule: $ruleName"
    exit 0
  }

  if ($snapshot.rules.Count -eq 1) {
    $ruleCheck = Test-GptRemoteFirewallRuleFacts -Rule $snapshot.rules[0] -ExpectedPort $Port
    if ($ruleCheck.IsValid) {
      Write-Host "Firewall rule already exists and is valid: $ruleName"
      exit 0
    }
  }

  if ($snapshot.rules.Count -gt 0) {
    Remove-NetFirewallRule -DisplayName $ruleName
    Write-Host "Removed invalid firewall rule: $ruleName"
  }

  New-NetFirewallRule `
    -DisplayName $ruleName `
    -Direction Inbound `
    -Action Allow `
    -Protocol TCP `
    -LocalPort $Port `
    -Profile Private `
    -LocalAddress Any `
    -RemoteAddress Any `
    -Description "Allow phones on the same private LAN to reach the GPT Remote Gateway." | Out-Null

  $result = Get-GptRemoteFirewallSnapshot -Port $Port
  if ($result.queryError -or $result.rules.Count -ne 1) {
    throw "The firewall rule was created but could not be verified."
  }

  $resultCheck = Test-GptRemoteFirewallRuleFacts -Rule $result.rules[0] -ExpectedPort $Port
  if (-not $resultCheck.IsValid) {
    throw "The firewall rule was created but does not match the required Private TCP/$Port contract: $($resultCheck.Detail)"
  }

  Write-Host "Added Private-profile firewall rule: $ruleName"
  exit 0
} catch {
  $message = ([string]$_.Exception.Message -split "`r?`n")[0].Trim()
  Write-Host "Failed to configure firewall rule '$ruleName': $message"
  exit 1
}
