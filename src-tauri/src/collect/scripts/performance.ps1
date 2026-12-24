$os = Read-Part 'memory' { Get-CimInstance Win32_OperatingSystem }
$cpu = Read-Part 'cpu_percent' { [int](Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime }
$disks = @(Read-Part 'disk_activity' {
    Get-CimInstance Win32_PerfFormattedData_PerfDisk_LogicalDisk | Where-Object { $_.Name -match '^[A-Z]:$' } | ForEach-Object {
        [pscustomobject]@{
            drive_letter = [string]$_.Name
            busy_percent = [math]::Min(100, [int]$_.PercentDiskTime)
            read_bytes_per_sec = [int64]$_.DiskReadBytesPersec
            write_bytes_per_sec = [int64]$_.DiskWriteBytesPersec
        }
    }
})
$processes = @(Read-Part 'processes' {
    $cores = [Environment]::ProcessorCount
    $known = @{}
    Get-Process | ForEach-Object { $known[[int]$_.Id] = $_ }
    Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $_.IDProcess -gt 0 } | ForEach-Object {
        $p = $known[[int]$_.IDProcess]
        $path = $null
        if ($p) { try { $path = $p.Path } catch {} }
        [pscustomobject]@{
            process_name = $(if ($p) { [string]$p.ProcessName } else { ([string]$_.Name) -replace '#\d+$', '' })
            process_id = [int]$_.IDProcess
            cpu_percent = [math]::Round($_.PercentProcessorTime / $cores, 1)
            memory_bytes = [int64]$_.WorkingSetPrivate
            io_bytes_per_sec = [int64]$_.IODataBytesPersec
            threads = [int]$_.ThreadCount
            path = Get-Text $path
        }
    } | Sort-Object cpu_percent, memory_bytes -Descending
})
$memory = $null
if ($os) {
    $memory = [pscustomobject]@{
        total_bytes = [int64]$os.TotalVisibleMemorySize * 1024
        free_bytes = [int64]$os.FreePhysicalMemory * 1024
        used_percent = [math]::Round((1 - $os.FreePhysicalMemory / $os.TotalVisibleMemorySize) * 100, 1)
        commit_limit_bytes = [int64]$os.TotalVirtualMemorySize * 1024
        commit_free_bytes = [int64]$os.FreeVirtualMemory * 1024
    }
}
Write-Section ([pscustomobject]@{
    cpu_percent = $cpu
    memory = $memory
    uptime_secs = $(if ($os) { [int64]((Get-Date) - $os.LastBootUpTime).TotalSeconds } else { $null })
    process_count = $processes.Count
    disk_activity = $disks
    processes = $processes
})
