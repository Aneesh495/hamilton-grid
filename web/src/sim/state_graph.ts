// Browser-side exact BFS Markov state-space explorer for tiny rectangular
// and toroidal Hamiltonian grids, verifying zero dead ends on the monotone manifold.

import { CycleTable } from "./cycle.js";
import { stepIndex } from "./occupancy.js";
import { Dir, dirOpposite } from "./types.js";

export interface TinyStateGraphResult {
  width: number;
  height: number;
  wrap: boolean;
  statesVisited: number;
  edgesExplored: number;
  maxDepth: number;
  victoryStates: number;
  hamiltonianDeadEnds: number;
  minTicksToVictory: number | null;
}

interface TinyNode {
  body: number[];
  food: number;
  dir: Dir;
  depth: number;
}

function encodeKey(body: number[], food: number, dir: Dir): string {
  return `${body.join(",")}|${food}|${dir}`;
}

export function exploreTinyStateGraph(
  width: number,
  height: number,
  wrap: boolean,
  maxStates = 4000,
): TinyStateGraphResult {
  const n = width * height;
  if (n > 14) {
    throw new Error(`Tiny state graph supports <= 14 cells, got ${width}x${height}`);
  }
  const pattern = wrap && (width % 2 === 1 || height % 2 === 1) ? "torus_strip" : "comb_horizontal";
  const cycle = CycleTable.build(width, height, wrap, pattern);
  if (!cycle) {
    throw new Error(`No Hamiltonian cycle for ${width}x${height} wrap=${wrap}`);
  }
  const initBody = [cycle.cycle[0], cycle.cycle[1]];
  const startDir = cycle.dirAt(initBody[0]);

  const queue: TinyNode[] = [
    {
      body: initBody,
      food: cycle.cycle[Math.min(n - 1, 2)],
      dir: startDir,
      depth: 0,
    },
  ];
  const visited = new Set<string>([encodeKey(initBody, queue[0].food, startDir)]);

  let edgesExplored = 0;
  let maxDepth = 0;
  let victoryStates = 0;
  let hamiltonianDeadEnds = 0;
  let minTicksToVictory: number | null = null;

  let headIdx = 0;
  while (headIdx < queue.length) {
    const node = queue[headIdx++];
    if (node.depth > maxDepth) maxDepth = node.depth;
    if (node.body.length >= n) {
      victoryStates++;
      if (minTicksToVictory === null || node.depth < minTicksToVictory) {
        minTicksToVictory = node.depth;
      }
      continue;
    }

    // Check cycle continuation safety on the reversal-free monotone manifold
    const curHead = node.body[node.body.length - 1];
    const pureDir = cycle.dirAt(curHead);
    if (isMonotoneBody(node.body, cycle.rank) && pureDir !== dirOpposite(node.dir)) {
      const nc = cycle.nextCell(curHead);
      const willEat = nc === node.food;
      const tail = node.body[0];
      const occSet = new Set(node.body);
      if (occSet.has(nc) && !(nc === tail && !willEat)) {
        hamiltonianDeadEnds++;
      }
    }

    // Expand legal neighboring transitions
    for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
      if (d === dirOpposite(node.dir)) continue;
      const nextCell = stepIndex(curHead, d, width, height, wrap);
      if (nextCell === null) continue;
      edgesExplored++;

      const willEat = nextCell === node.food;
      const hitSelf = node.body.some((c, idx) => c === nextCell && (willEat || idx > 0));
      if (hitSelf) continue;

      const nextBody = willEat ? [...node.body, nextCell] : [...node.body.slice(1), nextCell];
      let nextFood = node.food;
      if (willEat && nextBody.length < n) {
        const occ = new Set(nextBody);
        // Deterministic next free cell along cycle for finite BFS closure
        let picked = -1;
        for (let k = 1; k < n; k++) {
          const cand = cycle.cycle[(cycle.rank[nextCell] + k) % n];
          if (!occ.has(cand)) {
            picked = cand;
            break;
          }
        }
        nextFood = picked;
      }

      const key = encodeKey(nextBody, nextFood, d);
      if (!visited.has(key) && visited.size < maxStates) {
        visited.add(key);
        queue.push({
          body: nextBody,
          food: nextFood,
          dir: d,
          depth: node.depth + 1,
        });
      }
    }
  }

  return {
    width,
    height,
    wrap,
    statesVisited: visited.size,
    edgesExplored,
    maxDepth,
    victoryStates,
    hamiltonianDeadEnds,
    minTicksToVictory,
  };
}

function isMonotoneBody(body: number[], rank: Uint32Array): boolean {
  if (body.length <= 1) return true;
  const n = rank.length;
  const tailRank = rank[body[0]];
  let prev = 0;
  for (let i = 1; i < body.length; i++) {
    const rel = (rank[body[i]] + n - tailRank) % n;
    if (rel <= prev) return false;
    prev = rel;
  }
  return true;
}
