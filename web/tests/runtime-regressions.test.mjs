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
