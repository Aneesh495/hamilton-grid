import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as delay } from "node:timers/promises";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const mime = {".html":"text/html",".css":"text/css",".js":"text/javascript"};
const server = createServer(async (request,response) => {
  try {
    const pathname = new URL(request.url,"http://127.0.0.1").pathname;
    const file = path.resolve(root, "." + (pathname === "/" ? "/index.html" : pathname));
    if (!file.startsWith(root+path.sep) || !(await stat(file)).isFile()) throw Error("not found");
    response.writeHead(200,{"Content-Type":mime[path.extname(file)] || "application/octet-stream"});
    response.end(await readFile(file));
  } catch {
    if (!response.headersSent) response.writeHead(404);
    response.end();
  }
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const profile=await mkdtemp(path.join(tmpdir(),"hg-chrome-"));
const chrome=spawn(process.env.CHROME_BIN||"google-chrome",[
  "--headless","--no-first-run","--disable-dev-shm-usage","--remote-debugging-port=0",
  "--window-size=1280,900","--user-data-dir="+profile,"about:blank"
],{stdio:["ignore","ignore","pipe"]});
let launchError=null,stderr="";
chrome.once("error",error=>{launchError=error.message;});
chrome.stderr.on("data",bytes=>{stderr=(stderr+bytes.toString()).slice(-4000);});
const closed=new Promise(resolve=>{chrome.once("error",resolve);chrome.once("close",resolve);});
let socket;
async function until(check,description,limit=15000) {
  const end=Date.now()+limit;
  while(Date.now()<end) {
    const value=await check();
    if(value) return value;
    await delay(50);
  }
  throw new Error(description);
}
try {
  const port=await until(async()=>{
    if(launchError||chrome.exitCode!==null) throw Error("Chrome startup failed: "+(launchError||stderr));
    try { const data=await readFile(path.join(profile,"DevToolsActivePort"),"utf8");return Number(data.split("\n")[0])||null; }
    catch(error){if(error.code!=="ENOENT")throw error;return null;}
  },"Chrome debugging port not ready");
  const pages=await(await fetch("http://127.0.0.1:"+port+"/json/list")).json();
  socket=new WebSocket(pages.find(page=>page.type==="page").webSocketDebuggerUrl);
  await new Promise((resolve,reject)=>{
    socket.addEventListener("open",resolve,{once:true});
    socket.addEventListener("error",reject,{once:true});
  });
  let id=0;
  function send(method,params={}) {
    return new Promise((resolve,reject)=>{
      const requestId=++id;
      const timer=setTimeout(()=>{socket.removeEventListener("message",receive);reject(Error("Chrome timed out: "+method));},15000);
      function receive(event){
        const message=JSON.parse(event.data);
        if(message.id!==requestId)return;
        clearTimeout(timer);socket.removeEventListener("message",receive);
        if(message.error)reject(Error(message.error.message));else resolve(message.result);
      }
      socket.addEventListener("message",receive);
      socket.send(JSON.stringify({id:requestId,method,params}));
    });
  }
  async function evaluate(expression){
    const response=await send("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true});
    if(response.exceptionDetails)throw Error(response.exceptionDetails.exception?.description||response.exceptionDetails.text);
    return response.result.value;
  }
  const state=()=>evaluate("({tick:document.getElementById('hud-tick')?.textContent,latency:document.getElementById('hud-latency')?.textContent,fps:document.getElementById('hud-fps')?.textContent,length:document.getElementById('hud-length')?.textContent,status:document.getElementById('hud-status')?.textContent})");
  const click=id=>evaluate("document.getElementById("+JSON.stringify(id)+").click()");
  const settle=()=>evaluate("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))");
  const rendered=async()=>{
    await settle();
    const clip=await evaluate("(()=>{const r=document.getElementById('grid-canvas').getBoundingClientRect();return {x:r.x+scrollX,y:r.y+scrollY,width:r.width,height:r.height,scale:1};})()");
    assert.ok(clip.width>=320&&clip.height>=240,JSON.stringify(clip));
    const {data}=await send("Page.captureScreenshot",{format:"png",clip,captureBeyondViewport:true});
    const bytes=Buffer.from(data,"base64");
    assert.ok(bytes.length>500);
    return createHash("sha256").update(bytes).digest("hex");
  };
  await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride",{width:1280,height:900,deviceScaleFactor:1,mobile:false});
  await send("Page.navigate",{url:"http://127.0.0.1:"+server.address().port+"/"});
  await until(async()=>{const s=await state();return s.length?.includes("1,000,000")||Number((s.tick||"").replaceAll(",",""))>0;},"initial real app snapshot not rendered",25000);
  await evaluate("(()=>{const e=document.getElementById('sel-preset');e.value='playable_32x32';e.dispatchEvent(new Event('change',{bubbles:true}));})()");
  await until(async()=>{const s=await state();return s.tick==="0"&&s.length?.includes("1,024")&&s.status==="PAUSED";},"paused manual preset not rendered");
  assert.equal((await state()).latency,"Not measured");
  const before=await rendered();
  const samples=[];
  for(let tick=1;tick<=3;tick++){
    await click("btn-step");
    const s=await until(async()=>{const row=await state();return row.tick===String(tick)&&/^\d+(?:\.\d+)? ms$/.test(row.latency)?row:null;},"acknowledged drawn step "+tick+" not observed");
    const ms=Number.parseFloat(s.latency);
    assert.ok(Number.isFinite(ms)&&ms>=0);
    samples.push(ms);
  }
  const after=await rendered();
  assert.notEqual(after,before,"real rendered canvas must change after manual simulation steps");
  const fps=Number.parseFloat((await state()).fps);
  assert.ok(Number.isFinite(fps)&&fps>0);
  await click("btn-reset");
  await until(async()=>{const s=await state();return s.tick==="0"&&s.latency==="Not measured";},"restart did not clear latency and old rendered state");
  await send("Input.dispatchKeyEvent",{type:"keyDown",key:"q",code:"KeyQ"});
  await send("Input.dispatchKeyEvent",{type:"keyUp",key:"q",code:"KeyQ"});
  await settle();
  assert.equal((await state()).latency,"Not measured","unrelated keys must not manufacture latency");
  console.log(JSON.stringify({format:"hamilton-grid-browser-drawn-input-v1",manualSteps:3,inputToDrawMs:samples,renderLoopFps:fps,canvasBeforeSha256:before,canvasAfterSha256:after,resetAndUnrelatedKey:true}));
} finally {
  socket?.close();
  chrome.kill();
  await Promise.race([closed,delay(5000)]);
  await new Promise(resolve=>server.close(resolve));
  await rm(profile,{recursive:true,force:true});
}
