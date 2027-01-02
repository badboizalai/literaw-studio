# TC-INT-PKG-003: exercise the real NSIS payload on a clean Windows runner (PowerShell 7).
#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Raw,
    [ValidateRange(1, 60)][int]$TimeoutSec = 60
)

$ErrorActionPreference = 'Stop'
$Setup = (Get-Item -LiteralPath $Setup).FullName
$Raw = (Get-Item -LiteralPath $Raw).FullName

function Invoke-SmokeProcess {
    param(
        [string]$Path,
        [string]$Arguments,
        [string]$WorkingDirectory,
        [int]$Seconds,
        [switch]$Capture
    )

    $process = [System.Diagnostics.Process]::new()
    try {
        $process.StartInfo.FileName = $Path
        $process.StartInfo.Arguments = $Arguments
        $process.StartInfo.WorkingDirectory = $WorkingDirectory
        $process.StartInfo.UseShellExecute = $false
        $process.StartInfo.CreateNoWindow = $true
        if ($Capture) {
            $process.StartInfo.RedirectStandardOutput = $true
            $process.StartInfo.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false, $true)
        }

        $timer = [System.Diagnostics.Stopwatch]::StartNew()
        [void]$process.Start()
        if ($Capture) { $stdout = $process.StandardOutput.ReadToEndAsync() }
        $budget = [TimeSpan]::FromSeconds($Seconds)
        $waitMs = [int][Math]::Max(0, [Math]::Floor(($budget - $timer.Elapsed).TotalMilliseconds))
        if (!$process.WaitForExit($waitMs)) {
            $process.Kill($true)
            [void]$process.WaitForExit(5000)
            throw "Timed out after ${Seconds}s running $Path"
        }
        if ($Capture -and !$stdout.IsCompleted) {
            $remaining = $budget - $timer.Elapsed
            if ($remaining.Ticks -le 0 -or !$stdout.Wait($remaining)) {
                throw "Timed out reading stdout from $Path"
            }
        }
        if ($timer.Elapsed -gt $budget) { throw "Timed out after ${Seconds}s running $Path" }

        [pscustomobject]@{
            ExitCode = $process.ExitCode
            Stdout = if ($Capture) { $stdout.GetAwaiter().GetResult() }
        }
    } finally {
        $process.Dispose()
    }
}

# Avoid replacing a real installation when NSIS restores a registered install location.
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\LiteRAW Studio'
$registryPaths = @(
    "HKCU:\$uninstallKey"
    "HKLM:\$uninstallKey"
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\LiteRAW Studio'
)
foreach ($key in $registryPaths) {
    if (Test-Path -LiteralPath $key) { throw "LiteRAW Studio is already installed: $key" }
}

# Inherit SEM_FAILCRITICALERRORS so a missing import fails without a Windows loader dialog.
if (!('LiteRawSmokeErrorMode' -as [type])) {
    Add-Type @'
using System.Runtime.InteropServices;
public static class LiteRawSmokeErrorMode {
    [DllImport("kernel32.dll")]
    public static extern uint SetErrorMode(uint mode);
}
'@
}

$root = Join-Path ([System.IO.Path]::GetTempPath()) ("LiteRAW smoke " + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$install = Join-Path $root 'install'
$app = Join-Path $install 'literaw-studio.exe'
$uninstaller = Join-Path $install 'uninstall.exe'
$dll = Join-Path $install 'libz.dll'
$savedDll = Join-Path $root 'libz.dll'
$smokeArgs = '--smoke-test "' + $Raw + '"'
$previousMode = [LiteRawSmokeErrorMode]::SetErrorMode(1)
try {
    # NSIS consumes /D= through the end of the command line, including spaces.
    $result = Invoke-SmokeProcess $Setup "/S /CURRENTUSER /NOASSOC /D=$install" $root 300
    if ($result.ExitCode -ne 0) { throw "NSIS setup exited $($result.ExitCode)" }
    if (!(Test-Path -LiteralPath $uninstaller -PathType Leaf)) {
        throw 'NSIS setup did not install uninstall.exe'
    }

    $result = Invoke-SmokeProcess $app $smokeArgs $install $TimeoutSec -Capture
    if ($result.ExitCode -ne 0) { throw "Smoke test exited $($result.ExitCode): $($result.Stdout)" }
    if ([string]::IsNullOrWhiteSpace($result.Stdout)) { throw 'Smoke test exited without JSON' }
    $report = ConvertFrom-Json -InputObject $result.Stdout -AsHashtable -NoEnumerate
    if ($report -isnot [System.Collections.IDictionary] -or
        $report.version -isnot [string] -or [string]::IsNullOrWhiteSpace($report.version) -or
        $report.libraw -isnot [System.Collections.IDictionary] -or
        $report.ort -isnot [System.Collections.IDictionary] -or
        $report.ort.cpu -isnot [System.Collections.IDictionary] -or
        $report.libraw.ok -isnot [bool] -or !$report.libraw.ok -or
        $report.ort.cpu.ok -isnot [bool] -or !$report.ort.cpu.ok -or
        $report.libraw.dims -isnot [array] -or $report.libraw.dims.Count -ne 2 -or
        $report.libraw.dims[0] -isnot [long] -or $report.libraw.dims[0] -ne 64 -or
        $report.libraw.dims[1] -isnot [long] -or $report.libraw.dims[1] -ne 48 -or
        $report.elapsed_ms -isnot [long] -or $report.elapsed_ms -lt 0 -or
        $report.elapsed_ms -gt (1000 * $TimeoutSec)) {
        throw "Unexpected smoke JSON: $($result.Stdout)"
    }

    Move-Item -LiteralPath $dll -Destination $savedDll
    try {
        $broken = Invoke-SmokeProcess $app $smokeArgs $install $TimeoutSec -Capture
        if ($broken.ExitCode -eq 0) { throw 'Smoke returned exit 0 with libz.dll missing' }
        $failureCode = $broken.ExitCode
    } catch {
        $cause = $_.Exception.GetBaseException()
        if ($cause -isnot [System.ComponentModel.Win32Exception] -or
            $cause.NativeErrorCode -notin 126, 1157) { throw }
        $failureCode = $cause.NativeErrorCode
    } finally {
        Move-Item -LiteralPath $savedDll -Destination $dll
    }
} finally {
    try {
        if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
            # A copy with _?= lets NSIS exit synchronously and delete the original.
            $copy = Join-Path $root 'uninstall.exe'
            Copy-Item -LiteralPath $uninstaller -Destination $copy
            $result = Invoke-SmokeProcess $copy "/S _?=$install" $root 120
            if ($result.ExitCode -ne 0 -or (Test-Path -LiteralPath $app) -or
                (Test-Path -LiteralPath $uninstaller)) { throw "NSIS uninstall failed in $install" }
        }
        foreach ($key in $registryPaths) {
            if (Test-Path -LiteralPath $key) { throw "Uninstall left a registry key: $key" }
        }
        Remove-Item -LiteralPath $root -Recurse -Force
    } finally {
        [void][LiteRawSmokeErrorMode]::SetErrorMode($previousMode)
    }
}

Write-Output ($report | ConvertTo-Json -Compress -Depth 4)
Write-Host "TC-INT-PKG-003: missing libz.dll failed with code $failureCode; silent uninstall passed."
