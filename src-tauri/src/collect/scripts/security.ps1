$defender = Read-Part 'defender' {
    $s = Get-MpComputerStatus
    [pscustomobject]@{
        running_mode = Get-Text $s.AMRunningMode
        antivirus_enabled = [bool]$s.AntivirusEnabled
        realtime_enabled = [bool]$s.RealTimeProtectionEnabled
        tamper_protection = $s.IsTamperProtected
        signature_version = Get-Text $s.AntivirusSignatureVersion
        signature_updated_at = Format-Iso $s.AntivirusSignatureLastUpdated
        signature_age_days = $(if ($s.AntivirusSignatureAge -lt 65535) { [int]$s.AntivirusSignatureAge } else { $null })
        last_quick_scan_at = Format-Iso $s.QuickScanEndTime
        last_full_scan_at = Format-Iso $s.FullScanEndTime
    }
}
$products = @(Read-Part 'antivirus_products' {
    Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object {
        $state = [int64]$_.productState
        [pscustomobject]@{
            name = Get-Text $_.displayName
            enabled = (($state -band 0x1000) -ne 0)
            up_to_date = (($state -band 0x10) -eq 0)
        }
    }
})
$firewall = @(Read-Part 'firewall' {
    Get-NetFirewallProfile -PolicyStore ActiveStore | ForEach-Object {
        [pscustomobject]@{
            profile_category = ([string]$_.Name).ToLowerInvariant()
            enabled = ([int](Get-Raw $_ 'Enabled') -eq 1)
            inbound_action = Get-Mapped (Get-Raw $_ 'DefaultInboundAction') @{ 0 = 'default'; 2 = 'allow'; 4 = 'block' }
            outbound_action = Get-Mapped (Get-Raw $_ 'DefaultOutboundAction') @{ 0 = 'default'; 2 = 'allow'; 4 = 'block' }
        }
    }
})
$firmware = Get-RegValue 'HKLM:\SYSTEM\CurrentControlSet\Control' 'PEFirmwareType'
$secureBoot = Read-Part 'secure_boot' {
    $value = Get-RegValue 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' 'UEFISecureBootEnabled'
    if ($value -eq 1) { 'enabled' } elseif ($value -eq 0) { 'disabled' } elseif ($firmware -eq 1) { 'not_applicable' } else { 'unknown' }
}
$tpmPresent = Read-Part 'tpm_present' {
    @(Get-CimInstance Win32_PnPEntity -Filter "PNPClass='SecurityDevices'" | Where-Object { @($_.HardwareID) -match 'MSFT0101|PNP0C31|TPM' }).Count -gt 0
}
$tpm = Read-Part 'tpm' {
    $item = Get-CimInstance -Namespace root/cimv2/Security/MicrosoftTpm -ClassName Win32_Tpm
    if ($item) {
        [pscustomobject]@{
            enabled = [bool]$item.IsEnabled_InitialValue
            activated = [bool]$item.IsActivated_InitialValue
            spec_version = Get-Text (([string]$item.SpecVersion -split ',')[0])
            manufacturer = Get-Text $item.ManufacturerIdTxt
        }
    }
}
# L'état est lu par l'interpréteur de commandes : aucun droit administrateur
# requis et aucun protecteur ni clé de récupération n'est jamais consulté.
$bitlocker = @(Read-Part 'bitlocker' {
    $shell = New-Object -ComObject Shell.Application
    Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object {
        $folder = $shell.NameSpace([string]$_.DeviceID)
        $value = if ($folder) { $folder.Self.ExtendedProperty('System.Volume.BitLockerProtection') } else { $null }
        [pscustomobject]@{
            drive_letter = [string]$_.DeviceID
            system = ([string]$_.DeviceID -eq $env:SystemDrive)
            protection = Get-Mapped $value @{ 0 = 'not_applicable'; 1 = 'enabled'; 2 = 'disabled'; 3 = 'encrypting'; 4 = 'decrypting'; 5 = 'suspended'; 6 = 'enabled'; 8 = 'awaiting_activation' }
        }
    }
})
$uac = Read-Part 'uac' {
    $path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
    $prompt = Get-RegValue $path 'ConsentPromptBehaviorAdmin'
    [pscustomobject]@{
        enabled = ((Get-RegValue $path 'EnableLUA') -eq 1)
        admin_prompt = Get-Mapped $prompt @{ 0 = 'never'; 1 = 'credentials_secure'; 2 = 'consent_secure'; 3 = 'credentials'; 4 = 'consent'; 5 = 'default' }
        secure_desktop = ((Get-RegValue $path 'PromptOnSecureDesktop') -eq 1)
    }
}
$accounts = @(Read-Part 'accounts' {
    Get-LocalUser | ForEach-Object {
        $rid = ([string]$_.SID -split '-')[-1]
        [pscustomobject]@{
            account_name = [string]$_.Name
            enabled = [bool]$_.Enabled
            built_in = switch ($rid) { '500' { 'administrator' } '501' { 'guest' } '503' { 'default' } '504' { 'wdag' } default { $null } }
            password_required = [bool]$_.PasswordRequired
            password_changed_at = Format-Iso $_.PasswordLastSet
            last_logon_at = Format-Iso $_.LastLogon
        }
    }
})
$admins = @(Read-Part 'administrators' {
    # Le groupe est désigné par son SID : son nom change selon la langue.
    $group = (New-Object Security.Principal.SecurityIdentifier 'S-1-5-32-544').Translate([Security.Principal.NTAccount]).Value.Split('\')[-1]
    $adsi = [ADSI]"WinNT://$env:COMPUTERNAME/$group,group"
    foreach ($member in @($adsi.Invoke('Members'))) {
        $entry = [ADSI]$member
        $path = ([string]$entry.Path) -replace '^WinNT://', ''
        [pscustomobject]@{
            account_name = $path -replace '/', '\'
            kind = $(if ([string]$entry.SchemaClassName -eq 'Group') { 'group' } else { 'user' })
        }
    }
})
$groups = @(Read-Part 'groups' {
    Get-LocalGroup | ForEach-Object { [pscustomobject]@{ group_name = [string]$_.Name; description = Get-Text $_.Description } }
})
$policies = @(Read-Part 'group_policies' {
    foreach ($scope in @(@('computer', 'HKLM:'), @('user', 'HKCU:'))) {
        $root = "$($scope[1])\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\History"
        if (Test-Path $root) {
            Get-ChildItem $root -Recurse | Where-Object { $_.GetValue('DisplayName') } | ForEach-Object {
                [pscustomobject]@{ scope = $scope[0]; policy_name = [string]$_.GetValue('DisplayName') }
            } | Sort-Object policy_name -Unique
        }
    }
})
$remote = Read-Part 'remote_desktop' {
    $base = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server'
    $deny = Get-RegValue 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services' 'fDenyTSConnections'
    if ($null -eq $deny) { $deny = Get-RegValue $base 'fDenyTSConnections' }
    [pscustomobject]@{
        enabled = ($deny -eq 0)
        network_authentication = ((Get-RegValue "$base\WinStations\RDP-Tcp" 'UserAuthentication') -eq 1)
    }
}
$smb1 = Read-Part 'smb1_server' { [bool](Get-SmbServerConfiguration).EnableSMB1Protocol }
Write-Section ([pscustomobject]@{
    defender = $defender
    antivirus_products = $products
    firewall = $firewall
    secure_boot = $secureBoot
    tpm_present = $tpmPresent
    tpm = $tpm
    bitlocker = $bitlocker
    uac = $uac
    remote_desktop = $remote
    smb1_server = $smb1
    accounts = $accounts
    administrators = $admins
    groups = $groups
    group_policies = $policies
})
