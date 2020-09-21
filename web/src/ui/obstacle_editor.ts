// Interactive board topology analyzer & custom blocked-grid proof checker UI.

import { analyzeBrowserGraphTopology, BrowserGraphAnalysis } from "../sim/graph_solver.js";
import { CyclePattern } from "../sim/types.js";
import { CycleTable } from "../sim/cycle.js";

export function runInteractiveTopologyAudit(
  width: number,
  height: number,
  wrap: boolean,
  pattern: CyclePattern,
  blocked: Uint8Array,
): BrowserGraphAnalysis {
  if (width * height <= 42) {
    return analyzeBrowserGraphTopology(width, height, wrap, blocked, 0);
  }
  const hasObs = blocked.some((b) => b !== 0);
  if (!hasObs) {
    const cyc = CycleTable.build(width, height, wrap, pattern);
    if (cyc) {
      const cert = cyc.verifyCertificate();
      return {
        width,
        height,
        wrap,
        playableVertices: width * height,
        connectedComponents: 1,
        bipartiteEven: ((width * height) / 2) | 0,
        bipartiteOdd: ((width * height) / 2) | 0,
        articulationPoints: 0,
        deadEndVertices: 0,
        solvability: cert.valid ? "certified_cycle" : "heuristic_search_only",
        reason: cert.valid
          ? `Verified ${width}x${height} ${pattern} Hamiltonian cycle (${cert.digestHex}).`
          : cert.errors.join("; "),
        witnessCycle: null,
        witnessPath: null,
      };
    }
  }
  return analyzeBrowserGraphTopology(width, height, wrap, blocked, 0);
}
