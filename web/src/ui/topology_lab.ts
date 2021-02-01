// Interactive Graph Topology Lab panel testing checkerboard parity, Tarjan cut vertices,
// dead-end counts, 2x2 obstacle cycle carveability, and live Rust /api/topology-lab queries.

import { runInteractiveTopologyAudit, buildObstacleMaskPattern } from "./obstacle_editor.js";
import { analyzeBrowserGraphTopology, BrowserGraphAnalysis } from "../sim/graph_solver.js";
import { CyclePattern, SimConfig } from "../sim/types.js";

export interface TopologyLabPreset {
  id: string;
  label: string;
  width: number;
  height: number;
  wrap: boolean;
  buildBlocked: (w: number, h: number) => Uint8Array;
}

const TOPOLOGY_PRESETS: TopologyLabPreset[] = [
  {
    id: "open_6x6",
    label: "6x6 Bounded Open",
    width: 6,
    height: 6,
    wrap: false,
    buildBlocked: (w, h) => new Uint8Array(w * h),
  },
  {
    id: "odd_5x5_bounded",
    label: "5x5 Odd Bounded (Parity Fail Cycle)",
    width: 5,
    height: 5,
    wrap: false,
    buildBlocked: (w, h) => new Uint8Array(w * h),
  },
  {
    id: "odd_5x5_torus",
    label: "5x5 Odd Torus (Wrap Restores Cycle)",
    width: 5,
    height: 5,
    wrap: true,
    buildBlocked: (w, h) => new Uint8Array(w * h),
  },
  {
    id: "cut_bridge_6x6",
    label: "6x6 Articulation Bridge",
    width: 6,
    height: 6,
    wrap: false,
    buildBlocked: (w, h) => {
      const m = new Uint8Array(w * h);
      for (let y = 0; y < h; y++) {
        if (y !== 2) m[y * w + 3] = 1;
      }
      return m;
    },
  },
  {
    id: "three_leaves_6x6",
    label: "6x6 Triple Dead-End Leaves",
    width: 6,
    height: 6,
    wrap: false,
    buildBlocked: (w, h) => {
      const m = new Uint8Array(w * h);
      m[1] = 1;
      m[4] = 1;
      m[5 * w + 1] = 1;
      return m;
    },
  },
  {
    id: "block_2x2_8x8",
    label: "8x8 Single 2x2 Obstacle",
    width: 8,
    height: 8,
    wrap: false,
    buildBlocked: (w, h) => {
      const m = new Uint8Array(w * h);
      m[2 * w + 2] = 1;
      m[2 * w + 3] = 1;
      m[3 * w + 2] = 1;
      m[3 * w + 3] = 1;
      return m;
    },
  },
];

export class TopologyLabPanel {
  private readonly host: HTMLElement | null;
  private selectedId = "open_6x6";
  private lastAnalysis: BrowserGraphAnalysis | null = null;
  private nativeResultText = "";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#topology-lab-body");
    if (this.host) {
      this.render();
      this.runSelectedPreset();
    }
  }

  public syncWithConfig(cfg: SimConfig): void {
    if (!this.host || !this.lastAnalysis) return;
    if (cfg.width >= 2 && cfg.height >= 2 && cfg.width <= 32 && cfg.height <= 32) {
      const wrap = cfg.topology === "torus_wrap";
      const mask = buildObstacleMaskPattern(cfg.width, cfg.height, "empty");
      this.lastAnalysis = runInteractiveTopologyAudit(
        cfg.width,
        cfg.height,
        wrap,
        cfg.cyclePattern as CyclePattern,
        mask,
      );
      this.updateOutput();
    }
  }

  private render(): void {
    if (!this.host) return;
    const options = TOPOLOGY_PRESETS.map(
      (p) => `<option value="${p.id}"${p.id === this.selectedId ? " selected" : ""}>${escapeHtml(p.label)}</option>`,
    ).join("");

    this.host.innerHTML = `
      <div class="lab-controls">
        <select id="sel-topology-preset" class="lab-select">${options}</select>
        <div class="btn-row">
          <button id="btn-lab-analyze" class="btn">Analyze In-Browser</button>
          <button id="btn-lab-native" class="btn">Query Native Solver</button>
        </div>
      </div>
      <div id="topology-lab-output" class="trace-box">Select a topology scenario and analyze.</div>
    `;

    const sel = this.host.querySelector("#sel-topology-preset") as HTMLSelectElement | null;
    sel?.addEventListener("change", () => {
      this.selectedId = sel.value;
      this.runSelectedPreset();
    });
    this.host.querySelector("#btn-lab-analyze")?.addEventListener("click", () => {
      this.runSelectedPreset();
    });
    this.host.querySelector("#btn-lab-native")?.addEventListener("click", () => {
      void this.queryNativeSolver();
    });
  }

  public runSelectedPreset(): void {
    const preset = TOPOLOGY_PRESETS.find((p) => p.id === this.selectedId) ?? TOPOLOGY_PRESETS[0];
    const mask = preset.buildBlocked(preset.width, preset.height);
    this.lastAnalysis = analyzeBrowserGraphTopology(
      preset.width,
      preset.height,
      preset.wrap,
      mask,
      0,
    );
    this.updateOutput();
  }

  private async queryNativeSolver(): Promise<void> {
    const preset = TOPOLOGY_PRESETS.find((p) => p.id === this.selectedId) ?? TOPOLOGY_PRESETS[0];
    try {
      const bx = preset.id === "block_2x2_8x8" ? "&bx=1&by=1" : "";
      const url = `/api/topology-lab?w=${preset.width}&h=${preset.height}&wrap=${preset.wrap}${bx}`;
      const res = await fetch(url);
      if (!res.ok) {
        this.nativeResultText = `Native server returned HTTP ${res.status}`;
      } else {
        const data = (await res.json()) as Record<string, unknown>;
        const solv = String(data["solvability"] ?? data["status"] ?? "unknown");
        const arts = String(data["articulation_points"] ?? 0);
        this.nativeResultText = `Rust Solver: ${solv} (cut_vertices=${arts})`;
      }
    } catch {
      this.nativeResultText = "Standalone WebWorker mode (start `hamilton-grid serve` for native REST bridge).";
    }
    this.updateOutput();
  }

  private updateOutput(): void {
    if (!this.host || !this.lastAnalysis) return;
    const outEl = this.host.querySelector("#topology-lab-output");
    if (!outEl) return;

    const a = this.lastAnalysis;
    const cls =
      a.solvability === "certified_cycle"
        ? "ok"
        : a.solvability === "unsolvable_proven"
          ? "err"
          : "warn";

    outEl.innerHTML = `
      <div class="cert-badges"><span class="badge ${cls}">${escapeHtml(a.solvability.toUpperCase())}</span></div>
      <table class="kv-table">
        <tr><td>Dimensions</td><td>${a.width} x ${a.height} (wrap=${a.wrap})</td></tr>
        <tr><td>Playable Cells</td><td>${a.playableVertices} (components=${a.connectedComponents})</td></tr>
        <tr><td>Parity E / O</td><td>${a.bipartiteEven} / ${a.bipartiteOdd}</td></tr>
        <tr><td>Cut Vertices</td><td>${a.articulationPoints}</td></tr>
        <tr><td>Dead-End Deg<=1</td><td>${a.deadEndVertices}</td></tr>
      </table>
      <div class="muted">${escapeHtml(a.reason)}</div>
      ${this.nativeResultText ? `<div class="muted">${escapeHtml(this.nativeResultText)}</div>` : ""}
    `;
  }
}

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
