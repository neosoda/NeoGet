$plans = @(Read-Part 'plans' {
    $lines = @(& "$env:SystemRoot\System32\powercfg.exe" /list)
    if ($LASTEXITCODE -ne 0) { throw "powercfg $LASTEXITCODE" }
    foreach ($line in $lines) {
        if ($line -match '([0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})\s+\((.+)\)\s*(\*?)\s*$') {
            [pscustomobject]@{ plan_id = $Matches[1].ToLowerInvariant(); name = $Matches[2]; active = ($Matches[3] -eq '*') }
        }
    }
})
$hibernation = Read-Part 'hibernation_enabled' { (Get-RegValue 'HKLM:\SYSTEM\CurrentControlSet\Control\Power' 'HibernateEnabled') -eq 1 }
$fast = Read-Part 'fast_startup' { (Get-RegValue 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' 'HiberbootEnabled') -eq 1 }
Write-Section ([pscustomobject]@{ plans = $plans; hibernation_enabled = $hibernation; fast_startup = $fast })
