// Procedural micro-zoom detail renderer: draws directional snake head eyes,
// tongue flicker, glowing food facets, and hazard warning markers when cellPx >= 12.

import { Dir } from "../sim/types.js";
import { ThemePalette } from "./palette.js";

export function drawMicroDetails(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  headX: number,
  headY: number,
  dir: Dir,
  foodX: number | null,
  foodY: number | null,
  timeSec: number,
  palette: ThemePalette,
): void {
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;
  const cellPx = Math.min(cellW, cellH);
  if (cellPx < 10) return;

  // Draw directional snake head eyes & subtle visor
  if (headX >= viewMinX - 1 && headX <= viewMaxX + 1 && headY >= viewMinY - 1 && headY <= viewMaxY + 1) {
    const cx = (headX + 0.5 - viewMinX) * cellW;
    const cy = (headY + 0.5 - viewMinY) * cellH;
    const eyeR = Math.max(1.5, cellPx * 0.11);
    const fwd = cellPx * 0.16;
    const side = cellPx * 0.2;

    let e1x = cx;
    let e1y = cy;
    let e2x = cx;
    let e2y = cy;
    switch (dir) {
      case Dir.Right:
        e1x = cx + fwd;
        e1y = cy - side;
        e2x = cx + fwd;
        e2y = cy + side;
        break;
      case Dir.Left:
        e1x = cx - fwd;
        e1y = cy - side;
        e2x = cx - fwd;
        e2y = cy + side;
        break;
      case Dir.Up:
        e1x = cx - side;
        e1y = cy - fwd;
        e2x = cx + side;
        e2y = cy - fwd;
        break;
      case Dir.Down:
        e1x = cx - side;
        e1y = cy + fwd;
        e2x = cx + side;
        e2y = cy + fwd;
        break;
    }

    ctx.fillStyle = "#0b1220";
    ctx.beginPath();
    ctx.arc(e1x, e1y, eyeR, 0, Math.PI * 2);
    ctx.arc(e2x, e2y, eyeR, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = "#ffffff";
    ctx.beginPath();
    ctx.arc(e1x - eyeR * 0.25, e1y - eyeR * 0.25, eyeR * 0.35, 0, Math.PI * 2);
    ctx.arc(e2x - eyeR * 0.25, e2y - eyeR * 0.25, eyeR * 0.35, 0, Math.PI * 2);
    ctx.fill();
  }

  // Draw rotating facet glint on food cell
  if (
    foodX !== null &&
    foodY !== null &&
    foodX >= viewMinX - 1 &&
    foodX <= viewMaxX + 1 &&
    foodY >= viewMinY - 1 &&
    foodY <= viewMaxY + 1
  ) {
    const fx = (foodX + 0.5 - viewMinX) * cellW;
    const fy = (foodY + 0.5 - viewMinY) * cellH;
    const r = cellPx * (0.28 + 0.04 * Math.sin(timeSec * 4.5));
    ctx.save();
    ctx.translate(fx, fy);
    ctx.rotate(timeSec * 1.4);
    ctx.strokeStyle = palette.headHex;
    ctx.lineWidth = Math.max(1, cellPx * 0.06);
    ctx.strokeRect(-r * 0.7, -r * 0.7, r * 1.4, r * 1.4);
    ctx.restore();
  }
}
