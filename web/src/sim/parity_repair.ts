// Minimal checkerboard parity-defect repair solver restoring bipartite balance
// (even == odd) on odd-by-odd or obstacle-imbalanced grids in-browser.

import { analyzeBrowserGraphTopology, BrowserGraphAnalysis } from "./graph_solver.js";

export interface BrowserParityRepairPlan {
  width: number;
  height: number;
  initialEven: number;
  initialOdd: number;
  evictedCoords: Array<[number, number]>;
  parityRestored: boolean;
  postReport: BrowserGraphAnalysis;
}

export function computeBrowserParityRepair(
  width: number,
  height: number,
  wrap: boolean,
  initialBlocked: Uint8Array,
): BrowserParityRepairPlan {
  const n = width * height;
  const blocked = new Uint8Array(n);
  for (let i = 0; i < Math.min(n, initialBlocked.length); i++) {
    blocked[i] = initialBlocked[i];
  }

  const before = analyzeBrowserGraphTopology(width, height, wrap, blocked);
  const diff = before.bipartiteEven - before.bipartiteOdd;
  const evictedCoords: Array<[number, number]> = [];

  if (diff !== 0) {
    const targetParity = diff > 0 ? 0 : 1;
    const needed = Math.abs(diff);
    const candidates: Array<{ prio: number; idx: number; x: number; y: number }> = [];

    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const idx = y * width + x;
        if (blocked[idx]) continue;
        if (((x + y) & 1) !== targetParity) continue;
        const edgeX = x === 0 || x + 1 === width;
        const edgeY = y === 0 || y + 1 === height;
        const prio = edgeX && edgeY ? 0 : edgeX || edgeY ? 1 : 2;
        candidates.push({ prio, idx, x, y });
      }
    }
    candidates.sort((a, b) => a.prio - b.prio || a.idx - b.idx);

    for (const c of candidates) {
      if (evictedCoords.length >= needed) break;
      blocked[c.idx] = 1;
      const probe = analyzeBrowserGraphTopology(width, height, wrap, blocked);
      if (
        probe.connectedComponents <= Math.max(1, before.connectedComponents) &&
        probe.deadEndVertices <= before.deadEndVertices
      ) {
        evictedCoords.push([c.x, c.y]);
      } else {
        blocked[c.idx] = 0;
      }
    }
  }

  let startHint = 0;
  for (let i = 0; i < n; i++) {
    if (!blocked[i]) {
      startHint = i;
      break;
    }
  }
  const postReport = analyzeBrowserGraphTopology(width, height, wrap, blocked, startHint);
  return {
    width,
    height,
    initialEven: before.bipartiteEven,
    initialOdd: before.bipartiteOdd,
    evictedCoords,
    parityRestored:
      postReport.bipartiteEven === postReport.bipartiteOdd && postReport.connectedComponents <= 1,
    postReport,
  };
}
