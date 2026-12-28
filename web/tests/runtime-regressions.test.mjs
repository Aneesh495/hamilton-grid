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
    send({ type: "restore_ckpt", ckpt: saved });
    assert.equal(snapshot().tpsMeasured, 0);
  } finally {
    globalThis.performance = originalPerformance;
    delete globalThis.self;
  }
});
