# Tries sign-update.ps1 with keys made here and thrown away. The owner's key is never used.
# Run:  powershell -ExecutionPolicy Bypass -File scripts\tests\sign-update.test.ps1

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\package\common.ps1')
$sign = Join-Path $PSScriptRoot '..\package\sign-update.ps1'
$shell = (Get-Process -Id $PID).Path
$openSsl = Join-Path $env:ProgramFiles 'Git\usr\bin\openssl.exe'
$folder = Join-Path ([IO.Path]::GetTempPath()) ('sign-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $folder | Out-Null

# The two commands the owner is given, and the public key as the app holds it.
function New-Key([string]$name) {
    $private = Join-Path $folder "$name.pem"
    & $openSsl genpkey -algorithm ed25519 -out $private
    $der = Join-Path $folder "$name.der"
    & $openSsl pkey -in $private -pubout -outform DER -out $der
    $bytes = [IO.File]::ReadAllBytes($der)
    $hex = Join-Path $folder "$name.hex"
    $text = -join ($bytes[($bytes.Length - 32)..($bytes.Length - 1)] | ForEach-Object { $_.ToString('x2') })
    Set-Content -LiteralPath $hex -Value $text -Encoding ASCII
    return @{ Private = [IO.File]::ReadAllText($private); Public = $hex }
}

$mine = New-Key 'mine'
$other = New-Key 'other'
$setup = Join-Path $folder 'alienware-tools-setup.exe'
Set-Content -LiteralPath $setup -Value 'made-up'
$number = Join-Path $folder 'preview-number.txt'
Set-Content -LiteralPath $number -Value '3'
$out = Join-Path $folder 'signed'
$manifest = Join-Path $out 'alienware-tools-update.json'

$failures = 0
function Test-Case([string]$name, [bool]$signs, [string]$key = $mine.Private, [string]$public = $mine.Public, [string]$preview = '3') {
    $env:UPDATE_SIGNING_KEY = $key
    $ErrorActionPreference = 'Continue'
    & $shell -NoProfile -ExecutionPolicy Bypass -File $sign -Setup $setup -NumberFile $number -PreviewNumber $preview `
        -OutputFolder $out -PublicKey $public *> $null
    if (($LASTEXITCODE -eq 0) -eq $signs) { Write-Host "ok   $name" }
    else { Write-Host "FAIL $name"; $script:failures++ }
}

function Test-Key([string]$name, [string]$path, $expected) {
    try { $found = Test-UpdateKey $path } catch { $found = 'refused' }
    if ("$found" -ceq "$expected") { Write-Host "ok   $name" }
    else { Write-Host "FAIL $name ($found)"; $script:failures++ }
}
Test-Key 'no key file means no updates' (Join-Path $folder 'missing.hex') $false
Test-Key 'a key file means updates' $mine.Public $true
$empty = Join-Path $folder 'empty.hex'
Set-Content -LiteralPath $empty -Value ''
Test-Key 'an empty key file is refused' $empty 'refused'

Test-Case 'a release is signed' $true
$signed = Get-Content -Raw -LiteralPath $manifest | ConvertFrom-Json
if ($signed.version -notlike '*.3' -or $signed.sha256 -ne (Get-Sha256 $setup) -or
    (Get-Item -LiteralPath "$manifest.sig").Length -ne 64) { Write-Host 'FAIL what was signed'; $failures++ }
Test-Case 'a key that does not fit the app is refused' $false -key $other.Private
Test-Case 'no secret is refused' $false -key ''
Test-Case 'no public key is refused' $false -public (Join-Path $folder 'missing.hex')
Test-Case 'another number than the built one is refused' $false -preview '4'

Remove-Item Env:\UPDATE_SIGNING_KEY -ErrorAction SilentlyContinue
[IO.Directory]::Delete($folder, $true)
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
