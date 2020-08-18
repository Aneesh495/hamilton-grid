// Viewport-culled Canvas2D fallback renderer + vector overlay layer for
// Hamiltonian cycle edges, live shortcut jump arcs, and coordinate rulers.

import { CellKind, ShortcutArc } from "../sim/types.js";
import { ThemePalette } from "./palette.js";

export function renderFallbackCanvas2D(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  gridH: number,
  texOriginX: number,
  texOriginY: number,
  texW: number,
  texH: number,
  kinds: Uint8Array,
  heat: Uint8Array,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  showHeatmap: boolean,
  palette: ThemePalette,
): void {
  ctx.fillStyle = palette.bgHex;
  ctx.fillRect(0, 0, canvasW, canvasH);

  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;

  const x0 = Math.max(texOriginX, Math.floor(viewMinX));
  const y0 = Math.max(texOriginY, Math.floor(viewMinY));
  const x1 = Math.min(texOriginX + texW - 1, Math.ceil(viewMaxX));
  const y1 = Math.min(texOriginY + texH - 1, Math.ceil(viewMaxY));

  const stride = Math.max(1, Math.floor(1 / Math.max(0.05, Math.min(cellW, cellH))));
  for (let y = y0; y <= y1; y += stride) {
    for (let x = x0; x <= x1; x += stride) {
      if (gridW > 0 && (x < 0 || y < 0 || x >= gridW || y >= gridH)) continue;
      const idx = (y - texOriginY) * texW + (x - texOriginX);
      const k = kinds[idx] as CellKind;
      const hv = heat[idx];
      if (k === CellKind.Empty && (!showHeatmap || hv === 0)) continue;

      const sx = (x - viewMinX) * cellW;
      const sy = (y - viewMinY) * cellH;
      const pw = Math.max(1.2, cellW * stride);
      const ph = Math.max(1.2, cellH * stride);

      if (k === CellKind.Empty && showHeatmap && hv > 0) {
        ctx.fillStyle = `rgba(249, 115, 22, ${(hv / 255) * 0.55})`;
        ctx.fillRect(sx, sy, pw, ph);
        continue;
      }

      switch (k) {
        case CellKind.Head:
          ctx.fillStyle = palette.headHex;
          break;
        case CellKind.Tail:
          ctx.fillStyle = palette.tailHex;
          break;
        case CellKind.Body:
          ctx.fillStyle = palette.bodyHex;
          break;
        case CellKind.Food:
          ctx.fillStyle = palette.foodHex;
          break;
        case CellKind.Obstacle:
          ctx.fillStyle = palette.obstacleHex;
          break;
        case CellKind.Pickup:
          ctx.fillStyle = palette.pickupHex;
          break;
        case CellKind.Hazard:
          ctx.fillStyle = palette.hazardHex;
          break;
        default:
          continue;
      }
      ctx.fillRect(sx, sy, pw, ph);
    }
  }
}

export function renderVectorOverlay(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  gridW: number,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  showCycle: boolean,
  showShortcuts: boolean,
  cycleEdges: Array<[number, number]>,
  recentArcs: ShortcutArc[],
  palette: ThemePalette,
): void {
  ctx.clearRect(0, 0, canvasW, canvasH);
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;

  if (showCycle && cycleEdges.length > 0 && gridW > 0) {
    ctx.strokeStyle = palette.cycleLineHex;
    ctx.lineWidth = Math.max(1, Math.min(2.5, cellW * 0.14));
    ctx.beginPath();
    for (const [a, b] of cycleEdges) {
      const ax = a % gridW;
      const ay = (a / gridW) | 0;
      const bx = b % gridW;
      const by = (b / gridW) | 0;
      if (Math.abs(ax - bx) > 1 || Math.abs(ay - by) > 1) continue; // skip wrap edges across canvas
      const sx0 = (ax + 0.5 - viewMinX) * cellW;
      const sy0 = (ay + 0.5 - viewMinY) * cellH;
      const sx1 = (bx + 0.5 - viewMinX) * cellW;
      const sy1 = (by + 0.5 - viewMinY) * cellH;
      ctx.moveTo(sx0, sy0);
      ctx.lineTo(sx1, sy1);
    }
    ctx.stroke();
  }

  if (showShortcuts && recentArcs.length > 0) {
    ctx.strokeStyle = palette.shortcutArcHex;
    ctx.fillStyle = palette.shortcutArcHex;
    ctx.lineWidth = Math.max(1.2, Math.min(3.0, cellW * 0.2));
    for (let i = 0; i < recentArcs.length; i++) {
      const arc = recentArcs[i];
      if (
        arc.fromX < viewMinX - 4 ||
        arc.fromX > viewMaxX + 4 ||
        arc.fromY < viewMinY - 4 ||
        arc.fromY > viewMaxY + 4
      ) {
        continue;
      }
      const alpha = (i + 1) / recentArcs.length;
      ctx.globalAlpha = 0.25 + 0.75 * alpha;
      const x0 = (arc.fromX + 0.5 - viewMinX) * cellW;
      const y0 = (arc.fromY + 0.5 - viewMinY) * cellH;
      const x1 = (arc.toX + 0.5 - viewMinX) * cellW;
      const y1 = (arc.toY + 0.5 - viewMinY) * cellH;
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.quadraticCurveTo((x0 + x1) * 0.5, (y0 + y1) * 0.5 - 10, x1, y1);
      ctx.stroke();
    }
    ctx.globalAlpha = 1.0;
  }
}
