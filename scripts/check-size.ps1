<#
.SYNOPSIS
  TC-PERF-PKG-001: DEC-125 size budgets (SPEC-D01 REQ-D01-19, AC-D01-14). 1 MB = 1048576 bytes.
.DESCRIPTION
  Reads artefact sizes from -Dist and installed sizes from the check-bundle report (run it first).
  Only the variants that were built are checked.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Dist,
    [string]$Report = "",
    [double]$MaxSetupMB = 80,
    [double]$MaxPortableMB = 85,
    [double]$MaxOfflineMB = 230,
    [double]$MaxInstalledMB = 200
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not $Report) { $Report = Join-Path $Dist "bundle-report.json" }
$measured = @((Get-Content -LiteralPath $Report -Raw | ConvertFrom-Json).artefacts)
$artefacts = @(Get-ChildItem -LiteralPath $Dist -File | Where-Object { $_.Name -match '(-setup\.exe|\.zip)$' })
if ($artefacts.Count -eq 0) { throw "No *-setup.exe or *.zip artefact in $Dist" }

$over = @()
foreach ($artefact in $artefacts) {
    $entry = @($measured | Where-Object { $_.name -eq $artefact.Name })
    if ($entry.Count -ne 1) { throw "$($artefact.Name) is not in $Report" }
    $max = switch ($entry[0].variant) {
        "setup" { $MaxSetupMB }
        "offline-setup" { $MaxOfflineMB }
        "portable" { $MaxPortableMB }
        default { throw "Unknown variant in $Report" }
    }
    $size = $artefact.Length / 1MB
    $installed = $entry[0].installed_bytes / 1MB
    Write-Host ("{0}: {1:N2} MB (max {2}), installed {3:N2} MB (max {4})" -f $artefact.Name, $size, $max, $installed, $MaxInstalledMB)
    if ($size -gt $max) { $over += "$($artefact.Name) is over its $max MB budget" }
    if ($installed -gt $MaxInstalledMB) { $over += "$($artefact.Name) installs more than $MaxInstalledMB MB" }
}
if ($over.Count -gt 0) { throw "check-size failed:`n  $($over -join "`n  ")" }
Write-Host "check-size passed"
