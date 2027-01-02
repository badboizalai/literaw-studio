<#
.SYNOPSIS
  Stages Windows runtime DLLs (LibRaw route B, codec DLLs, app-local MSVC CRT, pinned ORT/DirectML)
  and release assets (presets, notices, verified lensfun/samples/model lock) per packaging/bundle-manifest.json.
.DESCRIPTION
  SPEC-D01 T-D01-02 (REQ-D01-04, DEC-051, DEC-134, ADR-011, ADR-013).
  Compatible with Windows PowerShell 5.1 and PowerShell 7 (pwsh).
  Fails immediately if any required file is missing, if any dll-dynamic pin is missing/zero/mismatched,
  or if a staged DLL imports an unlisted non-system dependency.
#>
[CmdletBinding()]
param(
    [string]$Manifest = "packaging/bundle-manifest.json",
    [string]$OutDir = "crates/literaw-app/resources",
    [string]$HashesOut = "",
    [string]$LibRawDir = "",
    [string]$LibRawBuildDir = "target/stage-libraw-build",
    [string]$LibRawInstallDir = "target/stage-libraw",
    [string]$CodecBin = "",
    [string]$CrtDir = "",
    [string]$OrtDir = "",
    [string]$OrtCacheDir = "target/ort-cache",
    [string]$PresetsDir = "presets",
    [string]$LensfunDir = "resources/lensfun-db",
    [string]$SamplesDir = "resources/samples",
    [string]$ModelLock = "models/models.lock.json",
    [string]$NoticesDir = "",
    [switch]$SkipDepCheck
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ZeroHash = "0000000000000000000000000000000000000000000000000000000000000000"
$NupkgPins = @{
    "microsoft.ml.onnxruntime.directml.1.24.4" = "57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681"
    "microsoft.ai.directml.1.15.4"             = "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9"
}

function Resolve-RepoPath([string]$PathValue) {
    if ([System.IO.Path]::IsPathRooted($PathValue)) {
        return $PathValue
    }
    return Join-Path (Get-Location).Path $PathValue
}

function Get-FileSha256([string]$FilePath) {
    return (Get-FileHash -LiteralPath $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-ValidPin([string]$EntryPath, $PinValue) {
    if ($null -eq $PinValue -or -not ($PinValue -is [string]) -or [string]::IsNullOrWhiteSpace($PinValue)) {
        throw "Manifest pin missing or null for ${EntryPath}: release staging requires a 64-hex sha256_pin."
    }
    $pinLower = $PinValue.ToLowerInvariant()
    if ($pinLower -notmatch '^[0-9a-f]{64}$') {
        throw "Manifest pin invalid format for ${EntryPath}: '$PinValue' (expected 64 lowercase hex chars)."
    }
    if ($pinLower -eq $ZeroHash) {
        throw "Manifest pin for ${EntryPath} is all zeroes (placeholder pin is rejected)."
    }
    return $pinLower
}

function Resolve-CrtDirectory([string]$ExplicitDir) {
    if (-not [string]::IsNullOrWhiteSpace($ExplicitDir)) {
        if (-not (Test-Path -LiteralPath $ExplicitDir -PathType Container)) {
            throw "CRT directory not found: $ExplicitDir"
        }
        return (Resolve-Path -LiteralPath $ExplicitDir).Path
    }
    $redist = $env:VCToolsRedistDir
    if ([string]::IsNullOrWhiteSpace($redist)) {
        throw "VCToolsRedistDir is not set and -CrtDir was not provided. Run inside Visual Studio x64 Developer Command Prompt or pass -CrtDir."
    }
    $x64Dir = Join-Path $redist "x64"
    if (-not (Test-Path -LiteralPath $x64Dir -PathType Container)) {
        throw "MSVC x64 redist directory not found: $x64Dir"
    }
    $candidates = @(Get-ChildItem -LiteralPath $x64Dir -Directory -Filter "Microsoft.VC*.CRT" | Sort-Object Name -Descending)
    if ($candidates.Count -eq 0) {
        throw "No Microsoft.VC*.CRT directory found under $x64Dir"
    }
    return $candidates[0].FullName
}

function Build-LibRawRouteB([string]$BuildDir, [string]$InstallDir, [string]$CodecBinDir) {
    $cmake = Get-Command cmake -ErrorAction SilentlyContinue
    if ($null -eq $cmake) {
        throw "cmake not found on PATH and LIBRAW_DIR was not provided."
    }
    $cmakeArgs = @(
        "-S", "tools/libraw-cmake",
        "-B", $BuildDir,
        "-DCMAKE_BUILD_TYPE=Release",
        "-DBUILD_SHARED_LIBS=ON",
        "-DLIBRAW_SRC=third_party/libraw",
        "-DLIBRAW_USE_ZLIB=ON",
        "-DLIBRAW_USE_JPEG=ON",
        "-DLIBRAW_USE_OPENMP=OFF",
        "-DLIBRAW_USE_JASPER=OFF"
    )
    if (Get-Command ninja -ErrorAction SilentlyContinue) {
        $cmakeArgs = @("-G", "Ninja") + $cmakeArgs
    }
    if (-not [string]::IsNullOrWhiteSpace($CodecBinDir)) {
        $codecParent = Split-Path -Parent $CodecBinDir
        if ($codecParent -and (Test-Path -LiteralPath $codecParent -PathType Container)) {
            $cmakeArgs += "-DCMAKE_PREFIX_PATH=$codecParent"
        }
    }
    Write-Host "Building LibRaw route B via CMake -> $InstallDir"
    & cmake @cmakeArgs | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "CMake configure for LibRaw route B failed (exit $LASTEXITCODE)" }
    & cmake --build $BuildDir --config Release | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "CMake build for LibRaw route B failed (exit $LASTEXITCODE)" }
    & cmake --install $BuildDir --config Release --prefix $InstallDir | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "CMake install for LibRaw route B failed (exit $LASTEXITCODE)" }
    return (Resolve-Path -LiteralPath $InstallDir).Path
}

function Fetch-NuGetDll([string]$SourceSpec, [string]$DllName, [string]$CacheRoot) {
    if ($SourceSpec -notmatch '^nuget:([^@]+)@(.+)$') {
        throw "Unsupported dll-dynamic source '$SourceSpec' (expected nuget:<PackageId>@<Version>)."
    }
    $pkgId = $Matches[1]
    $version = $Matches[2]
    $pkgLower = $pkgId.ToLowerInvariant()
    $key = "$pkgLower.$version"

    New-Item -ItemType Directory -Force -Path $CacheRoot | Out-Null
    $nupkgPath = Join-Path $CacheRoot "$key.zip"
    $extractDir = Join-Path $CacheRoot $key
    if (-not (Test-Path -LiteralPath $nupkgPath -PathType Leaf)) {
        $url = "https://api.nuget.org/v3-flatcontainer/$pkgLower/$version/$key.nupkg"
        Write-Host "Downloading $url"
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $nupkgPath
    }
    if ($NupkgPins.ContainsKey($key)) {
        $nupkgHash = Get-FileSha256 $nupkgPath
        if ($nupkgHash -ne $NupkgPins[$key]) {
            Remove-Item -Force -LiteralPath $nupkgPath
            throw "NuGet package sha256 mismatch for ${key}: got $nupkgHash, expected $($NupkgPins[$key])"
        }
    }
    if (Test-Path -LiteralPath $extractDir) {
        Remove-Item -Recurse -Force -LiteralPath $extractDir
    }
    Expand-Archive -Path $nupkgPath -DestinationPath $extractDir -Force

    $relCandidates = @(
        "runtimes/win-x64/native/$DllName",
        "bin/x64-win/$DllName"
    )
    foreach ($rel in $relCandidates) {
        $cand = Join-Path $extractDir $rel
        if (Test-Path -LiteralPath $cand -PathType Leaf) {
            return $cand
        }
    }
    throw "DLL '$DllName' not found inside NuGet package $pkgId@$version"
}

function Get-PeImportedDlls([string]$DllPath) {
    $dumpbin = Get-Command dumpbin.exe -ErrorAction SilentlyContinue
    if ($null -ne $dumpbin) {
        $out = & dumpbin.exe /nologo /dependents $DllPath 2>&1
        if ($LASTEXITCODE -ne 0) {
            throw "dumpbin /dependents failed on ${DllPath}: $($out -join "`n")"
        }
        $deps = New-Object System.Collections.Generic.List[string]
        $inSection = $false
        foreach ($line in $out) {
            if ($line -match 'Image has the following dependencies:') {
                $inSection = $true
                continue
            }
            if ($inSection) {
                if ($line -match '^\s*Summary\s*$') { break }
                if ($line -match '^\s*([A-Za-z0-9_.-]+\.dll)\s*$') {
                    $name = $Matches[1]
                    if (-not $deps.Contains($name)) { $deps.Add($name) }
                }
            }
        }
        return @($deps)
    }

    # Pure-PowerShell PE import directory fallback when dumpbin.exe is not on PATH.
    $bytes = [System.IO.File]::ReadAllBytes($DllPath)
    if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        throw "Not a valid PE binary: $DllPath"
    }
    $peOff = [System.BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOff -lt 0 -or ($peOff + 24) -gt $bytes.Length -or
        $bytes[$peOff] -ne 0x50 -or $bytes[$peOff + 1] -ne 0x45 -or
        $bytes[$peOff + 2] -ne 0 -or $bytes[$peOff + 3] -ne 0) {
        throw "Invalid PE header: $DllPath"
    }
    $numSections = [System.BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize = [System.BitConverter]::ToUInt16($bytes, $peOff + 20)
    $optOff = $peOff + 24
    $magic = [System.BitConverter]::ToUInt16($bytes, $optOff)
    $ddOff = $optOff + $(if ($magic -eq 0x20B) { 112 } else { 96 })
    $impRva = [System.BitConverter]::ToUInt32($bytes, $ddOff + 8)
    if ($impRva -eq 0) {
        return @()
    }
    $secOff = $optOff + $optSize
    $sections = @()
    for ($i = 0; $i -lt $numSections; $i++) {
        $s = $secOff + ($i * 40)
        $vsize = [System.BitConverter]::ToUInt32($bytes, $s + 8)
        $vaddr = [System.BitConverter]::ToUInt32($bytes, $s + 12)
        $rsize = [System.BitConverter]::ToUInt32($bytes, $s + 16)
        $rptr  = [System.BitConverter]::ToUInt32($bytes, $s + 20)
        $span  = if ($vsize -gt $rsize) { $vsize } else { $rsize }
        $sections += [PSCustomObject]@{ VAddr = $vaddr; Span = $span; RPtr = $rptr }
    }
    $rvaToOff = {
        param([uint32]$rva)
        foreach ($sec in $sections) {
            if ($rva -ge $sec.VAddr -and $rva -lt ($sec.VAddr + $sec.Span)) {
                return [int]($sec.RPtr + ($rva - $sec.VAddr))
            }
        }
        return -1
    }
    $off = & $rvaToOff $impRva
    if ($off -lt 0) { return @() }
    $deps = New-Object System.Collections.Generic.List[string]
    while ($off + 20 -le $bytes.Length) {
        $origFirst = [System.BitConverter]::ToUInt32($bytes, $off)
        $nameRva   = [System.BitConverter]::ToUInt32($bytes, $off + 12)
        $first     = [System.BitConverter]::ToUInt32($bytes, $off + 16)
        if ($origFirst -eq 0 -and $nameRva -eq 0 -and $first -eq 0) { break }
        $noff = & $rvaToOff $nameRva
        if ($noff -ge 0) {
            $end = $noff
            while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
            $dllName = [System.Text.Encoding]::ASCII.GetString($bytes, $noff, $end - $noff)
            if (-not $deps.Contains($dllName)) { $deps.Add($dllName) }
        }
        $off += 20
    }
    return @($deps)
}

function Test-AllowedSystemDll([string]$DepName, [string[]]$AllowPatterns) {
    $depLower = $DepName.ToLowerInvariant()
    foreach ($pat in $AllowPatterns) {
        if ($depLower -like $pat.ToLowerInvariant()) {
            return $true
        }
    }
    return $false
}

# --- 1. Load & validate manifest ---
$manifestFull = Resolve-RepoPath $Manifest
if (-not (Test-Path -LiteralPath $manifestFull -PathType Leaf)) {
    throw "Bundle manifest not found: $manifestFull"
}
$manifestObj = Get-Content -LiteralPath $manifestFull -Raw | ConvertFrom-Json
if ($manifestObj.version -ne 1) {
    throw "Unsupported manifest version: $($manifestObj.version)"
}
$manifestFiles = @($manifestObj.files)
if ($manifestFiles.Count -eq 0) {
    throw "Manifest files list is empty."
}
$allowedSystemDlls = @($manifestObj.allowed_system_dlls)

# Validate all dll-dynamic pins up front before touching any output directory.
$dynamicPins = @{}
foreach ($entry in $manifestFiles) {
    if ($entry.kind -eq "dll-dynamic") {
        $pinProp = $entry.PSObject.Properties["sha256_pin"]
        $pinVal = if ($null -ne $pinProp) { $pinProp.Value } else { $null }
        $dynamicPins[$entry.path] = Assert-ValidPin -EntryPath $entry.path -PinValue $pinVal
    }
}

$outFull = Resolve-RepoPath $OutDir
$runtimeDir = Join-Path $outFull "runtime"
$ortOutDir = Join-Path $runtimeDir "ort"
$presetsOutDir = Join-Path $outFull "presets"
$licensesOutDir = Join-Path $outFull "licenses"
New-Item -ItemType Directory -Force -Path $runtimeDir, $ortOutDir, $presetsOutDir, $licensesOutDir | Out-Null

$stagedHashes = [ordered]@{}
$stagedDllNames = New-Object System.Collections.Generic.HashSet[string]([System.StringComparer]::OrdinalIgnoreCase)
$stagedDllPaths = New-Object System.Collections.Generic.List[string]

function Record-StagedFile([string]$ManifestPath, [string]$DestPath) {
    $item = Get-Item -LiteralPath $DestPath
    $hash = Get-FileSha256 $DestPath
    $stagedHashes[$ManifestPath] = [ordered]@{
        sha256     = $hash
        size_bytes = [long]$item.Length
    }
    if ($DestPath.EndsWith(".dll", [System.StringComparison]::OrdinalIgnoreCase)) {
        [void]$stagedDllNames.Add($item.Name)
        $stagedDllPaths.Add($DestPath)
    }
    return $hash
}

# --- 2. Resolve LibRaw route B ---
$effectiveCodecBin = if (-not [string]::IsNullOrWhiteSpace($CodecBin)) {
    Resolve-RepoPath $CodecBin
} elseif (-not [string]::IsNullOrWhiteSpace($env:CODEC_BIN)) {
    Resolve-RepoPath $env:CODEC_BIN
} else {
    ""
}

$effectiveLibRawDir = if (-not [string]::IsNullOrWhiteSpace($LibRawDir)) {
    Resolve-RepoPath $LibRawDir
} elseif (-not [string]::IsNullOrWhiteSpace($env:LIBRAW_DIR)) {
    Resolve-RepoPath $env:LIBRAW_DIR
} else {
    Build-LibRawRouteB -BuildDir (Resolve-RepoPath $LibRawBuildDir) -InstallDir (Resolve-RepoPath $LibRawInstallDir) -CodecBinDir $effectiveCodecBin
}

if (-not (Test-Path -LiteralPath $effectiveLibRawDir -PathType Container)) {
    throw "LIBRAW_DIR does not exist: $effectiveLibRawDir"
}
if ($env:GITHUB_ENV -and (Test-Path -LiteralPath $env:GITHUB_ENV)) {
    "LIBRAW_DIR=$effectiveLibRawDir" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
}

$librawBinDir = if (Test-Path -LiteralPath (Join-Path $effectiveLibRawDir "bin") -PathType Container) {
    Join-Path $effectiveLibRawDir "bin"
} else {
    $effectiveLibRawDir
}

# --- 3. Stage dll-import entries (LibRaw, codec DLLs, MSVC CRT app-local) ---
$crtResolved = $null
foreach ($entry in ($manifestFiles | Where-Object { $_.kind -eq "dll-import" })) {
    $relPath = $entry.path
    $fileName = [System.IO.Path]::GetFileName($relPath)
    $srcSpec = [string]$entry.source
    $srcFile = $null

    if ($srcSpec.StartsWith('$LIBRAW_DIR/')) {
        $cand = Join-Path $librawBinDir $fileName
        if (-not (Test-Path -LiteralPath $cand -PathType Leaf)) {
            throw "Missing required LibRaw DLL '$fileName' in $librawBinDir (source: $srcSpec)"
        }
        $srcFile = $cand
    } elseif ($srcSpec.StartsWith('$CODEC_BIN/')) {
        $searchDir = if (-not [string]::IsNullOrWhiteSpace($effectiveCodecBin)) { $effectiveCodecBin } else { $librawBinDir }
        $cand = Join-Path $searchDir $fileName
        if (-not (Test-Path -LiteralPath $cand -PathType Leaf)) {
            throw "Missing required codec DLL '$fileName' in $searchDir (source: $srcSpec)"
        }
        $srcFile = $cand
    } elseif ($srcSpec.StartsWith('$VCToolsRedistDir/')) {
        if ($null -eq $crtResolved) {
            $crtResolved = Resolve-CrtDirectory -ExplicitDir $CrtDir
        }
        $cand = Join-Path $crtResolved $fileName
        if (-not (Test-Path -LiteralPath $cand -PathType Leaf)) {
            throw "Missing required MSVC CRT DLL '$fileName' in $crtResolved (source: $srcSpec)"
        }
        $srcFile = $cand
    } else {
        throw "Unsupported dll-import source '$srcSpec' for $relPath"
    }

    $dest = Join-Path $runtimeDir $relPath
    $destParent = Split-Path -Parent $dest
    if ($destParent) { New-Item -ItemType Directory -Force -Path $destParent | Out-Null }
    Copy-Item -Force -LiteralPath $srcFile -Destination $dest
    $h = Record-StagedFile -ManifestPath $relPath -DestPath $dest
    Write-Host "Staged $relPath ($h)"
}

# --- 4. Stage dll-dynamic entries (ORT / DirectML) with mandatory SHA-256 pin verification ---
$effectiveOrtDir = if (-not [string]::IsNullOrWhiteSpace($OrtDir)) {
    Resolve-RepoPath $OrtDir
} elseif (-not [string]::IsNullOrWhiteSpace($env:ORT_STAGE_DIR)) {
    Resolve-RepoPath $env:ORT_STAGE_DIR
} else {
    ""
}

foreach ($entry in ($manifestFiles | Where-Object { $_.kind -eq "dll-dynamic" })) {
    $relPath = $entry.path
    $fileName = [System.IO.Path]::GetFileName($relPath)
    $expectedPin = $dynamicPins[$relPath]
    $srcFile = $null

    if (-not [string]::IsNullOrWhiteSpace($effectiveOrtDir)) {
        $candDirect = Join-Path $effectiveOrtDir $fileName
        $candNested = Join-Path $effectiveOrtDir $relPath
        if (Test-Path -LiteralPath $candDirect -PathType Leaf) {
            $srcFile = $candDirect
        } elseif (Test-Path -LiteralPath $candNested -PathType Leaf) {
            $srcFile = $candNested
        } else {
            throw "Missing required runtime DLL '$fileName' for $relPath in $effectiveOrtDir"
        }
    } else {
        $srcFile = Fetch-NuGetDll -SourceSpec ([string]$entry.source) -DllName $fileName -CacheRoot (Resolve-RepoPath $OrtCacheDir)
    }

    $dest = Join-Path $runtimeDir $relPath
    $destParent = Split-Path -Parent $dest
    if ($destParent) { New-Item -ItemType Directory -Force -Path $destParent | Out-Null }
    Copy-Item -Force -LiteralPath $srcFile -Destination $dest

    $actualHash = Get-FileSha256 $dest
    if ($actualHash -ne $expectedPin) {
        Remove-Item -Force -LiteralPath $dest
        throw "SHA-256 pin mismatch for ${relPath}: got $actualHash, expected $expectedPin"
    }
    [void](Record-StagedFile -ManifestPath $relPath -DestPath $dest)
    Write-Host "Staged $relPath (pin verified: $actualHash)"
}

# --- 5. Verify & stage data assets (lensfun, samples, model lock, presets, notices) ---
$lensfunFull = Resolve-RepoPath $LensfunDir
if (-not (Test-Path -LiteralPath $lensfunFull -PathType Container)) {
    throw "Missing lensfun directory: $lensfunFull"
}
$lensfunXmls = @(Get-ChildItem -LiteralPath $lensfunFull -Filter "*.xml" -File)
if ($lensfunXmls.Count -eq 0 -or
    -not (Test-Path -LiteralPath (Join-Path $lensfunFull "LICENSE.txt") -PathType Leaf) -or
    -not (Test-Path -LiteralPath (Join-Path $lensfunFull "ATTRIBUTION.md") -PathType Leaf)) {
    throw "Incomplete lensfun database in $lensfunFull (expected *.xml, LICENSE.txt, ATTRIBUTION.md)"
}

$samplesFull = Resolve-RepoPath $SamplesDir
if (-not (Test-Path -LiteralPath (Join-Path $samplesFull "manifest.json") -PathType Leaf) -or
    -not (Test-Path -LiteralPath (Join-Path $samplesFull "LICENSE") -PathType Leaf)) {
    throw "Incomplete samples directory in $samplesFull (expected manifest.json and LICENSE)"
}

$modelLockFull = Resolve-RepoPath $ModelLock
if (-not (Test-Path -LiteralPath $modelLockFull -PathType Leaf)) {
    throw "Missing model lock file: $modelLockFull"
}
$null = Get-Content -LiteralPath $modelLockFull -Raw | ConvertFrom-Json
[void](Record-StagedFile -ManifestPath "resources/models/models.lock.json" -DestPath $modelLockFull)

$presetsSrcFull = Resolve-RepoPath $PresetsDir
if (-not (Test-Path -LiteralPath $presetsSrcFull -PathType Container)) {
    throw "Missing presets source directory: $presetsSrcFull"
}
Get-ChildItem -LiteralPath $presetsOutDir -Force | Remove-Item -Recurse -Force
Copy-Item -Path (Join-Path $presetsSrcFull "*") -Destination $presetsOutDir -Recurse -Force -ErrorAction SilentlyContinue
if (-not (Get-ChildItem -LiteralPath $presetsOutDir -Force | Select-Object -First 1)) {
    New-Item -ItemType File -Force -Path (Join-Path $presetsOutDir ".gitkeep") | Out-Null
}

Get-ChildItem -LiteralPath $licensesOutDir -Force | Remove-Item -Recurse -Force
if (-not [string]::IsNullOrWhiteSpace($NoticesDir)) {
    $noticesSrcFull = Resolve-RepoPath $NoticesDir
    if (-not (Test-Path -LiteralPath $noticesSrcFull -PathType Container)) {
        throw "Notices directory not found: $noticesSrcFull"
    }
    Copy-Item -Path (Join-Path $noticesSrcFull "*") -Destination $licensesOutDir -Recurse -Force
} else {
    Write-Host "Generating third-party notices into $licensesOutDir"
    & cargo run -p notices --locked -- generate --out-dir $licensesOutDir
    if ($LASTEXITCODE -ne 0) {
        throw "notices generate failed (exit $LASTEXITCODE)"
    }
}
foreach ($reqNotice in @(
    "THIRD_PARTY_NOTICES.html",
    "THIRD_PARTY_NOTICES.txt",
    "notices.json",
    "texts",
    "LibRaw/SOURCE-OFFER.txt",
    "LibRaw/REPLACE_DLL.md"
)) {
    $p = Join-Path $licensesOutDir $reqNotice
    if (-not (Test-Path -LiteralPath $p)) {
        throw "Missing required D07 notice artefact in ${licensesOutDir}: $reqNotice"
    }
}

# --- 6. Verify actual PE DLL dependencies against manifest + allowed_system_dlls ---
if (-not $SkipDepCheck) {
    $unresolved = New-Object System.Collections.Generic.List[string]
    foreach ($dllPath in $stagedDllPaths) {
        $dllName = [System.IO.Path]::GetFileName($dllPath)
        $imports = Get-PeImportedDlls -DllPath $dllPath
        foreach ($dep in $imports) {
            if ($dllName -ieq "libraw.dll" -and ($dep -imatch '^vcomp' -or $dep -imatch '^jasper')) {
                $unresolved.Add("$dllName -> $dep (disallowed by ADR-011 / REQ-F01-12)")
                continue
            }
            if ($stagedDllNames.Contains($dep)) {
                continue
            }
            if (Test-AllowedSystemDll -DepName $dep -AllowPatterns $allowedSystemDlls) {
                continue
            }
            $unresolved.Add("$dllName -> $dep (not in bundle manifest or allowed_system_dlls)")
        }
    }
    if ($unresolved.Count -gt 0) {
        throw "Unresolved or disallowed DLL dependencies:`n  $($unresolved -join "`n  ")"
    }
    Write-Host "Dependency check passed for $($stagedDllPaths.Count) staged DLLs."
}

# --- 7. Write stage-hashes.json for check-bundle.ps1 ---
$hashesPath = if (-not [string]::IsNullOrWhiteSpace($HashesOut)) {
    Resolve-RepoPath $HashesOut
} else {
    Join-Path $runtimeDir "stage-hashes.json"
}
$hashesParent = Split-Path -Parent $hashesPath
if ($hashesParent) { New-Item -ItemType Directory -Force -Path $hashesParent | Out-Null }

$report = [ordered]@{
    manifest_version = $manifestObj.version
    staged_at_utc    = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    files            = $stagedHashes
}
$jsonText = ($report | ConvertTo-Json -Depth 5) + "`n"
[System.IO.File]::WriteAllText($hashesPath, $jsonText, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Staged runtime complete; wrote hashes to $hashesPath"
