# 02 Architecture

## What you start from

OpenDisplay, https://github.com/peetzweg/opendisplay, GPL-3.0-only, at `3b92c3cc724319d5d02adad3eaf279dc9dc15003` (release 1.37.1). Read `PROTOCOL.md` there first. It is the wire contract and it is good.

| Upstream path | What it is | What you do with it |
|---|---|---|
| `linux/crates/opendisplay-proto`, `opendisplay-session` | Framing, messages, clock sync, liveness, desktop sizing. No I/O, well tested | Use as is |
| `windows/sender` (crate `od-windows-sender`) | Library and two exes. Capture (DXGI duplication), encode (Media Foundation), virtual monitors, `driver.rs`, `layout.rs`, `doctor.rs`, input | Use the **library**. Drop its tray app in `src/bin/OpenDisplay/` |
| `windows/receiver` (crate `od-windows-receiver`) | A Windows PC as a screen. D3D11 full screen | Use as a child process |
| `linux/crates/od-sender` | Linux host. Backends for GNOME (Mutter D-Bus), KDE (zkde_screencast), Hyprland, Sway, X11. `doctor` | Use as a child process. Add graphics card encoding |
| `linux/crates/od-receiver` | A Linux PC as a screen. GTK 4, GStreamer | Use as a child process |
| `Android/` | Kotlin receiver, about 4,000 lines. MediaCodec, 120 Hz request, cursor, pen, accessory mode | Keep `protocol/`, `net/`, `video/`. Rewrite `ui/` |
| `Mac/USBAccessory.swift` | The only working accessory-mode host | Port to Rust for Linux. Read only, do not import |
| `tools/android/` | Scripted sender and mock receiver | Keep for testing |

Facts worth knowing before you touch it:
- The **receiver listens** on TCP 9000 and the sender dials. Keep that.
- Two monitors on one driver device run at about 7 pictures a second, so each screen gets its **own driver device**. Upstream does this (`install-driver --screens n`, four at most).
- The driver creates **no monitor and no error** beyond about 85 modes. `src/modes.rs` keeps the list at 84 and a unit test checks it.
- GNOME and KDE 6.8 create a virtual display with **no system dialog** through their own interfaces. The portal is only a fallback.
- On Hyprland the cursor is part of the video today.
- GNOME, KDE and Sway were only tested headless upstream. Expect surprises on a real desktop.

## Importing it

Keep upstream's folder layout at the repo root, so its path dependencies work and later updates merge.

```powershell
git clone https://github.com/tanzir71/extramonitor; cd extramonitor
git checkout --orphan upstream
# copy from a clone of OpenDisplay at the pinned commit:
#   linux/ windows/ Android/ tools/android/ PROTOCOL.md LICENSE CHANGELOG.md COMPATIBILITY.md
git add -A; git commit -m "OpenDisplay 1.37.1 (3b92c3c), GPL-3.0, selected folders"
git push -u origin upstream
git checkout -b main
```

`upstream` holds only their files, untouched. To update: copy the new version onto `upstream`, commit, `git merge upstream` into `main`. Keep edits inside `linux/`, `windows/` and `Android/net|video|protocol` small for that reason. Do not import their website, icons, screenshots or store files. Those carry their brand.

## Repo

```
extramonitor/
  product.json            name, repo, site, ports
  linux/  windows/  Android/  tools/android/   from upstream, edited in place
  engine/                 Rust crate extramonitord (ours)
  link/                   Rust crate extramonitor-link: TLS, pairing, pointer relay (ours)
  web/                    Rust crate extramonitor-web: the page for browsers and its bridge (ours)
  desktop/                Tauri 2 app: window, tray (ours)
  docs/                   the website, served by GitHub Pages (ours)
  handover/               this folder
  packaging/              zip, deb, rpm, AUR scripts (ours)
  LICENSE  NOTICE.md  README.md  SECURITY.md  TESTING.md  UPSTREAM.md
```

`NOTICE.md` names OpenDisplay and its contributors, what was changed and when (GPL section 5a), and every bundled part with its licence. `UPSTREAM.md` says which commit and how to update.

## Processes

```
 extramonitor (Tauri)                 the window and the tray. Can crash or close, streaming goes on
   │  JSON lines, contract/ipc.ts
 extramonitord (engine)               state, pairing, TLS, problems, starting and stopping screens
   ├─ Windows host: od-windows-sender as a library, one thread per screen
   ├─ Linux host:   one od-sender child per screen, --events json on stdout
   ├─ extra screen: one od-receiver child, listening on 127.0.0.1:9000
   └─ browsers:     extramonitor-web, one bridge per browser, see 11-BROWSER.md
```

- The tray starts the engine if it is not running, and shows the window on click. Closing the window destroys the webview, so it costs no memory.
- "Quit" in the tray stops everything and takes the virtual screens down first.
- The engine is one per user session (named mutex, lock file). It never runs as administrator. Driver and firewall steps start `extramonitord --elevated <task>` once, through UAC or `pkexec`, do one thing and exit.
- If a child or a thread dies, the engine restarts it after 1, 2, 5, then every 10 seconds, and the screen shows `stopped` after three tries.

**Why children on Linux:** upstream's `od-sender` is a binary, not a library, and already keeps outputs apart with locks. Add a flag `--events json` that prints one line per change (`joined`, `stats`, `late`, `away`, `error` with a code) and `--dial 127.0.0.1:<port>`. That is a small change that merges well.

## Encryption without touching upstream's session code

Upstream's sessions read and write a plain TCP socket. Do not rewrite them. `extramonitor-link` sits in front.

```
 host                                                        tablet
 sender ──tcp──> 127.0.0.1:p  extramonitor-link ══TLS 1.3══> :9010 TlsLink ──> ReceiverServer
 sender ──udp──> 127.0.0.1:u  pointer relay ══sealed══>  :9011/udp     ──> CursorChannel
```

Rules for the link, because it can ruin the delay if it is done carelessly:
- **It must not buffer.** Upstream slows capture when the socket pushes back. Read at most 32 KB ahead, set `SO_SNDBUF` on the outer socket to about two pictures (start with 256 KB), `TCP_NODELAY` on both sides.
- When one side closes, close the other at once. Pass half-open silence through, upstream's 5 second watchdog handles it.
- It looks inside only one thing: `hello` messages from the tablet, to replace `cursorPort` with the local relay port.
- Measure it: link on and link off on the same cable must differ by less than 1 ms median.

On a computer used as an extra screen the link listens on 9010 and connects to the local receiver on 127.0.0.1:9000. The receiver must not listen on the network unless "Let OpenDisplay apps connect" is on.

## Ports and names

| | Value |
|---|---|
| Discovery | `_extramonitor._tcp` (ours), advertised by every ExtraMonitor app. TXT: `id`, `name`, `kind`, `role`, `v=1` |
| Discovery, plain mode only | `_opensidecar._tcp` (OpenDisplay's) |
| Secure session | TCP 9010 on the screen |
| Pointer | UDP 9011 on the screen |
| Pairing | TCP 9012 on the computer |
| Page for browsers | TCP 9013 on the computer, HTTP. Open only while "Add a screen" is showing or a browser is joined |
| Picture for browsers | UDP 9014 on the computer, WebRTC |
| Plain OpenDisplay | TCP 9000, only when allowed |
| USB accessory identity | manufacturer `ExtraMonitor`, model `ExtraMonitor Screen`, version `1`. The Android filter also lists OpenDisplay's pair |
| Android package | `io.github.tanzir71.extramonitor` |

## Additions to the protocol

All optional, all in an `xm` object apart from the two key messages, so OpenDisplay peers ignore them (PROTOCOL.md section 6).

```json
// in hello, from the screen
"xm": { "v": 1, "name": "Galaxy Tab S9", "kind": "tablet", "mmWide": 237, "mmHigh": 148, "os": "Android 16" }
// in the sender's ping
"xm": { "enc50": 5, "refine": true }
// in stats, from the screen
"xm": { "dec50": 11, "show50": 21, "e2e50": 45, "e2e95": 64, "net50": 8 }
```

**Keys.** OpenDisplay has no message for keys typed on the screen, and neither of its senders can type. The tablet's Keyboard button needs both, so this is ours:

```json
// screen to computer. Either a key, or text from an on-screen keyboard
{ "type": "key", "down": true, "code": "Enter" }        // code: names from the web's KeyboardEvent.code
{ "type": "text", "text": "é" }
```

Windows: `SendInput`, scan codes for `key`, `KEYEVENTF_UNICODE` for `text`. GNOME: the RemoteDesktop session upstream already opens. Hyprland and Sway: `zwp_virtual_keyboard_manager_v1`. Plasma: its fake input interface, if it takes keys. The computer says `"xm": { "keys": true }` in `welcome` when it can. **If it does not, hide the Keyboard button.** Accept keys only from app screens, joined browsers included, never in plain mode.

`mmWide` and `mmHigh` come from `DisplayMetrics.xdpi/ydpi` on Android, EDID on computers. Treat values that imply less than 60 or more than 700 dpi as unknown, and fall back to the diagonal the model name suggests or 160 dpi.

## The map and the real layout

The map is in millimetres. The system layout is in pixels. On release (`place`):

1. Snap: the screen must touch a side of another screen, sharing at least 10 mm. Gap is zero.
2. Let `c` be the middle of the shared edge in mm. Place the screen in pixels so that `c` on one screen and `c` on the other are the same pixel row (or column). The pointer then crosses exactly right at the middle, and drifts only slightly toward the ends.
3. Apply with the platform's layout call (`SetDisplayConfig` on Windows, the backend's positioning on Linux). Plasma refuses negative coordinates, upstream already shifts the others.
4. Store mm and pixel position per device id. On return, use the stored mm position and compute pixels again, since the main display may have changed.

If the user moves the screen in the system's own settings, follow it: read the layout back and update the map.

## Sizes the window asks for

Scale choices come from upstream's `desktop` planner. Show the percentage, not the resulting resolution. Default: the choice closest to the main display's apparent text size, in mm.
