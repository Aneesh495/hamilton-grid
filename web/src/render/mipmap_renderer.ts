// Hierarchical macro minimap renderer showing full 1000x1000 context and
// interactive viewport indicator box when zoomed into sub-regions.

import { CellKind } from "../sim/types.js";
import { ThemePalette } from "./palette.js";

export class MacroMinimap {
  private readonly canvas: HTMLCanvasElement;
  private imgData: ImageData | null;
  private rasterKey: readonly unknown[] | null = null;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const ctx = canvas.getContext("2d");
    this.imgData = ctx && canvas.width > 0 && canvas.height > 0 ? ctx.createImageData(canvas.width, canvas.height) : null;
  }

  render(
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
    snapshotId?: number,
  ): void {
    const ctx = this.canvas.getContext("2d");
    if (!ctx) return;

    const mw = this.canvas.width;
    const mh = this.canvas.height;
    if (mw <= 0 || mh <= 0) { this.rasterKey = null; return; }
    if (!this.imgData || this.imgData.width !== mw || this.imgData.height !== mh) {
      this.imgData = ctx.createImageData(mw, mh);
      this.rasterKey = null;
    }
    const data = this.imgData.data;
    // The controller passes identity only for immutable accepted snapshots.
    // Viewport movement changes the rectangle, not the sampled base raster.
    const key = snapshotId === undefined ? null : [snapshotId, gridW, gridH, texOriginX, texOriginY, texW, texH, kinds, heat, showHeatmap, palette];
    const reuse = key !== null && this.rasterKey !== null && key.every((value, index) => value === this.rasterKey![index]);

    const spanW = gridW > 0 ? gridW : texW;
    const spanH = gridH > 0 ? gridH : texH;
    const bgR = (palette.bgRgb[0] * 255) | 0;
    const bgG = (palette.bgRgb[1] * 255) | 0;
    const bgB = (palette.bgRgb[2] * 255) | 0;

    if (!reuse) {
      for (let py = 0; py < mh; py++) {
        const gy0 = Math.floor((py * spanH) / mh);
        const gy1 = Math.max(gy0 + 1, Math.floor(((py + 1) * spanH) / mh));
        for (let px = 0; px < mw; px++) {
          const gx0 = Math.floor((px * spanW) / mw);
          const gx1 = Math.max(gx0 + 1, Math.floor(((px + 1) * spanW) / mw));

          let bestK = CellKind.Empty;
          let bestP = 0;
          let maxH = 0;
          const stepX = Math.max(1, ((gx1 - gx0) / 3) | 0);
          const stepY = Math.max(1, ((gy1 - gy0) / 3) | 0);

          for (let gy = gy0; gy < gy1; gy += stepY) {
            const ly = gy - texOriginY;
            if (ly < 0 || ly >= texH) continue;
            for (let gx = gx0; gx < gx1; gx += stepX) {
              const lx = gx - texOriginX;
              if (lx < 0 || lx >= texW) continue;
              const idx = ly * texW + lx;
              const k = kinds[idx] as CellKind;
              const p = priority(k);
              if (p > bestP) {
                bestP = p;
                bestK = k;
              }
              if (heat[idx] > maxH) maxH = heat[idx];
            }
          }

          let r = bgR;
          let g = bgG;
          let b = bgB;
          if (bestK === CellKind.Head) {
            r = (palette.headRgb[0] * 255) | 0;
            g = (palette.headRgb[1] * 255) | 0;
            b = (palette.headRgb[2] * 255) | 0;
          } else if (bestK === CellKind.Food) {
            r = (palette.foodRgb[0] * 255) | 0;
            g = (palette.foodRgb[1] * 255) | 0;
            b = (palette.foodRgb[2] * 255) | 0;
          } else if (bestK === CellKind.Body || bestK === CellKind.Tail) {
            r = (palette.bodyRgb[0] * 255) | 0;
            g = (palette.bodyRgb[1] * 255) | 0;
            b = (palette.bodyRgb[2] * 255) | 0;
          } else if (bestK === CellKind.Hazard) {
            r = (palette.hazardRgb[0] * 255) | 0;
            g = (palette.hazardRgb[1] * 255) | 0;
            b = (palette.hazardRgb[2] * 255) | 0;
          } else if (bestK === CellKind.Obstacle) {
            r = (palette.obstacleRgb[0] * 255) | 0;
            g = (palette.obstacleRgb[1] * 255) | 0;
            b = (palette.obstacleRgb[2] * 255) | 0;
          } else if (showHeatmap && maxH > 0) {
            r = Math.min(255, bgR + ((maxH * 140) >> 8));
            g = Math.min(255, bgG + ((maxH * 70) >> 8));
            b = Math.min(255, bgB + ((maxH * 20) >> 8));
          }

          const out = (py * mw + px) * 4;
          data[out] = r;
          data[out + 1] = g;
          data[out + 2] = b;
          data[out + 3] = 255;
        }
      }

      this.rasterKey = key;
    }

    ctx.putImageData(this.imgData, 0, 0);

    // Draw active viewport rectangle
    const rx = ((viewMinX - (gridW > 0 ? 0 : texOriginX)) / spanW) * mw;
    const ry = ((viewMinY - (gridH > 0 ? 0 : texOriginY)) / spanH) * mh;
    const rw = ((viewMaxX - viewMinX) / spanW) * mw;
    const rh = ((viewMaxY - viewMinY) / spanH) * mh;
    ctx.strokeStyle = "#f8fafc";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(
      Math.max(0.5, rx),
      Math.max(0.5, ry),
      Math.max(4, Math.min(mw - 1, rw)),
      Math.max(4, Math.min(mh - 1, rh)),
    );
  }
}

function priority(k: CellKind): number {
  switch (k) {
    case CellKind.Head:
      return 7;
    case CellKind.Food:
      return 6;
    case CellKind.Pickup:
      return 5;
    case CellKind.Hazard:
      return 4;
    case CellKind.Tail:
      return 3;
    case CellKind.Body:
      return 2;
    case CellKind.Obstacle:
      return 1;
    default:
      return 0;
  }
}
