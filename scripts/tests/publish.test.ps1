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

# The stand-in notes what it was asked, and answers as the variables say.
$standIn = Join-Path $folder 'gh.cmd'
Set-Content -LiteralPath $standIn -Encoding ASCII -Value @'
@echo off
echo %*>> "%~dp0calls.txt"
if "%~1 %~2"=="release list" (echo %STANDIN_RELEASE%& exit /b %STANDIN_EXIT%)
if "%~1"=="api" (echo %STANDIN_TAG%& exit /b 0)
exit /b 0
'@

$fork = 'gmolinamendez/Alienware-Tools'
$commit = 'a' * 40
$failures = 0
function Test-Case([string]$name, [bool]$publishes, [string]$repository = $fork, [string]$ref = 'refs/heads/master',
    [string]$number = '1', [string]$release = 'v0.0.1', [string]$tag = 'none', [int]$listExit = 0,
    [string]$signed = "$version.1", [string]$hash = $setupHash) {
    Set-Content -LiteralPath $manifest -Value "{`"version`":`"$signed`",`"sha256`":`"$hash`"}"
    $env:STANDIN_RELEASE = $release
    $env:STANDIN_TAG = $tag
    $env:STANDIN_EXIT = $listExit
    $calls = Join-Path $folder 'calls.txt'
    Remove-Item -LiteralPath $calls -ErrorAction SilentlyContinue
    $ErrorActionPreference = 'Continue'
    & $shell -NoProfile -ExecutionPolicy Bypass -File $publish -Setup $setup -Zip $zip -Manifest $manifest -Signature $signature -PreviewNumber $number -Repository $repository `
        -Ref $ref -Commit $commit -Gh $standIn *> $null
    $exit = $LASTEXITCODE
    $sent = @()
    if (Test-Path -LiteralPath $calls) { $sent = @(Get-Content -LiteralPath $calls) }
    $created = @($sent | Where-Object { $_ -like 'release create*' })
    $elsewhere = @($sent | Where-Object { $_ -notmatch [regex]::Escape($fork) })
    $passed = $elsewhere.Count -eq 0 -and $(if ($publishes) {
            $exit -eq 0 -and $created.Count -eq 1 -and $created[0] -match '--prerelease' -and $created[0] -match 'v0\.[0-9.]+-preview\.' -and
            $created[0] -match 'setup\.exe' -and $created[0] -match 'package\.zip' -and $created[0] -match 'update\.json\.sig'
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
Test-Case 'a manifest of another version is refused' $false -signed "$version.2"
Test-Case 'a manifest of another setup program is refused' $false -hash ('0' * 64)

[IO.Directory]::Delete($folder, $true)
if ($failures) { Write-Host "$failures failed"; exit 1 }
Write-Host 'all passed'
