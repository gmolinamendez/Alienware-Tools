# Tries publish.ps1 against a stand-in for gh. Talks to nothing and publishes nothing.
# Run:  powershell -ExecutionPolicy Bypass -File scripts\tests\publish.test.ps1

$ErrorActionPreference = 'Stop'
$publish = Join-Path $PSScriptRoot '..\package\publish.ps1'
$shell = (Get-Process -Id $PID).Path
$folder = Join-Path ([IO.Path]::GetTempPath()) ('publish-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $folder | Out-Null
$zip = Join-Path $folder 'package.zip'
Set-Content -LiteralPath $zip -Value 'made-up'
$setup = Join-Path $folder 'alienware-tools-setup.exe'
Set-Content -LiteralPath $setup -Value 'made-up too'
. (Join-Path $PSScriptRoot '..\package\common.ps1')
$setupHash = Get-Sha256 $setup
$manifest = Join-Path $folder 'alienware-tools-update.json'
$signature = "$manifest.sig"
Set-Content -LiteralPath $signature -Value 'made-up signature'
$cargo = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\..\Cargo.toml')
if ($cargo -notmatch '(?m)^version = "(?<version>[0-9.]+)"') { throw 'the version was not found.' }
$version = $Matches.version

# A made-up public key, and a path where there is none.
$key = Join-Path $folder 'key.hex'
Set-Content -LiteralPath $key -Value ('a' * 64)
$noKey = Join-Path $folder 'no-key.hex'
$wrongKey = Join-Path $folder 'wrong-key.hex'
Set-Content -LiteralPath $wrongKey -Value 'not a key'

# The stand-in notes what it was asked, and answers as the variables say.
$standIn = Join-Path $folder 'gh.cmd'
Set-Content -LiteralPath $standIn -Encoding ASCII -Value @'
@echo off
echo %*>> "%~dp0calls.txt"
if "%~1 %~2"=="release list" (echo %STANDIN_RELEASE%& exit /b %STANDIN_EXIT%)
if "%~1"=="api" (echo %STANDIN_TAG%& exit /b 0)
if "%~1 %~2"=="release create" call :notes %*
exit /b 0
:notes
if "%~1"=="" exit /b 0
if "%~1"=="--notes-file" copy /y "%~2" "%~dp0notes.md" >nul
shift /1
goto notes
exit /b 0
'@

$fork = 'gmolinamendez/Alienware-Tools'
$commit = 'a' * 40
$failures = 0
function Test-Case([string]$name, [bool]$publishes, [string]$repository = $fork, [string]$ref = 'refs/heads/master',
    [string]$number = '1', [string]$release = 'v0.0.1', [string]$tag = 'none', [int]$listExit = 0,
    [string]$signed = "$version.1", [string]$hash = $setupHash, [string]$public = $key,
    [bool]$withManifest = $true) {
    Remove-Item -LiteralPath $manifest, $signature -ErrorAction SilentlyContinue
    if ($withManifest) {
        Set-Content -LiteralPath $manifest -Value "{`"version`":`"$signed`",`"sha256`":`"$hash`"}"
        Set-Content -LiteralPath $signature -Value 'made-up signature'
    }
    $notes = Join-Path $folder 'notes.md'
    Remove-Item -LiteralPath $notes -ErrorAction SilentlyContinue
    $env:STANDIN_RELEASE = $release
    $env:STANDIN_TAG = $tag
    $env:STANDIN_EXIT = $listExit
    $calls = Join-Path $folder 'calls.txt'
    Remove-Item -LiteralPath $calls -ErrorAction SilentlyContinue
    $ErrorActionPreference = 'Continue'
    & $shell -NoProfile -ExecutionPolicy Bypass -File $publish -Setup $setup -Zip $zip -Manifest $manifest -Signature $signature -PublicKey $public -PreviewNumber $number -Repository $repository `
        -Ref $ref -Commit $commit -Gh $standIn *> $null
    $exit = $LASTEXITCODE
    $sent = @()
    if (Test-Path -LiteralPath $calls) { $sent = @(Get-Content -LiteralPath $calls) }
    $created = @($sent | Where-Object { $_ -like 'release create*' })
    $elsewhere = @($sent | Where-Object { $_ -notmatch [regex]::Escape($fork) })
    $passed = $elsewhere.Count -eq 0 -and $(if ($publishes) {
            $exit -eq 0 -and $created.Count -eq 1 -and $created[0] -match '--prerelease' -and $created[0] -match 'v0\.[0-9.]+-preview\.' -and
            $created[0] -match 'setup\.exe' -and $created[0] -match 'package\.zip' -and
            # Signed files and the sentence about updates: one or the other, by the key.
            ($created[0] -match 'update\.json\.sig') -eq ($public -eq $key) -and
            (Get-Content -Raw -LiteralPath $notes) -match 'cannot update itself' -eq ($public -eq $noKey)
        }
        else { $exit -ne 0 -and $created.Count -eq 0 })
    if ($passed) { Write-Host "ok   $name" }
    else { Write-Host "FAIL $name (exit $exit)"; $sent | Write-Host; $script:failures++ }
}

Test-Case 'master of the fork publishes a pre-release' $true
Test-Case 'another branch is refused' $false -ref 'refs/heads/dev'
Test-Case 'a tag with a like name is refused' $false -ref 'refs/tags/master'
Test-Case 'another repository is refused' $false -repository 'T-Troll/alien-tools'
Test-Case 'a release that exists is not replaced' $false -release 'v0.1.0-preview.1'
Test-Case 'a tag that exists is not reused' $false -tag 'refs/tags/v0.1.0-preview.1'
Test-Case 'a failed lookup publishes nothing' $false -listExit 1
Test-Case 'a number with anything else is refused' $false -number '1; rm'
Test-Case 'without a key, setup and zip are published' $true -public $noKey -withManifest $false
Test-Case 'a manifest without a key is refused' $false -public $noKey
Test-Case 'with a key, an unsigned release is refused' $false -withManifest $false
Test-Case 'a key file that is wrong is refused' $false -public $wrongKey
Test-Case 'a wrong key file is not taken as none' $false -public $wrongKey -withManifest $false
Test-Case 'a manifest of another version is refused' $false -signed "$version.2"
Test-Case 'a manifest of another setup program is refused' $false -hash ('0' * 64)


# As release.yml calls it: Windows PowerShell, -File and no -PublicKey, so that the script's own
# default is used. It runs from a copy, so that the key of this checkout does not matter.
$tree = Join-Path $folder 'tree'
$package = Join-Path $tree 'scripts\package'
New-Item -ItemType Directory -Path $package, (Join-Path $tree 'dist'), (Join-Path $tree 'crates\alien-update') | Out-Null
Copy-Item -LiteralPath $publish, (Join-Path $PSScriptRoot '..\package\common.ps1'), (Join-Path $PSScriptRoot '..\package\release-notes.md') -Destination $package
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\Cargo.toml') -Destination $tree
Copy-Item -LiteralPath $setup -Destination (Join-Path $tree 'dist\alienware-tools-setup.exe')
Copy-Item -LiteralPath $zip -Destination (Join-Path $tree 'dist\alienware-tools-preview.zip')

function Test-Default([string]$name, [bool]$publishes) {
    $calls = Join-Path $folder 'calls.txt'
    Remove-Item -LiteralPath $calls -ErrorAction SilentlyContinue
    $env:STANDIN_RELEASE = 'v0.0.1'
    $env:STANDIN_TAG = 'none'
    $env:STANDIN_EXIT = 0
    $ErrorActionPreference = 'Continue'
    Push-Location -LiteralPath $tree
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/package/publish.ps1 -Setup dist/alienware-tools-setup.exe -Zip dist/alienware-tools-preview.zip -PreviewNumber '1' -Manifest dist/alienware-tools-update.json -Signature dist/alienware-tools-update.json.sig -Repository $fork -Ref 'refs/heads/master' -Commit $commit -Gh $standIn *> $null
    $exit = $LASTEXITCODE
    Pop-Location
    $created = @()
    if (Test-Path -LiteralPath $calls) { $created = @(Get-Content -LiteralPath $calls | Where-Object { $_ -like 'release create*' }) }
    $passed = if ($publishes) { $exit -eq 0 -and $created.Count -eq 1 } else { $exit -ne 0 -and $created.Count -eq 0 }
    if ($passed) { Write-Host "ok   $name" }
    else { Write-Host "FAIL $name (exit $exit)"; $script:failures++ }
}

Test-Default 'as the workflow calls it, without a key, it publishes' $true
Set-Content -LiteralPath (Join-Path $tree 'crates\alien-update\release-key.hex') -Value ('a' * 64)
Test-Default 'as the workflow calls it, the key of the app is found' $false

[IO.Directory]::Delete($folder, $true)
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
