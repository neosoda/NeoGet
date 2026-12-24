$service = Read-Part 'service' {
    $item = Get-CimInstance Win32_Service -Filter "Name='wuauserv'"
    [pscustomobject]@{ start_mode = ([string]$item.StartMode).ToLowerInvariant(); state = ([string]$item.State).ToLowerInvariant() }
}
$policyPath = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'
$policy = Read-Part 'policy' {
    [pscustomobject]@{
        managed_server = [bool](Get-RegValue $policyPath 'WUServer')
        automatic_updates_disabled = ((Get-RegValue "$policyPath\AU" 'NoAutoUpdate') -eq 1)
    }
}
$paused = Read-Part 'paused_until_at' {
    $raw = Get-RegValue 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings' 'PauseUpdatesExpiryTime'
    if ($raw) {
        $until = [datetime]::Parse([string]$raw, [Globalization.CultureInfo]::InvariantCulture)
        if ($until -gt (Get-Date)) { Format-Iso $until }
    }
}
$searcher = Read-Part 'agent' { (New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher() }
$history = @()
$pending = $null
if ($searcher) {
    $history = @(Read-Part 'history' {
        $total = $searcher.GetTotalHistoryCount()
        if ($total -gt 0) {
            $searcher.QueryHistory(0, [math]::Min($total, 60)) | Where-Object { $_.Title } | ForEach-Object {
                [pscustomobject]@{
                    title = [string]$_.Title
                    installed_at = Format-Iso ([datetime]::SpecifyKind($_.Date, 'Utc'))
                    result = Get-Mapped $_.ResultCode @{ 0 = 'not_started'; 1 = 'in_progress'; 2 = 'succeeded'; 3 = 'succeeded_with_errors'; 4 = 'failed'; 5 = 'aborted' }
                    error_code = $(if ($_.HResult -ne 0) { '0x{0:X8}' -f $_.HResult } else { $null })
                }
            }
        }
    })
    $pending = @(Read-Part 'pending' {
        # Identifiants officiels de catégories, indépendants de la langue.
        $security = '0fa1201d-4330-4fa8-8ae9-b877473b6441', 'e6cf1350-c01b-414d-a61f-263d14d133b4'
        foreach ($update in $searcher.Search('IsInstalled=0 and IsHidden=0').Updates) {
            $ids = @($update.Categories | ForEach-Object { [string]$_.CategoryID })
            [pscustomobject]@{
                title = [string]$update.Title
                kb = Get-Text (@($update.KBArticleIDs | ForEach-Object { "KB$_" }) -join ', ')
                security = [bool]($update.MsrcSeverity -or @($ids | Where-Object { $_ -in $security }).Count)
                severity = $(if ($update.MsrcSeverity) { ([string]$update.MsrcSeverity).ToLowerInvariant() } else { $null })
                driver = ([int]$update.Type -eq 2)
                downloaded = [bool]$update.IsDownloaded
            }
        }
    })
}
Write-Section ([pscustomobject]@{
    service = $service
    policy = $policy
    paused_until_at = $paused
    pending = $pending
    history = $history
})
