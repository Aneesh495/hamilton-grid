// TypeScript O(1) contiguous pure-cycle batch runner matching Rust hg-cycle/batch_fill.rs
// for fast-forward browser fills with exact separation of rawTicks vs batchedTicks.

import { CycleTable } from "./cycle.js";
import { HamiltonEngine } from "./engine.js";
import { dirBetweenIndices } from "./occupancy.js";
import { DeterministicRng } from "./rng.js";
import { CellKind, Dir, TerminalReason } from "./types.js";

export function isBodyContiguousOnCycle(engine: HamiltonEngine): boolean {
  if (!engine.body || !engine.cycle || engine.pendingGrowth > 0) return false;
  const body = engine.body;
  const cyc = engine.cycle;
  const n = cyc.totalCells;
  if (body.len === 0 || body.len > n) return false;

  const tail = body.tail()!;
  const head = body.head()!;
  const rt = cyc.rank[tail];
  const rh = cyc.rank[head];
  if ((rt + body.len - 1) % n !== rh) return false;

  if (body.len >= 2) {
    const neck = body.neck()!;
    if (dirBetweenIndices(neck, head, cyc.width, cyc.height, cyc.wrap) !== engine.currentDir) {
      return false;
    }
  }
  for (let i = 0; i < body.len; i++) {
    if (body.getFromTail(i) !== cyc.cycle[(rt + i) % n]) return false;
  }
  return true;
}

export class TsContiguousBatchRunner {
  rTail: number;
  rHead: number;
  len: number;
  foodRank: number | null;
  tick: number;
  rawTicks: number;
  batchedTicks: number;
  foodsEaten: number;
  score: number;
  rng: DeterministicRng;
  terminal: TerminalReason | null;

  constructor(engine: HamiltonEngine) {
    const cyc = engine.cycle!;
    const body = engine.body!;
    this.rTail = cyc.rank[body.tail()!];
    this.rHead = cyc.rank[body.head()!];
    this.len = body.len;
    this.foodRank = engine.foodCell !== null ? cyc.rank[engine.foodCell] : null;
    this.tick = engine.tick;
    this.rawTicks = engine.rawTicks;
    this.batchedTicks = engine.batchedTicks;
    this.foodsEaten = engine.foodsEaten;
    this.score = engine.score;
    this.rng = new DeterministicRng(engine.config.rngKind, engine.config.seed);
    this.rng.restoreStateWordsHex(engine.rng.stateWordsHex());
    this.terminal = engine.terminal;
  }

  advanceToNextFood(cyc: CycleTable): boolean {
    if (this.terminal !== null) return false;
    const n = cyc.totalCells;
    if (this.foodRank === null) {
      if (this.len >= n) this.terminal = "victory_full_board";
      return false;
    }
    const dist = (this.foodRank + n - this.rHead) % n;
    if (dist === 0 || dist > n - this.len) return false;

    const skip = dist - 1;
    if (skip > 0) {
      this.rHead = (this.rHead + skip) % n;
      this.rTail = (this.rTail + skip) % n;
      this.tick += skip;
      this.batchedTicks += skip;
    }

    this.rHead = this.foodRank;
    this.len += 1;
    this.foodsEaten += 1;
    this.score += 1;
    this.tick += 1;
    this.rawTicks += 1;

    if (this.len >= n) {
      this.foodRank = null;
      this.terminal = "victory_full_board";
    } else {
      const freeCount = n - this.len;
      const u = this.rng.uniformU32(freeCount);
      this.foodRank = (this.rHead + 1 + u) % n;
    }
    return true;
  }

  applyBackToEngine(engine: HamiltonEngine): void {
    const cyc = engine.cycle!;
    const occ = engine.occ!;
    const n = cyc.totalCells;
    const bodyCells: number[] = new Array(this.len);
    for (let i = 0; i < this.len; i++) {
      bodyCells[i] = cyc.cycle[(this.rTail + i) % n];
    }
    const dir =
      this.len >= 2
        ? (dirBetweenIndices(
            bodyCells[this.len - 2],
            bodyCells[this.len - 1],
            cyc.width,
            cyc.height,
            cyc.wrap,
          ) ?? Dir.Right)
        : cyc.dirAt(bodyCells[0]);

    const freeOrder: number[] = [];
    for (let k = 0; k < n - this.len; k++) {
      const c = cyc.cycle[(this.rHead + 1 + k) % n];
      if (this.foodRank === null || c !== cyc.cycle[this.foodRank]) {
        freeOrder.push(c);
      }
    }

    const ckpt = engine.exportCheckpoint()!;
    ckpt.tick = this.tick;
    ckpt.rawTicks = this.rawTicks;
    ckpt.batchedTicks = this.batchedTicks;
    ckpt.foodsEaten = this.foodsEaten;
    ckpt.score = this.score;
    ckpt.currentDir = dir;
    ckpt.terminal = this.terminal;
    ckpt.rngWordsHex = this.rng.stateWordsHex();
    ckpt.bodyTailToHead = bodyCells;
    ckpt.freePoolCells = freeOrder;
    if (this.foodRank !== null) {
      const fc = cyc.cycle[this.foodRank];
      ckpt.food = [fc % occ.width, (fc / occ.width) | 0];
    } else {
      ckpt.food = null;
    }
    engine.restoreCheckpoint(ckpt);
    if (engine.foodCell !== null) {
      engine.occ!.placeItem(engine.foodCell, CellKind.Food);
    }
  }
}
