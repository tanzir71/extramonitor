# 09 Shipping without certificates

Everything comes from GitHub releases of the one public repo. Nothing is signed with a bought certificate.

| File | Built where | Notes |
|---|---|---|
| `extramonitor-1.0.0-windows-x64.zip` | This PC | `extramonitor.exe`, `extramonitord.exe`, `extramonitor-screen.exe`, `driver/`, `LICENSES/`, `README.txt` |
| `extramonitor-1.0.0-windows-arm64.zip` | This PC | No driver. Copy and extra screen only |
| `extramonitor_1.0.0_amd64.deb`, `extramonitor-1.0.0.x86_64.rpm` | WSL2, Ubuntu 24.04 (glibc 2.39) | `cargo-deb`, `cargo-generate-rpm`. Static FFmpeg as upstream does. Installs the udev rule, desktop entry, polkit file |
| AUR `extramonitor-bin` | | `packaging/aur/PKGBUILD` in the repo. Publishing needs the user's AUR account, leave it to them and hide the button until then |
| `extramonitor-1.0.0.apk` | This PC | See the key below |
| `SHA256SUMS.txt` | This PC | All files |

```powershell
gh release create v1.0.0 --title "ExtraMonitor 1.0.0" --notes-file packaging/notes-1.0.0.md (Get-ChildItem dist)
```

Then fill `docs/release.json` and push.

## Windows

- **SmartScreen** says "Windows protected your PC". The way through is More info, Run anyway. Every new unsigned version starts again from nothing, so release rarely at first.
- **Smart App Control**, where it is on, blocks the app and there is no way round. Say so. Never tell people to turn it off.
- Keep antivirus calm: no packer, no self-extracting file, no PowerShell in the app, no downloading of programs while running. The driver is in the zip.
- A `scoop` manifest in `packaging/scoop/extramonitor.json` so people can add the repo as a bucket. Test whether it avoids the SmartScreen question before saying so anywhere.
- Scan each zip on VirusTotal before releasing. If an engine flags it, report it as a false positive and wait.

## Android

An APK with no signature at all cannot be installed, so it is signed with a key we make ourselves. That is free and needs no account.

```powershell
keytool -genkeypair -v -keystore "$HOME\extramonitor-release.jks" -alias extramonitor -keyalg RSA -keysize 4096 -validity 20000
```

- The key and its password live outside the repo. Gradle reads them from `~/.gradle/gradle.properties`.
- **Tell the user to back the key up in two places.** If it is lost, nobody can update without uninstalling first, and the name cannot be registered with Google later.
- Publish the certificate's SHA-256 in the README.
- Obtainium: a link with the repo address and the filter `^extramonitor-[0-9.]+\.apk$`.
- From 2027 Google plans to check the developer of every app on certified Android devices, worldwide. Today that covers named stores in Brazil, Indonesia, Singapore and Thailand, and not files downloaded from a website. Whether to register (25 US dollars once, with ID) is the user's decision. Put a dated note in `README.md` under "Installing on Android" and nothing on the website.

## Linux

Files only, no repository in 1.0. Removing the package removes the udev rule and stops the user service. No Flatpak: it cannot use GNOME's direct route or the udev rule.

## Licence duties

The zip, packages and APK each carry `LICENSE` (GPL-3.0), `NOTICE.md`, and third-party licences: OpenDisplay, FFmpeg, x264, Virtual Display Driver (MIT), Conscrypt, ZXing, CameraX, Lucide (ISC), Host Grotesk and Spline Sans Mono (OFL), and the Rust crates (`cargo about`). x264 and FFmpeg are GPL in this build, which fits. The repo at the release tag is the source offer.

H.264 is covered by patents in some countries. Hardware encoders come with the graphics card. The bundled processor encoder is x264, as in upstream. Leave it as it is and do not give legal advice in the README.

## README

Written for search as well, see 10. In this order: one sentence, one picture (the desk), download table, "Why your computer warns you", what it works with, limits, how to check a file, building, credits. Link spacedesk once, neutrally: "An open source alternative to spacedesk. Not affiliated with datronicsoft."

## If the user changes their mind about signing

SignPath Foundation signs open source projects for free, and the display driver already comes from them. It would remove Smart App Control's block over time. It needs a released project and a public signing policy. Do nothing about it unless asked.
