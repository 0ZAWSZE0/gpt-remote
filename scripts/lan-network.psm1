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

function Get-GptRemoteLanNetworkFacts {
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
  }
}

Export-ModuleMember -Function @(
  "Get-GptRemoteAdministratorState",
  "Get-GptRemoteHealthFacts",
  "Get-GptRemoteLanNetworkFacts",
  "Get-GptRemoteListenerSnapshot",
  "Get-GptRemoteTargetInterfaceFacts",
  "Test-GptRemoteGatewayHealthFacts",
  "Test-GptRemoteRfc1918IPv4"
)
