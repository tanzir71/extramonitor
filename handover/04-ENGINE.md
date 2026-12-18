# 04 Engine work

What to build on top of upstream, by area. File names are upstream's at the pinned commit.

## Windows host

- Build on `windows/sender` as a library. `app::run` runs one sender per thread, `monitor::Claims` keeps screens apart, `layout.rs` remembers places. Replace only its front end.
- **Driver:** copy the three signed files of Virtual Display Driver 25.7.23 into `driver/` in the zip, next to its licence. Pins, from upstream's release script:
  - `https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/25.7.23/VirtualDisplayDriver-x86.Driver.Only.zip` (named x86, holds the x64 driver), SHA-256 `e24210692b442b39af763536330ce78b423f19342b7a7792c26de3944e418b3a`
  - `LICENSE` SHA-256 `c2285c867ddc9b88f43b4f8fa2c77a9eec66207166c1217b37353a2ccd62ac03`
  - Check `Get-AuthenticodeSignature mttvdd.cat` says `Valid`, and fail the build if not.
- **One step for four screens.** Upstream asks for administrator rights per added screen. Call `driver::set_screens(4)` before `driver::install()` so the one approval creates all four devices. Idle ones stay detached from the desktop (`display::detach_idle`). Measure that four idle devices cost nothing visible; if they do, create two.
- If `driver::owned()` is false but a Virtual Display Driver exists, leave it alone and use it. Never remove what another program installed.
- Never import a certificate into Trusted Root or Trusted Publishers. The user accepts Windows' own question once.
- **Screen switched off:** `display::monitors()` lists active ones, `display::virtual_monitors()` all of them. A joined screen that is in the second list only for over 2 seconds is `screen-off`. The fix is the same attach path used at joining.
- **Copy:** upstream's "Mirror a screen" with `--display primary`.
- **Windows go home:** detaching the monitor already makes Windows move its windows, and Windows 11 puts them back on return. On Windows 10 save each window's rectangle for that monitor before leaving (`EnumWindows`, `GetWindowPlacement`) and restore on return, skipping windows the user has moved since.
- Ask for per-monitor DPI awareness in the manifest, as upstream does. Desktop Duplication needs it.

## Linux host

- `od-sender` picks a backend by itself. Add `--events json` and `--dial`.
- **Graphics card encoding**, the biggest speed gain here. Add to `encoder/` two kinds, tried before x264:
  1. `h264_vaapi` (Intel, AMD): `async_depth=1`, `bf=0`, constant bit rate, try `low_power=1` first on Intel. Upload NV12 first. Then take PipeWire DMA-BUFs directly with a DRM hardware frames context and `scale_vaapi`, and drop the copy.
  2. `h264_nvenc`: `preset=p2`, `tune=ull`, `zerolatency=1`, `delay=0`, `forced-idr=1`, `bf=0`, constant bit rate.
  - Both: key picture only on request, SPS and PPS in front of every one, 4-byte start codes. `video.rs` in `opendisplay-proto` checks these.
  - **Believe only a test.** At first start encode 10 real pictures and decode the sizes back. Store which encoder worked, with the driver version, and test again when that changes. If none works, use x264 and raise `encoder-slow`.
  - The static FFmpeg in `linux/packaging/ffmpeg/build-static.sh` enables only what is used. Add `vaapi` with `libdrm` and `nvenc` (headers only, loads at run time).
- **Cable to Android:** port `Mac/USBAccessory.swift` to Rust with `nusb`. Follow PROTOCOL.md 2.3 to the letter, above all: never send the accessory request to a device that shows neither an adb nor an MTP interface (it takes down some dock network chips), end every write that is a multiple of the packet size with an empty packet, reset the device at the end. TLS runs inside it, exactly as on the network. Ship a udev rule:
  ```
  SUBSYSTEM=="usb", ENV{ID_VENDOR_ID}=="18d1", ATTR{idProduct}=="2d0[01]", TAG+="uaccess"
  SUBSYSTEM=="usb", ENV{ID_USB_INTERFACES}=="*:ff4201:*|*:060101:*|*:ffff00:*", TAG+="uaccess"
  ```
- **Pen pressure** is mapped to a plain pointer upstream. 1.0 may keep that. If time allows: a `uinput` tablet device, mapped to the virtual display per desktop.
- **Wrong size on GNOME 48:** upstream had a report of a 1280 × 720 screen on a real desktop. Check the real size after creating it, and resize once if it is wrong.
- **Hyprland:** the pointer stays in the picture. Leave it.
- Systemd user unit only for the engine, with `--elevated` steps through `pkexec` and a policy file in the package.

## Windows host, cable

In this order:
1. **USB tethering.** The tablet becomes a network card. Nothing new in the protocol. Detect a new network interface whose hardware is the tablet (USB, RNDIS or NCM), and dial its gateway address. If Windows starts sending its own internet traffic through the tablet, raise that interface's metric. This needs administrator rights, so do it once through the helper, with the sentence "Keep using this computer's own internet?".
2. **adb** if it is already installed and allowed. Never install it.
3. Accessory mode needs WinUSB bound to the tablet. That is the test in milestone 10, not a 1.0 promise.

## Switching between cable and Wi-Fi

The protocol's "cable upgrade" (6.4) already finds a better path during a session. Keep the virtual screen for 10 seconds after any loss, so a pulled cable becomes Wi-Fi without windows jumping.

## Browsers

The page and the bridge are in `11-BROWSER.md`. From the engine's side a browser is one more OpenDisplay screen on 127.0.0.1, so nothing upstream changes, except one thing: the Windows encoder always asks for the High profile (`windows/sender/src/encoder.rs`). Add a choice of profile. Use High if the browser lists it, else Main, else Constrained Baseline. This is not a rare case: Chrome without a hardware decoder lists no High profile, seen in the test in `browser-test/`.

## Android

- `minSdk 26`, `targetSdk 36`, package `io.github.tanzir71.extramonitor`, no Play Services, no analytics.
- Keep `VideoDecoder`, `PanelRate*`, `CursorChannel`, `PenInput`, `AccessoryLink`, `ReceiverServer`. Add `TlsLink` beside `AccessoryLink`.
- Add Moonlight's decoder options where upstream lacks them, trying `configure()` again with one fewer each time: `low-latency`, then `vdec-lowlatency` (MediaTek, Amlogic), then operating rate at maximum on Qualcomm (not Adreno 620), then the vendor keys listed in `research/notes-05_transport_viewer.md`. Moonlight is GPL-3.0, credit it in `NOTICE.md`.
- `SurfaceView`, never `TextureView`. `FLAG_KEEP_SCREEN_ON` only while joined. Wi-Fi low latency lock while joined, inside a `SecurityException` guard.
- `requestUnbufferedDispatch` for pen and touch, and send the historical points too.
- **Last picture stays:** on loss do not clear the surface. Draw the dim layer and the card above it. After 10 minutes, or at once if the computer said it is going to sleep and "Dark when the computer sleeps" is on, turn black and let the screen sleep.
- Do **not** declare accessibility, notification listener or SMS permissions. Play Protect blocks such APKs from browsers in some countries.
- Ask for the camera only when the scanner opens. Use CameraX and ZXing core (both Apache-2.0), not ML Kit.
- Screen 07 shows only if the system will really ask (target 37 later, or `NEARBY_WIFI_DEVICES`). Write it, and keep it behind that check.

## Text settles sharp

When the desktop has been still for 150 ms, encode the same picture again three times, 50 ms apart, at the normal bit rate. With constant bit rate each repeat spends its whole budget on what is still wrong, so text converges. Stop at the first new picture. In "Smooth motion" skip this and let the encoder lower the resolution scale first when the link is tight; in "Sharp text" lower the picture rate first and never the resolution.

| Picture | When the link is tight | Rate | Settles sharp |
|---|---|---|---|
| Sharp text | Fewer pictures, down to 20 a second | up to 60 | Yes |
| Smooth motion | Smaller picture, down to 60% | up to 60 | No |

## The delay reading

`delay` is capture to glass. The tablet knows `cap` from the telemetry prefix, its clock offset, and when the picture was shown (`MediaCodec.OnFrameRenderedListener`). It sends `e2e50`, `e2e95` and the stages every 5 seconds, and every second while the desk window is open. Show the median, whole milliseconds. `late` when the median is over 100 ms or the 95th percentile over 200 ms for 5 seconds, and clear it after 10 good seconds.

## Budget for our own code

Engine idle under 25 MB and no measurable CPU. Window under 120 MB while open, zero when closed. A still screen sends under 2 KB a second.
