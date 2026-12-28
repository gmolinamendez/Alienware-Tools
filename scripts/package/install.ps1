# Installs Alienware Tools (preview) into Program Files. Run in "Terminal (Admin)", from the folder
# the package was unzipped to. Nothing is set to start with Windows.

[CmdletBinding()]
param(
    # For tests only: install into this folder, without administrator rights or a Start menu entry.
    [string]$RehearsalFolder
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

Assert-SixtyFourBit
$programFiles = [Environment]::GetFolderPath('ProgramFiles')
if ($RehearsalFolder) {
    $destination = Get-LongPath $RehearsalFolder
    if ($destination.StartsWith($programFiles, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'a rehearsal never installs into Program Files.'
    }
}
else {
    Assert-Administrator
    $destination = Join-Path $programFiles 'Alienware Tools'
}
Assert-NotRunning

Assert-Folder $PSScriptRoot
$new = "$destination.new"
$old = "$destination.old"
foreach ($folder in $destination, $new, $old) {
    if (Test-Link $folder) { throw "$folder is a link or junction. Remove it first." }
}
foreach ($leftover in $new, $old) {
    if ((Test-Path -LiteralPath $leftover) -and -not (Remove-Tree $leftover)) {
        throw "$leftover is left from an earlier run and could not be removed. Close what uses it and run this again."
    }
}
New-Item -ItemType Directory -Path $new | Out-Null
foreach ($name in @($PackageFiles) + 'SHA256SUMS') {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $new
}
# Checked again where only administrators can write: the source could have changed meanwhile.
Assert-Folder $new

# The old copy stays whole until the new one is in its place.
$replacing = Test-Path -LiteralPath $destination
if ($replacing) { Move-Aside $destination $old }
try { [IO.Directory]::Move($new, $destination) }
catch {
    if ($replacing) { [IO.Directory]::Move($old, $destination) }
    throw "the new version could not be moved in, so the old one was kept. $($_.Exception.Message)"
}
if ($replacing -and -not (Remove-Tree $old)) {
    Write-Host "The old version could not be removed completely. Delete $old when you like."
}

if (-not $RehearsalFolder) {
    $menu = [Environment]::GetFolderPath('CommonPrograms')
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu 'Alienware Tools (preview).lnk'))
    $shortcut.TargetPath = Join-Path $destination 'alienware-tools.exe'
    $shortcut.WorkingDirectory = $destination
    $shortcut.Description = 'Unofficial, not from Dell'
    $shortcut.Save()
}
Write-Host "Installed to $destination"
