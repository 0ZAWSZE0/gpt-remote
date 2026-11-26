$ErrorActionPreference = "Stop"

Import-Module (Join-Path $PSScriptRoot "lan-network.psm1") -Force
Import-Module (Join-Path $PSScriptRoot "lan-firewall.psm1") -Force

function Get-GptRemoteLanReadinessFacts {
  param(
    [string]$LanAddress,
    [int]$Port,
    [int]$TimeoutSeconds
  )

  $network = Get-GptRemoteLanNetworkFacts `
    -LanAddress $LanAddress `
    -Port $Port `
    -TimeoutSeconds $TimeoutSeconds

  return [pscustomobject]@{
    administrator = $network.administrator
    targetInterface = $network.targetInterface
    listeners = @($network.listeners)
    listenersError = $network.listenersError
    health = $network.health
    firewall = Get-GptRemoteFirewallSnapshot -Port $Port
  }
}

Export-ModuleMember -Function @(
  "Get-GptRemoteAdministratorState",
  "Get-GptRemoteFirewallRepairDecision",
  "Get-GptRemoteFirewallRuleName",
  "Get-GptRemoteFirewallSnapshot",
  "Get-GptRemoteHealthFacts",
  "Get-GptRemoteLanNetworkFacts",
  "Get-GptRemoteLanReadinessFacts",
  "Get-GptRemoteListenerSnapshot",
  "Get-GptRemoteTargetInterfaceFacts",
  "Test-GptRemoteFirewallRuleFacts",
  "Test-GptRemoteGatewayHealthFacts",
  "Test-GptRemotePublicExposureRule",
  "Test-GptRemoteRfc1918IPv4"
)
