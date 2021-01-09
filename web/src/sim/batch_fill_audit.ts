// In-browser 2x2 plaquette surgery & contiguous-batch materialization equivalence tester.

import { CycleTable } from "./cycle.js";
import { TsContiguousBatchRunner } from "./batch_fill.js";
import { HamiltonEngine } from "./engine.js";
import { optimizeBrowserCycleTurns } from "./turn_optimizer.js";
import { defaultConfig1000, SimConfig } from "./types.js";

export interface BatchAuditSummary {
  dim: number;
  rawTicksEquivalent: number;
  batchedTicks: number;
  turnsBeforeOpt: number;
  turnsAfterOpt: number;
  victory: boolean;
}

export function runBrowserBatchAndSurgeryAudit(dim = 16, seed = 2026n): BatchAuditSummary {
  const cyc = CycleTable.build(dim, dim, false, "block_quad_itai");
  if (!cyc) {
    throw new Error(`Unable to build ${dim}x${dim} BlockQuadItai cycle`);
  }
  const { optimized, report } = optimizeBrowserCycleTurns(cyc, 3);
  const cfg: SimConfig = {
    ...defaultConfig1000(),
    width: dim,
    height: dim,
    seed,
  };
  const engine = new HamiltonEngine(cfg);
  engine.cycle = optimized;
  const runner = new TsContiguousBatchRunner(engine);
  while (runner.terminal === null && runner.len < optimized.totalCells) {
    if (!runner.advanceToNextFood(optimized)) break;
  }

  return {
    dim,
    rawTicksEquivalent: runner.tick,
    batchedTicks: runner.batchedTicks,
    turnsBeforeOpt: report.initialTurns,
    turnsAfterOpt: report.finalTurns,
    victory: runner.terminal === "victory_full_board",
  };
}
