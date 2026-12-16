# SPEC-F03: fetch ORT DirectML + DirectML redistributable from NuGet, verify sha256, lay out DLLs. UNTESTED on Windows.
param([string]$Version = "1.24.4", [string]$Out = ".cache/ort", [string]$DmlVersion = "1.15.4")
$ErrorActionPreference = "Stop"
$pins = @{
  "microsoft.ml.onnxruntime.directml.1.24.4" = "57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681"
  "microsoft.ai.directml.1.15.4"             = "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9"
}
New-Item -ItemType Directory -Force $Out | Out-Null
$tmp = New-Item -ItemType Directory -Force (Join-Path ([IO.Path]::GetTempPath()) "ortfetch")
foreach ($p in @(@("microsoft.ml.onnxruntime.directml", $Version), @("microsoft.ai.directml", $DmlVersion))) {
  $key = "$($p[0]).$($p[1])"; $f = Join-Path $tmp "$key.zip"
  Invoke-WebRequest "https://api.nuget.org/v3-flatcontainer/$($p[0])/$($p[1])/$key.nupkg" -OutFile $f
  $h = (Get-FileHash $f -Algorithm SHA256).Hash.ToLower()
  if ($pins.ContainsKey($key) -and $pins[$key] -ne $h) { throw "sha256 mismatch for $key ($h)" }
  Expand-Archive $f (Join-Path $tmp $key) -Force
}
Copy-Item "$tmp/microsoft.ml.onnxruntime.directml.$Version/runtimes/win-x64/native/onnxruntime*.dll" $Out
Copy-Item "$tmp/microsoft.ai.directml.$DmlVersion/bin/x64-win/DirectML.dll" $Out
Get-ChildItem $Out | Select-Object Name, Length
