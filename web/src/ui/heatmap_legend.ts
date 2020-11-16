// Calibrated spatial heatmap legend, Shannon entropy gauge, Gini inequality readout,
// and clickable tile hotspot coordinate jump buttons.

export interface SpatialHeatmapStats {
  activeCells: number;
  totalSampled: number;
  p50: number;
  p95: number;
  maxVal: number;
  entropyBits: number;
  normalizedEntropy: number;
  gini: number;
  hotspots: Array<{ x: number; y: number; val: number }>;
}

export class HeatmapLegendPanel {
  private readonly host: HTMLElement | null;
  private readonly onJumpToCell: (x: number, y: number) => void;
  private lastUpdateMs = 0;

  constructor(root: HTMLElement, onJumpToCell: (x: number, y: number) => void) {
    this.host = root.querySelector("#heatmap-legend-body");
    this.onJumpToCell = onJumpToCell;
  }

  public updateFromSnapshot(
    viewX0: number,
    viewY0: number,
    texW: number,
    texH: number,
    heat: Uint8Array,
    nowMs: number,
  ): void {
    if (!this.host) return;
    if (nowMs - this.lastUpdateMs < 400) return;
    this.lastUpdateMs = nowMs;

    const stats = computeHeatmapStats(viewX0, viewY0, texW, texH, heat);
    const pct = (stats.normalizedEntropy * 100).toFixed(1);
    const hotspotBtns = stats.hotspots
      .map(
        (h, idx) =>
          `<button class="btn hotspot-btn" data-hx="${h.x}" data-hy="${h.y}">#${idx + 1} (${h.x},${h.y})</button>`,
      )
      .join("");

    this.host.innerHTML = `
      <div class="hm-scale">
        <span class="muted">0</span>
        <div class="hm-gradient-bar"></div>
        <span class="muted">log(${stats.maxVal})</span>
      </div>
      <table class="kv-table">
        <tr><td>p50 / p95 / max</td><td>${stats.p50} / ${stats.p95} / ${stats.maxVal}</td></tr>
        <tr><td>Shannon Entropy</td><td>${stats.entropyBits.toFixed(2)} bits (${pct}%)</td></tr>
        <tr><td>Gini Inequality</td><td>${stats.gini.toFixed(3)}</td></tr>
      </table>
      ${hotspotBtns ? `<div class="btn-row">${hotspotBtns}</div>` : `<div class="muted">Waiting for visit density signal...</div>`}
    `;

    this.host.querySelectorAll(".hotspot-btn").forEach((el) => {
      el.addEventListener("click", () => {
        const hx = Number((el as HTMLElement).dataset["hx"] ?? 0);
        const hy = Number((el as HTMLElement).dataset["hy"] ?? 0);
        this.onJumpToCell(hx, hy);
      });
    });
  }
}

export function computeHeatmapStats(
  originX: number,
  originY: number,
  w: number,
  h: number,
  heat: Uint8Array,
): SpatialHeatmapStats {
  const n = Math.min(heat.length, w * h);
  if (n <= 0) {
    return {
      activeCells: 0,
      totalSampled: 0,
      p50: 0,
      p95: 0,
      maxVal: 0,
      entropyBits: 0,
      normalizedEntropy: 0,
      gini: 0,
      hotspots: [],
    };
  }

  // Downsample up to ~4096 cells deterministically for zero-lag main-thread statistics
  const stride = Math.max(1, Math.floor(n / 4096));
  const vals: number[] = [];
  let sum = 0;
  let maxVal = 0;
  const top: Array<{ x: number; y: number; val: number }> = [];

  for (let i = 0; i < n; i += stride) {
    const v = heat[i];
    if (v > 0) {
      vals.push(v);
      sum += v;
      if (v > maxVal) maxVal = v;
      if (top.length < 3 || v > top[top.length - 1].val) {
        const lx = i % w;
        const ly = (i / w) | 0;
        top.push({ x: originX + lx, y: originY + ly, val: v });
        top.sort((a, b) => b.val - a.val);
        if (top.length > 3) top.length = 3;
      }
    }
  }

  vals.sort((a, b) => a - b);
  const p50 = vals.length > 0 ? vals[(vals.length * 0.5) | 0] : 0;
  const p95 = vals.length > 0 ? vals[Math.min(vals.length - 1, (vals.length * 0.95) | 0)] : 0;

  let entropyBits = 0;
  let weighted = 0;
  if (sum > 0) {
    for (let i = 0; i < vals.length; i++) {
      const p = vals[i] / sum;
      entropyBits -= p * Math.log2(p);
      weighted += (i + 1) * vals[i];
    }
  }
  const maxEnt = Math.max(1, Math.log2(Math.max(2, vals.length)));
  const normalizedEntropy = Math.min(1, Math.max(0, entropyBits / maxEnt));
  const gini =
    vals.length > 1 && sum > 0
      ? Math.min(1, Math.max(0, (2 * weighted) / (vals.length * sum) - (vals.length + 1) / vals.length))
      : 0;

  return {
    activeCells: vals.length,
    totalSampled: Math.ceil(n / stride),
    p50,
    p95,
    maxVal,
    entropyBits,
    normalizedEntropy,
    gini,
    hotspots: top,
  };
}
