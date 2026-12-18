import QRCode from "qrcode";
import type { Display, Id, Problem, Screen, State } from "./ipc";
import { createBridge, type EngineBridge } from "./transport";

const appEl = document.getElementById("app")!;
const srLive = document.getElementById("sr-live")!;

let bridge: EngineBridge;
let state: State | null = null;
let selectedId: Id | null = null;
let showSettings = false;
let showNearbyList = false;
let showAddressInput = false;
let stagesExpanded = false;
let copiedBug = false;
let copiedAddr = false;
let pausedAll = false;
let mockName = "01-desk";
let mockTheme: "system" | "light" | "dark" = "system";
let mockLogText = "";
let qrCacheKey = "";
let qrCacheSvg = "";

// Drag state
interface DragCtx {
  id: Id;
  startClientX: number;
  startClientY: number;
  origMmX: number;
  origMmY: number;
  curMmX: number;
  curMmY: number;
  active: boolean;
  snapSide: "left" | "right" | "above" | "below" | null;
  snapTargetName: string | null;
  scale: number;
  offsetX: number;
  offsetY: number;
}
let drag: DragCtx | null = null;

function announce(text: string) {
  srLive.textContent = "";
  requestAnimationFrame(() => { srLive.textContent = text; });
}

function escHtml(s: string): string {
  return s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

function iconSvg(id: string, cls = "icon"): string {
  return `<svg class="${cls}" aria-hidden="true"><use href="/assets/icons.svg#${id}"></use></svg>`;
}

function kindIcon(kind: Screen["kind"]): string {
  if (kind === "phone") return "smartphone";
  if (kind === "laptop") return "laptop";
  return "tablet";
}

function kindNoun(kind: Screen["kind"]): string {
  return kind === "phone" ? "phone" : kind === "laptop" ? "laptop" : "tablet";
}

function formatTime(ms?: number): string {
  if (!ms) return "";
  try {
    return new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" }).format(new Date(ms));
  } catch {
    const d = new Date(ms);
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
}

function formatSeenDate(ms: number): string {
  const now = Date.now();
  const diffDays = (now - ms) / 86_400_000;
  const d = new Date(ms);
  try {
    if (diffDays < 7) {
      return new Intl.DateTimeFormat(undefined, { weekday: "long" }).format(d);
    }
    const opts: Intl.DateTimeFormatOptions = { day: "numeric", month: "long" };
    if (d.getFullYear() !== new Date(now).getFullYear()) opts.year = "numeric";
    return new Intl.DateTimeFormat(undefined, opts).format(d);
  } catch {
    return d.toDateString();
  }
}

function relationLabel(scr: Screen, displays: Display[]): string {
  const main = displays.find(d => d.main) || displays[0];
  if (!main) return "";
  const mx = main.at.x + main.mm.w / 2;
  const my = main.at.y + main.mm.h / 2;
  const sx = scr.at.x + scr.mm.w / 2;
  const sy = scr.at.y + scr.mm.h / 2;
  const dx = sx - mx;
  const dy = sy - my;
  const side = Math.abs(dx) >= Math.abs(dy)
    ? (dx < 0 ? "Left of" : "Right of")
    : (dy < 0 ? "Above" : "Below");
  return `${side} ${main.name}`;
}

function resolveWallpaper(st: State): string {
  const wp = st.computer.displays.find(d => d.wallpaper)?.wallpaper;
  if (wp && wp !== "__wallpaper__") return wp;
  return "/assets/wallpaper.webp";
}

function dashedRectSvg(w: number, h: number): string {
  return `<svg class="dash-outline" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-hidden="true">
    <rect x="0.75" y="0.75" width="${Math.max(1, w - 1.5)}" height="${Math.max(1, h - 1.5)}" rx="3" fill="none" stroke="var(--line-strong)" stroke-width="1.5" stroke-dasharray="5 5"/>
  </svg>`;
}

interface DeskLayout {
  scale: number;
  offsetX: number;
  offsetY: number;
  minMmX: number;
  minMmY: number;
  totalPxW: number;
  totalPxH: number;
}

function computeDeskLayout(st: State, deskW: number, deskH: number): DeskLayout {
  type Box = { x: number; y: number; w: number; h: number };
  const boxes: Box[] = [];
  for (const d of st.computer.displays) boxes.push({ x: d.at.x, y: d.at.y, w: d.mm.w || 508, h: d.mm.h || 286 });
  for (const s of st.screens) boxes.push({ x: s.at.x, y: s.at.y, w: s.mm.w || 237, h: s.mm.h || 148 });
  // Include placeholder when pairing or empty
  const main = st.computer.displays.find(d => d.main) || st.computer.displays[0];
  if (st.screens.length === 0 && main && (st.pairing || st.problem)) {
    boxes.push({ x: main.at.x + main.mm.w + 15, y: main.at.y + (main.mm.h - 148) / 2, w: 237, h: 148 });
  }
  const minX = Math.min(...boxes.map(b => b.x));
  const minY = Math.min(...boxes.map(b => b.y));
  const maxX = Math.max(...boxes.map(b => b.x + b.w));
  const maxY = Math.max(...boxes.map(b => b.y + b.h));
  const spanW = Math.max(100, maxX - minX);
  const spanH = Math.max(100, maxY - minY);

  const availW = Math.max(200, deskW - 128);
  const availH = Math.max(200, deskH - 160);
  let scale = Math.min(availW / spanW, availH / spanH);
  if (main && main.mm.w > 0) {
    scale = Math.min(scale, 360 / main.mm.w);
  }
  const totalPxW = spanW * scale;
  const totalPxH = spanH * scale;
  const offsetX = Math.round((deskW - totalPxW) / 2 - minX * scale);
  const offsetY = Math.round((deskH - totalPxH) / 2 - minY * scale - 10);
  return { scale, offsetX, offsetY, minMmX: minX, minMmY: minY, totalPxW, totalPxH };
}

function renderTitlebar(st: State): string {
  const isLinux = st.computer.os === "linux";
  if (isLinux) {
    return `<header class="titlebar linux" data-tauri-drag-region>
      <button class="tb-btn linux-icon" data-act="toggle-settings" aria-label="Settings" title="Settings">${iconSvg("settings-2")}</button>
      <div class="tb-center" data-tauri-drag-region>ExtraMonitor</div>
      <button class="tb-btn linux-close" data-act="win-close" aria-label="Close" title="Close">${iconSvg("x")}</button>
    </header>`;
  }
  return `<header class="titlebar" data-tauri-drag-region>
    <div class="tb-left" data-tauri-drag-region>
      <img src="/assets/mark.svg" alt="" width="16" height="16">
      <span class="tb-title">ExtraMonitor</span>
    </div>
    <div class="tb-right">
      <button class="tb-btn" data-act="toggle-settings" aria-label="Settings" title="Settings">${iconSvg("settings-2")}</button>
      <button class="tb-btn" data-act="win-min" aria-label="Minimise">${iconSvg("minus")}</button>
      <button class="tb-btn" data-act="win-max" aria-label="Maximise">${iconSvg("square")}</button>
      <button class="tb-btn close" data-act="win-close" aria-label="Close">${iconSvg("x")}</button>
    </div>
  </header>`;
}

function renderMockBar(): string {
  if (!bridge.isMock) return "";
  const opts = (bridge.mockNames || []).map(n => `<option value="${escHtml(n)}"${n === mockName ? " selected" : ""}>${escHtml(n)}</option>`).join("");
  return `<div class="mock-bar">
    <label>Mock state <select id="mock-select">${opts}</select></label>
    <label>Theme <select id="mock-theme">
      <option value="system"${mockTheme === "system" ? " selected" : ""}>System</option>
      <option value="light"${mockTheme === "light" ? " selected" : ""}>Light</option>
      <option value="dark"${mockTheme === "dark" ? " selected" : ""}>Dark</option>
    </select></label>
    <button class="btn btn-quiet" style="height:24px;font-size:12px" data-act="pause-toggle">${pausedAll ? "Resume" : "Pause everything"}</button>
    <button class="btn btn-quiet" style="height:24px;font-size:12px" data-act="quit-app">Quit</button>
    <span class="mock-log" title="${escHtml(mockLogText)}">${escHtml(mockLogText || "Ready")}</span>
  </div>`;
}

function renderFirstLaunch(): string {
  return `<main class="full-page">
    <h1 class="heading-28">What is this computer for?</h1>
    <p class="body-16" style="color:var(--ink-2);margin-top:8px">You can change this later in settings.</p>
    <div class="choice-grid">
      <button class="choice-card" data-act="set-role" data-role="main">
        <div class="choice-art" aria-hidden="true">
          <div class="art-mon"></div><div class="art-join"></div><div class="art-tab dashed"></div>
        </div>
        <div>
          <div class="ui-15">My main computer</div>
          <p class="ui-13" style="color:var(--ink-2);margin-top:4px">Add a tablet, a phone, a Mac or an old laptop to it as more screen.</p>
        </div>
      </button>
      <button class="choice-card" data-act="set-role" data-role="extra">
        <div class="choice-art" aria-hidden="true">
          <div class="art-mon dashed"></div><div class="art-join"></div><div class="art-tab"></div>
        </div>
        <div>
          <div class="ui-15">An extra screen</div>
          <p class="ui-13" style="color:var(--ink-2);margin-top:4px">Show the desktop of another computer here.</p>
        </div>
      </button>
    </div>
  </main>`;
}

function renderExtraScreen(st: State): string {
  const hosts = st.nearby;
  const cards = hosts.map((h, idx) => {
    const isPaired = idx === 0 && h.secure;
    return `<div class="host-card">
      <div class="host-left">
        ${iconSvg("monitor")}
        <div>
          <div class="ui-13-strong">${escHtml(h.name)}</div>
          <div class="ui-12" style="color:var(--ink-3)">${escHtml(h.os ? `${h.os}, on this Wi-Fi` : "On this Wi-Fi")}</div>
        </div>
      </div>
      <button class="btn ${isPaired ? "btn-primary" : "btn-secondary"}" data-act="connect-id" data-id="${escHtml(h.id)}">${isPaired ? "Show" : "Ask to join"}</button>
    </div>`;
  }).join("");

  return `<main class="extra-page">
    <div class="extra-inner">
      <div>
        <h1 class="heading-28">Show which computer here?</h1>
        <p class="body-16" style="color:var(--ink-2);margin-top:6px">This laptop becomes a screen for the one you pick.</p>
      </div>
      ${cards || `<p class="ui-13" style="color:var(--ink-2)">Looking for computers on this Wi-Fi…</p>`}
      <p class="ui-13" style="color:var(--ink-2);margin-top:4px">Press Esc three times to leave full screen.</p>
      ${showAddressInput
        ? `<form class="addr-form" id="addr-form">
            <input class="addr-input" id="addr-input" placeholder="192.168.0.14" aria-label="Computer address" required>
            <button class="btn btn-primary" type="submit">Connect</button>
            <button class="btn btn-quiet" type="button" data-act="toggle-addr">Cancel</button>
          </form>`
        : `<div><button class="btn btn-quiet" style="margin-left:-8px" data-act="toggle-addr">Type an address</button></div>`}
    </div>
  </main>`;
}

function renderSettings(st: State): string {
  const screensRows = st.screens.map(s => {
    const statusText = s.state === "joined" || s.state === "late"
      ? "Connected"
      : `Last seen ${formatSeenDate(s.lastSeen)}`;
    return `<div class="set-row">
      <div class="set-row-left">${iconSvg(kindIcon(s.kind))}<span>${escHtml(s.name)}</span></div>
      <span class="ui-13" style="color:var(--ink-3);margin-right:auto;margin-left:32px">${escHtml(statusText)}</span>
      <button class="btn btn-quiet" data-act="forget" data-id="${escHtml(s.id)}">Remove</button>
    </div>`;
  }).join("");

  const driverRow = st.computer.os === "windows" ? `
    <div class="set-row">
      <span>Display driver</span>
      <span class="ui-13" style="color:var(--ink-3);margin-right:auto;margin-left:32px">${escHtml(st.setup.driverVersion || (st.setup.driver === "ok" ? "Installed" : "Not installed"))}</span>
      ${st.setup.driver === "ok" ? `<button class="btn btn-quiet" data-act="remove-driver">Remove</button>` : ""}
    </div>` : "";

  return `<main class="settings-page">
    <div style="margin-bottom:12px">
      <button class="btn btn-quiet" style="margin-left:-8px" data-act="close-settings">Back to the desk</button>
    </div>

    <section class="set-section">
      <div class="set-sec-title">This computer</div>
      <div class="set-rows">
        <div class="set-row">
          <label for="pc-name-input">Name</label>
          <input id="pc-name-input" class="set-name-input" value="${escHtml(st.computer.name)}" aria-label="Computer name">
        </div>
        <div class="switch-row" data-act="toggle-setting" data-key="openAtSignIn">
          <span>Open in the tray when I sign in</span>
          <button class="switch-track" role="switch" aria-checked="${st.settings.openAtSignIn}" aria-label="Open in the tray when I sign in"></button>
        </div>
        <div class="set-row">
          <span>Use it as</span>
          <div class="segmented" style="width:190px">
            <button aria-pressed="${st.role !== "extra"}" data-act="set-role" data-role="main">Main</button>
            <button aria-pressed="${st.role === "extra"}" data-act="set-role" data-role="extra">Extra screen</button>
          </div>
        </div>
      </div>
    </section>

    <section class="set-section">
      <div class="set-sec-title">Screens that can join</div>
      <div class="set-rows">
        ${screensRows || `<div class="ui-13" style="color:var(--ink-3)">No screens added yet.</div>`}
        <div style="margin-top:8px">
          <div class="switch-row" data-act="toggle-setting" data-key="allowOpenDisplay">
            <span>Let OpenDisplay apps connect</span>
            <button class="switch-track" role="switch" aria-checked="${st.settings.allowOpenDisplay}" aria-label="Let OpenDisplay apps connect"></button>
          </div>
          <div class="ui-12" style="color:var(--ink-3);margin-top:2px">They have no encryption. Anyone on this network could watch.</div>
        </div>
      </div>
    </section>

    <section class="set-section">
      <div class="set-sec-title">When a screen leaves</div>
      <div class="set-rows">
        <div class="switch-row" data-act="toggle-setting" data-key="moveWindowsBack">
          <span>Move its windows to this computer, and back again later</span>
          <button class="switch-track" role="switch" aria-checked="${st.settings.moveWindowsBack}" aria-label="Move its windows to this computer, and back again later"></button>
        </div>
      </div>
    </section>

    <section class="set-section">
      <div class="set-sec-title">Picture</div>
      <div class="set-rows">
        <div class="set-row">
          <span>Encoder</span>
          <span class="ui-13" style="color:var(--ink-2)">${st.encoder ? escHtml(`${st.encoder.name}, ${st.encoder.codec}`) : "None"}</span>
        </div>
        ${driverRow}
      </div>
    </section>

    <section class="set-section">
      <div class="set-sec-title">ExtraMonitor ${escHtml(st.version)}</div>
      <div class="set-rows">
        <p class="ui-13" style="color:var(--ink-2);margin:0 0 8px">No account and no tracking. Screens talk to this computer directly.</p>
        <div style="display:flex;align-items:center;gap:12px;flex-wrap:wrap">
          <button class="btn btn-secondary" data-act="bug-report">${copiedBug ? "Copied" : "Copy a bug report"}</button>
          <a class="btn btn-quiet" href="https://github.com/tanzir71/extramonitor/releases" target="_blank" rel="noreferrer">Check for a new version</a>
          <button class="btn btn-quiet" data-act="pause-toggle">${pausedAll ? "Resume" : "Pause everything"}</button>
          <button class="btn btn-quiet" data-act="quit-app">Quit</button>
        </div>
      </div>
    </section>
  </main>`;
}

function renderProblemPanel(st: State, prob: Problem): string {
  const scr = prob.screen ? st.screens.find(s => s.id === prob.screen) : undefined;
  const scrName = scr ? scr.name : "The tablet";
  switch (prob.code) {
    case "driver-missing":
      return `<aside class="panel">
        <div class="panel-head"><h2>Windows needs a display driver</h2></div>
        <p class="panel-body-p">Windows can only extend onto a screen it has a driver for. ExtraMonitor brings one called Virtual Display Driver. It is open source and signed by SignPath Foundation.</p>
        <p class="panel-body-p">Windows will ask you twice: to allow the change, and to trust the publisher.</p>
        <p class="panel-body-p">You can remove it in settings at any time.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="driver-missing">Install the driver</button>
          <a class="btn btn-quiet btn-full" href="https://github.com/VirtualDrivers/Virtual-Display-Driver" target="_blank" rel="noreferrer">See where it comes from</a>
        </div>
      </aside>`;
    case "driver-refused":
      return `<aside class="panel">
        <div class="panel-head"><h2>Windows refused the driver</h2></div>
        <p class="panel-body-p">You or a security setting said no, so there is no extra screen yet. A copy of this screen still works.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="driver-refused">Try again</button>
          <button class="btn btn-secondary btn-full" data-act="copy-instead">Show a copy instead</button>
          <button class="btn btn-quiet btn-full" data-act="bug-report">${copiedBug ? "Copied" : "Copy a bug report"}</button>
        </div>
      </aside>`;
    case "screen-off": {
      const suggestBug = prob.data?.suggestBugReport === "true";
      const buttons = suggestBug
        ? `<button class="btn btn-primary btn-full" data-act="bug-report">${copiedBug ? "Copied" : "Copy a bug report"}</button>
           <button class="btn btn-secondary btn-full" data-act="fix" data-code="screen-off" data-screen="${escHtml(prob.screen || "")}">Turn it on</button>`
        : `<button class="btn btn-primary btn-full" data-act="fix" data-code="screen-off" data-screen="${escHtml(prob.screen || "")}">Turn it on</button>
           <button class="btn btn-quiet btn-full" data-act="bug-report">${copiedBug ? "Copied" : "Copy a bug report"}</button>`;
      return `<aside class="panel">
        <div class="panel-head"><h2>Windows turned this screen off</h2></div>
        <p class="panel-body-p">The tablet is connected, but Windows has its screen switched off. This can happen after a graphics driver update.</p>
        <div class="panel-bottom">
          ${buttons}
        </div>
      </aside>`;
    }
    case "firewall":
      return `<aside class="panel">
        <div class="panel-head"><h2>The firewall is in the way</h2></div>
        <p class="panel-body-p">${escHtml(scrName)} can see this computer but cannot reach it. Windows needs to let ExtraMonitor through on private networks.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="firewall">Let ExtraMonitor through</button>
          <button class="btn btn-quiet btn-full" data-act="dismiss" data-code="firewall">Not now</button>
        </div>
      </aside>`;
    case "encoder-slow": {
      const cmd = prob.data?.command;
      return `<aside class="panel">
        <div class="panel-head"><h2>Your graphics card could do this faster</h2></div>
        ${cmd
          ? `<p class="panel-body-p">Fedora leaves out the part that makes H.264 video, so the processor is doing the work. This installs it from RPM Fusion:</p>
             <div class="cmd-block">${escHtml(cmd)}</div>`
          : `<p class="panel-body-p">Your system has no H.264 encoder for this graphics card.</p>`}
        <div class="panel-bottom">
          ${cmd ? `<button class="btn btn-secondary btn-full" data-act="copy-cmd" data-cmd="${escHtml(cmd)}">Copy the command</button>` : ""}
          <button class="btn btn-quiet btn-full" data-act="dismiss" data-code="encoder-slow">Keep using the processor</button>
        </div>
      </aside>`;
    }
    case "sign-out":
      return `<aside class="panel">
        <div class="panel-head"><h2>Sign out once to finish</h2></div>
        <p class="panel-body-p">Plasma 6.7 and older let an app add a screen only after you sign in again. Plasma 6.8 does not need this.</p>
        <div class="panel-bottom">
          <button class="btn btn-secondary btn-full" data-act="dismiss" data-code="sign-out">I will do it later</button>
        </div>
      </aside>`;
    case "portal-ask":
      return `<aside class="panel">
        <div class="panel-head"><h2>Your desktop asks first</h2></div>
        <p class="panel-body-p">A window from the system opens next. Pick the new screen there and press Share. ExtraMonitor gets that one screen to send, and nothing else.</p>
        <p class="panel-body-p">It can remember the answer, so this happens once.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="portal-ask">Continue</button>
        </div>
      </aside>`;
    case "desktop-unsupported": {
      const deskName = prob.data?.desktop || st.computer.desktop || "this desktop";
      return `<aside class="panel">
        <div class="panel-head"><h2>This desktop cannot add a screen</h2></div>
        <p class="panel-body-p">ExtraMonitor cannot add one on ${escHtml(deskName)} yet. It can on GNOME 48, Plasma 6.8, Hyprland and Sway.</p>
        <p class="panel-body-p">You can still use this computer as an extra screen for another one.</p>
        <div class="panel-bottom">
          <button class="btn btn-secondary btn-full" data-act="fix" data-code="desktop-unsupported">Use it as an extra screen</button>
        </div>
      </aside>`;
    }
    case "browser-silent":
      return `<aside class="panel">
        <div class="panel-head"><h2>No picture on the browser</h2></div>
        <p class="panel-body-p">This browser cannot show the picture. Try Chrome or Edge on that device.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="browser-silent" data-screen="${escHtml(prob.screen || "")}">Try again</button>
        </div>
      </aside>`;
    case "engine-stopped":
      return `<aside class="panel">
        <div class="panel-head"><h2>ExtraMonitor stopped working</h2></div>
        <p class="panel-body-p">ExtraMonitor stopped working. Your windows are safe on this computer.</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="fix" data-code="engine-stopped">Start it again</button>
        </div>
      </aside>`;
    default:
      return "";
  }
}

function renderPanel(st: State): string {
  // Pairing takes precedence over screen panel
  if (st.pairing) {
    if (st.pairing.step === "offer") {
      return `<aside class="panel">
        <div class="panel-head">
          <h2>Add a screen</h2>
          <p class="panel-body-p" style="margin-top:6px">Scan this with the tablet or phone you want to use.</p>
        </div>
        <div class="qr-card" id="qr-slot">${qrCacheSvg}</div>
        <p class="panel-body-p">No app on it yet? The camera opens a page that has it.</p>
        <div class="panel-divider" style="margin-top:auto">
          <div class="ui-13-strong">A Mac, iPad or any laptop</div>
          <p class="panel-body-p" style="margin-top:4px;margin-bottom:4px">Open a browser there and type this address. Nothing to install.</p>
          <button class="browser-addr" data-act="copy-browser" data-addr="${escHtml(st.pairing.browser)}" title="Click to copy">${escHtml(copiedAddr ? "Copied" : st.pairing.browser)}</button>
        </div>
      </aside>`;
    }
    if (st.pairing.step === "compare") {
      const isBrowser = st.pairing.via === "browser";
      const heading = isBrowser ? `Let this ${st.pairing.name} join?` : `Let ${st.pairing.name} join?`;
      const lead = isBrowser
        ? "It is using a browser. Check that it shows the same number."
        : `Check that the ${kindNoun(st.pairing.kind)} shows the same number.`;
      const note = isBrowser
        ? "A browser asks every time it joins."
        : "After this it can connect without asking. You can remove it in settings.";
      return `<aside class="panel">
        <div class="panel-head">
          <h2>${escHtml(heading)}</h2>
          <p class="panel-body-p" style="margin-top:6px">${escHtml(lead)}</p>
        </div>
        <div class="pair-big-num">${escHtml(st.pairing.number)}</div>
        <p class="panel-body-p">${escHtml(note)}</p>
        <div class="panel-bottom">
          <button class="btn btn-primary btn-full" data-act="answer-pairing" data-accept="true">Let it join</button>
          <button class="btn btn-secondary btn-full" id="not-now-btn" data-act="answer-pairing" data-accept="false">Not now</button>
        </div>
      </aside>`;
    }
    if (st.pairing.step === "waiting") {
      return `<aside class="panel">
        <div class="panel-head"><h2>Connecting to ${escHtml(st.pairing.name)}</h2></div>
        <p class="panel-body-p">Waiting for it to answer…</p>
        <div class="panel-bottom">
          <button class="btn btn-secondary btn-full" data-act="cancel-pairing">Cancel</button>
        </div>
      </aside>`;
    }
  }

  // Non-"late" problem replaces screen panel
  if (st.problem && st.problem.code !== "late") {
    return renderProblemPanel(st, st.problem);
  }

  // Nearby picker list if multiple nearby screens
  if (showNearbyList && st.nearby.length > 0) {
    const rows = st.nearby.map(n => `
      <div class="set-row" style="padding:6px 0;border-bottom:1px solid var(--line)">
        <div class="set-row-left">${iconSvg(kindIcon(n.kind))}<span>${escHtml(n.name)}</span></div>
        <button class="btn btn-secondary" data-act="connect-id" data-id="${escHtml(n.id)}">Connect</button>
      </div>`).join("");
    return `<aside class="panel">
      <div class="panel-head"><h2>Nearby screens</h2></div>
      <div>${rows}</div>
      <div class="panel-bottom">
        <button class="btn btn-quiet btn-full" data-act="close-nearby">Done</button>
      </div>
    </aside>`;
  }

  const scr = st.screens.find(s => s.id === selectedId) || st.screens[0];
  if (!scr) {
    if (st.nearby.length > 0) {
      const rows = st.nearby.map(n => `
        <div class="set-row" style="padding:8px 0;border-bottom:1px solid var(--line)">
          <div class="set-row-left">
            ${iconSvg(kindIcon(n.kind))}
            <div>
              <div class="ui-13-strong">${escHtml(n.name)}</div>
              <div class="ui-12" style="color:var(--ink-3)">${escHtml(n.os ? `${n.os}, on this Wi-Fi` : "On this Wi-Fi")}</div>
            </div>
          </div>
          <button class="btn btn-primary" data-act="connect-id" data-id="${escHtml(n.id)}">Connect</button>
        </div>`).join("");
      return `<aside class="panel">
        <div class="panel-head">
          <h2>Available on this Wi-Fi</h2>
          <p class="panel-body-p" style="margin-top:6px">Pick a device to add it as an extra screen.</p>
        </div>
        <div>${rows}</div>
        <div class="panel-bottom">
          <button class="btn btn-secondary btn-full" data-act="add-screen">Add another screen</button>
        </div>
      </aside>`;
    }
    return `<aside class="panel">
      <div class="panel-head"><h2>No extra screens yet</h2></div>
      <p class="panel-body-p">Open ExtraMonitor on another device on this Wi-Fi, or press Add a screen.</p>
      <div class="panel-bottom">
        <button class="btn btn-primary btn-full" data-act="add-screen">Add a screen</button>
      </div>
    </aside>`;
  }

  // Away panel (desktop-07-away)
  if (scr.state === "away" || scr.state === "stopped") {
    const awayTime = formatTime(scr.awaySince || scr.lastSeen);
    let movedMsg = "";
    if (scr.movedWindows === 1) {
      movedMsg = `Its window moved to ${st.computer.name}. When the ${kindNoun(scr.kind)} comes back, the window goes back to the same place.`;
    } else if (scr.movedWindows && scr.movedWindows > 1) {
      movedMsg = `Its ${scr.movedWindows} windows moved to ${st.computer.name}. When the ${kindNoun(scr.kind)} comes back, they go back to the same places.`;
    }
    return `<aside class="panel">
      <div class="panel-head">
        <h2>${escHtml(scr.name)}</h2>
        <div class="sub">${scr.state === "stopped" ? "Stopped" : `Away since ${escHtml(awayTime)}`}</div>
      </div>
      ${movedMsg ? `<p class="panel-body-p">${escHtml(movedMsg)}</p>` : ""}
      <div class="panel-bottom">
        <button class="btn btn-secondary btn-full" data-act="forget" data-id="${escHtml(scr.id)}">Remove this screen</button>
      </div>
    </aside>`;
  }

  // Connected / late screen panel (desktop-01, 06, 08)
  const isCopy = scr.options.show === "copy";
  const isBrowser = scr.via === "browser";
  const isLate = scr.state === "late" || st.problem?.code === "late";
  const link = scr.link;
  const connIcon = link?.path === "cable" ? "cable" : (isLate ? "wifi-low" : "wifi");
  let connText = "Connecting…";
  if (link) {
    if (isBrowser) connText = "Wi-Fi, in a browser";
    else if (link.path === "cable") connText = "Cable";
    else connText = link.detail ? `Wi-Fi, ${link.detail}` : "Wi-Fi";
  }
  const lateHelp = link?.detail === "2.4 GHz"
    ? "The picture is arriving late. Join the 5 GHz network, or plug in a cable."
    : "The picture is arriving late. Plug in a cable for a steadier link.";

  const choices = scr.options.scaleChoices.length ? scr.options.scaleChoices : [100, 125, 150, 175, 200];
  const scaleIdx = Math.max(0, choices.indexOf(scr.options.scale));

  const stagesHtml = stagesExpanded && link ? `<div class="stages-list">
    <div><span>Compress</span><span class="ms">${link.stages.encode} ms</span></div>
    <div><span>Send</span><span class="ms">${link.stages.send} ms</span></div>
    <div><span>Unpack</span><span class="ms">${link.stages.decode} ms</span></div>
    <div><span>Show</span><span class="ms">${link.stages.show} ms</span></div>
  </div>` : "";

  return `<aside class="panel">
    <div class="panel-head">
      <h2>${escHtml(scr.name)}</h2>
      <div class="sub">${escHtml(relationLabel(scr, st.computer.displays))}</div>
    </div>

    <div class="panel-group">
      <div class="panel-label"><span>Show</span></div>
      <div class="segmented">
        <button aria-pressed="${!isCopy}" data-act="set-opt" data-id="${escHtml(scr.id)}" data-key="show" data-val="extend">More desktop</button>
        <button aria-pressed="${isCopy}" data-act="set-opt" data-id="${escHtml(scr.id)}" data-key="show" data-val="copy">A copy</button>
      </div>
    </div>

    <div class="panel-group">
      <div class="panel-label"><span>Picture</span></div>
      <div class="segmented">
        <button aria-pressed="${scr.options.picture === "text"}" data-act="set-opt" data-id="${escHtml(scr.id)}" data-key="picture" data-val="text">Sharp text</button>
        <button aria-pressed="${scr.options.picture === "motion"}" data-act="set-opt" data-id="${escHtml(scr.id)}" data-key="picture" data-val="motion">Smooth motion</button>
      </div>
    </div>

    ${!isCopy ? `<div class="panel-group">
      <div class="panel-label">
        <label for="scale-slider">Size of text and windows</label>
        <span class="mono-11" style="color:var(--ink)">${scr.options.scale}%</span>
      </div>
      <div class="slider-wrap">
        <input id="scale-slider" type="range" min="0" max="${choices.length - 1}" step="1" value="${scaleIdx}" data-id="${escHtml(scr.id)}">
      </div>
    </div>` : ""}

    <div class="panel-group" style="display:flex;flex-direction:column;gap:2px">
      ${(!isCopy && scr.kind !== "laptop") ? `<div class="switch-row" data-act="toggle-opt" data-id="${escHtml(scr.id)}" data-key="turn">
        <span>Turn with the ${kindNoun(scr.kind)}</span>
        <button class="switch-track" role="switch" aria-checked="${scr.options.turn}" aria-label="Turn with the ${kindNoun(scr.kind)}"></button>
      </div>` : ""}
      <div class="switch-row" data-act="toggle-opt" data-id="${escHtml(scr.id)}" data-key="touch">
        <span>Touch and pen</span>
        <button class="switch-track" role="switch" aria-checked="${scr.options.touch}" aria-label="Touch and pen"></button>
      </div>
      ${!isBrowser ? `<div class="switch-row" data-act="toggle-opt" data-id="${escHtml(scr.id)}" data-key="battery">
        <span>Save battery</span>
        <button class="switch-track" role="switch" aria-checked="${scr.options.battery}" aria-label="Save battery"></button>
      </div>` : ""}
    </div>

    <div class="panel-bottom">
      ${isLate ? `<div class="warn-copy">${escHtml(lateHelp)}</div>` : ""}
      <div class="panel-divider">
        <div class="conn-row">
          <div class="conn-left">${iconSvg(connIcon)}<span>${escHtml(connText)}</span></div>
          ${link ? `<button class="delay-btn${isLate ? " warn" : ""}" data-act="toggle-stages" aria-expanded="${stagesExpanded}">${link.delay} ms</button>` : ""}
        </div>
        ${stagesHtml}
      </div>
      <button class="btn btn-secondary btn-full" data-act="disconnect" data-id="${escHtml(scr.id)}">Disconnect</button>
    </div>
  </aside>`;
}

function renderDesk(st: State): string {
  const deskW = Math.max(560, window.innerWidth - 280);
  const deskH = Math.max(460, window.innerHeight - (bridge.isMock ? 70 : 40));
  const lay = computeDeskLayout(st, deskW, deskH);
  const wp = resolveWallpaper(st);
  const wpStyle = (pxX: number, pxY: number) =>
    `background-image:url('${wp}');background-size:${Math.round(lay.totalPxW + 80)}px ${Math.round(lay.totalPxH + 80)}px;background-position:${Math.round(-(pxX - (lay.offsetX + lay.minMmX * lay.scale)) - 40)}px ${Math.round(-(pxY - (lay.offsetY + lay.minMmY * lay.scale)) - 40)}px;`;

  let itemsHtml = "";
  let linesHtml = "";
  const mainDisp = st.computer.displays.find(d => d.main) || st.computer.displays[0];

  // Computer displays
  for (const d of st.computer.displays) {
    const x = Math.round(lay.offsetX + d.at.x * lay.scale);
    const y = Math.round(lay.offsetY + d.at.y * lay.scale);
    const w = Math.max(40, Math.round(d.mm.w * lay.scale));
    const h = Math.max(30, Math.round(d.mm.h * lay.scale));
    itemsHtml += `<div class="desk-item main" style="left:${x}px;top:${y}px;width:${w}px">
      <div class="screen-box" style="width:${w}px;height:${h}px;${wpStyle(x, y)}"></div>
      <div class="screen-meta">
        <div class="screen-name">${escHtml(d.name)}</div>
        <div class="screen-sub">${d.px.w} &times; ${d.px.h}</div>
      </div>
    </div>`;
  }

  // Extra screens
  for (const s of st.screens) {
    const isDragging = drag?.active && drag.id === s.id;
    const mmX = isDragging ? drag!.curMmX : s.at.x;
    const mmY = isDragging ? drag!.curMmY : s.at.y;
    const x = Math.round(lay.offsetX + mmX * lay.scale);
    const y = Math.round(lay.offsetY + mmY * lay.scale);
    const w = Math.max(36, Math.round(s.mm.w * lay.scale));
    const h = Math.max(30, Math.round(s.mm.h * lay.scale));
    const isSel = s.id === (selectedId || st.screens[0]?.id);
    const isAway = s.state === "away" || s.state === "stopped";

    if (isDragging) {
      const gx = Math.round(lay.offsetX + drag!.origMmX * lay.scale);
      const gy = Math.round(lay.offsetY + drag!.origMmY * lay.scale);
      itemsHtml += `<div class="ghost-box" style="left:${gx}px;top:${gy}px;width:${w}px;height:${h}px">${dashedRectSvg(w, h)}</div>`;
    }

    const boxInner = isAway ? dashedRectSvg(w, h) : "";
    const subHtml = isAway
      ? `<div class="screen-sub away-txt">Away since ${escHtml(formatTime(s.awaySince || s.lastSeen))}</div>`
      : `<div class="screen-sub">${s.px.w} &times; ${s.px.h}</div>`;

    itemsHtml += `<div class="desk-item extra${isSel ? " selected" : ""}${isDragging ? " dragging" : ""}"
      tabindex="0" role="button" aria-label="${escHtml(`${s.name}, ${relationLabel(s, st.computer.displays)}`)}"
      data-screen-id="${escHtml(s.id)}"
      style="left:${x}px;top:${y}px;width:${w}px">
      <div class="screen-box${isAway ? " dashed" : ""}" style="width:${w}px;height:${h}px;${isAway ? "" : wpStyle(x, y)}">${boxInner}</div>
      <div class="screen-meta">
        <div class="screen-name">${escHtml(s.name)}</div>
        ${subHtml}
      </div>
    </div>`;

    // Join line against main display when joined or late (or snapped during drag)
    if (!isAway && mainDisp) {
      const mx = Math.round(lay.offsetX + mainDisp.at.x * lay.scale);
      const my = Math.round(lay.offsetY + mainDisp.at.y * lay.scale);
      const mw = Math.round(mainDisp.mm.w * lay.scale);
      const mh = Math.round(mainDisp.mm.h * lay.scale);
      const isLate = s.state === "late" || st.problem?.code === "late";
      const cls = isLate ? "join-line late" : "join-line joined";
      const inner = isLate ? "<i></i><i></i><i></i>" : "";

      const centerDiffX = (x + w / 2) - (mx + mw / 2);
      const centerDiffY = (y + h / 2) - (my + mh / 2);
      if (Math.abs(centerDiffX) >= Math.abs(centerDiffY)) {
        // Vertical line
        const top = Math.max(y, my);
        const bot = Math.min(y + h, my + mh);
        const len = Math.max(18, bot - top);
        const lx = centerDiffX >= 0 ? Math.round((mx + mw + x) / 2 - 1.5) : Math.round((x + w + mx) / 2 - 1.5);
        linesHtml += `<div class="${cls} vert" style="left:${lx}px;top:${top}px;width:3px;height:${len}px">${inner}</div>`;
      } else {
        // Horizontal line
        const left = Math.max(x, mx);
        const right = Math.min(x + w, mx + mw);
        const len = Math.max(18, right - left);
        const ly = centerDiffY >= 0 ? Math.round((my + mh + y) / 2 - 1.5) : Math.round((y + h + my) / 2 - 1.5);
        linesHtml += `<div class="${cls} horiz" style="left:${left}px;top:${ly}px;width:${len}px;height:3px">${inner}</div>`;
      }
    }
  }

  // Placeholder dashed screen when pairing or empty with driver/portal panel
  if (st.screens.length === 0 && mainDisp && (st.pairing || st.problem)) {
    const px = Math.round(lay.offsetX + (mainDisp.at.x + mainDisp.mm.w + 15) * lay.scale);
    const py = Math.round(lay.offsetY + (mainDisp.at.y + (mainDisp.mm.h - 148) / 2) * lay.scale);
    const pw = Math.round(237 * lay.scale);
    const ph = Math.round(148 * lay.scale);
    const compNum = st.pairing?.step === "compare" ? st.pairing.number : null;
    const compName = st.pairing?.step === "compare" ? st.pairing.name : null;
    itemsHtml += `<div class="desk-item" style="left:${px}px;top:${py}px;width:${pw}px">
      <div class="screen-box dashed" style="width:${pw}px;height:${ph}px">
        ${dashedRectSvg(pw, ph)}
        ${compNum ? `<div class="dash-num">${escHtml(compNum)}</div>` : ""}
      </div>
      ${compName ? `<div class="screen-meta"><div class="screen-name" style="color:var(--ink)">${escHtml(compName)}</div><div class="screen-sub away-txt">Waiting for you</div></div>` : ""}
    </div>`;
  }

  // Bottom bar
  let footLeft = "";
  let footRight = "";
  if (drag?.active && drag.snapSide && drag.snapTargetName) {
    const phrase = drag.snapSide === "left" ? `on the left of ${drag.snapTargetName}`
      : drag.snapSide === "right" ? `on the right of ${drag.snapTargetName}`
      : drag.snapSide === "above" ? `above ${drag.snapTargetName}`
      : `below ${drag.snapTargetName}`;
    footLeft = `<div class="drag-hint">Drop it ${escHtml(phrase)}</div>`;
  } else if (!st.pairing && !(st.problem && st.problem.code !== "late")) {
    footLeft = `<button class="btn btn-secondary" data-act="add-screen">Add a screen</button>`;
    if (st.nearby.length === 1) {
      const n = st.nearby[0];
      footRight = `<div class="nearby-hint">
        <span>${escHtml(n.name)} is nearby</span>
        <button class="btn btn-quiet" data-act="connect-id" data-id="${escHtml(n.id)}">Connect</button>
      </div>`;
    } else if (st.nearby.length > 1) {
      footRight = `<div class="nearby-hint">
        <button class="btn btn-quiet" data-act="open-nearby">${st.nearby.length} screens nearby</button>
      </div>`;
    }
  }

  return `<main class="desk" id="desk-canvas" aria-label="Desk layout">
    <div class="desk-stage">${itemsHtml}${linesHtml}</div>
    <div class="desk-foot"><div>${footLeft}</div><div>${footRight}</div></div>
  </main>`;
}

function render() {
  if (!state) return;
  const st = state;

  // Keep selected screen valid
  if (st.screens.length === 1) {
    selectedId = st.screens[0].id;
  } else if (selectedId && !st.screens.some(s => s.id === selectedId)) {
    selectedId = st.screens[0]?.id ?? null;
  } else if (!selectedId && st.screens.length > 0) {
    selectedId = st.screens[0].id;
  }

  // Generate QR SVG asynchronously if pairing.offer changed
  if (st.pairing?.step === "offer" && st.pairing.qr !== qrCacheKey) {
    const key = st.pairing.qr;
    qrCacheKey = key;
    QRCode.toString(key, { type: "svg", errorCorrectionLevel: "M", margin: 4, color: { dark: "#0F1B22", light: "#FFFFFF" } })
      .then(svg => {
        if (qrCacheKey === key) {
          qrCacheSvg = svg;
          const slot = document.getElementById("qr-slot");
          if (slot) slot.innerHTML = svg;
        }
      })
      .catch(() => {});
  }

  let bodyHtml = "";
  if (showSettings) {
    bodyHtml = renderSettings(st);
  } else if (st.role === "unset") {
    bodyHtml = renderFirstLaunch();
  } else if (st.role === "extra") {
    bodyHtml = renderExtraScreen(st);
  } else {
    bodyHtml = `<div class="workspace">${renderDesk(st)}${renderPanel(st)}</div>`;
  }

  appEl.innerHTML = `<div class="shell">${renderTitlebar(st)}${renderMockBar()}${bodyHtml}</div>`;

  // Focus "Not now" when compare view opens (05-DESIGN.md)
  if (st.pairing?.step === "compare") {
    document.getElementById("not-now-btn")?.focus();
  }

  wireEvents();
}

function wireEvents() {
  // Mock picker
  document.getElementById("mock-select")?.addEventListener("change", (e) => {
    mockName = (e.target as HTMLSelectElement).value;
    showSettings = false;
    showNearbyList = false;
    bridge.selectMock?.(mockName);
  });
  document.getElementById("mock-theme")?.addEventListener("change", (e) => {
    mockTheme = (e.target as HTMLSelectElement).value as "system" | "light" | "dark";
    if (mockTheme === "system") document.documentElement.removeAttribute("data-theme");
    else document.documentElement.setAttribute("data-theme", mockTheme);
  });

  // Buttons & switches
  appEl.querySelectorAll<HTMLElement>("[data-act]").forEach(el => {
    el.addEventListener("click", async (e) => {
      e.stopPropagation();
      const act = el.dataset.act;
      if (!state) return;
      switch (act) {
        case "toggle-settings": showSettings = !showSettings; render(); break;
        case "close-settings": showSettings = false; render(); break;
        case "win-min": windowAction("minimize"); break;
        case "win-max": windowAction("toggleMaximize"); break;
        case "win-close": windowAction("close"); break;
        case "set-role":
          await bridge.send({ do: "setRole", role: el.dataset.role as "main" | "extra" });
          break;
        case "add-screen":
          showNearbyList = false;
          await bridge.send({ do: "addScreen" });
          break;
        case "cancel-pairing":
          await bridge.send({ do: "cancelPairing" });
          break;
        case "answer-pairing":
          await bridge.send({ do: "answerPairing", accept: el.dataset.accept === "true" });
          break;
        case "connect-id":
          showNearbyList = false;
          await bridge.send({ do: "connect", id: el.dataset.id! });
          break;
        case "disconnect":
          await bridge.send({ do: "disconnect", id: el.dataset.id! });
          break;
        case "forget":
          await bridge.send({ do: "forget", id: el.dataset.id! });
          break;
        case "set-opt": {
          const id = el.dataset.id!;
          const key = el.dataset.key!;
          const val = el.dataset.val!;
          await bridge.send({ do: "setOptions", id, options: { [key]: val } });
          break;
        }
        case "toggle-opt": {
          const id = el.dataset.id!;
          const key = el.dataset.key as "turn" | "touch" | "battery";
          const scr = state.screens.find(s => s.id === id);
          if (scr) await bridge.send({ do: "setOptions", id, options: { [key]: !scr.options[key] } });
          break;
        }
        case "toggle-setting": {
          const key = el.dataset.key as "openAtSignIn" | "moveWindowsBack" | "allowOpenDisplay";
          await bridge.send({ do: "setSettings", settings: { [key]: !state.settings[key] } });
          break;
        }
        case "fix":
          await bridge.send({ do: "fix", code: el.dataset.code as Problem["code"], screen: el.dataset.screen || undefined });
          break;
        case "dismiss":
          await bridge.send({ do: "dismiss", code: el.dataset.code as Problem["code"] });
          break;
        case "copy-instead":
          await bridge.send({ do: "dismiss", code: "driver-refused" });
          if (state.screens[0]) await bridge.send({ do: "setOptions", id: state.screens[0].id, options: { show: "copy" } });
          break;
        case "remove-driver":
          await bridge.send({ do: "removeDriver" });
          break;
        case "pause-toggle":
          pausedAll = !pausedAll;
          await bridge.send({ do: "pause", on: pausedAll });
          render();
          break;
        case "quit-app":
          await bridge.send({ do: "quit" });
          break;
        case "bug-report": {
          const rep = await bridge.send({ do: "bugReport" });
          if (rep.ok && rep.value) {
            try { await navigator.clipboard.writeText(rep.value); } catch {}
          }
          copiedBug = true;
          render();
          setTimeout(() => { copiedBug = false; render(); }, 2000);
          break;
        }
        case "copy-cmd":
          try { await navigator.clipboard.writeText(el.dataset.cmd || ""); } catch {}
          el.textContent = "Copied";
          setTimeout(() => { el.textContent = "Copy the command"; }, 2000);
          break;
        case "copy-browser":
          try { await navigator.clipboard.writeText(el.dataset.addr || ""); } catch {}
          copiedAddr = true;
          render();
          setTimeout(() => { copiedAddr = false; render(); }, 1800);
          break;
        case "toggle-stages":
          stagesExpanded = !stagesExpanded;
          render();
          break;
        case "open-nearby": showNearbyList = true; render(); break;
        case "close-nearby": showNearbyList = false; render(); break;
        case "toggle-addr": showAddressInput = !showAddressInput; render(); break;
      }
    });
  });

  // Scale slider
  const slider = document.getElementById("scale-slider") as HTMLInputElement | null;
  slider?.addEventListener("input", async () => {
    if (!state) return;
    const id = slider.dataset.id!;
    const scr = state.screens.find(s => s.id === id);
    if (!scr) return;
    const choices = scr.options.scaleChoices.length ? scr.options.scaleChoices : [100, 125, 150, 175, 200];
    const scale = choices[Number(slider.value)] ?? 150;
    await bridge.send({ do: "setOptions", id, options: { scale } });
  });

  // Rename computer
  const nameInput = document.getElementById("pc-name-input") as HTMLInputElement | null;
  nameInput?.addEventListener("change", async () => {
    const val = nameInput.value.trim();
    if (val) await bridge.send({ do: "rename", name: val });
  });

  // Connect by address form (Extra screen role)
  document.getElementById("addr-form")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    const val = (document.getElementById("addr-input") as HTMLInputElement).value.trim();
    if (val) {
      await bridge.send({ do: "connectAddress", address: val });
      showAddressInput = false;
      render();
    }
  });

  // Screen selection, pointer drag, and keyboard drag
  appEl.querySelectorAll<HTMLElement>(".desk-item.extra").forEach(el => {
    const id = el.dataset.screenId!;
    el.addEventListener("pointerdown", (e) => {
      if (!state || e.button !== 0) return;
      const scr = state.screens.find(s => s.id === id);
      if (!scr) return;
      selectedId = id;
      const desk = document.getElementById("desk-canvas")!;
      const lay = computeDeskLayout(state, desk.clientWidth, desk.clientHeight);
      drag = {
        id,
        startClientX: e.clientX,
        startClientY: e.clientY,
        origMmX: scr.at.x,
        origMmY: scr.at.y,
        curMmX: scr.at.x,
        curMmY: scr.at.y,
        active: false,
        snapSide: null,
        snapTargetName: null,
        scale: lay.scale,
        offsetX: lay.offsetX,
        offsetY: lay.offsetY,
      };
      el.setPointerCapture(e.pointerId);
    });

    el.addEventListener("pointermove", (e) => {
      if (!drag || drag.id !== id || !state) return;
      const dxPx = e.clientX - drag.startClientX;
      const dyPx = e.clientY - drag.startClientY;
      if (!drag.active && Math.hypot(dxPx, dyPx) < 4) return;
      drag.active = true;
      const scr = state.screens.find(s => s.id === id);
      if (!scr) return;
      let nextX = drag.origMmX + dxPx / drag.scale;
      let nextY = drag.origMmY + dyPx / drag.scale;

      // Snap within 24 px of main display edge
      const main = state.computer.displays.find(d => d.main) || state.computer.displays[0];
      drag.snapSide = null;
      drag.snapTargetName = null;
      if (main) {
        const snapMm = 24 / drag.scale;
        const cands: Array<{ side: "left" | "right" | "above" | "below"; x: number; y: number; dist: number }> = [
          { side: "right", x: main.at.x + main.mm.w + 12, y: Math.max(main.at.y + 10 - scr.mm.h, Math.min(main.at.y + main.mm.h - 10, nextY)), dist: Math.abs(nextX - (main.at.x + main.mm.w)) },
          { side: "left", x: main.at.x - scr.mm.w - 12, y: Math.max(main.at.y + 10 - scr.mm.h, Math.min(main.at.y + main.mm.h - 10, nextY)), dist: Math.abs((nextX + scr.mm.w) - main.at.x) },
          { side: "below", x: Math.max(main.at.x + 10 - scr.mm.w, Math.min(main.at.x + main.mm.w - 10, nextX)), y: main.at.y + main.mm.h + 12, dist: Math.abs(nextY - (main.at.y + main.mm.h)) },
          { side: "above", x: Math.max(main.at.x + 10 - scr.mm.w, Math.min(main.at.x + main.mm.w - 10, nextX)), y: main.at.y - scr.mm.h - 12, dist: Math.abs((nextY + scr.mm.h) - main.at.y) },
        ];
        cands.sort((a, b) => a.dist - b.dist);
        if (cands[0].dist <= snapMm) {
          nextX = cands[0].x;
          nextY = cands[0].y;
          drag.snapSide = cands[0].side;
          drag.snapTargetName = main.name;
        }
      }
      drag.curMmX = nextX;
      drag.curMmY = nextY;
      render();
    });

    el.addEventListener("pointerup", async () => {
      if (!drag || drag.id !== id) return;
      const d = drag;
      drag = null;
      if (d.active && d.snapSide) {
        await bridge.send({ do: "place", id: d.id, at: { x: Math.round(d.curMmX), y: Math.round(d.curMmY) } });
      } else {
        render();
      }
    });

    el.addEventListener("keydown", async (e) => {
      if (!state) return;
      const scr = state.screens.find(s => s.id === id);
      if (!scr) return;
      const step = e.shiftKey ? 1 : 8;
      if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) {
        e.preventDefault();
        const desk = document.getElementById("desk-canvas")!;
        const lay = computeDeskLayout(state, desk.clientWidth, desk.clientHeight);
        if (!drag || drag.id !== id) {
          drag = {
            id, startClientX: 0, startClientY: 0,
            origMmX: scr.at.x, origMmY: scr.at.y,
            curMmX: scr.at.x, curMmY: scr.at.y,
            active: true, snapSide: "right", snapTargetName: state.computer.displays[0]?.name || "main",
            scale: lay.scale, offsetX: lay.offsetX, offsetY: lay.offsetY,
          };
        }
        const mmStep = step / lay.scale;
        if (e.key === "ArrowLeft") drag.curMmX -= mmStep;
        if (e.key === "ArrowRight") drag.curMmX += mmStep;
        if (e.key === "ArrowUp") drag.curMmY -= mmStep;
        if (e.key === "ArrowDown") drag.curMmY += mmStep;
        const main = state.computer.displays[0];
        if (main) {
          const dy = Math.round(drag.curMmY - main.at.y);
          const side = drag.curMmX < main.at.x ? "Left of" : "Right of";
          announce(`${side} ${main.name}, ${Math.abs(dy)} millimetres ${dy >= 0 ? "lower" : "higher"}`);
        }
        render();
      } else if (e.key === "Enter" && drag?.id === id) {
        e.preventDefault();
        const d = drag;
        drag = null;
        await bridge.send({ do: "place", id: d.id, at: { x: Math.round(d.curMmX), y: Math.round(d.curMmY) } });
      } else if (e.key === "Escape" && drag?.id === id) {
        e.preventDefault();
        drag = null;
        render();
      }
    });
  });
}

async function windowAction(kind: "minimize" | "toggleMaximize" | "close") {
  if (bridge.isMock) return;
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    if (kind === "minimize") await win.minimize();
    else if (kind === "toggleMaximize") await win.toggleMaximize();
    else await win.close();
  } catch {}
}

window.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") {
    if (showSettings) {
      showSettings = false;
      render();
    } else if (state?.pairing) {
      await bridge.send({ do: "cancelPairing" });
    }
  }
});
window.addEventListener("resize", () => render(), { passive: true });

(async () => {
  bridge = await createBridge((line) => { mockLogText = line; });
  bridge.subscribe((st) => {
    state = st;
    render();
  });
})();
