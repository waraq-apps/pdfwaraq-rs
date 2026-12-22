# Time to the first window and memory of a Windows exe, run on the CI runner only.
# Run 1 is the cold start (first start after the files were written), runs 2 and 3 are warm.
# Usage: pwsh measure.ps1 -Exe <path> -Out <file> [-Pdf <path>]
param([Parameter(Mandatory)][string] $Exe, [Parameter(Mandatory)][string] $Out, [string] $Pdf = '')
$ErrorActionPreference = 'Continue'
$lines = @()
function Log($s) { Write-Output $s; $script:lines += $s }
Log "exe: $Exe  size: $((Get-Item $Exe).Length) bytes"
Log "runner: $([Environment]::OSVersion.VersionString), $([Environment]::ProcessorCount) logical cores, $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1MB)) MB RAM"
foreach ($run in 1..3) {
  $kind = if ($run -eq 1) { 'cold' } else { 'warm' }
  $args = @(); if ($Pdf) { $args += $Pdf }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = if ($args.Count) { Start-Process -FilePath $Exe -ArgumentList $args -PassThru } else { Start-Process -FilePath $Exe -PassThru }
  $first = $null
  while ($sw.Elapsed.TotalSeconds -lt 90) {
    $p.Refresh()
    if ($p.HasExited) { break }
    if ($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle) { $first = $sw.ElapsedMilliseconds; break }
    Start-Sleep -Milliseconds 10
  }
  if ($p.HasExited) { Log "run $run ($kind): the program exited with code $($p.ExitCode) after $($sw.ElapsedMilliseconds) ms"; continue }
  if ($null -eq $first) { Log "run $run ($kind): no window within 90 s"; try { $p.Kill() } catch {}; continue }
  Start-Sleep -Seconds 5
  $p.Refresh()
  $ws = [math]::Round($p.WorkingSet64 / 1MB, 1)
  $peak = [math]::Round($p.PeakWorkingSet64 / 1MB, 1)
  $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
  Log "run $run ($kind): first window after $first ms; 5 s later working set $ws MB, peak $peak MB, private $priv MB; title '$($p.MainWindowTitle)'"
  try { $p.Kill() } catch {}
  Start-Sleep -Seconds 2
}
$lines | Set-Content -Path $Out -Encoding utf8
