// Vector overlay rendering Hamiltonian cycle super-grid decomposition,
// checkerboard bipartite parity shading, and Voronoi territory contours.

import { ThemePalette } from "./palette.js";

export interface DecompositionRenderOptions {
  showParity: boolean;
  showSuperGridTree: boolean;
  showVoronoiContour: boolean;
  alpha: number;
}

export const DEFAULT_DECOMPOSITION_OPTS: DecompositionRenderOptions = {
  showParity: true,
  showSuperGridTree: true,
  showVoronoiContour: false,
  alpha: 0.35,
};

export function renderCycleDecompositionOverlay(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  gridH: number,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  headX: number,
  headY: number,
  tailX: number,
  tailY: number,
  foodX: number | null,
  foodY: number | null,
  palette: ThemePalette,
  opts: DecompositionRenderOptions = DEFAULT_DECOMPOSITION_OPTS,
): void {
  if (gridW <= 0 || gridH <= 0) return;
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  if (spanX > 48 || spanY > 48) {
    return;
  }

  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;
  const x0 = Math.max(0, Math.floor(viewMinX));
  const y0 = Math.max(0, Math.floor(viewMinY));
  const x1 = Math.min(gridW - 1, Math.ceil(viewMaxX));
  const y1 = Math.min(gridH - 1, Math.ceil(viewMaxY));

  ctx.save();

  if (opts.showParity) {
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        if (((x + y) & 1) !== 0) continue;
        const sx = (x - viewMinX) * cellW;
        const sy = (y - viewMinY) * cellH;
        ctx.fillStyle = `rgba(148, 163, 184, ${(opts.alpha * 0.14).toFixed(3)})`;
        ctx.fillRect(sx + 0.5, sy + 0.5, Math.max(1, cellW - 1), Math.max(1, cellH - 1));
      }
    }
  }

  if (opts.showSuperGridTree && gridW >= 4 && gridH >= 4) {
    ctx.strokeStyle = palette.cycleLineHex;
    ctx.globalAlpha = Math.min(0.45, opts.alpha);
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);

    const sx0 = Math.max(0, Math.floor(x0 / 2) * 2);
    const sy0 = Math.max(0, Math.floor(y0 / 2) * 2);
    for (let x = sx0; x <= x1 + 2; x += 2) {
      if (x <= 0 || x >= gridW) continue;
      const px = (x - viewMinX) * cellW;
      ctx.beginPath();
      ctx.moveTo(px, 0);
      ctx.lineTo(px, canvasH);
      ctx.stroke();
    }
    for (let y = sy0; y <= y1 + 2; y += 2) {
      if (y <= 0 || y >= gridH) continue;
      const py = (y - viewMinY) * cellH;
      ctx.beginPath();
      ctx.moveTo(0, py);
      ctx.lineTo(canvasW, py);
      ctx.stroke();
    }
    ctx.setLineDash([]);
  }

  if (opts.showVoronoiContour) {
    ctx.globalAlpha = 0.22;
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const dHead = Math.abs(x - headX) + Math.abs(y - headY);
        const dTail = Math.abs(x - tailX) + Math.abs(y - tailY);
        const dFood = foodX !== null && foodY !== null ? Math.abs(x - foodX) + Math.abs(y - foodY) : 1e9;
        const sx = (x - viewMinX) * cellW;
        const sy = (y - viewMinY) * cellH;
        if (dHead <= dTail && dHead <= dFood) {
          ctx.fillStyle = palette.headHex;
        } else if (dFood <= dHead && dFood <= dTail) {
          ctx.fillStyle = palette.foodHex;
        } else {
          ctx.fillStyle = palette.tailHex;
        }
        ctx.fillRect(sx, sy, cellW, cellH);
      }
    }
  }

  ctx.restore();
}
