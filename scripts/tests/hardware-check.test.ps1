# Runs hardware-check.ps1 against a stand-in for the tool. Touches no hardware.
# Run:  powershell -ExecutionPolicy Bypass -File scripts\tests\hardware-check.test.ps1

$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot '..\hardware-check.ps1'
$shell = (Get-Process -Id $PID).Path
$folder = Join-Path ([IO.Path]::GetTempPath()) ('hardware-check-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $folder | Out-Null

# The stand-in notes what it was asked, and answers as the variables say.
$standIn = Join-Path $folder 'alienfan-cli.cmd'
Set-Content -LiteralPath $standIn -Encoding ASCII -Value @'
@echo off
echo %*>> "%~dp0calls.txt"
echo AlienFan-CLI v10.2.0
echo Supported hardware (1) detected, %STANDIN_FANS% fans, 2 sensors, 5 power states, G-Mode, TCC, XMP.
echo Fan CPU 0 RPM: 2400
echo %STANDIN_CPU%: %STANDIN_DEGREES%
echo %STANDIN_OTHER%
echo Power mode: %STANDIN_MODE%
echo G-mode is Off
'@
$stream = [IO.File]::OpenRead($standIn)
$hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '')
$stream.Dispose()

$failures = 0
function Test-Case([string]$name, [string]$mode, [string]$degrees, [int]$fans, [string]$expected, [int]$expectedExit,
    [string]$givenHash = $hash, [string]$other = 'ESIF sensor 0: 40', [string]$cpu = 'CPU Internal Thermistor',
    [string]$tool = $standIn, [string]$table = '', [string]$oldApp = '') {
    $env:STANDIN_TABLE = $table
    $env:STANDIN_OLD_APP = $oldApp
    $env:STANDIN_CPU = $cpu
    $env:STANDIN_OTHER = $other
    $env:STANDIN_MODE = $mode
    $env:STANDIN_DEGREES = $degrees
    $env:STANDIN_FANS = $fans
    $calls = Join-Path $folder 'calls.txt'
    Remove-Item -LiteralPath $calls -ErrorAction SilentlyContinue
    Get-ChildItem -LiteralPath $folder -Filter 'alien-hardware-check-*.txt' | Remove-Item
    $said = @(& $shell -NoProfile -ExecutionPolicy Bypass -File $script -Rehearsal -ToolPath $tool -StandInSha256 $givenHash -OutputFolder $folder)
    $exit = $LASTEXITCODE
    $report = Get-Content -Raw -LiteralPath (Get-ChildItem -LiteralPath $folder -Filter 'alien-hardware-check-*.txt').FullName
    $sent = @()
    if (Test-Path -LiteralPath $calls) { $sent = @(Get-Content -LiteralPath $calls) }
    $written = @($sent -split ' ' | Where-Object { $_ -match '^(set|unlock|toggle|dump)' })
    $private = $report -match [regex]::Escape($env:USERNAME)
    # Only a check that started tells to reopen the old app, and only a finished one says DONE.
    $reopen = 'You are done with this check\. Open the old AlienFan app again now\.'
    $told = if ($sent.Count) { $report -match $reopen -and $report -match 'tick "Restore power mode"' }
        else { $report -notmatch 'Open the old AlienFan app' -and $report -notmatch 'tick "Restore power mode"' }
    $done = $said[-1] -like 'DONE.*'
    $passed = $exit -eq $expectedExit -and $report -match [regex]::Escape($expected) -and $told -and
        $done -eq ($expectedExit -eq 0) -and $written.Count -eq 0 -and -not $private
    if ($passed) { Write-Host "ok   $name" }
    else {
        Write-Host "FAIL $name (exit $exit, $($sent.Count) calls)"
        Write-Host $report
        $script:failures++
    }
    return , $sent
}

$sent = Test-Case 'a normal computer finishes' 'Level 160 (a0)' 54 4 'All read-only checks finished.' 0
if ($sent[0] -ne 'getpower') { Write-Host "FAIL the first call was '$($sent[0])'"; $failures++ } else { Write-Host 'ok   getpower comes first' }

$sent = Test-Case 'Manual mode stops at once' 'Manual (0)' 54 4 'Manual mode' 1
if ($sent.Count -ne 1) { Write-Host "FAIL $($sent.Count) calls in Manual mode"; $failures++ } else { Write-Host 'ok   nothing follows the first call' }

$null = Test-Case 'an unreadable mode stops' 'broken' 54 4 'the power mode could not be read' 1
$null = Test-Case '85 degrees stops' 'Level 160 (a0)' 85 4 'a temperature reached 85 C' 1
$null = Test-Case 'two fans stop' 'Level 160 (a0)' 54 2 'does not report 4 fans' 1
$sent = Test-Case 'a tool with another hash is not run' 'Level 160 (a0)' 54 4 'runs only the stand-in' 1 'AAAA'
if ($sent.Count -ne 0) { Write-Host 'FAIL a tool with the wrong hash ran'; $failures++ } else { Write-Host 'ok   it was never started' }

$usual = 'Level 160 (a0)'
$finished = 'All read-only checks finished.'
foreach ($nonsense in '830835595', '151', '-41', '99999999999999999999999') {
    $null = Test-Case "an impossible $nonsense is noted and passed over" $usual 54 4 "Impossible value from 'ESIF sensor 0': $nonsense" 0 -other "ESIF sensor 0: $nonsense"
}
$null = Test-Case '150 is real heat' $usual 54 4 "150 C on 'ESIF sensor 0'" 1 -other 'ESIF sensor 0: 150'
$null = Test-Case 'heat on another sensor stops and names it' $usual 54 4 "85 C on 'ESIF sensor 0'" 1 -other 'ESIF sensor 0: 85'
$null = Test-Case 'a processor with only nonsense stops' $usual '830835595' 4 'no processor sensor gave a believable temperature' 1
$null = Test-Case 'an unread processor stops' $usual '-1' 4 'no processor sensor gave a believable temperature' 1
$null = Test-Case 'no processor sensor stops' $usual 54 4 'no processor sensor gave a believable temperature' 1 -cpu 'Board'
$null = Test-Case 'a processor known by its model is enough' $usual 54 4 $finished 0 -cpu 'I9 13900HX'

$sent = Test-Case 'the old app running stops before the check' $usual 54 4 'STOP: Close the old app (tray icon, Exit), then run this again.' 1 -oldApp 'yes'
if ($sent.Count -ne 0) { Write-Host 'FAIL the tool ran beside the old app'; $failures++ } else { Write-Host 'ok   it was never started beside the old app' }
$null = Test-Case 'a full stop as the tool path is named' $usual 54 4 "'.' was given as the tool" 1 -tool '.'
$null = Test-Case 'another file name is refused' $usual 54 4 'is not the full path of alienfan-cli.exe' 1 -tool (Join-Path $folder 'other.exe')
$null = Test-Case 'a missing tool names where it looked' $usual 54 4 "missing\alienfan-cli.cmd'" 1 -tool (Join-Path $folder 'missing\alienfan-cli.cmd')
$null = Test-Case 'an error after an entry ends the table' $usual 54 4 '2 -> 0xA1' 0 -table '160,161'
$null = Test-Case 'an error before any entry stops' $usual 54 4 'STOP: unexpected error: Generic failure' 1 -table '50,51'

# A result file that cannot be written must not hide the outcome or the reminder.
$env:STANDIN_MODE = 'Level 160 (a0)'
$env:STANDIN_DEGREES = 54
$env:STANDIN_FANS = 4
$env:STANDIN_CPU = 'CPU Internal Thermistor'
$env:STANDIN_OTHER = 'ESIF sensor 0: 40'
$env:STANDIN_TABLE = ''
$env:STANDIN_OLD_APP = ''
$said = & $shell -NoProfile -ExecutionPolicy Bypass -File $script -Rehearsal -ToolPath $standIn -StandInSha256 $hash -OutputFolder (Join-Path $folder 'missing') 6>&1 | Out-String
if ($said -match 'All read-only checks finished' -and $said -match 'Open the old AlienFan app again now' -and
    $said -match 'could not be written') { Write-Host 'ok   a blocked result folder hides nothing' }
else { Write-Host 'FAIL a blocked result folder'; Write-Host $said; $failures++ }

Remove-Item -LiteralPath $folder -Recurse -Force
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
