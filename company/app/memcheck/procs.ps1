# Memory of the programs a test started: the engine and everything under it, and the test's own Edge.
# Usage: procs.ps1 <out folder>. The folder holds engine.pid, edge.dir (the --user-data-dir of the Edge) and
# renderer.pid (written by ident.js: the process that shows the page).
param([string]$Out)
$enginePid = [int](Get-Content "$Out/engine.pid")
$edgeDir = (Get-Content "$Out/edge.dir").Trim()
$rend = 0; if (Test-Path "$Out/renderer.pid") { $rend = [int](Get-Content "$Out/renderer.pid") }
$all = Get-CimInstance Win32_Process
$byParent = @{}
foreach ($p in $all) { if (-not $byParent.ContainsKey([int]$p.ParentProcessId)) { $byParent[[int]$p.ParentProcessId] = @() }; $byParent[[int]$p.ParentProcessId] += $p }
$rows = @()
function Walk($pid0) {
  foreach ($c in $byParent[[int]$pid0]) {
    $cmd = if ($c.CommandLine) { ($c.CommandLine -replace '\s+', ' ') } else { '' }
    $script:rows += [pscustomobject]@{ pid = $c.ProcessId; role = "child:$($c.Name)"; ws = $c.WorkingSetSize; priv = $c.PrivatePageCount; cmd = $cmd.Substring(0, [Math]::Min(200, $cmd.Length)) }
    Walk $c.ProcessId
  }
}
$e = $all | ? { $_.ProcessId -eq $enginePid }
if ($e) { $rows += [pscustomobject]@{ pid = $e.ProcessId; role = 'engine'; ws = $e.WorkingSetSize; priv = $e.PrivatePageCount; cmd = '' }; Walk $enginePid }
foreach ($p in ($all | ? { $_.CommandLine -and $_.CommandLine.Contains($edgeDir) })) {
  $type = if ($p.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'browser' }
  $sub = if ($p.CommandLine -match '--utility-sub-type=([A-Za-z.]+)') { $Matches[1] } else { '' }
  if ($type -eq 'renderer') { if ($p.ProcessId -eq $rend) { $type = 'PAGE-renderer' } else { $type = 'other-renderer' } }
  $rows += [pscustomobject]@{ pid = $p.ProcessId; role = "edge:$type"; ws = $p.WorkingSetSize; priv = $p.PrivatePageCount; cmd = $sub }
}
$rows | ConvertTo-Json -Compress
