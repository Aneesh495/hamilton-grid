// In-browser RNG chi-squared audit, golden-vector Rust parity check,
// and live JavaScript/WebWorker throughput profiler.

import { TsContiguousBatchRunner } from "../sim/batch_fill.js";
import { HamiltonEngine } from "../sim/engine.js";
import { runBrowserDifferentialAudit } from "../sim/oracle.js";
import { DeterministicRng } from "../sim/rng.js";
import { defaultConfig1000, dirChar } from "../sim/types.js";
import { runInteractiveTopologyAudit } from "./obstacle_editor.js";

export interface BrowserBenchResult {
  rngChiSquared: number;
  rngPassed: boolean;
  sim32x32RawTps: number;
  sim1000x1000RawTps: number;
  oracleAuditSteps: number;
  oraclePassed: boolean;
  batchFill16x16Ticks: number;
  odd5x5Solvability: string;
  rustParityOk: boolean | null;
  rustParityDetail: string;
}

export async function runInBrowserDiagnostics(): Promise<BrowserBenchResult> {
  // 1. Chi-squared RNG uniformity check over 100 buckets x 50,000 samples
  const rng = new DeterministicRng("xoroshiro256pp", 20261213n);
  const buckets = 100;
  const samples = 50_000;
  const counts = new Int32Array(buckets);
  for (let i = 0; i < samples; i++) {
    counts[rng.uniformU32(buckets)] += 1;
  }
  const expected = samples / buckets;
  let chi2 = 0;
  for (let i = 0; i < buckets; i++) {
    const diff = counts[i] - expected;
    chi2 += (diff * diff) / expected;
  }
  const rngPassed = chi2 >= 50 && chi2 <= 165;

  // 2. 32x32 shortcut full-fill speed test
  const cfg32 = { ...defaultConfig1000(), width: 32, height: 32 };
  const sim32 = new HamiltonEngine(cfg32);
  const t0 = performance.now();
  for (let i = 0; i < 20_000 && sim32.terminal === null; i++) {
    sim32.step();
  }
  const dt32 = Math.max(0.001, (performance.now() - t0) / 1000);
  const sim32x32RawTps = sim32.rawTicks / dt32;

  // 3. 1000x1000 raw step speed test (50,000 ticks)
  const sim1000 = new HamiltonEngine(defaultConfig1000());
  const t1 = performance.now();
  for (let i = 0; i < 50_000; i++) {
    sim1000.step();
  }
  const dt1000 = Math.max(0.001, (performance.now() - t1) / 1000);
  const sim1000x1000RawTps = sim1000.rawTicks / dt1000;

  // 3b. Scalar differential oracle audit + O(1) batch runner + graph parity probe
  const audEng = new HamiltonEngine({ ...defaultConfig1000(), width: 12, height: 12 });
  const audRes = runBrowserDifferentialAudit(audEng, 400);
  const batchEng = new HamiltonEngine({ ...defaultConfig1000(), width: 16, height: 16 });
  const br = new TsContiguousBatchRunner(batchEng);
  while (br.terminal === null) {
    if (!br.advanceToNextFood(batchEng.cycle!)) break;
  }
  br.applyBackToEngine(batchEng);
  const oddProbe = runInteractiveTopologyAudit(5, 5, false, "comb_horizontal", new Uint8Array(25));

  // 4. Cross-check against Rust golden vectors if served by native backend
  let rustParityOk: boolean | null = null;
  let rustParityDetail = "Run via make demo with golden_vectors.json to verify bit-exact Rust parity.";
  try {
    const resp = await fetch("/evidence/golden_vectors.json", { cache: "no-store" });
    if (resp.ok) {
      const gv = (await resp.json()) as {
        steps: Array<{
          tick: number;
          dir: string;
          head_x: number;
          head_y: number;
          ate_food: boolean;
          len: number;
          food: [number, number] | null;
        }>;
      };
      const cfg16 = { ...defaultConfig1000(), width: 16, height: 16, seed: 20261213n };
      const sim16 = new HamiltonEngine(cfg16);
      let ok = true;
      let detail = `Verified ${gv.steps.length} ticks bit-exact against Rust SimSpecV1.`;
      for (const expectedStep of gv.steps) {
        const out = sim16.step();
        const fx = out.foodX;
        const fy = out.foodY;
        const expF = expectedStep.food;
        const foodMatches =
          (expF === null && fx === null) ||
          (expF !== null && fx === expF[0] && fy === expF[1]);
        if (
          out.tick !== expectedStep.tick ||
          dirChar(out.dir) !== expectedStep.dir ||
          out.nextHeadX !== expectedStep.head_x ||
          out.nextHeadY !== expectedStep.head_y ||
          out.ateFood !== expectedStep.ate_food ||
          sim16.body!.len !== expectedStep.len ||
          !foodMatches
        ) {
          ok = false;
          detail = `Divergence at tick ${out.tick}: TS=(${out.nextHeadX},${out.nextHeadY}) vs Rust=(${expectedStep.head_x},${expectedStep.head_y})`;
          break;
        }
      }
      rustParityOk = ok;
      rustParityDetail = detail;
    }
  } catch {
    // Offline static file mode
  }

  return {
    rngChiSquared: chi2,
    rngPassed,
    sim32x32RawTps,
    sim1000x1000RawTps,
    oracleAuditSteps: audRes.stepsAudited,
    oraclePassed: audRes.mismatch === null,
    batchFill16x16Ticks: br.tick,
    odd5x5Solvability: oddProbe.solvability,
    rustParityOk,
    rustParityDetail,
  };
}
