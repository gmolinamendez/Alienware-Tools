# Builds the release package into target\package: the setup program and the zip. It starts none of
# the programs it packs.
# Run:  powershell -ExecutionPolicy Bypass -File scripts\package\package.ps1
# Without cargo-about, -SkipNotices makes a package for testing that must not be handed out.
# A release gives -PreviewNumber (or ALIEN_PREVIEW), which the app compares to find newer ones.

[CmdletBinding()]
param([switch]$SkipNotices, [string]$PreviewNumber = $env:ALIEN_PREVIEW)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$work = Join-Path $root 'target\package'
$stage = Join-Path $work 'Alienware Tools'
$zip = Join-Path $work 'alienware-tools-preview.zip'
. (Join-Path $PSScriptRoot 'common.ps1')
. (Join-Path $PSScriptRoot 'inno.ps1')
$setup = Join-Path $work 'alienware-tools-setup.exe'

$release = 'https://github.com/T-Troll/alienfx-tools/releases/download/10.2.1/alien-tools.zip'
$releaseSha256 = '18647529C8FE5C3C194E8CD8B33872E766F9FEC2DE1417F539C4C9FFE7460E4A'

function Invoke-Checked([string]$what, [scriptblock]$command) {
    & $command
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit $LASTEXITCODE)." }
}

# The official release is downloaded once into the build folder.
function Get-Release {
    $file = Join-Path $work 'alien-tools-10.2.1.zip'
    if (-not (Test-Path -LiteralPath $file)) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $release -OutFile $file
    }
    Assert-Hash $file $releaseSha256
    return $file
}

# The release is compressed in a way that .NET cannot read, and tar.exe of Windows can.
function Copy-VendorTools([string]$archive) {
    $tar = Join-Path ([Environment]::GetFolderPath('System')) 'tar.exe'
    $tools = @($VendorTools.Keys)
    Invoke-Checked 'tar' { & $tar -xf $archive -C $stage @tools }
    foreach ($tool in $tools) { Assert-Hash (Join-Path $stage $tool) $VendorTools[$tool] }
}

function Find-ManifestTool {
    $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin'
    $found = @(Get-ChildItem -Path (Join-Path $kits '10.*\x64\mt.exe') | Sort-Object { [version]$_.Directory.Parent.Name })
    if ($found.Count -eq 0) { throw 'mt.exe of the Windows SDK was not found.' }
    return $found[-1].FullName
}

function Read-Manifest([string]$mt, [string]$program) {
    $file = Join-Path $work 'read.manifest'
    Invoke-Checked 'mt (read)' { & $mt -nologo "-inputresource:$program;#1" "-out:$file" }
    return Get-Content -Raw -Encoding UTF8 -LiteralPath $file
}

# The GUI library's manifest stays, with its display scaling and common controls entries. Only the
# rights it asks for change. mt.exe rewrites the resources of the program and does not start it.
function Set-AdminManifest([string]$program) {
    $mt = Find-ManifestTool
    $manifest = Read-Manifest $mt $program
    if ($manifest -notmatch 'level="asInvoker"') { throw 'the manifest of the build is not the expected one.' }
    $changed = Join-Path $work 'admin.manifest'
    Set-Content -LiteralPath $changed -Value ($manifest -replace 'level="asInvoker"', 'level="requireAdministrator"') -Encoding UTF8
    Invoke-Checked 'mt (write)' { & $mt -nologo -manifest $changed "-outputresource:$program;#1" }

    $written = Read-Manifest $mt $program
    foreach ($entry in 'level="requireAdministrator"', 'PerMonitorV2', 'Microsoft.Windows.Common-Controls') {
        if ($written -notmatch [regex]::Escape($entry)) { throw "the program's manifest lacks $entry." }
    }
}

function Assert-Package([string]$program) {
    # Read as Explorer and the Windows prompt do. .NET's FileVersionInfo returns nothing here.
    $folder = (New-Object -ComObject Shell.Application).Namespace($stage)
    $description = $folder.ParseName((Split-Path -Leaf $program)).ExtendedProperty('System.FileDescription')
    if ($description -ne 'Alienware Tools (preview) - unofficial, not from Dell') {
        throw "unexpected description: $description"
    }
    # The subsystem field of the program header: 2 is a window program without a console.
    $bytes = [IO.File]::ReadAllBytes($program)
    $header = [BitConverter]::ToInt32($bytes, 0x3C)
    if ([BitConverter]::ToUInt16($bytes, $header + 0x5C) -ne 2) { throw 'the program opens a console window.' }

    $expected = @($PackageFiles + 'SHA256SUMS')
    if ($SkipNotices) { $expected = @($expected | Where-Object { $_ -ne 'THIRD-PARTY-NOTICES.txt' }) }
    $found = @(Get-ChildItem -LiteralPath $stage | ForEach-Object { $_.Name })
    $difference = @(Compare-Object ($expected | Sort-Object) ($found | Sort-Object))
    if ($difference.Count) { throw "unexpected package contents: $($found -join ', ')" }
}

# With the owner's public key a release can update itself. Without the key it is still built.
if ($PreviewNumber) {
    if ($PreviewNumber -notmatch '^[1-9][0-9]{0,3}$') { throw 'the preview number must be a whole number from 1.' }
    if (-not (Test-UpdateKey (Join-Path $root 'crates\alien-update\release-key.hex'))) {
        Write-Host 'No key for updates: this version cannot update itself.'
    }
    $env:ALIEN_PREVIEW = $PreviewNumber
}

New-Item -ItemType Directory -Force -Path $work | Out-Null
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null

Push-Location $root
try {
    # The C runtime goes into the program, so that nothing else has to be installed.
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    Invoke-Checked 'cargo build' { cargo build --release --locked -p alien-gpui --features packaged --target x86_64-pc-windows-msvc }
    $program = Join-Path $stage 'alienware-tools.exe'
    Copy-Item -LiteralPath (Join-Path $root 'target\x86_64-pc-windows-msvc\release\alien-gpui.exe') -Destination $program
    Set-AdminManifest $program
    Copy-VendorTools (Get-Release)
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'readme.txt') -Destination (Join-Path $stage 'README.txt')
    foreach ($script in 'install.ps1', 'uninstall.ps1', 'common.ps1') {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $script) -Destination $stage
    }
    if (-not $SkipNotices) {
        $notices = Join-Path $stage 'THIRD-PARTY-NOTICES.txt'
        Invoke-Checked 'cargo about' {
            cargo about generate --fail --locked -m src-gpui\Cargo.toml --features packaged -c about.toml -o $notices scripts\package\about.hbs
        }
    }
}
finally { Pop-Location }

$sums = foreach ($file in Get-ChildItem -LiteralPath $stage | Sort-Object Name) {
    "$(Get-Sha256 $file.FullName)  $($file.Name)"
}
Set-Content -LiteralPath (Join-Path $stage 'SHA256SUMS') -Value $sums -Encoding ASCII
Assert-Package $program
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, 'Optimal', $true)

# The setup program is built from the folder that was just checked.
$manifest = Get-Content -Raw -LiteralPath (Join-Path $root 'Cargo.toml')
if ($manifest -notmatch '(?m)^version = "(?<version>[0-9]+\.[0-9]+\.[0-9]+)"') { throw 'the version was not found.' }
$version = $Matches.version
$numberFile = Join-Path $work 'preview-number.txt'
if (Test-Path -LiteralPath $numberFile) { Remove-Item -LiteralPath $numberFile }
if ($PreviewNumber) {
    $version = "$version.$PreviewNumber"
    Set-Content -LiteralPath $numberFile -Value $PreviewNumber -Encoding ASCII
}
if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup }
$compiler = Get-InnoCompiler $work
Invoke-Checked 'Inno Setup' {
    & $compiler /Qp "/DStageDir=$stage" "/DAppVersion=$version" "/DOutputFolder=$work" (Join-Path $PSScriptRoot 'setup.iss')
}
if (-not (Test-Path -LiteralPath $setup)) { throw 'the setup program was not made.' }
Write-Host "Setup: $setup"
Write-Host "Package: $zip"
Get-Content -LiteralPath (Join-Path $stage 'SHA256SUMS')
