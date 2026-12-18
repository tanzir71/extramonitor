# 06 Website

One static page in `docs/`, served by GitHub Pages at `https://tanzir71.github.io/extramonitor/`, plus `docs/join/` and the guide pages in `10-SEARCH.md`. Pictures: `screens/landing-1440.png`, `screens/landing-390.png`, `screens/landing-guide-1440.png`. Figma nodes 13:2, 14:307 and 25:713.

Plain HTML, one CSS file that imports `tokens.css`, one small script. No framework, no build step, no analytics, no cookies, no fonts from elsewhere. Under 400 KB in all.

## The idea

The headline is written across two screens: "Use your tablet as a second" on the computer, "monitor." on the tablet, with the blue line between them and one calendar window lying over both. The page shows the product by being it, and the headline is the sentence people type into a search.

## Column and type

Every page, the nav, hero and footer included, sits in **one centred column, 1120 wide**. At 1440 that leaves 160 on each side. Nothing but a section's ground colour goes wider.

```css
.column{ width:min(1120px, 100% - 2*var(--side)); margin-inline:auto }
:root{ --side:48px }  @media (max-width:899px){ :root{ --side:24px } }
```

Three columns of 352 with 32 between them: they start at 0, 384 and 768 inside the column. Tables, guide links and "Good to know first" use the same three lines.

| | From 900 wide | Phone |
|---|---|---|
| Home headline | `display-56` | `heading-40` |
| Guide page title | `heading-40` | `heading-28` |
| Section heading | `heading-28` | `heading-24` |
| "Good to know first", "What to expect", system names under Download | `heading-20` | `heading-20` |
| Headings inside a section | `ui-15` | `ui-15` |
| Text | `body-16` | `body-16` |

Do not go above these sizes. Sections have 96 above and below (guide pages 80), 72 on a phone.

## Hero, 1440 wide

Two boxes with 8 px ink bezels and one wallpaper running through both (`background-attachment` will not do it: give both the same image and shift `background-position` by the box offset).

| | x | y | w | h |
|---|---|---|---|---|
| Nav | 0 | 0 | 1440 | 72 |
| Main screen | 168 | 88 | 736 | 520 |
| Blue line | 917 | 160 | 4 | 448 |
| Tablet screen | 934 | 160 | 338 | 448 |

The sizes are inside the bezels, so the outer edges land on the column.

- **One line across both screens.** "Use your tablet as a second" ends 20 px from the main screen's right edge. "monitor." starts 18 px from the tablet screen's left edge, on the same baseline. Headline top 100 px below the main screen's top.
- Text and buttons start 3 px right of the "U". Text 392 wide, 16 below the headline. Buttons 20 below the text.
- The calendar is real HTML, 800 × 440 at 0.7, 266 px of it on the main screen, 236 px from its top. Each screen holds its own copy, the second shifted, both clipped. Nothing is lost in the gap, like a real desktop.
- **It can be dragged.** Pointer or finger on its title bar moves both copies together, within the two screens. On load it slides from fully on the main screen to its place in 900 ms with `--ease`, once. With reduced motion it is already there. It is decoration for screen readers (`aria-hidden`), so it must hold no information.
- The `h1` is one element, in this order in the HTML: "Use your tablet as a second monitor." Real text, not a picture. Search engines and screen readers must get the whole sentence.
- On a phone the main screen holds two lines ("Use your tablet / as a second", 40 px) and the tablet screen starts with "monitor." The screens are 326 wide inside their bezels, 132 and 500 high.

Between 900 and 1216 wide, scale the whole hero, headline included, with the column. It never grows past the sizes above. Below 900 px it becomes two stacked screens with the line lying flat, as in the 390 picture.

## Sections

| Section | Ground | Notes |
|---|---|---|
| The desk | surface | The app window is real HTML from the desktop app's CSS, not a picture, at `zoom: .8333` (800 wide). Text left, 280 wide |
| Speed | ground | Bar widths are the milliseconds, to scale. Numbers come from `docs/numbers.json` |
| Pairing | dark desk | Always dark, in both themes. Text 288 wide |
| Any browser | ground | Picture left, 720 wide, text in the third column. The picture is the real browser page's HTML at 0.5625, not an image |
| Plain answers | surface | Three panels in `--desk` boxes, 352 × 364, radius 14 |
| Works with, Good to know first | ground | A real `<table>` |
| Download | surface | See below |
| Footer | ground | Seven guide links on every page, as real links. Keep the OpenDisplay credit |

Between 900 and 1216 wide the three columns stay three and share the narrower column equally, 24 between them. Below 900 everything is one column.

## Numbers

`docs/numbers.json`:

```json
{ "measured": false, "total": 45, "stages": [["Compress it",5],["Cross the Wi-Fi",8],["Unpack it on the tablet",11],["Light the pixels",21]], "cable": 40 }
```

While `measured` is false the text is "Our target from the computer to a tablet on 5 GHz Wi-Fi, set from what the OpenDisplay project measured on a Pixel. The app shows you the real number, stage by stage." After milestone 10, put in the measured values and change it to "Measured on a <tablet> and a <computer>, 5 GHz Wi-Fi, 60 pictures a second. The app shows you your own number, stage by stage." Never mix the two.

## Before there is a release

The page goes live in milestone 1, long before the app. Until `docs/release.json` has a version:
- The hero has one primary button, "Follow on GitHub", and the line "In development. No downloads yet." in `ui-13` under it.
- Download shows the three systems without buttons and the same line.
- The warning box is hidden.

`release.json`: `{ "version": null, "files": { "windows": null, "deb": null, "rpm": null, "aur": null, "apk": null, "obtainium": null }, "sha256": {} }`. The script fills the buttons from it. On a phone the hero button is "See downloads".

Pick the first hero button by system: Windows, Linux or Android. Others see "See downloads".

## The join page

`docs/join/index.html`, opened by a phone camera. Reads the part after `#`, sends it nowhere.

- Heading "Join Studio PC" (name from the code), text "Open this in ExtraMonitor to finish.", primary "Open ExtraMonitor" to `extramonitor://join#…`, secondary "Get the app" to the APK, quiet "Use the browser instead" to `http://<first address>:9013/`.
- On an iPad, iPhone, Mac or Chromebook there is no app to open, so the one button is "Open in this browser", to the same address. An iPad calls itself a Mac: treat a Mac with `navigator.maxTouchPoints > 1` as an iPad.
- No code or a broken one: "This code is not complete. Scan it again from the app on your computer."
- `<meta name="referrer" content="no-referrer">`, no outside requests at all.

## Head

Titles, descriptions, canonical links and structured data are in `10-SEARCH.md`. Open Graph picture 1200 × 630: the hero's two screens, exported from the page. `docs/.nojekyll` so folders are served as they are.

## Check

Lighthouse on mobile: performance 95, accessibility 100. No sideways scrolling at 320. Works without the script, apart from dragging and the buttons, which then point to the releases page.
