# Runs the engine's tests on Windows: run-tests.ps1 [-exe path] [-filter "names"] [-limit seconds]
# GStreamer must be in C:\gstreamer. The shared terminal tests are small shell scripts; the functions below, put in this
# test machine's PowerShell profile, let Windows' own shell run them.
param([string]$exe = "C:\dl\engine-tests.exe", [string]$filter = "", [int]$limit = 480, [int]$threads = 4)
New-Item -ItemType Directory -Force (Split-Path $profile.CurrentUserAllHosts) | Out-Null
@'
function read($name) { Set-Variable -Scope Global $name ([Console]::In.ReadLine()) }
function printf($format, $value) { [Console]::Write($format.Replace('%s', "$value")) }
function stty { }
'@ | Set-Content $profile.CurrentUserAllHosts
$env:PATH = "C:\gstreamer\bin;$env:PATH"
$env:GST_PLUGIN_PATH = "C:\gstreamer\lib\gstreamer-1.0"
Set-Location (Split-Path $exe)
# Windows' clock starts at 0 with the computer, and tests wind it back up to 151 s.
while ([Environment]::TickCount -ge 0 -and [Environment]::TickCount -lt 180000) { Start-Sleep 2 }
$arguments = @(); if ($filter) { $arguments += $filter.Split(" ") }; $arguments += "--test-threads", "$threads"
$run = Start-Process $exe -ArgumentList $arguments -RedirectStandardOutput out.txt -RedirectStandardError err.txt -PassThru -WindowStyle Hidden
$null = $run.Handle
if ($run.WaitForExit($limit * 1000)) { "exit $($run.ExitCode)"; exit $run.ExitCode }
"still running after $limit s: stopped"; Stop-Process -Id $run.Id -Force; exit 1
