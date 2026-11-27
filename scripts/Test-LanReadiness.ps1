[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)]
  [string]$LanAddress,

  [ValidateRange(1, 65535)]
  [int]$Port = 8787,

  [ValidateRange(1, 30)]
  [int]$TimeoutSeconds = 3,

  [string]$FactsPath,

  [ValidateSet("Human", "Json")]
  [string]$OutputFormat = "Human"
)

$ErrorActionPreference = "Stop"
Import-Module (Join-Path $PSScriptRoot "lan-readiness.psm1") -Force
Import-Module (Join-Path $PSScriptRoot "lan-readiness-report.psm1") -Force

if (-not (Test-GptRemoteRfc1918IPv4 -AddressText $LanAddress)) {
  if ($OutputFormat -eq "Json") {
    $report = New-GptRemotePreflightFailureReport `
      -LanAddress $LanAddress `
      -Port $Port `
      -Summary "$LanAddress is not an explicit RFC1918 private IPv4 address." `
      -MissingFacts @("input.lanAddress")
    Write-GptRemoteReadinessJson -Report $report
    exit 2
  }
  Write-Host "FAIL target: $LanAddress is not an RFC1918 private IPv4 address"
  Write-Host "LAN readiness: NOT READY"
  Write-Host "Next: pass the intended private-LAN IPv4 address assigned to the Gateway host."
  exit 2
}

try {
  if ($FactsPath) {
    $facts = Get-Content -Raw -LiteralPath $FactsPath | ConvertFrom-Json -ErrorAction Stop
  } else {
    $facts = Get-GptRemoteLanReadinessFacts `
      -LanAddress $LanAddress `
      -Port $Port `
      -TimeoutSeconds $TimeoutSeconds
  }
} catch {
  $message = ([string]$_.Exception.Message -split "`r?`n")[0].Trim()
  if ($OutputFormat -eq "Json") {
    $report = New-GptRemotePreflightFailureReport `
      -LanAddress $LanAddress `
      -Port $Port `
      -Summary "LAN readiness facts could not be collected ($message)." `
      -MissingFacts @("facts")
    Write-GptRemoteReadinessJson -Report $report
    exit 2
  }
  Write-Host "FAIL facts: could not collect LAN readiness facts ($message)"
  Write-Host "LAN readiness: NOT READY"
  Write-Host "Next: rerun with valid facts or check that the Windows network cmdlets are available"
  exit 2
}

$requiredFacts = @("administrator", "targetInterface", "listeners", "listenersError", "health", "firewall")
$missingFacts = @($requiredFacts | Where-Object { $facts.PSObject.Properties.Name -notcontains $_ })

$nestedMissing = New-Object System.Collections.Generic.List[string]
if ($facts.targetInterface) {
  foreach ($property in @("found", "addressState", "adapterStatus", "interfaceAlias", "interfaceIndex", "networkCategory", "error")) {
    if ($facts.targetInterface.PSObject.Properties.Name -notcontains $property) {
      $nestedMissing.Add("targetInterface.$property")
    }
  }
}

if ($facts.health) {
  foreach ($scope in @("local", "lan")) {
    if ($facts.health.PSObject.Properties.Name -notcontains $scope) {
      $nestedMissing.Add("health.$scope")
      continue
    }

    foreach ($property in @("reached", "statusCode", "ok", "service", "error")) {
      if ($facts.health.$scope.PSObject.Properties.Name -notcontains $property) {
        $nestedMissing.Add("health.$scope.$property")
      }
    }
  }
}

if ($facts.firewall) {
  foreach ($property in @("ruleName", "queryError", "activePolicyError", "rules", "activeInboundAllowRules")) {
    if ($facts.firewall.PSObject.Properties.Name -notcontains $property) {
      $nestedMissing.Add("firewall.$property")
    }
  }
}

$missingFacts = @($missingFacts) + @($nestedMissing)
if ($missingFacts.Count -gt 0) {
  if ($OutputFormat -eq "Json") {
    $report = New-GptRemotePreflightFailureReport `
      -LanAddress $LanAddress `
      -Port $Port `
      -Summary "LAN readiness facts are incomplete and cannot be mapped safely." `
      -MissingFacts $missingFacts
    Write-GptRemoteReadinessJson -Report $report
    exit 2
  }
  Write-Host "FAIL facts: missing required fields: $($missingFacts -join ', ')"
  Write-Host "LAN readiness: NOT READY"
  Write-Host "Next: provide a complete LAN readiness facts fixture"
  exit 2
}

if ($OutputFormat -eq "Json") {
  $report = New-GptRemoteReadinessReport `
    -LanAddress $LanAddress `
    -Port $Port `
    -Facts $facts
  Write-GptRemoteReadinessJson -Report $report
  if ($report.overall -eq "pass") {
    exit 0
  }
  exit 1
}

$targetInterface = $facts.targetInterface
$firewallRules = @($facts.firewall.rules)
$allPassed = $true
$remediation = New-Object System.Collections.Generic.List[string]
$startRemediation = "Start the Gateway: pnpm start"
$firewallRemediation = "From an elevated PowerShell, repair the Private-profile firewall rule: pnpm firewall:lan"
$activePolicyRemediation = "Disable or remove the conflicting active rule/GPO from an elevated PowerShell, then rerun: Get-NetFirewallRule -PolicyStore ActiveStore"

Write-Host "PASS target: $LanAddress is an RFC1918 private IPv4 address"

$networkOk = (
  $targetInterface.found -eq $true -and
  $targetInterface.addressState -eq "Preferred" -and
  $targetInterface.adapterStatus -eq "Up" -and
  $targetInterface.networkCategory -eq "Private"
)
if ($networkOk) {
  Write-Host "PASS network: $($targetInterface.interfaceAlias) is $($targetInterface.adapterStatus) with Private profile"
} else {
  Write-Host "FAIL network: $LanAddress must be Preferred on an Up adapter with a Private network profile (found=$($targetInterface.found) addressState=$($targetInterface.addressState) adapterStatus=$($targetInterface.adapterStatus) networkCategory=$($targetInterface.networkCategory))"
  $remediation.Add("Ensure $LanAddress is assigned to an Up LAN adapter with the Private network profile, then rerun")
  $allPassed = $false
}

if ($facts.administrator -eq $true) {
  Write-Host "PASS administrator privileges"
} else {
  Write-Host "FAIL administrator privileges: the preflight must run from elevated PowerShell"
  $remediation.Add("Re-run the preflight from an elevated PowerShell")
  $allPassed = $false
}

$listeners = @($facts.listeners)
$matchingListeners = @($listeners | Where-Object {
  [int]$_.localPort -eq $Port -and
  ([string]$_.state -eq "Listen") -and
  (([string]$_.localAddress -eq "0.0.0.0") -or ([string]$_.localAddress -eq $LanAddress))
})
if ($facts.listenersError) {
  Write-Host "FAIL listener: could not inspect TCP $Port ($($facts.listenersError))"
  $remediation.Add($startRemediation)
  $allPassed = $false
} elseif ($matchingListeners.Count -eq 0) {
  Write-Host "FAIL listener: no TCP $Port listener was found on $LanAddress or 0.0.0.0"
  $remediation.Add($startRemediation)
  $allPassed = $false
} else {
  Write-Host "PASS listener: TCP $Port is listening on $($matchingListeners[0].localAddress)"
}

if (Test-GptRemoteGatewayHealthFacts -Health $facts.health.local) {
  Write-Host "PASS local health: http://127.0.0.1:$Port/api/health"
} else {
  $reason = if ($facts.health.local.error) { $facts.health.local.error } else { "unexpected health response" }
  Write-Host "FAIL local health: http://127.0.0.1:$Port/api/health ($reason)"
  $remediation.Add($startRemediation)
  $allPassed = $false
}

if (Test-GptRemoteGatewayHealthFacts -Health $facts.health.lan) {
  Write-Host "PASS LAN health: http://${LanAddress}:$Port/api/health"
} else {
  $reason = if ($facts.health.lan.error) { $facts.health.lan.error } else { "unexpected health response" }
  Write-Host "FAIL LAN health: http://${LanAddress}:$Port/api/health ($reason)"
  if (Test-GptRemoteGatewayHealthFacts -Health $facts.health.local) {
    $remediation.Add($firewallRemediation)
  } else {
    $remediation.Add($startRemediation)
  }
  $allPassed = $false
}

if ($facts.firewall.queryError) {
  Write-Host "FAIL firewall rule: could not inspect $($facts.firewall.ruleName) ($($facts.firewall.queryError))"
  $remediation.Add("Inspect Windows Firewall from an elevated PowerShell, then rerun the preflight")
  $allPassed = $false
} elseif ($firewallRules.Count -eq 0) {
  Write-Host "FAIL firewall rule: $($facts.firewall.ruleName) is missing"
  $remediation.Add($firewallRemediation)
  $allPassed = $false
} elseif ($firewallRules.Count -gt 1) {
  Write-Host "FAIL firewall rule: $($facts.firewall.ruleName) must be unique (found $($firewallRules.Count))"
  $remediation.Add($firewallRemediation)
  $allPassed = $false
} else {
  $firewallCheck = Test-GptRemoteFirewallRuleFacts -Rule $firewallRules[0] -ExpectedPort $Port
  if ($firewallCheck.IsValid) {
    Write-Host "PASS firewall rule: $($firewallRules[0].displayName) is enabled inbound Allow TCP/$Port with only the Private profile"
  } else {
    Write-Host "FAIL firewall rule: $($firewallRules[0].displayName) is incorrect ($($firewallCheck.Detail))"
    $remediation.Add($firewallRemediation)
    $allPassed = $false
  }
}

if ($facts.firewall.activePolicyError) {
  Write-Host "FAIL public exposure: could not inspect the effective ActiveStore policy ($($facts.firewall.activePolicyError))"
  $remediation.Add($activePolicyRemediation)
  $allPassed = $false
} else {
  $activeConflicts = @($facts.firewall.activeInboundAllowRules | Where-Object {
    Test-GptRemotePublicExposureRule -Rule $_ -ExpectedPort $Port -LanAddress $LanAddress
  })

  if ($activeConflicts.Count -gt 0) {
    $conflict = $activeConflicts[0]
    $profileText = @($conflict.profiles) -join ","
    $portText = @($conflict.localPorts) -join ","
    Write-Host "FAIL public exposure: $($conflict.displayName) creates an unsafe active allow path for TCP/$Port (name=$($conflict.name); profiles=$profileText; edgeTraversalPolicy=$($conflict.edgeTraversalPolicy); overrideBlockRules=$($conflict.overrideBlockRules); looseSourceMapping=$($conflict.looseSourceMapping); protocol=$($conflict.protocol); localPorts=$portText; source=$($conflict.policyStoreSourceType); conflicts=$($activeConflicts.Count))"
    $remediation.Add($activePolicyRemediation)
    $allPassed = $false
  } else {
    Write-Host "PASS public exposure: no unsafe active Public/Any or edge/override TCP/$Port allow path was found"
  }
}

if ($allPassed) {
  Write-Host "LAN readiness: READY"
  exit 0
}

Write-Host "LAN readiness: NOT READY"
foreach ($next in ($remediation | Select-Object -Unique)) {
  Write-Host "Next: $next"
}
exit 1
