# 07 Problems and their fixes

This is the part of the product that beats spacedesk. Build it with the same care as the connected state.

The engine watches for each cause, sets `state.problem` to the most serious one, and the window shows its panel in place of the screen panel. The desk stays visible. A fix that works clears itself. Upstream's `doctor` on both systems already has most of these checks, so call those functions and do not parse text.

| Code | How it is noticed | Panel | Button does | Done when |
|---|---|---|---|---|
| `driver-missing` | `driver::installed()` false, role is main, no screen yet | desktop 11 | Elevated helper installs all four devices, opens the firewall for private networks in the same step | A virtual monitor appears within 15 s |
| `driver-refused` | Helper returned cancelled, or no monitor after 15 s | panel-driver-refused | Try again / copy instead | As above, or copy runs |
| `screen-off` | Joined, but the monitor is not part of the active desktop for 2 s | panel-screen-off | Attach it with `SetDisplayConfig` | It is active. If it goes off again within a minute, show "Copy a bug report" first |
| `firewall` | The tablet is visible, the computer can dial it, but pairing from the tablet times out. Or the rule is absent or blocked by profile | panel-firewall | Elevated helper adds inbound rules for the two exes and for 9013/tcp and 9014/udp, private profile only | A connection arrives |
| `browser-silent` | A browser joined, pictures were sent for 3 s, and it has shown none | Plain text in the panel: "This browser cannot show the picture. Try Chrome or Edge on that device." | Try again | It shows a picture |
| `late` | See the delay reading in 04 | desktop 06 | None. The sentence is the help. Say "Join the 5 GHz network" only if the link is 2.4 GHz, "plug in a cable" always | 10 good seconds |
| `encoder-slow` | Test encode fell back to the processor | panel-encoder-missing | Copies the command for this distribution | Next start finds an encoder |
| `sign-out` | KDE older than 6.8 and KWin does not offer the interface | panel-plasma-6-7 | Closes the panel | After the next sign-in |
| `portal-ask` | Only if the desktop route falls back to the portal | desktop 12 | Starts the portal request | Source granted. Keep the restore token |
| `desktop-unsupported` | No backend | panel-desktop-unsupported | Switches role to extra | Role changed |
| `engine-stopped` | The window cannot reach the engine for 5 s | Plain text in the panel: "ExtraMonitor stopped working. Your windows are safe on this computer." | Start it again | State arrives |

Order when several are true: engine-stopped, driver-refused, driver-missing, desktop-unsupported, portal-ask, sign-out, firewall, screen-off, browser-silent, encoder-slow, late.

## Commands for `encoder-slow`

Detect the distribution from `/etc/os-release`. Show a command only if you have checked it exists, otherwise leave out the command and say "Your system has no H.264 encoder for this graphics card."

| System | Command |
|---|---|
| Fedora, AMD | `sudo dnf swap mesa-va-drivers mesa-va-drivers-freeworld` (needs RPM Fusion, check the package name for the running version) |
| Fedora, Intel | `sudo dnf install intel-media-driver` (RPM Fusion) |
| Debian, Ubuntu, Intel | `sudo apt install intel-media-va-driver-non-free` |
| Arch, Intel | `sudo pacman -S intel-media-driver` |

## Things that are not problems

Say nothing, and just handle them: the tablet sleeping, the Wi-Fi changing band, the computer sleeping and waking, the cable being pulled, the main display changing resolution.

## The bug report

"Copy a bug report" puts plain text on the clipboard: versions, system, desktop, graphics card and driver, encoder result, virtual driver version, monitor list (names and modes), last 200 engine log lines with addresses shortened to `192.168.x.x` and device names replaced by "screen 1". Then show "Copied" in the button for 2 seconds. Nothing is ever sent anywhere.

## If the computer itself goes dark

A virtual screen that stays the only active display is a disaster. So:
- Never save a layout in which only virtual screens are active.
- If every real display disappears (lid closed, cable out), take the virtual screens down unless a laptop is deliberately in clamshell mode with the tablet joined by the user in this session.
- On start, if a virtual monitor is active and no session is running, detach it.
- `extramonitor.exe --restore` detaches everything and works from Safe Mode. Put it in the README.
