# Writes the description of a release that the app trusts, and signs it with the owner's key from
# UPDATE_SIGNING_KEY. Run by the release workflow only. The key is never printed or kept.

[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Setup,
    # Written by package.ps1: the number that was built into the program.
    [Parameter(Mandatory)][string]$NumberFile,
    [Parameter(Mandatory)][string]$PreviewNumber,
    [Parameter(Mandatory)][string]$OutputFolder,
    # For tests: a made-up public key. Without it, the one in the app.
    [string]$PublicKey,
    [string]$OpenSsl = (Join-Path $env:ProgramFiles 'Git\usr\bin\openssl.exe')
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
# Not a default in param(): Windows PowerShell leaves $PSScriptRoot empty there under -File.
if (-not $PSBoundParameters.ContainsKey('PublicKey')) {
    $PublicKey = Join-Path $PSScriptRoot '..\..\crates\alien-update\release-key.hex'
}

if ($PreviewNumber -notmatch '^[1-9][0-9]{0,3}$') { throw 'the preview number must be a whole number from 1.' }
if ((Get-Content -Raw -LiteralPath $NumberFile).Trim() -cne $PreviewNumber) { throw 'the package was built with another preview number.' }
Assert-PublicKey $PublicKey
$key = $env:UPDATE_SIGNING_KEY
if (-not $key) { throw 'the secret UPDATE_SIGNING_KEY is not there. It belongs to the environment "release".' }
$cargo = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\..\Cargo.toml')
if ($cargo -notmatch '(?m)^version = "(?<version>0\.[0-9]+\.[0-9]+)"') { throw 'the version is not 0.x.' }

$setupFile = (Resolve-Path -LiteralPath $Setup).ProviderPath
$json = '{{"format":1,"repository":"gmolinamendez/Alienware-Tools","version":"{0}.{1}","file":"alienware-tools-setup.exe","size":{2},"sha256":"{3}"}}' -f `
    $Matches.version, $PreviewNumber, (Get-Item -LiteralPath $setupFile).Length, (Get-Sha256 $setupFile).ToLowerInvariant()

New-Item -ItemType Directory -Force -Path $OutputFolder | Out-Null
$folder = (Resolve-Path -LiteralPath $OutputFolder).ProviderPath
$manifest = Join-Path $folder 'alienware-tools-update.json'
$signature = "$manifest.sig"
[IO.File]::WriteAllText($manifest, $json)

# The fixed start of an Ed25519 public key in the form OpenSSL reads, then the key itself.
$hex = '302a300506032b6570032100' + (Get-Content -Raw -LiteralPath $PublicKey).Trim()
$der = [byte[]]@(for ($i = 0; $i -lt $hex.Length; $i += 2) { [Convert]::ToByte($hex.Substring($i, 2), 16) })
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('sign-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temporary | Out-Null
try {
    $private = Join-Path $temporary 'private.pem'
    $public = Join-Path $temporary 'public.der'
    [IO.File]::WriteAllText($private, $key)
    [IO.File]::WriteAllBytes($public, $der)
    & $OpenSsl pkeyutl -sign -rawin -inkey $private -in $manifest -out $signature
    if ($LASTEXITCODE -ne 0) { throw 'signing failed. Is UPDATE_SIGNING_KEY the whole private key file?' }
    # A key that does not fit the one inside the app would make a release nobody can update to.
    $null = & $OpenSsl pkeyutl -verify -rawin -pubin -keyform DER -inkey $public -in $manifest -sigfile $signature
    if ($LASTEXITCODE -ne 0) { throw 'the secret key does not belong to the public key in the app.' }
}
finally { Remove-Item -LiteralPath $temporary -Recurse -Force }
Write-Host "Signed: $json"
