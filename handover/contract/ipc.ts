/**
 * The contract between the ExtraMonitor window and the engine (extramonitord).
 *
 * Transport: newline-delimited JSON, UTF-8.
 *   Windows  \\.\pipe\extramonitor-<session id>      (ACL: current user only)
 *   Linux    $XDG_RUNTIME_DIR/extramonitor.sock      (mode 0600)
 *
 * The window sends Request lines and gets one Reply per request.
 * The engine pushes a full State line on connect and after every change,
 * at most 10 per second. The window never patches state itself: it draws what
 * it was sent. Link readings (Screen.link) may be pushed up to 2 per second.
 */

export type Id = string;            // UUID, the device's stable id (hello.id)
export type Millis = number;
export type Rect = { x: number; y: number; w: number; h: number };

export interface State {
  type: "state";
  contract: 1;
  version: string;                  // "1.0.0"
  role: "unset" | "main" | "extra";
  computer: Computer;
  screens: Screen[];                // paired, in the order they were added
  nearby: Nearby[];                 // seen on the network, not paired
  pairing: Pairing | null;
  setup: Setup;
  problem: Problem | null;          // the one to show in the panel, most serious first
  encoder: { name: string; codec: "H.264" | "HEVC"; hardware: boolean } | null;
  settings: Settings;
}

export interface Computer {
  name: string;
  os: "windows" | "linux";
  desktop?: "gnome" | "kde" | "hyprland" | "sway" | "x11" | "other";
  addresses: string[];              // LAN addresses, best first
  displays: Display[];              // the computer's own displays
}

export interface Display {
  id: string;
  name: string;
  px: { w: number; h: number };     // current mode
  mm: { w: number; h: number };     // from EDID; 0 when unknown, then assume 96 dpi
  at: { x: number; y: number };     // mm, the desk coordinate space
  wallpaper?: string;               // data: URL, at most 640 px wide
  main: boolean;
}

export interface Screen {
  id: Id;
  name: string;
  kind: "tablet" | "phone" | "laptop";
  via: "app" | "browser";           // browser: never remembered, gone from screens when it leaves
  px: { w: number; h: number };     // in its current orientation
  mm: { w: number; h: number };     // a browser cannot know it, see the table in 11-BROWSER.md
  at: { x: number; y: number };     // mm, remembered while it is away
  state: "joined" | "connecting" | "late" | "away" | "stopped";
  awaySince?: Millis;
  lastSeen: Millis;
  movedWindows?: number;            // how many windows went home with it
  link: Link | null;                // null unless joined, connecting or late
  options: ScreenOptions;
}

export interface Link {
  path: "wifi" | "cable" | "network";
  detail: string;                   // "5 GHz", "2.4 GHz", "" when unknown
  delay: number;                    // ms, capture to glass, median of the last 5 s
  late: number;                     // ms, 95th percentile of the last 5 s
  fps: number;
  stages: { encode: number; send: number; decode: number; show: number };
}

export interface ScreenOptions {
  show: "extend" | "copy";
  picture: "text" | "motion";
  scale: number;                    // percent, one of scaleChoices
  scaleChoices: number[];
  turn: boolean;
  touch: boolean;
  battery: boolean;
}

export interface Nearby {
  id: Id; name: string; kind: Screen["kind"]; os?: string;
  secure: boolean;                  // false: an OpenDisplay app, only listed when allowed
}

export type Pairing =
  | { step: "offer"; qr: string; address: string; browser: string; expires: Millis } // screen 03. browser: "192.168.0.14:9013"
  | { step: "compare"; id: Id; name: string; kind: Screen["kind"]; via: Screen["via"]; number: string } // "38 14", screens 04 and 15
  | { step: "waiting"; name: string };

export interface Setup {
  driver: "ok" | "missing" | "refused" | "not-needed";
  driverVersion?: string;
  firewall: "ok" | "blocked" | "unknown";
  canExtend: boolean;
  needsSignOut: boolean;            // Plasma 6.7 and older
}

export type ProblemCode =
  | "driver-missing" | "driver-refused" | "screen-off" | "firewall"
  | "late" | "encoder-slow" | "sign-out" | "desktop-unsupported"
  | "portal-ask" | "browser-silent" | "engine-stopped";

export interface Problem {
  code: ProblemCode;
  screen?: Id;
  data?: Record<string, string>;    // values for the copy, e.g. { command: "sudo dnf …" }
}

export interface Settings {
  openAtSignIn: boolean;
  moveWindowsBack: boolean;
  allowOpenDisplay: boolean;        // plain, unencrypted peers. Default false.
}

export type Request = { n: number } & (
  | { do: "setRole"; role: "main" | "extra" }
  | { do: "addScreen" }                                  // starts Pairing "offer"
  | { do: "cancelPairing" }
  | { do: "connect"; id: Id }                            // paired or nearby
  | { do: "disconnect"; id: Id }
  | { do: "answerPairing"; accept: boolean }
  | { do: "connectAddress"; address: string }
  | { do: "place"; id: Id; at: { x: number; y: number } } // on release, never during a drag
  | { do: "setOptions"; id: Id; options: Partial<ScreenOptions> }
  | { do: "forget"; id: Id }
  | { do: "setSettings"; settings: Partial<Settings> }
  | { do: "rename"; name: string }
  | { do: "fix"; code: ProblemCode; screen?: Id }
  | { do: "dismiss"; code: ProblemCode }
  | { do: "removeDriver" }
  | { do: "pause"; on: boolean }
  | { do: "bugReport" }                                  // Reply.value = text for the clipboard
  | { do: "quit" }
);

export type Reply = { type: "reply"; n: number; ok: true; value?: string } | { type: "reply"; n: number; ok: false; error: string };
