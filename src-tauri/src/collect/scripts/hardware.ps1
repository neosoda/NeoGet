# Les fabricants laissent souvent un texte de remplissage dans le firmware.
function Get-FirmwareText {
    param($Value)
    $text = Get-Text $Value
    if ($text -match '^(none|not specified|unknown|default string|system serial number|to be filled by o\.?e\.?m\.?|0+)$') { $null } else { $text }
}
$hypervisor = Read-Part 'hypervisor' { [bool](Get-CimInstance Win32_ComputerSystem).HypervisorPresent }
$processors = @(Read-Part 'processors' {
    Get-CimInstance Win32_Processor | ForEach-Object {
        [pscustomobject]@{
            name = Get-Text $_.Name
            cores = $_.NumberOfCores
            threads = $_.NumberOfLogicalProcessors
            max_clock_mhz = $_.MaxClockSpeed
            socket = Get-FirmwareText $_.SocketDesignation
            l2_cache_bytes = [int64]$_.L2CacheSize * 1024
            l3_cache_bytes = [int64]$_.L3CacheSize * 1024
            # Sous hyperviseur, Windows ne lit plus l'indicateur du firmware.
            virtualization_enabled = $(if ($hypervisor) { $true } else { $_.VirtualizationFirmwareEnabled })
        }
    }
})
$modules = @(Read-Part 'memory_modules' {
    $types = @{ 20 = 'DDR'; 21 = 'DDR2'; 24 = 'DDR3'; 26 = 'DDR4'; 27 = 'LPDDR'; 28 = 'LPDDR2'; 29 = 'LPDDR3'; 30 = 'LPDDR4'; 34 = 'DDR5'; 35 = 'LPDDR5' }
    Get-CimInstance Win32_PhysicalMemory | ForEach-Object {
        [pscustomobject]@{
            slot = Get-FirmwareText $_.DeviceLocator
            capacity_bytes = [int64]$_.Capacity
            memory_type = Get-Mapped $_.SMBIOSMemoryType $types
            speed_mts = $(if ($_.Speed -gt 0) { $_.Speed } else { $null })
            configured_mts = $(if ($_.ConfiguredClockSpeed -gt 0) { $_.ConfiguredClockSpeed } else { $null })
            manufacturer = Get-FirmwareText $_.Manufacturer
            part_number = Get-FirmwareText $_.PartNumber
            serial_number = Get-FirmwareText $_.SerialNumber
        }
    }
})
$slots = Read-Part 'memory_slots' { (Get-CimInstance Win32_PhysicalMemoryArray | Measure-Object MemoryDevices -Sum).Sum }
$board = Read-Part 'board' {
    $item = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
    [pscustomobject]@{
        manufacturer = Get-FirmwareText $item.Manufacturer
        product = Get-FirmwareText $item.Product
        version = Get-FirmwareText $item.Version
        serial_number = Get-FirmwareText $item.SerialNumber
    }
}
$bios = Read-Part 'bios' {
    $item = Get-CimInstance Win32_BIOS | Select-Object -First 1
    [pscustomobject]@{
        manufacturer = Get-FirmwareText $item.Manufacturer
        version = Get-FirmwareText $item.SMBIOSBIOSVersion
        released_at = Format-Iso $item.ReleaseDate
        serial_number = Get-FirmwareText $item.SerialNumber
    }
}
$graphics = @(Read-Part 'graphics' {
    # Win32_VideoController plafonne la mémoire à 4 Go : le pilote publie la
    # valeur 64 bits exacte dans le registre.
    $memory = @{}
    $class = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    foreach ($key in @(Get-ChildItem $class -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' })) {
        $size = $key.GetValue('HardwareInformation.qwMemorySize', $null)
        $label = $key.GetValue('DriverDesc', $null)
        if ($size -and $label) { $memory[[string]$label] = [int64]$size }
    }
    Get-CimInstance Win32_VideoController | ForEach-Object {
        $vram = $memory[[string]$_.Name]
        if (-not $vram -and $_.AdapterRAM -gt 0 -and $_.AdapterRAM -lt 4GB - 2MB) { $vram = [int64]$_.AdapterRAM }
        [pscustomobject]@{
            name = Get-Text $_.Name
            vram_bytes = $vram
            driver_version = Get-Text $_.DriverVersion
            driver_date = Format-Iso $_.DriverDate
            resolution = $(if ($_.CurrentHorizontalResolution) { "$($_.CurrentHorizontalResolution) x $($_.CurrentVerticalResolution)" } else { $null })
            refresh_hz = $_.CurrentRefreshRate
        }
    }
})
$batteries = @(Read-Part 'batteries' {
    $present = @(Get-CimInstance Win32_Battery)
    if ($present.Count -gt 0) {
        $details = @()
        $file = Join-Path ([IO.Path]::GetTempPath()) ("neoget-battery-{0}.xml" -f [guid]::NewGuid().ToString('N'))
        try {
            & "$env:SystemRoot\System32\powercfg.exe" /batteryreport /xml /output $file /duration 1 | Out-Null
            if (Test-Path -LiteralPath $file) {
                $xml = [xml](Get-Content -LiteralPath $file -Raw)
                $details = @($xml.BatteryReport.Batteries.Battery)
            }
        } finally {
            if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force }
        }
        for ($i = 0; $i -lt $present.Count; $i++) {
            $b = $present[$i]
            $d = if ($i -lt $details.Count) { $details[$i] } else { $null }
            $design = if ($d -and $d.DesignCapacity) { [int64]$d.DesignCapacity } else { $null }
            $full = if ($d -and $d.FullChargeCapacity) { [int64]$d.FullChargeCapacity } else { $null }
            [pscustomobject]@{
                name = Get-Text $b.Name
                charge_percent = $b.EstimatedChargeRemaining
                power_state = Get-Mapped $b.BatteryStatus @{ 1 = 'discharging'; 2 = 'on_ac'; 3 = 'full'; 4 = 'low'; 5 = 'critical'; 6 = 'charging'; 7 = 'charging'; 8 = 'charging'; 9 = 'charging'; 11 = 'charging' }
                design_capacity_mwh = $design
                full_capacity_mwh = $full
                wear_percent = $(if ($design -gt 0 -and $full -gt 0) { [math]::Max(0, [math]::Round((1 - $full / $design) * 100, 1)) } else { $null })
                cycle_count = $(if ($d -and [int64]$d.CycleCount -gt 0) { [int64]$d.CycleCount } else { $null })
            }
        }
    }
})
$temperatures = @(Read-Part 'thermal_zones' {
    Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature | ForEach-Object {
        $celsius = [math]::Round($_.CurrentTemperature / 10 - 273.15, 1)
        # Une valeur hors plage physique vient d'un capteur non branché.
        if ($celsius -gt 5 -and $celsius -lt 120) {
            [pscustomobject]@{ zone = Get-Text $_.InstanceName; temperature_celsius = $celsius }
        }
    }
})
Write-Section ([pscustomobject]@{
    processors = $processors
    memory_modules = $modules
    memory_slots = $slots
    board = $board
    bios = $bios
    graphics = $graphics
    batteries = $batteries
    thermal_zones = $temperatures
})
