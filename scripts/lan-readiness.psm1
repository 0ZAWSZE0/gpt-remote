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

function Test-GptRemoteFirewallRuleFacts {
  param(
    $Rule,
    [int]$ExpectedPort
  )

  $profiles = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.profiles)
  $localPorts = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.localPorts)
  $remotePorts = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.remotePorts)
  $localAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.localAddresses)
  $remoteAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.remoteAddresses)
  $programs = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.program)
  $services = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.service)
  $interfaceTypes = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.interfaceType)
  $interfaceAliases = @(ConvertTo-GptRemoteNormalizedValues -Value $Rule.interfaceAliases)
  $protocol = ([string]$Rule.protocol).Trim().ToUpperInvariant()

  $enabledOk = ([string]$Rule.enabled).Trim() -eq "True"
  $directionOk = ([string]$Rule.direction).Trim() -eq "Inbound"
  $actionOk = ([string]$Rule.action).Trim() -eq "Allow"
  $profilesOk = $profiles.Count -eq 1 -and $profiles[0] -eq "Private"
  $protocolOk = $protocol -eq "TCP" -or $protocol -eq "6"
  $portsOk = $localPorts.Count -eq 1 -and $localPorts[0] -eq [string]$ExpectedPort
  $remotePortsOk = $remotePorts.Count -eq 1 -and $remotePorts[0] -eq "Any"
  $localAddressesOk = $localAddresses.Count -eq 1 -and $localAddresses[0] -eq "Any"
  $remoteAddressesOk = $remoteAddresses.Count -eq 1 -and $remoteAddresses[0] -eq "Any"
  $programsOk = $programs.Count -eq 1 -and $programs[0] -eq "Any"
  $servicesOk = $services.Count -eq 1 -and $services[0] -eq "Any"
  $interfaceTypesOk = $interfaceTypes.Count -eq 1 -and $interfaceTypes[0] -eq "Any"
  $interfaceAliasesOk = $interfaceAliases.Count -eq 1 -and $interfaceAliases[0] -eq "Any"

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
    $matchingRules = @(Get-NetFirewallRule -ErrorAction Stop |
      Where-Object { $_.DisplayName -eq $ruleName })
  } catch {
    $message = Get-GptRemoteConciseError -ErrorRecord $_
    return [pscustomobject]@{
      ruleName = $ruleName
      queryError = $message
      rules = @()
    }
  }

  $rules = @($matchingRules | ForEach-Object {
    $rule = $_
    try {
      $portFilter = $rule | Get-NetFirewallPortFilter -ErrorAction Stop | Select-Object -First 1
      $addressFilter = $rule | Get-NetFirewallAddressFilter -ErrorAction Stop | Select-Object -First 1
      $applicationFilter = $rule | Get-NetFirewallApplicationFilter -ErrorAction Stop | Select-Object -First 1
      $serviceFilter = $rule | Get-NetFirewallServiceFilter -ErrorAction Stop | Select-Object -First 1
      $interfaceTypeFilter = $rule | Get-NetFirewallInterfaceTypeFilter -ErrorAction Stop | Select-Object -First 1
      $interfaceFilter = $rule | Get-NetFirewallInterfaceFilter -ErrorAction Stop | Select-Object -First 1

      [pscustomobject]@{
        displayName = [string]$rule.DisplayName
        enabled = [string]$rule.Enabled
        direction = [string]$rule.Direction
        action = [string]$rule.Action
        profiles = @(ConvertTo-GptRemoteNormalizedValues -Value ([string]$rule.Profile))
        protocol = [string]$portFilter.Protocol
        localPorts = @(ConvertTo-GptRemoteNormalizedValues -Value $portFilter.LocalPort)
        remotePorts = @(ConvertTo-GptRemoteNormalizedValues -Value $portFilter.RemotePort)
        localAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $addressFilter.LocalAddress)
        remoteAddresses = @(ConvertTo-GptRemoteNormalizedValues -Value $addressFilter.RemoteAddress)
        program = [string]$applicationFilter.Program
        service = [string]$serviceFilter.Service
        interfaceType = [string]$interfaceTypeFilter.InterfaceType
        interfaceAliases = @(ConvertTo-GptRemoteNormalizedValues -Value $interfaceFilter.InterfaceAlias)
        error = $null
      }
    } catch {
      [pscustomobject]@{
        displayName = [string]$rule.DisplayName
        enabled = [string]$rule.Enabled
        direction = [string]$rule.Direction
        action = [string]$rule.Action
        profiles = @(ConvertTo-GptRemoteNormalizedValues -Value ([string]$rule.Profile))
        protocol = $null
        localPorts = @()
        remotePorts = @()
        localAddresses = @()
        remoteAddresses = @()
        program = $null
        service = $null
        interfaceType = $null
        interfaceAliases = @()
        error = Get-GptRemoteConciseError -ErrorRecord $_
      }
    }
  })

  return [pscustomobject]@{
    ruleName = $ruleName
    queryError = $null
    rules = @($rules)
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
  "Get-GptRemoteFirewallRuleName",
  "Get-GptRemoteFirewallSnapshot",
  "Get-GptRemoteLanReadinessFacts",
  "Test-GptRemoteFirewallRuleFacts",
  "Test-GptRemoteGatewayHealthFacts",
  "Test-GptRemoteRfc1918IPv4"
)
