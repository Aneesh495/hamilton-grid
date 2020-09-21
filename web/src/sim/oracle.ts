// Independent TypeScript scalar reference oracle (shares zero data structures with
// DenseOccupancy/DenseBodyRing) for live differential auditing in the browser.

import { HamiltonEngine } from "./engine.js";
import { Dir, dirDelta, dirOpposite, TerminalReason } from "./types.js";

export interface OracleMismatch {
  tick: number;
  reason: string;
}

export class TsOracleSim {
  readonly width: number;
  readonly height: number;
  readonly wrap: boolean;
  readonly growsOnFood: boolean;
  readonly growthPerFood: number;
  body: Array<[number, number]> = [];
  snakeSet = new Set<string>();
  obstacles = new Set<string>();
  pickups = new Set<string>();
  hazards = new Set<string>();
  food: [number, number] | null = null;
  currentDir: Dir = Dir.Right;
  pendingGrowth = 0;
  tick = 0;
  score = 0;
  foodsEaten = 0;
  terminal: TerminalReason | null = null;

  constructor(engine: HamiltonEngine) {
    this.width = engine.config.width;
    this.height = engine.config.height;
    this.wrap = engine.config.topology === "torus_wrap";
    this.growsOnFood =
      engine.config.mode === "finite_standard" || engine.config.mode === "endless_rerun";
    this.growthPerFood = engine.config.growthPerFood;

    const w = this.width;
    if (engine.body) {
      for (const idx of engine.body.toArrayTailToHead()) {
        const x = idx % w;
        const y = (idx / w) | 0;
        this.body.push([x, y]);
        this.snakeSet.add(`${x},${y}`);
      }
    }
    if (engine.occ) {
      for (let i = 0; i < engine.occ.totalCells; i++) {
        if (engine.occ.isObstacle(i)) {
          this.obstacles.add(`${i % w},${(i / w) | 0}`);
        }
      }
    }
    for (const p of engine.pickups) this.pickups.add(`${p % w},${(p / w) | 0}`);
    for (const hz of engine.hazards) this.hazards.add(`${hz % w},${(hz / w) | 0}`);
    if (engine.foodCell !== null) {
      this.food = [engine.foodCell % w, (engine.foodCell / w) | 0];
    }
    this.currentDir = engine.currentDir;
    this.pendingGrowth = engine.pendingGrowth;
    this.tick = engine.tick;
    this.score = engine.score;
    this.foodsEaten = engine.foodsEaten;
    this.terminal = engine.terminal;
  }

  stepObserved(requestedDir: Dir, observedNextFood: [number, number] | null): string | null {
    if (this.terminal !== null) return null;
    const dir =
      this.body.length >= 2 && requestedDir === dirOpposite(this.currentDir)
        ? this.currentDir
        : requestedDir;
    this.currentDir = dir;

    const [hx, hy] = this.body[this.body.length - 1];
    const [dx, dy] = dirDelta(dir);
    let nx = hx + dx;
    let ny = hy + dy;
    if (this.wrap) {
      nx = ((nx % this.width) + this.width) % this.width;
      ny = ((ny % this.height) + this.height) % this.height;
    } else if (nx < 0 || ny < 0 || nx >= this.width || ny >= this.height) {
      this.tick += 1;
      this.terminal = "collision_wall";
      return null;
    }

    const key = `${nx},${ny}`;
    if (this.obstacles.has(key)) {
      this.tick += 1;
      this.terminal = "collision_obstacle";
      return null;
    }
    if (this.hazards.has(key)) {
      this.tick += 1;
      this.terminal = "collision_hazard";
      return null;
    }

    const ateFood = this.food !== null && this.food[0] === nx && this.food[1] === ny;
    const atePickup = this.pickups.delete(key);
    const growthAdd = ateFood && this.growsOnFood ? this.growthPerFood : 0;
    const willGrow = this.pendingGrowth > 0 || growthAdd > 0;

    if (!willGrow && this.body.length > 0) {
      const [tx, ty] = this.body.shift()!;
      this.snakeSet.delete(`${tx},${ty}`);
    }

    if (this.snakeSet.has(key)) {
      this.tick += 1;
      this.terminal = "collision_self";
      return null;
    }

    if (ateFood) {
      this.food = null;
      this.foodsEaten += 1;
      this.score += 1;
      this.pendingGrowth += growthAdd;
    } else if (atePickup) {
      this.score += 1;
    }

    this.body.push([nx, ny]);
    this.snakeSet.add(key);
    if (this.pendingGrowth > 0) this.pendingGrowth -= 1;

    if (ateFood) {
      const playable = this.width * this.height - this.obstacles.size;
      if (this.snakeSet.size >= playable) {
        if (observedNextFood !== null) {
          return "engine spawned food on full board";
        }
        this.food = null;
        this.terminal = "victory_full_board";
      } else {
        if (observedNextFood === null) {
          return "engine failed to spawn food on non-full board";
        }
        const fKey = `${observedNextFood[0]},${observedNextFood[1]}`;
        if (this.snakeSet.has(fKey) || this.obstacles.has(fKey) || this.hazards.has(fKey)) {
          return `engine spawned food on occupied cell ${fKey}`;
        }
        this.food = observedNextFood;
      }
    }

    this.tick += 1;
    return null;
  }

  verifyMatches(engine: HamiltonEngine): OracleMismatch | null {
    if (this.tick !== engine.tick) {
      return { tick: engine.tick, reason: `tick ${this.tick} != ${engine.tick}` };
    }
    if (this.terminal !== engine.terminal) {
      return { tick: engine.tick, reason: `terminal ${this.terminal} != ${engine.terminal}` };
    }
    if (this.score !== engine.score || this.foodsEaten !== engine.foodsEaten) {
      return { tick: engine.tick, reason: `score/food mismatch` };
    }
    const engBody = engine.body?.toArrayTailToHead() ?? [];
    if (engBody.length !== this.body.length) {
      return {
        tick: engine.tick,
        reason: `body length ${this.body.length} != ${engBody.length}`,
      };
    }
    const w = this.width;
    for (let i = 0; i < engBody.length; i++) {
      const ex = engBody[i] % w;
      const ey = (engBody[i] / w) | 0;
      if (this.body[i][0] !== ex || this.body[i][1] !== ey) {
        return {
          tick: engine.tick,
          reason: `body[${i}] mismatch (${this.body[i][0]},${this.body[i][1]}) vs (${ex},${ey})`,
        };
      }
    }
    return null;
  }
}

export function runBrowserDifferentialAudit(
  engine: HamiltonEngine,
  steps: number,
): { stepsAudited: number; mismatch: OracleMismatch | null } {
  const oracle = new TsOracleSim(engine);
  let audited = 0;
  for (let i = 0; i < steps; i++) {
    if (engine.terminal !== null) break;
    const out = engine.step();
    const obsFood: [number, number] | null =
      out.foodX !== null && out.foodY !== null ? [out.foodX, out.foodY] : null;
    const err = oracle.stepObserved(out.dir, out.ateFood ? obsFood : null);
    if (err) return { stepsAudited: audited, mismatch: { tick: engine.tick, reason: err } };
    const mis = oracle.verifyMatches(engine);
    if (mis) return { stepsAudited: audited, mismatch: mis };
    audited += 1;
  }
  return { stepsAudited: audited, mismatch: null };
}
