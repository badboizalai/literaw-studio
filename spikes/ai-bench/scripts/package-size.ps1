# SPEC-F03 REQ-F03-10: distribution component sizes vs NFR-021 (installer <= 150 MB excluding AI models). UNTESTED on Windows.
param([string]$OrtDir = ".cache/ort", [string]$ModelDir = ".cache/models/onnx")
$rows = @(Get-ChildItem $OrtDir -Filter *.dll) + @(Get-ChildItem $ModelDir -Filter *.onnx)
$rows | ForEach-Object { "{0,-45} {1,12:N0} bytes" -f $_.Name, $_.Length }
"Runtime DLLs total: {0:N0} bytes" -f ((Get-ChildItem $OrtDir -Filter *.dll | Measure-Object Length -Sum).Sum)
