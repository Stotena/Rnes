param(
    [string]$Version
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
if (-not $Version) {
    $cargo = Get-Content (Join-Path $root "Cargo.toml") -Raw
    $match = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "Could not read the version from Cargo.toml"
    }
    $Version = $match.Groups[1].Value
}

$exe = Join-Path $root "target\release\rnes.exe"
if (-not (Test-Path $exe)) {
    Push-Location $root
    try {
        cargo build --release --locked
    }
    finally {
        Pop-Location
    }
}

$dist = Join-Path $root "dist"
$stage = Join-Path $dist "Rnes-$Version-win64"
$zip = Join-Path $dist "Rnes-$Version-win64.zip"

if (Test-Path $stage) {
    Remove-Item $stage -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $stage | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stage "cheats") | Out-Null

Copy-Item $exe $stage
foreach ($file in @("README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "CHANGELOG.md")) {
    Copy-Item (Join-Path $root $file) $stage
}
Copy-Item (Join-Path $root "docs") $stage -Recurse

$cheatReadme = @"
Rnes cheat database folder
==========================

Rnes ships with a cheat collection compiled into the executable. To use a
different Jnes-format collection, put it here as cheats.cht (or Jnes.cht), or
choose it from Cheats > Change... inside the app.

This folder is optional. Rnes also looks for cheats.cht beside rnes.exe, in
the working directory, and at the path in the RNES_CHEAT_DB environment
variable.
"@
Set-Content -Path (Join-Path $stage "cheats\README.txt") -Value $cheatReadme -Encoding ASCII

if (Test-Path $zip) {
    Remove-Item $zip -Force
}
Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash
$hashFile = "$zip.sha256"
Set-Content -Path $hashFile -Value "$hash  Rnes-$Version-win64.zip" -Encoding ASCII

Write-Host "Wrote $zip"
Write-Host "Wrote $hashFile"
