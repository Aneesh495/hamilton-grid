// Constant-time circular buffers for dense indices and sparse (x, y) world coordinates.

export class DenseBodyRing {
  private readonly buf: Uint32Array;
  private tailIdx = 0;
  private length = 0;
  readonly capacity: number;

  constructor(capacity: number) {
    this.capacity = Math.max(1, capacity);
    this.buf = new Uint32Array(this.capacity);
  }

  get len(): number {
    return this.length;
  }

  head(): number | null {
    if (this.length === 0) return null;
    return this.buf[(this.tailIdx + this.length - 1) % this.capacity];
  }

  neck(): number | null {
    if (this.length < 2) return null;
    return this.buf[(this.tailIdx + this.length - 2) % this.capacity];
  }

  tail(): number | null {
    if (this.length === 0) return null;
    return this.buf[this.tailIdx];
  }

  getFromTail(offset: number): number | null {
    if (offset < 0 || offset >= this.length) return null;
    return this.buf[(this.tailIdx + offset) % this.capacity];
  }

  pushHead(cell: number): boolean {
    if (this.length >= this.capacity) return false;
    this.buf[(this.tailIdx + this.length) % this.capacity] = cell;
    this.length += 1;
    return true;
  }

  popTail(): number | null {
    if (this.length === 0) return null;
    const val = this.buf[this.tailIdx];
    this.tailIdx += 1;
    if (this.tailIdx === this.capacity) this.tailIdx = 0;
    this.length -= 1;
    return val;
  }

  toArrayTailToHead(): number[] {
    const out: number[] = new Array(this.length);
    for (let i = 0; i < this.length; i++) {
      out[i] = this.buf[(this.tailIdx + i) % this.capacity];
    }
    return out;
  }

  byteSize(): number {
    return this.buf.byteLength;
  }
}

export class SparseBodyRing {
  private xs: Int32Array;
  private ys: Int32Array;
  private tailIdx = 0;
  private length = 0;

  constructor(initialCap = 256) {
    const cap = Math.max(64, initialCap);
    this.xs = new Int32Array(cap);
    this.ys = new Int32Array(cap);
  }

  get len(): number {
    return this.length;
  }

  head(): [number, number] | null {
    if (this.length === 0) return null;
    const idx = (this.tailIdx + this.length - 1) % this.xs.length;
    return [this.xs[idx], this.ys[idx]];
  }

  tail(): [number, number] | null {
    if (this.length === 0) return null;
    return [this.xs[this.tailIdx], this.ys[this.tailIdx]];
  }

  getFromTail(offset: number): [number, number] | null {
    if (offset < 0 || offset >= this.length) return null;
    const idx = (this.tailIdx + offset) % this.xs.length;
    return [this.xs[idx], this.ys[idx]];
  }

  pushHead(x: number, y: number): void {
    if (this.length === this.xs.length) this.grow();
    const idx = (this.tailIdx + this.length) % this.xs.length;
    this.xs[idx] = x;
    this.ys[idx] = y;
    this.length += 1;
  }

  popTail(): [number, number] | null {
    if (this.length === 0) return null;
    const val: [number, number] = [this.xs[this.tailIdx], this.ys[this.tailIdx]];
    this.tailIdx = (this.tailIdx + 1) % this.xs.length;
    this.length -= 1;
    return val;
  }

  private grow(): void {
    const oldCap = this.xs.length;
    const newCap = oldCap * 2;
    const nxs = new Int32Array(newCap);
    const nys = new Int32Array(newCap);
    for (let i = 0; i < this.length; i++) {
      const src = (this.tailIdx + i) % oldCap;
      nxs[i] = this.xs[src];
      nys[i] = this.ys[src];
    }
    this.xs = nxs;
    this.ys = nys;
    this.tailIdx = 0;
  }

  byteSize(): number {
    return this.xs.byteLength + this.ys.byteLength;
  }
}
