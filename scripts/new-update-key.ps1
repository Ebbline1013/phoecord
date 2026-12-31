# Makes the owner's minisign key for signing releases (audit finding A1 of 2.4.6). Run once, by the
# owner, on the owner's own computer. The secret key never goes into the repository, GitHub or CI.
#
# Usage: powershell -File scripts/new-update-key.ps1 [-SecretKey <path>] [-PublicKey <path>]
#
# Writes the public key to -PublicKey (default crates/phoecord-installer/update-key-2.pub, the key
# every release since 1.0.0 is signed with and scripts/sign-release.ps1 verifies against; commit
# it) and the secret key, encrypted with the password minisign asks for, to -SecretKey (default
# %USERPROFILE%\.minisign\phoecord-update.key, where sign-release.ps1 looks for it). Back the
# secret key and its password up offline: a lost key means installed copies cannot be updated
# automatically until they are reinstalled by hand.
#
# Rotating to a new key: installed copies only accept the public keys compiled into them
# (update-key.pub up to 0.10.4, update-key-2.pub since 1.0.0, both checked by release.yml), so a
# new key needs a new file (say update-key-3.pub) that the verifier, release.yml and
# sign-release.ps1's default have learned first, shipped in a release signed with the old key.
# Only then run this with -PublicKey crates/phoecord-installer/update-key-3.pub and a new
# -SecretKey. This script refuses to replace a public key file that already holds a key.
# Needs minisign (winget install jedisct1.minisign).
param(
    [string]$SecretKey = (Join-Path $env:USERPROFILE '.minisign\phoecord-update.key'),
    [string]$PublicKey = 'crates/phoecord-installer/update-key-2.pub'
)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

# minisign from PATH, or the x64 build winget unpacks (its alias is not always on PATH).
function Find-Minisign {
    $c = Get-Command minisign -ErrorAction SilentlyContinue
    if ($c) { return $c.Source }
    $w = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\jedisct1.minisign_Microsoft.Winget.Source_8wekyb3d8bbwe\minisign-win64\x86_64\minisign.exe'
    if (Test-Path $w) { return $w }
    throw 'minisign not found: winget install jedisct1.minisign'
}
$minisign = Find-Minisign
if (Test-Path $SecretKey) {
    throw "$SecretKey already exists; refusing to replace a release key"
}
$pub = $PublicKey
if ((Test-Path $pub) -and (Get-Content $pub | Where-Object { $_.Trim() }).Count -gt 1) {
    throw "$pub already holds a key; replacing it cuts every installed copy off automatic updates (see the rotation note at the top of this script)"
}

New-Item -ItemType Directory -Force (Split-Path $SecretKey) | Out-Null
# -f: overwrite the placeholder public key file; minisign asks for the password twice.
& $minisign -G -f -p $pub -s $SecretKey
if ($LASTEXITCODE -ne 0) { throw 'minisign -G failed' }

# The format the verifier reads (crates/phoecord-installer/src/update.rs): a comment line, then
# the base64 key line. Anything else would make every update refused, so say so now.
$lines = @(Get-Content $pub | Where-Object { $_.Trim() })
if ($lines.Count -ne 2 -or $lines[0] -notmatch '^untrusted comment: minisign public key [0-9A-Fa-f]+$' -or $lines[1] -notmatch '^RW[A-Za-z0-9+/]{54}$') {
    throw "$pub is not in minisign public key format (comment line, then the RW... key line); do not commit it"
}

Write-Host ""
Write-Host "public key: $pub (commit it)"
Write-Host "secret key: $SecretKey (back it up offline with its password; never commit or upload it)"
