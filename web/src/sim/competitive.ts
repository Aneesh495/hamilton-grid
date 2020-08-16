// Competitive fallback routers (TailSafeAStar + TokenAvoidCertified + InfiniteArena)

import { CycleTable } from "./cycle.js";
import { DenseOccupancy, SparseChunkMap, stepIndex } from "./occupancy.js";
import { CellKind, Dir, dirOpposite } from "./types.js";

function isStepSafe(
  occ: DenseOccupancy,
  cell: number,
  tail: number,
  pendingGrowth: number,
  foodCell: number | null,
): boolean {
  const kind = occ.kind(cell);
  if (kind === CellKind.Obstacle || kind === CellKind.Hazard) return false;
  if (occ.isSnake(cell)) {
    return cell === tail && pendingGrowth === 0 && foodCell !== cell;
  }
  return true;
}

export function chooseTailSafeAStarDir(
  head: number,
  tail: number,
  bodyLen: number,
  currentDir: Dir,
  pendingGrowth: number,
  foodCell: number | null,
  occ: DenseOccupancy,
  wrap: boolean,
): Dir {
  const w = occ.width;
  const h = occ.height;
  const n = occ.totalCells;
  const reverse = bodyLen >= 2 ? dirOpposite(currentDir) : null;

  if (n <= 16_384 && foodCell !== null) {
    // Full BFS pathfinding on small/medium grids with flood-fill safety verification
    const parent = new Int32Array(n).fill(-1);
    const visited = new Uint8Array(n);
    const queue = new Int32Array(n);
    let qh = 0;
    let qt = 0;
    visited[head] = 1;
    queue[qt++] = head;

    let found = false;
    while (qh < qt) {
      const u = queue[qh++];
      if (u === foodCell) {
        found = true;
        break;
      }
      for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
        if (u === head && d === reverse) continue;
        const v = stepIndex(u, d, w, h, wrap);
        if (v === null || visited[v]) continue;
        if (!isStepSafe(occ, v, tail, pendingGrowth, foodCell)) continue;
        visited[v] = 1;
        parent[v] = u;
        queue[qt++] = v;
      }
    }

    if (found) {
      let cur = foodCell;
      while (parent[cur] !== head && parent[cur] !== -1) {
        cur = parent[cur];
      }
      // Check reachable free area from cur to avoid trapping in dead end
      const reach = countFloodReach(occ, cur, wrap, Math.max(bodyLen + 4, 32));
      if (reach >= Math.min(bodyLen + 2, n - bodyLen)) {
        for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
          if (stepIndex(head, d, w, h, wrap) === cur) return d;
        }
      }
    }
  }

  // Bounded-horizon fallback: maximize flood-fill reachability & proximity to food/tail
  const goal = foodCell ?? tail;
  const gx = goal % w;
  const gy = (goal / w) | 0;
  let bestDir = currentDir;
  let bestScore = -1e12;

  for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
    if (d === reverse) continue;
    const cand = stepIndex(head, d, w, h, wrap);
    if (cand === null || !isStepSafe(occ, cand, tail, pendingGrowth, foodCell)) continue;
    const cx = cand % w;
    const cy = (cand / w) | 0;
    const dist = Math.abs(cx - gx) + Math.abs(cy - gy);
    const reach = countFloodReach(occ, cand, wrap, Math.min(256, n));
    const score = reach * 64 - dist * 4 + (d === currentDir ? 2 : 0);
    if (score > bestScore) {
      bestScore = score;
      bestDir = d;
    }
  }
  return bestDir;
}

function countFloodReach(
  occ: DenseOccupancy,
  start: number,
  wrap: boolean,
  cap: number,
): number {
  const w = occ.width;
  const h = occ.height;
  const seen = new Set<number>();
  const q: number[] = [start];
  seen.add(start);
  let qi = 0;
  while (qi < q.length && seen.size < cap) {
    const u = q[qi++];
    for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
      const v = stepIndex(u, d, w, h, wrap);
      if (v === null || seen.has(v)) continue;
      const k = occ.kind(v);
      if (k === CellKind.Obstacle || k === CellKind.Hazard || occ.isSnake(v)) continue;
      seen.add(v);
      q.push(v);
    }
  }
  return seen.size;
}

export function chooseTokenAvoidDir(
  head: number,
  tail: number,
  bodyLen: number,
  currentDir: Dir,
  occ: DenseOccupancy,
  cycle: CycleTable | null,
  hazards: number[],
  wrap: boolean,
): Dir {
  const w = occ.width;
  const h = occ.height;
  const reverse = bodyLen >= 2 ? dirOpposite(currentDir) : null;

  if (cycle) {
    const nextC = cycle.nextCell(head);
    const nk = occ.kind(nextC);
    const nextSafe =
      nk !== CellKind.Hazard &&
      nk !== CellKind.Obstacle &&
      (!occ.isSnake(nextC) || nextC === tail);

    if (nextSafe) {
      const afterNext = cycle.nextCell(nextC);
      if (occ.kind(afterNext) !== CellKind.Hazard || bodyLen <= 2) {
        return cycle.dirAt(head);
      }
    }

    const n = cycle.totalCells;
    const gapToTail = bodyLen <= 1 ? n : cycle.cyclicDist(head, tail) || n;
    let bestDir: Dir | null = null;
    let bestDelta = 0xffff_ffff;
    for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
      if (d === reverse) continue;
      const cand = stepIndex(head, d, w, h, wrap);
      if (cand === null) continue;
      const k = occ.kind(cand);
      if (k === CellKind.Hazard || k === CellKind.Obstacle) continue;
      if (occ.isSnake(cand) && cand !== tail) continue;
      const delta = cycle.cyclicDist(head, cand);
      if (delta >= 1 && delta < gapToTail && delta < bestDelta) {
        if (delta > 1 || nextSafe) {
          bestDelta = delta;
          bestDir = d;
        }
      }
    }
    if (bestDir !== null) return bestDir;
    if (nextSafe) return cycle.dirAt(head);
  }

  // Dynamic fallback maximizing minimum Manhattan distance to any hazard
  let bestDir = currentDir;
  let bestScore = -1e12;
  for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
    if (d === reverse) continue;
    const cand = stepIndex(head, d, w, h, wrap);
    if (cand === null || !isStepSafe(occ, cand, tail, 0, null)) continue;
    const cx = cand % w;
    const cy = (cand / w) | 0;
    let minH = 999999;
    for (let i = 0; i < hazards.length; i++) {
      const hz = hazards[i];
      const dist = Math.abs(cx - (hz % w)) + Math.abs(cy - ((hz / w) | 0));
      if (dist < minH) minH = dist;
    }
    const score = Math.min(minH, 32) * 16 + (d === currentDir ? 1 : 0);
    if (score > bestScore) {
      bestScore = score;
      bestDir = d;
    }
  }
  return bestDir;
}

export function chooseInfiniteArenaDir(
  hx: number,
  hy: number,
  foodX: number | null,
  foodY: number | null,
  currentDir: Dir,
  bodyLen: number,
  map: SparseChunkMap,
  isProceduralObstacle: (x: number, y: number) => boolean,
): Dir {
  const reverse = bodyLen >= 2 ? dirOpposite(currentDir) : null;
  const tx = foodX ?? hx + 10;
  const ty = foodY ?? hy;
  let bestDir = currentDir;
  let bestScore = -1e12;
  const deltas: Array<[Dir, number, number]> = [
    [Dir.Up, 0, -1],
    [Dir.Right, 1, 0],
    [Dir.Down, 0, 1],
    [Dir.Left, -1, 0],
  ];

  for (const [d, dx, dy] of deltas) {
    if (d === reverse) continue;
    const nx = hx + dx;
    const ny = hy + dy;
    const k = map.get(nx, ny);
    if (
      k === CellKind.Body ||
      k === CellKind.Head ||
      k === CellKind.Hazard ||
      k === CellKind.Obstacle ||
      isProceduralObstacle(nx, ny)
    ) {
      continue;
    }
    const dist = Math.abs(nx - tx) + Math.abs(ny - ty);
    let freeNbs = 0;
    for (const [, ndx, ndy] of deltas) {
      const nk = map.get(nx + ndx, ny + ndy);
      if (
        nk !== CellKind.Body &&
        nk !== CellKind.Head &&
        nk !== CellKind.Hazard &&
        nk !== CellKind.Obstacle &&
        !isProceduralObstacle(nx + ndx, ny + ndy)
      ) {
        freeNbs += 1;
      }
    }
    const score = -dist * 8 + freeNbs * 6 + (d === currentDir ? 1 : 0);
    if (score > bestScore) {
      bestScore = score;
      bestDir = d;
    }
  }
  return bestDir;
}
