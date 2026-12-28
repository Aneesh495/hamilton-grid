// Dedicated Simulation Web Worker for off-main-thread 1000x1000 stepping,
// mipmap generation, dense tail-traffic replay, and Transferable GPU snapshots.

import { HamiltonEngine } from "./engine.js";
import type { CycleTable } from "./cycle.js";
import {
  charToDir,
  CycleCertificateInfo,
  defaultConfig1000,
  Dir,
  ShortcutArc,
  SimCheckpointJson,
  SimConfig,
  SimTelemetry,
} from "./types.js";

export type WorkerRequest =
  | { type: "init"; config: SimConfig; requestId?: number | undefined }
  | { type: "step"; count: number; dir?: Dir | undefined; inputSeq?: number }
  | { type: "set_policy"; policy: SimConfig["policy"] }
  | { type: "snapshot_request"; x0: number; y0: number; vw: number; vh: number; fullGrid: boolean; requestId?: number | undefined }
  | { type: "export_ckpt" }
  | { type: "restore_ckpt"; ckpt: SimCheckpointJson; requestId?: number | undefined }
  | { type: "start_action_replay"; actions: string };

export interface InputAck {
  seq: number;
  status: "applied" | "rejected" | "replay" | "no_step";
  rawTicks: number;
  resets: number;
}

export interface WorkerSnapshotPayload {
  requestId?: number | undefined;
  inputAck: InputAck | null;
  type: "snapshot";
  telemetry: SimTelemetry;
  cert: CycleCertificateInfo;
  recentArcs: ShortcutArc[];
  gridW: number;
  gridH: number;
  isFullGrid: boolean;
  viewX0: number;
  viewY0: number;
  kinds: Uint8Array;
  heat: Uint8Array;
  cycleSample: Array<[number, number]>;
  heatProfile?: { mode: "sparse" | "dense"; scannedCells: number; encodeMs: number };
  // Epoch-referenced monotonic time immediately before posting the transferable planes.
  // A receiver's difference includes scheduling/dispatch, not pure transfer time.
  postedEpochMs?: number;
  // Worker-side construction timings exclude message transfer and drawing.
  phaseProfile: {
    staticCacheHit: boolean; staticCycleCellsVerified: number;
    staticCertificateMs: number; certificateMs: number; telemetryMs: number;
    payloadMs: number; buildMs: number;
  };
}

let engine = new HamiltonEngine(defaultConfig1000());
let replayQueue: Dir[] = [];
let replayIdx = 0;
let lastInputAck: InputAck | null = null;
let cachedCycle: CycleTable | null = null;
let cachedStatic: CycleCertificateInfo | null = null;

let tpsWindowStart = performance.now();
let tpsWindowTicks = 0;
let measuredTps = 0;

function resetTps(): void {
  tpsWindowStart = performance.now();
  tpsWindowTicks = 0;
  measuredTps = 0;
}

function refreshTps(): void {
  const now = performance.now();
  const dt = now - tpsWindowStart;
  if (dt >= 250) {
    measuredTps = (tpsWindowTicks * 1000) / dt;
    tpsWindowStart = now;
    tpsWindowTicks = 0;
  }
}

function sampleCycleViewport(x0: number, y0: number, vw: number, vh: number): Array<[number, number]> {
  if (engine.config.mode === "total_token_avoid" && engine.config.policy === "token_avoid_certified") {
    const ring = engine.activeAvoidanceRoute();
    if (!ring || vw > 45 || vh > 45) return [];
    const width = engine.config.width;
    return ring.flatMap((cell, index): Array<[number, number]> => {
      const x = cell % width, y = Math.floor(cell / width);
      return x >= x0 && y >= y0 && x <= x0 + vw && y <= y0 + vh
        ? [[cell, ring[(index + 1) % ring.length]]] : [];
    });
  }
  const cyc = engine.cycle;
  if (!cyc) return [];
  // When zoomed in to <= 45x45 cells, emit local Hamiltonian cycle path around viewport
  if (vw > 45 || vh > 45) return [];
  const out: Array<[number, number]> = [];
  const w = cyc.width;
  const h = cyc.height;
  const xEnd = Math.min(w - 1, x0 + vw);
  const yEnd = Math.min(h - 1, y0 + vh);
  for (let y = Math.max(0, y0); y <= yEnd; y++) {
    for (let x = Math.max(0, x0); x <= xEnd; x++) {
      const c = y * w + x;
      const nc = cyc.nextCell(c);
      out.push([c, nc]);
    }
  }
  return out;
}

function buildSnapshot(x0: number, y0: number, vw: number, vh: number, fullGrid: boolean, requestId?: number): WorkerSnapshotPayload {
  const started = performance.now();
  refreshTps();
  const certStarted = performance.now();
  // Worker messages cannot mutate a CycleTable in place. Init, rerun and
  // restore construct new tables; identity therefore invalidates this
  // worker-local cache. Public CycleTable verification stays uncached.
  const cycle = engine.cycle;
  const staticCacheHit = cycle !== null && cachedCycle === cycle && cachedStatic !== null;
  if (!staticCacheHit) {
    cachedCycle = cycle;
    cachedStatic = engine.staticCycleCertificateInfo();
  }
  const staticCertificateMs = performance.now() - certStarted;
  const cert: CycleCertificateInfo = { ...cachedStatic!, errors: [...cachedStatic!.errors] };
  // Never cache dynamic safety, body or token state.
  const avoidance = engine.avoidanceCertificateInfo();
  if (avoidance !== undefined) cert.avoidance = avoidance;
  const certEnded = performance.now();
  const tel = engine.telemetry(measuredTps);
  const payloadStarted = performance.now();
  const phaseProfile = (): WorkerSnapshotPayload["phaseProfile"] => ({
    staticCacheHit,
    staticCycleCellsVerified: !staticCacheHit && cycle ? cycle.totalCells : 0,
    staticCertificateMs,
    certificateMs: certEnded - certStarted,
    telemetryMs: payloadStarted - certEnded,
    payloadMs: performance.now() - payloadStarted,
    buildMs: performance.now() - started,
  });

  if (fullGrid && engine.occ) {
    const occ = engine.occ;
    const kindsCopy = new Uint8Array(occ.kinds);
    const heatStart = performance.now();
    const encoded = occ.encodeHeatPlane();
    const heatProfile = { mode: encoded.mode, scannedCells: encoded.scannedCells, encodeMs: performance.now() - heatStart };
    return {
      type: "snapshot",
      requestId,
      inputAck: lastInputAck,
      telemetry: tel,
      cert,
      recentArcs: [...engine.recentArcs],
      gridW: occ.width,
      gridH: occ.height,
      isFullGrid: true,
      viewX0: 0,
      viewY0: 0,
      kinds: kindsCopy,
      heat: encoded.heat,
      heatProfile,
      cycleSample: [],
      phaseProfile: phaseProfile(),
    };
  }

  const vp = engine.extractViewportWindow(x0, y0, vw, vh);
  return {
    type: "snapshot",
    requestId,
    inputAck: lastInputAck,
    telemetry: tel,
    cert,
    recentArcs: [...engine.recentArcs],
    gridW: vp.width,
    gridH: vp.height,
    isFullGrid: false,
    viewX0: x0,
    viewY0: y0,
    kinds: vp.kinds,
    heat: vp.heat,
    cycleSample: sampleCycleViewport(x0, y0, vw, vh),
    phaseProfile: phaseProfile(),
  };
}

const ctx = self as unknown as {
  onmessage: ((ev: MessageEvent<WorkerRequest>) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
};

function postSnapshot(snap: WorkerSnapshotPayload): void {
  if (Number.isFinite(performance.timeOrigin)) {
    snap.postedEpochMs = performance.timeOrigin + performance.now();
  }
  ctx.postMessage(snap, [snap.kinds.buffer, snap.heat.buffer]);
}

ctx.onmessage = (ev: MessageEvent<WorkerRequest>) => {
  const msg = ev.data;
  switch (msg.type) {
    case "init": {
      replayQueue = [];
      replayIdx = 0;
      lastInputAck = null;
      engine = new HamiltonEngine({
        ...msg.config,
        seed: typeof msg.config.seed === "bigint" ? msg.config.seed : BigInt(msg.config.seed),
      });
      resetTps();
      const snap = buildSnapshot(0, 0, Math.min(80, msg.config.width || 80), Math.min(60, msg.config.height || 60), msg.config.width > 0 && msg.config.width <= 1000, msg.requestId);
      postSnapshot(snap);
      break;
    }

    case "set_policy": {
      engine.config.policy = msg.policy;
      break;
    }

    case "step": {
      const steps = Math.max(1, msg.count | 0);
      const tBefore = performance.now();
      let executed = 0;
      let inputStatus: InputAck["status"] = "no_step";
      let ackRawTicks = engine.rawTicks;
      let ackResets = engine.resets;
      for (let i = 0; i < steps; i++) {
        if (engine.terminal !== null && engine.config.mode !== "endless_rerun") break;
        const before = engine.rawTicks;
        const priorResets = engine.resets;
        const fromReplay = replayIdx < replayQueue.length;
        const outcome = engine.step(fromReplay ? replayQueue[replayIdx] : msg.dir);
        // Raw ticks are per episode and restart from zero on rerun.
        const advanced = engine.resets === priorResets ? engine.rawTicks - before : engine.rawTicks;
        if (executed === 0 && advanced > 0) {
          inputStatus = fromReplay && msg.dir !== undefined ? "replay"
            : msg.dir !== undefined && outcome.dir !== msg.dir ? "rejected" : "applied";
          ackRawTicks = engine.rawTicks;
          ackResets = engine.resets;
        }
        executed += advanced;
        if (fromReplay && advanced > 0) replayIdx++;
        // A terminal no-op (including a full-board rerun) must not spin.
        if (advanced === 0 || (engine.terminal !== null && engine.config.mode !== "endless_rerun")) break;
        // Bound the time between responsiveness polls, not the duration
        // of a single inherently expensive simulation step.
        if ((i & 63) === 63 && performance.now() - tBefore >= 35) break;
      }
      if (msg.inputSeq !== undefined && Number.isSafeInteger(msg.inputSeq) && msg.inputSeq > 0) {
        lastInputAck = { seq: msg.inputSeq, status: inputStatus, rawTicks: ackRawTicks, resets: ackResets };
      }
      tpsWindowTicks += executed;
      refreshTps();
      break;
    }

    case "snapshot_request": {
      const snap = buildSnapshot(msg.x0, msg.y0, msg.vw, msg.vh, msg.fullGrid, msg.requestId);
      postSnapshot(snap);
      break;
    }

    case "export_ckpt": {
      const ckpt = engine.exportCheckpoint();
      ctx.postMessage({ type: "ckpt_exported", ckpt });
      break;
    }

    case "restore_ckpt": {
      try {
        engine.restoreCheckpoint(msg.ckpt);
      } catch (error) {
        ctx.postMessage({ type: "ckpt_restore_error", requestId: msg.requestId, message: error instanceof Error ? error.message : "Checkpoint restore failed" });
        break;
      }
      replayQueue = [];
      replayIdx = 0;
      lastInputAck = null;
      resetTps();
      ctx.postMessage({ type: "ckpt_restored", requestId: msg.requestId, config: engine.config, tick: engine.tick });
      const snap = buildSnapshot(0, 0, Math.min(80, engine.config.width), Math.min(60, engine.config.height), true, msg.requestId);
      postSnapshot(snap);
      break;
    }

    case "start_action_replay": {
      replayQueue = [];
      for (const ch of msg.actions) {
        const d = charToDir(ch);
        if (d !== null) replayQueue.push(d);
      }
      replayIdx = 0;
      break;
    }
  }
};
