# Build a release: signed-for-updates NSIS installer + latest.json for auto-updates.
#
#   powershell -ExecutionPolicy Bypass -File tools\release.ps1 -Notes "What changed"
#
# Output in release\<version>\:
#   Snow's Widgets_<version>_x64-setup.exe      give this to people / upload to the release
#   Snow's Widgets_<version>_x64-setup.exe.sig  updater signature
#   latest.json                                 upload to the same GitHub release
#
# The app checks https://github.com/<owner>/snows-widgets/releases/latest/download/latest.json
# (plugins.updater.endpoints in src-tauri\tauri.conf.json). Upload both the setup .exe and
# latest.json to a GitHub release and every installed copy offers the update.
#
# The updater private key lives outside the repo in %USERPROFILE%\.tauri\snows-widgets-updater.key.
# Back it up: without it, existing installs cannot accept future updates.

param(
    [string]$Notes = "",
    [string]$Owner = ""
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$key = Join-Path $env:USERPROFILE ".tauri\snows-widgets-updater.key"
if (-not (Test-Path $key)) { throw "Updater key not found: $key" }

$conf = Get-Content (Join-Path $repo "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$version = $conf.version
$endpoint = $conf.plugins.updater.endpoints[0]
if (-not $Owner) { $Owner = ($endpoint -split "/")[3] }
if ($Owner -eq "SNOW_GITHUB_OWNER") { Write-Warning "Set your GitHub user name in plugins.updater.endpoints (tauri.conf.json) before publishing." }

$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
Push-Location $repo
try { npx tauri build } finally { Pop-Location }
if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }

$nsis = Join-Path $repo "src-tauri\target\release\bundle\nsis"
$setup = Get-ChildItem $nsis -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "Installer for $version not found in $nsis" }
$sig = Get-Content "$($setup.FullName).sig" -Raw

$out = Join-Path $repo "release\$version"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $setup.FullName, "$($setup.FullName).sig" $out -Force

# GitHub replaces spaces and apostrophes in uploaded asset names with dots.
$assetName = ($setup.Name -replace "[ '’]", ".")
$latest = [ordered]@{
    version  = $version
    notes    = $Notes
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        "windows-x86_64" = @{
            signature = $sig.Trim()
            url       = "https://github.com/$Owner/snows-widgets/releases/download/v$version/$assetName"
        }
    }
}
$latest | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $out "latest.json") -Encoding utf8
Write-Host "Release files in $out"
