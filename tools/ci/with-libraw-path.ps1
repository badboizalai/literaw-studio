# Usage: with-libraw-path.ps1 -- <exe> [args...]
# Prepends $env:LIBRAW_DIR\bin (route A/B) to PATH so the loader finds libraw.dll (build.rs never copies DLLs).
# UNTESTED on Windows (SPEC-F01: no Windows runner available when written).
$sep = [Array]::IndexOf($args, '--')
$cmd = if ($sep -ge 0) { $args[($sep + 1)..($args.Count - 1)] } else { $args }
if ($env:LIBRAW_DIR) { $env:PATH = "$env:LIBRAW_DIR\bin;$env:PATH" }
if ($env:LIBRAW_PREBUILT) { $env:PATH = "$env:LIBRAW_PREBUILT\bin;$env:PATH" }
& $cmd[0] $cmd[1..($cmd.Count - 1)]
exit $LASTEXITCODE
