#Requires -Version 7.0
<#
.SYNOPSIS
Publishes the files of one machine to an App Center release.

.DESCRIPTION
Creates the draft release (or continues when it exists), uploads the files, and publishes
the release when -Publish is set. The API key comes from the environment variable
APP_CENTER_API_KEY.

Folder layout:
  <Dir>/update/<file>       a file for the updater
  <Dir>/update/<file>.sig   its signature (required)
  <Dir>/installer/<file>    a file for the download page (no signature)

.EXAMPLE
./publish.ps1 -Server https://updates.example.com -App myapp -Version 1.2.0 -Os windows -Arch x64 -Dir ./out -Notes notes.md
#>
[CmdletBinding()]
param(
    [string]$Server,
    [string]$App,
    [string]$Version,
    [string]$Channel = 'stable',
    [string]$Notes,
    [string]$Os,
    [string]$Arch,
    [string]$Dir,
    [switch]$Publish
)

$ErrorActionPreference = 'Stop'

function Fail([string]$Message) {
    [Console]::Error.WriteLine("error: $Message")
    exit 1
}

# --- Check the input.
$apiKey = $env:APP_CENTER_API_KEY
if ([string]::IsNullOrWhiteSpace($apiKey)) { Fail 'the environment variable APP_CENTER_API_KEY is empty.' }

$missing = @()
foreach ($pair in @(@('Server', $Server), @('App', $App), @('Version', $Version), @('Os', $Os), @('Arch', $Arch), @('Dir', $Dir))) {
    if ([string]::IsNullOrWhiteSpace($pair[1])) { $missing += "-$($pair[0])" }
}
if ($missing.Count -gt 0) { Fail "missing parameter(s): $($missing -join ' ')" }

if ($Channel -cnotin 'stable', 'beta') { Fail '-Channel must be stable or beta.' }
if ($Os -cnotin 'windows', 'macos', 'linux') { Fail '-Os must be windows, macos or linux.' }
if ($Arch -cnotin 'x64', 'arm64', 'x86', 'armv7', 'universal') { Fail '-Arch must be x64, arm64, x86, armv7 or universal.' }
if ($Arch -ceq 'universal' -and $Os -cne 'macos') { Fail '-Arch universal works only with -Os macos.' }
if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { Fail "folder not found: $Dir" }
if ($Notes -and -not (Test-Path -LiteralPath $Notes -PathType Leaf)) { Fail "notes file not found: $Notes" }

$base = '{0}/v1/apps/{1}/releases' -f $Server.TrimEnd('/'), $App
$encVersion = [uri]::EscapeDataString($Version)
$headers = @{ Authorization = "Bearer $apiKey" }

# --- Collect the files and check the signatures before the first call.
function Get-DataFiles([string]$Folder) {
    if (-not (Test-Path -LiteralPath $Folder -PathType Container)) { return @() }
    @(Get-ChildItem -LiteralPath $Folder -File | Where-Object { $_.Name -notlike '*.sig' } | Sort-Object Name)
}

$updates = Get-DataFiles (Join-Path $Dir 'update')
$installers = Get-DataFiles (Join-Path $Dir 'installer')
foreach ($f in $updates) {
    if (-not (Test-Path -LiteralPath "$($f.FullName).sig" -PathType Leaf)) { Fail "signature file not found: $($f.FullName).sig" }
}
if ($updates.Count + $installers.Count -eq 0) { Fail "no files found in $(Join-Path $Dir 'update') or $(Join-Path $Dir 'installer')." }

# --- One API call. Returns an object with Status and Body.
function Invoke-Api {
    param([string]$Method, [string]$Uri, $Body, [string]$ContentType, $Form)
    $p = @{
        Method                 = $Method
        Uri                    = $Uri
        Headers                = $headers
        SkipHttpErrorCheck     = $true
        MaximumRedirection     = 0
    }
    if ($null -ne $Body) { $p.Body = $Body; $p.ContentType = $ContentType }
    if ($null -ne $Form) { $p.Form = $Form }
    try {
        $r = Invoke-WebRequest @p
    }
    catch {
        Fail "could not reach ${Uri}: $($_.Exception.Message)"
    }
    [pscustomobject]@{ Status = [int]$r.StatusCode; Body = [string]$r.Content }
}

function Stop-OnError([string]$What, $Response) {
    $detail = $null
    try { $detail = ($Response.Body | ConvertFrom-Json -ErrorAction Stop).detail } catch { }
    if ([string]::IsNullOrWhiteSpace($detail)) { $detail = $Response.Body }
    Fail "$What failed. Status $($Response.Status). $detail"
}

# --- 1. Create the draft.
$notesText = if ($Notes) { Get-Content -LiteralPath $Notes -Raw -Encoding utf8 } else { '' }
if ($null -eq $notesText) { $notesText = '' }
$json = [ordered]@{ version = $Version; channel = $Channel; notes = $notesText } | ConvertTo-Json -Compress

Write-Host "Creating release $Version ($Channel) for $App ..."
$r = Invoke-Api -Method Post -Uri $base -Body $json -ContentType 'application/json'
switch ($r.Status) {
    201 { Write-Host '  draft created.' }
    409 { Write-Host '  release exists already (draft from another machine). Continuing.' }
    default { Stop-OnError 'create release' $r }
}

# --- 2. Upload the files.
function Send-File([string]$Kind, [System.IO.FileInfo]$File) {
    $form = [ordered]@{
        file = $File
        kind = $Kind
        os   = $Os
        arch = $Arch
    }
    if ($Kind -eq 'update') {
        $sig = (Get-Content -LiteralPath "$($File.FullName).sig" -Raw).Trim()
        if ([string]::IsNullOrEmpty($sig)) { Fail "signature file is empty: $($File.FullName).sig" }
        $form.signature = $sig
    }
    Write-Host "Uploading ${Kind}: $($File.Name) ..."
    $r = Invoke-Api -Method Post -Uri "$base/$encVersion/artifacts" -Form $form
    if ($r.Status -ne 201) { Stop-OnError "upload of $($File.Name)" $r }
    $a = $r.Body | ConvertFrom-Json
    Write-Host "  done. size $($a.size), sha512 $($a.sha512)"
}

foreach ($f in $updates) { Send-File 'update' $f }
foreach ($f in $installers) { Send-File 'installer' $f }

# --- 3. Publish.
if ($Publish) {
    Write-Host "Publishing release $Version ..."
    $r = Invoke-Api -Method Post -Uri "$base/$encVersion/publish"
    if ($r.Status -ne 200) { Stop-OnError 'publish' $r }
    Write-Host '  published.'
}
else {
    Write-Host "Release $Version stays a draft. Run the last machine with -Publish."
}
