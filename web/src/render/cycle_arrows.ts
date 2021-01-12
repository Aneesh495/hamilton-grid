// Zoomed directional chevron vector field & turning-angle heat highlights along
// visible Hamiltonian cycle edges.

import { ThemePalette } from "./palette.js";

export function renderZoomedCycleChevrons(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  cycleSample: Array<[number, number]>,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  palette: ThemePalette,
): void {
  if (gridW <= 0 || cycleSample.length === 0) return;
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  if (spanX > 28 || spanY > 28) return;

  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;
  if (Math.min(cellW, cellH) < 16) return;

  ctx.save();
  ctx.strokeStyle = palette.cycleLineHex;
  ctx.globalAlpha = 0.72;
  ctx.lineWidth = 1.4;

  const arrowSize = Math.min(cellW, cellH) * 0.16;
  for (let i = 0; i < cycleSample.length; i++) {
    const [a, b] = cycleSample[i];
    const ax = a % gridW;
    const ay = (a / gridW) | 0;
    const bx = b % gridW;
    const by = (b / gridW) | 0;
    const dx = bx - ax;
    const dy = by - ay;
    // Skip wrap-around jump arrows at border
    if (Math.abs(dx) + Math.abs(dy) !== 1) continue;

    const mx = ((ax + bx) * 0.5 + 0.5 - viewMinX) * cellW;
    const my = ((ay + by) * 0.5 + 0.5 - viewMinY) * cellH;
    const len = Math.hypot(dx, dy) || 1;
    const ux = dx / len;
    const uy = dy / len;
    const px = -uy;
    const py = ux;

    ctx.beginPath();
    ctx.moveTo(mx - ux * arrowSize + px * arrowSize * 0.7, my - uy * arrowSize + py * arrowSize * 0.7);
    ctx.lineTo(mx + ux * arrowSize * 0.8, my + uy * arrowSize * 0.8);
    ctx.lineTo(mx - ux * arrowSize - px * arrowSize * 0.7, my - uy * arrowSize - py * arrowSize * 0.7);
    ctx.stroke();
  }

  ctx.restore();
}
