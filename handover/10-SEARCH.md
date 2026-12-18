# 10 Being found

## The name

**ExtraMonitor**, one word, capital E and M. "Extra monitor for laptop" is a common search and reads as what the product does. "Monitor" is the word people use: Google completes "tablet as second monitor" with Windows, Linux, USB, wired and app, and does much less for "second screen".

Checked on 18 December 2026:

| Where | Result |
|---|---|
| GitHub | One empty repo of that name, no stars |
| Product Hunt | None |
| Domains | `extramonitor.app` and `.dev` were free. `extramonitor.com` was registered in September 2026 by somebody else, and what is on it could not be seen |
| Trademarks | Not checked |
| Passed over | SpareScreen, TabletMonitor, SecondMonitor and SpareMonitor (small projects for the same job), SideMonitor (too close to Side Screen) |

An exact name does not bring rank by itself. Useful pages, the README and links do. The name helps people understand the result and remember it.

## The pages

Each answers one thing people ask and has its own steps, limits and picture. **Do not make more by swapping a word.** Google treats that as spam, and readers do too. Layout: `screens/landing-guide-1440.png`, Figma 25:713. Below 900 px one column, as on the home page.

| Path under the site | What people type |
|---|---|
| `/` | tablet as second monitor, use tablet as second monitor windows 11, tablet monitor app |
| `/android-tablet-second-monitor-windows/` | android tablet as second monitor windows 11, via usb |
| `/android-tablet-second-monitor-linux/` | tablet as second monitor linux, arch, mint |
| `/phone-as-second-monitor/` | use phone as second monitor usb, wireless |
| `/mac-as-second-monitor-for-pc/` | use macbook as second monitor for windows, imac as second monitor for pc |
| `/ipad-second-monitor-windows-no-app/` | ipad as second monitor windows no app, without app, free |
| `/laptop-as-second-monitor/` | use laptop as second monitor wirelessly, chromebook as second monitor |
| `/spacedesk-alternative/` | spacedesk alternative for linux, open source, github, free |

All phrases come from Google's own completions on that date (English, US). Completions show what people ask, not how many.

## Titles and descriptions

| Page | `<title>` | Description |
|---|---|---|
| `/` | Use your tablet as a second monitor, free - ExtraMonitor | Turn an Android tablet, iPad, Mac or old laptop into an extra screen for a Windows or Linux PC. Free, open source, no account. |
| windows | Android tablet as a second monitor on Windows 11 | Use an Android tablet as a second monitor for Windows 10 or 11, by Wi-Fi or USB cable. Free and open source, in three steps. |
| linux | Android tablet as a second monitor on Linux | A real second monitor on GNOME, Plasma, Hyprland and Sway, under Wayland. No dummy plug, no xrandr. Free and open source. |
| phone | Use a phone as a second monitor, by USB or Wi-Fi | Keep chat, music or a timer on your phone as a small second monitor for Windows or Linux. Free and open source. |
| mac | Use a MacBook or iMac as a second monitor for a PC | Show part of your Windows or Linux desktop on an old Mac, in its browser. Nothing to install on the Mac. Free, open source. |
| ipad | iPad as a second monitor for Windows, no app needed | Use an iPad as a second monitor for a Windows or Linux PC in Safari. Nothing to install on the iPad. Free, open source. |
| laptop | Use an old laptop or Chromebook as a second monitor | Turn a spare laptop or Chromebook into a second monitor over Wi-Fi. No HDMI input needed. Free and open source. |
| spacedesk | Open source spacedesk alternative for Windows, Linux | A free, open source alternative to spacedesk that also extends Linux desktops. What each one does better, side by side. |

## What each guide says

Same parts each time: `h1`, intro, one download button, three steps with pictures, "What to expect" with four points, guides, footer. The Mac page is in the picture. Copy the text below as it is.

### `/mac-as-second-monitor-for-pc/`
As in the picture. Pictures: crops of `desktop-03`, `browser-01`, `desktop-01`.

### `/android-tablet-second-monitor-windows/`
**Use an Android tablet as a second monitor on Windows 11**
Any tablet with Android 8 or later will do. Windows sees it as a real monitor: drag a window onto it and it stays there. It works by Wi-Fi or USB cable, on Windows 10 too.
1. **Open ExtraMonitor on the PC.** Unzip it, open it, and agree to the display driver. Windows needs one to add a monitor. (`desktop-11`)
2. **Scan the code with the tablet.** Its camera opens a page with the app. Install it, then scan again from the app. (`desktop-03`)
3. **Put it where it sits.** Drag the tablet on the map to its real place next to your monitor. (`desktop-05`)

Expect: **Windows will warn you.** The app has no paid certificate. Choose More info, then Run anyway. If Smart App Control is on, Windows blocks it. · **A cable is steadier.** Switch on USB tethering on the tablet. ExtraMonitor opens the right page for you. · **Touch and pen work.** Pen pressure too. · **No sound yet.** The sound stays on the PC in version 1.0.

### `/android-tablet-second-monitor-linux/`
**Use an Android tablet as a second monitor on Linux**
spacedesk has no Linux version. ExtraMonitor adds a real monitor to GNOME, Plasma, Hyprland and Sway, under Wayland, without a dummy plug or xrandr commands.
1. **Install the package.** There is a deb and an rpm. Then open ExtraMonitor. (`desktop-02`)
2. **Scan the code with the tablet.** Its camera opens a page with the app. Install it, then scan again from the app. (`desktop-03`)
3. **Put it where it sits.** Drag the tablet on the map to its real place next to your monitor. (`desktop-05`)

Expect: **It needs a recent desktop.** GNOME 48, Plasma 6.8, Hyprland 0.55, Sway 1.10, or later. On Plasma 6.7, sign out once after installing. · **No X11.** X11 sessions are not supported. · **A cable without developer mode.** Plug the tablet in and agree on its screen. · **Let the graphics card help.** Fedora leaves out the part that makes the video. ExtraMonitor shows the command that adds it.

### `/phone-as-second-monitor/`
**Use a phone as a second monitor, by USB or Wi-Fi**
A phone is too small for a spreadsheet and just right for a chat, a player, a timer or a build log. It frees your main screen from the window you only glance at.
1. **Open ExtraMonitor on the PC.** Press Add a screen. (`desktop-03`)
2. **Scan the code with the phone.** Install the Android app from the page that opens, then scan again from the app. (`android-08`)
3. **Stand it beside your monitor.** Turn it either way. The picture turns with it. (`desktop-08`)

Expect: **Make text bigger.** Use Size of text and windows until it reads well. · **USB or Wi-Fi.** A cable also keeps the phone charged. · **iPhone works in Safari.** There is no app for it, and Safari keeps its bars on screen. · **It uses battery.** Save battery halves the pictures per second.

### `/ipad-second-monitor-windows-no-app/`
**Use an iPad as a second monitor for Windows, without an app**
Open a page in Safari and the iPad becomes an extra screen for your PC. Nothing from the App Store, no account. It works with a Linux PC too.
1. **Press Add a screen on the PC.** (`desktop-03`)
2. **Point the iPad's camera at the code.** Choose Open in this browser. Both screens now show a number. (`browser-01`)
3. **Press Let it join on the PC.** Then choose Full screen on the iPad. (`browser-02`)

Expect: **It asks every time.** A browser is not remembered. · **Wi-Fi only.** There is no cable mode in a browser. · **Want an app?** OpenDisplay has one for iPad. It joins when you allow OpenDisplay apps in settings, but without encryption. · **No sound yet.** The sound stays on the PC in version 1.0.

### `/laptop-as-second-monitor/`
**Use an old laptop or Chromebook as a second monitor**
The HDMI port on a laptop only sends a picture out, so a cable between two laptops does nothing. ExtraMonitor sends the picture over your network instead.
1. **Press Add a screen on your main computer.** (`desktop-03`)
2. **Open the address in the old laptop's browser.** Windows, Linux, Mac or ChromeOS, it does not matter. (`browser-01`)
3. **Press Let it join.** Then choose Full screen on the old laptop. (`browser-02`)

Expect: **Use the app if you do this daily.** On Windows and Linux the laptop can run ExtraMonitor too. Then it joins by itself. · **Your main keyboard stays in charge.** The old laptop is a screen, not a second computer to type on. · **Both need the same network.** A network cable is steadier than Wi-Fi. · **Very old browsers will not do.** If the picture does not come, try Chrome or Firefox.

### `/spacedesk-alternative/`
**An open source alternative to spacedesk**
Both turn another device into a monitor. spacedesk is older, does more on Windows, and is closed source. ExtraMonitor is open source and also extends Linux desktops. Pick the one that fits.

A table in place of the three steps:

| | ExtraMonitor | spacedesk |
|---|---|---|
| Extends Windows 10 and 11 | Yes | Yes |
| Extends Linux | GNOME, Plasma, Hyprland, Sway | No |
| Extends macOS | No | Beta |
| Extra screens at once | 4 | 16 |
| iPhone and iPad | In the browser | App, and browser |
| In the browser | As many as there are free screens | One at a time, beta |
| Sound | Not yet | Yes |
| Source code | Open, GPL-3.0 | Closed |
| Cost | Free for everyone | Free for private use, paid for business |

Under it: "spacedesk's side was read from its website and manual on 18 December 2026. ExtraMonitor is not related to spacedesk or datronicsoft." Link to their site. Read it again before every release and change the date.
"What to expect" becomes **Choose spacedesk if** (more than four screens, an iPad app with a cable, sound) and **Choose ExtraMonitor if** (your PC runs Linux, you want open source, you use it at work without a licence).

## In every page's head

- `title`, `description`, `link rel="canonical"` with the full address, Open Graph and Twitter tags with that page's own picture.
- One `h1`. All text real text in the HTML, without the script. Pictures with `alt` that says what is seen, `width` and `height` set, WebP.
- On `/` only, one JSON-LD block: `SoftwareApplication` with `name`, `applicationCategory: "UtilitiesApplication"`, `operatingSystem: "Windows 10, Windows 11, Linux, Android 8"`, `offers` with price 0, `softwareVersion` from `release.json`, `license`, `author`. **No rating and no review**, we have none. No FAQ markup, Google shows it only for government and health sites.
- `docs/sitemap.xml` with the eight pages. No `robots.txt`: it only counts at the top of a domain, and `tanzir71.github.io/robots.txt` is another repo's business.

The Linux page may name the AUR package once it is published, not before.

## Before there is a release

The home page and `/spacedesk-alternative/` go live in milestone 1 with the "In development" line from 06, and may be indexed. The other six carry `<meta name="robots" content="noindex">` and stay out of the sitemap until 1.0.0. Somebody who searches for a fix today must not land on a page for an app they cannot get. Milestone 11 removes the tag, adds them to the sitemap, and checks every sentence against what was really built.

## The README

It will often rank above the website, so write it as a page. First line: "Use a tablet, phone, Mac or old laptop as a second monitor for Windows and Linux." Then the picture, then the rest as in 09. Link each guide once, with its title as the link text.

Repo description as in `START-HERE.md`, website field set, and these topics:

```powershell
gh repo edit tanzir71/extramonitor --homepage "https://tanzir71.github.io/extramonitor/" --add-topic second-monitor,extra-monitor,second-screen,spacedesk-alternative,virtual-display,extend-display,tablet,android,windows,linux,wayland,webrtc,tauri,rust
```

## For the user, in `TESTING.md`

Only the user can do these. List them, do not do them:
1. Add the site in Google Search Console and Bing Webmaster Tools, put the tag they give into `docs/index.html`, and send the sitemap.
2. Link to it from tanziro.com. A new `github.io` page has no standing of its own, and this is the quickest way to lend it some.
3. After 1.0.0: suggest it on AlternativeTo as an alternative to spacedesk, Duet Display and Deskreen.
4. If they buy a domain (`extramonitor.app` was free): set `site` in `product.json`, add `docs/CNAME`, and build again. GitHub forwards the old address.
