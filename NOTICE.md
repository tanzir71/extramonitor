# Third-Party Notices and Modifications

ExtraMonitor is licensed under the GNU General Public License v3.0 only (`GPL-3.0-only`). See `LICENSE`.

## Upstream Basis

ExtraMonitor is built on **OpenDisplay** (https://github.com/peetzweg/opendisplay),
copyright OpenDisplay contributors, licensed under `GPL-3.0-only`.
Imported from commit `3b92c3cc724319d5d02adad3eaf279dc9dc15003` (release 1.37.1) on 2026-12-18.

### Prominent Notice of Modifications (GPL-3.0 Section 5(a))

Changes made to OpenDisplay source files by ExtraMonitor (starting 2026-12-18):
- Added ExtraMonitor engine (`engine/`), TLS/pairing/pointer relay (`link/`), WebRTC browser screen bridge (`web/`), and Tauri desktop window (`desktop/`).
- Rewrote the Android UI (`Android/app/src/main/java/.../ui/`) with ExtraMonitor design tokens, fonts, icons, keyboard support, and TLS pairing.
- Added `--events json` and `--dial` flags and VA-API/NVENC hardware encoding to `linux/crates/od-sender`.
- Added H.264 profile selection, keyboard input injection, and text-settles-sharp refinement to `windows/sender`.

## Bundled and Referenced Components

- **Virtual Display Driver 25.7.23** (VirtualDrivers / MikeTheTech), MIT License, signed by SignPath Foundation.
- **Moonlight Android** (https://github.com/moonlight-stream/moonlight-android), GPL-3.0 — vendor low-latency MediaCodec option keys referenced for Android video decoding.
- **FFmpeg** & **x264**, GPL-3.0 — video encoding on Linux.
- **Conscrypt** (`org.conscrypt:conscrypt-android`), Apache-2.0 — TLS 1.3 provider on Android 8 and 9.
- **CameraX** and **ZXing core**, Apache-2.0 — QR code scanning on Android.
- **Lucide Icons**, ISC License (`handover/assets/LICENSE-Lucide.txt`).
- **Host Grotesk** and **Spline Sans Mono** fonts, SIL Open Font License 1.1 (`handover/assets/fonts/`).
- **Default Desk Wallpaper**, photograph by Alessio Soggetti on Unsplash (Unsplash License, free to use and redistribute as part of the app).
