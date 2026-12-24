$problems = @(Read-Part 'problem_devices' {
    Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode <> 0' | ForEach-Object {
        [pscustomobject]@{
            name = $(if ($_.Name) { Get-Text $_.Name } else { Get-Text $_.DeviceID })
            device_class = Get-Text $_.PNPClass
            error_code = [int]$_.ConfigManagerErrorCode
            hardware_id = Get-Text (@($_.HardwareID) | Select-Object -First 1)
        }
    }
})
$drivers = @(Read-Part 'drivers' {
    Get-CimInstance Win32_PnPSignedDriver -Property DeviceName, DeviceClass, DriverVersion, DriverDate, DriverProviderName, IsSigned, InfName |
        Where-Object { $_.DeviceName -and $_.DriverVersion } |
        Sort-Object DeviceClass, DeviceName |
        ForEach-Object {
            [pscustomobject]@{
                name = Get-Text $_.DeviceName
                device_class = Get-Text $_.DeviceClass
                provider = Get-Text $_.DriverProviderName
                driver_version = Get-Text $_.DriverVersion
                driver_date = Format-Iso $_.DriverDate
                signed = [bool]$_.IsSigned
                inf_name = Get-Text $_.InfName
            }
        }
})
Write-Section ([pscustomobject]@{ problem_devices = $problems; drivers = $drivers })
