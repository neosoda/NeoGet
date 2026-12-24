$healthMap = @{ 0 = 'healthy'; 1 = 'warning'; 2 = 'unhealthy' }
$predictions = @{}
$predicted = @(Read-Part 'failure_prediction' {
    Get-CimInstance -Namespace root/wmi -ClassName MSStorageDriver_FailurePredictStatus
})
foreach ($p in $predicted) { if ($p) { $predictions[([string]$p.InstanceName).ToLowerInvariant() -replace '_0$', ''] = [bool]$p.PredictFailure } }
$drives = @(Read-Part 'drives' { Get-CimInstance Win32_DiskDrive })
$disks = @(Read-Part 'disks' {
    Get-PhysicalDisk | ForEach-Object {
        $disk = $_
        $counter = Read-Part 'reliability' { $disk | Get-StorageReliabilityCounter }
        $drive = $drives | Where-Object { $_ -and [string]$_.Index -eq [string]$disk.DeviceId } | Select-Object -First 1
        $failure = $null
        if ($drive) { $failure = $predictions[([string]$drive.PNPDeviceID).ToLowerInvariant()] }
        $temperature = if ($counter -and $counter.Temperature -gt 0) { [int]$counter.Temperature } else { $null }
        [pscustomobject]@{
            name = Get-Text $disk.FriendlyName
            number = Get-Text $disk.DeviceId
            media_type = Get-Mapped (Get-Raw $disk 'MediaType') @{ 3 = 'hdd'; 4 = 'ssd'; 5 = 'scm' }
            bus_type = Get-Mapped (Get-Raw $disk 'BusType') @{ 1 = 'SCSI'; 3 = 'ATA'; 7 = 'USB'; 8 = 'RAID'; 9 = 'iSCSI'; 10 = 'SAS'; 11 = 'SATA'; 12 = 'SD'; 13 = 'MMC'; 15 = 'virtual'; 16 = 'Storage Spaces'; 17 = 'NVMe' }
            size_bytes = [int64]$disk.Size
            health = Get-Mapped (Get-Raw $disk 'HealthStatus') $healthMap
            smart_failure_predicted = $failure
            temperature_celsius = $temperature
            wear_percent = $(if ($counter) { $counter.Wear } else { $null })
            power_on_hours = $(if ($counter) { $counter.PowerOnHours } else { $null })
            read_errors = $(if ($counter) { $counter.ReadErrorsUncorrected } else { $null })
            write_errors = $(if ($counter) { $counter.WriteErrorsUncorrected } else { $null })
            firmware = Get-Text $disk.FirmwareVersion
            serial_number = Get-Text $disk.SerialNumber
        }
    }
})
$partitions = @(Read-Part 'partitions' {
    Get-Partition | ForEach-Object {
        [pscustomobject]@{
            disk_number = [int]$_.DiskNumber
            partition_number = [int]$_.PartitionNumber
            drive_letter = $(if ([int][char]$_.DriveLetter -gt 0) { "$($_.DriveLetter):" } else { $null })
            size_bytes = [int64]$_.Size
            boot = [bool]$_.IsBoot
            system = [bool]$_.IsSystem
        }
    }
})
$volumes = @(Read-Part 'volumes' {
    $system = $env:SystemDrive
    Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object {
        [pscustomobject]@{
            drive_letter = [string]$_.DeviceID
            label = Get-Text $_.VolumeName
            filesystem = Get-Text $_.FileSystem
            size_bytes = [int64]$_.Size
            free_bytes = [int64]$_.FreeSpace
            free_percent = $(if ($_.Size -gt 0) { [math]::Round($_.FreeSpace / $_.Size * 100, 1) } else { $null })
            dirty = $_.VolumeDirty
            system = ([string]$_.DeviceID -eq $system)
        }
    }
})
Write-Section ([pscustomobject]@{ disks = $disks; volumes = $volumes; partitions = $partitions })
