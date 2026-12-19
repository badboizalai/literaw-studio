<#
.SYNOPSIS
  Collects LibRaw Windows build metadata (M2/M3/M4, REQ-F01-02, REQ-F01-12) into build-info.json.
.DESCRIPTION
  Compatible with Windows PowerShell 5.1 and PowerShell 7 (pwsh).
  Inspects the installed LibRaw directory (<Root>\bin, <Root>\lib, <Root>\include\libraw),
  runs dumpbin /exports and dumpbin /dependents, and writes UTF-8 (no BOM) JSON.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Root,

    [Parameter(Mandatory = $true)]
    [string]$Route,

    [Parameter(Mandatory = $true)]
    [double]$Seconds,

    [Parameter(Mandatory = $true)]
    [string]$Out,

    [string]$CacheMode = "unknown",

    [string]$VcpkgRoot = "",

    [string]$VcpkgManifest = "vcpkg.json"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $Root)) {
    throw "LibRaw root directory not found: $Root"
}
$rootFull = (Resolve-Path -LiteralPath $Root).Path
$binDir = Join-Path $rootFull "bin"
$libDir = Join-Path $rootFull "lib"
$incDir = Join-Path (Join-Path $rootFull "include") "libraw"

if (-not (Test-Path -LiteralPath $binDir)) {
    throw "LibRaw bin directory not found: $binDir"
}

# Collect DLLs in bin/ (M3)
$dllFiles = @(Get-ChildItem -LiteralPath $binDir -Filter "*.dll" -File | Sort-Object Name)
if ($dllFiles.Count -eq 0) {
    throw "No DLL files found in $binDir"
}

$dllEntries = @()
[long]$totalDllBytes = 0
foreach ($f in $dllFiles) {
    $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $totalDllBytes += $f.Length
    $dllEntries += [ordered]@{
        name       = $f.Name
        size_bytes = [long]$f.Length
        size_mb    = [Math]::Round($f.Length / 1MB, 4)
        sha256     = $hash
    }
}

# Identify primary LibRaw DLL (prefer thread-safe raw_r.dll, then libraw.dll, then raw.dll)
$primaryDll = $null
foreach ($candidate in @("raw_r.dll", "libraw.dll", "raw.dll")) {
    $match = $dllFiles | Where-Object { $_.Name -ieq $candidate } | Select-Object -First 1
    if ($null -ne $match) {
        $primaryDll = $match
        break
    }
}
if ($null -eq $primaryDll) {
    $primaryDll = $dllFiles | Where-Object { $_.Name -match "raw" } | Select-Object -First 1
}
if ($null -eq $primaryDll) {
    throw "Could not identify LibRaw DLL in $binDir (found: $(($dllFiles | ForEach-Object { $_.Name }) -join ', '))"
}

# Collect import libs in lib/ (M3)
$libEntries = @()
if (Test-Path -LiteralPath $libDir) {
    $libFiles = @(Get-ChildItem -LiteralPath $libDir -Filter "*.lib" -File | Sort-Object Name)
    foreach ($f in $libFiles) {
        $libEntries += [ordered]@{
            name       = $f.Name
            size_bytes = [long]$f.Length
        }
    }
}

$primaryLibName = [System.IO.Path]::GetFileNameWithoutExtension($primaryDll.Name) + ".lib"
$matchedLib = $libEntries | Where-Object { $_.name -ieq $primaryLibName } | Select-Object -First 1
$linkName = if ($null -ne $matchedLib) {
    [System.IO.Path]::GetFileNameWithoutExtension($matchedLib.name)
} else {
    [System.IO.Path]::GetFileNameWithoutExtension($primaryDll.Name)
}

# Parse LibRaw version from header
$librawVersion = "unknown"
$versionHeader = Join-Path $incDir "libraw_version.h"
if (Test-Path -LiteralPath $versionHeader) {
    $vhText = Get-Content -LiteralPath $versionHeader -Raw
    $major = if ($vhText -match '#define\s+LIBRAW_MAJOR_VERSION\s+(\d+)') { $Matches[1] } else { $null }
    $minor = if ($vhText -match '#define\s+LIBRAW_MINOR_VERSION\s+(\d+)') { $Matches[1] } else { $null }
    $patch = if ($vhText -match '#define\s+LIBRAW_PATCH_VERSION\s+(\d+)') { $Matches[1] } else { $null }
    $suffix = if ($vhText -match '#define\s+LIBRAW_VERSION_TAIL\s+([A-Za-z0-9_.-]+)') { $Matches[1] } else { "" }
    if ($null -ne $major -and $null -ne $minor -and $null -ne $patch) {
        $librawVersion = "$major.$minor.$patch"
        if ($suffix -and $suffix -ne "Release") {
            $librawVersion = "$librawVersion-$suffix"
        }
    }
}

# Inspect vcpkg metadata if present (port features & commit)
$portFeatures = @()
if (Test-Path -LiteralPath $VcpkgManifest) {
    try {
        $manifestObj = Get-Content -LiteralPath $VcpkgManifest -Raw | ConvertFrom-Json
        foreach ($dep in @($manifestObj.dependencies)) {
            if ($dep -is [PSCustomObject] -and $dep.name -eq "libraw") {
                if ($null -ne $dep.PSObject.Properties['features'] -and $null -ne $dep.features) {
                    $portFeatures = @($dep.features)
                }
            }
        }
    } catch {
        # Non-fatal if manifest is not JSON or not used by route B/C
    }
}

$vcpkgCommit = $null
if (-not $VcpkgRoot -and $env:VCPKG_ROOT) { $VcpkgRoot = $env:VCPKG_ROOT }
if (-not $VcpkgRoot -and $env:VCPKG_INSTALLATION_ROOT) { $VcpkgRoot = $env:VCPKG_INSTALLATION_ROOT }
if ($VcpkgRoot -and (Test-Path -LiteralPath (Join-Path $VcpkgRoot ".git"))) {
    try {
        $sha = (& git -C $VcpkgRoot rev-parse HEAD 2>$null)
        if ($LASTEXITCODE -eq 0 -and $sha) {
            $vcpkgCommit = $sha.Trim()
        }
    } catch {
        $vcpkgCommit = $null
    }
}

# Run dumpbin /exports (M4)
$dumpbinCmd = Get-Command dumpbin.exe -ErrorAction SilentlyContinue
if ($null -eq $dumpbinCmd) {
    throw "dumpbin.exe not found on PATH. Run inside Visual Studio x64 Developer Command Prompt."
}

$exportsOut = & dumpbin.exe /nologo /exports $primaryDll.FullName 2>&1
if ($LASTEXITCODE -ne 0) {
    throw "dumpbin /exports failed (exit $LASTEXITCODE): $($exportsOut -join "`n")"
}

$librawSymbols = New-Object System.Collections.Generic.List[string]
foreach ($line in $exportsOut) {
    # Format: "  ordinal hint RVA      name"
    if ($line -match '^\s*\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(libraw_[A-Za-z0-9_]+)\b') {
        $sym = $Matches[1]
        if (-not $librawSymbols.Contains($sym)) {
            $librawSymbols.Add($sym)
        }
    }
}
$sortedSymbols = @($librawSymbols | Sort-Object)

$requiredExports = @(
    "libraw_init",
    "libraw_open_buffer",
    "libraw_unpack",
    "libraw_recycle",
    "libraw_close",
    "libraw_version",
    "libraw_versionNumber",
    "libraw_capabilities",
    "libraw_strerror"
)
$missingRequired = @($requiredExports | Where-Object { $sortedSymbols -notcontains $_ })

# Run dumpbin /dependents (REQ-F01-12)
$depsOut = & dumpbin.exe /nologo /dependents $primaryDll.FullName 2>&1
if ($LASTEXITCODE -ne 0) {
    throw "dumpbin /dependents failed (exit $LASTEXITCODE): $($depsOut -join "`n")"
}

$dependents = New-Object System.Collections.Generic.List[string]
$inDepsSection = $false
foreach ($line in $depsOut) {
    if ($line -match 'Image has the following dependencies:') {
        $inDepsSection = $true
        continue
    }
    if ($inDepsSection) {
        if ($line -match '^\s*Summary\s*$') {
            break
        }
        if ($line -match '^\s*([A-Za-z0-9_.-]+\.dll)\s*$') {
            $depName = $Matches[1]
            if (-not $dependents.Contains($depName)) {
                $dependents.Add($depName)
            }
        }
    }
}
$depArray = @($dependents)

# Detect compile features from dependents & bin DLLs (REQ-F01-12, AC-F01-07)
$allDepLower = @($depArray | ForEach-Object { $_.ToLowerInvariant() })
$allBinLower = @($dllFiles | ForEach-Object { $_.Name.ToLowerInvariant() })

$hasZlib = @($allDepLower | Where-Object { $_ -match '^zlib|^libz' }).Count -gt 0
$hasJpeg = @($allDepLower | Where-Object { $_ -match '^jpeg|^turbojpeg' }).Count -gt 0
$hasJasper = @($allDepLower | Where-Object { $_ -match '^jasper' }).Count -gt 0 -or @($allBinLower | Where-Object { $_ -match '^jasper' }).Count -gt 0
$hasLcms2 = @($allDepLower | Where-Object { $_ -match '^lcms' }).Count -gt 0
$hasOpenMp = @($allDepLower | Where-Object { $_ -match '^vcomp' }).Count -gt 0

$info = [ordered]@{
    schema_version     = 1
    route              = $Route
    cache_mode         = $CacheMode
    timestamp_utc      = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    build_seconds      = [Math]::Round($Seconds, 2)
    libraw_version     = $librawVersion
    vcpkg_commit       = $vcpkgCommit
    port_features      = $portFeatures
    compile_features   = [ordered]@{
        zlib         = $hasZlib
        jpeg         = $hasJpeg
        jasper       = $hasJasper
        lcms2        = $hasLcms2
        openmp       = $hasOpenMp
        gpl_demosaic = $false
    }
    primary_dll        = $primaryDll.Name
    primary_import_lib = if ($null -ne $matchedLib) { $matchedLib.name } else { $null }
    link_name          = $linkName
    total_dll_bytes    = $totalDllBytes
    total_dll_mb       = [Math]::Round($totalDllBytes / 1MB, 3)
    dlls               = $dllEntries
    import_libs        = $libEntries
    exports            = [ordered]@{
        count_libraw     = $sortedSymbols.Count
        required_present = ($missingRequired.Count -eq 0)
        missing_required = $missingRequired
        symbols          = $sortedSymbols
    }
    dependents         = $depArray
}

$outDir = Split-Path -Parent $Out
if ($outDir -and -not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
}
$outFull = if ([System.IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path (Get-Location).Path $Out }
$json = $info | ConvertTo-Json -Depth 6
[System.IO.File]::WriteAllText($outFull, $json + "`n", (New-Object System.Text.UTF8Encoding($false)))

Write-Host "Wrote $outFull (route=$Route, version=$librawVersion, dll=$($primaryDll.Name), total_dll_mb=$($info.total_dll_mb), exports=$($sortedSymbols.Count), required_ok=$($info.exports.required_present))"
if ($missingRequired.Count -gt 0) {
    throw "Missing required LibRaw exports: $($missingRequired -join ', ')"
}
