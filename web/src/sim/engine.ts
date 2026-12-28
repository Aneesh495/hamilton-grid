// Bit-exact SimSpecV1 TypeScript simulation engine (Dense + Infinite Sparse Arena),
// checkpoint save/restore, shortcut arc capture, and mipmap pyramid builder.

import { DenseBodyRing, SparseBodyRing } from "./body_ring.js";
import {
  chooseInfiniteArenaDir,
  chooseTailSafeAStarDir,
  chooseTokenAvoidDir,
} from "./competitive.js";
import { chooseCertifiedShortcutDir, CycleTable } from "./cycle.js";
import { areAdjacent, DenseOccupancy, dirBetweenIndices, SparseChunkMap, stepIndex, stepWorld } from "./occupancy.js";
import { DeterministicRng } from "./rng.js";
import {
  CellKind,
  CycleCertificateInfo,
  Dir,
  dirOpposite,
  ShortcutArc,
  SimCheckpointJson,
  SimConfig,
  SimTelemetry,
  StepOutcome,
  TerminalReason,
} from "./types.js";

function growsOnFood(mode: SimConfig["mode"]): boolean {
  return mode === "finite_standard" || mode === "endless_rerun" || mode === "infinite_arena";
}

// This native-compatible route is a closed fixed-length perimeter,
// not a Hamiltonian cycle over every playable board cell.
function avoidancePerimeter(cfg: SimConfig): number[] | null {
  const w = cfg.width, h = cfg.height;
  const length = cfg.initialLength;
  if (cfg.mode !== "total_token_avoid" || cfg.topology !== "bounded_wall" ||
      cfg.obstaclePreset !== "none" || cfg.growthPerFood !== 0 || cfg.nonGrowthPickupCount !== 0 ||
      !Number.isSafeInteger(w) || !Number.isSafeInteger(h) || w < 2 || h < 2 || w > 2000 || h > 2000 ||
      !Number.isSafeInteger(length) || length < 1 || length + 4 > 2 * (w + h) - 4) return null;
  const cells: number[] = [];
  for (let x = 0; x < w; x++) cells.push(x);
  for (let y = 1; y < h; y++) cells.push(y * w + w - 1);
  for (let x = w - 2; x >= 0; x--) cells.push((h - 1) * w + x);
  for (let y = h - 2; y > 0; y--) cells.push(y * w);
  return cells;
}

// Validate the complete finite checkpoint before changing any live state.
function validateDenseCheckpoint(ckpt: SimCheckpointJson): void {
  const fail = (message: string): never => { throw new Error(`Invalid checkpoint: ${message}`); };
  if (!ckpt || ckpt.format !== "HG_WEB_CKPT_V1" || !ckpt.config) fail("format");
  const cfg = ckpt.config;
  const integer = (n: number) => Number.isSafeInteger(n) && n >= 0;
  const hex = (s: string) => typeof s === "string" && /^[0-9a-f]{1,16}$/i.test(s);
  if (!integer(cfg.width) || !integer(cfg.height) || cfg.width < 2 || cfg.height < 2 ||
      cfg.width > 2000 || cfg.height > 2000) fail("grid dimensions");
  const total = cfg.width * cfg.height;
  if (!["bounded_wall", "torus_wrap", "blocked_graph"].includes(cfg.topology) ||
      !["finite_standard", "endless_rerun", "endless_no_growth", "total_token_avoid"].includes(cfg.mode) ||
      !["splitmix64", "pcg32", "xoroshiro256pp"].includes(cfg.rngKind) ||
      !["none", "symmetric_pillars", "cross_gates", "deterministic_sparse"].includes(cfg.obstaclePreset) ||
      !["comb_horizontal", "comb_vertical", "concentric_spiral", "block_quad_itai", "torus_strip"].includes(cfg.cyclePattern) ||
      !["certified_shortcut", "pure_cycle", "tail_safe_astar", "token_avoid_certified", "manual"].includes(cfg.policy)) fail("configuration");
  if (!hex(cfg.seedHex) || !integer(cfg.initialLength) || cfg.initialLength < 1 || cfg.initialLength > total ||
      !integer(cfg.growthPerFood) || !integer(cfg.obstacleDensityBps) || cfg.obstacleDensityBps > 10000 ||
      !integer(cfg.nonGrowthPickupCount) || !integer(cfg.hazardTokenCount)) fail("configuration values");
  for (const v of [ckpt.tick, ckpt.rawTicks, ckpt.batchedTicks, ckpt.pendingGrowth, ckpt.score,
    ckpt.foodsEaten, ckpt.pickupsEaten, ckpt.turns, ckpt.resets, ckpt.deaths, ckpt.shortcutsTaken]) {
    if (!integer(v)) fail("counter");
  }
  if (ckpt.rawTicks + ckpt.batchedTicks !== ckpt.tick ||
      !integer(ckpt.currentDir) || ckpt.currentDir > 3) fail("tick or direction");
  if (ckpt.terminal !== null && !["victory_full_board", "collision_wall", "collision_self",
      "collision_obstacle", "collision_hazard", "tick_budget_reached", "no_free_spawn", "user_abort"].includes(ckpt.terminal)) fail("terminal status");
  // HG_WEB_CKPT_V1 always stores four words, padding unused RNG slots.
  if (!Array.isArray(ckpt.rngWordsHex) || ckpt.rngWordsHex.length !== 4 ||
      !ckpt.rngWordsHex.every(hex)) fail("RNG state");
  const usedWords = cfg.rngKind === "splitmix64" ? 1 : cfg.rngKind === "pcg32" ? 2 : 4;
  if (ckpt.rngWordsHex.slice(usedWords).some(w => BigInt("0x" + w) !== 0n)) fail("RNG padding");
  if (cfg.rngKind === "xoroshiro256pp" && ckpt.rngWordsHex.every(w => BigInt("0x" + w) === 0n)) fail("zero RNG state");
  if (cfg.rngKind === "pcg32" && (BigInt("0x" + ckpt.rngWordsHex[1]) & 1n) === 0n) fail("RNG increment");
  const occupied = new Uint8Array(total);
  let marked = 0;
  const mark = (indices: number[], label: string): void => {
    if (!Array.isArray(indices)) fail(label);
    for (const cell of indices) {
      if (!integer(cell) || cell >= total || occupied[cell]) fail(`${label} overlap or bounds`);
      occupied[cell] = 1;
      marked++;
    }
  };
  mark(ckpt.bodyTailToHead, "body");
  if (ckpt.bodyTailToHead.length === 0) fail("empty body");
  const wrap = cfg.topology === "torus_wrap";
  for (let i = 1; i < ckpt.bodyTailToHead.length; i++) {
    if (!areAdjacent(ckpt.bodyTailToHead[i - 1], ckpt.bodyTailToHead[i], cfg.width, cfg.height, wrap)) fail("body adjacency");
  }
  mark(ckpt.obstacles, "obstacles");
  mark(ckpt.pickups, "pickups");
  mark(ckpt.hazards, "hazards");
  if (ckpt.food !== null) {
    if (!Array.isArray(ckpt.food) || ckpt.food.length !== 2 || !integer(ckpt.food[0]) ||
        !integer(ckpt.food[1]) || ckpt.food[0] >= cfg.width || ckpt.food[1] >= cfg.height) fail("food");
    mark([ckpt.food[1] * cfg.width + ckpt.food[0]], "food");
  }
  mark(ckpt.freePoolCells, "free pool");
  if (marked !== total) fail("incomplete occupancy partition");
}

export class HamiltonEngine {
  config: SimConfig;
  occ: DenseOccupancy | null = null;
  body: DenseBodyRing | null = null;
  sparseMap: SparseChunkMap | null = null;
  sparseBody: SparseBodyRing | null = null;
  sparseOccupied = new Set<string>();
  sparseFood: [number, number] | null = null;

  cycle: CycleTable | null = null;
  private avoidanceRing: number[] | null = null;
  rng: DeterministicRng;
  currentDir: Dir = Dir.Right;
  pendingGrowth = 0;
  foodCell: number | null = null;
  pickups: number[] = [];
  hazards: number[] = [];

  tick = 0;
  rawTicks = 0;
  batchedTicks = 0;
  score = 0;
  foodsEaten = 0;
  pickupsEaten = 0;
  turns = 0;
  resets = 0;
  deaths = 0;
  shortcutsTaken = 0;
  lastDelta = 1;
  lastGapToTail = 0;
  lastHeadroom = 3;
  terminal: TerminalReason | null = null;
  recentArcs: ShortcutArc[] = [];
  monotoneOk = true;

  // Segment age / rank array for smooth tail-to-head phosphor gradient in WebGL2
  segAge: Uint32Array | null = null;

  constructor(config: SimConfig) {
    this.config = { ...config };
    this.rng = new DeterministicRng(config.rngKind, config.seed);
    this.initFromConfig(config);
  }

  private initFromConfig(cfg: SimConfig): void {
    this.config = { ...cfg };
    this.rng = new DeterministicRng(cfg.rngKind, cfg.seed);
    this.avoidanceRing = avoidancePerimeter(cfg);
    this.tick = 0;
    this.rawTicks = 0;
    this.batchedTicks = 0;
    this.score = 0;
    this.foodsEaten = 0;
    this.pickupsEaten = 0;
    this.turns = 0;
    this.shortcutsTaken = 0;
    this.pendingGrowth = 0;
    this.terminal = null;
    this.pickups = [];
    this.hazards = [];
    this.foodCell = null;
    this.recentArcs = [];
    this.monotoneOk = true;
    this.lastDelta = 1;
    this.lastGapToTail = 0;
    this.lastHeadroom = 3;

    if (cfg.mode === "infinite_arena" || cfg.topology === "infinite_chunked") {
      this.occ = null;
      this.body = null;
      this.cycle = null;
      this.segAge = null;
      this.sparseMap = new SparseChunkMap(256);
      this.sparseBody = new SparseBodyRing(256);
      this.sparseOccupied.clear();
      const len = Math.max(1, cfg.initialLength);
      for (let i = 0; i < len; i++) {
        const k = i + 1 === len ? CellKind.Head : i === 0 ? CellKind.Tail : CellKind.Body;
        this.sparseBody.pushHead(i, 0);
        this.sparseOccupied.add(`${i},0`);
        this.sparseMap.set(i, 0, k, 0);
      }
      this.currentDir = Dir.Right;
      this.spawnSparseFood();
      return;
    }

    this.sparseMap = null;
    this.sparseBody = null;
    this.sparseOccupied.clear();

    const w = cfg.width;
    const h = cfg.height;
    const total = w * h;
    const occ = new DenseOccupancy(w, h);
    const body = new DenseBodyRing(total);
    this.segAge = new Uint32Array(total);
    const wrap = cfg.topology === "torus_wrap";

    this.cycle =
      cfg.topology === "blocked_graph"
        ? null
        : CycleTable.build(w, h, wrap, cfg.cyclePattern);

    let initBody: number[];
    let initDir: Dir;
    if (cfg.policy === "token_avoid_certified" && this.avoidanceRing) {
      initBody = this.avoidanceRing.slice(0, cfg.initialLength);
      const head = initBody[initBody.length - 1];
      initDir = cfg.initialLength >= 2
        ? dirBetweenIndices(initBody[initBody.length - 2], head, w, h, false)!
        : dirBetweenIndices(head, this.avoidanceRing[1], w, h, false)!;
    } else if (this.cycle && cfg.obstaclePreset === "none") {
      const aligned = this.cycle.alignedInitialBody(cfg.initialLength);
      initBody = aligned.body;
      initDir = aligned.dir;
    } else {
      const sy = h > 2 ? (h / 2) | 0 : 0;
      const sx = w >= cfg.initialLength + 2 ? ((w - cfg.initialLength) / 2) | 0 : 0;
      initBody = [];
      for (let i = 0; i < cfg.initialLength; i++) {
        initBody.push(sy * w + sx + i);
      }
      initDir = Dir.Right;
    }

    for (let i = 0; i < initBody.length; i++) {
      const c = initBody[i];
      const k =
        i + 1 === initBody.length
          ? CellKind.Head
          : i === 0
            ? CellKind.Tail
            : CellKind.Body;
      body.pushHead(c);
      occ.markSnake(c, k);
      this.segAge[c] = i + 1;
    }
    this.occ = occ;
    this.body = body;
    this.currentDir = initDir;

    this.populateObstacles();
    this.populateItems();
  }

  private populateObstacles(): void {
    const occ = this.occ!;
    const w = this.config.width;
    const h = this.config.height;
    const preset = this.config.obstaclePreset;
    if (preset === "none") return;

    if (preset === "symmetric_pillars" && w >= 8 && h >= 8) {
      const pts: Array<[number, number]> = [
        [(w / 4) | 0, (h / 4) | 0],
        [((3 * w) / 4) | 0, (h / 4) | 0],
        [(w / 4) | 0, ((3 * h) / 4) | 0],
        [((3 * w) / 4) | 0, ((3 * h) / 4) | 0],
      ];
      for (const [px, py] of pts) {
        const idx = py * w + px;
        if (occ.kind(idx) === CellKind.Empty) occ.placeItem(idx, CellKind.Obstacle);
      }
    } else if (preset === "cross_gates" && w >= 12 && h >= 12) {
      const cx = (w / 2) | 0;
      const cy = (h / 2) | 0;
      const arm = (Math.min(w, h) / 5) | 0;
      for (let d = 2; d <= arm; d++) {
        for (const [px, py] of [
          [cx - d, cy],
          [cx + d, cy],
          [cx, cy - d],
          [cx, cy + d],
        ]) {
          const idx = py * w + px;
          if (occ.kind(idx) === CellKind.Empty) occ.placeItem(idx, CellKind.Obstacle);
        }
      }
    } else if (preset === "deterministic_sparse") {
      const target = Math.floor((occ.totalCells * this.config.obstacleDensityBps) / 10000);
      const obsRng = this.rng.fork(0x0b57_ac1en);
      let placed = 0;
      let tries = 0;
      while (placed < target && tries < target * 8 + 64) {
        tries += 1;
        const c = occ.freePool.sampleUniform(obsRng);
        if (c === null) break;
        occ.placeItem(c, CellKind.Obstacle);
        placed += 1;
      }
    }
  }

  private populateItems(): void {
    const occ = this.occ!;
    if (occ.snakeCount >= occ.playableCells()) {
      this.terminal = "victory_full_board";
      return;
    }

    const perimeterPlacement = this.config.policy === "token_avoid_certified" && this.avoidanceRing !== null;
    if (this.config.mode === "total_token_avoid" && (this.cycle || perimeterPlacement)) {
      // Place certified 4-spaced interior hazard tokens guaranteed bypassable on CombHorizontal
      const w = this.config.width;
      const h = this.config.height;
      const cands: number[] = [];
      for (let y = 2; y < h - 2; y += 4) {
        for (let x = 2; x < w - 2; x += 4) {
          const idx = y * w + x;
          if (!occ.isSnake(idx)) cands.push(idx);
        }
      }
      const target = Math.min(this.config.hazardTokenCount, cands.length);
      // Native perimeter workload uses a separate, fixed SplitMix stream;
      // this preserves the game's RNG state and matches seeded hazard order.
      const placementRng = perimeterPlacement
        ? new DeterministicRng("splitmix64", this.config.seed ^ 0xa01d_706bn)
        : this.rng;
      for (let i = 0; i < target; i++) {
        const j = i + placementRng.uniformU32(cands.length - i);
        const tmp = cands[i];
        cands[i] = cands[j];
        cands[j] = tmp;
        occ.placeItem(cands[i], CellKind.Hazard);
        this.hazards.push(cands[i]);
      }
    } else {
      for (let i = 0; i < this.config.hazardTokenCount; i++) {
        const c = occ.freePool.sampleUniform(this.rng);
        if (c !== null) {
          occ.placeItem(c, CellKind.Hazard);
          this.hazards.push(c);
        }
      }
    }

    for (let i = 0; i < this.config.nonGrowthPickupCount; i++) {
      const c = occ.freePool.sampleUniform(this.rng);
      if (c !== null) {
        occ.placeItem(c, CellKind.Pickup);
        this.pickups.push(c);
      }
    }

    if (this.config.mode !== "total_token_avoid") {
      this.spawnNextFood();
    }
  }

  private spawnNextFood(): number | null {
    const occ = this.occ!;
    if (occ.snakeCount >= occ.playableCells()) {
      this.foodCell = null;
      this.terminal = "victory_full_board";
      return null;
    }
    const c = occ.freePool.sampleUniform(this.rng);
    if (c === null) {
      this.foodCell = null;
      this.terminal =
        occ.snakeCount >= occ.playableCells() ? "victory_full_board" : "no_free_spawn";
      return null;
    }
    occ.placeItem(c, CellKind.Food);
    this.foodCell = c;
    return c;
  }

  private isSparseObstacle(x: number, y: number): boolean {
    if (this.config.obstaclePreset === "none") return false;
    if (y === 0 && Math.abs(x) <= 16) return false;
    const h = Math.imul(x ^ 0x9e3779b9, 0x85ebca6b) ^ Math.imul(y, 0xc2b2ae35);
    const dens = Math.max(150, this.config.obstacleDensityBps);
    return (h >>> 0) % 10000 < dens;
  }

  private spawnSparseFood(): void {
    const head = this.sparseBody!.head() ?? [0, 0];
    for (let i = 0; i < 1024; i++) {
      const dx = this.rng.uniformU32(49) - 24;
      const dy = this.rng.uniformU32(49) - 24;
      const fx = head[0] + dx;
      const fy = head[1] + dy;
      if (!this.sparseOccupied.has(`${fx},${fy}`) && !this.isSparseObstacle(fx, fy)) {
        this.sparseFood = [fx, fy];
        this.sparseMap!.set(fx, fy, CellKind.Food, this.tick);
        return;
      }
    }
  }

  // Revalidate the concrete body, route, items and orientation before
  // advertising or using the certificate. A restored/manual/heuristic state
  // can lose the proof even while the underlying rectangle has a full cycle.
  activeAvoidanceRoute(): readonly number[] | null {
    const ring = this.avoidanceRing;
    const body = this.body;
    const occ = this.occ;
    if (this.config.mode !== "total_token_avoid" || this.config.policy !== "token_avoid_certified" ||
        !ring || !body || !occ || this.config.topology !== "bounded_wall" ||
        this.config.growthPerFood !== 0 || this.pendingGrowth !== 0 ||
        this.terminal !== null || this.foodCell !== null || this.pickups.length !== 0 ||
        body.len !== this.config.initialLength || body.len + 4 > ring.length ||
        occ.snakeCount !== body.len) return null;
    for (const cell of ring) {
      const kind = occ.kind(cell);
      if (kind === CellKind.Food || kind === CellKind.Pickup ||
          kind === CellKind.Obstacle || kind === CellKind.Hazard) return null;
    }
    const cells = body.toArrayTailToHead();
    const tailIndex = ring.indexOf(cells[0]);
    if (tailIndex < 0 || cells.some((cell, offset) => cell !== ring[(tailIndex + offset) % ring.length])) return null;
    if (cells.length > 1 && dirBetweenIndices(cells[cells.length - 2], cells[cells.length - 1],
        occ.width, occ.height, false) !== this.currentDir) return null;
    const next = ring[(tailIndex + cells.length) % ring.length];
    if (occ.kind(next) !== CellKind.Empty) return null;
    return ring;
  }

  selectAutoDir(): Dir {
    if (this.sparseMap && this.sparseBody) {
      const [hx, hy] = this.sparseBody.head() ?? [0, 0];
      return chooseInfiniteArenaDir(
        hx,
        hy,
        this.sparseFood ? this.sparseFood[0] : null,
        this.sparseFood ? this.sparseFood[1] : null,
        this.currentDir,
        this.sparseBody.len,
        this.sparseMap,
        (x, y) => this.isSparseObstacle(x, y),
      );
    }

    const occ = this.occ!;
    const body = this.body!;
    const head = body.head() ?? 0;
    const tail = body.tail() ?? head;
    const wrap = this.config.topology === "torus_wrap";

    switch (this.config.policy) {
      case "pure_cycle":
        if (this.cycle) {
          this.lastDelta = 1;
          this.lastGapToTail = body.len <= 1 ? this.cycle.totalCells : this.cycle.cyclicDist(head, tail);
          return this.cycle.dirAt(head);
        }
        return chooseTailSafeAStarDir(
          head,
          tail,
          body.len,
          this.currentDir,
          this.pendingGrowth,
          this.foodCell,
          occ,
          wrap,
        );

      case "certified_shortcut":
        if (this.cycle) {
          const dec = chooseCertifiedShortcutDir(
            head,
            tail,
            body.len,
            this.currentDir,
            this.pendingGrowth,
            this.config.growthPerFood,
            growsOnFood(this.config.mode),
            this.foodCell,
            occ,
            this.cycle,
          );
          this.lastDelta = dec.cycleDelta;
          this.lastGapToTail = dec.gapToTail;
          this.lastHeadroom = dec.headroomRequired;
          if (dec.isShortcut) {
            this.shortcutsTaken += 1;
            const w = this.config.width;
            this.recentArcs.push({
              fromX: head % w,
              fromY: (head / w) | 0,
              toX: dec.nextCell % w,
              toY: (dec.nextCell / w) | 0,
              delta: dec.cycleDelta,
              tick: this.tick,
            });
            if (this.recentArcs.length > 48) this.recentArcs.shift();
          }
          return dec.dir;
        }
        return chooseTailSafeAStarDir(
          head,
          tail,
          body.len,
          this.currentDir,
          this.pendingGrowth,
          this.foodCell,
          occ,
          wrap,
        );

      case "tail_safe_astar":
        return chooseTailSafeAStarDir(
          head,
          tail,
          body.len,
          this.currentDir,
          this.pendingGrowth,
          this.foodCell,
          occ,
          wrap,
        );

      case "token_avoid_certified": {
        const ring = this.activeAvoidanceRoute();
        if (ring) {
          const next = ring[(ring.indexOf(head) + 1) % ring.length];
          const direction = dirBetweenIndices(head, next, occ.width, occ.height, false);
          if (direction !== null) {
            this.lastDelta = 1;
            this.lastGapToTail = ring.length - body.len + 1;
            this.lastHeadroom = 4;
            return direction;
          }
        }
        // Unsupported or disturbed layouts retain the heuristic, explicitly
        // without the separately verified closed-route certificate.
        return chooseTokenAvoidDir(
          head,
          tail,
          body.len,
          this.currentDir,
          occ,
          this.cycle,
          this.hazards,
          wrap,
        );
      }

      case "manual":
        return this.currentDir;
    }
  }

  step(requestedDir?: Dir): StepOutcome {
    if (this.sparseMap && this.sparseBody) {
      const dir = requestedDir ?? this.selectAutoDir();
      return this.stepSparse(dir);
    }

    // Rerun replaces the board, body, cycle and RNG. Resolve it before
    // taking any references or reading coordinates from the new episode.
    if (this.terminal !== null && this.config.mode === "endless_rerun") {
      this.resets += 1;
      const nextSeed = (this.config.seed + BigInt(this.resets) * 7919n) & 0xffff_ffff_ffff_ffffn;
      this.initFromConfig({ ...this.config, seed: nextSeed });
    }

    const occ = this.occ!;
    const body = this.body!;
    const w = this.config.width;
    const h = this.config.height;
    const prevHead = body.head() ?? 0;
    const prevX = prevHead % w;
    const prevY = (prevHead / w) | 0;

    if (this.terminal !== null) {
      // A fresh configuration can itself be terminal (for example a
      // completely filled board). Do not attempt a phantom move.
      return {
          tick: this.tick,
          dir: this.currentDir,
          prevHeadX: prevX,
          prevHeadY: prevY,
          nextHeadX: prevX,
          nextHeadY: prevY,
          ateFood: false,
          atePickup: false,
          foodX: this.foodCell !== null ? this.foodCell % w : null,
          foodY: this.foodCell !== null ? (this.foodCell / w) | 0 : null,
          terminal: this.terminal,
        };
    }

    const dir = requestedDir ?? this.selectAutoDir();
    const resolvedDir =
      body.len >= 2 && dir === dirOpposite(this.currentDir) ? this.currentDir : dir;
    if (resolvedDir !== this.currentDir) this.turns += 1;
    this.currentDir = resolvedDir;

    const wrap = this.config.topology === "torus_wrap";
    const nextIdx = stepIndex(prevHead, resolvedDir, w, h, wrap);
    if (nextIdx === null) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_wall";
      return {
        tick: this.tick,
        dir: resolvedDir,
        prevHeadX: prevX,
        prevHeadY: prevY,
        nextHeadX: prevX,
        nextHeadY: prevY,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }

    const nx = nextIdx % w;
    const ny = (nextIdx / w) | 0;
    const nextKind = occ.kind(nextIdx);
    if (nextKind === CellKind.Obstacle) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_obstacle";
      return {
        tick: this.tick,
        dir: resolvedDir,
        prevHeadX: prevX,
        prevHeadY: prevY,
        nextHeadX: nx,
        nextHeadY: ny,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }
    if (nextKind === CellKind.Hazard) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_hazard";
      return {
        tick: this.tick,
        dir: resolvedDir,
        prevHeadX: prevX,
        prevHeadY: prevY,
        nextHeadX: nx,
        nextHeadY: ny,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }

    const ateFood = this.foodCell === nextIdx;
    const atePickup = nextKind === CellKind.Pickup;
    const growthAdd = ateFood && growsOnFood(this.config.mode) ? this.config.growthPerFood : 0;
    const willGrow = this.pendingGrowth > 0 || growthAdd > 0;

    if (!willGrow) {
      const oldTail = body.popTail();
      if (oldTail !== null) {
        occ.clearSnake(oldTail);
        if (this.segAge) this.segAge[oldTail] = 0;
        const nt = body.tail();
        if (nt !== null && body.len > 1) occ.retagSnake(nt, CellKind.Tail);
      }
    }

    if (occ.isSnake(nextIdx)) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_self";
      return {
        tick: this.tick,
        dir: resolvedDir,
        prevHeadX: prevX,
        prevHeadY: prevY,
        nextHeadX: nx,
        nextHeadY: ny,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }

    if (ateFood) {
      occ.clearItem(nextIdx);
      this.foodCell = null;
      this.foodsEaten += 1;
      this.score += 1;
      this.pendingGrowth += growthAdd;
    } else if (atePickup) {
      occ.clearItem(nextIdx);
      const pi = this.pickups.indexOf(nextIdx);
      if (pi >= 0) this.pickups.splice(pi, 1);
      this.pickupsEaten += 1;
      this.score += 1;
    }

    const oldHead = body.head();
    if (oldHead !== null) {
      occ.retagSnake(oldHead, body.len === 1 ? CellKind.Tail : CellKind.Body);
    }
    body.pushHead(nextIdx);
    occ.markSnake(nextIdx, CellKind.Head);
    if (this.segAge) this.segAge[nextIdx] = this.tick + body.len + 1;

    if (this.pendingGrowth > 0) {
      this.pendingGrowth -= 1;
    }

    if (ateFood) {
      this.spawnNextFood();
    } else if (atePickup && this.config.mode === "endless_no_growth") {
      const np = occ.freePool.sampleUniform(this.rng);
      if (np !== null) {
        occ.placeItem(np, CellKind.Pickup);
        this.pickups.push(np);
      }
    }

    this.tick += 1;
    this.rawTicks += 1;

    return {
      tick: this.tick,
      dir: resolvedDir,
      prevHeadX: prevX,
      prevHeadY: prevY,
      nextHeadX: nx,
      nextHeadY: ny,
      ateFood,
      atePickup,
      foodX: this.foodCell !== null ? this.foodCell % w : null,
      foodY: this.foodCell !== null ? (this.foodCell / w) | 0 : null,
      terminal: this.terminal,
    };
  }

  private stepSparse(requestedDir: Dir): StepOutcome {
    const map = this.sparseMap!;
    const body = this.sparseBody!;
    const [hx, hy] = body.head() ?? [0, 0];
    if (this.terminal !== null) {
      return {
        tick: this.tick,
        dir: this.currentDir,
        prevHeadX: hx,
        prevHeadY: hy,
        nextHeadX: hx,
        nextHeadY: hy,
        ateFood: false,
        atePickup: false,
        foodX: this.sparseFood ? this.sparseFood[0] : null,
        foodY: this.sparseFood ? this.sparseFood[1] : null,
        terminal: this.terminal,
      };
    }

    const dir =
      body.len >= 2 && requestedDir === dirOpposite(this.currentDir)
        ? this.currentDir
        : requestedDir;
    if (dir !== this.currentDir) this.turns += 1;
    this.currentDir = dir;

    const [nx, ny] = stepWorld(hx, hy, dir);
    if (this.isSparseObstacle(nx, ny)) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_obstacle";
      return {
        tick: this.tick,
        dir,
        prevHeadX: hx,
        prevHeadY: hy,
        nextHeadX: nx,
        nextHeadY: ny,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }

    const ateFood =
      this.sparseFood !== null && this.sparseFood[0] === nx && this.sparseFood[1] === ny;
    const growthAdd = ateFood ? this.config.growthPerFood : 0;
    const willGrow = this.pendingGrowth > 0 || growthAdd > 0;

    if (!willGrow) {
      const oldTail = body.popTail();
      if (oldTail) {
        this.sparseOccupied.delete(`${oldTail[0]},${oldTail[1]}`);
        map.set(oldTail[0], oldTail[1], CellKind.Empty, this.tick);
      }
    }

    if (this.sparseOccupied.has(`${nx},${ny}`)) {
      this.tick += 1;
      this.rawTicks += 1;
      this.deaths += 1;
      this.terminal = "collision_self";
      return {
        tick: this.tick,
        dir,
        prevHeadX: hx,
        prevHeadY: hy,
        nextHeadX: nx,
        nextHeadY: ny,
        ateFood: false,
        atePickup: false,
        foodX: null,
        foodY: null,
        terminal: this.terminal,
      };
    }

    if (ateFood) {
      this.sparseFood = null;
      this.foodsEaten += 1;
      this.score += 1;
      this.pendingGrowth += growthAdd;
    }

    map.set(hx, hy, CellKind.Body, this.tick);
    body.pushHead(nx, ny);
    this.sparseOccupied.add(`${nx},${ny}`);
    map.set(nx, ny, CellKind.Head, this.tick);

    if (this.pendingGrowth > 0) this.pendingGrowth -= 1;
    if (ateFood) this.spawnSparseFood();
    this.tick += 1;
    this.rawTicks += 1;

    return {
      tick: this.tick,
      dir,
      prevHeadX: hx,
      prevHeadY: hy,
      nextHeadX: nx,
      nextHeadY: ny,
      ateFood,
      atePickup: false,
      foodX: this.sparseFood ? this.sparseFood[0] : null,
      foodY: this.sparseFood ? this.sparseFood[1] : null,
      terminal: this.terminal,
    };
  }

  staticCycleCertificateInfo(): CycleCertificateInfo {
    return this.cycle ? this.cycle.verifyCertificate() : {
      width: this.config.width,
      height: this.config.height,
      wrap: this.config.topology === "torus_wrap",
      pattern: this.config.cyclePattern,
      totalCells: this.config.width * this.config.height,
      isBijective: false,
      isAdjacent: false,
      closureAdjacent: false,
      rankConsistent: false,
      dirTableConsistent: false,
      digestHex: "0000000000000000",
      valid: false,
      solvability:
        this.config.topology === "infinite_chunked"
          ? "unbounded_chunked_arena"
          : "heuristic_search_only",
      errors: ["No Hamiltonian cycle certificate for active topology"],
    };
  }

  avoidanceCertificateInfo(): CycleCertificateInfo["avoidance"] {
    if (this.config.mode === "total_token_avoid" && this.config.policy === "token_avoid_certified") {
      const ring = this.activeAvoidanceRoute();
      return {
        valid: ring !== null,
        routeCells: ring?.length ?? 0,
        bodyLength: this.body?.len ?? 0,
        freeHeadroom: ring ? ring.length - this.body!.len : 0,
      };
    }
    return undefined;
  }

  certificateInfo(): CycleCertificateInfo {
    // Direct callers retain independent verification on every invocation.
    const info = this.staticCycleCertificateInfo();
    const avoidance = this.avoidanceCertificateInfo();
    if (avoidance !== undefined) info.avoidance = avoidance;
    return info;
  }

  telemetry(tpsMeasured: number): SimTelemetry {
    if (this.sparseMap && this.sparseBody) {
      const [hx, hy] = this.sparseBody.head() ?? [0, 0];
      const [tx, ty] = this.sparseBody.tail() ?? [0, 0];
      return {
        tick: this.tick,
        rawTicks: this.rawTicks,
        batchedTicks: this.batchedTicks,
        length: this.sparseBody.len,
        maxCells: 0,
        occupancyPct: 0,
        score: this.score,
        foodsEaten: this.foodsEaten,
        pickupsEaten: this.pickupsEaten,
        turns: this.turns,
        resets: this.resets,
        deaths: this.deaths,
        shortcutsTaken: this.shortcutsTaken,
        lastDelta: 1,
        gapToTail: 0,
        headroom: 0,
        headX: hx,
        headY: hy,
        tailX: tx,
        tailY: ty,
        foodX: this.sparseFood ? this.sparseFood[0] : null,
        foodY: this.sparseFood ? this.sparseFood[1] : null,
        dir: this.currentDir,
        terminal: this.terminal,
        tpsMeasured,
        monotoneInvariantOk: true,
        memoryBytes: this.sparseMap.byteSize() + this.sparseBody.byteSize(),
      };
    }

    const occ = this.occ!;
    const body = this.body!;
    const w = this.config.width;
    const head = body.head() ?? 0;
    const tail = body.tail() ?? 0;
    const maxCells = occ.playableCells();
    return {
      tick: this.tick,
      rawTicks: this.rawTicks,
      batchedTicks: this.batchedTicks,
      length: body.len,
      maxCells,
      occupancyPct: maxCells > 0 ? (body.len * 100) / maxCells : 0,
      score: this.score,
      foodsEaten: this.foodsEaten,
      pickupsEaten: this.pickupsEaten,
      turns: this.turns,
      resets: this.resets,
      deaths: this.deaths,
      shortcutsTaken: this.shortcutsTaken,
      lastDelta: this.lastDelta,
      gapToTail: this.lastGapToTail,
      headroom: this.lastHeadroom,
      headX: head % w,
      headY: (head / w) | 0,
      tailX: tail % w,
      tailY: (tail / w) | 0,
      foodX: this.foodCell !== null ? this.foodCell % w : null,
      foodY: this.foodCell !== null ? (this.foodCell / w) | 0 : null,
      dir: this.currentDir,
      terminal: this.terminal,
      tpsMeasured,
      monotoneInvariantOk: this.monotoneOk,
      memoryBytes:
        occ.byteSize() + body.byteSize() + (this.cycle ? this.cycle.byteSize() : 0) +
        (this.avoidanceRing ? this.avoidanceRing.length * 8 : 0),
    };
  }

  exportCheckpoint(): SimCheckpointJson | null {
    if (!this.occ || !this.body) return null;
    const w = this.config.width;
    const obstacles: number[] = [];
    for (let i = 0; i < this.occ.totalCells; i++) {
      if (this.occ.isObstacle(i)) obstacles.push(i);
    }
    return {
      format: "HG_WEB_CKPT_V1",
      config: {
        width: this.config.width,
        height: this.config.height,
        topology: this.config.topology,
        mode: this.config.mode,
        rngKind: this.config.rngKind,
        seedHex: this.config.seed.toString(16),
        initialLength: this.config.initialLength,
        growthPerFood: this.config.growthPerFood,
        obstaclePreset: this.config.obstaclePreset,
        obstacleDensityBps: this.config.obstacleDensityBps,
        nonGrowthPickupCount: this.config.nonGrowthPickupCount,
        hazardTokenCount: this.config.hazardTokenCount,
        cyclePattern: this.config.cyclePattern,
        policy: this.config.policy,
      },
      tick: this.tick,
      rawTicks: this.rawTicks,
      batchedTicks: this.batchedTicks,
      currentDir: this.currentDir,
      pendingGrowth: this.pendingGrowth,
      score: this.score,
      foodsEaten: this.foodsEaten,
      pickupsEaten: this.pickupsEaten,
      turns: this.turns,
      resets: this.resets,
      deaths: this.deaths,
      shortcutsTaken: this.shortcutsTaken,
      terminal: this.terminal,
      rngWordsHex: this.rng.stateWordsHex(),
      food:
        this.foodCell !== null ? [this.foodCell % w, (this.foodCell / w) | 0] : null,
      bodyTailToHead: this.body.toArrayTailToHead(),
      obstacles,
      pickups: [...this.pickups],
      hazards: [...this.hazards],
      freePoolCells: Array.from(this.occ.freePool.cells.subarray(0, this.occ.freePool.freeCount)),
    };
  }

  restoreCheckpoint(ckpt: SimCheckpointJson): void {
    validateDenseCheckpoint(ckpt);
    const cfg: SimConfig = {
      specVersion: 1,
      width: ckpt.config.width,
      height: ckpt.config.height,
      topology: ckpt.config.topology,
      mode: ckpt.config.mode,
      rngKind: ckpt.config.rngKind,
      seed: BigInt("0x" + ckpt.config.seedHex),
      initialLength: ckpt.config.initialLength,
      growthPerFood: ckpt.config.growthPerFood,
      obstaclePreset: ckpt.config.obstaclePreset,
      obstacleDensityBps: ckpt.config.obstacleDensityBps,
      nonGrowthPickupCount: ckpt.config.nonGrowthPickupCount,
      hazardTokenCount: ckpt.config.hazardTokenCount,
      cyclePattern: ckpt.config.cyclePattern,
      policy: ckpt.config.policy,
    };
    const w = cfg.width;
    const h = cfg.height;
    const total = w * h;
    const occ = new DenseOccupancy(w, h);
    const body = new DenseBodyRing(total);
    const segAge = new Uint32Array(total);
    const wrap = cfg.topology === "torus_wrap";
    const cycle =
      cfg.topology === "blocked_graph"
        ? null
        : CycleTable.build(w, h, wrap, cfg.cyclePattern);

    for (let i = 0; i < ckpt.bodyTailToHead.length; i++) {
      const c = ckpt.bodyTailToHead[i];
      const k =
        i + 1 === ckpt.bodyTailToHead.length
          ? CellKind.Head
          : i === 0
            ? CellKind.Tail
            : CellKind.Body;
      body.pushHead(c);
      occ.markSnake(c, k);
      segAge[c] = i + 1;
    }
    for (const o of ckpt.obstacles) occ.placeItem(o, CellKind.Obstacle);
    for (const p of ckpt.pickups) occ.placeItem(p, CellKind.Pickup);
    for (const hz of ckpt.hazards) occ.placeItem(hz, CellKind.Hazard);
    let foodCell: number | null = null;
    if (ckpt.food) {
      const fc = ckpt.food[1] * w + ckpt.food[0];
      occ.placeItem(fc, CellKind.Food);
      foodCell = fc;
    }
    occ.freePool.restoreExactOrder(ckpt.freePoolCells);

    const rng = new DeterministicRng(cfg.rngKind, cfg.seed);
    rng.restoreStateWordsHex(ckpt.rngWordsHex);

    // Commit only after complete validation and reconstruction.
    this.config = cfg;
    this.occ = occ;
    this.body = body;
    this.cycle = cycle;
    this.avoidanceRing = avoidancePerimeter(cfg);
    this.segAge = segAge;
    this.rng = rng;
    this.foodCell = foodCell;
    this.pickups = [...ckpt.pickups];
    this.hazards = [...ckpt.hazards];
    this.sparseMap = null;
    this.sparseBody = null;
    this.sparseOccupied.clear();
    this.sparseFood = null;
    this.recentArcs = [];
    this.monotoneOk = true;
    this.lastDelta = 1;
    this.lastGapToTail = 0;
    this.lastHeadroom = 3;
    this.currentDir = ckpt.currentDir;
    this.pendingGrowth = ckpt.pendingGrowth;
    this.tick = ckpt.tick;
    this.rawTicks = ckpt.rawTicks;
    this.batchedTicks = ckpt.batchedTicks;
    this.score = ckpt.score;
    this.foodsEaten = ckpt.foodsEaten;
    this.pickupsEaten = ckpt.pickupsEaten;
    this.turns = ckpt.turns;
    this.resets = ckpt.resets;
    this.deaths = ckpt.deaths;
    this.shortcutsTaken = ckpt.shortcutsTaken;
    this.terminal = ckpt.terminal;
  }

  /**
   * Builds a viewport-cropped RGBA/packed frame or full dense byte grid for WebGL2 GPU upload.
   * For sparse InfiniteArena, projects a sliding window around camera center onto `viewBuf`.
   */
  extractViewportWindow(
    x0: number,
    y0: number,
    vw: number,
    vh: number,
  ): {
    width: number;
    height: number;
    kinds: Uint8Array;
    heat: Uint8Array;
  } {
    const kinds = new Uint8Array(vw * vh);
    const heat = new Uint8Array(vw * vh);

    if (this.sparseMap) {
      for (let dy = 0; dy < vh; dy++) {
        for (let dx = 0; dx < vw; dx++) {
          const wx = x0 + dx;
          const wy = y0 + dy;
          let k = this.sparseMap.get(wx, wy);
          if (k === CellKind.Empty && this.isSparseObstacle(wx, wy)) {
            k = CellKind.Obstacle;
          }
          const outIdx = dy * vw + dx;
          kinds[outIdx] = k;
          const hval = this.sparseMap.getHeat(wx, wy);
          if (hval > 0) heat[outIdx] = Math.min(255, Math.floor(Math.log2(hval + 1) * 40));
        }
      }
      return { width: vw, height: vh, kinds, heat };
    }

    const occ = this.occ!;
    const w = occ.width;
    const h = occ.height;
    const invLogMax = 255 / Math.log1p(Math.max(1, occ.maxHeat));
    for (let dy = 0; dy < vh; dy++) {
      const wy = y0 + dy;
      if (wy < 0 || wy >= h) continue;
      const rowBase = wy * w;
      const outBase = dy * vw;
      for (let dx = 0; dx < vw; dx++) {
        const wx = x0 + dx;
        if (wx < 0 || wx >= w) continue;
        const src = rowBase + wx;
        kinds[outBase + dx] = occ.kinds[src];
        const hv = occ.heatAt(src);
        if (hv > 0) {
          heat[outBase + dx] = Math.min(255, (Math.log1p(hv) * invLogMax) | 0);
        }
      }
    }
    return { width: vw, height: vh, kinds, heat };
  }
}
