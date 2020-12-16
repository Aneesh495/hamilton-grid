// Procedural 5-biome infinite-arena chunk generator matching Rust `hg-arena/src/biome.rs`
// with ARENA_CHUNK_DIM = 64 and deterministic coordinate hashing.

import { CellKind } from "./types.js";

export const ARENA_CHUNK_DIM = 64;

export type ArenaBiomeKind =
  | "open_plains"
  | "ruined_pillars"
  | "crystal_fields"
  | "maze_corridors"
  | "hazard_belts";

export function hash2d(x: number, y: number, seed: number): number {
  let h = (Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + (seed | 0)) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177) >>> 0;
  return (h ^ (h >>> 16)) >>> 0;
}

export function chunkBiomeAt(cx: number, cy: number, seed: number): ArenaBiomeKind {
  if (cx === 0 && cy === 0) return "open_plains";
  const rx = Math.floor(cx / 4);
  const ry = Math.floor(cy / 4);
  const h = hash2d(rx, ry, seed ^ 0x51a7_cafe);
  switch (h % 5) {
    case 0:
      return "open_plains";
    case 1:
      return "ruined_pillars";
    case 2:
      return "crystal_fields";
    case 3:
      return "maze_corridors";
    default:
      return "hazard_belts";
  }
}

export function generateArenaChunkCells(cx: number, cy: number, seed: number): {
  biome: ArenaBiomeKind;
  cells: Uint8Array;
  obstacles: number;
  hazards: number;
  pickups: number;
} {
  const biome = chunkBiomeAt(cx, cy, seed);
  const cells = new Uint8Array(ARENA_CHUNK_DIM * ARENA_CHUNK_DIM);
  let obstacles = 0;
  let hazards = 0;
  let pickups = 0;

  for (let ly = 0; ly < ARENA_CHUNK_DIM; ly++) {
    for (let lx = 0; lx < ARENA_CHUNK_DIM; lx++) {
      const wx = cx * ARENA_CHUNK_DIM + lx;
      const wy = cy * ARENA_CHUNK_DIM + ly;
      if (Math.abs(wx) <= 18 && Math.abs(wy) <= 18) continue;

      const h = hash2d(wx, wy, seed) % 10_000;
      let kind = CellKind.Empty;
      if (biome === "ruined_pillars" && Math.abs(lx) % 8 === 3 && Math.abs(ly) % 8 === 3) {
        kind = CellKind.Obstacle;
      } else if (biome === "crystal_fields" && h < 210) {
        kind = h < 90 ? CellKind.Obstacle : CellKind.Pickup;
      } else if (biome === "maze_corridors" && lx % 6 === 2 && ly % 7 !== 3) {
        kind = CellKind.Obstacle;
      } else if (biome === "hazard_belts" && h < 130) {
        kind = h < 50 ? CellKind.Hazard : CellKind.Obstacle;
      } else if (h < 45) {
        kind = CellKind.Pickup;
      }

      if (kind === CellKind.Obstacle) obstacles++;
      else if (kind === CellKind.Hazard) hazards++;
      else if (kind === CellKind.Pickup) pickups++;
      cells[ly * ARENA_CHUNK_DIM + lx] = kind;
    }
  }

  return { biome, cells, obstacles, hazards, pickups };
}
