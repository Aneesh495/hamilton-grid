// TypeScript 2x2 plaquette turn optimizer and corridor geometry metrics matching
// Rust hg-cycle/src/turn_optimizer.rs & cycle_metrics.rs.

import { CycleTable } from "./cycle.js";
import { dirBetweenIndices } from "./occupancy.js";
import { CyclePattern, Dir } from "./types.js";

export interface BrowserTurnOptReport {
  width: number;
  height: number;
  pattern: CyclePattern;
  initialTurns: number;
  finalTurns: number;
  turnsReduced: number;
  reductionPct: number;
  flipsAccepted: number;
  passesRun: number;
  maxCorridorLen: number;
  meanCorridorLen: number;
}

export function countBrowserCycleTurns(table: CycleTable): {
  totalTurns: number;
  maxCorridor: number;
  meanCorridor: number;
} {
  const n = table.totalCells;
  if (n === 0) return { totalTurns: 0, maxCorridor: 0, meanCorridor: 0 };
  const dirs = new Uint8Array(n);
  for (let i = 0; i < n; i++) {
    const a = table.cycle[i];
    const b = table.cycle[(i + 1) % n];
    dirs[i] = dirBetweenIndices(a, b, table.width, table.height, table.wrap) ?? Dir.Right;
  }
  const runs: number[] = [];
  let cur = 1;
  let totalTurns = 0;
  for (let i = 1; i < n; i++) {
    if (dirs[i] === dirs[i - 1]) {
      cur++;
    } else {
      runs.push(cur);
      cur = 1;
      totalTurns++;
    }
  }
  if (dirs[0] === dirs[n - 1] && runs.length > 0) {
    runs[0] += cur;
  } else {
    runs.push(cur);
    if (dirs[0] !== dirs[n - 1]) totalTurns++;
  }
  let maxCorridor = 0;
  for (const r of runs) {
    if (r > maxCorridor) maxCorridor = r;
  }
  return {
    totalTurns,
    maxCorridor,
    meanCorridor: runs.length > 0 ? n / runs.length : 0,
  };
}

export function optimizeBrowserCycleTurns(
  table: CycleTable,
  maxPasses = 4,
): { optimized: CycleTable; report: BrowserTurnOptReport } {
  const n = table.totalCells;
  const w = table.width;
  const h = table.height;
  const wrap = table.wrap;

  const next = new Uint32Array(n);
  const prev = new Uint32Array(n);
  for (let i = 0; i < n; i++) {
    const a = table.cycle[i];
    const b = table.cycle[(i + 1) % n];
    next[a] = b;
    prev[b] = a;
  }

  const initialStats = countBrowserCycleTurns(table);
  let flipsAccepted = 0;
  let passesRun = 0;

  const localScore = (nodes: number[]): number => {
    let t = 0;
    for (const u of nodes) {
      const d1 = dirBetweenIndices(prev[u], u, w, h, wrap);
      const d2 = dirBetweenIndices(u, next[u], w, h, wrap);
      if (d1 !== null && d2 !== null && d1 !== d2) t++;
    }
    return t;
  };

  const reverseArc = (arcStart: number, arcEnd: number, u: number, q: number): void => {
    let cur = arcStart;
    let newNext = q;
    while (true) {
      const origNext = next[cur];
      next[cur] = newNext;
      prev[newNext] = cur;
      if (cur === arcEnd) break;
      newNext = cur;
      cur = origNext;
    }
    next[u] = arcEnd;
    prev[arcEnd] = u;
  };

  if (n <= 8192) {
    for (let pass = 0; pass < Math.max(1, maxPasses); pass++) {
      passesRun++;
      let improved = false;
      for (let y = 0; y < h - 1; y++) {
        for (let x = 0; x < w - 1; x++) {
          const tl = y * w + x;
          const tr = tl + 1;
          const bl = tl + w;
          const br = bl + 1;

          const pairs: Array<[number, number, number, number]> = [];
          if (next[tl] === tr && next[bl] === br) pairs.push([tl, tr, bl, br]);
          else if (next[tr] === tl && next[br] === bl) pairs.push([tr, tl, br, bl]);
          if (next[tl] === bl && next[tr] === br) pairs.push([tl, bl, tr, br]);
          else if (next[bl] === tl && next[br] === tr) pairs.push([bl, tl, br, tr]);

          for (const [u, v, p, q] of pairs) {
            if (next[u] !== v || next[p] !== q) continue;
            const before = localScore([u, v, p, q]);
            const pu = prev[u];
            const pp = prev[p];
            const nv = next[v];
            const nq = next[q];

            let after = 0;
            const triples: Array<[number, number, number]> = [
              [pu, u, p],
              [u, p, pp],
              [nv, v, q],
              [v, q, nq],
            ];
            for (const [a, b, c] of triples) {
              const d1 = dirBetweenIndices(a, b, w, h, wrap);
              const d2 = dirBetweenIndices(b, c, w, h, wrap);
              if (d1 !== null && d2 !== null && d1 !== d2) after++;
            }

            if (after < before) {
              let probe = v;
              let foundP = false;
              for (let k = 0; k < n; k++) {
                if (probe === p) {
                  foundP = true;
                  break;
                }
                if (probe === u) break;
                probe = next[probe];
              }
              if (foundP) reverseArc(v, p, u, q);
              else reverseArc(q, u, p, v);
              flipsAccepted++;
              improved = true;
            }
          }
        }
      }
      if (!improved) break;
    }
  }

  // Extract ordered cells into a CycleTable via array constructor check or fallback
  const arr = new Uint32Array(n);
  let cur = table.cycle[0];
  for (let i = 0; i < n; i++) {
    arr[i] = cur;
    cur = next[cur];
  }
  const optimized = CycleTable.fromCycleArray(w, h, wrap, table.pattern, arr);
  const finalStats = countBrowserCycleTurns(optimized);
  const reduced = Math.max(0, initialStats.totalTurns - finalStats.totalTurns);

  return {
    optimized,
    report: {
      width: w,
      height: h,
      pattern: table.pattern,
      initialTurns: initialStats.totalTurns,
      finalTurns: finalStats.totalTurns,
      turnsReduced: reduced,
      reductionPct: initialStats.totalTurns > 0 ? (reduced / initialStats.totalTurns) * 100 : 0,
      flipsAccepted,
      passesRun,
      maxCorridorLen: finalStats.maxCorridor,
      meanCorridorLen: finalStats.meanCorridor,
    },
  };
}
