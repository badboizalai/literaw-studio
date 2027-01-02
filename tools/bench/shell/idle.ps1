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
    cpu = @($tree | ForEach-Object {
      $id = $_.Id
      $line = "$($processes.Where({ $_.ProcessId -eq $id })[0].CommandLine)"
      # Which WebView2 process: its utility sub-type, else its type, else the browser/host process.
      $type = if ($line -match '--utility-sub-type=(\S+)') { $Matches[1] } elseif ($line -match '--type=(\S+)') { $Matches[1] } else { 'main' }
      @{ id = $id; process = "$($_.ProcessName):$type"; seconds = $_.CPU }
    })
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
  # CPU seconds each process used during the sample, so an over-limit run names the culprit.
  cpuByProcess = @($after.cpu | ForEach-Object {
    $id = $_.id
    $used = $_.seconds - ($before.cpu | Where-Object { $_.id -eq $id }).seconds
    if ($used -gt 0) { "$($_.process)=$used" }
  })
  cpuPercent = 100 * ($after.cpuSeconds - $before.cpuSeconds) / $clock.Elapsed.TotalSeconds / $LogicalCpuCount
} | ConvertTo-Json -Compress
