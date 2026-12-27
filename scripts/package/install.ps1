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

$programFiles = [Environment]::GetFolderPath('ProgramFiles')
if ($RehearsalFolder) {
    if ($RehearsalFolder.StartsWith($programFiles, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'a rehearsal never installs into Program Files.'
    }
    $destination = $RehearsalFolder
}
else {
    Assert-Administrator
    Assert-NotRunning
    $destination = Join-Path $programFiles 'Alienware Tools'
}

Assert-Folder $PSScriptRoot
$new = "$destination.new"
foreach ($folder in $destination, $new) {
    if (Test-Link $folder) { throw "$folder is a link or junction. Remove it first." }
}
if (Test-Path -LiteralPath $new) { [IO.Directory]::Delete($new, $true) }
New-Item -ItemType Directory -Path $new | Out-Null
foreach ($name in @($PackageFiles) + 'SHA256SUMS') {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $new
}
# Checked again where only administrators can write: the source could have changed meanwhile.
Assert-Folder $new
if (Test-Path -LiteralPath $destination) { [IO.Directory]::Delete($destination, $true) }
Move-Item -LiteralPath $new -Destination $destination

if (-not $RehearsalFolder) {
    $menu = [Environment]::GetFolderPath('CommonPrograms')
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu 'Alienware Tools (preview).lnk'))
    $shortcut.TargetPath = Join-Path $destination 'alienware-tools.exe'
    $shortcut.WorkingDirectory = $destination
    $shortcut.Description = 'Unofficial, not from Dell'
    $shortcut.Save()
}
Write-Host "Installed to $destination"
