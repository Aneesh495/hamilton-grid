// Exact SimSpecV1 TypeScript types matching Rust hg-core::spec bit-for-bit.

export const SIM_SPEC_TAG = "SimSpecV1";
export const SIM_SPEC_VERSION = 1;

export const enum Dir {
  Up = 0,
  Right = 1,
  Down = 2,
  Left = 3,
}

export function dirOpposite(d: Dir): Dir {
  return ((d + 2) & 3) as Dir;
}

export function dirChar(d: Dir): string {
  switch (d) {
    case Dir.Up:
      return "U";
    case Dir.Right:
      return "R";
    case Dir.Down:
      return "D";
    case Dir.Left:
      return "L";
  }
}

export function charToDir(c: string): Dir | null {
  switch (c) {
    case "U":
    case "u":
      return Dir.Up;
    case "R":
    case "r":
      return Dir.Right;
    case "D":
    case "d":
      return Dir.Down;
    case "L":
    case "l":
      return Dir.Left;
    default:
      return null;
  }
}

export function dirDelta(d: Dir): [number, number] {
  switch (d) {
    case Dir.Up:
      return [0, -1];
    case Dir.Right:
      return [1, 0];
    case Dir.Down:
      return [0, 1];
    case Dir.Left:
      return [-1, 0];
  }
}

export const enum CellKind {
  Empty = 0,
  Body = 1,
  Head = 2,
  Tail = 3,
  Food = 4,
  Obstacle = 5,
  Pickup = 6,
  Hazard = 7,
}

export type TopologyKind =
  | "bounded_wall"
  | "torus_wrap"
  | "blocked_graph"
  | "infinite_chunked";

export type GameMode =
  | "finite_standard"
  | "endless_rerun"
  | "endless_no_growth"
  | "total_token_avoid"
  | "infinite_arena";

export type RngKind = "splitmix64" | "pcg32" | "xoroshiro256pp";

export type CyclePattern =
  | "comb_horizontal"
  | "comb_vertical"
  | "concentric_spiral"
  | "block_quad_itai"
  | "torus_strip";

export type PolicyKind =
  | "certified_shortcut"
  | "pure_cycle"
  | "tail_safe_astar"
  | "token_avoid_certified"
  | "manual";

export type ObstaclePreset =
  | "none"
  | "symmetric_pillars"
  | "cross_gates"
  | "deterministic_sparse";

export type TerminalReason =
  | "victory_full_board"
  | "collision_wall"
  | "collision_self"
  | "collision_obstacle"
  | "collision_hazard"
  | "tick_budget_reached"
  | "no_free_spawn"
  | "user_abort";

export interface SimConfig {
  specVersion: number;
  width: number;
  height: number;
  topology: TopologyKind;
  mode: GameMode;
  rngKind: RngKind;
  seed: bigint;
  initialLength: number;
  growthPerFood: number;
  obstaclePreset: ObstaclePreset;
  obstacleDensityBps: number;
  nonGrowthPickupCount: number;
  hazardTokenCount: number;
  cyclePattern: CyclePattern;
  policy: PolicyKind;
}

export interface ShortcutDecisionInfo {
  dir: Dir;
  nextCell: number;
  cycleDelta: number;
  isShortcut: boolean;
  gapToTail: number;
  headroomRequired: number;
}

export interface ShortcutArc {
  fromX: number;
  fromY: number;
  toX: number;
  toY: number;
  delta: number;
  tick: number;
}

export interface StepOutcome {
  tick: number;
  dir: Dir;
  prevHeadX: number;
  prevHeadY: number;
  nextHeadX: number;
  nextHeadY: number;
  ateFood: boolean;
  atePickup: boolean;
  foodX: number | null;
  foodY: number | null;
  terminal: TerminalReason | null;
}

export interface CycleCertificateInfo {
  width: number;
  height: number;
  wrap: boolean;
  pattern: CyclePattern;
  totalCells: number;
  isBijective: boolean;
  isAdjacent: boolean;
  closureAdjacent: boolean;
  rankConsistent: boolean;
  dirTableConsistent: boolean;
  digestHex: string;
  valid: boolean;
  solvability: string;
  errors: string[];
  avoidance?: {
    valid: boolean;
    routeCells: number;
    bodyLength: number;
    freeHeadroom: number;
  };
}

export interface SimTelemetry {
  tick: number;
  rawTicks: number;
  batchedTicks: number;
  length: number;
  maxCells: number;
  occupancyPct: number;
  score: number;
  foodsEaten: number;
  pickupsEaten: number;
  turns: number;
  resets: number;
  deaths: number;
  shortcutsTaken: number;
  lastDelta: number;
  gapToTail: number;
  headroom: number;
  headX: number;
  headY: number;
  tailX: number;
  tailY: number;
  foodX: number | null;
  foodY: number | null;
  dir: Dir;
  terminal: TerminalReason | null;
  tpsMeasured: number;
  monotoneInvariantOk: boolean;
  memoryBytes: number;
}

export interface SimCheckpointJson {
  format: "HG_WEB_CKPT_V1";
  config: {
    width: number;
    height: number;
    topology: TopologyKind;
    mode: GameMode;
    rngKind: RngKind;
    seedHex: string;
    initialLength: number;
    growthPerFood: number;
    obstaclePreset: ObstaclePreset;
    obstacleDensityBps: number;
    nonGrowthPickupCount: number;
    hazardTokenCount: number;
    cyclePattern: CyclePattern;
    policy: PolicyKind;
  };
  tick: number;
  rawTicks: number;
  batchedTicks: number;
  currentDir: Dir;
  pendingGrowth: number;
  score: number;
  foodsEaten: number;
  pickupsEaten: number;
  turns: number;
  resets: number;
  deaths: number;
  shortcutsTaken: number;
  terminal: TerminalReason | null;
  rngWordsHex: string[];
  food: [number, number] | null;
  bodyTailToHead: number[];
  obstacles: number[];
  pickups: number[];
  hazards: number[];
  freePoolCells: number[];
}

export function defaultConfig1000(): SimConfig {
  return {
    specVersion: SIM_SPEC_VERSION,
    width: 1000,
    height: 1000,
    topology: "bounded_wall",
    mode: "finite_standard",
    rngKind: "xoroshiro256pp",
    seed: 20261213n,
    initialLength: 3,
    growthPerFood: 1,
    obstaclePreset: "none",
    obstacleDensityBps: 0,
    nonGrowthPickupCount: 0,
    hazardTokenCount: 0,
    cyclePattern: "comb_horizontal",
    policy: "certified_shortcut",
  };
}
