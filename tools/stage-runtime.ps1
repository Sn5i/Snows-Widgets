# Stage the clipping runtime in src-tauri\runtime (bundled into the installer as-is).
#
# * Installs the freshly built native helpers:
#     native\obs_host\build\Release\snow-obs-host.exe  -> runtime\snow-obs-widget.exe
#     native\obs_mixer\build\Release\snow-obs-host.exe -> runtime\snow-obs-mixer.exe
# * Puts OBS's encoder probe programs next to them. libobs launches obs-amf-test.exe,
#   obs-nvenc-test.exe and obs-qsv-test.exe from the folder of the running program; if a probe
#   is missing there, that encoder (AMD AMF, NVIDIA NVENC, Intel QuickSync) never registers.
# * Keeps a one-time backup of the previous helpers in runtime\backup.
#
# Build the helpers first:
#   cmake -S native\obs_host -B native\obs_host\build -G "Visual Studio 17 2022" -A x64
#   cmake --build native\obs_host\build --config Release   (same for native\obs_mixer)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $repo "src-tauri\runtime"
$obsBin = Join-Path $runtime "obs\bin\64bit"
if (-not (Test-Path (Join-Path $obsBin "obs.dll"))) { throw "OBS runtime not found in $obsBin" }

$backup = Join-Path $runtime "backup"
New-Item -ItemType Directory -Force $backup | Out-Null
foreach ($name in "snow-obs-widget.exe", "snow-obs-mixer.exe") {
    $current = Join-Path $runtime $name
    $saved = Join-Path $backup $name
    if ((Test-Path $current) -and -not (Test-Path $saved)) { Copy-Item $current $saved }
}

$helpers = @{
    "native\obs_host\build\Release\snow-obs-host.exe"  = "snow-obs-widget.exe"
    "native\obs_mixer\build\Release\snow-obs-host.exe" = "snow-obs-mixer.exe"
}
foreach ($source in $helpers.Keys) {
    $path = Join-Path $repo $source
    if (-not (Test-Path $path)) { throw "Build missing: $path" }
    Copy-Item $path (Join-Path $runtime $helpers[$source]) -Force
    Write-Host "installed $($helpers[$source])"
}

foreach ($probe in "obs-amf-test.exe", "obs-nvenc-test.exe", "obs-qsv-test.exe", "obs-ffmpeg-mux.exe") {
    $source = Join-Path $obsBin $probe
    if (Test-Path $source) {
        Copy-Item $source (Join-Path $runtime $probe) -Force
        Write-Host "placed $probe next to the helpers"
    } else {
        Write-Warning "$probe not found in the OBS runtime; that encoder cannot register"
    }
}
