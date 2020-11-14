// Live shortcut jump ribbon & headroom arc overlay renderer for high-clarity
// visualization of safe rank jumps across large boards.

import { ShortcutArc } from "../sim/types.js";
import { ThemePalette } from "./palette.js";

export interface ShortcutRibbonStats {
  visibleArcs: number;
  maxDelta: number;
  meanDelta: number;
}

export function renderShortcutRibbons(
  ctx: CanvasRenderingContext2D,
  canvasW: number,
  canvasH: number,
  arcs: ShortcutArc[],
  currentTick: number,
  headX: number,
  headY: number,
  tailX: number,
  tailY: number,
  viewMinX: number,
  viewMinY: number,
  viewMaxX: number,
  viewMaxY: number,
  palette: ThemePalette,
): ShortcutRibbonStats {
  const spanX = Math.max(1, viewMaxX - viewMinX);
  const spanY = Math.max(1, viewMaxY - viewMinY);
  const cellW = canvasW / spanX;
  const cellH = canvasH / spanY;

  let visibleArcs = 0;
  let maxDelta = 0;
  let sumDelta = 0;

  ctx.save();

  for (let i = 0; i < arcs.length; i++) {
    const a = arcs[i];
    const age = Math.max(0, currentTick - a.tick);
    const fade = Math.max(0.15, 1 - age / 400);

    const x0 = (a.fromX + 0.5 - viewMinX) * cellW;
    const y0 = (a.fromY + 0.5 - viewMinY) * cellH;
    const x1 = (a.toX + 0.5 - viewMinX) * cellW;
    const y1 = (a.toY + 0.5 - viewMinY) * cellH;

    if (
      Math.max(x0, x1) < -40 ||
      Math.min(x0, x1) > canvasW + 40 ||
      Math.max(y0, y1) < -40 ||
      Math.min(y0, y1) > canvasH + 40
    ) {
      continue;
    }

    visibleArcs++;
    sumDelta += a.delta;
    if (a.delta > maxDelta) maxDelta = a.delta;

    const dx = x1 - x0;
    const dy = y1 - y0;
    const dist = Math.hypot(dx, dy);
    // Avoid drawing discontinuous torus-wrapping chords across full screen
    if (dist > Math.min(canvasW, canvasH) * 0.45 && a.delta > 1) {
      continue;
    }

    const cx = (x0 + x1) * 0.5 - dy * 0.22;
    const cy = (y0 + y1) * 0.5 + dx * 0.22;

    ctx.strokeStyle = palette.shortcutArcHex;
    ctx.globalAlpha = fade * 0.85;
    ctx.lineWidth = i === arcs.length - 1 ? 2.4 : 1.4;
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.quadraticCurveTo(cx, cy, x1, y1);
    ctx.stroke();

    // Draw destination arrowhead dot
    ctx.fillStyle = palette.shortcutArcHex;
    ctx.beginPath();
    ctx.arc(x1, y1, i === arcs.length - 1 ? 3.5 : 2.2, 0, Math.PI * 2);
    ctx.fill();

    // Annotate cycle delta when zoomed in sufficiently
    if (cellW >= 14 && (i >= arcs.length - 4 || a.delta >= 16)) {
      ctx.font = "600 10px monospace";
      ctx.fillStyle = palette.headHex;
      ctx.fillText(`+${a.delta}`, cx + 4, cy - 4);
    }
  }

  // Highlight active head/tail safety chord if zoomed close enough
  if (cellW >= 4 && spanX <= 120) {
    const hx = (headX + 0.5 - viewMinX) * cellW;
    const hy = (headY + 0.5 - viewMinY) * cellH;
    const tx = (tailX + 0.5 - viewMinX) * cellW;
    const ty = (tailY + 0.5 - viewMinY) * cellH;
    ctx.strokeStyle = palette.tailHex;
    ctx.globalAlpha = 0.35;
    ctx.lineWidth = 1.25;
    ctx.setLineDash([5, 5]);
    ctx.beginPath();
    ctx.moveTo(hx, hy);
    ctx.lineTo(tx, ty);
    ctx.stroke();
    ctx.setLineDash([]);
  }

  ctx.restore();

  return {
    visibleArcs,
    maxDelta,
    meanDelta: visibleArcs > 0 ? sumDelta / visibleArcs : 0,
  };
}
