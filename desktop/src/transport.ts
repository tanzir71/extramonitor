import type { Reply, Request, State } from "./ipc";

declare const __MOCK_MODE__: boolean;

export type StateListener = (state: State) => void;

export type RequestPayload = Request extends infer R ? (R extends unknown ? Omit<R, "n"> : never) : never;

export interface EngineBridge {
  isMock: boolean;
  subscribe(cb: StateListener): void;
  send(req: RequestPayload): Promise<Reply>;
  mockNames?: string[];
  selectMock?: (name: string) => void;
  lastMockRequest?: string;
}

export async function createBridge(onMockLog?: (line: string) => void): Promise<EngineBridge> {
  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  if (__MOCK_MODE__ || !isTauri) {
    const rawExamples: Record<string, State> = (await import("./state-examples.json")).default as unknown as Record<string, State>;
    // Add synthetic examples for screens 09, 10, 12, 13-dark, and remaining panels
    const base = structuredClone(rawExamples["01-desk"]);
    const examples: Record<string, State> = { ...rawExamples };
    examples["10-extra-screen"] = {
      ...structuredClone(base),
      role: "extra",
      screens: [],
      nearby: [
        { id: "host-1", name: "Studio PC", kind: "laptop", os: "Windows 11", secure: true },
        { id: "host-2", name: "Mira’s desktop", kind: "laptop", os: "Fedora", secure: true },
      ],
    };
    examples["12-linux-portal"] = {
      ...structuredClone(base),
      computer: { ...structuredClone(base.computer), name: "fedora-desk", os: "linux", desktop: "gnome", displays: [{ ...structuredClone(base.computer.displays[0]), name: "fedora-desk", px: { w: 1920, h: 1080 } }] },
      screens: [],
      nearby: [],
      problem: { code: "portal-ask" },
    };
    examples["panel-driver-refused"] = {
      ...structuredClone(rawExamples["11-windows-driver"]),
      setup: { ...rawExamples["11-windows-driver"].setup, driver: "refused" },
      problem: { code: "driver-refused" },
    };
    examples["panel-desktop-unsupported"] = {
      ...structuredClone(examples["12-linux-portal"]),
      computer: { ...structuredClone(examples["12-linux-portal"].computer), desktop: "other" },
      problem: { code: "desktop-unsupported", data: { desktop: "COSMIC" } },
    };
    examples["panel-plasma-6-7"] = {
      ...structuredClone(examples["12-linux-portal"]),
      computer: { ...structuredClone(examples["12-linux-portal"].computer), desktop: "kde" },
      problem: { code: "sign-out" },
    };
    examples["panel-browser-silent"] = {
      ...structuredClone(base),
      problem: { code: "browser-silent", screen: base.screens[0].id },
    };
    examples["panel-engine-stopped"] = {
      ...structuredClone(base),
      problem: { code: "engine-stopped" },
    };

    let current: State = structuredClone(examples["01-desk"]);
    const listeners = new Set<StateListener>();
    let seq = 1;
    const emit = () => listeners.forEach(fn => fn(structuredClone(current)));

    const bridge: EngineBridge = {
      isMock: true,
      mockNames: Object.keys(examples),
      subscribe(cb) {
        listeners.add(cb);
        cb(structuredClone(current));
      },
      selectMock(name: string) {
        if (examples[name]) {
          current = structuredClone(examples[name]);
          emit();
        }
      },
      async send(action) {
        const req = { n: seq++, ...action } as Request;
        const line = JSON.stringify(req);
        bridge.lastMockRequest = line;
        onMockLog?.(line);
        // Apply simple mock transitions so interactive testing feels alive
        switch (req.do) {
          case "setRole": current.role = req.role; break;
          case "addScreen":
            current.pairing = {
              step: "offer",
              qr: "https://tanzir71.github.io/extramonitor/join/#v1~YKP8gM2NCHvIFo9lcCadxQCGOzN0JKB6pxuaEE3CXH8~c6Qm1aQT_yLdrHixBwnZkQ~9012~192.168.0.14~Studio%20PC",
              address: "192.168.0.14",
              browser: "192.168.0.14:9013",
              expires: Date.now() + 300_000,
            };
            break;
          case "cancelPairing":
          case "answerPairing":
            current.pairing = null;
            break;
          case "place": {
            const s = current.screens.find(x => x.id === req.id);
            if (s) s.at = req.at;
            break;
          }
          case "setOptions": {
            const s = current.screens.find(x => x.id === req.id);
            if (s) Object.assign(s.options, req.options);
            break;
          }
          case "disconnect": {
            const s = current.screens.find(x => x.id === req.id);
            if (s) { s.state = "away"; s.awaySince = Date.now(); s.link = null; }
            break;
          }
          case "forget":
            current.screens = current.screens.filter(x => x.id !== req.id);
            break;
          case "setSettings":
            Object.assign(current.settings, req.settings);
            break;
          case "rename":
            current.computer.name = req.name;
            break;
          case "fix":
          case "dismiss":
            if (req.code === "desktop-unsupported") current.role = "extra";
            current.problem = null;
            break;
          case "removeDriver":
            current.setup.driver = "missing";
            break;
          case "bugReport":
            return { type: "reply", n: req.n, ok: true, value: `ExtraMonitor ${current.version}\nOS: ${current.computer.os}\nMock bug report.` };
          default: break;
        }
        emit();
        return { type: "reply", n: req.n, ok: true };
      },
    };
    return bridge;
  }

  // Real Tauri 2 bridge
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const listeners = new Set<StateListener>();
  let latest: State | null = null;
  let seq = 1;

  await listen<State>("engine-state", (ev) => {
    latest = ev.payload;
    listeners.forEach(fn => fn(ev.payload));
  });
  try {
    latest = await invoke<State>("get_state");
  } catch {
    // Engine will push once connected
  }

  return {
    isMock: false,
    subscribe(cb) {
      listeners.add(cb);
      if (latest) cb(latest);
    },
    async send(action) {
      const req = { n: seq++, ...action } as Request;
      return invoke<Reply>("send_request", { request: req });
    },
  };
}
