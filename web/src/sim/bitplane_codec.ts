// Browser-compatible 3-bit HGBITP01 bitplane occupancy codec matching Rust hg-core::bitplane_codec.

const BITPLANE_MAGIC = [0x48, 0x47, 0x42, 0x49, 0x54, 0x50, 0x30, 0x31]; // "HGBITP01"
const TILE_DIM = 16;

export interface BitplaneEncodeResult {
  bytes: Uint8Array;
  rawBytes: number;
  packedBytes: number;
  compressionRatio: number;
  uniformTilesElided: number;
}

export function pack3BitCells(kinds: Uint8Array): Uint8Array {
  const out = new Uint8Array(Math.ceil((kinds.length * 3) / 8));
  let bitPos = 0;
  for (let i = 0; i < kinds.length; i++) {
    const v = kinds[i] & 0x07;
    const byteIdx = bitPos >> 3;
    const bitOff = bitPos & 7;
    out[byteIdx] |= v << bitOff;
    if (bitOff > 5 && byteIdx + 1 < out.length) {
      out[byteIdx + 1] |= v >> (8 - bitOff);
    }
    bitPos += 3;
  }
  return out;
}

export function unpack3BitCells(packed: Uint8Array, cellCount: number): Uint8Array {
  const needed = Math.ceil((cellCount * 3) / 8);
  if (packed.length < needed) {
    throw new Error(`HGBITP01 3-bit buffer truncated: need ${needed}, got ${packed.length}`);
  }
  const out = new Uint8Array(cellCount);
  let bitPos = 0;
  for (let i = 0; i < cellCount; i++) {
    const byteIdx = bitPos >> 3;
    const bitOff = bitPos & 7;
    let v = (packed[byteIdx] >> bitOff) & 0x07;
    if (bitOff > 5 && byteIdx + 1 < packed.length) {
      v |= (packed[byteIdx + 1] << (8 - bitOff)) & 0x07;
    }
    out[i] = v;
    bitPos += 3;
  }
  return out;
}

export function encodeOccupancyBitplane(
  width: number,
  height: number,
  kinds: Uint8Array,
): BitplaneEncodeResult {
  const tilesX = Math.ceil(width / TILE_DIM);
  const tilesY = Math.ceil(height / TILE_DIM);
  const chunks: Uint8Array[] = [];
  const hdr = new Uint8Array(16);
  for (let i = 0; i < 8; i++) hdr[i] = BITPLANE_MAGIC[i];
  const dv = new DataView(hdr.buffer);
  dv.setUint32(8, width, true);
  dv.setUint32(12, height, true);
  chunks.push(hdr);

  let totalLen = 16;
  let uniformTilesElided = 0;

  for (let ty = 0; ty < tilesY; ty++) {
    for (let tx = 0; tx < tilesX; tx++) {
      const x0 = tx * TILE_DIM;
      const y0 = ty * TILE_DIM;
      const tw = Math.min(TILE_DIM, width - x0);
      const th = Math.min(TILE_DIM, height - y0);
      const tileBuf = new Uint8Array(tw * th);
      const first = kinds[y0 * width + x0] & 0x07;
      let allSame = true;
      let kIdx = 0;
      for (let dy = 0; dy < th; dy++) {
        const rowOff = (y0 + dy) * width + x0;
        for (let dx = 0; dx < tw; dx++) {
          const kv = kinds[rowOff + dx] & 0x07;
          if (kv !== first) allSame = false;
          tileBuf[kIdx++] = kv;
        }
      }

      if (allSame) {
        chunks.push(new Uint8Array([0x80 | first]));
        totalLen += 1;
        uniformTilesElided++;
      } else {
        const packed = pack3BitCells(tileBuf);
        const block = new Uint8Array(1 + packed.length);
        block[0] = 0x01;
        block.set(packed, 1);
        chunks.push(block);
        totalLen += block.length;
      }
    }
  }

  const bytes = new Uint8Array(totalLen);
  let pos = 0;
  for (const c of chunks) {
    bytes.set(c, pos);
    pos += c.length;
  }

  return {
    bytes,
    rawBytes: kinds.length,
    packedBytes: bytes.length,
    compressionRatio: kinds.length > 0 ? bytes.length / kinds.length : 1,
    uniformTilesElided,
  };
}

export function decodeOccupancyBitplane(bytes: Uint8Array): {
  width: number;
  height: number;
  kinds: Uint8Array;
} {
  if (bytes.length < 16) throw new Error("HGBITP01 header truncated");
  for (let i = 0; i < 8; i++) {
    if (bytes[i] !== BITPLANE_MAGIC[i]) throw new Error("HGBITP01 invalid magic");
  }
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const width = dv.getUint32(8, true);
  const height = dv.getUint32(12, true);
  const kinds = new Uint8Array(width * height);
  const tilesX = Math.ceil(width / TILE_DIM);
  const tilesY = Math.ceil(height / TILE_DIM);

  let cur = 16;
  for (let ty = 0; ty < tilesY; ty++) {
    for (let tx = 0; tx < tilesX; tx++) {
      if (cur >= bytes.length) throw new Error("HGBITP01 truncated tile stream");
      const tag = bytes[cur++];
      const x0 = tx * TILE_DIM;
      const y0 = ty * TILE_DIM;
      const tw = Math.min(TILE_DIM, width - x0);
      const th = Math.min(TILE_DIM, height - y0);
      const count = tw * th;

      if ((tag & 0x80) !== 0) {
        const fill = tag & 0x07;
        for (let dy = 0; dy < th; dy++) {
          const rowOff = (y0 + dy) * width + x0;
          kinds.fill(fill, rowOff, rowOff + tw);
        }
      } else if (tag === 0x01) {
        const packedLen = Math.ceil((count * 3) / 8);
        if (cur + packedLen > bytes.length) throw new Error("HGBITP01 packed tile EOF");
        const tileVals = unpack3BitCells(bytes.subarray(cur, cur + packedLen), count);
        cur += packedLen;
        let kIdx = 0;
        for (let dy = 0; dy < th; dy++) {
          const rowOff = (y0 + dy) * width + x0;
          for (let dx = 0; dx < tw; dx++) {
            kinds[rowOff + dx] = tileVals[kIdx++];
          }
        }
      } else {
        throw new Error(`HGBITP01 unknown tile tag 0x${tag.toString(16)}`);
      }
    }
  }

  return { width, height, kinds };
}
