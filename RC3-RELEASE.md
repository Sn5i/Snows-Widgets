# Snow’s Widgets 0.6 RC3

The AppBar diagnostic log resets on launch. Within a session, it starts a fresh log when the next entry would exceed 1 MiB.

## Replay GPU compatibility

**AMD AMF tested. NVIDIA NVENC untested.**

The replay helpers choose the hardware encoder from graphics adapter 0. An Intel + NVIDIA laptop can report “No supported AMD AMF or NVIDIA NVENC H.264 encoder available” when Intel is adapter 0, even if it has an NVENC-capable NVIDIA GPU. Replay has no software encoder fallback.
