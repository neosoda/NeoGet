$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$issues = New-Object System.Collections.ArrayList
# Texte de l'erreur 5 dans la langue de Windows : certaines applets de commande
# (Get-Partition, Get-MpComputerStatus) ne transmettent un refus que par ce message.
$deniedText = (New-Object System.ComponentModel.Win32Exception 5).Message.Trim().TrimEnd('.')

# Exécute une partie de la collecte. Un échec est consigné, jamais masqué :
# le champ concerné devient « indisponible » avec sa cause.
function Read-Part {
    param([string]$Scope, [scriptblock]$Block)
    try { & $Block } catch {
        $id = [string]$_.FullyQualifiedErrorId
        $hr = 0
        try { $hr = [int]$_.Exception.HResult } catch {}
        $kind = [string]$_.CategoryInfo.Category
        $code = 'error'
        if ($kind -in 'PermissionDenied', 'SecurityError' -or $hr -in -2147024891, -2147217405 -or $id -match '0x80041003|0x80070005|AccessDenied|Unauthorized' -or ([string]$_.Exception.Message).Contains($deniedText)) {
            $code = 'denied'
        } elseif ($kind -in 'ObjectNotFound', 'NotInstalled', 'NotImplemented' -or $hr -in -2147217394, -2147217392, -2147217406 -or $id -match '0x8004100e|0x80041010|0x80041002|0x8004100c|CommandNotFound') {
            $code = 'unsupported'
        }
        [void]$issues.Add([pscustomobject]@{ scope = $Scope; code = $code; message = [string]$_.Exception.Message })
    }
}
function Format-Iso {
    param($Date)
    if ($null -eq $Date) { return $null }
    $value = [datetime]$Date
    if ($value.Year -lt 1980) { return $null }
    $value.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
}
# Valeur numérique brute d'une propriété CIM : indépendante de la langue.
function Get-Raw {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $property = $Object.CimInstanceProperties[$Name]
    if ($property) { $property.Value } else { $null }
}
function Get-Mapped {
    param($Value, [hashtable]$Map, [string]$Default = 'unknown')
    if ($null -eq $Value) { return $Default }
    $key = [int]$Value
    if ($Map.ContainsKey($key)) { $Map[$key] } else { $Default }
}
function Get-Text {
    param($Value)
    if ($null -eq $Value) { return $null }
    $text = ([string]$Value).Trim()
    if ($text -eq '') { $null } else { $text }
}
function Get-RegValue {
    param([string]$Path, [string]$Name)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $item = Get-Item -LiteralPath $Path
    $item.GetValue($Name, $null)
}
function Write-Section {
    param($Data)
    [pscustomobject]@{ data = $Data; issues = @($issues) } | ConvertTo-Json -Depth 8 -Compress
}
