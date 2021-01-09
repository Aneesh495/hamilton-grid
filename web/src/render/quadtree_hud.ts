// Quadtree empty/body block elision HUD renderer visualizing compression efficiency
// and sparse density blocks across zoomed grids.

import { ThemePalette } from "./palette.js";

export function renderQuadtreeBlockOverlay(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  gridH: number,
  originX: number,
  originY: number,
  texW: number,
  texH: number,
  kinds: Uint8Array,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  palette: ThemePalette,
): void {
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  // Only render 16x16 block wireframe at macro/mid-zooms (when blocks >= 8px wide and <= 640px across)
  const blockSize = 16;
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;
  const blockPxW = blockSize * cellW;
  const blockPxH = blockSize * cellH;
  if (blockPxW < 10 || spanX > 640 || gridW <= 32) return;

  const bx0 = Math.max(0, Math.floor(viewMinX / blockSize));
  const by0 = Math.max(0, Math.floor(viewMinY / blockSize));
  const bx1 = Math.min(Math.floor((gridW - 1) / blockSize), Math.floor(viewMaxX / blockSize));
  const by1 = Math.min(Math.floor((gridH - 1) / blockSize), Math.floor(viewMaxY / blockSize));

  ctx.save();
  ctx.lineWidth = 1;
  for (let by = by0; by <= by1; by++) {
    for (let bx = bx0; bx <= bx1; bx++) {
      const wx = bx * blockSize;
      const wy = by * blockSize;
      const sx = (wx - viewMinX) * cellW;
      const sy = (wy - viewMinY) * cellH;

      // Sample center cell & corners of tile inside tex slice to classify active vs elided tile
      let active = false;
      for (let dy = 0; dy < blockSize && !active; dy += 4) {
        const ty = wy + dy - originY;
        if (ty < 0 || ty >= texH) continue;
        for (let dx = 0; dx < blockSize; dx += 4) {
          const tx = wx + dx - originX;
          if (tx < 0 || tx >= texW) continue;
          if (kinds[ty * texW + tx] !== 0) {
            active = true;
            break;
          }
        }
      }

      if (active) {
        ctx.strokeStyle = palette.cycleLineHex;
        ctx.globalAlpha = 0.25;
        ctx.strokeRect(sx, sy, blockPxW, blockPxH);
      }
    }
  }
  ctx.restore();
}
