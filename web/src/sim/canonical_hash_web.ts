// Deterministic FNV-1a + SplitMix64 64-bit canonical board state digest in TypeScript
// for cross-checking browser simulation integrity against worker checkpoints.

import { DenseOccupancy } from "./occupancy.js";

const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const MASK64 = 0xffff_ffff_ffff_ffffn;

export function mixU64Hex(
  tick: number,
  bodyCells: number[],
  foodCell: number | null,
  occ: DenseOccupancy | null,
): string {
  let h = FNV_OFFSET;
  const fold64 = (v: bigint): void => {
    h ^= v & MASK64;
    h = (h * FNV_PRIME) & MASK64;
  };

  fold64(BigInt(tick));
  fold64(BigInt(bodyCells.length));
  for (let i = 0; i < bodyCells.length; i++) {
    fold64(BigInt(bodyCells[i]) ^ (BigInt(i) << 32n));
  }
  fold64(foodCell === null ? MASK64 : BigInt(foodCell));
  if (occ) {
    fold64(BigInt(occ.freePool.freeCount));
    fold64(BigInt(occ.obstacleCount));
  }

  let z = (h ^ (h >> 30n)) & MASK64;
  z = (z * 0xbf58476d1ce4e5b9n) & MASK64;
  z = (z ^ (z >> 27n)) & MASK64;
  z = (z * 0x94d049bb133111ebn) & MASK64;
  z = (z ^ (z >> 31n)) & MASK64;
  return z.toString(16).padStart(16, "0");
}
