# SPEC-F03: fetch ORT DirectML + DirectML redistributable from NuGet, verify sha256, lay out DLLs.
param([string]$Version = "1.24.4", [string]$Out = ".cache/ort", [string]$DmlVersion = "1.15.4")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$pins = @{
  "microsoft.ml.onnxruntime.directml.1.24.4" = "57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681"
  "microsoft.ai.directml.1.15.4"             = "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9"
}
New-Item -ItemType Directory -Force $Out | Out-Null
$tmp = Join-Path ([IO.Path]::GetTempPath()) "ortfetch"
New-Item -ItemType Directory -Force $tmp | Out-Null
foreach ($p in @(@("microsoft.ml.onnxruntime.directml", $Version), @("microsoft.ai.directml", $DmlVersion))) {
  $key = "$($p[0]).$($p[1])"
  $f = Join-Path $tmp "$key.zip"
  $extractDir = Join-Path $tmp $key
  if (-not (Test-Path $f)) {
    Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/$($p[0])/$($p[1])/$key.nupkg" -OutFile $f
  }
  $h = (Get-FileHash $f -Algorithm SHA256).Hash.ToLower()
  if ($pins.ContainsKey($key) -and $pins[$key] -ne $h) {
    Remove-Item -Force $f
    throw "sha256 mismatch for $key ($h)"
  }
  if (Test-Path $extractDir) { Remove-Item -Recurse -Force $extractDir }
  Expand-Archive -Path $f -DestinationPath $extractDir -Force
}
Copy-Item -Force "$tmp/microsoft.ml.onnxruntime.directml.$Version/runtimes/win-x64/native/onnxruntime*.dll" $Out
Copy-Item -Force "$tmp/microsoft.ai.directml.$DmlVersion/bin/x64-win/DirectML.dll" $Out
Get-ChildItem $Out | Select-Object Name, Length
