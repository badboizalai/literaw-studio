<#
.SYNOPSIS
  TC-INT-PKG-002: unpacks each final payload with 7-Zip and checks it against the bundle manifest
  (file list, SHA-256 against the build inputs, recursive `dumpbin /dependents`). SPEC-D01 REQ-D01-05.
.DESCRIPTION
  -Bundle is an artefact or a directory of `*-setup.exe`, `*-offline-setup.exe`, `*.zip` (portable).
  Writes the file table to -Report. Needs 7-Zip and dumpbin (MSVC developer shell).
#>
[CmdletBinding()]
param(
    [string]$Manifest = "packaging/bundle-manifest.json",
    [Parameter(Mandatory)][string]$Bundle,
    [string]$Report = "dist/bundle-report.json",
    [string]$StageHashes = "crates/literaw-app/resources/runtime/stage-hashes.json",
    [string]$AppExe = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Tauri stamps the bundle type into the exe only while bundling, then restores the build output.
function Get-ExeSha256([string]$Path) {
    $latin1 = [System.Text.Encoding]::GetEncoding(28591)
    $text = $latin1.GetString([System.IO.File]::ReadAllBytes($Path))
    $bytes = $latin1.GetBytes(($text -creplace '__TAURI_BUNDLE_TYPE_VAR_[A-Z]{3}', '__TAURI_BUNDLE_TYPE_VAR_UNK'))
    $sha = [System.Security.Cryptography.SHA256]::Create()
    return -join ($sha.ComputeHash($bytes) | ForEach-Object { $_.ToString("x2") })
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Relative '/'-separated path -> full path, hidden files included.
function Get-FileMap([string]$Root) {
    $full = (Get-Item -LiteralPath $Root).FullName.TrimEnd('\', '/')
    $map = @{}
    foreach ($f in Get-ChildItem -LiteralPath $full -Recurse -File -Force) {
        $map[$f.FullName.Substring($full.Length + 1).Replace('\', '/')] = $f.FullName
    }
    return $map
}

$found = Get-Command 7z -ErrorAction SilentlyContinue
$sevenZip = if ($found) { $found.Source } else { Join-Path $env:ProgramFiles "7-Zip\7z.exe" }
if (-not (Test-Path -LiteralPath $sevenZip)) { throw "7-Zip (7z) not found" }
if (-not (Get-Command dumpbin.exe -ErrorAction SilentlyContinue)) {
    throw "dumpbin.exe not found: run inside an MSVC developer shell"
}
if (-not $AppExe) {
    $roots = @("target")
    if ($env:CARGO_TARGET_DIR) { $roots += $env:CARGO_TARGET_DIR }
    $candidates = @()
    foreach ($root in $roots) {
        $candidates = @(
            @(
                (Join-Path $root "x86_64-pc-windows-msvc/release/literaw-studio.exe"),
                (Join-Path $root "release/literaw-studio.exe")
            ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
                ForEach-Object { Get-Item -LiteralPath $_ } |
                Sort-Object LastWriteTimeUtc -Descending
        )
        if ($candidates.Count -gt 0) { break }
    }
    if ($candidates.Count -eq 0) {
        throw "literaw-studio.exe not found under target/ (pass -AppExe)"
    }
    $AppExe = $candidates[0].FullName
}

$manifestObj = Get-Content -LiteralPath $Manifest -Raw | ConvertFrom-Json
$stage = (Get-Content -LiteralPath $StageHashes -Raw | ConvertFrom-Json).files
$allowed = @($manifestObj.allowed_system_dlls)

# data-dir target ("lensfun") -> source directory, as the release config maps it.
$appDir = "crates/literaw-app"
$dirSources = @{}
$releaseConf = Get-Content -LiteralPath "$appDir/tauri.release.conf.json" -Raw | ConvertFrom-Json
foreach ($p in $releaseConf.bundle.resources.PSObject.Properties) {
    if ($p.Value.EndsWith("/")) { $dirSources[$p.Value.TrimEnd('/')] = Join-Path $appDir $p.Name }
}

$artefacts = @(Get-Item -LiteralPath $Bundle)
if ($artefacts[0].PSIsContainer) {
    $artefacts = @(Get-ChildItem -LiteralPath $Bundle -File | Where-Object { $_.Name -match '(-setup\.exe|\.zip)$' })
}
if ($artefacts.Count -eq 0) { throw "No *-setup.exe or *.zip artefact in $Bundle" }

$problems = New-Object System.Collections.Generic.List[string]
$results = @()
foreach ($artefact in $artefacts) {
    $name = $artefact.Name
    $variant = if ($name -like "*-offline-setup.exe") { "offline-setup" }
    elseif ($name -like "*.zip") { "portable" }
    else { "setup" }

    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("literaw-bundle-" + [guid]::NewGuid())
    try {
        $log = & $sevenZip x -y "-o$tmp" $artefact.FullName
        if ($LASTEXITCODE -ne 0) { throw "7-Zip failed on ${name}:`n$($log -join "`n")" }
        $payload = Get-FileMap $tmp
        # NSIS machinery, not application payload: $PLUGINSDIR, $TEMP, ... and the uninstaller.
        foreach ($rel in @($payload.Keys)) {
            if ($variant -ne "portable" -and ($rel.StartsWith('$') -or $rel -eq "uninstall.exe")) {
                $payload.Remove($rel)
            }
        }

        # Expected path -> SHA-256 from the build inputs ($null: presence only).
        $expected = @{}
        foreach ($entry in $manifestObj.files) {
            if ($entry.variants -notcontains $variant) { continue }
            if ($entry.kind -eq "data-dir") {
                $dir = $entry.path -replace '/\*$', ''
                $sources = Get-FileMap $dirSources[$dir]
                if ($sources.Count -eq 0) { $problems.Add("${name}: source of $dir/* is empty") }
                foreach ($rel in $sources.Keys) { $expected["$dir/$rel"] = Get-Sha256 $sources[$rel] }
            } elseif ($entry.kind -eq "exe") {
                $expected[$entry.path] = Get-ExeSha256 (Get-Item -LiteralPath $AppExe).FullName
            } elseif ($entry.kind -eq "dll-dynamic") {
                $expected[$entry.path] = $entry.sha256_pin
            } elseif ($entry.kind -eq "dll-import" -or $entry.path -eq "resources/models/models.lock.json") {
                $prop = $stage.PSObject.Properties[$entry.path]
                if (-not $prop) { throw "No staged hash for $($entry.path) in $StageHashes" }
                $expected[$entry.path] = $prop.Value.sha256
            } else {
                $expected[$entry.path] = $null
            }
        }

        foreach ($rel in ($expected.Keys | Sort-Object)) {
            if (-not $payload.ContainsKey($rel)) { $problems.Add("${name}: missing $rel (in manifest)") }
        }

        $files = @()
        $installed = [long]0
        $present = @{}
        foreach ($rel in $payload.Keys) { $present[$rel.ToLowerInvariant()] = $true }
        foreach ($rel in ($payload.Keys | Sort-Object)) {
            $path = $payload[$rel]
            $isExe = $rel -eq "literaw-studio.exe"
            $hash = if ($isExe) { Get-ExeSha256 $path } else { Get-Sha256 $path }
            $size = (Get-Item -LiteralPath $path -Force).Length
            $installed += $size
            $files += [ordered]@{ path = $rel; size_bytes = $size; sha256 = $hash }

            if (-not $expected.ContainsKey($rel)) {
                $problems.Add("${name}: extra $rel (not in manifest)")
            } elseif ($expected[$rel] -and $expected[$rel] -ne $hash) {
                $problems.Add("${name}: sha256 mismatch for ${rel}: got $hash, expected $($expected[$rel])")
            }

            if ($rel -notmatch '\.(exe|dll)$') { continue }
            $out = & dumpbin.exe /nologo /dependents $path
            if ($LASTEXITCODE -ne 0) { throw "dumpbin failed on ${rel}: $($out -join "`n")" }
            $inSection = $false
            $seen = $false
            foreach ($line in $out) {
                if ($line -match 'Image has the following dependencies:') { $inSection = $true; $seen = $true; continue }
                if (-not $inSection) { continue }
                if ($line -match '^\s*Summary\s*$' -or $line -match 'delay load') { break }
                if ($line -notmatch '^\s*(\S+\.dll)\s*$') { continue }
                $dep = $Matches[1]
                # A DLL resolves from its own directory or from the application directory.
                $local = (($rel -replace '[^/]*$', '') + $dep).ToLowerInvariant()
                if ($present.ContainsKey($dep.ToLowerInvariant()) -or $present.ContainsKey($local)) { continue }
                if (@($allowed | Where-Object { $dep -like $_ }).Count -gt 0) { continue }
                $problems.Add("${name}: unresolved dependency $rel -> $dep")
            }
            # Every shipped Windows binary imports something; silence means the check did not run.
            if (-not $seen) { $problems.Add("${name}: dumpbin listed no dependencies for $rel") }
        }

        Write-Host "== $name ($variant) =="
        foreach ($f in $files) { Write-Host ("{0}  {1,12}  {2}" -f $f.sha256, $f.size_bytes, $f.path) }
        $results += [ordered]@{
            name = $name; variant = $variant; size_bytes = $artefact.Length
            installed_bytes = $installed; files = $files
        }
    } finally {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Recurse -Force }
    }
}

$parent = Split-Path -Parent $Report
if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
$json = [ordered]@{ ok = ($problems.Count -eq 0); problems = @($problems); artefacts = @($results) } |
    ConvertTo-Json -Depth 6
Set-Content -LiteralPath $Report -Value $json -Encoding UTF8

if ($problems.Count -gt 0) { throw "check-bundle failed:`n  $($problems -join "`n  ")" }
Write-Host "check-bundle passed: $($artefacts.Count) artefact(s); report $Report"
