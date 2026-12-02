# Build a release: NSIS installer + latest.json for auto-updates.
#
#   powershell -ExecutionPolicy Bypass -File tools\release.ps1 -Notes "What changed"
#
# Output in release\<version>\ (plain file names, so GitHub keeps them as they are):
#   SnowsWidgets_<version>_x64-setup.exe      the installer: upload to the GitHub release
#   latest.json                               upload to the same release (auto-updates)
#   SnowsWidgets_<version>_x64-setup.exe.sig  updater signature (already inside latest.json)
#
# -Installer <path>  skips the build and only (re)creates the updater signature and latest.json
#                    for that installer. Used after the installer is code-signed (SignPath changes
#                    the file, so its updater signature must be made again).
#
# The updater key: $env:TAURI_SIGNING_PRIVATE_KEY if set (GitHub Actions secret), otherwise
# %USERPROFILE%\.tauri\snows-widgets-updater.key. Back it up: without it, existing installs
# cannot accept future updates.
#
# Installed apps check https://github.com/<owner>/snows-widgets/releases/latest/download/latest.json
# (plugins.updater.endpoints in src-tauri\tauri.conf.json).

param(
    [string]$Notes = "",
    [string]$Owner = "",
    [string]$Installer = ""
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot

# Translations: add new UI texts to Snow's Excel word list and copy it into the app.
& node (Join-Path $repo "tools\words.mjs")
if ($LASTEXITCODE -ne 0) { throw "Word list update failed (tools\words.mjs)" }

if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
    $key = Join-Path $env:USERPROFILE ".tauri\snows-widgets-updater.key"
    if (-not (Test-Path $key)) { throw "Updater key not found: set TAURI_SIGNING_PRIVATE_KEY or create $key" }
    $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $key -Raw
}
if ($null -eq $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "" }

$conf = Get-Content (Join-Path $repo "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$version = $conf.version
$endpoint = $conf.plugins.updater.endpoints[0]
if (-not $Owner) { $Owner = ($endpoint -split "/")[3] }

$out = Join-Path $repo "release\$version"
New-Item -ItemType Directory -Force $out | Out-Null
$assetName = "SnowsWidgets_${version}_x64-setup.exe"
$target = Join-Path $out $assetName

Push-Location $repo
try {
    if ($Installer) {
        # Re-sign an existing (e.g. code-signed) installer for the updater.
        if ((Resolve-Path $Installer).Path -ne (Join-Path (Resolve-Path $out).Path $assetName)) { Copy-Item $Installer $target -Force }
        Remove-Item "$target.sig" -ErrorAction SilentlyContinue
        npx tauri signer sign "$target"
        if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed" }
    } else {
        npx tauri build
        if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }
        $nsis = Join-Path $repo "src-tauri\target\release\bundle\nsis"
        $setup = Get-ChildItem $nsis -Filter "*_${version}_x64-setup.exe" | Select-Object -First 1
        if (-not $setup) { throw "Installer for $version not found in $nsis" }
        Copy-Item $setup.FullName $target -Force
        Copy-Item "$($setup.FullName).sig" "$target.sig" -Force
    }
} finally { Pop-Location }

$sig = Get-Content "$target.sig" -Raw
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
[IO.File]::WriteAllText((Join-Path $out "latest.json"), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
Write-Host "Release files in $out"
