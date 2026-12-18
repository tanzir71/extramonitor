# 03 Pairing and encryption

Goal: nobody on the same Wi-Fi can watch a screen, send touches, or add themselves, and the user does almost nothing.

## Keys

- Each install makes one ECDSA P-256 key and a self-signed certificate, valid 20 years, on first start.
  - Android: key in `AndroidKeyStore`. Windows: file in `%LOCALAPPDATA%\ExtraMonitor`, protected with DPAPI. Linux: `~/.local/share/extramonitor/key.pem`, mode 0600.
- A device's **print** is the SHA-256 of its certificate (DER).
- Paired devices are stored as `{id, name, kind, print, addresses, lastSeen, place, options}`. Removing one deletes its print. That is the whole trust model.

## Sessions

TLS 1.3 only, both sides present a certificate, both check the other's print against the store. Rust: `rustls` with `ring`, custom verifiers that check the handshake signature **and** the print, nothing else (no dates, no names). Android 10+: the platform's TLS. Android 8 and 9 have no TLS 1.3, so bundle Conscrypt (`org.conscrypt:conscrypt-android`, Apache-2.0) and use it there. No resumption, no 0-RTT.

An unknown print is refused before any byte of the OpenDisplay protocol is read.

## Pairing

All pairing runs on TCP 9012 on the computer, in TLS 1.3 where prints are **recorded, not yet trusted**. Messages are framed like the OpenDisplay protocol: 4-byte big-endian length, then JSON. `||` joins bytes.

### By code (screens 03, 08)

The computer shows a QR code:

```
https://tanzir71.github.io/extramonitor/join/#v1~<f>~<s>~<p>~<a>~<n>

f  the computer's print, base64url, 43 characters
s  16 random bytes, base64url, 22 characters
p  9012
a  its addresses, best first, at most three, joined with commas
n  its name, percent-encoded, at most 32 bytes before encoding
```

That is about 145 characters, which fits a version 8 code (49 squares) at level M. Keep it that short, so old tablet cameras can read it. Nothing in it needs `~`.

1. The app's scanner reads the part after `#` directly. A phone camera opens the page instead, which offers "Open ExtraMonitor" (`extramonitor://join#…`), the APK, and "Use the browser instead". The part after `#` never reaches GitHub, browsers do not send it.
2. The tablet dials each address, checks the computer's print equals `f`, and sends `{"type":"pairCode","s":…,"id":…,"name":…,"kind":…}`.
3. The computer compares `s` in constant time. Right: it stores the tablet and answers `{"type":"pairDone","ok":true,"id":…,"name":…}`. The tablet stores the computer. No question is asked, showing the code was the consent.
4. A code works once and for 5 minutes. The window draws a fresh one when it expires.

### By number (screens 04, 09)

For devices that see each other on the network. Either side can start: the computer with Connect, the tablet with Ask to join. The computer always commits first. The tablet dials 9012 in both cases; when the computer starts, it sets `ask=<its id>` in its discovery record for 30 seconds, and the tablet shows the number only after its user opens the app.

```
computer -> tablet  {"type":"pairStart","id","name","kind","commit": b64(SHA256("extramonitor-commit-v1" || Na || Pc || Pt))}
tablet -> computer  {"type":"pairNonce","id","name","kind","n": b64(Nt)}
computer -> tablet  {"type":"pairReveal","n": b64(Na)}
```

`Na` and `Nt` are 32 random bytes, `Pc` and `Pt` the prints each side **sees on the TLS connection**. The tablet checks the commitment. Both then show:

```
number = first 4 bytes, big-endian, of SHA256("extramonitor-number-v1" || Na || Nt || Pc || Pt)  mod 10000
shown as two pairs: "38 14", "04 07"
```

The user compares and presses **Let it join** on the computer. The computer sends `pairDone`. "They do not match" or 60 seconds of nothing ends it, and nothing is stored.

The commitment matters. Without it, someone in the middle could try keys until the two numbers agree, since there are only 10,000. With it they get one guess. So also: one pairing at a time, and after three failures in ten minutes ignore that print and address for ten minutes.

## The pointer relay

Pointer positions go by UDP so a large picture cannot hold them up. At the start of a session the tablet makes a 32-byte key and sends it inside TLS in `hello.xm.pk`. The relay seals each datagram with ChaCha20-Poly1305: nonce = 4 zero bytes and an 8-byte counter, the counter sent in clear in front. The tablet drops anything that does not open or is older than the newest counter. If no datagram arrives within a second of the session starting, positions go inside TLS instead.

## Browsers

A browser is trusted less than the app, on purpose.

- The page comes over plain HTTP, because a PC on a home network cannot have a certificate browsers accept. The picture and the touches go over WebRTC, which always encrypts. So somebody who only **listens** on the network sees nothing, but somebody who can **change** traffic on it could change the page itself. Say this in `SECURITY.md`. Do not call browser screens "end to end encrypted".
- A browser is never remembered. It asks, and somebody presses **Let it join** on the computer, every time. The same open page may come back alone within 10 minutes of a lost link, known by its WebRTC certificate print.
- The number tells two browsers apart when both ask at once. It is not the proof the app's number is, so never reuse the app's pairing code for it.
- The port is closed unless "Add a screen" is showing or a browser is joined. One question at a time. Three refusals in ten minutes and that address waits ten minutes.
- Answer only if the `Host` header is one of this computer's own addresses, or `<name>.local`, with port 9013. Refuse a POST whose `Origin` is not the same. This stops a website elsewhere from reaching the port through the user's browser.
- Send `Content-Security-Policy: default-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'`, `Referrer-Policy: no-referrer` and `Cache-Control: no-store`.
- The pairing secret `s` never goes to this page.

## Plain mode

"Let OpenDisplay apps connect" in settings, off by default. Under it: "They have no encryption. Anyone on this network could watch." Screens that joined this way show "not encrypted" after the connection name in the panel, always.

## Local safety

- The engine's pipe or socket accepts only the current user.
- Elevated helpers take a task name from a fixed list, never a path or a command.
- Log files and bug reports contain no key, code, number, or window title.

## Write `SECURITY.md` from this

Say what is protected, what is not (someone with the computer unlocked, protected films, plain mode, a browser on a network you do not trust), and how to report a problem (GitHub private advisory).
