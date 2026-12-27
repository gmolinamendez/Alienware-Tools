# Removes Alienware Tools (preview). Run in "Terminal (Admin)". It asks before it removes settings.

[CmdletBinding()]
param(
    # For tests only: remove these folders, without administrator rights or a Start menu entry.
    [string]$RehearsalFolder,
    [string]$RehearsalSettings
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$programFiles = [Environment]::GetFolderPath('ProgramFiles')
if ($RehearsalFolder) {
    if ($RehearsalFolder.StartsWith($programFiles, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'a rehearsal never removes anything from Program Files.'
    }
    $destination = $RehearsalFolder
    $settings = $RehearsalSettings
}
else {
    Assert-Administrator
    Assert-NotRunning
    $destination = Join-Path $programFiles 'Alienware Tools'
    $settings = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Alienware Tools'
}

# Directory.Delete removes a junction inside a folder without following it.
if (Test-Path -LiteralPath $destination) {
    if (Test-Link $destination) { throw "$destination is a link or junction. It was left alone." }
    Set-Location -LiteralPath $env:SystemRoot
    [IO.Directory]::Delete($destination, $true)
    Write-Host "Removed $destination"
}
if (-not $RehearsalFolder) {
    $menu = [Environment]::GetFolderPath('CommonPrograms')
    Remove-Item -LiteralPath (Join-Path $menu 'Alienware Tools (preview).lnk') -ErrorAction SilentlyContinue
}
if ($settings -and (Test-Path -LiteralPath $settings)) {
    if (Test-Link $settings) { Write-Host "$settings is a link or junction. It was left alone." }
    elseif ((Read-Host "Also remove your settings in $settings ? (y/N)") -eq 'y') {
        [IO.Directory]::Delete($settings, $true)
        Write-Host 'Settings removed.'
    }
    else { Write-Host 'Settings kept.' }
}
