$ErrorActionPreference = "Stop"

Import-Module (Join-Path $PSScriptRoot "lan-network.psm1") -Force
Import-Module (Join-Path $PSScriptRoot "lan-firewall.psm1") -Force

function New-GptRemoteReadinessAction {
  param(
    [Parameter(Mandatory = $true)]
    [string]$ActionId,

    [Parameter(Mandatory = $true)]
    [string]$Text,

    [string]$Command,

    [bool]$RequiresElevation = $false
  )

  return [pscustomobject]@{
    actionId = $ActionId
    kind = if ($Command) { "action" } else { "instruction" }
    text = $Text
    command = if ($Command) { $Command } else { $null }
    requiresElevation = $RequiresElevation
  }
}

function New-GptRemoteReadinessCheck {
  param(
    [Parameter(Mandatory = $true)]
    [string]$Id,

    [Parameter(Mandatory = $true)]
    [ValidateSet("pass", "partial", "insufficient_privileges", "fail")]
    [string]$Status,

    [string]$FailureCategory,

    [Parameter(Mandatory = $true)]
    [string]$Summary,

    [hashtable]$Evidence = @{},

    [object[]]$NextActions = @()
  )

  return [pscustomobject]@{
    id = $Id
    status = $Status
    failureCategory = if ($FailureCategory) { $FailureCategory } else { $null }
    summary = $Summary
    evidence = $Evidence
    nextActions = @($NextActions)
  }
}

function Get-GptRemoteReadinessOverall {
  param(
    [Parameter(Mandatory = $true)]
    [object[]]$Checks
  )

  if (@($Checks | Where-Object { $_.status -eq "fail" }).Count -gt 0) {
    return "fail"
  }
  if (@($Checks | Where-Object { $_.status -eq "insufficient_privileges" }).Count -gt 0) {
    return "insufficient_privileges"
  }
  if (@($Checks | Where-Object { $_.status -eq "partial" }).Count -gt 0) {
    return "partial"
  }
  return "pass"
}

function New-GptRemoteReadinessReport {
  param(
    [Parameter(Mandatory = $true)]
    [string]$LanAddress,

    [Parameter(Mandatory = $true)]
    [int]$Port,

    [Parameter(Mandatory = $true)]
    [object]$Facts
  )

  $checks = New-Object System.Collections.Generic.List[object]
  $checks.Add((New-GptRemoteReadinessCheck `
    -Id "target_scope" `
    -Status "pass" `
    -Summary "$LanAddress is an explicit RFC1918 private IPv4 address." `
    -Evidence @{ rfc1918 = $true }))

  $targetInterface = $Facts.targetInterface
  $networkOk = (
    $targetInterface.found -eq $true -and
    $targetInterface.addressState -eq "Preferred" -and
    $targetInterface.adapterStatus -eq "Up" -and
    $targetInterface.networkCategory -eq "Private"
  )
  if ($networkOk) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "network" `
      -Status "pass" `
      -Summary "The configured address is Preferred on an Up Private-profile adapter." `
      -Evidence @{
        found = [bool]$targetInterface.found
        addressState = [string]$targetInterface.addressState
        adapterStatus = [string]$targetInterface.adapterStatus
        networkCategory = [string]$targetInterface.networkCategory
        interfaceAlias = [string]$targetInterface.interfaceAlias
      }))
  } else {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "network" `
      -Status "fail" `
      -FailureCategory "network_unavailable" `
      -Summary "$LanAddress must be Preferred on an Up adapter with a Private network profile." `
      -Evidence @{
        found = [bool]$targetInterface.found
        addressState = [string]$targetInterface.addressState
        adapterStatus = [string]$targetInterface.adapterStatus
        networkCategory = [string]$targetInterface.networkCategory
      } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "fix-lan-interface" `
        -Text "Assign $LanAddress to the intended Up LAN adapter and set that network profile to Private, then run the check again."))))
  }

  if ($Facts.administrator -eq $true) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "privilege" `
      -Status "pass" `
      -Summary "The read-only preflight is running with elevated firewall inspection evidence." `
      -Evidence @{ administrator = $true }))
  } else {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "privilege" `
      -Status "insufficient_privileges" `
      -FailureCategory "insufficient_privileges" `
      -Summary "Firewall and effective-policy evidence cannot be fully trusted without administrator inspection." `
      -Evidence @{ administrator = $false } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "inspect-firewall-elevated" `
        -Text "Open a separate elevated PowerShell and rerun the read-only Network Readiness check. This app never elevates automatically." `
        -Command "powershell.exe -NoProfile -NonInteractive -File scripts\Test-LanReadiness.ps1 -LanAddress $LanAddress -Port $Port -OutputFormat Json" `
        -RequiresElevation $true))))
  }

  $listeners = @($Facts.listeners)
  $matchingListeners = @($listeners | Where-Object {
    [int]$_.localPort -eq $Port -and
    ([string]$_.state -eq "Listen" -or [string]::IsNullOrWhiteSpace([string]$_.state)) -and
    ([string]$_.localAddress -eq $LanAddress -or [string]$_.localAddress -eq "0.0.0.0")
  })
  if ($Facts.listenersError) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "listener" `
      -Status "partial" `
      -FailureCategory "preflight_incomplete" `
      -Summary "TCP listener evidence could not be collected." `
      -Evidence @{ error = [string]$Facts.listenersError } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "rerun-network-readiness" `
        -Text "Rerun the read-only check from the Operations App and inspect listener diagnostics if this persists."))))
  } elseif ($matchingListeners.Count -eq 0) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "listener" `
      -Status "fail" `
      -FailureCategory "listener_missing" `
      -Summary "No TCP $Port listener covers $LanAddress or 0.0.0.0." `
      -Evidence @{ gatewayPort = $Port; matchingListenerCount = 0 } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "start-gateway" `
        -Text "Start the Gateway from the Operations App, wait until it is healthy, then run Network Readiness again."))))
  } else {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "listener" `
      -Status "pass" `
      -Summary "A TCP $Port listener covers the configured LAN address." `
      -Evidence @{
        gatewayPort = $Port
        matchingListenerCount = $matchingListeners.Count
        listenerAddresses = @($matchingListeners | ForEach-Object { [string]$_.localAddress } | Select-Object -Unique)
      }))
  }

  $localHealthOk = Test-GptRemoteGatewayHealthFacts -Health $Facts.health.local
  $localAction = New-GptRemoteReadinessAction `
    -ActionId "repair-gateway" `
    -Text "Start or repair the Gateway from the Operations App and rerun the check after local health passes."
  if ($localHealthOk) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "local_health" `
      -Status "pass" `
      -Summary "The loopback Gateway health endpoint is healthy." `
      -Evidence @{ reached = [bool]$Facts.health.local.reached; statusCode = $Facts.health.local.statusCode }))
  } else {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "local_health" `
      -Status "fail" `
      -FailureCategory "health_unreachable" `
      -Summary "The loopback Gateway health endpoint did not return the expected healthy payload." `
      -Evidence @{ reached = [bool]$Facts.health.local.reached; statusCode = $Facts.health.local.statusCode; error = [string]$Facts.health.local.error } `
      -NextActions @($localAction)))
  }

  $lanHealthOk = Test-GptRemoteGatewayHealthFacts -Health $Facts.health.lan
  if ($lanHealthOk) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "lan_health" `
      -Status "pass" `
      -Summary "The Gateway health endpoint is reachable through the configured LAN address." `
      -Evidence @{ reached = [bool]$Facts.health.lan.reached; statusCode = $Facts.health.lan.statusCode }))
  } else {
    $lanActions = if ($localHealthOk) {
      @((New-GptRemoteReadinessAction `
        -ActionId "open-firewall-remediation" `
        -Text "Local health works but LAN health does not. Review and, only if intended, apply the packaged Private-profile firewall remediation from a separate elevated PowerShell." `
        -RequiresElevation $true))
    } else {
      @($localAction)
    }
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "lan_health" `
      -Status "fail" `
      -FailureCategory "health_unreachable" `
      -Summary "The Gateway health endpoint is not reachable through the configured LAN address." `
      -Evidence @{ reached = [bool]$Facts.health.lan.reached; statusCode = $Facts.health.lan.statusCode; error = [string]$Facts.health.lan.error } `
      -NextActions $lanActions))
  }

  $firewallRules = @($Facts.firewall.rules)
  if ($Facts.firewall.queryError) {
    $firewallStatus = if ($Facts.administrator -eq $true) { "partial" } else { "insufficient_privileges" }
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "firewall_rule" `
      -Status $firewallStatus `
      -FailureCategory $(if ($firewallStatus -eq "insufficient_privileges") { "insufficient_privileges" } else { "firewall_unavailable" }) `
      -Summary "The managed firewall rule could not be inspected." `
      -Evidence @{ error = [string]$Facts.firewall.queryError; ruleName = [string]$Facts.firewall.ruleName } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "inspect-firewall-elevated" `
        -Text "Inspect Windows Firewall from a separate elevated PowerShell; this app will not elevate automatically." `
        -RequiresElevation $true))))
  } elseif ($firewallRules.Count -eq 0) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "firewall_rule" `
      -Status "fail" `
      -FailureCategory "firewall_misconfigured" `
      -Summary "The managed Private-profile firewall rule is missing." `
      -Evidence @{ ruleCount = 0; ruleName = [string]$Facts.firewall.ruleName } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "open-firewall-remediation" `
        -Text "Review the packaged Private-profile firewall remediation and apply it only from a separate elevated PowerShell." `
        -RequiresElevation $true))))
  } elseif ($firewallRules.Count -gt 1) {
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "firewall_rule" `
      -Status "fail" `
      -FailureCategory "firewall_misconfigured" `
      -Summary "The managed firewall rule is not unique." `
      -Evidence @{ ruleCount = $firewallRules.Count; ruleName = [string]$Facts.firewall.ruleName } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "open-firewall-remediation" `
        -Text "Review duplicate managed firewall rules and apply the packaged remediation from a separate elevated PowerShell." `
        -RequiresElevation $true))))
  } else {
    $firewallCheck = Test-GptRemoteFirewallRuleFacts -Rule $firewallRules[0] -ExpectedPort $Port
    if ($firewallCheck.IsValid) {
      $checks.Add((New-GptRemoteReadinessCheck `
        -Id "firewall_rule" `
        -Status "pass" `
        -Summary "The managed firewall rule is enabled for inbound TCP/$Port on only the Private profile." `
        -Evidence @{ ruleCount = 1; ruleName = [string]$firewallRules[0].name }))
    } else {
      $checks.Add((New-GptRemoteReadinessCheck `
        -Id "firewall_rule" `
        -Status "fail" `
        -FailureCategory "firewall_misconfigured" `
        -Summary "The managed firewall rule does not match the required Private-only TCP/$Port shape." `
        -Evidence @{ ruleCount = 1; ruleName = [string]$firewallRules[0].name; detail = [string]$firewallCheck.Detail } `
        -NextActions @((New-GptRemoteReadinessAction `
          -ActionId "open-firewall-remediation" `
          -Text "Review the rule mismatch and apply the packaged Private-profile firewall remediation only from a separate elevated PowerShell." `
          -RequiresElevation $true))))
    }
  }

  if ($Facts.firewall.activePolicyError) {
    $activeStatus = if ($Facts.administrator -eq $true) { "partial" } else { "insufficient_privileges" }
    $checks.Add((New-GptRemoteReadinessCheck `
      -Id "public_exposure" `
      -Status $activeStatus `
      -FailureCategory $(if ($activeStatus -eq "insufficient_privileges") { "insufficient_privileges" } else { "firewall_unavailable" }) `
      -Summary "The effective active firewall policy could not be inspected, so public exposure cannot be ruled out." `
      -Evidence @{ error = [string]$Facts.firewall.activePolicyError } `
      -NextActions @((New-GptRemoteReadinessAction `
        -ActionId "inspect-active-firewall" `
        -Text "Inspect the effective ActiveStore policy from a separate elevated PowerShell; this app never elevates automatically." `
        -Command "Get-NetFirewallRule -PolicyStore ActiveStore" `
        -RequiresElevation $true))))
  } else {
    $conflicts = @($Facts.firewall.activeInboundAllowRules | Where-Object {
      Test-GptRemotePublicExposureRule -Rule $_ -ExpectedPort $Port
    })
    if ($conflicts.Count -gt 0) {
      $checks.Add((New-GptRemoteReadinessCheck `
        -Id "public_exposure" `
        -Status "fail" `
        -FailureCategory "public_exposure" `
        -Summary "The active firewall policy contains a Public/Any or edge/override allow path for TCP/$Port." `
        -Evidence @{ conflictCount = $conflicts.Count; ruleNames = @($conflicts | ForEach-Object { [string]$_.name }) } `
        -NextActions @((New-GptRemoteReadinessAction `
          -ActionId "remove-public-exposure" `
          -Text "Review and remove the conflicting Public/Any or edge-traversal allow rule from a separate elevated PowerShell, then run the read-only check again." `
          -RequiresElevation $true))))
    } else {
      $checks.Add((New-GptRemoteReadinessCheck `
        -Id "public_exposure" `
        -Status "pass" `
        -Summary "No unsafe active Public/Any or edge/override TCP/$Port allow path was found." `
        -Evidence @{ conflictCount = 0 }))
    }
  }

  $checkArray = $checks.ToArray()
  return [pscustomobject]@{
    schemaVersion = 1
    checkedAt = [DateTimeOffset]::UtcNow.ToString("o")
    input = [pscustomobject]@{
      lanAddress = $LanAddress
      gatewayPort = $Port
    }
    overall = Get-GptRemoteReadinessOverall -Checks $checkArray
    privilege = if ($Facts.administrator -eq $true) { "elevated" } else { "standard" }
    checks = $checkArray
  }
}

function New-GptRemotePreflightFailureReport {
  param(
    [Parameter(Mandatory = $true)]
    [string]$LanAddress,

    [Parameter(Mandatory = $true)]
    [int]$Port,

    [Parameter(Mandatory = $true)]
    [string]$Summary,

    [string[]]$MissingFacts = @(),

    [ValidateSet("elevated", "standard")]
    [string]$Privilege = "standard"
  )

  $evidence = @{}
  if ($MissingFacts.Count -gt 0) {
    $evidence.missingFacts = @($MissingFacts)
  }
  $check = New-GptRemoteReadinessCheck `
    -Id "preflight" `
    -Status "fail" `
    -FailureCategory "preflight_incomplete" `
    -Summary $Summary `
    -Evidence $evidence `
    -NextActions @((New-GptRemoteReadinessAction `
      -ActionId "rerun-network-readiness" `
      -Text "Rerun the read-only Network Readiness check and inspect the listed missing evidence if the failure persists."))
  return [pscustomobject]@{
    schemaVersion = 1
    checkedAt = [DateTimeOffset]::UtcNow.ToString("o")
    input = [pscustomobject]@{ lanAddress = $LanAddress; gatewayPort = $Port }
    overall = "fail"
    privilege = $Privilege
    checks = @($check)
  }
}

function Write-GptRemoteReadinessJson {
  param(
    [Parameter(Mandatory = $true)]
    [object]$Report
  )

  Write-Output ($Report | ConvertTo-Json -Depth 20 -Compress)
}

Export-ModuleMember -Function @(
  "Get-GptRemoteReadinessOverall",
  "New-GptRemotePreflightFailureReport",
  "New-GptRemoteReadinessAction",
  "New-GptRemoteReadinessCheck",
  "New-GptRemoteReadinessReport",
  "Write-GptRemoteReadinessJson"
)
