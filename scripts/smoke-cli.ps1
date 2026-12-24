<#
.SYNOPSIS
    Vérifie le mode ligne de commande de NeoGet. Lecture seule.
#>
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Path $Output -Force | Out-Null
Remove-Item (Join-Path $Output 'NeoGet-*') -ErrorAction SilentlyContinue
$Output = (Resolve-Path $Output).Path

function Invoke-NeoGet {
    param([string[]]$Arguments, [int]$Expected)
    $out = Join-Path $Output 'stdout.txt'
    $err = Join-Path $Output 'stderr.txt'
    $process = Start-Process -FilePath $Exe -ArgumentList $Arguments -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    if ($process.ExitCode -ne $Expected) {
        throw "neoget $($Arguments -join ' ') : code $($process.ExitCode), attendu $Expected`n$(Get-Content $err -Raw)"
    }
    Write-Host "OK  neoget $($Arguments -join ' ')"
    Get-Content $out -Raw -Encoding utf8
}

$version = Invoke-NeoGet '--version' 0
if ($version -notmatch '^NeoGet \d+\.\d+\.\d+') { throw "Version illisible : $version" }
[void](Invoke-NeoGet '--help' 0)
[void](Invoke-NeoGet @('audit', '--categories', 'nope') 2)
[void](Invoke-NeoGet @('repair', 'sfc_scan') 1)
if ((Invoke-NeoGet 'repairs' 0 | ConvertFrom-Json).Count -lt 10) { throw 'Catalogue de réparations incomplet' }

$report = Invoke-NeoGet @('audit', '--categories', 'system,storage,security') 0 | ConvertFrom-Json
if ($report.schema_version -ne 1 -or $report.sections.Count -ne 3) { throw 'Contrat JSON non respecté' }
if ($report.host_name -ne $env:COMPUTERNAME) { throw "Poste inattendu : $($report.host_name)" }
# Une session SSH sans droits administrateur n'a pas accès à WMI : l'absence doit alors être justifiée.
$system = $report.sections | Where-Object category -eq 'system'
if (-not $system.data.memory.total_bytes -and -not ($system.issues | Where-Object { $_.scope -eq 'os' -and $_.code -eq 'denied' })) { throw 'Mémoire absente sans explication' }

[void](Invoke-NeoGet @('audit', '--format', 'html,json,txt', '--lang', 'fr', '--output', "`"$Output`"") 0)
$anonymous = Invoke-NeoGet @('audit', '--anonymize', '--lang', 'en') 0
foreach ($secret in $env:COMPUTERNAME, $env:USERNAME) {
    if ($anonymous -match "(?<![A-Za-z0-9])$([regex]::Escape($secret))(?![A-Za-z0-9])") { throw "Donnée non anonymisée : $secret" }
}
if (@(Get-ChildItem $Output -Filter 'NeoGet-*').Count -ne 3) { throw 'Trois exports attendus' }

# Synthèse lisible dans le journal : aucune donnée identifiante.
$anonymous = $anonymous | ConvertFrom-Json
foreach ($finding in $anonymous.findings) { Write-Host ('{0,-15} {1,-22} {2}' -f $finding.state, $finding.id, $finding.detail) }
foreach ($section in $anonymous.sections) {
    $fields = foreach ($field in $section.data.PSObject.Properties) {
        if ($null -eq $field.Value) { "$($field.Name)=null" }
        elseif ($field.Value -is [array]) { "$($field.Name)[$($field.Value.Count)]=$($field.Value | Select-Object -First 1 | ConvertTo-Json -Compress -Depth 4)" }
        else { "$($field.Name)=$($field.Value | ConvertTo-Json -Compress -Depth 4)" }
    }
    Write-Host "== $($section.category) $($section.status)`n   $($fields -join "`n   ")"
}
Write-Host 'Ligne de commande validée.'
