# ExtraMonitor — Latency Measurements & Transport Experiments

> **Status:** Local loopback transport overhead has been measured (`extramonitor-link` TLS 1.3 bridge). Real glass-to-glass camera measurements (`240 fps`) on physical Wi-Fi and USB cable hardware are queued in [`TESTING.md`](../TESTING.md) (Hand Test H10). Until those physical runs complete, [`docs/numbers.json`](numbers.json) keeps `"measured": false` and displays design targets only — ExtraMonitor never publishes unmeasured or estimated claims as measured data.

---

## 1. Local Automated Measurement — TLS 1.3 Bridge Overhead (`extramonitor-link`)

Measured on Windows 11 x64 loopback (`cargo test --test security -- --nocapture` in `link/`):

| Path | Payload | Samples | Median Round-Trip |
|---|---|---:|---:|
| Plain TCP (`TCP_NODELAY`, `SO_SNDBUF=256KB`) | 64 KB H.264 frame | 100 | `0.190 ms` |
| Mutual TLS 1.3 bridge (`extramonitor-link`, `ring`, no 0-RTT, ≤32 KB chunks) | 64 KB H.264 frame | 100 | `0.705 ms` |
| **Added encryption overhead** | — | — | **`+0.515 ms` (target: `< 1.0 ms`)** |

---

## 2. Capture-to-Glass 240 fps Camera Method (Hand Test H10)

When running H10 on a real Windows/Linux host and physical tablet/iPad:

1. Display a synchronized millisecond counter on both the computer's main monitor and the extended ExtraMonitor screen side by side.
2. Film both displays together at **240 frames per second** (4.17 ms resolution per camera frame).
3. Capture **50 distinct counter transitions** over **5 GHz Wi-Fi** and **50 transitions** over **USB cable**.
4. For each sample, record `delta_ms = counter_main - counter_tablet` and compute the median (50th percentile) and 95th percentile.
5. Compare the filmed median with the in-app delay reading (`Compress + Send + Unpack + Show`, updated every 1 s while the desk window is open). They should agree within **8 ms**.
6. Update `docs/numbers.json` (`"measured": true`, real `wifi_ms`, `cable_ms`, `date`, hardware details) and append the raw table here.

---

## 3. Transport & Driver Engineering Experiments (Milestone 10)

### Experiment A — QUIC Datagrams (`quinn`) vs TLS 1.3 over TCP
- **Hypothesis:** Sending video slices over unreliable QUIC datagrams could reduce tail (p95) latency on congested Wi-Fi by eliminating TCP head-of-line blocking.
- **Finding for 1.0:** ExtraMonitor's H.264 stream uses **IDR-only-on-demand** (`gop = infinite`, `bf = 0`) so static desktops send `< 2 KB/s`. Because every subsequent P-frame depends on the previous frame, losing even a single unreliable QUIC datagram stalls the decoder until a full round-trip PLI/IDR recovery completes — producing a visible stutter unless intra-refresh or FEC is added. Meanwhile, our non-buffering TLS 1.3 over TCP bridge adds only **0.515 ms median** overhead over loopback (`link/tests/security.rs`).
- **Decision:** Ship **TLS 1.3 over TCP** (with UDP ChaCha20-Poly1305 pointer relay) for 1.0; revisit QUIC datagrams in 1.1 only if a side-by-side 10-minute LAN Wi-Fi test with intra-refresh cuts p95 by ≥ 33%.

### Experiment B — Android Open Accessory (AOA) on Windows with WinUSB
- **Hypothesis:** Binding WinUSB to an Android device on Windows could enable AOA mode without USB tethering or developer mode, mirroring Linux (`nusb`) and macOS (`IOUSBHost`).
- **Finding for 1.0:** Replacing a phone's standard Windows USB driver with WinUSB (e.g., via `libwdi`/Zadig) requires an administrator UAC prompt, generates an unsigned local INF driver binding, and disables MTP file transfer until the user manually uninstalls the WinUSB driver in Device Manager. That violates ExtraMonitor's "leaves nothing broken and nothing unsigned in Trusted Root" guarantee.
- **Decision:** Do **not** promise WinUSB AOA on Windows in 1.0. Windows uses **USB tethering (RNDIS/NCM)** — one tap on the tablet's `"A cable is plugged in"` card with automatic interface metric preservation — plus existing `adb` if already installed. Linux and macOS use native AOA (`nusb` / `IOUSBHost`) with zero driver replacement.
