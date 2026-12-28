import assert from "node:assert/strict";
import test from "node:test";
import { HamiltonEngine } from "../dist/sim/engine.js";
import { defaultConfig1000 } from "../dist/sim/types.js";

const config = (mode = "finite_standard") => ({
  ...defaultConfig1000(), width: 8, height: 8, seed: 123n,
  mode, policy: "manual", initialLength: 3, nonGrowthPickupCount: 0,
  hazardTokenCount: 0, obstaclePreset: "none",
});

test("endless rerun advances the fresh body and occupancy instead of the previous episode", () => {
  const cfg = config("endless_rerun");
  const engine = new HamiltonEngine(cfg);
  for (let i = 0; i < 16 && !engine.terminal; i++) engine.step(1);
  assert.equal(engine.terminal, "collision_wall");
  const oldBody = engine.body;
  const oldOcc = engine.occ;
  const oldCells = oldBody.toArrayTailToHead();
  const oldDeaths = engine.deaths;
  const fresh = new HamiltonEngine({ ...cfg, seed: cfg.seed + 7919n });
  const expected = fresh.step(1);
  const actual = engine.step(1);
  assert.deepEqual(actual, expected);
  const checkpoint = engine.exportCheckpoint();
  const expectedCheckpoint = fresh.exportCheckpoint();
  assert.deepEqual(checkpoint, { ...expectedCheckpoint, resets: 1, deaths: oldDeaths });
  assert.notEqual(engine.body, oldBody);
  assert.notEqual(engine.occ, oldOcc);
  assert.deepEqual(oldBody.toArrayTailToHead(), oldCells, "old episode must not be mutated");
  assert.equal(engine.occ.snakeCount, engine.body.len);
  assert.equal(engine.rawTicks, 1);
});

test("worker reports only actually executed steps and zero on terminal idle", async () => {
  let now = 0;
  let clockStep = 0;
  const messages = [];
  const originalPerformance = globalThis.performance;
  globalThis.performance = { now: () => { const current = now; now += clockStep; return current; } };
  globalThis.self = { onmessage: null, postMessage: (message) => messages.push(message) };
  try {
    await import("../dist/sim/worker.js");
    const send = (data) => globalThis.self.onmessage({ data });
    const snapshot = () => {
      send({ type: "snapshot_request", x0: 0, y0: 0, vw: 8, vh: 8, fullGrid: true });
      return messages.at(-1).telemetry;
    };
    send({ type: "init", config: config() });
    now = 300;
    send({ type: "step", count: 1_000_000, dir: 0 });
    const stopped = snapshot();
    assert.equal(stopped.terminal, "collision_wall");
    assert.ok(stopped.rawTicks > 0 && stopped.rawTicks < 10);
    assert.equal(stopped.tpsMeasured, stopped.rawTicks * 1000 / 300);
    now = 600;
    send({ type: "step", count: 1_000_000, dir: 0 });
    const idle = snapshot();
    assert.equal(idle.rawTicks, stopped.rawTicks);
    assert.equal(idle.tpsMeasured, 0, "terminal no-op must not count");
    // Snapshot-only idle also clears the previous window.
    now = 900;
    assert.equal(snapshot().tpsMeasured, 0);

    send({ type: "init", config: { ...config("endless_no_growth"), policy: "pure_cycle" } });
    now += 300;
    clockStep = 40; // The first responsiveness check observes the time ceiling.
    send({ type: "step", count: 1_000_000 });
    clockStep = 0;
    const burst = snapshot();
    assert.ok(burst.rawTicks > 0 && burst.rawTicks < 1_000_000);
    assert.ok(burst.tpsMeasured > 0 && burst.tpsMeasured <= burst.rawTicks * 4);

    // Restore starts a new clock window instead of retaining the last run's TPS.
    send({ type: "export_ckpt" });
    const saved = messages.at(-1).ckpt;
    const bad = structuredClone(saved);
    bad.freePoolCells.pop();
    send({ type: "restore_ckpt", ckpt: bad });
    assert.equal(messages.at(-1).type, "ckpt_restore_error");
    assert.equal(snapshot().rawTicks, burst.rawTicks);
    send({ type: "restore_ckpt", ckpt: saved });
    assert.equal(messages.at(-2).type, "ckpt_restored");
    assert.equal(snapshot().tpsMeasured, 0);
  } finally {
    globalThis.performance = originalPerformance;
    delete globalThis.self;
  }
});

test("dense checkpoint replacement clears sparse episode state", () => {
  const source = new HamiltonEngine(config());
  source.step(1);
  source.step(1);
  const saved = source.exportCheckpoint();
  const target = new HamiltonEngine({ ...config("infinite_arena"), topology: "infinite_chunked", width: 0, height: 0 });
  target.step(1);
  target.restoreCheckpoint(saved);
  assert.ok(target.sparseMap === null, "old sparse map survived dense restore");
  assert.ok(target.sparseBody === null, "old sparse body survived dense restore");
  assert.equal(target.sparseOccupied.size, 0);
  assert.equal(target.sparseFood, null);
  assert.deepEqual(target.exportCheckpoint(), saved);
  assert.deepEqual(target.step(1), source.step(1));
  assert.deepEqual(target.exportCheckpoint(), source.exportCheckpoint());
});

test("invalid dense checkpoint is rejected without changing the active episode", () => {
  const engine = new HamiltonEngine(config());
  engine.step(1);
  const saved = engine.exportCheckpoint();
  const cases = [
    (c) => { c.bodyTailToHead[1] = c.bodyTailToHead[0]; },
    (c) => { c.freePoolCells[0] = c.freePoolCells[1]; },
    (c) => { c.freePoolCells.pop(); },
    (c) => { c.rngWordsHex = ["0", "0", "0", "0"]; },
    (c) => { c.rawTicks++; },
  ];
  for (const mutate of cases) {
    const bad = structuredClone(saved);
    mutate(bad);
    assert.throws(() => engine.restoreCheckpoint(bad), /checkpoint/i);
    assert.deepEqual(engine.exportCheckpoint(), saved);
  }
  const control = new HamiltonEngine(config());
  control.restoreCheckpoint(saved);
  assert.deepEqual(engine.step(1), control.step(1));
  assert.deepEqual(engine.exportCheckpoint(), control.exportCheckpoint());
});

test("finite checkpoint continuation agrees across all three RNGs and four modes", () => {
let tested=0,steps=0;
  for(const size of [4,8,12]) for(const mode of ["finite_standard","endless_rerun","endless_no_growth","total_token_avoid"]) for(const rngKind of ["splitmix64","pcg32","xoroshiro256pp"]) {
   const cfg={...defaultConfig1000(),width:size,height:size,mode,rngKind,seed:132n,initialLength:3,policy:"pure_cycle",obstaclePreset:"none",nonGrowthPickupCount:mode==="endless_no_growth"?2:0,hazardTokenCount:0};
   const src=new HamiltonEngine(cfg);
   for(let i=0;i<180;i++) {
    if(i%17===0) {
     const saved=src.exportCheckpoint();
     const target=new HamiltonEngine({...cfg,width:0,height:0,topology:"infinite_chunked",mode:"infinite_arena"});
     target.restoreCheckpoint(saved);
     assert.deepEqual(target.exportCheckpoint(),saved);
     const a=src.step(),b=target.step();
     assert.deepEqual(b,a);
     assert.deepEqual(target.exportCheckpoint(),src.exportCheckpoint());
     tested++;steps++;
    } else {src.step();steps++;}
   }
  }
  assert.equal(tested, 396);
  assert.equal(steps, 6480);
});


test("worker snapshot identifies the exact processed input, not merely the next frame", async () => {
  const messages = [];
  globalThis.self = {onmessage: null, postMessage: message => messages.push(message)};
  try {
    await import("../dist/sim/worker.js?input-ack");
    const send = data => globalThis.self.onmessage({data});
    const snap = requestId => {
      send({type:"snapshot_request",requestId,x0:0,y0:0,vw:8,vh:8,fullGrid:true});
      return messages.at(-1);
    };
    send({type:"init",config:config(),requestId:1});
    assert.equal(messages.at(-1).requestId,1,"initial snapshot must acknowledge its own request");
    assert.equal(messages.at(-1).inputAck,null);
    const prior=snap(2);
    send({type:"step",count:1,dir:1,inputSeq:7});
    const applied=snap(3);
    assert.equal(applied.requestId,3);
    assert.deepEqual(applied.inputAck,{seq:7,status:"applied",rawTicks:1,resets:0});
    assert.equal(prior.inputAck,null,"old snapshot cannot acknowledge future input");
    send({type:"step",count:1,dir:3,inputSeq:8});
    assert.equal(snap(4).inputAck.status,"rejected","reverse direction was not applied");
    send({type:"start_action_replay",actions:"R"});
    send({type:"step",count:1,dir:0,inputSeq:9});
    assert.equal(snap(5).inputAck.status,"replay","replay overriding a direction is not an applied manual action");
    send({type:"step",count:100,dir:0});
    assert.ok(snap(6).telemetry.terminal);
    send({type:"step",count:1,dir:1,inputSeq:10});
    assert.equal(snap(7).inputAck.status,"no_step","terminal idle cannot acknowledge an applied input");
    send({type:"init",config:config(),requestId:8});
    assert.equal(messages.at(-1).inputAck,null,"restart clears old acknowledgement");
  } finally {
    delete globalThis.self;
  }
});


test("frame exchange correlates acknowledgement, superseded input and lifecycle", async () => {
  const {FrameExchange}=await import("../dist/ui/frame_exchange.js");
  const x=new FrameExchange();
  const first=x.beginLifecycle();
  assert.equal(x.reserve(),null);
  assert.equal(x.receive(first+1),false,"unrelated snapshot cannot unlock worker");
  assert.equal(x.receive(first),true);
  x.queueInput(100,1);
  const req=x.reserve();
  const input=x.takeInput();
  assert.ok(input);
  assert.equal(x.observeDraw(null,110),false);
  assert.equal(x.latencyMs,null);
  assert.equal(x.reserve(),null);
  assert.equal(x.receive(req),true);
  const ack={seq:input.seq,status:"applied",rawTicks:1,resets:0};
  assert.equal(x.observeDraw(ack,128),true);
  assert.equal(x.latencyMs,28);
  assert.equal(x.observeDraw(ack,150),false,"same drawn frame cannot be counted twice");

  x.queueInput(200,0);
  x.queueInput(201,1);
  const a=x.reserve(), chosen=x.takeInput();
  assert.equal(chosen.dir,1);
  assert.equal(chosen.startedAt,201);
  x.queueInput(204,2);
  assert.equal(x.receive(a),true);
  assert.equal(x.observeDraw({seq:chosen.seq,status:"applied",rawTicks:2,resets:0},210),false);
  assert.equal(x.latencyMs,null);
  assert.equal(x.status,"pending");
  const b=x.reserve(), second=x.takeInput();
  assert.equal(x.receive(b),true);
  assert.equal(x.observeDraw({seq:second.seq,status:"rejected",rawTicks:3,resets:0},220),true);
  assert.equal(x.status,"rejected");
  assert.equal(x.latencyMs,null);
  const old=x.reserve();
  const lifecycle=x.beginLifecycle();
  assert.equal(x.receive(old),false,"restart must not accept an earlier episode snapshot");
  assert.equal(x.reserve(),null);
  assert.equal(x.receive(lifecycle),true);
  assert.equal(x.status,"idle");
});

test("real controller frame loop bounds worker queue and samples only a drawn acknowledged snapshot", async () => {
  const savedWindow=globalThis.window, savedRAF=globalThis.requestAnimationFrame, savedPerf=globalThis.performance;
  let now=100;
  globalThis.window={addEventListener(){}};
  globalThis.requestAnimationFrame=()=>0;
  globalThis.performance={now:()=>now};
  try {
    const {HamiltonApp}=await import("../dist/ui/app.js");
    const {FrameExchange}=await import("../dist/ui/frame_exchange.js");
    const app=Object.create(HamiltonApp.prototype);
    const posted=[],drawn=[];
    const prior={inputAck:null,requestId:0};
    Object.assign(app,{exchange:new FrameExchange(), config:config(), running:true,stepsPerFrame:250,
      viewMinX:0,viewMinY:0,viewMaxX:8,viewMaxY:8,fpsCounterFrames:0,
      fpsWindowStart:100,measuredFps:60,fpsCounterSnapshots:0,lastDrawnRequestId:undefined,measuredSnapshotFps:0,latestSnap:prior,
      postWorker:req=>posted.push(req),drawFrame:snap=>drawn.push(snap),updateLatencyHud:()=>{}});
    app.exchange.queueInput(100,1);
    now=101;
    app.frameLoop(now);
    assert.deepEqual(posted.map(r=>r.type),["step","snapshot_request"]);
    assert.equal(posted[0].count,1,"manual input is measured on a single step, not a bulk batch");
    assert.equal(app.exchange.latencyMs,null);
    for(let i=0;i<100;i++){now++;app.frameLoop(now);}
    assert.equal(posted.length,2,"no queued auto steps while one snapshot is outstanding");
    assert.equal(app.fpsCounterSnapshots,1,"100 repeated RAFs count one identified snapshot");
    app.handleWorkerMessage({type:"snapshot",requestId:999,inputAck:{seq:posted[0].inputSeq,status:"applied"}});
    assert.equal(app.latestSnap,prior);
    const id=posted[1].requestId;
    assert.equal(app.exchange.receive(id),true);
    const actual={requestId:id,inputAck:{seq:posted[0].inputSeq,status:"applied",rawTicks:1,resets:0}};
    app.latestSnap=actual;
    now=220;app.frameLoop(now);
    assert.equal(drawn.at(-1),actual);
    assert.equal(app.fpsCounterSnapshots,2,"newly drawn request is counted exactly once");
    assert.equal(app.exchange.latencyMs,120);
    assert.equal(posted.length,4);
    assert.equal(posted[2].count,250,"ordinary watch stepping resumes after acknowledgement");
  } finally {
    globalThis.window=savedWindow;
    globalThis.requestAnimationFrame=savedRAF;
    globalThis.performance=savedPerf;
  }
});

test("actual WebGL controller uploads immutable snapshot once across 100 draws", async () => {
  const savedWindow=globalThis.window;
  globalThis.window={addEventListener(){}};
  try {
    const {HamiltonApp}=await import("../dist/ui/app.js");
    const app=Object.create(HamiltonApp.prototype);
    const uploads=[],renders=[];
    Object.assign(app,{config:config(),themeId:"midnight",baseCanvas:{width:640,height:480},
      overlayCanvas:{getContext:()=>null},glRenderer:{uploadGrid:(...args)=>uploads.push(args),
        render:(...args)=>renders.push(args)},viewMinX:0,viewMinY:0,viewMaxX:8,viewMaxY:8});
    const snapshot=requestId=>({requestId,gridW:8,gridH:8,viewX0:0,viewY0:0,
      kinds:new Uint8Array(64),heat:new Uint8Array(64)});
    const a=snapshot(1);
    for(let i=0;i<100;i++) app.drawFrame(a,i/60);
    assert.equal(uploads.length,1,"unchanged snapshot must not reupload both texture planes");
    assert.equal(renders.length,100,"animation and viewport redraw must continue");
    const b=snapshot(2);
    app.drawFrame(b,2);
    assert.equal(uploads.length,2);
    const unknown=snapshot(undefined);
    app.drawFrame(unknown,3);
    app.drawFrame(unknown,4);
    assert.equal(uploads.length,4,"unknown identity must never reuse texture contents");
    app.updateFrameRateHud=()=>{};
    app.resetFrameMetrics();
    assert.equal(app.lastUploadedRequestId,undefined);
    assert.equal(app.lastDrawnRequestId,undefined);
    assert.equal(app.measuredSnapshotFps,0);
    app.drawFrame(b,5);
    assert.equal(uploads.length,5,"lifecycle reset cannot reuse previous texture");
  } finally {globalThis.window=savedWindow;}
});

test("dense heat counters saturate instead of wrapping after repeated head visits", async () => {
  const {DenseOccupancy}=await import("../dist/sim/occupancy.js");
  const Head=2; // CellKind.Head is a compile-time const enum.
  const occ=new DenseOccupancy(4,4);
  occ.markSnake(0,Head);
  // Seed the last representable count without billions of synthetic visits.
  occ.heatmap[0]=0xffffffff;
  occ.maxHeat=0xffffffff;
  occ.markSnake(0,Head);
  assert.equal(occ.heatmap[0],0xffffffff,"visited cell must not become cold after counter overflow");
  assert.equal(occ.maxHeat,0xffffffff,"normalization maximum remains representable");
});

test("adaptive heat encoding matches full reference bytes and bounds sparse work", async () => {
  const {DenseOccupancy}=await import("../dist/sim/occupancy.js");
  const Head=2; // CellKind.Head is a compile-time const enum.
  const reference=occ=>{
    const heat=new Uint8Array(occ.totalCells);
    const scale=255/Math.log1p(Math.max(1,occ.maxHeat));
    for(let i=0;i<heat.length;i++){
      const v=occ.heatAt(i);
      if(v>0)heat[i]=Math.min(255,(Math.log1p(v)*scale)|0);
    }
    return heat;
  };
  const sparse=new DenseOccupancy(1000,1000);
  assert.equal(sparse.encodeHeatPlane().scannedCells,0);
  for(let i=0;i<1024;i++){
    const cell=(i*773)%sparse.totalCells;
    for(let n=0;n<=i%7;n++)sparse.markSnake(cell,Head);
  }
  const sample=sparse.encodeHeatPlane();
  assert.equal(sample.mode,"sparse");
  assert.equal(sample.scannedCells,1024);
  assert.deepEqual(sample.heat,reference(sparse));
  const oldMs=[],newMs=[];
  for(let i=0;i<8;i++){
    const t0=performance.now(), old=reference(sparse),t1=performance.now(), next=sparse.encodeHeatPlane(),t2=performance.now();
    assert.deepEqual(next.heat,old);
    oldMs.push(t1-t0);newMs.push(t2-t1);
  }
  const median=xs=>[...xs].sort((a,b)=>a-b)[Math.floor(xs.length/2)];
  console.log("HEAT PLANE PROFILE "+JSON.stringify({cells:sparse.totalCells,visited:1024,
    referenceScans:sparse.totalCells,indexedScans:sample.scannedCells,referenceMs:median(oldMs),indexedMs:median(newMs)}));
  const dense=new DenseOccupancy(128,128);
  const initialBytes=dense.byteSize();
  for(let i=0;i<2100;i++)dense.markSnake(i,Head);
  const plane=dense.encodeHeatPlane();
  assert.equal(plane.mode,"dense");
  assert.equal(plane.scannedCells,dense.totalCells);
  assert.deepEqual(plane.heat,reference(dense));
  assert.ok(dense.byteSize()<initialBytes,"dense fallback releases sparse index memory");
  const fresh=new DenseOccupancy(128,128);
  assert.equal(fresh.encodeHeatPlane().scannedCells,0,"new episode begins with fresh index");
});

// Independent coordinate formula and literal native hazard placement fixture.
test("certified browser perimeter avoids all tokens and survives checkpoint restore", async () => {
  const { TsOracleSim } = await import("../dist/sim/oracle.js");
  const expectedHazards = [218,834,578,858,594,590,602,850,454,470,722,90,854,586,202,582,70,846,730,462,74,450,338,466,838,78,82,322];
  for (const [w,h,len,seed,count] of [[8,8,24,71n,120],[9,7,6,71n,120],[16,12,32,71n,120],[32,32,10,20261213n,28],[64,64,16,71n,120]]) {
    const cfg={...defaultConfig1000(),width:w,height:h,mode:"total_token_avoid",policy:"token_avoid_certified",
      initialLength:len,seed,growthPerFood:0,nonGrowthPickupCount:0,hazardTokenCount:count};
    const engine=new HamiltonEngine(cfg);
    const perimeter=2*(w+h)-4;
    function literalAt(position) {
      const i=position%perimeter;
      if(i<w)return i;
      if(i<w+h-1)return (i-w+1)*w+w-1;
      if(i<2*w+h-2)return (h-1)*w+w-2-(i-(w+h-1));
      return (perimeter-i)*w;
    }
    assert.deepEqual(engine.body.toArrayTailToHead(),Array.from({length:len},(_,i)=>literalAt(i)));
    if(w===32)assert.deepEqual(engine.hazards,expectedHazards);
    const certificate=engine.certificateInfo(),routeInfo=certificate.avoidance;
    if(w===9&&h===7)assert.equal(certificate.valid,false,"odd bounded board has no full Hamiltonian cycle");
    assert.ok(routeInfo?.valid,"must certify actual oriented perimeter, not general board cycle");
    assert.equal(routeInfo.routeCells,perimeter);
    const hazards=[...engine.hazards],oracle=new TsOracleSim(engine);
    for(let i=0;i<perimeter*8;i++){
      const out=engine.step();
      assert.equal(out.terminal,null);
      assert.equal(out.ateFood,false);assert.equal(out.atePickup,false);
      assert.equal(engine.body.head(),literalAt(len+i));
      assert.equal(oracle.stepObserved(out.dir,null),null);
      assert.equal(oracle.verifyMatches(engine),null);
      if(i%31===0)assert.deepEqual(engine.body.toArrayTailToHead(),Array.from({length:len},(_,j)=>literalAt(i+1+j)));
    }
    assert.deepEqual(engine.hazards,hazards);
    assert.equal(engine.score,0);assert.equal(engine.deaths,0);assert.equal(engine.resets,0);
    const ckpt=engine.exportCheckpoint(),restored=new HamiltonEngine(cfg);
    restored.restoreCheckpoint(ckpt);
    assert.ok(restored.certificateInfo().avoidance.valid);
    for(let i=0;i<perimeter;i++)assert.deepEqual(restored.step(),engine.step());
    assert.deepEqual(restored.exportCheckpoint(),engine.exportCheckpoint());
    console.log("browser perimeter",w,h,len,perimeter,"oracle ticks",perimeter*8,"zero contacts");
  }
  // A valid general game checkpoint with a hazard relocated onto the ring
  // is not a valid avoidance certificate. Do not conflate the two.
  const cfg={...defaultConfig1000(),width:32,height:32,mode:"total_token_avoid",policy:"token_avoid_certified",
      initialLength:10,growthPerFood:0,nonGrowthPickupCount:0,hazardTokenCount:28};
  const e=new HamiltonEngine(cfg),bad=e.exportCheckpoint(),freeIndex=bad.freePoolCells.indexOf(15);
  assert.ok(freeIndex>=0);
  [bad.hazards[0],bad.freePoolCells[freeIndex]]=[bad.freePoolCells[freeIndex],bad.hazards[0]];
  e.restoreCheckpoint(bad);
  assert.equal(e.certificateInfo().avoidance.valid,false);
});


test("worker certifies each immutable cycle lifecycle once, but revalidates avoidance", async () => {
  const { CycleTable } = await import("../dist/sim/cycle.js");
  const original = CycleTable.prototype.verifyCertificate;
  let calls=0;
  CycleTable.prototype.verifyCertificate=function(){calls++;return original.call(this);};
  const messages=[];
  globalThis.self={onmessage:null,postMessage: message=>messages.push(message)};
  try {
    await import("../dist/sim/worker.js?certificate-lifecycle");
    const send=data=>globalThis.self.onmessage({data});
    const snap=(full=true)=>{send({type:"snapshot_request",x0:0,y0:0,vw:32,vh:32,fullGrid:full});return messages.at(-1);};
    const cfg={...defaultConfig1000(),width:32,height:32,mode:"total_token_avoid",policy:"token_avoid_certified",
      initialLength:10,growthPerFood:0,nonGrowthPickupCount:0,hazardTokenCount:28};
    send({type:"init",config:cfg});
    const initial=messages.at(-1);
    const digest=initial.cert.digestHex;
    assert.equal(calls,1);
    for(let i=0;i<10;i++){
      send({type:"step",count:5});
      const row=snap(i%2===0);
      assert.equal(row.cert.digestHex,digest);
      assert.equal(row.cert.avoidance.valid,true);
    }
    assert.equal(calls,1,"static million-cell-style verification must not repeat on every snapshot");
    assert.equal(initial.phaseProfile.staticCacheHit,false);
    assert.equal(initial.phaseProfile.staticCycleCellsVerified,1024);
    assert.equal(snap().phaseProfile.staticCacheHit,true);
    assert.equal(snap().phaseProfile.staticCycleCellsVerified,0);
    initial.cert.errors.push("forged snapshot error");
    assert.deepEqual(snap().cert.errors,[],"snapshot mutation must not poison the static cache");
    send({type:"export_ckpt"});
    const saved=messages.at(-1).ckpt,freeIndex=saved.freePoolCells.indexOf(15);
    // Use a free perimeter cell, even if cell 15 is now part of the body.
    const ringFree=saved.freePoolCells.findIndex(c=>c%32===0||c%32===31||c<32||c>=31*32);
    assert.ok(ringFree>=0);
    const index=freeIndex>=0?freeIndex:ringFree;
    [saved.hazards[0],saved.freePoolCells[index]]=[saved.freePoolCells[index],saved.hazards[0]];
    send({type:"restore_ckpt",ckpt:saved});
    const restored=messages.at(-1);
    assert.equal(restored.type,"snapshot");
    assert.equal(calls,2,"restored cycle is independently rechecked");
    assert.equal(restored.cert.digestHex,digest);
    assert.equal(restored.cert.avoidance.valid,false,"dynamic invalid state cannot inherit the prior certificate");
    send({type:"set_policy",policy:"manual"});
    assert.equal(snap().cert.avoidance,undefined);
    assert.equal(calls,2);
    send({type:"init",config:{...cfg,width:9,height:7,initialLength:6}});
    assert.equal(messages.at(-1).cert.valid,false,"odd bounded board must not inherit previous full cycle");
    assert.equal(calls,2);
    // Public independent verification is not memoized; it detects mutation.
    const direct=CycleTable.build(8,8,false,"comb_horizontal");
    assert.equal(direct.verifyCertificate().valid,true);
    direct.cycle[1]=direct.cycle[0];
    assert.equal(direct.verifyCertificate().valid,false);
  } finally {
    CycleTable.prototype.verifyCertificate=original;
    delete globalThis.self;
  }
});


test("million-cell worker records actual cold and warm certificate phases", async () => {
  const messages=[];
  globalThis.self={onmessage:null,postMessage: message=>messages.push(message)};
  try{
    await import("../dist/sim/worker.js?million-cert-profile");
    const send=data=>globalThis.self.onmessage({data});
    send({type:"init",config:defaultConfig1000()});
    const cold=messages.at(-1);
    assert.equal(cold.phaseProfile.staticCycleCellsVerified,1_000_000);
    assert.ok(!cold.phaseProfile.staticCacheHit);
    const warm=[];
    for(let i=0;i<8;i++){
      send({type:"step",count:10});
      send({type:"snapshot_request",x0:0,y0:0,vw:32,vh:32,fullGrid:i%2===0});
      const row=messages.at(-1);
      assert.equal(row.cert.digestHex,cold.cert.digestHex);
      assert.equal(row.phaseProfile.staticCycleCellsVerified,0);
      assert.equal(row.phaseProfile.staticCacheHit,true);
      warm.push(row.phaseProfile);
    }
    const median=key=>warm.map(p=>p[key]).sort((a,b)=>a-b)[Math.floor(warm.length/2)];
    console.log(JSON.stringify({format:"hamilton-grid-native-worker-phase-v1",cells:1_000_000,
      coldStaticMs:cold.phaseProfile.staticCertificateMs,warmStaticMedianMs:median("staticCertificateMs"),
      warmCertificateMedianMs:median("certificateMs"),warmTelemetryMedianMs:median("telemetryMs"),
      warmPayloadMedianMs:median("payloadMs"),warmBuildMedianMs:median("buildMs"),cachedSamples:warm.length,
      noTransferOrDraw:true}));
  }finally{delete globalThis.self;}
});


test("public browser certificate rejects corrupted derived tables", async () => {
  const {CycleTable}=await import("../dist/sim/cycle.js");
  const table=CycleTable.build(8,8,false,"comb_horizontal"),raw=table.cycle;
  assert.equal(table.verifyCertificate().valid,true);
  // Geometry is unchanged but rank and turn tables are part of the usable proof.
  const oldRank=table.rank[raw[2]];
  table.rank[raw[2]]=oldRank+1;
  const rankAccepted=table.verifyCertificate().valid;
  table.rank[raw[2]]=oldRank;
  const oldDir=table.nextDir[raw[3]];
  table.nextDir[raw[3]]=(oldDir+1)%4;
  const dirAccepted=table.verifyCertificate().valid;
  table.nextDir[raw[3]]=oldDir;
  assert.deepEqual([rankAccepted,dirAccepted],[false,false],"derived table corruption cannot certify navigation");
  assert.equal(table.verifyCertificate().valid,true);
  assert.equal(table.verifyCertificate().rankConsistent,true);
  assert.equal(table.verifyCertificate().dirTableConsistent,true);
});

test("public browser certificate rejects malformed supplied sequence without throwing", async () => {
  const {CycleTable}=await import("../dist/sim/cycle.js");
  const raw=CycleTable.build(8,8,false,"comb_horizontal").cycle;
  const independentDigest=(xs)=>{let h=0xcbf29ce484222325n;for(const x of xs)h=BigInt.asUintN(64,(h^BigInt(x))*0x1000000001b3n);return h.toString(16).padStart(16,"0");};
  for(const sequence of [raw.slice(0,63),Uint32Array.from([...raw,0]),Uint32Array.of(),Uint32Array.from([...raw.slice(0,63),64])]){
    const invalid=CycleTable.fromCycleArray(8,8,false,"comb_horizontal",sequence).verifyCertificate();
    assert.equal(invalid.valid,false);
    assert.equal(invalid.isBijective,false);
    assert.equal(invalid.solvability,"heuristic_search_only");
    assert.equal(invalid.digestHex,independentDigest(sequence),"digest must cover exactly supplied cells");
    assert.ok(invalid.errors.length>0);
  }
  const degenerate=CycleTable.fromCycleArray(1,2,false,"comb_horizontal",Uint32Array.of(0,1)).verifyCertificate();
  assert.equal(degenerate.valid,false);
  assert.equal(degenerate.digestHex,"0000000000000000");
});


test("worker stamps the actual transferable snapshot after construction on its monotonic epoch", async () => {
  const savedPerf=globalThis.performance;
  let now=100;
  globalThis.performance={timeOrigin:1700000000000,now:()=>now++};
  const messages=[];
  globalThis.self={onmessage:null,postMessage:(message,transfer)=>messages.push({message,transfer,posted:now})};
  try{
    await import("../dist/sim/worker.js?post-phase");
    const send=data=>globalThis.self.onmessage({data});
    send({type:"init",config:config(),requestId:1});
    send({type:"snapshot_request",requestId:2,x0:0,y0:0,vw:8,vh:8,fullGrid:true});
    for(const row of messages){
      const snap=row.message;
      assert.equal(snap.type,"snapshot");
      assert.equal(snap.postedEpochMs,globalThis.performance.timeOrigin+row.posted-1);
      assert.deepEqual(row.transfer,[snap.kinds.buffer,snap.heat.buffer]);
      assert.equal(snap.kinds.byteLength,64);
      assert.equal(snap.heat.byteLength,64);
      assert.ok(snap.phaseProfile.buildMs>=0);
    }
    assert.equal(messages.length,2);
    assert.ok(messages[1].message.postedEpochMs>messages[0].message.postedEpochMs);
  }finally{
    globalThis.performance=savedPerf;
    delete globalThis.self;
  }
});

test("minimap retains the immutable raster only while the viewport rectangle changes", async () => {
  const {MacroMinimap}=await import("../dist/render/mipmap_renderer.js");
  const {THEMES}=await import("../dist/render/palette.js");
  const images=[],rects=[];
  const context={
    createImageData:(width,height)=>({width,height,data:new Uint8ClampedArray(width*height*4)}),
    putImageData:image=>images.push(Array.from(image.data)),
    strokeRect:(...args)=>rects.push(args),
  };
  const canvas={width:4,height:3,getContext:()=>context};
  const minimap=new MacroMinimap(canvas);
  let reads=0;
  const counted=values=>new Proxy(values,{get(target,key){if(typeof key==="string"&&/^[0-9]+$/.test(key))reads++;return target[key];}});
  const source=new Uint8Array(64);source[2]=2;source[63]=4;
  const kinds=counted(source), heat=counted(new Uint8Array(64).fill(100));
  const render=(id,view=0,show=true,palette=THEMES.obsidian,k=kinds,h=heat)=>
    minimap.render(8,8,0,0,8,8,k,h,view,view,view+4,view+4,show,palette,id);
  render(1);
  const first=reads;
  assert.ok(first>0);
  render(1,2);
  assert.equal(reads,first,"same tagged snapshot redraw must not sample any cells");
  assert.deepEqual(images[0],images[1],"base raster stays pixel-identical");
  assert.notDeepEqual(rects[0],rects[1],"viewport stroke must still follow pan");
  render(1,2,false);
  assert.ok(reads>first);assert.notDeepEqual(images[1],images[2],"heat toggle invalidates raster");
  const afterHeat=reads;
  render(1,2,false,THEMES.solaris);
  assert.ok(reads>afterHeat);assert.notDeepEqual(images[2],images[3],"palette invalidates raster");
  const afterPalette=reads;
  render(2,2,false,THEMES.solaris,counted(new Uint8Array(64)),heat);
  assert.ok(reads>afterPalette);
  const fresh=reads;
  render(undefined,2,false,THEMES.solaris);
  const firstUntagged=reads;
  render(undefined,2,false,THEMES.solaris);
  assert.ok(firstUntagged>fresh&&reads>firstUntagged);
  assert.deepEqual(images.at(-1),images.at(-2),"untagged draws preserve pixels without reuse");
  const beforeResize=reads;
  canvas.width=5;
  render(3);
  assert.equal(images.at(-1).length,5*3*4);
  assert.ok(reads>beforeResize);
});

test("million-cell minimap reuses sampled raster over ten warm viewport redraws", async () => {
  const {MacroMinimap}=await import("../dist/render/mipmap_renderer.js");
  const {THEMES}=await import("../dist/render/palette.js");
  let reads=0,images=0,strokes=0;
  const counted=values=>new Proxy(values,{get(target,key){
    if(typeof key==="string"&&/^[0-9]+$/.test(key))reads++;
    return target[key];
  }});
  const kinds=counted(new Uint8Array(1000000));
  const heat=counted(new Uint8Array(1000000));
  const ctx={
    createImageData:(width,height)=>({width,height,data:new Uint8ClampedArray(width*height*4)}),
    putImageData:()=>{images++;},strokeRect:()=>{strokes++;},
  };
  const m=new MacroMinimap({width:240,height:240,getContext:()=>ctx});
  const render=offset=>m.render(1000,1000,0,0,1000,1000,kinds,heat,
    offset,offset,offset+100,offset+100,true,THEMES.obsidian,18);
  render(0);
  const cold=reads;
  assert.ok(cold>100000);
  for(let i=1;i<=10;i++)render(i);
  assert.equal(reads,cold);
  assert.equal(images,11);
  assert.equal(strokes,11);
  console.log("Minimap sampled-plane reads: "+cold+" cold, "+(reads-cold)+" across ten warm redraws; 11 viewport strokes");
});
