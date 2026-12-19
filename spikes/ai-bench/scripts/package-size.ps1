# SPEC-F03 REQ-F03-10 / AC-F03-10 (TC-PERF-SPKAI-003):
# Measure distribution component sizes (ORT + DirectML DLLs, ONNX fp32/fp16 models)
# and compare runtime DLL total against NFR-021 (installer <= 150 MB excluding AI models).
param(
    [string]$OrtDir = ".cache/ort",
    [string]$ModelDir = ".cache/models/onnx",
    [string]$JsonOut = "",
    [double]$BudgetMb = 150.0,
    [switch]$RequireModels
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $OrtDir -PathType Container)) {
    throw "TC-PERF-SPKAI-003: OrtDir not found: $OrtDir"
}

$requiredDlls = @("onnxruntime.dll", "DirectML.dll")
foreach ($dll in $requiredDlls) {
    $p = Join-Path $OrtDir $dll
    if (-not (Test-Path -LiteralPath $p -PathType Leaf)) {
        throw "TC-PERF-SPKAI-003: required runtime DLL missing: $p"
    }
}

function Get-FileEntry([System.IO.FileInfo]$f) {
    $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    [pscustomobject][ordered]@{
        name   = $f.Name
        bytes  = [int64]$f.Length
        mib    = [math]::Round($f.Length / 1MB, 3)
        sha256 = $hash
    }
}

$dllFiles = @(Get-ChildItem -LiteralPath $OrtDir -Filter "*.dll" -File | Sort-Object Name)
$dllEntries = @($dllFiles | ForEach-Object { Get-FileEntry $_ })
$runtimeTotalBytes = [int64](($dllFiles | Measure-Object Length -Sum).Sum)
$runtimeTotalMb = [math]::Round($runtimeTotalBytes / 1000000.0, 3)
$runtimeTotalMib = [math]::Round($runtimeTotalBytes / 1MB, 3)
$budgetBytes = [int64]($BudgetMb * 1000000.0)
$budgetPct = [math]::Round(($runtimeTotalBytes / $budgetBytes) * 100.0, 2)
$withinBudget = $runtimeTotalBytes -le $budgetBytes

$fp32Entries = @()
$fp16Entries = @()
if (Test-Path -LiteralPath $ModelDir -PathType Container) {
    $fp32Files = @(Get-ChildItem -LiteralPath $ModelDir -Filter "*.fp32.onnx" -File | Sort-Object Name)
    $fp16Files = @(Get-ChildItem -LiteralPath $ModelDir -Filter "*.fp16.onnx" -File | Sort-Object Name)
    $fp32Entries = @($fp32Files | ForEach-Object { Get-FileEntry $_ })
    $fp16Entries = @($fp16Files | ForEach-Object { Get-FileEntry $_ })
} elseif ($RequireModels) {
    throw "TC-PERF-SPKAI-003: ModelDir not found: $ModelDir"
}

if ($RequireModels -and ($fp32Entries.Count -eq 0 -or $fp16Entries.Count -eq 0)) {
    throw "TC-PERF-SPKAI-003: expected both *.fp32.onnx and *.fp16.onnx in $ModelDir (found fp32=$($fp32Entries.Count), fp16=$($fp16Entries.Count))"
}

$fp32TotalBytes = [int64](($fp32Entries | Measure-Object -Property bytes -Sum).Sum)
$fp16TotalBytes = [int64](($fp16Entries | Measure-Object -Property bytes -Sum).Sum)

Write-Output "=== SPEC-F03 Package Size Report (TC-PERF-SPKAI-003 / NFR-021) ==="
Write-Output "-- Runtime DLLs ($OrtDir) --"
foreach ($e in $dllEntries) {
    Write-Output ("{0,-45} {1,12:N0} bytes ({2,7:N3} MiB)" -f $e.name, $e.bytes, $e.mib)
}
Write-Output ("Runtime DLLs total: {0:N0} bytes ({1:N3} MiB / {2:N3} MB = {3:N2}% of {4:N0} MB NFR-021 budget)" -f `
    $runtimeTotalBytes, $runtimeTotalMib, $runtimeTotalMb, $budgetPct, $BudgetMb)

if ($fp32Entries.Count -gt 0 -or $fp16Entries.Count -gt 0) {
    Write-Output "-- AI Models (lazy-downloaded, excluded from NFR-021 installer budget) --"
    foreach ($e in ($fp32Entries + $fp16Entries)) {
        Write-Output ("{0,-45} {1,12:N0} bytes ({2,7:N3} MiB)" -f $e.name, $e.bytes, $e.mib)
    }
    Write-Output ("Models fp32 total:  {0:N0} bytes ({1:N3} MiB)" -f $fp32TotalBytes, [math]::Round($fp32TotalBytes / 1MB, 3))
    Write-Output ("Models fp16 total:  {0:N0} bytes ({1:N3} MiB)" -f $fp16TotalBytes, [math]::Round($fp16TotalBytes / 1MB, 3))
} else {
    Write-Output "Models: skipped (no *.onnx files in $ModelDir)"
}

$report = [ordered]@{
    tc_id                  = "TC-PERF-SPKAI-003"
    spec                   = "SPEC-F03"
    nfr_budget_mb          = $BudgetMb
    runtime_dlls           = $dllEntries
    runtime_total_bytes    = $runtimeTotalBytes
    runtime_total_mb       = $runtimeTotalMb
    runtime_total_mib      = $runtimeTotalMib
    budget_pct             = $budgetPct
    within_budget          = $withinBudget
    models_fp32            = $fp32Entries
    models_fp32_total_bytes = $fp32TotalBytes
    models_fp32_total_mib  = [math]::Round($fp32TotalBytes / 1MB, 3)
    models_fp16            = $fp16Entries
    models_fp16_total_bytes = $fp16TotalBytes
    models_fp16_total_mib  = [math]::Round($fp16TotalBytes / 1MB, 3)
}

if ($JsonOut) {
    $parent = Split-Path -Parent $JsonOut
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    $json = $report | ConvertTo-Json -Depth 5
    [System.IO.File]::WriteAllText($JsonOut, $json + "`n", [System.Text.UTF8Encoding]::new($false))
}

if (-not $withinBudget) {
    throw "TC-PERF-SPKAI-003 FAIL: runtime DLLs ($runtimeTotalMb MB) exceed NFR-021 budget ($BudgetMb MB)"
}
