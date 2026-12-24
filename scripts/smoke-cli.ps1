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
if (-not ($report.sections | Where-Object category -eq 'system').data.memory.total_bytes) { throw 'Mémoire absente' }

[void](Invoke-NeoGet @('audit', '--format', 'html,json,txt', '--lang', 'fr', '--output', "`"$Output`"") 0)
$anonymous = Invoke-NeoGet @('audit', '--anonymize', '--lang', 'en') 0
foreach ($secret in $env:COMPUTERNAME, $env:USERNAME) {
    if ($anonymous -match "(?<![A-Za-z0-9])$([regex]::Escape($secret))(?![A-Za-z0-9])") { throw "Donnée non anonymisée : $secret" }
}
if (@(Get-ChildItem $Output -Filter 'NeoGet-*').Count -ne 3) { throw 'Trois exports attendus' }
Write-Host 'Ligne de commande validée.'
