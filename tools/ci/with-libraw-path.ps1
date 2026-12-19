<#
.SYNOPSIS
  Runs a command with LibRaw's bin/ directory prepended to PATH on Windows.
.DESCRIPTION
  Resolves the LibRaw root from -LibRawDir, $env:LIBRAW_PREBUILT, or $env:LIBRAW_DIR
  (matching contracts/raw-sys-build.md §1, §3).
  Compatible with Windows PowerShell 5.1 and PowerShell 7 (pwsh).
.EXAMPLE
  ./tools/ci/with-libraw-path.ps1 -- target\release\examples\decode_report.exe --version
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$LibRawDir = "",

    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Command
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Strip leading '--' if passed literally
if ($null -ne $Command -and $Command.Count -gt 0 -and $Command[0] -eq "--") {
    if ($Command.Count -gt 1) {
        $Command = $Command[1..($Command.Count - 1)]
    } else {
        $Command = @()
    }
}

if ($null -eq $Command -or $Command.Count -eq 0) {
    throw "Usage: with-libraw-path.ps1 [-LibRawDir <dir>] -- <executable> [args...]"
}

$resolvedRoot = $LibRawDir
if (-not $resolvedRoot) { $resolvedRoot = $env:LIBRAW_PREBUILT }
if (-not $resolvedRoot) { $resolvedRoot = $env:LIBRAW_DIR }
if (-not $resolvedRoot) {
    throw "Neither -LibRawDir, LIBRAW_PREBUILT, nor LIBRAW_DIR is set."
}

$binDir = Join-Path $resolvedRoot "bin"
if (-not (Test-Path -LiteralPath $binDir)) {
    throw "LibRaw bin directory not found: $binDir"
}

$exe = $Command[0]
$cmdArgs = if ($Command.Count -gt 1) { $Command[1..($Command.Count - 1)] } else { @() }

$oldPath = $env:PATH
try {
    $env:PATH = "$binDir;$oldPath"
    & $exe @cmdArgs
    $code = $LASTEXITCODE
} finally {
    $env:PATH = $oldPath
}

if ($null -ne $code) {
    exit $code
}
exit 0
