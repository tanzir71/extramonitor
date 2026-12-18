# 08 Milestones

Each ends with a commit, a push, and the check. Milestones 1 and 3 need nothing but this PC. Where a check needs a tablet or a real Linux desktop and you have none, write the steps in `TESTING.md` and go on.

## 0. Ground
Create the repo. Import upstream as in 02. Add `LICENSE`, `NOTICE.md`, `UPSTREAM.md`, `product.json`, this `handover/` folder and `START-HERE.md`.
Build all four upstream parts unchanged: `windows/` with MSVC, `linux/` in WSL2, `Android/` with Gradle, and run their unit tests.
**Check:** all build. Write versions and any fix into `BUILDING.md`.

## 1. Website
`docs/` as in 06, in its "before there is a release" state, and the join page. Turn on Pages from `main`, folder `/docs`:
`gh api -X POST repos/tanzir71/extramonitor/pages -f "source[branch]=main" -f "source[path]=/docs"`
Then the guide pages and the head of every page as in 10-SEARCH.
**Check:** the live page matches the pictures at 1440 and 390, the guide page matches `landing-guide-1440`. The calendar drags across the gap. Lighthouse as in 06.

## 2. Engine, plain
`engine/` with state, contract, role, and upstream inside. Windows: threads on the library. Linux: children with `--events json`. Extra screen: receiver child. No encryption yet, behind a build flag that can never reach a release.
**Check:** `extramonitord --say state` prints valid state. A script sends `connect` and the mock receiver from `tools/android` gets pictures, on Windows and in WSL2 headless.

## 3. The window
`desktop/` against `contract/state-examples.json` first (`npm run mock`, with a picker for every example), then the real engine. All desktop screens and panels, both themes, tray, drag, keyboard.
**Check:** each example matches its picture. Every request in `ipc.ts` is sent by something on screen. Window closed means no webview process.

## 4. Android
New `ui/`, fonts, icon, package name. Keep the stream code. Home, in use, controls, lost, settings, scan (reads the code, does not use it yet). Keys, as in 02, on both systems.
**Check:** the APK installs on an emulator (API 26 and 36) and matches the pictures. The scripted sender shows a moving picture. Pulling the sender keeps the last picture and shows the card.

## 5. Trust
`link/`: keys, sessions, code pairing, number pairing, pointer relay. Kotlin side `TlsLink`. Plain mode behind its setting. Remove the flag from milestone 2.
**Check:** unit tests for the number (same on both ends; changes if one print changes; a wrong reveal is refused), a used code, an expired code, an unknown print. Delay difference with the link under 1 ms median over loopback. With Wireshark or `pktmon`, nothing readable on the wire.

## 6. Nothing stays broken
Everything in 07 and the return of windows. Reconnecting through sleep, Wi-Fi change, cable pulled.
**Check:** each problem forced once on purpose, by hand or with a debug request, shows its panel and its button fixes it. 50 automatic reconnects with the mock receiver, no manual step, no leftover virtual monitor. **Hand test H6:** the same with a real tablet.

## 7. Any browser
`web/` as in `11-BROWSER.md`: the page, the question, the bridge, full screen, lost and back. Both ways in: the address, and "Use the browser instead" on the join page.
**Check:** with Playwright driving the installed Chrome and Edge (`channel`, its own Chromium has no H.264), and Firefox if it offers H.264, open the page at this PC's network address (not localhost), join, show a moving picture for 5 minutes, send a touch back, and come back alone after the link is cut. The port is closed afterwards. Run once with hardware decoding off (`--disable-accelerated-video-decode`), where Chrome stops listing the High profile. **Hand test H7:** Safari on a Mac and on an iPad, Chrome on a Chromebook or an old laptop: picture sharp, pointer, touch, scrolling, full screen, does the device fall asleep, delay filmed as in 10.

## 8. Linux for real
Graphics card encoding, accessory cable, udev rule, packages, the header bar.
**Check:** `doctor` names a graphics card encoder on Intel or AMD. **Hand test H8** on real GNOME 48+ and Plasma 6.8+ sessions, not headless: right size, right place, touch, sleep and wake, cable in and out.

## 9. Cable on Windows
USB tethering, the tablet's cable card, adb if present.
**Check:** hand test H9: plug in, press one button on the tablet, joined by cable, the computer's internet still works.

## 10. Sharp and quick
Text settles sharp, the two picture modes, delay stages, battery saver. Measure.
**Check:** film tablet and monitor together at 240 pictures a second, a millisecond counter on both, 50 samples each for Wi-Fi and cable. Compare with the reading in the app, they should agree within 8 ms. Put the result in `docs/numbers.json` and `docs/measurements.md` with the method.
Two experiments, each at most a day, written up either way:
- Video by QUIC datagrams (`quinn`) against TLS over TCP, same network, 10 minutes each. Keep it for 1.1 only if the 95th percentile drops by a third.
- Accessory mode on Windows with WinUSB bound to one tablet. Promise "no developer mode" on Windows only if this works and can be undone.

## 11. Release 1.0.0
Packages, checksums, `release.json`, README, `SECURITY.md`, Obtainium link, as in 09. Open the guide pages to search engines as in 10, and correct them to what was built.
**Check:** on a clean Windows user account, from the website to a joined tablet in under 5 minutes, warnings included. On clean Fedora and Ubuntu machines, the package installs, works, and leaves nothing behind when removed.

If time runs short, cut in this order: 9, the Hyprland and Sway hand tests, number pairing (keep the code), the laptop as an extra screen. Never cut 5, 6 or 7.
