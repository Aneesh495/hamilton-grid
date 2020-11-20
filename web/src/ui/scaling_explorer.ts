// Interactive empirical T(N) scaling-law curve plotter and tiny BFS state-graph
// auditor inside the browser inspector panel.

import { exploreTinyStateGraph } from "../sim/state_graph.js";

export interface ScalingCurvePoint {
  dim: number;
  cells: number;
  pureTicks: number;
  shortcutTicks: number;
}

const REFERENCE_SCALING_POINTS: ScalingCurvePoint[] = [
  { dim: 12, cells: 144, pureTicks: 9240, shortcutTicks: 1840 },
  { dim: 16, cells: 256, pureTicks: 31100, shortcutTicks: 5490 },
  { dim: 24, cells: 576, pureTicks: 158200, shortcutTicks: 24100 },
  { dim: 32, cells: 1024, pureTicks: 498000, shortcutTicks: 68200 },
  { dim: 48, cells: 2304, pureTicks: 2580000, shortcutTicks: 334000 },
  { dim: 64, cells: 4096, pureTicks: 8140000, shortcutTicks: 1012000 },
];

export class ScalingExplorerPanel {
  private readonly host: HTMLElement | null;
  private lastGraphReport = "";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#scaling-explorer-body");
    if (this.host) {
      this.render();
    }
  }

  private render(): void {
    if (!this.host) return;
    this.host.innerHTML = `
      <canvas id="scaling-curve-canvas" width="268" height="118"></canvas>
      <div class="btn-row">
        <button id="btn-run-bfs-graph" class="btn">Run Tiny State-Graph BFS</button>
      </div>
      <div id="scaling-graph-out" class="muted">${this.lastGraphReport || "Compares Pure Cycle vs Certified Shortcut fill ticks across N."}</div>
    `;

    this.drawChart();
    this.host.querySelector("#btn-run-bfs-graph")?.addEventListener("click", () => {
      const r22 = exploreTinyStateGraph(2, 2, false, 2000);
      const r24 = exploreTinyStateGraph(2, 4, false, 4000);
      const r33 = exploreTinyStateGraph(3, 3, true, 4000);
      const totalDeadEnds = r22.hamiltonianDeadEnds + r24.hamiltonianDeadEnds + r33.hamiltonianDeadEnds;
      const outEl = this.host?.querySelector("#scaling-graph-out");
      this.lastGraphReport = `BFS Audited 2x2 (${r22.statesVisited}), 2x4 (${r24.statesVisited}), 3x3 Torus (${r33.statesVisited}): dead_ends=${totalDeadEnds}, min_victory_ticks=${r24.minTicksToVictory ?? "-"}`;
      if (outEl) {
        outEl.textContent = this.lastGraphReport;
      }
    });
  }

  private drawChart(): void {
    const canvas = this.host?.querySelector("#scaling-curve-canvas") as HTMLCanvasElement | null;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const w = canvas.width;
    const h = canvas.height;
    ctx.fillStyle = "#080d17";
    ctx.fillRect(0, 0, w, h);

    const padL = 28;
    const padR = 10;
    const padT = 12;
    const padB = 20;
    const plotW = w - padL - padR;
    const plotH = h - padT - padB;

    const minX = Math.log10(REFERENCE_SCALING_POINTS[0].cells);
    const maxX = Math.log10(REFERENCE_SCALING_POINTS[REFERENCE_SCALING_POINTS.length - 1].cells);
    const minY = Math.log10(1500);
    const maxY = Math.log10(10_000_000);

    // Grid lines
    ctx.strokeStyle = "#1e293b";
    ctx.lineWidth = 1;
    for (let i = 0; i <= 3; i++) {
      const y = padT + (i / 3) * plotH;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(w - padR, y);
      ctx.stroke();
    }

    const toPx = (cells: number, ticks: number): [number, number] => {
      const lx = (Math.log10(cells) - minX) / Math.max(0.01, maxX - minX);
      const ly = (Math.log10(Math.max(1, ticks)) - minY) / Math.max(0.01, maxY - minY);
      return [padL + lx * plotW, padT + (1 - ly) * plotH];
    };

    // Pure cycle curve
    ctx.strokeStyle = "#f97316";
    ctx.lineWidth = 2;
    ctx.beginPath();
    REFERENCE_SCALING_POINTS.forEach((p, idx) => {
      const [px, py] = toPx(p.cells, p.pureTicks);
      if (idx === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    });
    ctx.stroke();

    // Shortcut curve
    ctx.strokeStyle = "#2dd4bf";
    ctx.lineWidth = 2;
    ctx.beginPath();
    REFERENCE_SCALING_POINTS.forEach((p, idx) => {
      const [px, py] = toPx(p.cells, p.shortcutTicks);
      if (idx === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    });
    ctx.stroke();

    ctx.font = "10px monospace";
    ctx.fillStyle = "#f97316";
    ctx.fillText("Pure Cycle", padL + 4, padT + 10);
    ctx.fillStyle = "#2dd4bf";
    ctx.fillText("Shortcut (~8x faster)", padL + 78, padT + 10);
    ctx.fillStyle = "#94a3b8";
    ctx.fillText("log10(Cells): 12^2 .. 64^2", padL, h - 5);
  }
}
