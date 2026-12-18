# 01 Brief

## In one line

ExtraMonitor turns an Android tablet, an iPad, a Mac or any old laptop into an extra screen for a Windows or Linux PC. Free, open source, no account.

The name says what people search for: "extra monitor for laptop" is a common search, and "monitor" beats "screen" in this field. The reasons and the checks are in `10-SEARCH.md`. It lives in one place, `product.json` (`name`, `repo`, `site`).

## Why it can win

spacedesk's forum shows what hurts. A rough count of the 280 most recent help topics by title:

| What people ask about | Share | What ExtraMonitor does |
|---|---|---|
| Cannot find, connect or stay connected | 18% | Pair once by QR code, then connect alone. Check the firewall and offer the fix |
| Install, update, remove | 17% | A zip to unzip, one driver step, one way to remove it |
| Black screen while connected | 14% | Notice when Windows has the screen switched off, and switch it on |
| Cable fails or drops | 10% | Fall back to Wi-Fi without losing the windows |
| Slow or broken picture | 8% | Graphics card encoding on both systems, real delay reading |
| Touch, pen, keyboard | 7% | Tested per system, limits written down |

So the product competes on **setup, recovery and trust**. Speed matters, but it is not the main complaint.

## Decisions already made

| Question | Decision | Why |
|---|---|---|
| Start from zero? | No. Start from **OpenDisplay** (GPL-3.0, Rust and Kotlin), at commit `3b92c3cc724319d5d02adad3eaf279dc9dc15003` | It already streams Windows and Linux desktops to Android with a virtual display, pen, cursor and clock sync |
| Licence | **GPL-3.0-only** | Required by that code |
| Protocol | OpenDisplay protocol 3, **inside TLS 1.3** between ExtraMonitor apps | Keeps its tested behaviour, adds the trust it lacks |
| Any other device | A page in its browser, served by the PC, over WebRTC. See `11-BROWSER.md` | It is how a Mac, iPad or Chromebook can join with nothing to install. OpenDisplay has no such page |
| Plain OpenDisplay apps | Allowed only when the user turns on a setting. Off by default | They have no encryption or pairing |
| Windows virtual display | Virtual Display Driver 25.7.23, unmodified, signed by SignPath Foundation | Our own driver would need a certificate or a risky root import |
| Window toolkit | **Tauri 2**, plain TypeScript, no UI framework | The design is HTML-shaped, and the site shares the tokens |
| Linux | Wayland first: GNOME 48+, Plasma 6.8+, Hyprland 0.55+, Sway 1.10+ | X11 sessions are being removed. Upstream's X11 backend stays in the code, unadvertised |
| Android | Android 8 and later (`minSdk 26`), `targetSdk 36` | 36 avoids Android 17's local network prompt for now. Build the prompt path anyway |
| Shipping | Public GitHub repo, releases, GitHub Pages. No stores, no bought certificates | The user's call |

## What ships when

### 1.0

**Works**
- Extend or copy. Up to four extra screens.
- Main computer: Windows 10 1809+ and 11 on x64, the Linux desktops above. Windows on Arm can only show a copy.
- Extra screen with the app: Android 8+, Windows, Linux.
- Extra screen in a browser: Mac, iPad, Chromebook, or any laptop. Nothing to install there.
- Touch everywhere it is supported, pen with pressure and tilt on Windows.
- Wi-Fi and cable. Cable to Android without developer mode on Linux (accessory mode). On Windows through USB tethering, with adb as a fallback.
- QR or matching-number pairing. Encrypted. Reconnects alone.

**Fast**
- The graphics card encodes on Linux too (VA-API, NVENC). Upstream uses the processor there.
- The pointer travels apart from the picture and is drawn by the tablet.
- The newest picture wins. Two pictures wait at most.
- Text settles sharp: one clean picture when the screen goes still.
- The tablet asks for 120 Hz only while things move (upstream has this).
- "Save battery" caps at 30 pictures a second.

**Easy**
- The map of the desk is the app. No console, no tabs, no IP list.
- Screens are drawn at their real physical size, so the pointer crosses where the tablet really sits.
- When a screen leaves, its windows go home. When it returns, they go back.
- Every known failure has a panel that names the cause and has the button that fixes it.
- If the link drops, the last picture stays on the tablet, dimmed.

### 1.1
Sound on the tablet. Pen ink drawn at once on the tablet. HEVC where both ends have it. Accessory mode on Windows, if the test in milestone 10 works. Video by datagrams on Wi-Fi, only if it cuts late pictures by a third.

### Later
A quicker browser page over WebTransport and WebCodecs, served from the project's HTTPS site. A Mac as the main computer stays with OpenDisplay's own Mac app.

### Not planned
HDR, video walls, a relay over the internet, accounts, our own display driver, a Windows on Arm driver.

## Delay targets

Capture to glass, 60 pictures a second, 5 GHz Wi-Fi or cable, a tablet from 2022 or later.

| | Median | 95 of 100 pictures within |
|---|---|---|
| Wi-Fi | 45 ms | 65 ms |
| Cable | 40 ms | 48 ms |

They come from OpenDisplay's own measurement on a Pixel 10a: capture to decoder output 24 ms on Wi-Fi and 19 ms on USB (median), 70 and 22 ms at the 95th percentile, then 20 to 23 ms to the glass. The Wi-Fi tail is the thing to beat. These are targets until milestone 10 measures them. There is no target for browsers yet. Measure first, and publish no number before that.

## Words

Say: this computer, extra screen, desk, join, leave, cable, Wi-Fi, browser, picture, delay. On the website also say "second monitor", because that is what people type.
Never say in the interface: server, client, host, viewer, receiver, driver console, primary machine, virtual display adapter, codec, bitrate, IP, GUID, latency. "Display driver" is allowed, because Windows will say it. Numbers such as 45 ms and 2560 × 1600 are fine.
