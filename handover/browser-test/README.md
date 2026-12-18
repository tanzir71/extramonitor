# Browser test

Shows that a plain HTTP page on a network address can receive live H.264 over WebRTC and send input back. Two browsers on one PC: `send.html` draws a page with a clock in its top edge, `recv.html` shows it and reads the clock. `run.js` prints what the browser offers on such a page, the codec, and the delay with and without `jitterBufferTarget = 0`.

```
npm i playwright
node srv.js        (in one window)
node run.js 192.168.0.14
```

The numbers compare settings. They are not the product's delay. Delete this folder once milestone 7 has its own tests.
