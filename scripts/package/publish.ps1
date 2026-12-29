# Creates the pre-release for a built package. Run by the release workflow only.

[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Zip,
    # Made and signed by sign-update.ps1.
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Signature,
    [Parameter(Mandatory)][string]$PreviewNumber,
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][string]$Ref,
    [Parameter(Mandatory)][string]$Commit,
    # For tests: a stand-in for the GitHub command line.
    [string]$Gh = 'gh'
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

# Named here and in every call, so that nothing can reach the project this one is forked from.
$fork = 'gmolinamendez/Alienware-Tools'
if ($Repository -cne $fork) { throw "a release is published on $fork only, not on $Repository." }
if ($Ref -cne 'refs/heads/master') { throw "a release is published from master only, not from $Ref." }
if ($PreviewNumber -notmatch '^[1-9][0-9]{0,3}$') { throw 'the preview number must be a whole number from 1.' }
if ($Commit -notmatch '^[0-9a-f]{40}$') { throw 'the commit is not a full commit ID.' }

$cargo = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\..\Cargo.toml')
if ($cargo -notmatch '(?m)^version = "(?<version>0\.[0-9]+\.[0-9]+)"') { throw 'the version is not 0.x.' }
$version = $Matches.version
$tag = "v$version-preview.$PreviewNumber"

# The app looks for these names, and refuses a manifest that does not fit its release.
$names = (Split-Path -Leaf $Setup), (Split-Path -Leaf $Manifest), (Split-Path -Leaf $Signature)
if (($names -join ' ') -cne 'alienware-tools-setup.exe alienware-tools-update.json alienware-tools-update.json.sig') {
    throw "unexpected file names: $($names -join ', ')"
}

# Anything that cannot be looked up counts as a reason to stop.
function Invoke-Gh([string[]]$arguments) {
    $said = & $Gh @arguments
    if ($LASTEXITCODE -ne 0) { throw "gh $($arguments[0]) $($arguments[1]) failed (exit $LASTEXITCODE)." }
    return ($said | Out-String)
}

$releases = @(Invoke-Gh @('release', 'list', '--repo', $fork, '--limit', '1000', '--json', 'tagName', '--jq', '.[].tagName')) -split "`r?`n"
if ($releases -ccontains $tag) { throw "the release $tag exists. It is not replaced." }
$tags = Invoke-Gh @('api', "repos/$fork/git/matching-refs/tags/$tag", '--jq', '.[].ref')
if (($tags -split "`r?`n") -ccontains "refs/tags/$tag") { throw "the tag $tag exists. It is not reused." }

$setupHash = Get-Sha256 (Resolve-Path -LiteralPath $Setup).ProviderPath
$zipHash = Get-Sha256 (Resolve-Path -LiteralPath $Zip).ProviderPath
$text = (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'release-notes.md')).
    Replace('{TAG}', $tag).Replace('{COMMIT}', $Commit).Replace('{SETUP_SHA256}', $setupHash).Replace('{ZIP_SHA256}', $zipHash)
$signed = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
if ($signed.version -cne "$version.$PreviewNumber" -or $signed.sha256 -ne $setupHash) {
    throw 'the update manifest is not the one of this version and setup program.'
}
$notes = Join-Path ([IO.Path]::GetTempPath()) "release-notes-$([guid]::NewGuid().ToString('N')).md"
[IO.File]::WriteAllText($notes, $text)
try {
    $null = Invoke-Gh @('release', 'create', $tag, $Setup, $Zip, $Manifest, $Signature, '--repo', $fork, '--target', $Commit,
        '--prerelease', '--title', "Alienware Tools (preview) $tag", '--notes-file', $notes)
}
finally { Remove-Item -LiteralPath $notes -ErrorAction SilentlyContinue }
Write-Host "Published $tag on $fork"
