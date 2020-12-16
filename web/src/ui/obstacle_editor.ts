// Interactive board topology analyzer & custom blocked-grid pattern builder UI.

import { analyzeBrowserGraphTopology, BrowserGraphAnalysis } from "../sim/graph_solver.js";
import { CycleTable } from "../sim/cycle.js";
import { CyclePattern } from "../sim/types.js";

export type ObstacleBrushPattern = "empty" | "2x2_center" | "domino_pair" | "cut_bridge";

export function buildObstacleMaskPattern(
  width: number,
  height: number,
  pattern: ObstacleBrushPattern,
): Uint8Array {
  const mask = new Uint8Array(width * height);
  if (pattern === "empty") return mask;

  const cx = Math.floor(width / 2);
  const cy = Math.floor(height / 2);
  if (pattern === "2x2_center" && width >= 6 && height >= 6) {
    const sx = cx & ~1;
    const sy = cy & ~1;
    mask[sy * width + sx] = 1;
    mask[sy * width + sx + 1] = 1;
    mask[(sy + 1) * width + sx] = 1;
    mask[(sy + 1) * width + sx + 1] = 1;
  } else if (pattern === "domino_pair" && width >= 4 && height >= 4) {
    mask[cy * width + cx] = 1;
    mask[cy * width + Math.min(width - 1, cx + 1)] = 1;
  } else if (pattern === "cut_bridge" && width >= 6 && height >= 6) {
    for (let y = 0; y < height; y++) {
      if (y !== Math.floor(height / 2)) {
        mask[y * width + cx] = 1;
      }
    }
  }
  return mask;
}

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
