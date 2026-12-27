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

[IO.Directory]::Delete($root, $true)
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
