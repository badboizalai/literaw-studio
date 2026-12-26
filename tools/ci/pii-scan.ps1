<#
.SYNOPSIS
  PII scan of log / crash / diagnostics artefacts (SPEC-F06 contracts/redaction-rules.md section 3).
.DESCRIPTION
  Scans every file under -Path (a folder or one file), including the entries of .zip files.
  Minidumps (.dmp) are binary and opt-in (Q-F06-03), so they are skipped.
  Compatible with Windows PowerShell 5.1 and PowerShell 7 (pwsh). Keep this file ASCII.
  Exit codes: 0 = clean, 1 = PII found, 2 = nothing to scan.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Path,

    [string[]]$UserName = @([Environment]::UserName)
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem

$patterns = [ordered]@{
    "drive path" = '(?i)\b[a-z]:\\(?!<h:)'
    "unc path"   = '\\\\(?!<h:)[^\\\s"]+'
    "posix path" = '/(home|Users|mnt/[a-z])/(?!<h:)'
    "email"      = '[\w.+-]+@[\w-]+\.[\w.]+'
    "ipv4"       = '\b(\d{1,3}\.){3}\d{1,3}\b'
}
foreach ($name in $UserName) {
    if ($name.Length -ge 3) { $patterns["user name $name"] = [regex]::Escape($name) }
}

$script:scanned = 0
$script:hits = 0

function Test-Text([string]$Label, [string]$Text) {
    $script:scanned++
    # JSON escapes every backslash once; undo that so the path rules see real paths.
    $plain = $Text.Replace('\\', '\')
    foreach ($rule in $patterns.GetEnumerator()) {
        $target = $plain
        if ($rule.Key -eq "ipv4") {
            # Four-part version numbers are allowed under version / driver keys.
            $target = $plain -replace '"\w*(version|driver)"\s*:\s*"[^"]*"', ''
        }
        foreach ($m in [regex]::Matches($target, $rule.Value)) {
            $script:hits++
            Write-Output "PII [$($rule.Key)] in ${Label}: $($m.Value)"
        }
    }
}

$files = @(Get-ChildItem -LiteralPath $Path -Recurse -File -Force | Where-Object { $_.Extension -ne ".dmp" })
foreach ($file in $files) {
    if ($file.Extension -ne ".zip") {
        Test-Text $file.FullName ([IO.File]::ReadAllText($file.FullName))
        continue
    }
    $zip = [IO.Compression.ZipFile]::OpenRead($file.FullName)
    try {
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName.EndsWith(".dmp")) { continue }
            $reader = New-Object IO.StreamReader($entry.Open())
            try {
                Test-Text "$($file.Name)!$($entry.FullName)" $reader.ReadToEnd()
            }
            finally { $reader.Dispose() }
        }
    }
    finally { $zip.Dispose() }
}

Write-Output "pii-scan: $script:scanned file(s), $script:hits hit(s)"
if ($script:scanned -eq 0) { exit 2 }
if ($script:hits -gt 0) { exit 1 }
exit 0
