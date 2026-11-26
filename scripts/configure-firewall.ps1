param(
  [switch]$Remove,
  [int]$Port = 8787
)

$ErrorActionPreference = "Stop"
$ruleName = "GPT Remote Gateway (TCP $Port)"

if ($Remove) {
  $existing = Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
  if ($existing) {
    Remove-NetFirewallRule -DisplayName $ruleName
    Write-Host "Removed firewall rule: $ruleName"
  } else {
    Write-Host "Firewall rule does not exist: $ruleName"
  }
  return
}

$existing = Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
if ($existing) {
  Write-Host "Firewall rule already exists: $ruleName"
  return
}

New-NetFirewallRule `
  -DisplayName $ruleName `
  -Direction Inbound `
  -Action Allow `
  -Protocol TCP `
  -LocalPort $Port `
  -Profile Private `
  -Description "Allow phones on the same private LAN to reach the GPT Remote Gateway." | Out-Null
Write-Host "Added Private-profile firewall rule: $ruleName"