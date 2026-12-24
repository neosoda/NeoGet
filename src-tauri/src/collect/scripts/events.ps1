$since = (Get-Date).AddDays(-7)
$events = @(Read-Part 'events' {
    $found = @()
    foreach ($log in 'System', 'Application') {
        try {
            $found += @(Get-WinEvent -FilterHashtable @{ LogName = $log; Level = 1, 2; StartTime = $since } -MaxEvents 250)
        } catch {
            # Un journal sans erreur n'est pas un échec de lecture.
            if ($_.FullyQualifiedErrorId -notmatch 'NoMatchingEventsFound') { throw }
        }
    }
    $found | Sort-Object TimeCreated -Descending | ForEach-Object {
        $message = ([string]$_.Message) -replace '\s+', ' '
        if ($message.Length -gt 400) { $message = $message.Substring(0, 400) + '...' }
        [pscustomobject]@{
            logged_at = Format-Iso $_.TimeCreated
            level = $(if ($_.Level -eq 1) { 'critical' } else { 'error' })
            log = ([string]$_.LogName).ToLowerInvariant()
            source = [string]$_.ProviderName
            event_id = [int]$_.Id
            message = Get-Text $message
        }
    }
})
$unexpected = Read-Part 'unexpected_shutdowns' {
    # 41 : redémarrage sans arrêt propre ; 1001 : écran bleu (BugCheck).
    @($events | Where-Object { $_ -and $_.log -eq 'system' -and (($_.event_id -eq 41 -and $_.source -match 'Kernel-Power') -or ($_.event_id -eq 1001 -and $_.source -match 'WER-SystemErrorReporting|BugCheck')) }).Count
}
Write-Section ([pscustomobject]@{ period_days = 7; unexpected_shutdowns = $unexpected; events = $events })
