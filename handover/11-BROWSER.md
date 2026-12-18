# 11 A screen in any browser

A Mac, iPad, Chromebook, or any laptop becomes an extra screen by opening a page. Nothing is installed on it. Pictures: `browser-01` to `browser-03`, `desktop-03`, `desktop-15`. OpenDisplay has nothing like this, so it is all ours: crate `web/`, `extramonitor-web`.

The computer whose desktop is extended still needs the app, on Windows or Linux. A browser can only be the extra screen.

spacedesk has a browser viewer too. It is marked beta, allows one browser at a time, does not support Firefox for speed reasons, and takes no keyboard (its download page and manual, read in December 2026). Ours allows as many as there are free screens, and the picture is encrypted.

## Why it works this way

The page comes from the PC over plain HTTP. Browsers switch many features off on such a page. `browser-test/` is a small test of what is left, run on 18 December 2026 with Chrome on Linux, page opened at a network address:

| Works | Does not exist there |
|---|---|
| WebRTC video and data channels, H.264 | WebCodecs, WebTransport |
| Full screen, after a click | Keeping the screen awake (`wakeLock`) |
| Pointer, touch and wheel events, pointer lock | Catching system shortcuts (`keyboard.lock`) |
| `crypto.getRandomValues` | `crypto.subtle`, service workers, clipboard |

So: **WebRTC, and nothing that needs HTTPS.** The test also showed that the browser's own addresses are not needed. The PC offers its address, the browser sends the first packet, and the PC answers to where it came from.

Not tested: Safari, Firefox, iPad, any hardware decoder. That is milestone 7.

## Joining

```
browser                                   extramonitor-web
GET  /                                    the page, one file, under 60 KB, built into the exe
POST /ask     {kind, w, h, dpr, h264:[…]} -> {ticket, number:"38 14"}     window shows desktop-15
GET  /ask/<ticket>    (held up to 25 s)   -> {state:"waiting"} | {state:"no"} | {state:"yes", offer}
POST /answer/<ticket> {answer}            -> ok
WebRTC connects to UDP 9014
```

- `ticket` is 16 random bytes. It works once.
- `kind` from the browser: iPad is a Mac with `maxTouchPoints > 1`. Names are "Mac", "iPad", "iPhone", "Chromebook", "Laptop", "Tablet", "Phone", then "Mac 2" and so on.
- `w` and `h` are `screen.width` and `screen.height` times `devicePixelRatio`. Always send the full panel, also while the page is only a window. The picture is scaled to fit. Otherwise every resize would rebuild the desktop and shuffle the user's windows. Send it again only when the device turns or `devicePixelRatio` changes.
- If the first byte on 9013 is `0x16`, a browser is trying HTTPS. Close at once, so it falls back to HTTP without a wait.
- Show the address as `192.168.0.14:9013`. Also answer on `<name>.local:9013`.

## The bridge

One per browser. Towards the engine it **is** an OpenDisplay screen: it listens on a free port on 127.0.0.1, and the engine dials it as it would a tablet. So capture, encoding, pacing and reconnecting stay upstream's. Use `str0m` (no threads or sockets of its own, easy to drive from the engine's loop).

| OpenDisplay side | Browser side |
|---|---|
| `hello` with `panel`, `videoCaps` (H.264 only), a fresh `id` | from `/ask` |
| Video frame | Cut the JSON in front of the first start code, send the rest as H.264 RTP, `packetization-mode=1`, time from `cap` |
| `kf` | when the browser reports a lost picture (PLI or FIR), and once after joining |
| `cursor`, `cursorImg` | channel `pointer` (unordered, no resends) and `control` (reliable). The page draws the pointer itself, above the video |
| `touch`, `scroll`, `pencil`, `proximity` | channel `control`, from pointer and wheel events. Pen pressure comes from `PointerEvent.pressure` |
| `ping`, `pong` | the bridge answers for liveness, and asks the page for its clock on `control` every 2 s |
| `closing` | the page was closed, or Leave |

Rules:
- **Profile.** Take High if the browser lists it (`profile-level-id` starting `64`), else Main (`4d`), else Constrained Baseline (`42e0`). In the test Chrome without a hardware decoder listed no High profile. Sending High anyway gives a black screen.
- **No queue.** Set `receiver.jitterBufferTarget = 0` where it exists, and send the playout delay header extension with 0 and 0. In the test this took the median from 45 and 50 ms to 35 ms, two runs each, both browsers on one machine. That proves the setting, not our speed. MDN listed no Safari support for the first one.
- **Slow networks.** When more than two pictures wait, stop reading from the engine. Upstream then captures less by itself. Do not build a second rate control.
- **Silent browser.** If pictures went out for 3 s and the page has shown none, ask for Constrained Baseline at 1920 × 1200 once. If that fails too, raise `browser-silent`.
- **Delay reading** from `requestVideoFrameCallback` (`rtpTimestamp`, `expectedDisplayTime`) and the clock. Where a browser lacks it, send no `delay` and show "Wi-Fi, in a browser" alone.

## The page

Plain HTML and one script, our tokens and fonts inside the file.

- **Full screen** needs a click, so the bar's one filled button is "Full screen". The browser shows its own way out (Esc).
- `<video autoplay muted playsinline>`, black letterbox, pointer hidden over it.
- Pointer events with `touch-action: none` and `preventDefault` on the context menu, wheel and double tap, so the page never zooms or scrolls.
- "Text size" changes the same setting as the panel on the PC.
- **Falling asleep.** A playing video usually keeps a screen on, but nobody has checked it here. If H7 shows that a device sleeps, add one line to the asking page for that kind only: "Set this screen to stay on in its settings."
- iPhone: Safari cannot hide its bars for a page. Let it run inside them and leave out the "Full screen" button when `document.fullscreenEnabled` is false.
- Keys go out as `key` messages (02) while the page has focus. The browser and the system keep their own shortcuts, so promise no keyboard anywhere.
- Lost: keep the last picture, dim it, show the card after 1.5 s, and try again every second for 10 minutes. The same page comes back without a question, see 03.
- Too old: no `RTCPeerConnection` or no H.264. Say "This browser is too old to show the picture. Try a newer one on this device."

## Its size on the map

A browser does not know how big its screen is in millimetres. Guess from the kind, and let the resolution decide the shape:

| Kind | CSS pixels per inch |
|---|---|
| Mac | 128 |
| iPad | 132 |
| iPhone, phone | 160 |
| Chromebook, other laptop | 110 |

The pointer may then cross a little high or low. That is acceptable, and dragging the screen on the map fixes it.

## Later, and only if it is worth it

The same page on the project's HTTPS site could use WebTransport with the PC's certificate print from the code, and WebCodecs. That should be quicker and would remove the weak spot in 03. It needs iOS and macOS 26.4 or newer on Apple devices, and Chrome asks a permission question first. Build it as a second way in, never as the only one.
