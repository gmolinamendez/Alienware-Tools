# Installs and removes the built setup program for real, on a build computer only. It starts none
# of the packaged programs: a silent setup never opens the app.
# Run after package.ps1:  powershell -ExecutionPolicy Bypass -File scripts\package\test-setup.ps1

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
# It installs into Program Files and removes settings, so never on somebody's computer.
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'this test runs on the build computer only.' }
. (Join-Path $PSScriptRoot 'common.ps1')

$work = (Resolve-Path (Join-Path $PSScriptRoot '..\..\target\package')).Path
$stage = Join-Path $work 'Alienware Tools'
$setup = Join-Path $work 'alienware-tools-setup.exe'
$installed = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Alienware Tools'
$uninstaller = Join-Path $installed 'unins000.exe'
$settings = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Alienware Tools'
$shortcut = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'Alienware Tools (preview).lnk'
$log = Join-Path $work 'setup.log'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`""

$failures = 0
function Test-That([string]$name, [bool]$holds) {
    if ($holds) { Write-Host "ok   $name"; return }
    Write-Host "FAIL $name"
    if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 40 | Write-Host }
    $script:failures++
}
function Invoke-Program([string]$program, [string[]]$arguments) {
    $run = Start-Process -FilePath $program -ArgumentList $arguments -PassThru
    $null = $run.Handle
    if (-not $run.WaitForExit(180000)) { throw "$program did not end." }
    return $run.ExitCode
}
# The uninstaller hands over to a copy of itself, so its end is seen in the folder.
function Uninstall {
    $code = Invoke-Program $uninstaller $quiet
    for ($i = 0; $i -lt 60 -and $code -eq 0 -and (Test-Path -LiteralPath $uninstaller); $i++) { Start-Sleep 1 }
    return $code
}
function Invoke-PackageScript([string]$name) {
    $ErrorActionPreference = 'Continue'
    'n' | powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $stage $name) *> $null
    return $LASTEXITCODE
}
function Get-Entries {
    $keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
    @(Get-ItemProperty -Path $keys -ErrorAction SilentlyContinue | Where-Object {
            $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like 'Alienware Tools*'
        }).Count
}
function Test-Installed([string]$name) {
    $expected = 'alienware-tools.exe', 'alienfan-cli.exe', 'alienrgb-cli.exe', 'LICENSE', 'README.txt', 'THIRD-PARTY-NOTICES.txt'
    $found = @(Get-ChildItem -LiteralPath $installed -Force | ForEach-Object { $_.Name } | Where-Object { $_ -notlike 'unins*' })
    $same = @(Compare-Object ($expected | Sort-Object) ($found | Sort-Object)).Count -eq 0
    foreach ($file in $expected) {
        $same = $same -and (Get-Sha256 (Join-Path $installed $file)) -eq (Get-Sha256 (Join-Path $stage $file))
    }
    Test-That "${name}: the files are those of the checked folder" $same
    $target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    Test-That "${name}: the Start menu opens it" ((Test-Path -LiteralPath $shortcut) -and
        $target -eq (Join-Path $installed 'alienware-tools.exe'))
    Test-That "${name}: one entry in Windows Settings" ((Get-Entries) -eq 1)
}
function Test-Removed([string]$name) {
    Write-Host "after ${name}: folder $(Test-Path -LiteralPath $installed), shortcut $(Test-Path -LiteralPath $shortcut), entries $(Get-Entries)"
    Test-That "${name}: nothing is left of the program" (-not (Test-Path -LiteralPath $installed) -and
        -not (Test-Path -LiteralPath $shortcut) -and (Get-Entries) -eq 0)
}

Test-That 'a fresh install works' ((Invoke-Program $setup $quiet) -eq 0)
Test-Installed 'fresh install'
New-Item -ItemType Directory -Force -Path $settings | Out-Null
Set-Content -LiteralPath (Join-Path $settings 'settings.json') -Value '{}'
Test-That 'it installs over itself' ((Invoke-Program $setup $quiet) -eq 0)
Test-Installed 'second install'
Test-That 'install.ps1 keeps off a setup copy' ((Invoke-PackageScript 'install.ps1') -ne 0)
Test-That 'uninstall.ps1 keeps off a setup copy' ((Invoke-PackageScript 'uninstall.ps1') -ne 0)
Test-Installed 'after the scripts'

# A renamed copy of ping stands for a tool that is running.
$dummy = Join-Path $work 'alienfan-cli.exe'
Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $dummy
$running = Start-Process -FilePath $dummy -ArgumentList '-n 600 127.0.0.1' -WindowStyle Hidden -PassThru
Test-That 'setup refuses while a tool runs' ((Invoke-Program $setup $quiet) -ne 0)
$null = Invoke-Program $uninstaller $quiet
Start-Sleep 5
Test-Installed 'uninstall while a tool runs'
Test-That 'the running tool was not ended' (-not $running.HasExited)

# As the app updates itself, without /REOPEN so that nothing is started.
$update = $quiet + '/UPDATE'
Test-That 'an update gives up on a tool that does not end' ((Invoke-Program $setup $update) -ne 0 -and -not $running.HasExited)
Test-Installed 'after the refused update'
Stop-Process -Id $running.Id -Force
$running.WaitForExit()
$running = Start-Process -FilePath $dummy -ArgumentList '-n 15 127.0.0.1' -WindowStyle Hidden -PassThru
Test-That 'an update waits for a tool to end' ((Invoke-Program $setup $update) -eq 0 -and $running.HasExited)
Test-Installed 'update'
# What the app leaves behind goes with an uninstall.
New-Item -ItemType Directory -Path (Join-Path $installed 'update') | Out-Null
Set-Content -LiteralPath (Join-Path $installed 'update\alienware-tools-setup.exe') -Value 'made-up'

Test-That 'it uninstalls' ((Uninstall) -eq 0)
Test-Removed 'uninstall'
Test-That 'the settings are kept when nobody is asked' (Test-Path -LiteralPath (Join-Path $settings 'settings.json'))

Test-That 'the script copy installs' ((Invoke-PackageScript 'install.ps1') -eq 0)
Test-That 'setup installs over the script copy' ((Invoke-Program $setup $quiet) -eq 0)
Test-Installed 'over the script copy'
Test-That 'it uninstalls after that' ((Uninstall) -eq 0)
Test-Removed 'uninstall after the script copy'

$elsewhere = Join-Path $work 'elsewhere'
Test-That 'another folder is refused' ((Invoke-Program $setup ($quiet + "/DIR=`"$elsewhere`"")) -ne 0 -and
    -not (Test-Path -LiteralPath $elsewhere) -and -not (Test-Path -LiteralPath $installed))
New-Item -ItemType Directory -Force -Path $elsewhere | Out-Null
& (Join-Path $env:SystemRoot 'System32\cmd.exe') /c mklink /J $installed $elsewhere | Out-Null
Test-That 'a junction at the install folder is refused' ((Invoke-Program $setup $quiet) -ne 0 -and
    @(Get-ChildItem -LiteralPath $elsewhere -Force).Count -eq 0 -and (Get-Entries) -eq 0)
[IO.Directory]::Delete($installed)

Test-That 'the app was never started' (-not (Get-Process -Name 'alienware-tools' -ErrorAction SilentlyContinue))
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
