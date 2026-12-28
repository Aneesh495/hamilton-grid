import assert from "node:assert/strict";
import { createRequire } from "node:module";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.HG_PLAYWRIGHT_MODULE || "playwright");
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, "http://localhost").pathname;
  if (pathname === "/") { res.writeHead(200, {"Content-Type":"text/html"}); res.end("<!doctype html><title>Worker probe</title>"); return; }
  const file = path.resolve(root, "." + pathname);
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, {"Content-Type": file.endsWith(".js") ? "text/javascript" : "application/octet-stream"});
  fs.createReadStream(file).pipe(res);
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const url = `http://127.0.0.1:${server.address().port}/`;
let browser;
try {
  browser = await chromium.launch({headless:true, ...(process.env.HG_CHROME_BIN ? {executablePath:process.env.HG_CHROME_BIN} : {})});
  const page = await browser.newPage();
  await page.goto(url);
  const result = await page.evaluate(async () => {
    const {defaultConfig1000}=await import("/dist/sim/types.js");
    const {HamiltonEngine}=await import("/dist/sim/engine.js");
    const config={...defaultConfig1000(),width:8,height:8,initialLength:3,seed:123n,policy:"manual",mode:"endless_rerun"};
    const engine=new HamiltonEngine(config);
    for(let i=0;i<16 && !engine.terminal;i++) engine.step(1);
    const before=engine.telemetry(0);
    const rerun=engine.step(1);
    const fresh=new HamiltonEngine({...config,seed:config.seed+7919n});
    const expected=fresh.step(1);
    const worker = new Worker("/dist/sim/worker.js",{type:"module"});
    const receive=type=>new Promise((resolve,reject)=>{
      const timeout=setTimeout(()=>reject(new Error("worker reply timeout")),10000);
      worker.onmessage=event=>{ if(event.data.type===type){clearTimeout(timeout);resolve(event.data);} };
      worker.onerror=event=>{clearTimeout(timeout);reject(new Error(event.message));};
    });
    const snap=()=>{const next=receive("snapshot");worker.postMessage({type:"snapshot_request",x0:0,y0:0,vw:8,vh:8,fullGrid:true});return next;};
    const init=receive("snapshot");
    worker.postMessage({type:"init",config:{...config,mode:"finite_standard"}});
    await init;
    await new Promise(r=>setTimeout(r,300));
    worker.postMessage({type:"step",count:1000000,dir:0});
    const stopped=(await snap()).telemetry;
    await new Promise(r=>setTimeout(r,300));
    worker.postMessage({type:"step",count:1000000,dir:0});
    const idle=(await snap()).telemetry;
    worker.terminate();
    return {before,rerun,expected,stopped,idle};
  });
  console.log(JSON.stringify({rerun:{actual:result.rerun,expected:result.expected},worker:{rawTicks:result.stopped.rawTicks,tps:result.stopped.tpsMeasured,idle:result.idle.tpsMeasured}}));
  assert.equal(result.before.terminal,"collision_wall");
  assert.deepEqual(result.rerun,result.expected);
  assert.equal(result.stopped.terminal,"collision_wall");
  assert.ok(result.stopped.rawTicks>0 && result.stopped.rawTicks<10);
  assert.ok(result.stopped.tpsMeasured>0 && result.stopped.tpsMeasured<=result.stopped.rawTicks*4);
  assert.equal(result.idle.rawTicks,result.stopped.rawTicks);
  assert.equal(result.idle.tpsMeasured,0);
} finally {
  await browser?.close();
  await new Promise(resolve=>server.close(resolve));
}
