# ExtraMonitor 1.0.0

Turn an Android tablet, iPad, Mac, phone, Chromebook or old laptop into a real second monitor for Windows 10/11 and Linux (Wayland: GNOME 48+, Plasma 6.8+, Hyprland, Sway). Free, open source (`GPL-3.0-only`), no account, no tracking.

## Highlights
- **Direct desk map:** drag screens into their real physical positions next to your monitor with millimetre snapping and window-position memory.
- **Any browser, nothing to install:** open your PC's local address on a Mac, iPad, Chromebook, or old laptop to join over encrypted WebRTC (`H.264` profile negotiation for High, Main, and Constrained Baseline).
- **Encrypted by default:** mutual TLS 1.3 (`extramonitor-link`) with QR pairing, 4-digit commit-reveal confirmation, and ChaCha20-Poly1305 UDP pointer relay.
- **Linux first-class:** VA-API and NVENC hardware encoding with a 10-frame startup verification probe, Android Open Accessory USB cable without developer mode (`nusb` + udev rule), systemd user unit.
- **Windows recovery:** bundled SignPath-signed Virtual Display Driver `25.7.23`, one-step 4-screen setup, automatic `screen-off` detection, USB tethering cable support with interface metric preservation, and Safe Mode `extramonitor.exe --restore`.
- **Sharp text & telemetry:** text-settles-sharp repeat refinement, `"Sharp text"` vs `"Smooth motion"` modes, 30 fps `"Save battery"`, and live stage delay breakdown (`Compress / Send / Unpack / Show`).

## Checksums
Verify downloads against `SHA256SUMS.txt`.
