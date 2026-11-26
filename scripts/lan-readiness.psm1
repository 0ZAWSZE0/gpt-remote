function Get-GptRemoteFirewallRuleName {
  param([int]$Port)

  return "GPT Remote Gateway (TCP $Port)"
}

function Test-GptRemoteRfc1918IPv4 {
  param([string]$AddressText)

  $address = $null
  if (-not [System.Net.IPAddress]::TryParse($AddressText, [ref]$address)) {
    return $false
  }

  if ($address.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) {
    return $false
  }

  $bytes = $address.GetAddressBytes()
  return (
    $bytes[0] -eq 10 -or
    ($bytes[0] -eq 172 -and $bytes[1] -ge 16 -and $bytes[1] -le 31) -or
    ($bytes[0] -eq 192 -and $bytes[1] -eq 168)
  )
}

function Test-GptRemoteGatewayHealthFacts {
  param($Health)

  return (
    $Health.reached -eq $true -and
    $Health.statusCode -eq 200 -and
    $Health.ok -eq $true -and
    $Health.service -eq "gpt-remote-gateway"
  )
}

function ConvertTo-GptRemoteNormalizedValues {
  param($Value)

  $values = New-Object System.Collections.Generic.List[string]
  foreach ($item in @($Value)) {
    if ($null -eq $item) {
      continue
    }

    foreach ($part in ([string]$item).Split(',')) {
      $normalized = $part.Trim()
      if ($normalized) {
        $values.Add($normalized)
      }
    }
  }

  return @($values)
}

function Test-GptRemoteProfileIncludesPublic {
  param(
    $Value,
    $NumericValue
  )

  $profiles = @(ConvertTo-GptRemoteNormalizedValues -Value $Value)
  foreach ($profile in $profiles) {
    if ($profile -eq "Any" -or $profile -eq "Public") {
      return $true
    }
  }

  if ($null -ne $NumericValue -and [string]$NumericValue -ne "") {
    $mask = [int]$NumericValue
    if ($mask -eq 0 -or ($mask -band 4) -ne 0) {
      return $true
    }
  }

  return $false
}

function Test-GptRemotePortRangeContains {
  param(
    [string]$Value,
    [int]$ExpectedPort
  )

  $text = $Value.Trim()
  if ($text -eq "Any" -or $text -eq "*") {
    return $true
  }

  $range = [regex]::Match($text, '^\s*(\d+)\s*-\s*(\d+)\s*$')
  if ($range.Success) {
    return $ExpectedPort -ge [int]$range.Groups[1].Value -and $ExpectedPort -le [int]$range.Groups[2].Value
  }

  $port = 0
  if ([int]::TryParse($text, [ref]$port)) {
    return $port -eq $ExpectedPort
  }

  return $true
}

function Test-GptRemoteRulePortApplies {
  param(
    $Value,
    [int]$ExpectedPort
  )

  $ports = @(ConvertTo-GptRemoteNormalizedValues -Value $Value)
  if ($ports.Count -eq 0) {
    return $true
  }

  foreach ($port in $ports) {
    if (Test-GptRemotePortRangeContains -Value $port -ExpectedPort $ExpectedPort) {
      return $true
    }
  }

  return $false
}

function Test-GptRemoteIpv4RangeContains {
  param(
    [string]$Value,
    [System.Net.IPAddress]$TargetAddress
  )

  $range = [regex]::Match($Value.Trim(), '^\s*([0-9.]+)\s*-\s*([0-9.]+)\s*$')
  if (-not $range.Success) {
    return $false
  }

  $start = $null
  $end = $null
  if (-not [System.Net.IPAddress]::TryParse($range.Groups[1].Value, [ref]$start)) {
    return $false
  }
  if (-not [System.Net.IPAddress]::TryParse($range.Groups[2].Value, [ref]$end)) {
    return $false
  }
  if ($start.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork -or
      $end.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) {
    return $false
  }

  $startNumber = [System.BitConverter]::ToUInt32($start.GetAddressBytes()[3..0], 0)
  $endNumber = [System.BitConverter]::ToUInt32($end.GetAddressBytes()[3..0], 0)
  $targetNumber = [System.BitConverter]::ToUInt32($TargetAddress.GetAddressBytes()[3..0], 0)
  return $targetNumber -ge $startNumber -and $targetNumber -le $endNumber
}

function Test-GptRemoteLocalAddressApplies {
  param(
    $Value,
    [string]$LanAddress
  )

  $targetAddress = $null
  if (-not [System.Net.IPAddress]::TryParse($LanAddress, [ref]$targetAddress)) {
    return $true
  }

  $addresses = @(ConvertTo-GptRemoteNormalizedValues -Value $Value)
  if ($addresses.Count -eq 0) {
    return $true
  }

  foreach ($addressText in $addresses) {
    if ($addressText -eq "Any" -or $addressText -eq "LocalSubnet" -or $addressText -eq "*") {
      return $true
    }

    if (Test-GptRemoteIpv4RangeContains -Value $addressText -TargetAddress $targetAddress) {
      return $true
    }

    $address = $null
    if ([System.Net.IPAddress]::TryParse($addressText, [ref]$address)) {
      if ($address.AddressFamily -eq $targetAddress.AddressFamily -and $address.Equals($targetAddress)) {
        return $true
      }
      continue
    }

    return $true
  }

  return $false
}

function Test-GptRemotePublicExposureRule {
  param(
    $Rule,
    [int]$ExpectedPort,
    [string]$LanAddress
  )

  if ([string]$Rule.enabled -ne "True" -or
      [string]$Rule.direction -ne "Inbound" -or
      [string]$Rule.action -ne "Allow") {
    return $false
  }

  $publicProfile = Test-GptRemoteProfileIncludesPublic -Value $Rule.profiles -NumericValue $Rule.profilesNumeric
  $edgeTraversalPolicy = ([string]$Rule.edgeTraversalPolicy).Trim()
  $overrideBlockRules = ([string]$Rule.overrideBlockRules).Trim()
  $looseSourceMapping = ([string]$Rule.looseSourceMapping).Trim()
  $edgeTraversalUnsafe = $edgeTraversalPolicy -ne "Block" -and $edgeTraversalPolicy -ne "0"
  $overrideBlockRulesUnsafe = $overrideBlockRules -ne "False" -and $overrideBlockRules -ne "0"
  $looseSourceMappingUnsafe = $looseSourceMapping -ne "False" -and $looseSourceMapping -ne "0"

  if (-not ($publicProfile -or $edgeTraversalUnsafe -or $overrideBlockRulesUnsafe -or $looseSourceMappingUnsafe)) {
    return $false
  }

  $protocols = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.protocol)
  $protocolCouldBeTcp = $protocols.Count -eq 0
  foreach ($protocol in $protocols) {
    $normalized = $protocol.ToUpperInvariant()
    if ($normalized -eq "TCP" -or $normalized -eq "6" -or $normalized -eq "ANY" -or $normalized -eq "256") {
      $protocolCouldBeTcp = $true
      break
    }
  }
  if (-not $protocolCouldBeTcp) {
    return $false
  }

  if (-not (Test-GptRemoteRulePortApplies -Value $Rule.localPorts -ExpectedPort $ExpectedPort)) {
    return $false
  }

  if (-not (Test-GptRemoteLocalAddressApplies -Value $Rule.localAddresses -LanAddress $LanAddress)) {
    return $false
  }

  return $true
}

function Test-GptRemoteFirewallRuleFacts {
  param(
    $Rule,
    [int]$ExpectedPort
  )

  $profiles = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.profiles)
  $profilesNumeric = [int]$Rule.profilesNumeric
  $localPorts = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.localPorts)
  $remotePorts = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.remotePorts)
  $localAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.localAddresses)
  $remoteAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.remoteAddresses)
  $programs = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.program)
  $services = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.service)
  $interfaceTypes = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.interfaceType)
  $interfaceAliases = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.interfaceAliases)
  $protocol = ([string]$Rule.protocol).Trim().ToUpperInvariant()
  $edgeTraversalPolicy = ([string]$Rule.edgeTraversalPolicy).Trim()
  $overrideBlockRules = ([string]$Rule.overrideBlockRules).Trim()
  $looseSourceMapping = ([string]$Rule.looseSourceMapping).Trim()
  $localOnlyMapping = ([string]$Rule.localOnlyMapping).Trim()

  $enabledOk = ([string]$Rule.enabled).Trim() -eq "True"
  $directionOk = ([string]$Rule.direction).Trim() -eq "Inbound"
  $actionOk = ([string]$Rule.action).Trim() -eq "Allow"
  $profilesOk = $profiles.Count -eq 1 -and $profiles[0] -eq "Private"
  $profileMaskOk = $profilesNumeric -eq 2
  $protocolOk = $protocol -eq "TCP" -or $protocol -eq "6"
  $portsOk = $localPorts.Count -eq 1 -and $localPorts[0] -eq [string]$ExpectedPort
  $remotePortsOk = $remotePorts.Count -eq 1 -and $remotePorts[0] -eq "Any"
  $localAddressesOk = $localAddresses.Count -eq 1 -and $localAddresses[0] -eq "Any"
  $remoteAddressesOk = $remoteAddresses.Count -eq 1 -and $remoteAddresses[0] -eq "Any"
  $programsOk = $programs.Count -eq 1 -and $programs[0] -eq "Any"
  $servicesOk = $services.Count -eq 1 -and $services[0] -eq "Any"
  $interfaceTypesOk = $interfaceTypes.Count -eq 1 -and $interfaceTypes[0] -eq "Any"
  $interfaceAliasesOk = $interfaceAliases.Count -eq 1 -and $interfaceAliases[0] -eq "Any"
  $edgeTraversalOk = $edgeTraversalPolicy -eq "Block" -or $edgeTraversalPolicy -eq "0"
  $overrideBlockRulesOk = $overrideBlockRules -eq "False" -or $overrideBlockRules -eq "0"
  $looseSourceMappingOk = $looseSourceMapping -eq "False" -or $looseSourceMapping -eq "0"
  $localOnlyMappingOk = $localOnlyMapping -eq "False" -or $localOnlyMapping -eq "0"

  $issues = New-Object System.Collections.Generic.List[string]
  if (-not $enabledOk) {
    $issues.Add("enabled=$($Rule.enabled)")
  }
  if (-not $directionOk) {
    $issues.Add("direction=$($Rule.direction)")
  }
  if (-not $actionOk) {
    $issues.Add("action=$($Rule.action)")
  }

  $profileText = if ($profiles.Count -gt 0) { $profiles -join "," } else { "<missing>" }
  $portText = if ($localPorts.Count -gt 0) { $localPorts -join "," } else { "<missing>" }
  $remotePortText = if ($remotePorts.Count -gt 0) { $remotePorts -join "," } else { "<missing>" }
  $localAddressText = if ($localAddresses.Count -gt 0) { $localAddresses -join "," } else { "<missing>" }
  $remoteAddressText = if ($remoteAddresses.Count -gt 0) { $remoteAddresses -join "," } else { "<missing>" }
  $programText = if ($programs.Count -gt 0) { $programs -join "," } else { "<missing>" }
  $serviceText = if ($services.Count -gt 0) { $services -join "," } else { "<missing>" }
  $interfaceTypeText = if ($interfaceTypes.Count -gt 0) { $interfaceTypes -join "," } else { "<missing>" }
  $interfaceAliasText = if ($interfaceAliases.Count -gt 0) { $interfaceAliases -join "," } else { "<missing>" }

  if (-not $profilesOk) {
    $issues.Add("profiles=$profileText")
  }
  if (-not $profileMaskOk) {
    $issues.Add("profilesNumeric=$profilesNumeric")
  }
  if (-not $protocolOk) {
    $issues.Add("protocol=$($Rule.protocol)")
  }
  if (-not $portsOk) {
    $issues.Add("localPorts=$portText")
  }
  if (-not $remotePortsOk) {
    $issues.Add("remotePorts=$remotePortText")
  }
  if (-not $localAddressesOk) {
    $issues.Add("localAddresses=$localAddressText")
  }
  if (-not $remoteAddressesOk) {
    $issues.Add("remoteAddresses=$remoteAddressText")
  }
  if (-not $programsOk) {
    $issues.Add("program=$programText")
  }
  if (-not $servicesOk) {
    $issues.Add("service=$serviceText")
  }
  if (-not $interfaceTypesOk) {
    $issues.Add("interfaceType=$interfaceTypeText")
  }
  if (-not $interfaceAliasesOk) {
    $issues.Add("interfaceAliases=$interfaceAliasText")
  }
  if (-not $edgeTraversalOk) {
    $issues.Add("edgeTraversalPolicy=$edgeTraversalPolicy")
  }
  if (-not $overrideBlockRulesOk) {
    $issues.Add("overrideBlockRules=$overrideBlockRules")
  }
  if (-not $looseSourceMappingOk) {
    $issues.Add("looseSourceMapping=$looseSourceMapping")
  }
  if (-not $localOnlyMappingOk) {
    $issues.Add("localOnlyMapping=$localOnlyMapping")
  }
  if ($Rule.error) {
    $issues.Add("filterError=$($Rule.error)")
  }

  return [pscustomobject]@{
    IsValid = $issues.Count -eq 0
    Detail = if ($issues.Count -eq 0) { "exact" } else { $issues -join "; " }
  }
}

function Get-GptRemoteConciseError {
  param($ErrorRecord)

  $message = [string]$ErrorRecord.Exception.Message
  $message = ($message -split "`r?`n")[0].Trim()
  if ($message.Length -gt 280) {
    return $message.Substring(0, 277) + "..."
  }

  return $message
}

function Get-GptRemoteFirewallRepairDecision {
  param(
    $Snapshot,
    [int]$ExpectedPort
  )

  if ($Snapshot.queryError) {
    return [pscustomobject]@{
      Action = "Error"
      Detail = "could not inspect firewall state: $($Snapshot.queryError)"
    }
  }

  $rules = @($Snapshot.rules)
  if ($rules.Count -eq 0) {
    return [pscustomobject]@{
      Action = "Repair"
      Detail = "$($Snapshot.ruleName) is missing"
    }
  }

  if ($rules.Count -gt 1) {
    return [pscustomobject]@{
      Action = "Repair"
      Detail = "$($Snapshot.ruleName) must be unique (found $($rules.Count))"
    }
  }

  $ruleCheck = Test-GptRemoteFirewallRuleFacts -Rule $rules[0] -ExpectedPort $ExpectedPort
  if (-not $ruleCheck.IsValid) {
    return [pscustomobject]@{
      Action = "Repair"
      Detail = $ruleCheck.Detail
    }
  }

  return [pscustomobject]@{
    Action = "Keep"
    Detail = "exact managed rule is valid"
  }
}

function Get-GptRemoteAdministratorState {
  $identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
  $principal = New-Object System.Security.Principal.WindowsPrincipal($identity)
  return $principal.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-GptRemoteTargetInterfaceFacts {
  param([string]$LanAddress)

  try {
    $address = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction Stop |
      Where-Object { $_.IPAddress -eq $LanAddress } |
      Select-Object -First 1
    if (-not $address) {
      return [pscustomobject]@{
        found = $false
        addressState = $null
        adapterStatus = $null
        interfaceAlias = $null
        interfaceIndex = $null
        networkCategory = $null
        error = $null
      }
    }

    $adapter = Get-NetAdapter -InterfaceIndex $address.InterfaceIndex -ErrorAction SilentlyContinue |
      Select-Object -First 1
    $profile = Get-NetConnectionProfile -InterfaceIndex $address.InterfaceIndex -ErrorAction SilentlyContinue |
      Select-Object -First 1

    return [pscustomobject]@{
      found = $true
      addressState = [string]$address.AddressState
      adapterStatus = if ($adapter) { [string]$adapter.Status } else { $null }
      interfaceAlias = [string]$address.InterfaceAlias
      interfaceIndex = [int]$address.InterfaceIndex
      networkCategory = if ($profile) { [string]$profile.NetworkCategory } else { $null }
      error = $null
    }
  } catch {
    $message = Get-GptRemoteConciseError -ErrorRecord $_
    return [pscustomobject]@{
      found = $false
      addressState = $null
      adapterStatus = $null
      interfaceAlias = $null
      interfaceIndex = $null
      networkCategory = $null
      error = $message
    }
  }
}

function Get-GptRemoteListenerSnapshot {
  param([int]$Port)

  try {
    $listeners = @(Get-NetTCPConnection -State Listen -ErrorAction Stop |
      Where-Object { $_.LocalPort -eq $Port } |
      ForEach-Object {
        [pscustomobject]@{
          localAddress = [string]$_.LocalAddress
          localPort = [int]$_.LocalPort
          state = [string]$_.State
        }
      })

    return [pscustomobject]@{
      listeners = @($listeners)
      error = $null
    }
  } catch {
    return [pscustomobject]@{
      listeners = @()
      error = Get-GptRemoteConciseError -ErrorRecord $_
    }
  }
}

function Get-GptRemoteHealthFacts {
  param(
    [string]$Url,
    [int]$TimeoutSeconds
  )

  $response = $null
  $stream = $null
  $reader = $null

  try {
    $request = [System.Net.WebRequest]::Create($Url)
    $request.Method = "GET"
    $request.Proxy = $null
    $request.AllowAutoRedirect = $false
    $request.Timeout = $TimeoutSeconds * 1000
    $request.ReadWriteTimeout = $TimeoutSeconds * 1000

    $response = $request.GetResponse()
    $statusCode = [int]$response.StatusCode
    $stream = $response.GetResponseStream()
    $reader = New-Object System.IO.StreamReader($stream)
    $content = $reader.ReadToEnd()

    try {
      $payload = $content | ConvertFrom-Json -ErrorAction Stop
    } catch {
      return [pscustomobject]@{
        reached = $true
        statusCode = $statusCode
        ok = $false
        service = $null
        error = "response was not a JSON health payload"
      }
    }

    return [pscustomobject]@{
      reached = $true
      statusCode = $statusCode
      ok = ([string]$payload.ok -eq "True")
      service = [string]$payload.service
      error = $null
    }
  } catch [System.Net.WebException] {
    $statusCode = $null
    if ($_.Exception.Response) {
      $statusCode = [int]$_.Exception.Response.StatusCode
    }

    return [pscustomobject]@{
      reached = $null -ne $_.Exception.Response
      statusCode = $statusCode
      ok = $false
      service = $null
      error = Get-GptRemoteConciseError -ErrorRecord $_
    }
  } catch {
    return [pscustomobject]@{
      reached = $false
      statusCode = $null
      ok = $false
      service = $null
      error = Get-GptRemoteConciseError -ErrorRecord $_
    }
  } finally {
    if ($reader) {
      $reader.Dispose()
    }
    if ($stream) {
      $stream.Dispose()
    }
    if ($response) {
      $response.Dispose()
    }
  }
}

function Get-GptRemoteFirewallSnapshot {
  param([int]$Port)

  $ruleName = Get-GptRemoteFirewallRuleName -Port $Port
  try {
    $activeRules = @(Get-NetFirewallRule -PolicyStore ActiveStore -ErrorAction Stop)
  } catch {
    $message = Get-GptRemoteConciseError -ErrorRecord $_
    return [pscustomobject]@{
      ruleName = $ruleName
      queryError = $message
      activePolicyError = $message
      rules = @()
      activeInboundAllowRules = @()
    }
  }

  $matchingRules = @($activeRules | Where-Object { $_.DisplayName -eq $ruleName })
  $rules = @($matchingRules | ForEach-Object {
    $rule = $_
    try {
      $portFilter = $rule | Get-NetFirewallPortFilter -ErrorAction Stop | Select-Object -First 1
      $addressFilter = $rule | Get-NetFirewallAddressFilter -ErrorAction Stop | Select-Object -First 1
      $applicationFilter = $rule | Get-NetFirewallApplicationFilter -ErrorAction Stop | Select-Object -First 1
      $serviceFilter = $rule | Get-NetFirewallServiceFilter -ErrorAction Stop | Select-Object -First 1
      $interfaceTypeFilter = $rule | Get-NetFirewallInterfaceTypeFilter -ErrorAction Stop | Select-Object -First 1
      $interfaceFilter = $rule | Get-NetFirewallInterfaceFilter -ErrorAction Stop | Select-Object -First 1
      $securityFilter = $rule | Get-NetFirewallSecurityFilter -ErrorAction Stop | Select-Object -First 1

      [pscustomobject]@{
        name = [string]$rule.Name
        displayName = [string]$rule.DisplayName
        enabled = [string]$rule.Enabled
        direction = [string]$rule.Direction
        action = [string]$rule.Action
        profiles = @(ConvertTo-GptRemoteNormalizedValues -Value ([string]$rule.Profile))
        profilesNumeric = [int]$rule.Profiles
        edgeTraversalPolicy = [string]$rule.EdgeTraversalPolicy
        overrideBlockRules = [string]$securityFilter.OverrideBlockRules
        looseSourceMapping = [string]$rule.LooseSourceMapping
        localOnlyMapping = [string]$rule.LocalOnlyMapping
        protocol = [string]$portFilter.Protocol
        localPorts = @(ConvertTo-GptRemoteNormalizedValues -Value $portFilter.LocalPort)
        remotePorts = @(ConvertTo-GptRemoteNormalizedValues -Value $portFilter.RemotePort)
        localAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $addressFilter.LocalAddress)
        remoteAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $addressFilter.RemoteAddress)
        program = [string]$applicationFilter.Program
        service = [string]$serviceFilter.Service
        interfaceType = [string]$interfaceTypeFilter.InterfaceType
        interfaceAliases = @(ConvertTo-GptRemoteNormalizedValues -Value $interfaceFilter.InterfaceAlias)
        policyStoreSource = [string]$rule.PolicyStoreSource
        policyStoreSourceType = [string]$rule.PolicyStoreSourceType
        error = $null
      }
    } catch {
      [pscustomobject]@{
        name = [string]$rule.Name
        displayName = [string]$rule.DisplayName
        enabled = [string]$rule.Enabled
        direction = [string]$rule.Direction
        action = [string]$rule.Action
        profiles = @(ConvertTo-GptRemoteNormalizedValues -Value ([string]$rule.Profile))
        profilesNumeric = [int]$rule.Profiles
        edgeTraversalPolicy = [string]$rule.EdgeTraversalPolicy
        overrideBlockRules = $null
        looseSourceMapping = [string]$rule.LooseSourceMapping
        localOnlyMapping = [string]$rule.LocalOnlyMapping
        protocol = $null
        localPorts = @()
        remotePorts = @()
        localAddresses = @()
        remoteAddresses = @()
        program = $null
        service = $null
        interfaceType = $null
        interfaceAliases = @()
        policyStoreSource = [string]$rule.PolicyStoreSource
        policyStoreSourceType = [string]$rule.PolicyStoreSourceType
        error = Get-GptRemoteConciseError -ErrorRecord $_
      }
    }
  })

  $activePolicyError = $null
  $activeInboundAllowRules = @()
  $activeAllowRules = @($activeRules | Where-Object {
    [string]$_.Enabled -eq "True" -and
    [string]$_.Direction -eq "Inbound" -and
    [string]$_.Action -eq "Allow"
  })

  if ($activeAllowRules.Count -gt 0) {
    try {
      $portFilters = @(Get-NetFirewallPortFilter -PolicyStore ActiveStore -ErrorAction Stop)
      $addressFilters = @(Get-NetFirewallAddressFilter -PolicyStore ActiveStore -ErrorAction Stop)
      $securityFilters = @(Get-NetFirewallSecurityFilter -PolicyStore ActiveStore -All -ErrorAction Stop)

      $portFilterByInstance = @{}
      foreach ($filter in $portFilters) {
        $instanceId = [string]$filter.InstanceID
        if ($instanceId) {
          $portFilterByInstance[$instanceId] = $filter
        }
      }

      $addressFilterByInstance = @{}
      foreach ($filter in $addressFilters) {
        $instanceId = [string]$filter.InstanceID
        if ($instanceId) {
          $addressFilterByInstance[$instanceId] = $filter
        }
      }

      $securityFilterByInstance = @{}
      foreach ($filter in $securityFilters) {
        $instanceId = [string]$filter.InstanceID
        if ($instanceId) {
          $securityFilterByInstance[$instanceId] = $filter
        }
      }

      $activeInboundAllowRules = @($activeAllowRules | ForEach-Object {
        $rule = $_
        $instanceId = [string]$rule.InstanceID
        $portFilter = $portFilterByInstance[$instanceId]
        $addressFilter = $addressFilterByInstance[$instanceId]
        $securityFilter = $securityFilterByInstance[$instanceId]
        [pscustomobject]@{
          name = [string]$rule.Name
          displayName = [string]$rule.DisplayName
          enabled = [string]$rule.Enabled
          direction = [string]$rule.Direction
          action = [string]$rule.Action
          profiles = @(ConvertTo-GptRemoteNormalizedValues -Value ([string]$rule.Profile))
          profilesNumeric = [int]$rule.Profiles
          edgeTraversalPolicy = [string]$rule.EdgeTraversalPolicy
          overrideBlockRules = if ($securityFilter) { [string]$securityFilter.OverrideBlockRules } else { $null }
          looseSourceMapping = [string]$rule.LooseSourceMapping
          protocol = if ($portFilter) { [string]$portFilter.Protocol } else { $null }
          localPorts = if ($portFilter) { @(ConvertTo-GptRemoteNormalizedValues -Value $portFilter.LocalPort) } else { @() }
          localAddresses = if ($addressFilter) { @(ConvertTo-GptRemoteNormalizedValues -Value $addressFilter.LocalAddress) } else { @() }
          policyStoreSource = [string]$rule.PolicyStoreSource
          policyStoreSourceType = [string]$rule.PolicyStoreSourceType
          error = if ($portFilter -and $addressFilter -and $securityFilter) { $null } else { "active-store filter metadata is missing" }
        }
      })
    } catch {
      $activePolicyError = Get-GptRemoteConciseError -ErrorRecord $_
    }
  }

  return [pscustomobject]@{
    ruleName = $ruleName
    queryError = $null
    activePolicyError = $activePolicyError
    rules = @($rules)
    activeInboundAllowRules = @($activeInboundAllowRules)
  }
}
function Get-GptRemoteLanReadinessFacts {
  param(
    [string]$LanAddress,
    [int]$Port,
    [int]$TimeoutSeconds
  )

  $listenerSnapshot = Get-GptRemoteListenerSnapshot -Port $Port
  $localHealth = Get-GptRemoteHealthFacts -Url "http://127.0.0.1:$Port/api/health" -TimeoutSeconds $TimeoutSeconds
  $lanHealth = Get-GptRemoteHealthFacts -Url "http://${LanAddress}:$Port/api/health" -TimeoutSeconds $TimeoutSeconds

  return [pscustomobject]@{
    administrator = Get-GptRemoteAdministratorState
    targetInterface = Get-GptRemoteTargetInterfaceFacts -LanAddress $LanAddress
    listeners = @($listenerSnapshot.listeners)
    listenersError = $listenerSnapshot.error
    health = [pscustomobject]@{
      local = $localHealth
      lan = $lanHealth
    }
    firewall = Get-GptRemoteFirewallSnapshot -Port $Port
  }
}

Export-ModuleMember -Function @(
  "Get-GptRemoteFirewallRepairDecision",
  "Get-GptRemoteFirewallRuleName",
  "Get-GptRemoteFirewallSnapshot",
  "Get-GptRemoteLanReadinessFacts",
  "Test-GptRemoteFirewallRuleFacts",
  "Test-GptRemoteGatewayHealthFacts",
  "Test-GptRemotePublicExposureRule",
  "Test-GptRemoteRfc1918IPv4"
)
