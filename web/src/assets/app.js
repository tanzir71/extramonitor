(function(){
"use strict";

var stage = document.getElementById("stage");
var vid = document.getElementById("vid");
var ptr = document.getElementById("ptr");
var topbar = document.getElementById("topbar");
var barName = document.getElementById("bar-name");
var btnFull = document.getElementById("btn-full");
var btnLeave = document.getElementById("btn-leave");
var btnCancel = document.getElementById("btn-cancel");
var btnLostLeave = document.getElementById("btn-lost-leave");
var selScale = document.getElementById("sel-scale");
var cardWrap = document.getElementById("card-wrap");
var cardAsk = document.getElementById("card-ask");
var cardLost = document.getElementById("card-lost");
var cardOld = document.getElementById("card-old");
var askTitle = document.getElementById("ask-title");
var askSub = document.getElementById("ask-sub");
var pairNum = document.getElementById("pair-num");
var lostSub = document.getElementById("lost-sub");

var pc = null;
var ctrlDc = null;
var ptrDc = null;
var ticket = null;
var computerName = "your computer";
var certPrint = null;
var cancelled = false;
var lostTimer = null;
var reconnectTimer = null;
var lostStartedAt = 0;
var barHideTimer = null;
var framesShown = 0;
var lastVideoAt = 0;
var lastAliveAt = 0;
var aliveTimer = null;
var reconnecting = false;
var lastRtpMs = 0;
var ptrCtx = ptr.getContext("2d");
var curX = -1, curY = -1, curVisible = false;

function detectKind(){
  var ua = navigator.userAgent || "";
  var plat = navigator.platform || "";
  if (/iPad/i.test(ua) || (/Mac/i.test(plat) && navigator.maxTouchPoints > 1)) return "iPad";
  if (/iPhone/i.test(ua)) return "iPhone";
  if (/CrOS/i.test(ua)) return "Chromebook";
  if (/Android/i.test(ua)) return /Mobile/i.test(ua) ? "Phone" : "Tablet";
  if (/Mac/i.test(plat) || /Macintosh/i.test(ua)) return "Mac";
  return "Laptop";
}

function getH264Profiles(){
  var out = [];
  try {
    if (window.RTCRtpReceiver && RTCRtpReceiver.getCapabilities) {
      var caps = RTCRtpReceiver.getCapabilities("video");
      if (caps && caps.codecs) {
        for (var i = 0; i < caps.codecs.length; i++) {
          var c = caps.codecs[i];
          if ((c.mimeType || "").toLowerCase() === "video/h264") {
            var fmtp = c.sdpFmtpLine || "";
            var m = fmtp.match(/profile-level-id=([0-9a-fA-F]+)/);
            var id = m ? m[1].toLowerCase() : "42e01f";
            if (out.indexOf(id) === -1) out.push(id);
          }
        }
      }
    }
  } catch (e) {}
  return out;
}

function showOnlyCard(el){
  cardAsk.classList.add("hidden");
  cardLost.classList.add("hidden");
  cardOld.classList.add("hidden");
  if (el) {
    cardWrap.classList.remove("hidden");
    el.classList.remove("hidden");
  } else {
    cardWrap.classList.add("hidden");
  }
}

function showBar(){
  topbar.classList.remove("hidden");
  topbar.classList.remove("faded");
  clearTimeout(barHideTimer);
  barHideTimer = setTimeout(function(){
    topbar.classList.add("faded");
  }, 3000);
}

function drawCursor(){
  var w = ptr.clientWidth || window.innerWidth;
  var h = ptr.clientHeight || window.innerHeight;
  if (ptr.width !== w || ptr.height !== h) { ptr.width = w; ptr.height = h; }
  ptrCtx.clearRect(0, 0, w, h);
  if (!curVisible || curX < 0 || curY < 0) return;
  var r = vid.getBoundingClientRect();
  var x = r.left + curX * r.width;
  var y = r.top + curY * r.height;
  ptrCtx.save();
  ptrCtx.translate(x, y);
  ptrCtx.beginPath();
  ptrCtx.moveTo(0, 0);
  ptrCtx.lineTo(0, 18);
  ptrCtx.lineTo(5, 14);
  ptrCtx.lineTo(11, 14);
  ptrCtx.closePath();
  ptrCtx.fillStyle = "#ffffff";
  ptrCtx.strokeStyle = "#141311";
  ptrCtx.lineWidth = 1.6;
  ptrCtx.fill();
  ptrCtx.stroke();
  ptrCtx.restore();
}

function sendControl(obj){
  if (ctrlDc && ctrlDc.readyState === "open") {
    try { ctrlDc.send(JSON.stringify(obj)); } catch (e) {}
  }
}

function normPos(ev){
  var r = vid.getBoundingClientRect();
  var vw = vid.videoWidth || r.width || 1;
  var vh = vid.videoHeight || r.height || 1;
  var aspect = vw / vh;
  var boxAspect = r.width / (r.height || 1);
  var drawW = r.width, drawH = r.height, offX = 0, offY = 0;
  if (boxAspect > aspect) {
    drawW = r.height * aspect;
    offX = (r.width - drawW) / 2;
  } else {
    drawH = r.width / aspect;
    offY = (r.height - drawH) / 2;
  }
  var x = Math.max(0, Math.min(1, (ev.clientX - r.left - offX) / (drawW || 1)));
  var y = Math.max(0, Math.min(1, (ev.clientY - r.top - offY) / (drawH || 1)));
  return { x: x, y: y };
}

function bindInput(){
  vid.addEventListener("contextmenu", function(e){ e.preventDefault(); });
  vid.addEventListener("pointerdown", function(e){
    e.preventDefault();
    var p = normPos(e);
    sendControl({
      type: e.pointerType === "pen" ? "pencil" : "touch",
      phase: "began",
      id: e.pointerId,
      x: p.x,
      y: p.y,
      pressure: e.pressure || 0.5,
      button: e.button
    });
  }, { passive: false });
  vid.addEventListener("pointermove", function(e){
    if (e.clientY < 18) showBar();
    var p = normPos(e);
    if (e.buttons > 0 || e.pointerType === "touch") {
      e.preventDefault();
      sendControl({
        type: e.pointerType === "pen" ? "pencil" : "touch",
        phase: "moved",
        id: e.pointerId,
        x: p.x,
        y: p.y,
        pressure: e.pressure || 0.5
      });
    } else if (e.pointerType === "mouse") {
      sendControl({ type: "proximity", x: p.x, y: p.y });
    }
  }, { passive: false });
  function endPtr(e){
    var p = normPos(e);
    sendControl({
      type: e.pointerType === "pen" ? "pencil" : "touch",
      phase: "ended",
      id: e.pointerId,
      x: p.x,
      y: p.y,
      pressure: 0
    });
  }
  vid.addEventListener("pointerup", endPtr);
  vid.addEventListener("pointercancel", endPtr);
  vid.addEventListener("wheel", function(e){
    e.preventDefault();
    var p = normPos(e);
    sendControl({ type: "scroll", x: p.x, y: p.y, dx: e.deltaX, dy: e.deltaY });
  }, { passive: false });
  window.addEventListener("keydown", function(e){
    if (!ctrlDc || ctrlDc.readyState !== "open") return;
    if (document.activeElement && document.activeElement.tagName === "SELECT") return;
    sendControl({ type: "key", code: e.code, key: e.key, down: true });
  });
  window.addEventListener("keyup", function(e){
    if (!ctrlDc || ctrlDc.readyState !== "open") return;
    sendControl({ type: "key", code: e.code, key: e.key, down: false });
  });
  window.addEventListener("touchstart", function(e){
    if (e.touches && e.touches.length >= 3) showBar();
  }, { passive: true });
}

function attachFrameCallback(){
  if (typeof vid.requestVideoFrameCallback !== "function") return;
  function onFrame(now, meta){
    framesShown++;
    lastVideoAt = now;
    lastAliveAt = Date.now();
    if (meta && typeof meta.rtpTimestamp === "number") {
      lastRtpMs = Math.round(meta.expectedDisplayTime - now);
      if (framesShown === 1 || framesShown % 60 === 0) {
        sendControl({
          type: "videoStats",
          shown: framesShown,
          rtpTimestamp: meta.rtpTimestamp,
          displayLagMs: Math.max(0, lastRtpMs)
        });
      }
    }
    if (pc && pc.connectionState !== "closed") {
      vid.requestVideoFrameCallback(onFrame);
    }
  }
  vid.requestVideoFrameCallback(onFrame);
}

function handleLost(){
  if (cancelled || reconnecting) return;
  reconnecting = true;
  clearInterval(aliveTimer);
  aliveTimer = null;
  if (!lostStartedAt) lostStartedAt = Date.now();
  clearTimeout(lostTimer);
  lostTimer = setTimeout(function(){
    vid.classList.add("dimmed");
    lostSub.textContent = "Looking for " + computerName + "…";
    showOnlyCard(cardLost);
  }, 1500);

  clearInterval(reconnectTimer);
  reconnectTimer = setInterval(function(){
    if (cancelled) { clearInterval(reconnectTimer); return; }
    if (Date.now() - lostStartedAt > 600000) {
      clearInterval(reconnectTimer);
      lostSub.textContent = "Stopped looking after 10 minutes. Reload to join again.";
      return;
    }
    startJoin(true);
  }, 1000);
}

function cleanupPc(){
  if (pc) {
    try { pc.close(); } catch (e) {}
    pc = null;
  }
  ctrlDc = null;
  ptrDc = null;
}

async function setupRtc(offerSdp){
  cleanupPc();
  pc = new RTCPeerConnection({ iceServers: [] });
  pc.ontrack = function(ev){
    if (ev.receiver && "jitterBufferTarget" in ev.receiver) {
      try { ev.receiver.jitterBufferTarget = 0; } catch (e) {}
    }
    var stream = (ev.streams && ev.streams[0]) ? ev.streams[0] : new MediaStream([ev.track]);
    vid.srcObject = stream;
    vid.classList.remove("dimmed");
    stage.classList.remove("idle");
    showOnlyCard(null);
    showBar();
    clearTimeout(lostTimer);
    clearInterval(reconnectTimer);
    lostStartedAt = 0;
    reconnecting = false;
    lastAliveAt = Date.now();
    clearInterval(aliveTimer);
    aliveTimer = setInterval(function(){
      if (!cancelled && lastAliveAt > 0 && Date.now() - lastAliveAt > 3500) {
        handleLost();
      }
    }, 1000);
    vid.play().catch(function(){});
    attachFrameCallback();
  };
  pc.ondatachannel = function(ev){
    var dc = ev.channel;
    if (dc.label === "pointer") {
      ptrDc = dc;
      dc.onmessage = function(m){
        try {
          var d = JSON.parse(m.data);
          curX = d.x; curY = d.y; curVisible = d.visible !== false;
          drawCursor();
        } catch (e) {}
      };
    } else if (dc.label === "control") {
      ctrlDc = dc;
      dc.onmessage = function(m){
        try {
          var d = JSON.parse(m.data);
          lastAliveAt = Date.now();
          if (d.type === "clockPing") {
            sendControl({ type: "clockPong", t: d.t, now: Date.now(), shown: framesShown });
          } else if (d.type === "closing") {
            handleLost();
          }
        } catch (e) {}
      };
    }
  };
  pc.onconnectionstatechange = function(){
    if (!pc) return;
    if (pc.connectionState === "disconnected" || pc.connectionState === "failed" || pc.connectionState === "closed") {
      handleLost();
    }
  };

  await pc.setRemoteDescription({ type: "offer", sdp: offerSdp });
  var answer = await pc.createAnswer();
  await pc.setLocalDescription(answer);
  // Extract our DTLS fingerprint for silent 10-min reconnect
  var m = (answer.sdp || "").match(/a=fingerprint:sha-256 ([0-9A-Fa-f:]+)/);
  if (m) certPrint = m[1];

  await fetch("/answer/" + encodeURIComponent(ticket), {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ answer: pc.localDescription.sdp })
  });
}

async function pollTicket(){
  while (!cancelled && ticket) {
    try {
      var res = await fetch("/ask/" + encodeURIComponent(ticket), { cache: "no-store" });
      if (!res.ok) throw new Error("poll failed");
      var data = await res.json();
      if (data.state === "yes" && data.offer) {
        await setupRtc(data.offer);
        return;
      }
      if (data.state === "no") {
        askSub.textContent = "Not allowed right now. Reload the page to ask again.";
        return;
      }
    } catch (e) {
      await new Promise(function(r){ setTimeout(r, 1000); });
    }
  }
}

async function startJoin(isReconnect){
  var kind = detectKind();
  var dpr = window.devicePixelRatio || 1;
  var w = Math.round((window.screen.width || window.innerWidth) * dpr);
  var h = Math.round((window.screen.height || window.innerHeight) * dpr);
  var h264 = getH264Profiles();
  try {
    var body = { kind: kind, w: w, h: h, dpr: dpr, h264: h264 };
    if (isReconnect && certPrint) body.reconnectPrint = certPrint;
    var res = await fetch("/ask", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    });
    if (!res.ok) return;
    var data = await res.json();
    ticket = data.ticket;
    if (data.computerName) {
      computerName = data.computerName;
      barName.textContent = computerName;
      askTitle.textContent = "Check this number on " + computerName;
    }
    if (data.autoOffer) {
      await setupRtc(data.autoOffer);
      return;
    }
    if (!isReconnect) {
      pairNum.textContent = data.number || "----";
      askSub.textContent = "Waiting for you to let this " + kind + " join.";
      stage.classList.add("idle");
      showOnlyCard(cardAsk);
    }
    pollTicket();
  } catch (e) {}
}

function leaveNow(){
  cancelled = true;
  clearTimeout(lostTimer);
  clearInterval(reconnectTimer);
  sendControl({ type: "closing" });
  cleanupPc();
  vid.srcObject = null;
  topbar.classList.add("hidden");
  stage.classList.add("idle");
  askTitle.textContent = "Disconnected";
  pairNum.textContent = "";
  askSub.textContent = "Close this tab or reload to join again.";
  btnCancel.classList.add("hidden");
  showOnlyCard(cardAsk);
}

// Init
if (!document.fullscreenEnabled) {
  btnFull.classList.add("hidden");
}
btnFull.addEventListener("click", function(){
  if (document.fullscreenElement) {
    document.exitFullscreen().catch(function(){});
  } else if (stage.requestFullscreen) {
    stage.requestFullscreen().catch(function(){});
  }
});
btnLeave.addEventListener("click", leaveNow);
btnLostLeave.addEventListener("click", leaveNow);
btnCancel.addEventListener("click", leaveNow);
selScale.addEventListener("change", function(){
  sendControl({ type: "scale", scale: parseInt(selScale.value, 10) || 150 });
});

var profiles = getH264Profiles();
if (typeof window.RTCPeerConnection !== "function" || profiles.length === 0) {
  stage.classList.add("idle");
  showOnlyCard(cardOld);
} else {
  bindInput();
  startJoin(false);
}
})();
