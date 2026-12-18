Use a tablet, phone, Mac or old laptop as a second monitor for Windows and Linux.

![ExtraMonitor desk map showing a main display and a connected tablet](handover/screens/desktop-01-desk.png)

ExtraMonitor is free and open source (`GPL-3.0-only`), with no account, no cloud relay, and no tracking. Screens talk to your computer directly over Wi-Fi or USB cable, encrypted with TLS 1.3.

**Website:** [tanzir71.github.io/extramonitor](https://tanzir71.github.io/extramonitor/)

---

## Download

| Platform | Package | Notes |
|---|---|---|
| **Windows 10 / 11 (x64)** | [extramonitor-1.0.0-windows-x64.zip](https://github.com/tanzir71/extramonitor/releases/download/v1.0.0/extramonitor-1.0.0-windows-x64.zip) | Includes `extramonitor.exe`, `extramonitord.exe`, `extramonitor-screen.exe`, and signed Virtual Display Driver `25.7.23` |
| **Linux (Ubuntu / Debian)** | [extramonitor_1.0.0_amd64.deb](https://github.com/tanzir71/extramonitor/releases/download/v1.0.0/extramonitor_1.0.0_amd64.deb) | Built on Ubuntu 24.04 (`glibc 2.39`); installs udev rule, polkit policy, and systemd user unit |
| **Linux (Fedora / RHEL)** | [extramonitor-1.0.0.x86_64.rpm](https://github.com/tanzir71/extramonitor/releases/download/v1.0.0/extramonitor-1.0.0.x86_64.rpm) | Installs udev rule, polkit policy, and systemd user unit |
| **Android 8+ (API 26–36)** | [extramonitor-1.0.0.apk](https://github.com/tanzir71/extramonitor/releases/download/v1.0.0/extramonitor-1.0.0.apk) | Direct APK — or track updates in [Obtainium](https://apps.obtainium.imranr.dev/redirect?r=obtainium://add/https://github.com/tanzir71/extramonitor) with filter `^extramonitor-[0-9.]+\.apk$` |
| **Checksums** | [SHA256SUMS.txt](https://github.com/tanzir71/extramonitor/releases/download/v1.0.0/SHA256SUMS.txt) | SHA-256 hashes for all release files |
| **Mac, iPad, iPhone, Chromebook, any laptop** | **Nothing to install** | Press **Add a screen** on the PC and open the shown address in Safari, Chrome, Edge, or Firefox |

---

## Why your computer warns you

Nothing in ExtraMonitor is signed with a bought commercial certificate.

- **Windows SmartScreen:** Windows may say *"Windows protected your PC"*. Choose **More info**, then **Run anyway**. Every new unsigned release starts from zero SmartScreen reputation.
- **Windows Smart App Control:** On Windows 11 systems where Smart App Control is switched on, Windows blocks unsigned apps with no bypass. Do not turn Smart App Control off just to run ExtraMonitor.
- **Windows display driver:** To extend your desktop (not just mirror it), Windows needs a virtual display driver. ExtraMonitor bundles [Virtual Display Driver 25.7.23](https://github.com/VirtualDrivers/Virtual-Display-Driver), which is open source (MIT) and signed by **SignPath Foundation**. Windows asks twice: once for UAC, and once to trust the driver publisher. ExtraMonitor never imports certificates into Trusted Root. You can remove the driver from Settings at any time.
- **Installing on Android:** Android asks you to allow *"Install unknown apps"* for your browser or Obtainium.
  - *Note (checked December 2026):* Google has announced plans for 2027 to require developer registration on certified Android devices worldwide. Today that rule applies only in select countries/stores and does not block sideloaded APKs from GitHub Releases.

---

## What it works with

- **Main computer (extended desktop):**
  - Windows 10 and Windows 11 (x64)
  - Linux on Wayland: GNOME 48+, KDE Plasma 6.8+ (Plasma 6.7 works after signing out once), Hyprland 0.55+, Sway 1.10+
- **Extra screen (up to 4 at once):**
  - Android tablets and phones (Android 8 / API 26 or newer), via Wi-Fi or USB cable
  - Mac, iPad, iPhone, Chromebook, or any laptop in a browser (Safari, Chrome, Edge, Firefox) — nothing installed, encrypted over WebRTC
  - Another Windows or Linux PC running ExtraMonitor in **An extra screen** mode

### Guides
- [Use an Android tablet as a second monitor on Windows 11](https://tanzir71.github.io/extramonitor/android-tablet-second-monitor-windows/)
- [Use an Android tablet as a second monitor on Linux](https://tanzir71.github.io/extramonitor/android-tablet-second-monitor-linux/)
- [Use a phone as a second monitor, by USB or Wi-Fi](https://tanzir71.github.io/extramonitor/phone-as-second-monitor/)
- [Use a MacBook or iMac as a second monitor for a PC](https://tanzir71.github.io/extramonitor/mac-as-second-monitor-for-pc/)
- [Use an iPad as a second monitor for Windows, without an app](https://tanzir71.github.io/extramonitor/ipad-second-monitor-windows-no-app/)
- [Use an old laptop or Chromebook as a second monitor](https://tanzir71.github.io/extramonitor/laptop-as-second-monitor/)
- [An open source alternative to spacedesk](https://tanzir71.github.io/extramonitor/spacedesk-alternative/)

---

## Limits (version 1.0)

- Up to **4** extra screens at once.
- **No sound forwarding** in 1.0 (sound stays on the main PC).
- **Linux requires Wayland** (X11 sessions are not supported for extending).
- **No macOS host** (a Mac can be an extra screen in its browser, not the main computer).
- **No native iOS/iPadOS app** (use Safari, or enable *"Let OpenDisplay apps connect"* in Settings for OpenDisplay's unencrypted iPad app).
- **Emergency display restore (Windows):** If a virtual monitor ever stays stuck on your desktop, run the following command (works even from Windows Safe Mode):
  ```powershell
  extramonitor.exe --restore
  ```

---

## How to check a file

Every release includes `SHA256SUMS.txt`. Verify a download on Windows PowerShell:

```powershell
Get-FileHash .\extramonitor-1.0.0-windows-x64.zip -Algorithm SHA256
```

Or on Linux:

```bash
sha256sum -c SHA256SUMS.txt
```

**Android APK signing certificate SHA-256:**
```text
2B:9A:7B:43:D5:F2:1C:0D:E2:B9:3E:BF:EA:6C:89:5B:A5:8B:B0:D5:84:1C:3F:70:AC:9A:36:4D:66:F6:C5:FE
```

See [`SECURITY.md`](SECURITY.md) for the security model and encryption details.

---

## Building from source

See [`BUILDING.md`](BUILDING.md) for full local build instructions for Windows (MSVC), Linux (Ubuntu 24.04), Desktop (Tauri 2), WebRTC bridge (`str0m`), and Android (Gradle).

---

## Credits

ExtraMonitor is built on [OpenDisplay](https://github.com/opendisplay-app/opendisplay) (`GPL-3.0-only`, pinned commit in [`UPSTREAM.md`](UPSTREAM.md)). Full third-party notices and licences (including Virtual Display Driver, Moonlight low-latency MediaCodec options, FFmpeg/x264, `str0m`, `rustls`, Conscrypt, CameraX, ZXing, Lucide icons, and Host Grotesk / Spline Sans Mono fonts) are listed in [`NOTICE.md`](NOTICE.md).

An open source alternative to [spacedesk](https://www.spacedesk.net/). Not affiliated with datronicsoft.
