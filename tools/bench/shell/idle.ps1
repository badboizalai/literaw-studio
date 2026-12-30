param([int]$AppPid, [int]$LogicalCpuCount)

$ErrorActionPreference = 'Stop'

function Measure-Tree {
  $processes = Get-CimInstance Win32_Process
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add($AppPid)
  for ($index = 0; $index -lt $ids.Count; $index++) {
    $parent = $processes.Where({ $_.ProcessId -eq $ids[$index] })[0]
    # Windows reuses PIDs: a process older than its "parent" is an orphan of a dead process.
    foreach ($child in $processes.Where({ $_.ParentProcessId -eq $ids[$index] -and $_.CreationDate -ge $parent.CreationDate })) {
      if (!$ids.Contains($child.ProcessId)) { $ids.Add($child.ProcessId) }
    }
  }
  $tree = Get-Process -Id $ids -ErrorAction SilentlyContinue
  if ($AppPid -notin $tree.Id -or 'msedgewebview2' -notin $tree.ProcessName) {
    throw 'Expected the LiteRAW process and its WebView2 children'
  }
  @{
    cpuSeconds = ($tree | Measure-Object -Property CPU -Sum).Sum
    workingSetMb = ($tree | Measure-Object -Property WorkingSet64 -Sum).Sum / 1MB
    ids = ($tree.Id | Sort-Object) -join ','
    names = ($tree.ProcessName | Sort-Object) -join ','
  }
}

$before = Measure-Tree
$clock = [System.Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds 5
$after = Measure-Tree
if ($before.ids -ne $after.ids) { throw 'Process tree changed during idle CPU sample' }
@{
  workingSetMb = $before.workingSetMb
  processes = $before.names
  cpuPercent = 100 * ($after.cpuSeconds - $before.cpuSeconds) / $clock.Elapsed.TotalSeconds / $LogicalCpuCount
} | ConvertTo-Json -Compress
