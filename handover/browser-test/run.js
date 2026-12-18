// npm i playwright, then: node srv.js & node run.js <this PC's network address>
const {chromium}=require('playwright');const IP=process.argv[2];
(async()=>{for(const j of [null,0]){require('http').request({port:9013,path:'/m/offer',method:'POST'}).end('null');require('http').request({port:9013,path:'/m/answer',method:'POST'}).end('null');await new Promise(r=>setTimeout(r,300));
 const o={channel:'chrome'};
 const a=await chromium.launch({...o,args:['--disable-features=WebRtcHideLocalIpsWithMdns']}),b=await chromium.launch(o);
 const s=await a.newPage();await s.goto('http://localhost:9013/send');
 const r=await b.newPage({viewport:{width:1280,height:800}});await r.goto('http://'+IP+':9013/'+(j===null?'':'?j='+j));
 await r.waitForTimeout(12000);
 console.log(await r.evaluate(()=>({sec:isSecureContext,st:window.p&&p.connectionState,ice:window.p&&p.iceConnectionState,lat:lat.length})),await s.evaluate(()=>({st:p.connectionState,g:p.iceGatheringState,c:(p.localDescription&&p.localDescription.sdp||'').split('\r\n').filter(l=>/candidate/.test(l))})));const out=await r.evaluate(async()=>{dc.send('tap 120 80');const L=lat.slice(60).sort((a,b)=>a-b);const s=[...(await p.getStats()).values()].find(x=>x.type==='inbound-rtp'&&x.kind==='video');
  const cd=[...(await p.getStats()).values()].find(x=>x.id===s.codecId);return{codec:cd&&cd.mimeType+' '+cd.sdpFmtpLine,decoder:s.decoderImplementation,profiles,secure:isSecureContext,origin:location.origin,RTC:typeof RTCPeerConnection,VideoDecoder:typeof VideoDecoder,WebTransport:typeof WebTransport,wakeLock:'wakeLock'in navigator,fullscreen:!!document.documentElement.requestFullscreen,keyboardLock:!!(navigator.keyboard&&navigator.keyboard.lock),pointerLock:!!document.body.requestPointerLock,serviceWorker:'serviceWorker'in navigator,clipboard:!!navigator.clipboard,sha:typeof crypto.subtle,getRandom:!!crypto.getRandomValues,state:p.connectionState,frames:s.framesDecoded,w:s.frameWidth,h:s.frameHeight,med:L[L.length>>1],p95:L[Math.floor(L.length*.95)],jb:Math.round(1000*s.jitterBufferDelay/s.jitterBufferEmittedCount)}});
 await r.waitForTimeout(300);out.inputBack=await s.evaluate(()=>got);out.jitterTarget=j;console.log(JSON.stringify(out,null,0));
 await a.close();await b.close()}process.exit()})()
