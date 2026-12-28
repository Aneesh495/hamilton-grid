// Hamiltonian cycle constructors, independent certificate checker, parity solvability
// analyzer, and certified safe shortcut engine matching Rust hg-cycle.

import { DenseOccupancy, dirBetweenIndices, stepIndex } from "./occupancy.js";
import {
  CellKind,
  CycleCertificateInfo,
  CyclePattern,
  Dir,
  dirOpposite,
  ShortcutDecisionInfo,
} from "./types.js";

export class CycleTable {
  readonly width: number;
  readonly height: number;
  readonly wrap: boolean;
  readonly pattern: CyclePattern;
  readonly cycle: Uint32Array;
  readonly rank: Uint32Array;
  readonly nextDir: Uint8Array;
  readonly totalCells: number;

  private constructor(
    width: number,
    height: number,
    wrap: boolean,
    pattern: CyclePattern,
    cycle: Uint32Array,
  ) {
    this.width = width;
    this.height = height;
    this.wrap = wrap;
    this.pattern = pattern;
    this.cycle = cycle;
    this.totalCells = width * height;
    this.rank = new Uint32Array(this.totalCells);
    this.rank.fill(0xffff_ffff);
    this.nextDir = new Uint8Array(this.totalCells);

    for (let i = 0; i < this.cycle.length; i++) {
      const cell = this.cycle[i];
      if (cell < this.totalCells) this.rank[cell] = i;
    }
    for (let i = 0; i < this.cycle.length; i++) {
      const a = this.cycle[i];
      const b = this.cycle[(i + 1) % this.cycle.length];
      if (a >= this.totalCells || b >= this.totalCells) continue;
      const d = dirBetweenIndices(a, b, width, height, wrap);
      this.nextDir[a] = d ?? Dir.Right;
    }
  }

  static build(
    width: number,
    height: number,
    wrap: boolean,
    pattern: CyclePattern,
  ): CycleTable | null {
    if (width < 2 || height < 2) return null;
    if (!wrap && width % 2 === 1 && height % 2 === 1) return null;
    let arr: Uint32Array | null = null;
    switch (pattern) {
      case "comb_horizontal":
        arr = buildCombHorizontal(width, height);
        break;
      case "comb_vertical":
        arr = buildCombVertical(width, height);
        break;
      case "concentric_spiral":
        arr = buildConcentricSpiral(width, height);
        break;
      case "block_quad_itai":
        arr = buildBlockQuadItai(width, height);
        break;
      case "torus_strip":
        arr = buildTorusStrip(width, height, wrap);
        break;
    }
    if (!arr || arr.length !== width * height) return null;
    return new CycleTable(width, height, wrap, pattern, arr);
  }

  static fromCycleArray(
    width: number,
    height: number,
    wrap: boolean,
    pattern: CyclePattern,
    cycle: Uint32Array,
  ): CycleTable {
    return new CycleTable(width, height, wrap, pattern, cycle);
  }

  dirAt(cell: number): Dir {
    return this.nextDir[cell] as Dir;
  }

  nextCell(cell: number): number {
    const r = this.rank[cell];
    return this.cycle[(r + 1) % this.totalCells];
  }

  cyclicDist(fromCell: number, toCell: number): number {
    const n = this.totalCells;
    const rf = this.rank[fromCell];
    const rt = this.rank[toCell];
    return (rt + n - rf) % n;
  }

  alignedInitialBody(len: number): { body: number[]; dir: Dir } {
    const l = Math.min(len, this.totalCells);
    const body: number[] = new Array(l);
    for (let i = 0; i < l; i++) {
      body[i] = this.cycle[i];
    }
    let dir = this.dirAt(body[0]);
    if (l >= 2) {
      dir =
        dirBetweenIndices(body[l - 2], body[l - 1], this.width, this.height, this.wrap) ??
        this.dirAt(body[l - 1]);
    }
    return { body, dir };
  }

  verifyCertificate(): CycleCertificateInfo {
    const n = this.totalCells;
    const width = this.width, height = this.height;
    const common = { width, height, wrap: this.wrap, pattern: this.pattern, totalCells: n };
    if (width < 2 || height < 2) {
      return { ...common, isBijective: false, isAdjacent: false, closureAdjacent: false,
        rankConsistent: false, dirTableConsistent: false, digestHex: "0000000000000000",
        valid: false, solvability: "heuristic_search_only", errors: ["cycle grid dimensions must both be at least two"] };
    }

    const seen = new Uint8Array(n);
    let isBijective = this.cycle.length === n;
    const errors: string[] = [];
    if (!isBijective) errors.push(`cycle length ${this.cycle.length} != expected ${n}`);

    for (let i = 0; i < this.cycle.length; i++) {
      const c = this.cycle[i];
      if (c >= n || seen[c]) {
        isBijective = false;
        if (errors.length < 16) errors.push(`duplicate or out-of-range cell ${c}`);
      } else {
        seen[c] = 1;
      }
    }
    if (seen.includes(0)) {
      isBijective = false;
      if (errors.length < 16) errors.push("cycle misses at least one grid cell");
    }
    let isAdjacent = true;
    let closureAdjacent = true;
    let dirTableConsistent = this.nextDir.length === n;
    let rankConsistent = this.rank.length === n;
    for (let i = 0; i < this.cycle.length; i++) {
      const a = this.cycle[i];
      const b = this.cycle[(i + 1) % this.cycle.length];
      const expected = a < n && b < n ? dirBetweenIndices(a, b, width, height, this.wrap) : null;
      if (expected === null) {
        if (i + 1 === this.cycle.length) closureAdjacent = false;
        else isAdjacent = false;
        if (errors.length < 16) errors.push(`non-adjacent step ${a}->${b}`);
      } else if (dirTableConsistent && this.nextDir[a] !== expected) {
        dirTableConsistent = false;
        if (errors.length < 16) errors.push(`next_dir mismatch at cell ${a}`);
      }
    }
    if (rankConsistent && isBijective) {
      for (let i = 0; i < n; i++) {
        const c = this.cycle[i];
        if (this.rank[c] !== i) {
          rankConsistent = false;
          if (errors.length < 16) errors.push(`rank mismatch at cell ${c}`);
          break;
        }
      }
    }

    let digest = 0xcbf2_9ce4_8422_2325n;
    const MASK64 = 0xffff_ffff_ffff_ffffn;
    // Hash the supplied sequence, not nonexistent or truncated cells.
    for (const c of this.cycle) {
      digest ^= BigInt(c);
      digest = (digest * 0x1000_0000_01b3n) & MASK64;
    }
    const valid = isBijective && isAdjacent && closureAdjacent && rankConsistent &&
      dirTableConsistent && errors.length === 0;
    return { ...common, isBijective, isAdjacent, closureAdjacent, rankConsistent, dirTableConsistent,
      digestHex: digest.toString(16).padStart(16, "0"), valid,
      solvability: valid ? "certified_cycle" : "heuristic_search_only", errors };
  }

  byteSize(): number {
    return this.cycle.byteLength + this.rank.byteLength + this.nextDir.byteLength;
  }
}

function buildCombHorizontal(width: number, height: number): Uint32Array | null {
  if (height % 2 === 1) {
    if (width % 2 === 0) return buildCombVertical(width, height);
    return null;
  }
  const out = new Uint32Array(width * height);
  let p = 0;
  out[p++] = 0;
  for (let x = 1; x < width; x++) out[p++] = x;
  for (let y = 1; y < height; y++) {
    const rowBase = y * width;
    if (y % 2 === 1) {
      for (let x = width - 1; x >= 1; x--) out[p++] = rowBase + x;
    } else {
      for (let x = 1; x < width; x++) out[p++] = rowBase + x;
    }
  }
  for (let y = height - 1; y >= 1; y--) {
    out[p++] = y * width;
  }
  return out;
}

function buildCombVertical(width: number, height: number): Uint32Array | null {
  if (width % 2 === 1) {
    if (height % 2 === 0) return buildCombHorizontal(width, height);
    return null;
  }
  const out = new Uint32Array(width * height);
  let p = 0;
  out[p++] = 0;
  for (let y = 1; y < height; y++) out[p++] = y * width;
  for (let x = 1; x < width; x++) {
    if (x % 2 === 1) {
      for (let y = height - 1; y >= 1; y--) out[p++] = y * width + x;
    } else {
      for (let y = 1; y < height; y++) out[p++] = y * width + x;
    }
  }
  for (let x = width - 1; x >= 1; x--) out[p++] = x;
  return out;
}

function addSuperEdge(treeEdges: Uint8Array, sw: number, a: number, b: number): void {
  const ax = a % sw;
  const ay = (a / sw) | 0;
  const bx = b % sw;
  const by = (b / sw) | 0;
  if (bx === ax + 1 && by === ay) {
    treeEdges[a] |= 1;
    treeEdges[b] |= 4;
  } else if (bx + 1 === ax && by === ay) {
    treeEdges[a] |= 4;
    treeEdges[b] |= 1;
  } else if (by === ay + 1 && bx === ax) {
    treeEdges[a] |= 2;
    treeEdges[b] |= 8;
  } else if (by + 1 === ay && bx === ax) {
    treeEdges[a] |= 8;
    treeEdges[b] |= 2;
  }
}

function buildQuadSpanningTree(
  treeEdges: Uint8Array,
  sw: number,
  x0: number,
  y0: number,
  w: number,
  h: number,
): void {
  const stack: Array<[number, number, number, number]> = [[x0, y0, w, h]];
  while (stack.length > 0) {
    const [cx0, cy0, cw, ch] = stack.pop()!;
    if (cw <= 0 || ch <= 0 || (cw === 1 && ch === 1)) continue;
    if (cw <= 2 && ch <= 2) {
      if (cw === 2 && ch === 1) {
        const a = cy0 * sw + cx0;
        addSuperEdge(treeEdges, sw, a, a + 1);
      } else if (cw === 1 && ch === 2) {
        const a = cy0 * sw + cx0;
        addSuperEdge(treeEdges, sw, a, a + sw);
      } else {
        const tl = cy0 * sw + cx0;
        const tr = tl + 1;
        const bl = tl + sw;
        const br = bl + 1;
        addSuperEdge(treeEdges, sw, tl, bl);
        addSuperEdge(treeEdges, sw, bl, br);
        addSuperEdge(treeEdges, sw, br, tr);
      }
      continue;
    }
    if (cw >= ch) {
      const lw = (cw / 2) | 0;
      const rw = cw - lw;
      stack.push([cx0, cy0, lw, ch], [cx0 + lw, cy0, rw, ch]);
      const seamY = cy0 + ((ch / 2) | 0);
      const a = seamY * sw + (cx0 + lw - 1);
      addSuperEdge(treeEdges, sw, a, a + 1);
    } else {
      const th = (ch / 2) | 0;
      const bh = ch - th;
      stack.push([cx0, cy0, cw, th], [cx0, cy0 + th, cw, bh]);
      const seamX = cx0 + ((cw / 2) | 0);
      const a = (cy0 + th - 1) * sw + seamX;
      addSuperEdge(treeEdges, sw, a, a + sw);
    }
  }
}

function walkDualCycle(
  width: number,
  height: number,
  sw: number,
  sh: number,
  treeEdges: Uint8Array,
): Uint32Array {
  const n = width * height;
  const cycle = new Uint32Array(n);
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < n; i++) {
    cycle[i] = cy * width + cx;
    const sx = cx >> 1;
    const sy = cy >> 1;
    const edges = treeEdges[sy * sw + sx];
    const isR = (cx & 1) === 1;
    const isB = (cy & 1) === 1;
    if (!isR && !isB) {
      if ((edges & 8) !== 0 && sy > 0) cy -= 1;
      else cx += 1;
    } else if (isR && !isB) {
      if ((edges & 1) !== 0 && sx + 1 < sw) cx += 1;
      else cy += 1;
    } else if (isR && isB) {
      if ((edges & 2) !== 0 && sy + 1 < sh) cy += 1;
      else cx -= 1;
    } else {
      if ((edges & 4) !== 0 && sx > 0) cx -= 1;
      else cy -= 1;
    }
  }
  return cycle;
}

function buildConcentricSpiral(width: number, height: number): Uint32Array | null {
  if (width % 2 !== 0 || height % 2 !== 0 || width < 4 || height < 4) {
    return buildCombHorizontal(width, height);
  }
  const sw = width >> 1;
  const sh = height >> 1;
  const treeEdges = new Uint8Array(sw * sh);
  const visited = new Uint8Array(sw * sh);
  const dirs = [
    [1, 0],
    [0, 1],
    [-1, 0],
    [0, -1],
  ];
  let sx = 0;
  let sy = 0;
  let dIdx = 0;
  visited[0] = 1;
  for (let i = 1; i < sw * sh; i++) {
    for (let t = 0; t < 4; t++) {
      const [dx, dy] = dirs[dIdx];
      const nx = sx + dx;
      const ny = sy + dy;
      if (nx >= 0 && ny >= 0 && nx < sw && ny < sh) {
        const nidx = ny * sw + nx;
        if (visited[nidx] === 0) {
          addSuperEdge(treeEdges, sw, sy * sw + sx, nidx);
          visited[nidx] = 1;
          sx = nx;
          sy = ny;
          break;
        }
      }
      dIdx = (dIdx + 1) & 3;
    }
  }
  return walkDualCycle(width, height, sw, sh, treeEdges);
}

function buildBlockQuadItai(width: number, height: number): Uint32Array | null {
  if (width % 2 !== 0 || height % 2 !== 0) {
    return buildCombHorizontal(width, height);
  }
  const sw = width >> 1;
  const sh = height >> 1;
  const treeEdges = new Uint8Array(sw * sh);
  buildQuadSpanningTree(treeEdges, sw, 0, 0, sw, sh);
  return walkDualCycle(width, height, sw, sh, treeEdges);
}

function buildTorusStrip(width: number, height: number, wrap: boolean): Uint32Array | null {
  if (!wrap) return buildCombHorizontal(width, height);
  if (height % 2 === 0) return buildCombHorizontal(width, height);
  if (width % 2 === 0) return buildCombVertical(width, height);

  const out = new Uint32Array(width * height);
  let p = 0;
  const hPrefix = height - 3;
  for (let y = 0; y < hPrefix; y++) {
    if (y % 2 === 0) {
      for (let x = 0; x < width; x++) out[p++] = y * width + x;
    } else {
      for (let x = width - 1; x >= 0; x--) out[p++] = y * width + x;
    }
  }
  const y0 = hPrefix;
  for (let x = 0; x < width; x++) out[p++] = y0 * width + x;
  let stepDown = true;
  for (let x = width - 1; x >= 1; x--) {
    if (stepDown) {
      out[p++] = (y0 + 1) * width + x;
      out[p++] = (y0 + 2) * width + x;
    } else {
      out[p++] = (y0 + 2) * width + x;
      out[p++] = (y0 + 1) * width + x;
    }
    stepDown = !stepDown;
  }
  out[p++] = (y0 + 1) * width;
  out[p++] = (y0 + 2) * width;
  return out;
}

export function chooseCertifiedShortcutDir(
  head: number,
  tail: number,
  bodyLen: number,
  currentDir: Dir,
  pendingGrowth: number,
  growthPerFood: number,
  growsOnFood: boolean,
  foodCell: number | null,
  occ: DenseOccupancy,
  cycle: CycleTable,
  pureCycleCutoffBps = 9950,
  baseHeadroom = 3,
  maxJumpPct = 85,
): ShortcutDecisionInfo {
  const n = cycle.totalCells;
  const pureDir = cycle.dirAt(head);
  const pureCell = cycle.nextCell(head);
  const gapToTail = bodyLen <= 1 ? n : cycle.cyclicDist(head, tail) || n;

  const occBps = ((bodyLen * 10000) / n) | 0;
  if (occBps >= pureCycleCutoffBps || gapToTail <= baseHeadroom + 3 || foodCell === null) {
    return {
      dir: pureDir,
      nextCell: pureCell,
      cycleDelta: 1,
      isShortcut: false,
      gapToTail,
      headroomRequired: baseHeadroom,
    };
  }

  const gapToFood = cycle.cyclicDist(head, foodCell);
  const foodInFreeArc = gapToFood > 0 && gapToFood < gapToTail;
  const targetDist = foodInFreeArc ? gapToFood : gapToTail - 1;

  const growthMargin = growsOnFood ? pendingGrowth + growthPerFood : 0;
  const occExtra = occBps > 7500 ? 4 + (((occBps - 7500) / 250) | 0) : 0;
  const headroom = baseHeadroom + growthMargin + occExtra;
  if (gapToTail <= headroom + 1) {
    return {
      dir: pureDir,
      nextCell: pureCell,
      cycleDelta: 1,
      isShortcut: false,
      gapToTail,
      headroomRequired: headroom,
    };
  }

  const maxSafeDeltaTail = gapToTail - 1 - headroom;
  const maxJumpCap = Math.max(1, ((gapToTail * maxJumpPct) / 100) | 0);
  let maxAllowed = Math.min(maxSafeDeltaTail, maxJumpCap);
  if (foodInFreeArc) {
    maxAllowed = Math.min(maxAllowed, gapToFood);
  }
  if (maxAllowed <= 1) {
    return {
      dir: pureDir,
      nextCell: pureCell,
      cycleDelta: 1,
      isShortcut: false,
      gapToTail,
      headroomRequired: headroom,
    };
  }

  const reverseDir = bodyLen >= 2 ? dirOpposite(currentDir) : null;
  let bestDir = pureDir;
  let bestCell = pureCell;
  let bestDelta = 1;
  let bestScore = -1;

  for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
    if (d === reverseDir) continue;
    const nextC = stepIndex(head, d, cycle.width, cycle.height, cycle.wrap);
    if (nextC === null) continue;
    const kind = occ.kind(nextC);
    if (kind === CellKind.Obstacle || kind === CellKind.Hazard || occ.isSnake(nextC)) {
      continue;
    }
    const delta = cycle.cyclicDist(head, nextC);
    if (delta === 0 || delta > maxAllowed || delta > targetDist) continue;
    let score = delta * 16 + (d === currentDir ? 4 : 0);
    if (nextC === foodCell) score += 100_000_000;
    if (score > bestScore) {
      bestScore = score;
      bestDir = d;
      bestCell = nextC;
      bestDelta = delta;
    }
  }

  return {
    dir: bestDir,
    nextCell: bestCell,
    cycleDelta: bestDelta,
    isShortcut: bestDelta > 1,
    gapToTail,
    headroomRequired: headroom,
  };
}
