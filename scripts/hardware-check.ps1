# FIRST, in the old AlienFan app, in this order:
#   1. Settings: untick "Restore power mode".
#   2. "Power mode": choose Level 160.
#   3. Close the app with Exit.
# THEN right-click Start, open "Terminal (Admin)" and run:
#   powershell -ExecutionPolicy Bypass -File "$HOME\Downloads\hardware-check.ps1"
#
# Read-only checks: steps 1 to 3 of docs/architecture/hardware-test-plan.md. It takes two to three
# minutes, changes no fan, power or light setting, and writes one text file on the Desktop.

[CmdletBinding()]
param(
    # Where the old app's tools are.
    [string]$ToolPath = (Join-Path $env:LOCALAPPDATA 'Alien Tools\alienfan-cli.exe'),
    # Where the result file goes.
    [string]$OutputFolder = [Environment]::GetFolderPath('Desktop'),
    # For tests only: a stand-in tool, short waits, and nothing else on the computer is read.
    [switch]$Rehearsal,
    [string]$StandInSha256
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

# alienfan-cli.exe of the official release 10.2.1.
$ReleaseSha256 = '533B2366E13217E3347D5163C21EAF91A4F2295FD5EDFB33CFF33AFE006C3456'
# The only words the tool is ever given. None of them writes anything.
$ReadCommands = @('rpm', 'maxrpm', 'getfans', 'getfans=raw', 'temp', 'getpower', 'gmode', 'gettcc', 'getxmp')
$PowerModeLine = '^Power mode: .+ \((?<raw>[0-9a-fA-F]+)\)$'
$TooHot = 85
# A value outside this range is no temperature: some sensors report nonsense.
$LowestPossible = -40
$HighestPossible = 150
$ProcessorName = '\bCPU\b|\bI[3579]\b|Ryzen|\bCore(\(TM\))? Ultra\b'
$impossibleSensors = @{}
$SlowestAllowedMs = 5000
$Reopen = 'You are done with this check. Open the old AlienFan app again now.'
$Restore = 'In it you can then tick "Restore power mode" and pick your own mode again, if you want to.'

# Not Get-FileHash: it is missing when this shell was started from PowerShell 7.
function Get-Sha256([string]$path) {
    $stream = [System.IO.File]::OpenRead($path)
    try { return [System.BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '') }
    finally { $stream.Dispose() }
}

$report = New-Object System.Collections.Generic.List[string]

function Add-Line([string]$text) { $report.Add($text) }

function Show-Step([string]$text) {
    Write-Host $text
    Add-Line ''
    Add-Line "== $text"
}

function Stop-Check([string]$reason) { throw "STOP: $reason" }

# Error texts can carry paths, and paths carry the user name.
function Hide-Private([string]$text) {
    foreach ($private in @($env:USERPROFILE, $env:USERNAME, $env:COMPUTERNAME)) {
        if ($private) { $text = $text -ireplace [regex]::Escape($private), '(removed)' }
    }
    return $text
}

# Runs the tool once and returns its output and how long it took.
function Invoke-Tool([string[]]$commands) {
    foreach ($command in $commands) {
        if ($ReadCommands -notcontains $command) { Stop-Check "refused to send '$command' to the tool." }
    }
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $script:Tool
    $start.Arguments = $commands -join ' '
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $process = [System.Diagnostics.Process]::Start($start)
    $output = $process.StandardOutput.ReadToEndAsync()
    if (-not $process.WaitForExit($SlowestAllowedMs)) {
        $process.Kill()
        # Until it has gone, the copy it runs from cannot be deleted.
        $null = $process.WaitForExit(5000)
        Stop-Check 'the tool did not answer within 5 seconds.'
    }
    $clock.Stop()
    if ($process.ExitCode -ne 0) { Stop-Check "the tool crashed (exit code $($process.ExitCode))." }
    $script:ToolSeconds += $process.TotalProcessorTime.TotalSeconds
    $lines = @($output.Result -split "`r?`n" | Where-Object { $_ -ne '' })
    foreach ($line in $lines) {
        if ($line -match 'Hardware not compatible\.|Power mode error\.|Unknown command') { Stop-Check "the tool said: $line" }
    }
    return [pscustomobject]@{ Lines = $lines; Milliseconds = [int]$clock.ElapsedMilliseconds }
}

# The sensor and value of a temperature line, or nothing for any other line.
function Get-Sensor([string]$line) {
    if ($line -match '^(Fan|Power mode)' -or $line -notmatch '^(?<name>[^:]+): (?<value>-?\d+)$') { return }
    $degrees = [long]0
    # A number too long even for [long] is impossible too.
    $possible = [long]::TryParse($Matches.value, [ref]$degrees) -and
        $degrees -ge $LowestPossible -and $degrees -le $HighestPossible
    return [pscustomobject]@{ Name = $Matches.name; Value = $Matches.value; Degrees = $degrees; Possible = $possible }
}

# Notes an impossible value once for each sensor, and stops on real heat.
function Assert-Temperature($sensor) {
    if (-not $sensor.Possible) {
        if (-not $impossibleSensors.ContainsKey($sensor.Name)) {
            $impossibleSensors[$sensor.Name] = $true
            Add-Line "Impossible value from '$($sensor.Name)': $($sensor.Value). It is no temperature and is ignored."
        }
    }
    elseif ($sensor.Degrees -ge $TooHot) {
        Stop-Check "a temperature reached $($sensor.Degrees) C on '$($sensor.Name)'. Let the computer cool down."
    }
}

# Without a believable processor temperature the computer cannot be watched.
function Assert-ProcessorSeen($lines) {
    $sensors = @($lines | ForEach-Object { Get-Sensor $_ })
    $processors = @($sensors | Where-Object { $_.Name -match $ProcessorName -and $_.Possible -and $_.Degrees -gt 0 })
    if ($processors.Count -eq 0) {
        $seen = @($sensors | ForEach-Object { "'$($_.Name)' $($_.Value)" }) -join ', '
        Stop-Check "no processor sensor gave a believable temperature. Sensors: $seen"
    }
}

# Stops on anything that makes it unsafe to go on.
function Assert-Safe($lines) {
    foreach ($line in $lines) {
        if ($line -like 'Power mode:*') {
            if ($line -notmatch $PowerModeLine) { Stop-Check 'the power mode could not be read.' }
            if ([Convert]::ToInt32($Matches.raw, 16) -eq 0) { Stop-Check 'the computer is in Manual mode, so nothing controls the fans.' }
        }
        elseif ($line -eq 'G-mode is On') { Stop-Check 'G-Mode is on. Turn it off with the G-Mode key on the keyboard.' }
        else {
            $sensor = Get-Sensor $line
            if ($sensor) { Assert-Temperature $sensor }
        }
    }
}

function Read-Safely([string[]]$commands) {
    $result = Invoke-Tool $commands
    Assert-Safe $result.Lines
    if ($commands -contains 'temp') { Assert-ProcessorSeen $result.Lines }
    return $result
}

function Add-Timings([string]$what, [int[]]$times) {
    $sorted = @($times | Sort-Object)
    $at = { param($share) $sorted[[Math]::Min($sorted.Count - 1, [int][Math]::Floor($share * $sorted.Count))] }
    Add-Line ("{0}: {1} runs, min {2} ms, median {3} ms, p95 {4} ms, max {5} ms" -f $what, $sorted.Count, $sorted[0], (& $at 0.5), (& $at 0.95), $sorted[-1])
}

# One entry of the firmware's table. A rehearsal takes it from a list instead.
function Get-TableValue($awcc, [int]$position) {
    if ($Rehearsal) {
        $values = @($env:STANDIN_TABLE -split ',')
        if ($position -ge $values.Count) { throw 'Generic failure' }
        return [int]$values[$position]
    }
    return (Invoke-CimMethod -InputObject $awcc -MethodName Thermal_Information -Arguments @{ arg2 = [uint32](3 + 256 * $position) } -OperationTimeoutSec 5).argr
}

# The index of each power mode, asked the way the tool asks it. Reads only.
function Add-PowerModeTable {
    $awcc = $null
    if (-not $Rehearsal) {
        $awcc = Get-CimInstance -Namespace root\WMI -ClassName AWCCWmiMethodFunction -OperationTimeoutSec 5 | Select-Object -First 1
        if ($null -eq $awcc) { Stop-Check 'the power mode table could not be read.' }
    }
    Add-Line 'Power mode index -> ID'
    Add-Line '0 -> 0x00 (Manual)'
    $index = 1
    for ($i = 0; $i -lt 64; $i++) {
        # Some firmware fails past its last entry instead of answering.
        try { $value = Get-TableValue $awcc $i }
        catch {
            if ($index -eq 1) { throw }
            break
        }
        if ($null -eq $value -or $value -eq 0 -or $value -eq -1 -or $value -eq [uint32]::MaxValue) { break }
        if ($value -ge 0xA0 -and $value -lt 0x100) {
            Add-Line ('{0} -> 0x{1:X2}' -f $index, $value)
            $index++
        }
    }
}

function Add-LastPowerStage {
    $saved = Get-ItemProperty -Path 'HKCU:\SOFTWARE\Alienfan' -Name LastPowerStage -ErrorAction SilentlyContinue
    if ($null -eq $saved) { Add-Line 'LastPowerStage: not set (means Manual)' }
    else { Add-Line "LastPowerStage: $($saved.LastPowerStage) (byte 0 = $($saved.LastPowerStage -band 0xFF))" }
}

function Test-Start {
    Show-Step 'Step 1 of 3: what this computer has (about 30 seconds)'
    $first = Read-Safely @('getpower')
    if (-not ($first.Lines -match $PowerModeLine)) { Stop-Check 'the power mode could not be read.' }
    $banner = @($first.Lines -match '^Supported hardware \(')
    if ($banner.Count -eq 0) { Stop-Check 'the tool does not support this computer.' }
    Add-Line $banner[0]
    Add-Line @($first.Lines -match '^Power mode: ')[0]
    if ($banner[0] -notmatch ' 4 fans,') { Stop-Check 'the tool does not report 4 fans, so this plan does not fit.' }

    Add-Line "First run: $($first.Milliseconds) ms"
    # With no command the tool probes the hardware and prints its help.
    Add-Timings 'Probe' @(1..$script:Runs | ForEach-Object { (Invoke-Tool @()).Milliseconds })

    $script:Snapshot = @('rpm', 'maxrpm', 'getfans', 'getfans=raw', 'temp', 'getpower', 'gmode')
    if ($banner[0] -match ', TCC') { $script:Snapshot += 'gettcc' }
    if ($banner[0] -match ', XMP') { $script:Snapshot += 'getxmp' }
    $reads = @(1..$script:Runs | ForEach-Object { Read-Safely $script:Snapshot })
    Add-Timings 'Full reading' @($reads | ForEach-Object { $_.Milliseconds })
    Add-Line 'One full reading:'
    $reads[0].Lines | Where-Object { $_ -match '^(Fan|Power mode|G-mode|Current )|^[^:]+: -?\d+$' } | ForEach-Object { Add-Line "  $_" }

    if (-not $Rehearsal -or $env:STANDIN_TABLE) { Add-PowerModeTable }
    if (-not $Rehearsal) { Add-LastPowerStage }
    Add-Line 'Lighting tool: not run by this script.'
}

# Asking wakes the graphics card. It gets the same time limit as the tool.
function Get-GpuTemperature([string]$query) {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $query
    $start.Arguments = '--query-gpu=temperature.gpu --format=csv,noheader'
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $process = [System.Diagnostics.Process]::Start($start)
    $output = $process.StandardOutput.ReadToEndAsync()
    if (-not $process.WaitForExit($SlowestAllowedMs)) {
        $process.Kill()
        $null = $process.WaitForExit(5000)
        return '--'
    }
    return $output.Result.Trim()
}

function Test-SleepingGpu {
    Show-Step 'Step 2 of 3: temperatures while the graphics card sleeps (about 30 seconds)'
    Write-Host '  Close games and video, and unplug external screens.'
    Start-Sleep -Seconds $script:GpuSleepSeconds
    foreach ($number in 1..3) {
        Add-Line "Sleeping reading ${number}:"
        (Read-Safely @('temp')).Lines | Where-Object { $_ -match '^[^:]+: -?\d+$' } | ForEach-Object { Add-Line "  $_" }
        Start-Sleep -Seconds $script:GpuGapSeconds
    }
    $query = Join-Path ([Environment]::GetFolderPath('Windows')) 'System32\nvidia-smi.exe'
    if ($Rehearsal -or -not (Test-Path -LiteralPath $query)) {
        Add-Line 'Awake reading: skipped, nvidia-smi was not used.'
        return
    }
    Add-Line "Graphics card woken: $(Get-GpuTemperature $query) C by nvidia-smi"
    (Read-Safely @('temp')).Lines | Where-Object { $_ -match '^[^:]+: -?\d+$' } | ForEach-Object { Add-Line "  $_" }
}

function Get-WmiSeconds {
    if ($Rehearsal) { return 0 }
    $sum = (Get-Process -Name WmiPrvSE -ErrorAction SilentlyContinue | Measure-Object -Property CPU -Sum)
    if ($null -eq $sum -or $null -eq $sum.Sum) { return 0 }
    return $sum.Sum
}

# Reads at a fixed interval and records what that costs, as a share of one processor.
function Measure-Polling([int]$everySeconds, [int]$polls) {
    $script:ToolSeconds = 0
    $wmi = Get-WmiSeconds
    $own = (Get-Process -Id $PID).CPU
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    foreach ($poll in 1..$polls) {
        $taken = (Read-Safely $script:Snapshot).Milliseconds
        $rest = $everySeconds * $script:Second - $taken
        if ($rest -gt 0) { Start-Sleep -Milliseconds $rest } else { Add-Line "Poll $poll took longer than the interval." }
    }
    $used = $script:ToolSeconds + ((Get-WmiSeconds) - $wmi) + ((Get-Process -Id $PID).CPU - $own)
    $share = 100 * $used / $clock.Elapsed.TotalSeconds / [Environment]::ProcessorCount
    Add-Line ('Every {0} s, {1} readings: {2:N2} % of the processor' -f $everySeconds, $polls, $share)
}

function Test-Cost {
    Show-Step 'Step 3 of 3: what reading costs (about one minute)'
    $before = Get-WmiSeconds
    Start-Sleep -Seconds $script:IdleSeconds
    Add-Line ('WMI while idle: {0:N2} s of processor time in {1} s' -f ((Get-WmiSeconds) - $before), $script:IdleSeconds)
    Measure-Polling 5 $script:SlowPolls
    Measure-Polling 2 $script:FastPolls
}

# Refuses to go on unless the tool is exactly the released one, and returns the copy to run.
function Open-Tool {
    # Anything typed after the script name arrives here, even a full stop.
    $name = if ($Rehearsal) { 'alienfan-cli.cmd' } else { 'alienfan-cli.exe' }
    if ($ToolPath -notmatch '^[A-Za-z]:[\\/]' -or (Split-Path -Leaf $ToolPath) -ne $name) {
        Stop-Check "'$ToolPath' was given as the tool, and it is not the full path of alienfan-cli.exe. Type nothing after the script name."
    }
    if (-not (Test-Path -LiteralPath $ToolPath -PathType Leaf)) { Stop-Check "alienfan-cli.exe was not found at '$ToolPath'." }
    if ($Rehearsal) {
        $hash = Get-Sha256 (Resolve-Path -LiteralPath $ToolPath).ProviderPath
        if ($hash -eq $ReleaseSha256 -or $hash -ne $StandInSha256) { Stop-Check 'a rehearsal runs only the stand-in it was given.' }
        return $ToolPath
    }
    # A copy in a folder only administrators can write, so that nothing can swap the tool or put a
    # library beside it while it runs.
    $script:WorkFolder = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) ('alien-check-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $script:WorkFolder | Out-Null
    $copy = Join-Path $script:WorkFolder 'alienfan-cli.exe'
    Copy-Item -LiteralPath $ToolPath -Destination $copy
    if ((Get-Sha256 $copy) -ne $ReleaseSha256) {
        Stop-Check 'alienfan-cli.exe is not the file of release 10.2.1. It was not run.'
    }
    return $copy
}

function Assert-Ready {
    $close = 'Close the old app (tray icon, Exit), then run this again.'
    if ($Rehearsal) {
        if ($env:STANDIN_OLD_APP) { Stop-Check $close }
        return
    }
    $me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        Stop-Check 'this window is not an administrator window. See the two lines at the top of the script.'
    }
    if (Get-Process -Name 'alienfan-gui' -ErrorAction SilentlyContinue) {
        Stop-Check $close
    }
}

$script:WorkFolder = $null
$script:ToolSeconds = 0
# A rehearsal keeps the order of the calls and shortens the waits.
$script:Second = if ($Rehearsal) { 1 } else { 1000 }
$script:Runs = if ($Rehearsal) { 2 } else { 20 }
$script:GpuSleepSeconds = if ($Rehearsal) { 0 } else { 15 }
$script:GpuGapSeconds = if ($Rehearsal) { 0 } else { 5 }
$script:IdleSeconds = if ($Rehearsal) { 0 } else { 10 }
$script:SlowPolls = if ($Rehearsal) { 2 } else { 6 }
$script:FastPolls = if ($Rehearsal) { 2 } else { 10 }

# What stays if the script is stopped with Ctrl+C.
$outcome = 'STOP: the check was interrupted.'
$failed = $true
$started = $false
try {
    Add-Line 'Alienware read-only hardware check'
    Add-Line "Date: $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
    Assert-Ready
    $script:Tool = Open-Tool
    $started = $true
    Test-Start
    Test-SleepingGpu
    Test-Cost
    $outcome = 'All read-only checks finished.'
    $failed = $false
}
catch {
    $outcome = "$($_.Exception.Message)"
    if ($outcome -notlike 'STOP:*') { $outcome = "STOP: unexpected error: $outcome" }
}
finally {
    # Said first, so that a result file that cannot be written hides none of it.
    $outcome = Hide-Private $outcome
    Write-Host ''
    Write-Host $outcome
    # A check that never started leaves the old app as it was.
    if ($started) {
        Write-Host $Reopen -ForegroundColor Yellow
        Write-Host $Restore
    }
    if ($script:WorkFolder) {
        Remove-Item -LiteralPath $script:WorkFolder -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $script:WorkFolder) {
            $left = "The copied tool could not be deleted. Delete this folder yourself: $script:WorkFolder"
            Write-Host $left
            Add-Line $left
        }
    }

    Add-Line ''
    Add-Line $outcome
    if ($started) {
        Add-Line $Reopen
        Add-Line $Restore
    }
    $text = Hide-Private ($report -join "`r`n")
    $file = Join-Path $OutputFolder ("alien-hardware-check-{0}.txt" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
    try {
        Set-Content -LiteralPath $file -Value $text -Encoding UTF8
        Write-Host "Results: $file"
    }
    catch {
        Write-Host 'The result file could not be written. The results follow:'
        Write-Host $text
    }
    if (-not $failed) { Write-Host 'DONE. Type nothing else. You can close this window.' }
}
if ($failed) { exit 1 }
