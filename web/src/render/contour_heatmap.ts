// Calibrated canvas coordinate ruler ticks and heatmap contour density outlines.

import { ThemePalette } from "./palette.js";

export function renderCoordinateRulerAndContours(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  gridH: number,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  palette: ThemePalette,
): void {
  if (canvasW < 120 || canvasH < 120) return;
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;

  ctx.save();
  ctx.font = "10px monospace";
  ctx.fillStyle = "rgba(148, 163, 184, 0.72)";
  ctx.strokeStyle = "rgba(148, 163, 184, 0.25)";
  ctx.lineWidth = 1;

  // Determine neat world step for axis labels
  const rawStep = spanX / 6;
  const step = chooseNiceStep(rawStep);

  const firstX = Math.ceil(Math.max(0, viewMinX) / step) * step;
  const maxTickX = gridW > 0 ? Math.min(gridW, viewMaxX) : viewMaxX;
  for (let gx = firstX; gx <= maxTickX; gx += step) {
    const px = (gx - viewMinX) * cellW;
    if (px < 18 || px > canvasW - 28) continue;
    ctx.beginPath();
    ctx.moveTo(px, 0);
    ctx.lineTo(px, 6);
    ctx.stroke();
    ctx.fillText(String(Math.round(gx)), px + 2, 14);
  }

  const firstY = Math.ceil(Math.max(0, viewMinY) / step) * step;
  const maxTickY = gridH > 0 ? Math.min(gridH, viewMaxY) : viewMaxY;
  for (let gy = firstY; gy <= maxTickY; gy += step) {
    const py = (gy - viewMinY) * cellH;
    if (py < 20 || py > canvasH - 12) continue;
    ctx.beginPath();
    ctx.moveTo(0, py);
    ctx.lineTo(6, py);
    ctx.stroke();
    ctx.fillText(String(Math.round(gy)), 8, py - 2);
  }

  // Draw clean board boundary box for finite grids
  if (gridW > 0 && gridH > 0) {
    const bx0 = (0 - viewMinX) * cellW;
    const by0 = (0 - viewMinY) * cellH;
    const bw = gridW * cellW;
    const bh = gridH * cellH;
    ctx.strokeStyle = palette.cycleLineHex;
    ctx.globalAlpha = 0.45;
    ctx.lineWidth = 1.5;
    ctx.strokeRect(bx0, by0, bw, bh);
  }

  ctx.restore();
}

function chooseNiceStep(raw: number): number {
  const safe = Math.max(1, raw);
  const exp = Math.pow(10, Math.floor(Math.log10(safe)));
  const frac = safe / exp;
  if (frac <= 1.5) return Math.max(1, exp);
  if (frac <= 3.5) return Math.max(2, 2 * exp);
  if (frac <= 7.5) return Math.max(5, 5 * exp);
  return 10 * exp;
}
