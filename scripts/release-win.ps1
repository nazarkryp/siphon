# Builds a signed Siphon release for Windows (x64) and uploads it to NKryp.
# Steps and the needed keys: docs/release.md. Needs PowerShell 7 or later (pwsh),
# Git for Windows (its bash runs nkryp-release.sh) and jq.
#
# Usage: release-win.ps1 [-Version patch|minor|major|X.Y.Z] [-Notes FILE] [-Draft] [-Rebuild]
#
# The script publishes the release. -Draft only uploads, so another machine can add its files
# and publish. Users get a published release after you promote it to stable in the NKryp admin.
# -Version sets the new version in tauri.conf.json, package.json, package-lock.json and
# Cargo.toml. Without it, the script keeps the current version.
#
# The script builds only when the build of this version is missing, or when a file that goes into
# the build is newer than it (see Get-NewerInput). -Rebuild always builds.
[CmdletBinding()]
param(
    [string]$Version,
    [string]$Notes,
    [switch]$Draft,
    [switch]$Rebuild
)

$ErrorActionPreference = 'Stop'

$Product = 'siphon'
# The full path: a plain `bash` can start the one of WSL.
$Bash = Join-Path $env:ProgramFiles 'Git/bin/bash.exe'
$KeyFile = Join-Path $HOME '.tauri/siphon.key'

function Fail([string]$Message) {
    [Console]::Error.WriteLine("error: $Message")
    exit 1
}

# Loads NAME=value lines from a file into the environment. A variable that is already set wins.
# The file is read as data, never run as a script.
function Import-EnvFile([string]$Path) {
    if (-not (Test-Path $Path -PathType Leaf)) { return }
    $n = 0
    foreach ($line in Get-Content $Path) {
        $n++
        $line = $line.Trim()
        if (-not $line -or $line.StartsWith('#')) { continue }
        if ($line.StartsWith('export ')) { $line = $line.Substring(7).TrimStart() }
        $i = $line.IndexOf('=')
        if ($i -lt 1) { Fail "$Path line $n has no NAME=value." }
        $name = $line.Substring(0, $i).Trim()
        $value = $line.Substring($i + 1).Trim()
        if ($name -notmatch '^[A-Za-z_][A-Za-z0-9_]*$') { Fail "$Path line $n has a bad name." }
        if ($value.Length -ge 2 -and ($value[0] -eq '"' -or $value[0] -eq "'") -and $value[-1] -eq $value[0]) {
            $value = $value.Substring(1, $value.Length - 2)
        }
        if (-not [Environment]::GetEnvironmentVariable($name)) {
            [Environment]::SetEnvironmentVariable($name, $value)
        }
    }
}

# Gives the first file that goes into the build and is newer than the file $Since, or $null. Not
# inputs: the dot folders of tools, *.local, build output, docs, the site, the release scripts and
# Markdown. Anything else counts, so a new input causes a build rather than a stale release.
function Get-NewerInput([string]$Since) {
    $ref = (Get-Item $Since).LastWriteTimeUtc
    $skip = 'node_modules', 'dist', 'publish', 'docs', 'site', 'scripts', 'src-tauri/target', 'src-tauri/gen'
    $pending = [System.Collections.Generic.Queue[string]]::new()
    $pending.Enqueue('.')
    while ($pending.Count -gt 0) {
        $dir = $pending.Dequeue()
        foreach ($item in Get-ChildItem -LiteralPath $dir -Force) {
            $rel = [IO.Path]::GetRelativePath((Get-Location).Path, $item.FullName).Replace('\', '/')
            if ($dir -eq '.' -and $item.Name.StartsWith('.')) { continue }
            if ($item.Name -like '*.local' -or $skip -contains $rel) { continue }
            if ($item.PSIsContainer) { $pending.Enqueue($item.FullName); continue }
            if ($item.Name -like '*.md' -or $item.Name -eq '.DS_Store') { continue }
            if ($item.LastWriteTimeUtc -gt $ref) { return $rel }
        }
    }
    return $null
}

# Gives the version after $Current (X.Y.Z): patch, minor, major or an exact X.Y.Z.
function Get-NextVersion([string]$Current, [string]$Want) {
    if ($Current -notmatch '^(\d+)\.(\d+)\.(\d+)$') { Fail "the current version $Current is not X.Y.Z." }
    $c = [version]$Current
    switch ($Want) {
        'patch' { return "$($c.Major).$($c.Minor).$($c.Build + 1)" }
        'minor' { return "$($c.Major).$($c.Minor + 1).0" }
        'major' { return "$($c.Major + 1).0.0" }
    }
    if ($Want -notmatch '^(\d+)\.(\d+)\.(\d+)$') { Fail '-Version must be patch, minor, major or X.Y.Z.' }
    if ([version]$Want -lt $c) { Fail "-Version $Want is lower than the current version $Current." }
    return $Want
}

# Writes version $New into every file that holds the app version.
function Set-AppVersion([string]$New) {
    $files = @(
        @{ Path = 'src-tauri/tauri.conf.json'; Pattern = '(?m)^(  "version": ")[^"]*(")' },
        @{ Path = 'src-tauri/Cargo.toml'; Pattern = '(?m)^(version = ")[^"]*(")' }
    )
    foreach ($f in $files) {
        $text = Get-Content -Raw $f.Path
        $text = [regex]::new($f.Pattern).Replace($text, "`${1}$New`${2}", 1)
        Set-Content -NoNewline -Path $f.Path -Value $text
    }
    npm version $New --no-git-tag-version --allow-same-version | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail 'npm could not set the version in package.json.' }
}

if (-not $IsWindows) { Fail 'this script works only on Windows.' }
if (-not (Test-Path $Bash -PathType Leaf)) { Fail "Git for Windows is not installed: $Bash not found." }
if (-not (Get-Command jq -ErrorAction Ignore)) { Fail 'jq is not installed.' }
Set-Location (Join-Path $PSScriptRoot '..')
Import-EnvFile '.env'

$conf = Get-Content 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json
$pubkey = $conf.plugins.updater.pubkey
if (-not $pubkey -or $pubkey.StartsWith('SET-ME')) {
    Fail 'plugins.updater.pubkey in src-tauri/tauri.conf.json has no public key. See docs/release.md.'
}
if (-not $env:NKRYP_API_KEY) { Fail 'the environment variable NKRYP_API_KEY is empty.' }
if ($Notes) {
    if (-not (Test-Path $Notes -PathType Leaf)) { Fail "notes file not found: $Notes" }
    $Notes = (Resolve-Path $Notes).Path
}

# Not $version: PowerShell ignores case, so that is the parameter $Version.
$appVersion = $conf.version
if ($Version) {
    $next = Get-NextVersion $appVersion $Version
    if ($next -ne $appVersion) {
        Set-AppVersion $next
        Write-Host "Version: $appVersion -> $next"
        $appVersion = $next
    }
}
$setup = "src-tauri/target/release/bundle/nsis/Siphon_${appVersion}_x64-setup.exe"

$reason = $null
if ($Rebuild) {
    $reason = '-Rebuild'
} elseif (-not (Test-Path $setup) -or -not (Test-Path "$setup.sig")) {
    $reason = "no signed build of $appVersion yet"
} elseif ((Get-Item "$setup.sig").LastWriteTimeUtc -lt (Get-Item $setup).LastWriteTimeUtc) {
    # `npm run tauri build` replaces the setup but leaves the .sig of the build before it.
    $reason = 'the last build is not signed'
} else {
    $changed = Get-NewerInput $setup
    if ($changed) { $reason = "$changed changed" }
}

if ($reason) {
    if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
        if (-not (Test-Path $KeyFile)) { Fail "no signing key: set TAURI_SIGNING_PRIVATE_KEY or create $KeyFile." }
        $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw $KeyFile
    }
    Write-Host "Building Siphon $appVersion for Windows (x64): $reason ..."
    npm run tauri -- build --bundles nsis --config src-tauri/tauri.release.conf.json
    if ($LASTEXITCODE -ne 0) { Fail 'the build failed.' }
} else {
    Write-Host "Nothing changed since the last build of Siphon $appVersion. Using it. (-Rebuild builds again.)"
}

if (-not (Test-Path $setup) -or -not (Test-Path "$setup.sig")) {
    Fail "the build wrote no $setup with a .sig file."
}

# The NSIS setup is the update file and the installer. Its .sig goes only to update/.
# nkryp-release.sh uploads every <os>-<arch> folder in publish/, so an old one must not stay there.
if (Test-Path publish) { Remove-Item publish -Recurse -Force }
$out = 'publish/windows-x64'
New-Item -ItemType Directory -Path "$out/update", "$out/installer" | Out-Null
Copy-Item $setup, "$setup.sig" "$out/update/"
Copy-Item $setup "$out/installer/"

$releaseArgs = @('--product', $Product, '--version', $appVersion, '--dir', 'publish')
if ($Notes) { $releaseArgs += '--notes', $Notes.Replace('\', '/') }
if (-not $Draft) { $releaseArgs += '--publish' }
& $Bash scripts/nkryp-release.sh @releaseArgs
exit $LASTEXITCODE
