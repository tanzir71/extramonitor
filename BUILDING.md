# Building ExtraMonitor

Verified on 2026-12-18 against OpenDisplay 1.37.1 (`3b92c3cc724319d5d02adad3eaf279dc9dc15003`).

## Tool Versions Used

- **Windows host**: Windows 11 x64, Visual Studio 2022 Community (MSVC), `rustc 1.97.0`, `cargo 1.97.0`
- **Linux host (WSL2 / Ubuntu 24.04.5 LTS, glibc 2.39)**: `rustc 1.100.1`, FFmpeg 6.1 (`libavcodec-dev`, `libavformat-dev`, `libavutil-dev`, `libswscale-dev`), `libpipewire-0.3-dev`, GStreamer 1.24, GTK 4.14, `libdrm-dev`, `libva-dev`, `clang`, `nasm`
- **Android**: Microsoft OpenJDK `17.0.19`, Gradle `8.11.1`, Android SDK `compileSdk 36`, build-tools `36.1.0`
- **Desktop / Web tools**: Node `v24.23.0`, npm `11.6.2`

## Building Upstream Parts

### Windows (`windows/`)
```powershell
cd windows
cargo test --workspace
```
All 156 upstream Windows tests (`od-windows-sender` + `od-windows-receiver`) pass unmodified.

### Linux (`linux/`) in Ubuntu 24.04 WSL2 / Docker
```powershell
docker run --rm -v "${PWD}:/work" -w /work/linux extramonitor-linux-builder:24.04 cargo test --workspace
```
All upstream Linux workspace crates (`opendisplay-proto`, `opendisplay-session`, `od-sender`, `od-receiver`, `od-fake-sender`) build and pass all unit and loopback tests unmodified.

### Android (`Android/`)
Set `Android/local.properties` (`sdk.dir=...`, gitignored) and run:
```powershell
cd Android
.\gradlew.bat testDebugUnitTest assembleDebug --no-daemon
```
Builds and passes all unit tests unmodified.
