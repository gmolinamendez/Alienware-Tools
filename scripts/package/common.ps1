# Shared by package.ps1, install.ps1 and uninstall.ps1.

# The files of the official release 10.2.1.
$VendorTools = @{
    'alienfan-cli.exe' = '533B2366E13217E3347D5163C21EAF91A4F2295FD5EDFB33CFF33AFE006C3456'
    'alienrgb-cli.exe' = '46914C73B072C2ACFE949ABD5D9B5098401CB46596BA420D25CA77BBB7BCBC28'
}

# Everything in a package, apart from the list of hashes.
$PackageFiles = @(
    'alienware-tools.exe', 'alienfan-cli.exe', 'alienrgb-cli.exe', 'LICENSE',
    'THIRD-PARTY-NOTICES.txt', 'README.txt', 'install.ps1', 'uninstall.ps1', 'common.ps1'
)

# Not Get-FileHash: it is missing when this shell was started from PowerShell 7.
function Get-Sha256([string]$path) {
    $stream = [IO.File]::OpenRead($path)
    try { return [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '') }
    finally { $stream.Dispose() }
}

function Assert-Hash([string]$path, [string]$expected) {
    $found = Get-Sha256 $path
    if ($found -ne $expected) { throw "$(Split-Path -Leaf $path) is not the expected file (SHA-256 $found)." }
}

# Every file the list names must be there and match, and the vendor tools must be the released ones.
function Assert-Folder([string]$folder) {
    $listed = @{}
    foreach ($line in Get-Content -LiteralPath (Join-Path $folder 'SHA256SUMS')) {
        $hash, $name = $line -split '  ', 2
        if ($PackageFiles -notcontains $name) { throw "SHA256SUMS names a file that is not part of the app: $name" }
        Assert-Hash (Join-Path $folder $name) $hash
        $listed[$name] = $true
    }
    foreach ($name in @('alienware-tools.exe') + @($VendorTools.Keys) + @('common.ps1', 'uninstall.ps1')) {
        if (-not $listed[$name]) { throw "SHA256SUMS does not list $name." }
    }
    foreach ($tool in $VendorTools.Keys) { Assert-Hash (Join-Path $folder $tool) $VendorTools[$tool] }
}

function Assert-Administrator {
    $me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Open "Terminal (Admin)" and run this again.'
    }
}

function Assert-NotRunning {
    if (Get-Process -Name 'alienware-tools' -ErrorAction SilentlyContinue) {
        throw 'Alienware Tools is running. Close it and run this again.'
    }
}

function Test-Link([string]$path) {
    return (Test-Path -LiteralPath $path) -and
        ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)
}
