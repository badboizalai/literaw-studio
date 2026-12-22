# T-U01-01 spike: đo RAM idle + thời gian tương tác đầu của shell rỗng (WebView2 trên Windows).
# Cách dùng (PowerShell, máy Windows):  .\idle_ram.ps1 -Exe <đường dẫn literaw-app.exe release> [-Runs 3] [-IdleSeconds 60]
# Cold = xóa thư mục user-data WebView2 trước khi chạy; warm = chạy lại với cache còn nguyên.
# Đo: thời gian từ Start-Process đến khi cửa sổ chính có tiêu đề "LiteRAW Studio" (proxy, KHÔNG phải tương tác thật),
#     working set tổng (literaw-app + msedgewebview2 thuộc app.literaw.studio) sau IdleSeconds giây không thao tác.
# Không đo CPU idle và không đo cold thật (cần reboot); ghi rõ trong verification.md.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Runs = 3,
  [int]$IdleSeconds = 60,
  [string]$Out = 'idle_ram.result.json'
)

$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$Identifier = 'app.literaw.studio'
$UserData = Join-Path $env:LOCALAPPDATA $Identifier

function Get-AppProcs {
  # WebView2 con của app: command line chứa thư mục user-data theo identifier của app.
  $wv = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -like "*$Identifier*" } |
    ForEach-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }
  $app = Get-Process -Name 'literaw-app' -ErrorAction SilentlyContinue
  @($app) + @($wv) | Where-Object { $_ }
}

function Stop-AppProcs {
  Get-AppProcs | Stop-Process -Force -ErrorAction SilentlyContinue
  for ($i = 0; $i -lt 50 -and (Get-AppProcs); $i++) { Start-Sleep -Milliseconds 200 }
}

function Invoke-Run([string]$Kind) {
  Stop-AppProcs
  if ($Kind -eq 'cold' -and (Test-Path $UserData)) { Remove-Item $UserData -Recurse -Force }

  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process -FilePath $Exe -PassThru
  # WaitForInputIdle trả về gần như tức thì khi chưa có cửa sổ nên không dùng làm mốc; mốc = cửa sổ có tiêu đề app.
  $interactive = $false
  while ($sw.ElapsedMilliseconds -lt 30000) {
    $p.Refresh()
    if ($p.MainWindowTitle -eq 'LiteRAW Studio') { $interactive = $true; break }
    Start-Sleep -Milliseconds 10
  }
  $firstMs = $sw.ElapsedMilliseconds

  Start-Sleep -Seconds $IdleSeconds
  $procs = @(Get-AppProcs)
  $wsMb = [math]::Round((($procs | Measure-Object -Property WorkingSet64 -Sum).Sum) / 1MB, 1)

  $result = [ordered]@{
    kind                  = $Kind
    window_visible_ms     = $firstMs
    window_visible_ok     = $interactive
    idle_seconds          = $IdleSeconds
    working_set_total_mb  = $wsMb
    process_count         = $procs.Count
  }
  Stop-AppProcs
  [pscustomobject]$result
}

$wv2Key = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$wv2 = try { (Get-ItemProperty $wv2Key -ErrorAction Stop).pv } catch { 'unknown' }
$os = Get-CimInstance Win32_OperatingSystem
$cs = Get-CimInstance Win32_ComputerSystem

$results = @()
for ($i = 0; $i -lt $Runs; $i++) { $results += Invoke-Run 'cold' }
for ($i = 0; $i -lt $Runs; $i++) { $results += Invoke-Run 'warm' }

$report = [ordered]@{
  tc            = 'TC-PERF-SHELL-BASELINE'
  exe           = $Exe
  exe_sha256    = (Get-FileHash $Exe -Algorithm SHA256).Hash
  os            = $os.Caption
  os_build      = $os.BuildNumber
  cpu           = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
  ram_gb        = [math]::Round($cs.TotalPhysicalMemory / 1GB, 1)
  webview2_ver  = $wv2
  runs          = $results
}
$report | ConvertTo-Json -Depth 5 | Set-Content -Path $Out -Encoding utf8
$report | ConvertTo-Json -Depth 5
