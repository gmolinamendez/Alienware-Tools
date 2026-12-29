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

# The owner's public key for updates, as 64 hexadecimal digits.
# No file means a release that cannot update itself. A file that is there must be right.
function Test-UpdateKey([string]$path) {
    if (-not (Test-Path -LiteralPath $path)) { return $false }
    Assert-PublicKey $path
    return $true
}

function Assert-PublicKey([string]$path) {
    if (-not (Test-Path -LiteralPath $path) -or (Get-Content -Raw -LiteralPath $path).Trim() -notmatch '^[0-9a-fA-F]{64}$') {
        throw "a release needs the public key for updates in $path. It is not there, or is not 64 hexadecimal digits."
    }
}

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

# The app and the tools it runs: while one of them runs, its file cannot be replaced or removed.
$AppProcesses = @('alienware-tools', 'alienfan-cli', 'alienrgb-cli')

function Assert-NotRunning {
    foreach ($name in $AppProcesses) {
        if (Get-Process -Name $name -ErrorAction SilentlyContinue) {
            throw "$name.exe is running. Close Alienware Tools, or the program that started $name, and run this again."
        }
    }
}

# A copy made by the setup program has its own uninstaller and its entry in Windows Settings. The
# scripts would take away the first and leave the second, so they keep off it.
$SetupKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{8E0B7C52-3F4A-4B8E-9D55-2A6C1E7F4B19}_is1'

function Assert-NotFromSetup {
    if (Test-Path -LiteralPath $SetupKey) {
        throw 'Alienware Tools was installed by alienware-tools-setup.exe. To update it, run the newer setup. To remove it, use Windows Settings > Apps.'
    }
}

# A 32-bit shell is sent to "Program Files (x86)", from where the app refuses to start.
function Assert-SixtyFourBit {
    if ([Environment]::Is64BitOperatingSystem -and -not [Environment]::Is64BitProcess) {
        throw 'This is a 32-bit PowerShell. Open "Terminal (Admin)" and run this again.'
    }
}

# The path as the folders are really called: without a device prefix and without short names.
function Get-LongPath([string]$path) {
    if (-not ('AlienTools.Paths' -as [type])) {
        Add-Type -Namespace AlienTools -Name Paths -MemberDefinition '[DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern int GetLongPathName(string path, System.Text.StringBuilder longPath, int size);'
    }
    $full = [IO.Path]::GetFullPath(($path -replace '^\\\\[?.]\\', ''))
    # Only what exists can be looked up; the rest is kept as written.
    $rest = @()
    while ($full -and -not (Test-Path -LiteralPath $full)) {
        $rest = @(Split-Path -Leaf $full) + $rest
        $full = Split-Path -Parent $full
    }
    $found = New-Object System.Text.StringBuilder 32767
    if ($full -and [AlienTools.Paths]::GetLongPathName($full, $found, $found.Capacity)) { $full = $found.ToString() }
    foreach ($part in $rest) { $full = [IO.Path]::Combine($full, $part) }
    return $full
}

# Moves a folder, which fails as a whole if anything in it is in use.
function Move-Aside([string]$from, [string]$to) {
    try { [IO.Directory]::Move($from, $to) }
    catch {
        throw "$from is in use, so nothing was changed. Close Alienware Tools and every window or terminal opened in that folder, then run this again."
    }
}

# Removes a folder without ever following a link or junction, which it leaves and names.
# The scripts go last, so that a run that could not remove everything can be run again.
function Remove-Tree([string]$folder) {
    $items = @(Get-ChildItem -LiteralPath $folder -Force | Sort-Object { $_.Name -in 'uninstall.ps1', 'common.ps1' })
    $left = $false
    foreach ($item in $items) {
        if ($left -and $item.Name -in 'uninstall.ps1', 'common.ps1') { continue }
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            Write-Host "Left alone, because it is a link or junction: $($item.FullName)"
            $left = $true
        }
        elseif ($item.PSIsContainer) {
            if (-not (Remove-Tree $item.FullName)) { $left = $true }
        }
        else {
            try { [IO.File]::Delete($item.FullName) }
            catch {
                Write-Host "Could not remove: $($item.FullName)"
                $left = $true
            }
        }
    }
    if (-not $left) {
        try { [IO.Directory]::Delete($folder) }
        catch { $left = $true }
    }
    return -not $left
}

# Removes what an earlier run left. What cannot be removed, such as a junction, is moved to a free
# name, so that it blocks nothing.
function Clear-Leftover([string]$folder) {
    if (-not (Test-Path -LiteralPath $folder) -or (Remove-Tree $folder)) { return }
    $aside = "$folder.left-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    Move-Aside $folder $aside
    Write-Host "Not everything could be removed. Delete this folder yourself: $aside"
}

function Test-Link([string]$path) {
    return (Test-Path -LiteralPath $path) -and
        ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)
}
