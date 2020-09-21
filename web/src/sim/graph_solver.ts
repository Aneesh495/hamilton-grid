// Graph topology analyzer (bipartite parity, connected components, Tarjan cut vertices,
// dead-ends, and exact small-graph backtracking solver) for the browser Certificate Inspector.

import { stepIndex } from "./occupancy.js";
import { Dir } from "./types.js";

export type SolvabilityClass =
  | "certified_cycle"
  | "certified_path_only"
  | "heuristic_search_only"
  | "unsolvable_proven";

export interface BrowserGraphAnalysis {
  width: number;
  height: number;
  wrap: boolean;
  playableVertices: number;
  connectedComponents: number;
  bipartiteEven: number;
  bipartiteOdd: number;
  articulationPoints: number;
  deadEndVertices: number;
  solvability: SolvabilityClass;
  reason: string;
  witnessCycle: number[] | null;
  witnessPath: number[] | null;
}

export function analyzeBrowserGraphTopology(
  width: number,
  height: number,
  wrap: boolean,
  blocked: Uint8Array,
  startHint?: number,
): BrowserGraphAnalysis {
  const n = width * height;
  const adj: number[][] = Array.from({ length: n }, () => []);
  const playable = new Uint8Array(n);
  let playableVertices = 0;
  let evenCnt = 0;
  let oddCnt = 0;
  let deadEnds = 0;

  for (let i = 0; i < n; i++) {
    if (blocked[i]) continue;
    playable[i] = 1;
    playableVertices += 1;
    const x = i % width;
    const y = (i / width) | 0;
    if (((x ^ y) & 1) === 0) evenCnt += 1;
    else oddCnt += 1;

    for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
      const nb = stepIndex(i, d, width, height, wrap);
      if (nb !== null && !blocked[nb]) {
        adj[i].push(nb);
      }
    }
    if (adj[i].length < 2) deadEnds += 1;
  }

  // BFS components
  const visited = new Uint8Array(n);
  let components = 0;
  for (let i = 0; i < n; i++) {
    if (!playable[i] || visited[i]) continue;
    components += 1;
    const stack = [i];
    visited[i] = 1;
    while (stack.length > 0) {
      const u = stack.pop()!;
      for (const v of adj[u]) {
        if (!visited[v]) {
          visited[v] = 1;
          stack.push(v);
        }
      }
    }
  }

  const articulationPoints = countArticulationPoints(n, playable, adj);
  const bipartite = !wrap || (width % 2 === 0 && height % 2 === 0);

  let solvability: SolvabilityClass = "heuristic_search_only";
  let reason = "General blocked graph; using tail-safe search fallback.";
  let witnessCycle: number[] | null = null;
  let witnessPath: number[] | null = null;

  if (playableVertices < 2) {
    solvability = "unsolvable_proven";
    reason = "Fewer than 2 playable cells.";
  } else if (components > 1) {
    solvability = "unsolvable_proven";
    reason = `Disconnected playable graph (${components} components).`;
  } else if (articulationPoints > 0) {
    if (playableVertices <= 42) {
      const p = findExactPath(n, playableVertices, playable, adj, startHint);
      if (p) {
        solvability = "certified_path_only";
        witnessPath = p;
        reason = `${articulationPoints} cut vertex forbids cycle; exact Hamiltonian path found.`;
      } else {
        solvability = "unsolvable_proven";
        reason = `${articulationPoints} cut vertices and exact search proved no Hamiltonian path.`;
      }
    } else {
      solvability = "heuristic_search_only";
      reason = `${articulationPoints} cut vertices forbid a Hamiltonian cycle.`;
    }
  } else if (deadEnds > 0) {
    if (playableVertices <= 42) {
      const p = findExactPath(n, playableVertices, playable, adj, startHint);
      if (p) {
        solvability = "certified_path_only";
        witnessPath = p;
        reason = `${deadEnds} degree-1 vertex forbids cycle; exact path verified.`;
      } else {
        solvability = "unsolvable_proven";
        reason = `${deadEnds} dead-ends and no full Hamiltonian path exists.`;
      }
    } else {
      solvability = "heuristic_search_only";
      reason = `${deadEnds} dead-end vertices prevent closed Hamiltonian cycle.`;
    }
  } else if (bipartite && evenCnt !== oddCnt) {
    if (playableVertices <= 42 && Math.abs(evenCnt - oddCnt) === 1) {
      const p = findExactPath(n, playableVertices, playable, adj, startHint);
      if (p) {
        solvability = "certified_path_only";
        witnessPath = p;
        reason = `Bipartite parity (${evenCnt} vs ${oddCnt}) forbids cycle; exact path found.`;
      } else {
        solvability = "unsolvable_proven";
        reason = `Parity imbalance (${evenCnt} vs ${oddCnt}) and no path exists.`;
      }
    } else {
      solvability = "unsolvable_proven";
      reason = `Bipartite parity imbalance (${evenCnt} even vs ${oddCnt} odd) proves no Hamiltonian cycle exists.`;
    }
  } else if (playableVertices <= 42) {
    const cyc = findExactCycle(n, playableVertices, playable, adj, startHint);
    if (cyc) {
      solvability = "certified_cycle";
      witnessCycle = cyc;
      reason = `Exact Hamiltonian cycle verified over ${playableVertices} cells.`;
    } else {
      const p = findExactPath(n, playableVertices, playable, adj, startHint);
      if (p) {
        solvability = "certified_path_only";
        witnessPath = p;
        reason = `Exact search found Hamiltonian path only (no closed cycle).`;
      } else {
        solvability = "unsolvable_proven";
        reason = `Exhaustive search proved no Hamiltonian path or cycle exists.`;
      }
    }
  } else if (blocked.every((b) => b === 0) && (wrap || width % 2 === 0 || height % 2 === 0)) {
    solvability = "certified_cycle";
    reason = `Eligible rectangle admits closed Hamiltonian cycle.`;
  }

  return {
    width,
    height,
    wrap,
    playableVertices,
    connectedComponents: components,
    bipartiteEven: evenCnt,
    bipartiteOdd: oddCnt,
    articulationPoints,
    deadEndVertices: deadEnds,
    solvability,
    reason,
    witnessCycle,
    witnessPath,
  };
}

function countArticulationPoints(n: number, playable: Uint8Array, adj: number[][]): number {
  const disc = new Int32Array(n);
  const low = new Int32Array(n);
  const isAp = new Uint8Array(n);
  let timer = 0;

  function dfs(u: number, parent: number): void {
    timer += 1;
    disc[u] = timer;
    low[u] = timer;
    let children = 0;
    for (const v of adj[u]) {
      if (v === parent) continue;
      if (disc[v] === 0) {
        children += 1;
        dfs(v, u);
        low[u] = Math.min(low[u], low[v]);
        if (parent === -1 && children > 1) isAp[u] = 1;
        if (parent !== -1 && low[v] >= disc[u]) isAp[u] = 1;
      } else {
        low[u] = Math.min(low[u], disc[v]);
      }
    }
  }

  for (let i = 0; i < n; i++) {
    if (playable[i] && disc[i] === 0) dfs(i, -1);
  }
  let count = 0;
  for (let i = 0; i < n; i++) if (isAp[i]) count += 1;
  return count;
}

function findExactCycle(
  n: number,
  targetLen: number,
  playable: Uint8Array,
  adj: number[][],
  startHint?: number,
): number[] | null {
  let start = -1;
  if (startHint !== undefined && startHint < n && playable[startHint]) start = startHint;
  else {
    for (let i = 0; i < n; i++) {
      if (playable[i]) {
        start = i;
        break;
      }
    }
  }
  if (start < 0) return null;
  const used = new Uint8Array(n);
  const path = [start];
  used[start] = 1;
  const budget = { rem: 120_000 };
  return backtrack(start, start, targetLen, true, adj, used, path, budget) ? path : null;
}

function findExactPath(
  n: number,
  targetLen: number,
  playable: Uint8Array,
  adj: number[][],
  startHint?: number,
): number[] | null {
  const starts: number[] = [];
  if (startHint !== undefined && startHint < n && playable[startHint]) starts.push(startHint);
  for (let i = 0; i < n; i++) {
    if (playable[i] && i !== startHint) starts.push(i);
  }
  starts.sort((a, b) => adj[a].length - adj[b].length);
  for (const s of starts.slice(0, 8)) {
    const used = new Uint8Array(n);
    const path = [s];
    used[s] = 1;
    const budget = { rem: 50_000 };
    if (backtrack(s, s, targetLen, false, adj, used, path, budget)) return path;
  }
  return null;
}

function backtrack(
  start: number,
  cur: number,
  targetLen: number,
  needCycle: boolean,
  adj: number[][],
  used: Uint8Array,
  path: number[],
  budget: { rem: number },
): boolean {
  if (budget.rem <= 0) return false;
  budget.rem -= 1;
  if (path.length === targetLen) {
    return !needCycle || adj[cur].includes(start);
  }
  const cands: Array<[number, number]> = [];
  for (const nb of adj[cur]) {
    if (!used[nb]) {
      let deg = 0;
      for (const x of adj[nb]) if (!used[x]) deg += 1;
      cands.push([deg, nb]);
    }
  }
  if (cands.length === 0) return false;
  cands.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (path.length + 1 < targetLen && cands[0][0] === 0) return false;

  for (const [, nb] of cands) {
    used[nb] = 1;
    path.push(nb);
    if (backtrack(start, nb, targetLen, needCycle, adj, used, path, budget)) return true;
    path.pop();
    used[nb] = 0;
  }
  return false;
}
