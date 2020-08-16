// Bit-exact 64-bit deterministic RNGs matching Rust hg-core::rng (SplitMix64, Pcg32,
// Xoroshiro256++, and Lemire unbiased bounded uniform_u32).

import { RngKind } from "./types.js";

const MASK64 = 0xffff_ffff_ffff_ffffn;
const MASK32 = 0xffff_ffffn;

function rotl64(x: bigint, k: number): bigint {
  const s = BigInt(k);
  return ((x << s) | (x >> (64n - s))) & MASK64;
}

function rotr32(x: bigint, k: number): bigint {
  const s = BigInt(k & 31);
  if (s === 0n) return x & MASK32;
  return (((x >> s) | (x << (32n - s))) & MASK32);
}

export class SplitMix64 {
  state: bigint;

  constructor(seed: bigint) {
    this.state = seed & MASK64;
  }

  nextU64(): bigint {
    this.state = (this.state + 0x9e37_79b9_7f4a_7c15n) & MASK64;
    let z = this.state;
    z = ((z ^ (z >> 30n)) * 0xbf58_476d_1ce4_e5b9n) & MASK64;
    z = ((z ^ (z >> 27n)) * 0x94d0_49bb_1331_11ebn) & MASK64;
    return (z ^ (z >> 31n)) & MASK64;
  }
}

export class Pcg32 {
  state: bigint;
  inc: bigint;

  constructor(seed: bigint) {
    const sm = new SplitMix64((seed ^ 0x4d59_5df4_d0f3_3173n) & MASK64);
    const initState = sm.nextU64();
    const initSeq = sm.nextU64();
    this.state = 0n;
    this.inc = ((initSeq << 1n) | 1n) & MASK64;
    this.nextU32();
    this.state = (this.state + initState) & MASK64;
    this.nextU32();
  }

  nextU32(): number {
    const old = this.state;
    this.state = (old * 6364_1362_2384_6793_005n + this.inc) & MASK64;
    const xorshifted = (((old >> 18n) ^ old) >> 27n) & MASK32;
    const rot = Number(old >> 59n);
    return Number(rotr32(xorshifted, rot));
  }

  nextU64(): bigint {
    const hi = BigInt(this.nextU32());
    const lo = BigInt(this.nextU32());
    return ((hi << 32n) | lo) & MASK64;
  }
}

export class Xoroshiro256PlusPlus {
  // Store 4 x 64-bit state words split into 8 x 32-bit unsigned ints for fast hot loops,
  // or BigInt when needed. Fast 32-bit arithmetic avoids BigInt allocation on every tick!
  // Let's use Uint32Array(8) = [lo0, hi0, lo1, hi1, lo2, hi2, lo3, hi3] for 10x faster V8 speed!
  private readonly w = new Uint32Array(8);

  constructor(seed: bigint) {
    const sm = new SplitMix64(seed);
    for (let i = 0; i < 4; i++) {
      const v = sm.nextU64();
      this.w[i * 2] = Number(v & MASK32);
      this.w[i * 2 + 1] = Number((v >> 32n) & MASK32);
    }
    if (
      this.w[0] === 0 &&
      this.w[1] === 0 &&
      this.w[2] === 0 &&
      this.w[3] === 0 &&
      this.w[4] === 0 &&
      this.w[5] === 0 &&
      this.w[6] === 0 &&
      this.w[7] === 0
    ) {
      this.w[0] = 0x7f4a_7c15;
      this.w[1] = 0x9e37_79b9;
    }
  }

  setStateWords(words: bigint[]): void {
    for (let i = 0; i < 4; i++) {
      const v = words[i] & MASK64;
      this.w[i * 2] = Number(v & MASK32);
      this.w[i * 2 + 1] = Number((v >> 32n) & MASK32);
    }
  }

  stateWords(): bigint[] {
    const out: bigint[] = [];
    for (let i = 0; i < 4; i++) {
      out.push((BigInt(this.w[i * 2 + 1]) << 32n) | BigInt(this.w[i * 2]));
    }
    return out;
  }

  nextU64(): bigint {
    const [lo, hi] = this.nextU64Parts();
    return (BigInt(hi) << 32n) | BigInt(lo);
  }

  nextU32High(): number {
    const [, hi] = this.nextU64Parts();
    return hi >>> 0;
  }

  private nextU64Parts(): [number, number] {
    const w = this.w;
    // sum03 = s[0] + s[3]
    const sumLo = (w[0] + w[6]) >>> 0;
    const carry0 = sumLo < w[0] ? 1 : 0;
    const sumHi = (w[1] + w[7] + carry0) >>> 0;

    // rotl23(sum03)
    const rLo = ((sumLo << 23) | (sumHi >>> 9)) >>> 0;
    const rHi = ((sumHi << 23) | (sumLo >>> 9)) >>> 0;

    // result = rotl23(sum03) + s[0]
    const resLo = (rLo + w[0]) >>> 0;
    const carry1 = resLo < rLo ? 1 : 0;
    const resHi = (rHi + w[1] + carry1) >>> 0;

    // t = s[1] << 17
    const tLo = (w[2] << 17) >>> 0;
    const tHi = ((w[3] << 17) | (w[2] >>> 15)) >>> 0;

    // s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3];
    w[4] = (w[4] ^ w[0]) >>> 0;
    w[5] = (w[5] ^ w[1]) >>> 0;
    w[6] = (w[6] ^ w[2]) >>> 0;
    w[7] = (w[7] ^ w[3]) >>> 0;
    w[2] = (w[2] ^ w[4]) >>> 0;
    w[3] = (w[3] ^ w[5]) >>> 0;
    w[0] = (w[0] ^ w[6]) >>> 0;
    w[1] = (w[1] ^ w[7]) >>> 0;

    // s[2] ^= t
    w[4] = (w[4] ^ tLo) >>> 0;
    w[5] = (w[5] ^ tHi) >>> 0;

    // s[3] = rotl45(s[3]) => (lo << 45) = (hi << 13) in high, wait: rotl45 == rotl(45-32=13) swapping words!
    // Wait: (x << 45) | (x >> 19):
    // bit k of rotl45 comes from bit (k - 45) mod 64:
    // newLo (bits 0..31) gets old bits 19..50 => bits 19..31 of oldLo in low 13 bits, and bits 0..18 of oldHi in high 19 bits!
    // newHi (bits 32..63) gets old bits 51..63 and 0..18 => bits 19..31 of oldHi in low 13 bits, and bits 0..18 of oldLo in high 19 bits!
    const s3Lo = w[6];
    const s3Hi = w[7];
    w[6] = ((s3Lo >>> 19) | (s3Hi << 13)) >>> 0;
    w[7] = ((s3Hi >>> 19) | (s3Lo << 13)) >>> 0;

    return [resLo, resHi];
  }
}

export class DeterministicRng {
  readonly kind: RngKind;
  private sm: SplitMix64 | null = null;
  private pcg: Pcg32 | null = null;
  private xoro: Xoroshiro256PlusPlus | null = null;

  constructor(kind: RngKind, seed: bigint) {
    this.kind = kind;
    if (kind === "splitmix64") {
      this.sm = new SplitMix64(seed);
    } else if (kind === "pcg32") {
      this.pcg = new Pcg32(seed);
    } else {
      this.xoro = new Xoroshiro256PlusPlus(seed);
    }
  }

  nextU64(): bigint {
    if (this.sm) return this.sm.nextU64();
    if (this.pcg) return this.pcg.nextU64();
    return this.xoro!.nextU64();
  }

  nextU32(): number {
    if (this.pcg) return this.pcg.nextU32();
    if (this.xoro) return this.xoro.nextU32High();
    return Number((this.sm!.nextU64() >> 32n) & MASK32);
  }

  /**
   * Exact Lemire unbiased bounded uniform sampling in [0, bound) matching Rust `uniform_u32`.
   */
  uniformU32(bound: number): number {
    if (bound <= 1) return 0;
    const b = BigInt(bound >>> 0);
    let x = BigInt(this.nextU32());
    let m = x * b;
    let l = m & MASK32;
    if (l < b) {
      const t = ((1n << 32n) - b) % b;
      while (l < t) {
        x = BigInt(this.nextU32());
        m = x * b;
        l = m & MASK32;
      }
    }
    return Number(m >> 32n);
  }

  fork(salt: bigint): DeterministicRng {
    const derived = (this.nextU64() ^ ((salt * 0x9e37_79b9_7f4a_7c15n) & MASK64)) & MASK64;
    return new DeterministicRng(this.kind, derived);
  }

  stateWordsHex(): string[] {
    if (this.sm) {
      return [this.sm.state.toString(16).padStart(16, "0"), "0", "0", "0"];
    }
    if (this.pcg) {
      return [
        this.pcg.state.toString(16).padStart(16, "0"),
        this.pcg.inc.toString(16).padStart(16, "0"),
        "0",
        "0",
      ];
    }
    return this.xoro!.stateWords().map((w) => w.toString(16).padStart(16, "0"));
  }

  restoreStateWordsHex(wordsHex: string[]): void {
    const words = wordsHex.map((h) => BigInt("0x" + h));
    if (this.sm) {
      this.sm.state = words[0] & MASK64;
    } else if (this.pcg) {
      this.pcg.state = words[0] & MASK64;
      this.pcg.inc = (words[1] | 1n) & MASK64;
    } else if (this.xoro) {
      this.xoro.setStateWords(words);
    }
  }
}

export function unusedHelperSuppressRotl(): typeof rotl64 {
  return rotl64;
}
