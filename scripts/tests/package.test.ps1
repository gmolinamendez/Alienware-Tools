# Tries install.ps1 and uninstall.ps1 on a made-up package in a temporary folder. Starts no program.
# Run:  powershell -ExecutionPolicy Bypass -File scripts\tests\package.test.ps1

$ErrorActionPreference = 'Stop'
$scripts = Join-Path $PSScriptRoot '..\package'
. (Join-Path $scripts 'common.ps1')
$shell = (Get-Process -Id $PID).Path
$root = Join-Path ([IO.Path]::GetTempPath()) ('package-test-' + [guid]::NewGuid().ToString('N'))
$package = Join-Path $root 'package'
$installed = Join-Path $root 'installed'
$settings = Join-Path $root 'settings'
New-Item -ItemType Directory -Path $package, $settings | Out-Null

foreach ($name in $PackageFiles) { Set-Content -LiteralPath (Join-Path $package $name) -Value "made-up $name" -Encoding ASCII }
foreach ($name in 'install.ps1', 'uninstall.ps1', 'common.ps1') {
    Copy-Item -LiteralPath (Join-Path $scripts $name) -Destination $package -Force
}
# The vendor tools cannot be faked, so the made-up package names its own hashes for them.
$common = Get-Content -Raw -LiteralPath (Join-Path $package 'common.ps1')
foreach ($tool in @($VendorTools.Keys)) {
    $common = $common.Replace($VendorTools[$tool], (Get-Sha256 (Join-Path $package $tool)))
}
Set-Content -LiteralPath (Join-Path $package 'common.ps1') -Value $common -Encoding ASCII
$sums = $PackageFiles | ForEach-Object { "$(Get-Sha256 (Join-Path $package $_))  $_" }
Set-Content -LiteralPath (Join-Path $package 'SHA256SUMS') -Value $sums -Encoding ASCII

$failures = 0
function Test-That([string]$name, [bool]$holds) {
    if ($holds) { Write-Host "ok   $name" } else { Write-Host "FAIL $name"; $script:failures++ }
}
function Invoke-Script([string]$folder, [string]$name, [string[]]$arguments, [string]$answer = '') {
    # A refusal writes to the error stream, which must not stop this script.
    $ErrorActionPreference = 'Continue'
    $answer | & $shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $folder $name) @arguments *> $null
    return $LASTEXITCODE
}

$into = @('-RehearsalFolder', $installed)
Test-That 'a good package installs' ((Invoke-Script $package 'install.ps1' $into) -eq 0 -and
    (Test-Path -LiteralPath (Join-Path $installed 'alienware-tools.exe')))
Test-That 'it can be installed over itself' ((Invoke-Script $package 'install.ps1' $into) -eq 0)

Add-Content -LiteralPath (Join-Path $package 'alienfan-cli.exe') -Value 'changed'
Test-That 'a changed tool is refused' ((Invoke-Script $package 'install.ps1' $into) -ne 0)
Test-That 'the installed copy is untouched' ((Get-Sha256 (Join-Path $installed 'alienfan-cli.exe')) -eq
    ($sums | Where-Object { $_ -like '*  alienfan-cli.exe' }).Substring(0, 64))

$remove = @('-RehearsalFolder', $installed, '-RehearsalSettings', $settings)
Copy-Item -LiteralPath (Join-Path $installed 'uninstall.ps1'), (Join-Path $installed 'common.ps1') -Destination $root
Test-That 'uninstall keeps settings by default' ((Invoke-Script $root 'uninstall.ps1' $remove 'n') -eq 0 -and
    -not (Test-Path -LiteralPath $installed) -and (Test-Path -LiteralPath $settings))
Test-That 'uninstall removes settings when told to' ((Invoke-Script $root 'uninstall.ps1' $remove 'y') -eq 0 -and
    -not (Test-Path -LiteralPath $settings))

# A process standing in the folder, or holding one of its files, must not cost a single file.
function Get-Listing { @(Get-ChildItem -LiteralPath $installed -Recurse -Force | ForEach-Object { $_.Name } | Sort-Object) -join ',' }
foreach ($name in 'uninstall.ps1', 'common.ps1') { Copy-Item -LiteralPath (Join-Path $package $name) -Destination $root -Force }
# The changed tool from above is put back.
Set-Content -LiteralPath (Join-Path $package 'alienfan-cli.exe') -Value 'made-up alienfan-cli.exe' -Encoding ASCII
Test-That 'the package is good again' ((Invoke-Script $package 'install.ps1' $into) -eq 0)
$whole = Get-Listing
$held = [IO.File]::Open((Join-Path $installed 'alienrgb-cli.exe'), 'Open', 'Read', 'Read')
Test-That 'a reinstall over a held file is refused' ((Invoke-Script $package 'install.ps1' $into) -ne 0)
Test-That 'an uninstall over a held file is refused' ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $installed)) -ne 0)
Test-That 'not one file is lost' ((Get-Listing) -eq $whole)
$held.Close()
$standing = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\PING.EXE') -ArgumentList '-n 120 127.0.0.1' -WorkingDirectory $installed -WindowStyle Hidden -PassThru
Test-That 'a reinstall under a standing process is refused' ((Invoke-Script $package 'install.ps1' $into) -ne 0 -and (Get-Listing) -eq $whole)
Stop-Process -Id $standing.Id -Force
$standing.WaitForExit()
Test-That 'it installs once the folder is free' ((Invoke-Script $package 'install.ps1' $into) -eq 0 -and (Get-Listing) -eq $whole)

# A running tool is refused. A renamed copy of ping stands for it, under a name of the test.
$dummy = Join-Path $root 'package-test-tool.exe'
Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $dummy
$other = Join-Path $root 'running'
Copy-Item -LiteralPath $package -Destination $other -Recurse
$common = Get-Content -Raw -LiteralPath (Join-Path $other 'common.ps1')
Set-Content -LiteralPath (Join-Path $other 'common.ps1') -Value ($common.Replace("'alienfan-cli', ", "'package-test-tool', ")) -Encoding ASCII
$sumsNow = $PackageFiles | ForEach-Object { "$(Get-Sha256 (Join-Path $other $_))  $_" }
Set-Content -LiteralPath (Join-Path $other 'SHA256SUMS') -Value $sumsNow -Encoding ASCII
$running = Start-Process -FilePath $dummy -ArgumentList '-n 120 127.0.0.1' -WindowStyle Hidden -PassThru
Test-That 'a running tool is refused' ((Invoke-Script $other 'install.ps1' $into) -ne 0)
Stop-Process -Id $running.Id -Force
$running.WaitForExit()

# A second run finishes what was left, also a folder that was already moved aside.
Copy-Item -LiteralPath $installed -Destination "$installed.old" -Recurse
Test-That 'uninstall removes a leftover folder too' ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $installed)) -eq 0 -and
    -not (Test-Path -LiteralPath $installed) -and -not (Test-Path -LiteralPath "$installed.old"))
Test-That 'running it again is harmless' ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $installed)) -eq 0)

# A junction among the settings is left alone, with what it points to.
$elsewhere = Join-Path $root 'elsewhere'
New-Item -ItemType Directory -Path $settings, $elsewhere -Force | Out-Null
Set-Content -LiteralPath (Join-Path $elsewhere 'keep.txt') -Value 'keep'
Set-Content -LiteralPath (Join-Path $settings 'settings.json') -Value '{}'
& (Join-Path $env:SystemRoot 'System32\cmd.exe') /c mklink /J (Join-Path $settings 'link') $elsewhere | Out-Null
Test-That 'a junction in the settings is skipped' ((Invoke-Script $root 'uninstall.ps1' $remove 'y') -eq 0 -and
    (Test-Path -LiteralPath (Join-Path $elsewhere 'keep.txt')) -and -not (Test-Path -LiteralPath (Join-Path $settings 'settings.json')))
[IO.Directory]::Delete((Join-Path $settings 'link'))

# A junction inside an old copy must not block the next reinstall, and nothing behind it is touched.
Test-That 'it installs before the junction case' ((Invoke-Script $package 'install.ps1' $into) -eq 0)
New-Item -ItemType Directory -Path $elsewhere -Force | Out-Null
Set-Content -LiteralPath (Join-Path $elsewhere 'keep.txt') -Value 'keep'
& (Join-Path $env:SystemRoot 'System32\cmd.exe') /c mklink /J (Join-Path $installed 'link') $elsewhere | Out-Null
Test-That 'a reinstall over a junction works' ((Invoke-Script $package 'install.ps1' $into) -eq 0)
Test-That 'the next reinstall is not blocked' ((Invoke-Script $package 'install.ps1' $into) -eq 0)
Test-That 'what the junction points to is kept' (Test-Path -LiteralPath (Join-Path $elsewhere 'keep.txt'))
Test-That 'uninstall says that something is left' ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $installed)) -ne 0)
foreach ($copy in @(Get-ChildItem -LiteralPath $root -Directory -Filter 'installed.*')) {
    $link = Join-Path $copy.FullName 'link'
    if (Test-Path -LiteralPath $link) { [IO.Directory]::Delete($link) }
}
Test-That 'uninstall removes the rest once the link is gone' ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $installed)) -eq 0 -and
    @(Get-ChildItem -LiteralPath $root -Directory -Filter 'installed*').Count -eq 0)

$wrongShell = Join-Path $env:SystemRoot 'SysWOW64\WindowsPowerShell\v1.0\powershell.exe'
if (Test-Path -LiteralPath $wrongShell) {
    $ErrorActionPreference = 'Continue'
    & $wrongShell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $package 'install.ps1') -RehearsalFolder $installed *> $null
    $refused = $LASTEXITCODE -ne 0
    $ErrorActionPreference = 'Stop'
    Test-That 'a 32-bit PowerShell is refused' ($refused -and -not (Test-Path -LiteralPath $installed))
}

$programFiles = [Environment]::GetFolderPath('ProgramFiles')
$disguised = @("\\?\$programFiles\package-test-never")
$short = Join-Path (Split-Path -Qualifier $programFiles) '\PROGRA~1'
if (Test-Path -LiteralPath $short) { $disguised += Join-Path $short 'package-test-never' }
foreach ($path in $disguised) {
    Test-That "a rehearsal refuses $path" ((Invoke-Script $root 'uninstall.ps1' @('-RehearsalFolder', $path)) -ne 0)
}

[IO.Directory]::Delete($root, $true)
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
