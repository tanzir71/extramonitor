const http=require('http'),fs=require('fs');let box={};
http.createServer((q,s)=>{const u=new URL(q.url,'http://x');
 if(q.method==='POST'){let b='';q.on('data',d=>b+=d).on('end',()=>{box[u.pathname]=b;s.end('ok')});return}
 if(u.pathname.startsWith('/m/')){s.setHeader('content-type','application/json');s.end(box[u.pathname]||'null');return}
 s.setHeader('content-type','text/html');s.end(fs.readFileSync(__dirname+(u.pathname==='/send'?'/send.html':'/recv.html')))}).listen(9013,'0.0.0.0');
