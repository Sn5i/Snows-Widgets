# Stage the clipping runtime in src-tauri\runtime (bundled into the installer as-is).
#
#   powershell -ExecutionPolicy Bypass -File tools\stage-runtime.ps1 -ObsDir <OBS 33.0.1 folder>
#
# -ObsDir is the official OBS Studio 33.0.1 Windows zip, extracted (the folder that contains
# bin\64bit\obs.dll). Only what clipping needs is copied (about 75 MB instead of the full
# 590 MB OBS install): libobs and its DLLs, the 7 modules the helpers load, the encoder probe
# programs, and the license texts. No Qt, browser source, OBS frontend, debug symbols or
# third-party plugins.
#
# Build the helpers first:
#   cmake -S native\obs_host -B native\obs_host\build -G "Visual Studio 17 2022" -A x64
#   cmake --build native\obs_host\build --config Release   (same for native\obs_mixer)
# Without -ObsDir the script only refreshes the helpers and probe programs in an existing runtime.

param([string]$ObsDir = "")
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $repo "src-tauri\runtime"
$modules = "win-capture", "win-wasapi", "obs-ffmpeg", "obs-outputs", "obs-x264", "obs-nvenc", "obs-qsv11"

if ($ObsDir) {
    $srcBin = Join-Path $ObsDir "bin\64bit"
    if (-not (Test-Path (Join-Path $srcBin "obs.dll"))) { throw "Not an OBS folder (bin\64bit\obs.dll missing): $ObsDir" }
    $obs = Join-Path $runtime "obs"
    if (Test-Path $obs) { Remove-Item $obs -Recurse -Force }
    $bin = New-Item -ItemType Directory -Force (Join-Path $obs "bin\64bit")
    $skip = '^(Qt6.*|obs64\.exe|obs-frontend-api\.dll|obs-scripting\.dll|lua51\.dll)$'
    Get-ChildItem $srcBin -File | Where-Object { $_.Extension -ne ".pdb" -and $_.Name -notmatch $skip } | Copy-Item -Destination $bin
    # OBS 33 keeps its plugins in obs-plugins\64bit; the helpers look in core\<name>\ first.
    foreach ($m in $modules) {
        $dll = Join-Path $ObsDir "obs-plugins\64bit\$m.dll"
        if (-not (Test-Path $dll)) { $dll = Join-Path $ObsDir "core\$m\$m.dll" }
        if (-not (Test-Path $dll)) { Write-Warning "$m not found; that part of clipping will be missing"; continue }
        $dest = New-Item -ItemType Directory -Force (Join-Path $obs "core\$m")
        Copy-Item $dll $dest
        foreach ($data in (Join-Path $ObsDir "data\obs-plugins\$m"), (Join-Path $ObsDir "core\$m\data")) {
            if (Test-Path $data) { Copy-Item $data (Join-Path $dest "data") -Recurse -Force; break }
        }
    }
    Copy-Item (Join-Path $ObsDir "data\libobs") (New-Item -ItemType Directory -Force (Join-Path $obs "data")) -Recurse -Force
    # The helpers add this folder to their DLL search path and fail if it is missing. The installer
    # drops empty folders, so keep a file in it.
    $plugins = New-Item -ItemType Directory -Force (Join-Path $obs "obs-plugins\64bit")
    Set-Content (Join-Path $plugins "README.txt") "This folder must exist: the clipping helpers add it to their DLL search path. It is intentionally empty (no third-party OBS plugins are bundled)."
    Write-Host "staged trimmed OBS runtime from $ObsDir"
}

$helpers = @{
    "native\obs_host\build\Release\snow-obs-host.exe"  = "snow-obs-widget.exe"
    "native\obs_mixer\build\Release\snow-obs-host.exe" = "snow-obs-mixer.exe"
}
foreach ($source in $helpers.Keys) {
    $path = Join-Path $repo $source
    if (Test-Path $path) { Copy-Item $path (Join-Path $runtime $helpers[$source]) -Force; Write-Host "installed $($helpers[$source])" }
    else { Write-Warning "Build missing: $path (keeping the existing helper)" }
}

# libobs starts these encoder probes from the running program's folder; without them AMD AMF,
# NVIDIA NVENC or Intel QuickSync never register.
$obsBin = Join-Path $runtime "obs\bin\64bit"
foreach ($probe in "obs-amf-test.exe", "obs-nvenc-test.exe", "obs-qsv-test.exe", "obs-ffmpeg-mux.exe") {
    $source = Join-Path $obsBin $probe
    if (Test-Path $source) { Copy-Item $source (Join-Path $runtime $probe) -Force }
    else { Write-Warning "$probe not found in the OBS runtime; that encoder cannot register" }
}

# License texts shipped with the installer.
$licenses = New-Item -ItemType Directory -Force (Join-Path $runtime "licenses")
if ($ObsDir -and (Test-Path (Join-Path $ObsDir "COPYING"))) { Copy-Item (Join-Path $ObsDir "COPYING") (Join-Path $licenses "OBS-Studio-GPL-2.0.txt") -Force }
$font = Join-Path $repo "node_modules\@fontsource\pixelify-sans\LICENSE"
if (Test-Path $font) { Copy-Item $font (Join-Path $licenses "Pixelify-Sans-OFL-1.1.txt") -Force }
if (-not (Test-Path (Join-Path $licenses "OBS-Studio-GPL-2.0.txt"))) { Write-Warning "Add OBS's COPYING as runtime\licenses\OBS-Studio-GPL-2.0.txt before releasing" }
