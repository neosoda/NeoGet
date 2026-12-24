$services = @(Read-Part 'services' { Get-CimInstance Win32_Service })
$failed = @(Read-Part 'failed_services' {
    $services | Where-Object { $_ -and $_.StartMode -eq 'Auto' -and $_.State -eq 'Stopped' } | ForEach-Object {
        # Démarrage différé ou sur déclencheur : l'arrêt est un état normal.
        $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$($_.Name)"
        if (-not (Test-Path -LiteralPath "$key\TriggerInfo") -and $_.ExitCode -notin 0, 1077) {
            [pscustomobject]@{
                service_name = [string]$_.Name
                display_name = Get-Text $_.DisplayName
                exit_code = [int64]$_.ExitCode
            }
        }
    }
})
Write-Section ([pscustomobject]@{
    total = $services.Count
    running = @($services | Where-Object { $_ -and $_.State -eq 'Running' }).Count
    failed_services = $failed
    services = @($services | Where-Object { $_ } | Sort-Object Name | ForEach-Object {
        [pscustomobject]@{
            service_name = [string]$_.Name
            display_name = Get-Text $_.DisplayName
            state = ([string]$_.State).ToLowerInvariant()
            start_mode = ([string]$_.StartMode).ToLowerInvariant()
        }
    })
})
