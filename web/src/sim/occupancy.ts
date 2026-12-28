// Compact dense occupancy (TypedArrays) + O(1) swap-index free cell pool
// + sparse chunked occupancy for InfiniteArena mode.

import { DeterministicRng } from "./rng.js";
import { CellKind, Dir, dirDelta } from "./types.js";

export const NOT_IN_FREE_POOL = 0xffff_ffff;

export function stepIndex(
  idx: number,
  dir: Dir,
  width: number,
  height: number,
  wrap: boolean,
): number | null {
  const x = idx % width;
  const y = (idx / width) | 0;
  switch (dir) {
    case Dir.Up:
      if (y > 0) return idx - width;
      return wrap ? (height - 1) * width + x : null;
    case Dir.Right:
      if (x + 1 < width) return idx + 1;
      return wrap ? y * width : null;
    case Dir.Down:
      if (y + 1 < height) return idx + width;
      return wrap ? x : null;
    case Dir.Left:
      if (x > 0) return idx - 1;
      return wrap ? y * width + (width - 1) : null;
  }
}

export function dirBetweenIndices(
  a: number,
  b: number,
  width: number,
  height: number,
  wrap: boolean,
): Dir | null {
  for (let d = 0 as Dir; d < 4; d = (d + 1) as Dir) {
    if (stepIndex(a, d, width, height, wrap) === b) {
      return d;
    }
  }
  return null;
}

export function areAdjacent(
  a: number,
  b: number,
  width: number,
  height: number,
  wrap: boolean,
): boolean {
  return dirBetweenIndices(a, b, width, height, wrap) !== null;
}

export class SwapFreePool {
  readonly cells: Uint32Array;
  readonly pos: Uint32Array;
  freeCount: number;

  constructor(totalCells: number) {
    this.cells = new Uint32Array(totalCells);
    this.pos = new Uint32Array(totalCells);
    for (let i = 0; i < totalCells; i++) {
      this.cells[i] = i;
      this.pos[i] = i;
    }
    this.freeCount = totalCells;
  }

  isFree(cell: number): boolean {
    return this.pos[cell] !== NOT_IN_FREE_POOL;
  }

  remove(cell: number): boolean {
    const idx = this.pos[cell];
    if (idx === NOT_IN_FREE_POOL) return false;
    this.freeCount -= 1;
    const lastIdx = this.freeCount;
    if (idx !== lastIdx) {
      const swapped = this.cells[lastIdx];
      this.cells[idx] = swapped;
      this.pos[swapped] = idx;
    }
    this.pos[cell] = NOT_IN_FREE_POOL;
    return true;
  }

  insert(cell: number): boolean {
    if (this.pos[cell] !== NOT_IN_FREE_POOL) return false;
    const idx = this.freeCount;
    this.cells[idx] = cell;
    this.pos[cell] = idx;
    this.freeCount += 1;
    return true;
  }

  sampleUniform(rng: DeterministicRng): number | null {
    if (this.freeCount === 0) return null;
    const pick = rng.uniformU32(this.freeCount);
    return this.cells[pick];
  }

  restoreExactOrder(ordered: number[]): void {
    this.pos.fill(NOT_IN_FREE_POOL);
    for (let i = 0; i < ordered.length; i++) {
      const c = ordered[i];
      this.cells[i] = c;
      this.pos[c] = i;
    }
    this.freeCount = ordered.length;
  }

  byteSize(): number {
    return this.cells.byteLength + this.pos.byteLength;
  }
}

export class DenseOccupancy {
  readonly width: number;
  readonly height: number;
  readonly totalCells: number;
  readonly kinds: Uint8Array;
  readonly snakeMask: Uint8Array;
  readonly obstacleMask: Uint8Array;
  readonly freePool: SwapFreePool;
  private readonly heatmap: Uint32Array;
  // Keep a sparse index only while at most one eighth of the board is hot.
  // After that the dense sequential scan has bounded, predictable overhead.
  private hotCells: Uint32Array | null;
  private hotCount = 0;
  private readonly hotLimit: number;
  snakeCount = 0;
  obstacleCount = 0;
  maxHeat = 1;

  constructor(width: number, height: number) {
    this.width = width;
    this.height = height;
    this.totalCells = width * height;
    this.kinds = new Uint8Array(this.totalCells);
    this.snakeMask = new Uint8Array(this.totalCells);
    this.obstacleMask = new Uint8Array(this.totalCells);
    this.freePool = new SwapFreePool(this.totalCells);
    this.heatmap = new Uint32Array(this.totalCells);
    this.hotLimit = Math.max(1, Math.floor(this.totalCells / 8));
    this.hotCells = new Uint32Array(Math.min(1024, this.hotLimit));
  }

  playableCells(): number {
    return this.totalCells - this.obstacleCount;
  }

  kind(cell: number): CellKind {
    return this.kinds[cell] as CellKind;
  }

  isSnake(cell: number): boolean {
    return this.snakeMask[cell] !== 0;
  }

  isObstacle(cell: number): boolean {
    return this.obstacleMask[cell] !== 0;
  }

  markSnake(cell: number, kind: CellKind): void {
    this.kinds[cell] = kind;
    if (this.snakeMask[cell] === 0) {
      this.snakeMask[cell] = 1;
      this.snakeCount += 1;
      this.freePool.remove(cell);
    }
    if (kind === CellKind.Head) {
      const prior = this.heatmap[cell];
      // Saturation preserves the monotone hot-cell invariant.
      const nv = Math.min(0xffffffff, prior + 1);
      this.heatmap[cell] = nv;
      if (nv > this.maxHeat) this.maxHeat = nv;
      if (prior === 0 && this.hotCells !== null) {
        if (this.hotCount >= this.hotLimit) {
          this.hotCells = null;
          this.hotCount = 0;
        } else {
          if (this.hotCount === this.hotCells.length) {
            const grown = new Uint32Array(Math.min(this.hotLimit, this.hotCells.length * 2));
            grown.set(this.hotCells);
            this.hotCells = grown;
          }
          this.hotCells[this.hotCount++] = cell;
        }
      }
    }
  }

  retagSnake(cell: number, kind: CellKind): void {
    this.kinds[cell] = kind;
  }

  clearSnake(cell: number): void {
    this.kinds[cell] = CellKind.Empty;
    if (this.snakeMask[cell] !== 0) {
      this.snakeMask[cell] = 0;
      this.snakeCount -= 1;
      this.freePool.insert(cell);
    }
  }

  placeItem(cell: number, kind: CellKind): void {
    this.kinds[cell] = kind;
    if (kind === CellKind.Obstacle && this.obstacleMask[cell] === 0) {
      this.obstacleMask[cell] = 1;
      this.obstacleCount += 1;
    }
    this.freePool.remove(cell);
  }

  clearItem(cell: number): void {
    this.kinds[cell] = CellKind.Empty;
    if (this.obstacleMask[cell] !== 0) {
      this.obstacleMask[cell] = 0;
      this.obstacleCount -= 1;
    }
    this.freePool.insert(cell);
  }

  heatAt(cell: number): number {
    return this.heatmap[cell];
  }

  encodeHeatPlane(): { heat: Uint8Array; scannedCells: number; mode: "sparse" | "dense" } {
    // A new transferable plane is required each time: the worker gives
    // ownership of its bytes to the main thread.
    const heat = new Uint8Array(this.totalCells);
    const invLogMax = 255 / Math.log1p(Math.max(1, this.maxHeat));
    const encode = (cell: number): void => {
      const value = this.heatmap[cell];
      if (value > 0) heat[cell] = Math.min(255, (Math.log1p(value) * invLogMax) | 0);
    };
    if (this.hotCells !== null) {
      for (let i = 0; i < this.hotCount; i++) encode(this.hotCells[i]);
      return { heat, scannedCells: this.hotCount, mode: "sparse" };
    }
    for (let i = 0; i < this.totalCells; i++) encode(i);
    return { heat, scannedCells: this.totalCells, mode: "dense" };
  }

  byteSize(): number {
    return (
      this.kinds.byteLength +
      this.snakeMask.byteLength +
      this.obstacleMask.byteLength +
      this.freePool.byteSize() +
      this.heatmap.byteLength +
      (this.hotCells?.byteLength ?? 0)
    );
  }
}

export const CHUNK_DIM = 64;

export interface SparseChunk {
  cx: number;
  cy: number;
  cells: Uint8Array;
  heatmap: Uint32Array;
  nonEmpty: number;
  lastTick: number;
}

export class SparseChunkMap {
  private readonly chunks = new Map<string, SparseChunk>();
  private readonly lruKeys: string[] = [];
  private readonly lruCap: number;
  evictedChunks = 0;

  constructor(lruCap = 256) {
    this.lruCap = Math.max(16, lruCap);
  }

  private static key(cx: number, cy: number): string {
    return `${cx},${cy}`;
  }

  private static chunkCoord(x: number, y: number): [number, number, number, number] {
    const cx = Math.floor(x / CHUNK_DIM);
    const cy = Math.floor(y / CHUNK_DIM);
    const lx = x - cx * CHUNK_DIM;
    const ly = y - cy * CHUNK_DIM;
    return [cx, cy, lx, ly];
  }

  get(x: number, y: number): CellKind {
    const [cx, cy, lx, ly] = SparseChunkMap.chunkCoord(x, y);
    const ch = this.chunks.get(SparseChunkMap.key(cx, cy));
    if (!ch) return CellKind.Empty;
    return ch.cells[ly * CHUNK_DIM + lx] as CellKind;
  }

  getHeat(x: number, y: number): number {
    const [cx, cy, lx, ly] = SparseChunkMap.chunkCoord(x, y);
    const ch = this.chunks.get(SparseChunkMap.key(cx, cy));
    if (!ch) return 0;
    return ch.heatmap[ly * CHUNK_DIM + lx];
  }

  set(x: number, y: number, kind: CellKind, tick: number): void {
    const [cx, cy, lx, ly] = SparseChunkMap.chunkCoord(x, y);
    const k = SparseChunkMap.key(cx, cy);
    let ch = this.chunks.get(k);
    if (!ch) {
      if (kind === CellKind.Empty) return;
      this.evictIfNeeded();
      ch = {
        cx,
        cy,
        cells: new Uint8Array(CHUNK_DIM * CHUNK_DIM),
        heatmap: new Uint32Array(CHUNK_DIM * CHUNK_DIM),
        nonEmpty: 0,
        lastTick: tick,
      };
      this.chunks.set(k, ch);
      this.lruKeys.push(k);
    }
    const idx = ly * CHUNK_DIM + lx;
    const prev = ch.cells[idx] as CellKind;
    if (prev === CellKind.Empty && kind !== CellKind.Empty) ch.nonEmpty += 1;
    else if (prev !== CellKind.Empty && kind === CellKind.Empty) ch.nonEmpty = Math.max(0, ch.nonEmpty - 1);
    ch.cells[idx] = kind;
    if (kind === CellKind.Head) ch.heatmap[idx] += 1;
    ch.lastTick = tick;
  }

  private evictIfNeeded(): void {
    let checked = 0;
    const maxCheck = this.lruKeys.length;
    while (this.chunks.size >= this.lruCap && checked < maxCheck) {
      const oldest = this.lruKeys.shift();
      if (!oldest) break;
      const ch = this.chunks.get(oldest);
      if (!ch || ch.nonEmpty === 0) {
        this.chunks.delete(oldest);
        this.evictedChunks += 1;
      } else {
        this.lruKeys.push(oldest);
      }
      checked += 1;
    }
  }

  byteSize(): number {
    let sum = 0;
    for (const ch of this.chunks.values()) {
      sum += ch.cells.byteLength + ch.heatmap.byteLength;
    }
    return sum;
  }
}

export function stepWorld(x: number, y: number, dir: Dir): [number, number] {
  const [dx, dy] = dirDelta(dir);
  return [x + dx, y + dy];
}
