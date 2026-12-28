# Fetches the installer compiler into the build folder. Used by package.ps1 only.
# Its own file, because common.ps1 is shipped in the package.

$InnoRelease = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$InnoSha256 = '8A5A6711C3766A6E5FB74F280BA0E3551E719CE94538D901FDBD1F8F9920B3F0'

# A portable copy of the pinned version, whatever the computer has: no registry entry, no
# shortcut, nothing outside the build folder.
function Get-InnoCompiler([string]$work) {
    $folder = Join-Path $work 'inno-7.1.1'
    $compiler = Join-Path $folder 'ISCC.exe'
    $file = Join-Path $work 'innosetup-7.1.1-x64.exe'
    if (-not (Test-Path -LiteralPath $file)) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $InnoRelease -OutFile $file
    }
    Assert-Hash $file $InnoSha256
    if (-not (Test-Path -LiteralPath $compiler)) {
        $arguments = '/PORTABLE=1', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', "/DIR=`"$folder`""
        $run = Start-Process -FilePath $file -ArgumentList $arguments -Wait -PassThru
        if ($run.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $compiler)) {
            throw "Inno Setup could not be unpacked (exit $($run.ExitCode))."
        }
    }
    return $compiler
}
