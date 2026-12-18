# 05 Design

Figma file `DVJy16nMIIdScrgdBxXNez`. Pages: 01 Brief, 02 Foundations, 03 Desktop app, 04 Android, 05 Browser, 06 Landing, 07 Specs for Gemini. Pictures of every screen are in `screens/`.

## The idea

The window is a desk seen from above. Your screens lie on it at their real size, with your real wallpaper running through them. Everything else stays quiet.

**The join** is the one special thing: a blue line where two screens touch. Blue means "these two are joined" and nothing else. Never use it for buttons, links, badges or decoration. The only exceptions are the mark and the keyboard focus ring.

| State | The line |
|---|---|
| Joined | Solid `--edge`, 3 wide, as long as the shared edge, rounded ends, 4 clear on each side |
| Late | Three dashes in `--warn`, same length |
| Away, or nothing there | No line. The place is a dashed outline, 1.5 wide, 5 on 5 off, `--line-strong` |

## Tokens

`design/tokens.css` is the source. Light and dark. Follow the system, no switch in 1.0.

Text is Host Grotesk, measurements are Spline Sans Mono (resolution, milliseconds, addresses, commands). Never italic. No text under 11. Sentence case everywhere.

| Control | Size |
|---|---|
| Button | 32 high, 12 side padding, radius 6, `ui-13-medium`. Primary: ink fill. Secondary: surface with 1 px `--line-strong`. Quiet: text only, 8 padding |
| Button, tablet and website | 40 high (48 on touch screens), 16 padding, `ui-15` |
| Segmented | Track 32, padding 3, radius 6, `--raised`. Segment 26, radius 4. Selected: surface, 1 px `--line` |
| Switch | 30 × 18, knob 14, ink when on, `--line-strong` when off. The whole 32 px row is the target |
| Slider | Line 2, knob 14 with 1.5 px ink ring. Steps to the offered sizes |
| Focus | 2 px `--edge` ring, 2 px away. Keyboard only |
| Hover | Buttons: 6% ink over the fill. Rows: `--raised` |

One primary button per view at most. No cards inside cards, no badges, no icons in front of headings.

## Desktop window

Opens at 960 × 620, at least 840 × 560. Title bar 40, panel 280 fixed on the right, desk fills the rest.

- **Windows:** own title bar (mark 16, name, settings, the three window buttons, 46 wide each). Keep snap layouts working on the maximise button.
- **Linux:** header bar with settings on the left, name in the middle, close on the right. Respect the desktop's button side.

### The desk

- Scale: fit all screens with 64 clear around, main screen at most 360 wide. Keep the scale during a drag.
- A screen: wallpaper, 3 px `--bezel` around it, radius 2. Under it, name (`ui-12-medium`) and one line of `mono-11` in `--ink-3`: the resolution, or "Away since 14:20" in `ui-12`.
- Wallpaper: the real one, as a 640 px picture from the engine, positioned so it runs through all screens as one image. If it cannot be read, use `assets/wallpaper.jpg`.
- Do **not** show live window contents or thumbnails. The little windows in the pictures stand for a desktop in use. In the app, draw only the wallpaper.
- Selecting a screen shows its panel. The selected name is `--ink`, the others `--ink-2`. With one extra screen it is always selected.
- Bottom left: "Add a screen". Bottom right: "Pixel 8 is nearby" with "Connect", only when something new is near. With several, "3 screens nearby" opens a list in the panel.

### Moving a screen

- Press and hold 4 px of movement starts it. It lifts with `--shadow-lift`, its old place stays as a dashed outline at 70%.
- Within 24 px of an edge it snaps. The blue line draws along the shared length in 120 ms. The sentence bottom left says where it will land: "Drop it on the left of Studio PC".
- Release settles in 160 ms with `--ease`. Send `place` once, then.
- Not near an edge: it goes back.
- Keyboard: arrows move 8 px on the map, Shift 1 px, Enter drops, Esc cancels. Announce the place to screen readers ("Right of Studio PC, 40 millimetres lower").

### When something joins or leaves

Joining: the dashed place fills with wallpaper in 160 ms, then the line draws in 120 ms. Leaving: the reverse. Reduced motion: both at once, no movement.

## Screens

| Picture | Figma node | Shows when | Notes |
|---|---|---|---|
| desktop-01-desk | 6:93 | A screen is joined | The default view |
| desktop-02-first-launch | 8:177 | `role` is unset | The two choices are whole-card buttons |
| desktop-03-add-a-screen | 8:210 | `pairing.step` is `offer` | Draw the QR from `pairing.qr`, level M, quiet zone 4. Below the line, `pairing.browser` is the address to type on a Mac, iPad or laptop. Click copies it. Esc goes back |
| desktop-04-pairing | 8:307 | `pairing.step` is `compare` | The number is big on purpose. Focus starts on "Not now" |
| desktop-05-move-a-screen | 8:406 | Dragging | |
| desktop-06-weak-link | 9:494 | `state` is `late` | Reading in `--warn`, sentence above the connection row |
| desktop-07-away | 9:655 | Selected screen is away | Use `movedWindows`: "Its window moved…" for one, "Its 3 windows moved to Studio PC. When the tablet comes back, they go back to the same places." Leave the sentence out for none |
| desktop-08-three-screens | 9:765 | Several screens | "Turn with the phone", "Turn with the laptop" hides for laptops |
| desktop-09-settings | 9:941 | Settings | Replaces the desk. Linux has no driver row. Add a row "Let OpenDisplay apps connect" under Screens that can join, off |
| desktop-10-extra-screen | 9:1020 | `role` is extra | "Show" for paired computers, "Ask to join" for others |
| desktop-11-windows-driver | 12:946 | `driver-missing` | |
| desktop-12-linux-portal | 12:1042 | `portal-ask` | Rare |
| desktop-13-desk-dark | 12:1128 | Dark system theme | |
| desktop-15-browser-asks | 22:1763 | `pairing.step` is `compare` and `via` is `browser` | Same as 04, with "It is using a browser." and "A browser asks every time it joins." |
| desktop-14-tray | 12:1146 | Click on the tray icon, Windows | On Linux use a native menu with the same entries, GNOME may have no tray: then closing the window keeps streaming and the launcher brings it back |
| panel-* | 12:1166 and on | See 07 | Same 280 panel |
| android-01-tablet-home | 10:946 | Not joined, 600 dp and wider | |
| android-02-tablet-in-use | 10:972 | Joined | Nothing of ours is visible |
| android-03-tablet-controls | 10:1042 | Three-finger tap, or swipe in from the left edge with three fingers | Goes after 4 s. Back closes it too |
| android-04-tablet-lost | 10:1154 | Link lost | Card appears after 1.5 s, not at once |
| android-05-tablet-cable | 10:1230 | Cable in, computer is Windows, tethering off | Opens the system's tethering page. Never again after "Stay on Wi-Fi" for that computer |
| android-06-phone-home | 11:307 | Not joined, under 600 dp | Sheet over the wallpaper |
| android-07-phone-permission | 11:341 | Only before a real system question | |
| android-08-phone-scan | 11:359 | Scanning | |
| android-09-phone-same-number | 11:383 | Comparing | |
| android-10-phone-in-use | 11:402 | Joined | |
| android-11-phone-settings | 11:416 | Settings | Tablet: same list in the 400 wide panel |
| browser-01-asking | 22:181 | The page is open, nobody has answered | Under 600 wide the panel becomes a sheet, as on the phone. "this Mac" becomes the device's kind. The bar on top is the browser's own |
| browser-02-joined | 22:221 | Joined, not full screen | The bar goes after 4 s and comes back when the pointer reaches the bottom edge, or on a three-finger tap |
| browser-03-lost | 22:389 | Link lost | As android 04 |

### The panel for one screen

Top to bottom: name and place; Show (More desktop, A copy); Picture (Sharp text, Smooth motion); Size of text and windows; switches (Turn with the tablet, Touch and pen, Save battery); then at the bottom, after a line, connection and delay; Disconnect.

- "Right of Studio PC" comes from the map: left, right, above, below.
- A copy hides the size slider and the turn switch.
- A screen in a browser has "Wi-Fi, in a browser" in the connection row, and no "Save battery".
- Changes apply at once. No save button.
- Clicking the delay opens four lines under it with the stages (Compress, Send, Unpack, Show). Click again to close.

### Controls on the tablet

Ink bar, radius 14, 8 padding, 48 high items. Keyboard opens the Android keyboard and sends keys (02, "Keys"). Leave the button out when the computer cannot take them. Touch switches between touch and pointer (finger moves the pointer, tap clicks). Turn locks the direction. Text size steps through the sizes. Leave disconnects.

## Sound like this

| Yes | No |
|---|---|
| The picture is arriving late. Join the 5 GHz network, or plug in a cable. | High latency detected on viewer connection |
| Windows turned this screen off | Display detached (error 0x887A0026) |
| Looking for Studio PC | Connection lost. Retrying… |
| Let it join | Accept pairing request |

Dates: "Tuesday" within a week, "3 December" after that, with the year only if it is another year. Times follow the system's 12 or 24 hours.

## Access

Every control reachable by keyboard and named for screen readers. The desk is a list of screens for them, not a picture. Text contrast at least 4.5 to 1, which the tokens meet. Late and broken states always have words, never only colour. Works at 200% system text size: the panel scrolls.

## Assets

`assets/mark.svg` for everything from 16 to 512. Make `.ico` and adaptive Android icons from it: for Android the ink tile is the background layer, the two screens the foreground at 66%. Tray marks are one colour: `mark-tray-light.svg` on light bars, `mark-tray-dark.svg` on dark. Joined: solid. Not joined: 45% opacity. Problem: a 5 px `--warn` dot bottom right.

Icons are in `assets/icons.svg` as one sprite. They are Lucide, drawn at 16 with the stroke left at 2 of 24 units. Wallpaper by Alessio Soggetti on Unsplash, free to use and redistribute as part of the app; credit stays in the footer and `NOTICE.md`.
