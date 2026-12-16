# Writes build-info.json (REQ-F01-02/12): route, seconds, DLL name/size, exports, dependents.
# UNTESTED on Windows. Requires dumpbin on PATH (ilammy/msvc-dev-cmd).
param([string]$Root, [string]$Route, [double]$Seconds, [string]$Out)
$dll = Get-ChildItem "$Root\bin" -Filter *.dll | Where-Object { $_.Name -match 'raw' } | Select-Object -First 1
$lib = Get-ChildItem "$Root\lib" -Filter *.lib | Where-Object { $_.Name -match 'raw' } | Select-Object -First 1
$exports = (& dumpbin /exports $dll.FullName | Select-String -Pattern '\blibraw_\w+' -AllMatches).Matches.Value | Sort-Object -Unique
$deps = (& dumpbin /dependents $dll.FullName | Select-String -Pattern '^\s+\S+\.dll\s*$').Line | ForEach-Object { $_.Trim() }
$all = Get-ChildItem "$Root\bin" -Filter *.dll
@{
  route = $Route; seconds = $Seconds; dll = $dll.Name; dll_bytes = $dll.Length; lib = $lib.Name
  total_dll_bytes = ($all | Measure-Object Length -Sum).Sum; dll_files = @($all.Name)
  libraw_exports = @($exports).Count; dependents = @($deps)
  image = "$env:ImageOS $env:ImageVersion"
} | ConvertTo-Json -Depth 4 | Set-Content $Out
