$profiles = @(Read-Part 'profiles' { Get-NetConnectionProfile })
$configs = @(Read-Part 'dhcp' { Get-CimInstance Win32_NetworkAdapterConfiguration -Filter 'IPEnabled=TRUE' })
$adapters = @(Read-Part 'adapters' {
    $addresses = @(Get-NetIPAddress)
    $routes = @(Get-NetRoute | Where-Object { $_.DestinationPrefix -in '0.0.0.0/0', '::/0' })
    $servers = @(Get-DnsClientServerAddress)
    $interfaces = @(Get-NetIPInterface -AddressFamily IPv4)
    Get-NetAdapter | Sort-Object Name | ForEach-Object {
        $nic = $_
        $index = $nic.ifIndex
        $profile = $profiles | Where-Object { $_ -and $_.InterfaceIndex -eq $index } | Select-Object -First 1
        $config = $configs | Where-Object { $_ -and $_.InterfaceIndex -eq $index } | Select-Object -First 1
        $ip = $interfaces | Where-Object { $_.InterfaceIndex -eq $index } | Select-Object -First 1
        $admin = Get-Raw $nic 'InterfaceAdminStatus'
        $media = Get-Raw $nic 'MediaConnectState'
        $state = if ($admin -eq 2) { 'disabled' } elseif ($media -eq 1) { 'connected' } elseif ($media -eq 2) { 'disconnected' } else { 'unknown' }
        $speed = Get-Raw $nic 'TransmitLinkSpeed'
        [pscustomobject]@{
            name = Get-Text $nic.Name
            description = Get-Text $nic.InterfaceDescription
            state = $state
            virtual = -not [bool](Get-Raw $nic 'HardwareInterface')
            wireless = ((Get-Raw $nic 'NdisPhysicalMedium') -in 1, 9)
            link_mbps = $(if ($state -eq 'connected' -and $speed -gt 0 -and $speed -lt 1e13) { [math]::Round($speed / 1e6, 1) } else { $null })
            mac_address = Get-Text $nic.MacAddress
            ipv4_addresses = @($addresses | Where-Object { $_.InterfaceIndex -eq $index -and (Get-Raw $_ 'AddressFamily') -eq 2 } | ForEach-Object { "$($_.IPAddress)/$($_.PrefixLength)" })
            ipv6_addresses = @($addresses | Where-Object { $_.InterfaceIndex -eq $index -and (Get-Raw $_ 'AddressFamily') -eq 23 } | ForEach-Object { "$($_.IPAddress)/$($_.PrefixLength)" })
            gateway_addresses = @($routes | Where-Object { $_.InterfaceIndex -eq $index } | ForEach-Object { [string]$_.NextHop } | Select-Object -Unique)
            dns_addresses = @($servers | Where-Object { $_.InterfaceIndex -eq $index } | ForEach-Object { $_.ServerAddresses } | Select-Object -Unique)
            dhcp_enabled = $(if ($ip) { (Get-Raw $ip 'Dhcp') -eq 1 } else { $null })
            dhcp_server_address = $(if ($config) { Get-Text $config.DHCPServer } else { $null })
            dhcp_lease_expires_at = $(if ($config) { Format-Iso $config.DHCPLeaseExpires } else { $null })
            profile_name = $(if ($profile) { Get-Text $profile.Name } else { $null })
            profile_category = $(if ($profile) { Get-Mapped (Get-Raw $profile 'NetworkCategory') @{ 0 = 'public'; 1 = 'private'; 2 = 'domain' } } else { $null })
        }
    }
})
$internet = Read-Part 'internet_access' {
    $v4 = @($profiles | Where-Object { $_ } | ForEach-Object { Get-Raw $_ 'IPv4Connectivity' })
    $v6 = @($profiles | Where-Object { $_ } | ForEach-Object { Get-Raw $_ 'IPv6Connectivity' })
    ($v4 -contains 4) -or ($v6 -contains 4)
}
$wifi = Read-Part 'wifi' {
    if (-not ($adapters | Where-Object { $_ -and $_.wireless -and $_.state -eq 'connected' })) { return }
    # Libellés localisés : seuls les motifs communs à toutes les langues sont lus.
    $lines = @(& "$env:SystemRoot\System32\netsh.exe" wlan show interfaces)
    if ($LASTEXITCODE -ne 0) { throw (New-Object UnauthorizedAccessException 'netsh wlan') }
    $ssid = $null; $signal = $null; $radio = $null
    foreach ($line in $lines) {
        if (-not $ssid -and $line -match '^\s*SSID\s*:\s*(.+?)\s*$') { $ssid = $Matches[1] }
        elseif (-not $signal -and $line -match ':\s*(\d{1,3})\s?%') { $signal = [int]$Matches[1] }
        elseif (-not $radio -and $line -match ':\s*(802\.11\w+)') { $radio = $Matches[1] }
    }
    [pscustomobject]@{ ssid = $ssid; signal_percent = $signal; radio = $radio }
}
$known = @(Read-Part 'known_networks' {
    $root = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\Profiles'
    if (Test-Path $root) {
        Get-ChildItem $root | ForEach-Object {
            [pscustomobject]@{
                profile_name = Get-Text $_.GetValue('ProfileName')
                wireless = ([int]$_.GetValue('NameType', 0) -eq 71)
                profile_category = Get-Mapped $_.GetValue('Category') @{ 0 = 'public'; 1 = 'private'; 2 = 'domain' }
            }
        }
    }
})
$proxy = Read-Part 'proxy' {
    $path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    [pscustomobject]@{
        enabled = [bool](Get-RegValue $path 'ProxyEnable')
        # Les identifiants éventuels d'une URL de proxy ne sont jamais conservés.
        proxy_address = Get-Text (([string](Get-RegValue $path 'ProxyServer')) -replace '[^/;=]*@', '')
        automatic_configuration = [bool](Get-RegValue $path 'AutoConfigURL')
    }
}
Write-Section ([pscustomobject]@{
    adapters = $adapters
    internet_access = $internet
    wifi = $wifi
    proxy = $proxy
    known_networks = $known
})
