$software = @(Read-Part 'software' {
    $roots = @(
        @('machine', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'),
        @('machine', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'),
        @('user', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
    )
    foreach ($root in $roots) {
        if (-not (Test-Path $root[1])) { continue }
        Get-ChildItem $root[1] | ForEach-Object {
            $name = Get-Text $_.GetValue('DisplayName')
            if ($name -and $_.GetValue('SystemComponent') -ne 1 -and -not $_.GetValue('ParentKeyName')) {
                $size = $_.GetValue('EstimatedSize')
                [pscustomobject]@{
                    name = $name
                    version = Get-Text $_.GetValue('DisplayVersion')
                    publisher = Get-Text $_.GetValue('Publisher')
                    scope = $root[0]
                    size_bytes = $(if ($size -is [int] -and $size -gt 0) { [int64]$size * 1024 } else { $null })
                }
            }
        }
    }
})
Write-Section ([pscustomobject]@{ software = @($software | Where-Object { $_ } | Sort-Object name, version -Unique) })
