<#
.SYNOPSIS
    Installe NeoGet en silence, vérifie l'exécutable installé, puis le désinstalle.
    À réserver à une machine jetable : l'installation existante serait remplacée.
#>
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'

function Get-Installed {
    Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object { $_.DisplayName -eq 'NeoGet' } | Select-Object -First 1
}

$installer = Start-Process -FilePath (Resolve-Path $Setup).Path -ArgumentList '/S' -Wait -PassThru
if ($installer.ExitCode -ne 0) { throw "Installation : code $($installer.ExitCode)" }
$entry = Get-Installed
if (-not $entry) { throw 'NeoGet est absent des programmes installés.' }
$folder = ([string]$entry.InstallLocation).Trim('"')
$exe = Get-ChildItem $folder -Filter 'neoget.exe' | Select-Object -First 1
if (-not $exe) { throw "Exécutable absent de $folder" }
$out = Join-Path ([IO.Path]::GetTempPath()) 'neoget-version.txt'
$run = Start-Process -FilePath $exe.FullName -ArgumentList '--version' -Wait -PassThru -RedirectStandardOutput $out
$version = (Get-Content $out -Raw).Trim()
if ($run.ExitCode -ne 0 -or $version -ne "NeoGet $($entry.DisplayVersion)") { throw "Version installée inattendue : $version" }
Write-Host "OK  installé dans $folder : $version"

$command = ([string]$entry.UninstallString).Trim('"')
Start-Process -FilePath $command -ArgumentList '/S' -Wait
for ($i = 0; $i -lt 30 -and (Test-Path $exe.FullName); $i++) { Start-Sleep -Seconds 1 }
if ((Test-Path $exe.FullName) -or (Get-Installed)) { throw 'Désinstallation incomplète.' }
Write-Host 'OK  désinstallé sans reste.'
