param(
  [switch]$Remove,
  [switch]$PlanOnly,
  [ValidateRange(1, 65535)]
  [int]$Port = 8787,
  [string]$FactsPath
)

$ErrorActionPreference = "Stop"
Import-Module (Join-Path $PSScriptRoot "lan-readiness.psm1") -Force

$ruleName = Get-GptRemoteFirewallRuleName -Port $Port

if ($PlanOnly -and $Remove) {
  Write-Host "PlanOnly cannot be combined with Remove."
  exit 2
}

if ($FactsPath -and -not $PlanOnly) {
  Write-Host "FactsPath is only supported with PlanOnly; refusing to mutate firewall state from injected facts."
  exit 2
}

if ($PlanOnly) {
  try {
    if ($FactsPath) {
      $facts = Get-Content -Raw -LiteralPath $FactsPath | ConvertFrom-Json -ErrorAction Stop
      $snapshot = $facts.firewall
    } else {
      $snapshot = Get-GptRemoteFirewallSnapshot -Port $Port
    }

    if (-not $snapshot) {
      throw "facts did not contain firewall state"
    }

    $decision = Get-GptRemoteFirewallRepairDecision -Snapshot $snapshot -ExpectedPort $Port
    if ($decision.Action -eq "Error") {
      Write-Host "ERROR firewall rule: $($decision.Detail)"
      exit 1
    }
    if ($decision.Action -eq "Keep") {
      Write-Host "KEEP firewall rule: $ruleName is valid"
      exit 0
    }

    Write-Host "REPAIR firewall rule: $ruleName ($($decision.Detail))"
    exit 0
  } catch {
    $message = ([string]$_.Exception.Message -split "`r?`n")[0].Trim()
    Write-Host "Failed to plan firewall rule '$ruleName': $message"
    exit 2
  }
}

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

    Remove-NetFirewallRule -DisplayName $ruleName -PolicyStore PersistentStore
    $remaining = Get-GptRemoteFirewallSnapshot -Port $Port
    if ($remaining.rules.Count -gt 0) {
      throw "The firewall rule remains active after removal, possibly from Group Policy."
    }
    Write-Host "Removed firewall rule: $ruleName"
    exit 0
  }

  $decision = Get-GptRemoteFirewallRepairDecision -Snapshot $snapshot -ExpectedPort $Port
  if ($decision.Action -eq "Error") {
    throw $decision.Detail
  }
  if ($decision.Action -eq "Keep") {
    Write-Host "Firewall rule already exists and is valid: $ruleName"
    exit 0
  }

  if ($snapshot.rules.Count -gt 0) {
    Remove-NetFirewallRule -DisplayName $ruleName -PolicyStore PersistentStore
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
    -EdgeTraversalPolicy Block `
    -OverrideBlockRules $false `
    -LocalOnlyMapping $false `
    -LooseSourceMapping $false `
    -PolicyStore PersistentStore `
    -Description "Allow phones on the same private LAN to reach the GPT Remote Gateway." | Out-Null

  $result = Get-GptRemoteFirewallSnapshot -Port $Port
  $resultDecision = Get-GptRemoteFirewallRepairDecision -Snapshot $result -ExpectedPort $Port
  if ($resultDecision.Action -ne "Keep") {
    throw "The firewall rule was created but does not match the required contract: $($resultDecision.Detail)"
  }

  Write-Host "Added Private-profile firewall rule: $ruleName"
  exit 0
} catch {
  $message = ([string]$_.Exception.Message -split "`r?`n")[0].Trim()
  Write-Host "Failed to configure firewall rule '$ruleName': $message"
  exit 1
}