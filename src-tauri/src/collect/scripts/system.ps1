$os = Read-Part 'os' { Get-CimInstance Win32_OperatingSystem }
$cs = Read-Part 'computer' { Get-CimInstance Win32_ComputerSystem }
$cv = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$firmware = Read-Part 'firmware_type' {
    $type = Get-RegValue 'HKLM:\SYSTEM\CurrentControlSet\Control' 'PEFirmwareType'
    # Cette clé n'existe que sur un poste démarré en UEFI.
    if (-not $type -and (Test-Path 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State')) { $type = 2 }
    $type
}
$entra = Read-Part 'entra_joined' {
    $join = 'HKLM:\SYSTEM\CurrentControlSet\Control\CloudDomainJoin\JoinInfo'
    (Test-Path $join) -and @(Get-ChildItem $join).Count -gt 0
}
$winget = $null
if (Get-Command winget -ErrorAction SilentlyContinue) {
    $winget = Read-Part 'winget_version' { ([string](& winget --version)).Trim().TrimStart('v') }
}
$sku = Read-Part 'product_type' { [int](Get-Raw $os 'ProductType') }
$osData = $null
if ($os) {
    $ubr = Get-RegValue $cv 'UBR'
    $osData = [pscustomobject]@{
        caption = Get-Text $os.Caption
        edition = Get-Text (Get-RegValue $cv 'EditionID')
        display_version = Get-Text (Get-RegValue $cv 'DisplayVersion')
        build = [int]$os.BuildNumber
        build_revision = $ubr
        version = Get-Text $os.Version
        product_type = $(if ($sku -eq 1) { 'client' } elseif ($sku) { 'server' } else { 'unknown' })
        architecture = Get-Text $env:PROCESSOR_ARCHITECTURE
        language = Get-Text ([Globalization.CultureInfo]::InstalledUICulture.Name)
        installed_at = Format-Iso $os.InstallDate
        last_boot_at = Format-Iso $os.LastBootUpTime
        uptime_secs = [int64]((Get-Date) - $os.LastBootUpTime).TotalSeconds
    }
}
$computer = $null
if ($cs) {
    $computer = [pscustomobject]@{
        host_name = Get-Text $cs.Name
        user_name = Get-Text $env:USERNAME
        manufacturer = Get-Text $cs.Manufacturer
        model = Get-Text $cs.Model
        domain = Get-Text $cs.Domain
        domain_joined = [bool]$cs.PartOfDomain
        entra_joined = $entra
        hypervisor_present = [bool]$cs.HypervisorPresent
    }
}
$memory = $null
if ($os) {
    $memory = [pscustomobject]@{
        total_bytes = [int64]$os.TotalVisibleMemorySize * 1024
        free_bytes = [int64]$os.FreePhysicalMemory * 1024
    }
}
$reboot = Read-Part 'pending_reboot' {
    (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or
    (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
}
Write-Section ([pscustomobject]@{
    os = $osData
    computer = $computer
    memory = $memory
    firmware_type = Get-Mapped $firmware @{ 1 = 'bios'; 2 = 'uefi' }
    pending_reboot = $reboot
    developer_mode = [bool](Get-RegValue 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' 'AllowDevelopmentWithoutDevLicense')
    winget_version = $winget
})
