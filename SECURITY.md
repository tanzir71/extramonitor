# Security Policy (`SECURITY.md`)

ExtraMonitor sends your desktop pixels and accepts pointer, touch, pen, and keyboard input back. Security is built into the transport rather than added on top.

## Threat Model

- **Local network eavesdropping or injection:** All ExtraMonitor app-to-app links run inside **mutual TLS 1.3** (`link/`, `extramonitor-link` on `rustls` + `ring`, and Conscrypt on Android 8–9). TLS 1.2 and earlier, session resumption, and 0-RTT are disabled.
- **Identity & pinning:** Each device generates a 20-year ECDSA P-256 identity keypair stored with Windows DPAPI (`CryptProtectData`), Linux `0600` under `$XDG_DATA_HOME/extramonitor`, or Android `AndroidKeyStore`. Peers authenticate strictly by pinning each other's raw SHA-256 certificate print (never system CA stores).
- **Pairing:**
  - **QR code:** Carries the PC's cert print and a single-use 16-byte random token (5-minute expiry, constant-time verified).
  - **4-digit pairing number:** Derived from `SHA-256("ExtraMonitor-pair-v1" || sorted_prints || sorted_nonces)` using commit-reveal nonces so a MITM cannot match the number on both screens. Three failed attempts lock pairing for 10 minutes.
- **UDP pointer channel:** Encrypted and authenticated with **ChaCha20-Poly1305** using a per-session key exported from the TLS 1.3 handshake (`RFC 5705`) with a monotonic counter rejecting replayed or tampered datagrams.
- **Browser screen (`web/`, ports `9013/tcp` and `9014/udp`):**
  - Media and input run over DTLS-SRTP / SCTP WebRTC (`str0m`).
  - Port `9013` is opened only while **"Add a screen"** is showing or a browser is joined, and closed immediately afterwards.
  - Strict `Host` allowlist (PC's LAN IPs and `<name>.local` only — blocks DNS rebinding), `Origin` verification on `POST`, `0x16` TLS immediate close, strict CSP (`default-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'`), `Referrer-Policy: no-referrer`, `Cache-Control: no-store`.
  - One pending approval prompt at a time; 3 refusals in 10 minutes block new asks for 10 minutes.
- **Plain OpenDisplay compatibility:** Off by default (`settings.allowOpenDisplay = false`) and explicitly labeled unencrypted when turned on.
- **Elevated helper (`--elevated`):** Accepts only four fixed tasks (`install-driver`, `remove-driver`, `firewall`, `usb-metric`) with zero arbitrary arguments and never imports certificates into Trusted Root.
- **Privacy:** Zero accounts, zero telemetry, zero outbound network requests. Bug reports stay on your clipboard only, with IPv4 addresses masked to `a.b.x.x` and screen names replaced with `"screen 1"`.

## Reporting a Vulnerability

Please report security vulnerabilities privately via GitHub Security Advisories on [`tanzir71/extramonitor`](https://github.com/tanzir71/extramonitor/security/advisories/new) rather than opening a public issue.
