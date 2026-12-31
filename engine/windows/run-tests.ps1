# Runs the engine's tests on Windows: run-tests.ps1 [-exe path] [-filter "names"] [-limit seconds]
# GStreamer must be in C:\gstreamer. The shared terminal tests are small shell scripts; the functions below, put in this
# test machine's PowerShell profile, let Windows' own shell run them. So run this with powershell.exe, not pwsh: each has
# a profile of its own.
# Some tests depend on timing, and a slow computer misses it: the failed ones run once more, alone. out.txt and err.txt are
# the first run's; the second one's are again.txt and again-err.txt.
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
function Run-Tests($arguments, $out, $err) {
    $run = Start-Process $exe -ArgumentList $arguments -RedirectStandardOutput $out -RedirectStandardError $err -PassThru -WindowStyle Hidden
    $null = $run.Handle
    if ($run.WaitForExit($limit * 1000)) { return $run.ExitCode }
    Write-Host "still running after $limit s: stopped"; Stop-Process -Id $run.Id -Force; exit 1
}
Remove-Item again.txt, again-err.txt -ErrorAction SilentlyContinue
$arguments = @(); if ($filter) { $arguments += $filter.Split(" ") }; $arguments += "--test-threads", "$threads"
$code = Run-Tests $arguments out.txt err.txt
"exit $code"
if ($code -eq 0) { exit 0 }

# The names are in the last list, between "failures:" and "test result". None: the program itself ended.
$failed = @()
foreach ($line in Get-Content out.txt) {
    if ($line -eq 'failures:') { $failed = @() }
    elseif ($line -match '^    ([\w:]+)$') { $failed += $Matches[1] }
}
# So many are no matter of timing.
if ($failed.Count -eq 0 -or $failed.Count -gt 20) { exit $code }
"failed, now once more, one at a time:"; $failed | ForEach-Object { "    $_" }
$again = Run-Tests ($failed + '--exact', '--test-threads', '1') again.txt again-err.txt
if ($again -eq 0 -and (Select-String again.txt -Pattern "^test result: ok\. $($failed.Count) passed" -Quiet)) {
    "all $($failed.Count) passed at the second try"; exit 0
}
"failed again:"; Select-String again.txt -Pattern '^test (\S+) .*FAILED$' | ForEach-Object { "    $($_.Matches[0].Groups[1].Value)" }
Select-String again-err.txt, again.txt -Pattern 'panicked at' -Context 0, 5 | Select-Object -First 20 | ForEach-Object { $_.Line; $_.Context.PostContext }
exit $code
