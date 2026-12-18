# ExtraMonitor — Manual & Hardware Testing Checklist (`TESTING.md`)

Automated unit, integration, security, and Playwright browser checks are run locally during development. The items below require physical hardware, an interactive desktop session, or external account access and should be verified on real devices before tagging a public release.

---

## H2 — Interactive Windows Desktop Duplication
1. Run `extramonitord.exe` from an interactive Windows desktop session (non-service / non-headless session so DXGI `DuplicateOutput1` has desktop access).
2. Connect an Android tablet or `tools/android/mock-receiver.py` and verify live H.264 frames stream smoothly with low CPU.

## H4 — Android App on Physical Devices (API 26 & API 36)
1. Install `app-debug.apk` (or release APK) on an Android 8.0 (API 26) and Android 16 (API 36) tablet/phone.
2. Verify all 11 screens match `handover/screens/android-*.png`: home, scanning, joined, 3-finger controls pill, link lost (dimmed last picture stays for 10 min), settings, and key/text typing from soft keyboard into both Windows and Linux.

## H6 — Real Tablet Recovery & Resilience (`07-PROBLEMS.md`)
1. Pair a real Android tablet with ExtraMonitor on Windows and Linux.
2. Verify **screen-off** recovery: disable the virtual monitor in Windows Display Settings while connected -> wait 2 seconds -> confirm the "Windows turned this screen off" panel appears -> click "Turn it on" and confirm `SetDisplayConfig` restores it. Disable it again within 60 seconds and confirm "Copy a bug report" appears as the primary button.
3. Verify **window return**: place two windows on the tablet, disconnect or sleep the tablet, drag one window to a new spot on the main monitor, leave the other untouched, wake/reconnect the tablet -> confirm the untouched window returns to the tablet and the user-moved window stays where you moved it.
4. Verify **resilience without errors**: sleep and wake the tablet, switch Wi-Fi between 2.4 GHz and 5 GHz, sleep and wake the computer, unplug USB cable while Wi-Fi is available (virtual monitor stays for 10 s so windows do not jump), and change main display resolution.
5. Verify **Safe Mode restore**: run `extramonitor.exe --restore` (or `extramonitord.exe --restore`) and confirm every virtual display detaches immediately.

---

## H7 — Any Browser on Real Devices (`11-BROWSER.md`)
Automated Playwright E2E verified installed Chrome (including silent reconnect after link cut and `--disable-accelerated-video-decode` Main profile negotiation) and Microsoft Edge over the PC's real LAN IP on ports `9013/tcp` and `9014/udp`. Verify on additional physical devices:
1. **Safari on macOS** and **Safari on iPadOS** (also verify `"Full screen"` button hides on iPhone where `document.fullscreenEnabled` is false).
2. **Chrome on a Chromebook or old laptop**: verify crisp text, pointer overlay, touch/pen pressure, scrolling, full screen, and check whether the device falls asleep while streaming (if so, enable the sleep-hint line for that device kind).
3. **5-minute soak test** on LAN Wi-Fi + film delay at 240 fps as in Milestone 10.

---

## H8 — Linux on Real Wayland Desktops (`04-ENGINE.md` / `08-MILESTONES.md`)
Automated Ubuntu 24.04 checks verified all 187 `od-sender` tests (including VA-API/NVENC paths and the 10-frame Annex-B encoder probe), `extramonitor-link` with `nusb`, and all 14 `extramonitord` tests. Verify on real Intel/AMD/NVIDIA Linux desktops (not headless):
1. Run `od-sender doctor` on Intel or AMD hardware and confirm `VA-API (hardware)` passes the 10-frame probe (or `NVENC (hardware)` on NVIDIA).
2. Install `ExtraMonitor-1.0.0-linux-amd64.deb` (Ubuntu/Debian) or `.rpm` (Fedora) and confirm udev rule (`60-extramonitor.rules`), polkit policy, systemd user unit (`extramonitord.service`), and desktop entry install cleanly — and leave nothing behind on removal.
3. On real **GNOME 48+** and **Plasma 6.8+** sessions: verify virtual screen size (including GNOME 48 resize check), placement on the desk map, touch/pen input, sleep & wake, and Android USB cable plug-in/out (AOA via `nusb` without developer mode).

---

## H9 — Cable on Windows (`04-ENGINE.md` / `08-MILESTONES.md`)
1. Connect a real Android tablet to a Windows PC over Wi-Fi, then plug in a USB cable.
2. Confirm the tablet displays the `"A cable is plugged in"` card (`"Open USB tethering"` / `"Stay on Wi-Fi"`).
3. Tap `"Open USB tethering"`, toggle USB tethering on, and confirm ExtraMonitor detects the RNDIS/NCM interface, upgrades the link to Cable, and preserves the PC's internet connectivity via `--elevated usb-metric` (`"Keep using this computer's own internet?"`).
4. Verify `"Stay on Wi-Fi"` suppresses the card for that computer on subsequent cable plug-ins.
5. Verify adb fallback works if `adb` is already installed on PATH, without ever installing `adb`.

---

## H10 — 240 fps Glass-to-Glass Latency Film (`08-MILESTONES.md`)
1. Place a physical Android tablet (or iPad) next to the main monitor running a high-contrast millisecond counter across both screens.
2. Film both screens together at **240 fps** and take **50 samples** over 5 GHz Wi-Fi and **50 samples** over USB cable.
3. Verify the in-app delay reading agrees with the filmed median within **8 ms** and that `"Sharp text"` converges crisp small text within 300 ms while `"Save battery"` caps at 30 fps.
4. Record the measured medians, p95, hardware, and date in `docs/numbers.json` (setting `"measured": true`) and `docs/measurements.md`.

---

## H11 — Release 1.0.0 Pre-Publish & User-Only Launch Steps (`09-RELEASE.md` & `10-SEARCH.md`)

### Pre-Publish Verification
1. **Back up the Android signing keystore in TWO safe places immediately:**
   - Keystore file (outside repo): `C:\Users\tanzir\extramonitor-release.jks`
   - Gradle properties: `C:\Users\tanzir\.gradle\gradle.properties`
   - Certificate SHA-256: `2B:9A:7B:43:D5:F2:1C:0D:E2:B9:3E:BF:EA:6C:89:5B:A5:8B:B0:D5:84:1C:3F:70:AC:9A:36:4D:66:F6:C5:FE`
   - If lost, existing Android installs cannot update in place without uninstalling first.
2. **VirusTotal scan:** Upload `dist/extramonitor-1.0.0-windows-x64.zip` to VirusTotal before publishing. If any engine flags a false positive, report it and wait before releasing.
3. **Clean Windows user account (< 5 minutes):** Unzip `dist/extramonitor-1.0.0-windows-x64.zip` on a clean Windows user account, click through SmartScreen ("More info" -> "Run anyway"), install Virtual Display Driver `25.7.23`, and join a tablet in under 5 minutes.
4. **Clean Linux machines (Ubuntu 24.04 & Fedora):** Install `dist/extramonitor_1.0.0_amd64.deb` (and `.rpm`), confirm it works, then uninstall and verify udev rule, polkit file, and systemd user unit are cleanly removed.
5. **Publish `v1.0.0`:** Once checks 1–4 pass, run `.\packaging\publish-release.ps1` to create GitHub Release `v1.0.0`, populate `docs/release.json`, remove `noindex` from the 6 guide pages, update `docs/sitemap.xml` to all 8 pages, and push `main`.
6. **Scoop & AUR:** Test whether installing via `packaging/scoop/extramonitor.json` avoids SmartScreen before mentioning it anywhere. Publish `packaging/aur/PKGBUILD` to AUR (`extramonitor-bin`) using your AUR account and update the Linux guide once live.

### User-Only Search & Discovery Steps (`10-SEARCH.md`)
1. Add `https://tanzir71.github.io/extramonitor/` in **Google Search Console** and **Bing Webmaster Tools**, add their verification meta tag to `docs/index.html`, and submit `sitemap.xml`.
2. Add a link to `https://tanzir71.github.io/extramonitor/` from **tanziro.com**.
3. After `v1.0.0` is live, list ExtraMonitor on **AlternativeTo** as an open source alternative to spacedesk, Duet Display, and Deskreen.
4. *(Optional)* If you register a custom domain (e.g., `extramonitor.app`): update `site` in `product.json`, add `docs/CNAME`, and rebuild/push.
