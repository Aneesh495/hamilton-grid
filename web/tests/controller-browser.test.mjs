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
  "--use-gl=angle","--use-angle=swiftshader","--enable-unsafe-swiftshader",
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
  const state=()=>evaluate("({tick:document.getElementById('hud-tick')?.textContent,latency:document.getElementById('hud-latency')?.textContent,fps:document.getElementById('hud-fps')?.textContent,fresh:document.getElementById('hud-snapshot-fps')?.textContent,length:document.getElementById('hud-length')?.textContent,status:document.getElementById('hud-status')?.textContent})");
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
  // Observe actual WebGL calls without production instrumentation or synthetic
  // draw timing. Count only calls on the real grid canvas and 1M-byte planes.
  await send("Page.addScriptToEvaluateOnNewDocument",{source:`(() => {
    const stats=globalThis.hgFrameProbe={draws:0,planeUploads:0,bytes:0,renderer:null,contexts:[],shaderErrors:[],uniformLookups:0,arrivalSamples:0,arrivalMs:0,arrivalMinMs:null,arrivalBytes:0,uploadCallMs:0,drawCallMs:0,
      heatProfiles:0,heatScanCells:0,heatEncodeMs:0,sparseHeatProfiles:0,avoidanceRows:[],phaseSamples:0,certCacheHits:0,staticCellsVerified:0,staticCertMs:0,certificateMs:0,telemetryMs:0,payloadMs:0,buildMs:0};
    const RealWorker=globalThis.Worker;
    globalThis.Worker=class extends RealWorker{
      constructor(...args){
        super(...args);
        this.addEventListener("message",ev=>{
          const received=performance.timeOrigin+performance.now();
          const row=ev.data,p=row?.heatProfile;
          if(row?.type==="snapshot"&&row.cert?.width===32&&row.cert?.height===32&&row.cert?.avoidance&&
              row.viewX0<=0&&row.viewY0<=0&&row.viewX0+row.gridW>=32&&row.viewY0+row.gridH>=32){
            const t=row.telemetry, kinds=row.kinds;
            // Small-board watch uses a padded viewport rather than a full-grid
            // snapshot. Recover actual global coordinates from its declared origin.
            const cells=Array.from(kinds.entries()).flatMap(([i,k])=>{
              const x=row.viewX0+i%row.gridW,y=row.viewY0+Math.floor(i/row.gridW);
              return x>=0&&x<32&&y>=0&&y<32?[[y*32+x,k]]:[];
            });
            const hazards=cells.filter(([,k])=>k===7).map(([i])=>i);
            const body=cells.filter(([,k])=>k===1||k===2||k===3).map(([i])=>i);
            if(stats.avoidanceRows.length<100)stats.avoidanceRows.push({tick:t.rawTicks,head:t.headY*32+t.headX,length:t.length,
              deaths:t.deaths,resets:t.resets,score:t.score,food:t.foodX,terminal:t.terminal,hazards,body,cert:row.cert.avoidance});
          }
          if(row?.type==="snapshot" && row.gridW===1000 && row.gridH===1000 && p){
            stats.heatProfiles++;stats.heatScanCells+=p.scannedCells;stats.heatEncodeMs+=p.encodeMs;
            if(Number.isFinite(row.postedEpochMs)){
              const elapsed=received-row.postedEpochMs;
              stats.arrivalSamples++;stats.arrivalMs+=elapsed;stats.arrivalBytes+=row.kinds.byteLength+row.heat.byteLength;
              stats.arrivalMinMs=stats.arrivalMinMs===null?elapsed:Math.min(stats.arrivalMinMs,elapsed);
            }
            if(p.mode==="sparse")stats.sparseHeatProfiles++;\n            const phase=row.phaseProfile;\n            if(phase){stats.phaseSamples++;stats.certCacheHits+=phase.staticCacheHit?1:0;stats.staticCellsVerified+=phase.staticCycleCellsVerified;stats.staticCertMs+=phase.staticCertificateMs;stats.certificateMs+=phase.certificateMs;stats.telemetryMs+=phase.telemetryMs;stats.payloadMs+=phase.payloadMs;stats.buildMs+=phase.buildMs;}
          }
        });
      }
    };
    const canvasProto=HTMLCanvasElement.prototype, originalContext=canvasProto.getContext;
    canvasProto.getContext=function(...args){
      const result=originalContext.apply(this,args);
      if(this.id==="grid-canvas")stats.contexts.push({type:args[0],available:!!result});
      return result;
    };
    if(!globalThis.WebGL2RenderingContext)return;
    const proto=WebGL2RenderingContext.prototype;
    const originalGetShader=proto.getShaderParameter;
    proto.getShaderParameter=function(shader,parameter){
      const result=originalGetShader.call(this,shader,parameter);
      if(this.canvas?.id==="grid-canvas" && parameter===this.COMPILE_STATUS && !result)
        stats.shaderErrors.push(this.getShaderInfoLog(shader));
      return result;
    };
    for(const name of ["texImage2D","texSubImage2D"]){
      const original=proto[name];
      proto[name]=function(...args){
        const started=performance.now();
        const result=original.apply(this,args);
        const elapsed=performance.now()-started;
        const plane=args.at(-1);
        if(this.canvas?.id==="grid-canvas" && ArrayBuffer.isView(plane) && plane.byteLength===1000000){
          stats.planeUploads++;stats.bytes+=plane.byteLength;stats.uploadCallMs+=elapsed;
          if(!stats.renderer){
            const dbg=this.getExtension("WEBGL_debug_renderer_info");
            stats.renderer=dbg?this.getParameter(dbg.UNMASKED_RENDERER_WEBGL):this.getParameter(this.RENDERER);
          }
        }
        return result;
      };
    }
    const originalUniform=proto.getUniformLocation;
    proto.getUniformLocation=function(...args){
      if(this.canvas?.id==="grid-canvas")stats.uniformLookups++;
      return originalUniform.apply(this,args);
    };
    const original=proto.drawArrays;
    proto.drawArrays=function(...args){
      const started=performance.now();
      const result=original.apply(this,args);
      if(this.canvas?.id==="grid-canvas"){stats.draws++;stats.drawCallMs+=performance.now()-started;}
      return result;
    };
  })()`});
  await send("Emulation.setDeviceMetricsOverride",{width:1280,height:900,deviceScaleFactor:1,mobile:false});
  await send("Page.navigate",{url:"http://127.0.0.1:"+server.address().port+"/"});
  await until(async()=>{const s=await state();return s.length?.includes("1,000,000")||Number((s.tick||"").replaceAll(",",""))>0;},"initial real app snapshot not rendered",25000);
  // Observe a bounded real million-cell watch interval before switching to
  // the separately measured small manual mode. Do not extrapolate native TPS.
  try {
    await until(async()=>{const s=await state();const p=await evaluate("hgFrameProbe");
      return s.length?.includes("1,000,000") && p.planeUploads>=2 && p.draws>=1 && Number.parseFloat(s.fresh)>0;
    },"actual 1000x1000 WebGL texture profile unavailable",18000);
  } catch(error) {
    console.log("MILLION CELL PROFILE DIAGNOSTIC",JSON.stringify({hud:await state(),probe:await evaluate("hgFrameProbe")}));
    throw error;
  }
  const watchStart=await evaluate("({...hgFrameProbe,at:performance.now(),tick:document.getElementById('hud-tick').textContent})");
  await delay(1500);
  const watchEnd=await evaluate("({...hgFrameProbe,at:performance.now(),tick:document.getElementById('hud-tick').textContent})");
  const watchHud=await state(), seconds=(watchEnd.at-watchStart.at)/1000;
  const draws=watchEnd.draws-watchStart.draws, planes=watchEnd.planeUploads-watchStart.planeUploads;
  assert.ok(seconds>=1.4 && draws>0 && planes>=2 && planes%2===0);
  assert.notEqual(watchEnd.tick,watchStart.tick,"million-cell watch must actually advance ticks");
  assert.ok(planes/2<=draws,"upload at most one plane pair per actual draw");
  assert.ok(watchStart.uniformLookups>0,"actual linked shader uniform lookups observed");
  assert.equal(watchEnd.uniformLookups-watchStart.uniformLookups,0,"warm draws must reuse immutable linked-program uniform locations");
  assert.equal(watchEnd.bytes-watchStart.bytes,planes*1000000);
  const watchProfile={mode:"1000x1000 watch",seconds,renderer:watchEnd.renderer,draws,planeUploads:planes,
    uploadedTextureBytes:watchEnd.bytes-watchStart.bytes,avoidedDuplicatePairs:draws-planes/2,
    coldUniformLookups:watchStart.uniformLookups,warmUniformLookups:watchEnd.uniformLookups-watchStart.uniformLookups,
    actualWebglDrawsPerSecond:draws/seconds,renderLoopFps:Number.parseFloat(watchHud.fps),
    freshSnapshotsPerSecond:Number.parseFloat(watchHud.fresh),tickStart:watchStart.tick,tickEnd:watchEnd.tick};
  assert.ok(Number.isFinite(watchProfile.freshSnapshotsPerSecond)&&watchProfile.freshSnapshotsPerSecond>0);
  const heatSamples=watchEnd.heatProfiles-watchStart.heatProfiles;
  assert.ok(heatSamples>0,"must observe actual worker heat encoder telemetry");
  const heatScans=watchEnd.heatScanCells-watchStart.heatScanCells;
  assert.ok(heatScans<=heatSamples*1000000);
  watchProfile.heatSamples=heatSamples;
  watchProfile.heatScans=heatScans;
  watchProfile.heatEncodeMs=watchEnd.heatEncodeMs-watchStart.heatEncodeMs;
  watchProfile.sparseHeatSamples=watchEnd.sparseHeatProfiles-watchStart.sparseHeatProfiles;
  assert.ok(watchProfile.sparseHeatSamples>0,"million-cell early watch should use sparse encoder");
  const phaseSamples=watchEnd.phaseSamples-watchStart.phaseSamples;
  assert.ok(phaseSamples>0,"actual worker phase profile missing");
  assert.equal(watchEnd.certCacheHits-watchStart.certCacheHits,phaseSamples,"warm browser snapshots must reuse static table");
  assert.equal(watchEnd.staticCellsVerified-watchStart.staticCellsVerified,0,"warm million-cell snapshots must not rescan static certificate");
  assert.ok(watchStart.staticCellsVerified>=1000000,"actual cold browser certificate verification was not observed");
  watchProfile.workerPhaseSamples=phaseSamples;
  for(const key of ["staticCertMs","certificateMs","telemetryMs","payloadMs","buildMs"]){
    watchProfile[key]=(watchEnd[key]-watchStart[key])/phaseSamples;
  }
  watchProfile.staticCellsVerified=watchEnd.staticCellsVerified-watchStart.staticCellsVerified;
  const arrivals=watchEnd.arrivalSamples-watchStart.arrivalSamples;
  assert.equal(arrivals,phaseSamples,"every observed worker plane pair carries the actual pre-post clock");
  assert.equal(watchEnd.arrivalBytes-watchStart.arrivalBytes,arrivals*2000000,"both actual one-million-byte planes transferred");
  assert.ok(Number.isFinite(watchEnd.arrivalMinMs)&&watchEnd.arrivalMinMs>=-1,"cross-context timestamp must agree within clock precision");
  watchProfile.workerPostToReceiveMs=(watchEnd.arrivalMs-watchStart.arrivalMs)/arrivals;
  watchProfile.workerTransferPlaneBytes=watchEnd.arrivalBytes-watchStart.arrivalBytes;
  watchProfile.textureUploadCpuCallMs=(watchEnd.uploadCallMs-watchStart.uploadCallMs)/planes;
  watchProfile.drawArraysCpuCallMs=(watchEnd.drawCallMs-watchStart.drawCallMs)/draws;
  assert.ok(Number.isFinite(watchProfile.workerPostToReceiveMs)&&watchProfile.workerPostToReceiveMs>=-1);
  for(const key of ["textureUploadCpuCallMs","drawArraysCpuCallMs"])assert.ok(Number.isFinite(watchProfile[key])&&watchProfile[key]>=0);
  watchProfile.timingBoundary="post-to-receive includes dispatch/queue; WebGL API CPU calls exclude GPU completion";
  console.log(JSON.stringify({format:"hamilton-grid-million-cell-webgl-profile-v1",...watchProfile}));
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
  // Exercise the actual game preset, worker snapshots and displayed certificate.
  await evaluate("(()=>{const e=document.getElementById('sel-preset');e.value='token_avoid_32x32';e.dispatchEvent(new Event('change',{bubbles:true}));})()");
  await until(async()=>await evaluate("document.getElementById('inspector-cert-body')?.textContent?.includes('CERTIFIED PERIMETER')"),"actual browser perimeter certificate not displayed",15000);
  await evaluate("(()=>{const e=document.getElementById('range-speed');e.value='2';e.dispatchEvent(new Event('input',{bubbles:true}));})()");
  await click("btn-play-pause");
  let rows;
  try {
    rows=await until(async()=>{const rows=await evaluate("hgFrameProbe.avoidanceRows");return rows.length>=4&&rows.at(-1).tick>=372?rows:null;},"real browser token avoidance did not complete three laps",20000);
  } catch(error) {
    console.log("TOKEN AVOID PROFILE DIAGNOSTIC",JSON.stringify({hud:await state(),rows:await evaluate("hgFrameProbe.avoidanceRows.slice(-3)")}));
    throw error;
  }
  await click("btn-play-pause");
  const ring=124, literalAt=position=>{const i=position%ring;if(i<32)return i;if(i<63)return (i-31)*32+31;if(i<94)return 31*32+30-(i-63);return (124-i)*32;};
  const hazardSet=[70,74,78,82,90,202,218,322,338,450,454,462,466,470,578,582,586,590,594,602,722,730,834,838,846,850,854,858];
  for(const row of rows){
    assert.equal(row.cert.valid,true);assert.equal(row.cert.routeCells,ring);
    assert.equal(row.head,literalAt(row.tick+9));assert.equal(row.length,10);
    assert.equal(row.deaths,0);assert.equal(row.resets,0);assert.equal(row.score,0);assert.equal(row.food,null);assert.equal(row.terminal,null);
    assert.deepEqual(row.hazards,hazardSet);
    assert.deepEqual(row.body,[...Array(10)].map((_,j)=>literalAt(row.tick+j)).sort((a,b)=>a-b));
  }
  console.log(JSON.stringify({format:"hamilton-grid-browser-perimeter-v1",rows:rows.length,observedRawTicks:rows.at(-1).tick,routeCells:ring,hazards:hazardSet.length,zeroContacts:true,zeroDeaths:true,zeroResets:true,notA24hSoak:true}));
  // Odd bounded geometry cannot have a Hamiltonian cycle, but its perimeter
  // is a legitimate fixed-length avoidance route with verifiable headroom.
  await evaluate("document.getElementById('inp-width').value='9';document.getElementById('inp-height').value='7';document.getElementById('btn-apply-custom').click()");
  await until(async()=>{const s=await state();return s.tick==="0"&&s.length?.includes("63")&&await evaluate("document.getElementById('inspector-cert-body')?.textContent?.includes('CERTIFIED PERIMETER')");},"odd bounded avoidance perimeter not accepted in real browser",15000);
  console.log("actual odd 9x7 perimeter accepted without full Hamiltonian claim");
} finally {
  socket?.close();
  chrome.kill();
  await Promise.race([closed,delay(5000)]);
  await new Promise(resolve=>server.close(resolve));
  await rm(profile,{recursive:true,force:true});
}
