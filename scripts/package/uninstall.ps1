# Removes Alienware Tools (preview). Run in "Terminal (Admin)". It asks before it removes settings.
# Running it again finishes what an earlier run could not.

[CmdletBinding()]
param(
    # For tests only: remove these folders, without administrator rights or a Start menu entry.
    [string]$RehearsalFolder,
    [string]$RehearsalSettings
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

Assert-SixtyFourBit
$programFiles = [Environment]::GetFolderPath('ProgramFiles')
if ($RehearsalFolder) {
    $destination = Get-LongPath $RehearsalFolder
    $settings = if ($RehearsalSettings) { Get-LongPath $RehearsalSettings } else { $null }
    foreach ($folder in $destination, $settings) {
        if ($folder -and $folder.StartsWith($programFiles, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'a rehearsal never removes anything from Program Files.'
        }
    }
}
else {
    Assert-Administrator
    $destination = Join-Path $programFiles 'Alienware Tools'
    $settings = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Alienware Tools'
}
Assert-NotRunning

$old = "$destination.old"
$new = "$destination.new"
foreach ($folder in $destination, $old, $new) {
    if (Test-Link $folder) { throw "$folder is a link or junction. It was left alone." }
}
Set-Location -LiteralPath $env:SystemRoot
# Moved aside first: if anything is in use, this fails and nothing has been removed.
if (Test-Path -LiteralPath $destination) {
    if ((Test-Path -LiteralPath $old) -and -not (Remove-Tree $old)) {
        throw "$old is left from an earlier run and could not be removed. Close what uses it and run this again."
    }
    Move-Aside $destination $old
}
$complete = $true
foreach ($leftover in $new, $old) {
    if ((Test-Path -LiteralPath $leftover) -and -not (Remove-Tree $leftover)) {
        Write-Host "Some files stay in $leftover. Close what uses them and run uninstall.ps1 again, from there or from the package."
        $complete = $false
    }
}
if (-not $RehearsalFolder) {
    $menu = [Environment]::GetFolderPath('CommonPrograms')
    Remove-Item -LiteralPath (Join-Path $menu 'Alienware Tools (preview).lnk') -ErrorAction SilentlyContinue
}
if ($settings -and (Test-Path -LiteralPath $settings)) {
    if (Test-Link $settings) { Write-Host "$settings is a link or junction. It was left alone." }
    elseif ((Read-Host "Also remove your settings in $settings ? (y/N)") -eq 'y') {
        if (Remove-Tree $settings) { Write-Host 'Settings removed.' }
        else { Write-Host "Not everything in $settings was removed. Delete it yourself if you want to." }
    }
    else { Write-Host 'Settings kept.' }
}
if (-not $complete) { exit 1 }
Write-Host 'Alienware Tools was removed.'
