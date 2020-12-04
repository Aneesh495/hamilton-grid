// Interactive Policy Duel, 3-bit Bitplane Compressor, and 2x2 Plaquette Turn Optimizer
// panel inside the browser telemetry drawer.

import { encodeOccupancyBitplane, decodeOccupancyBitplane } from "../sim/bitplane_codec.js";
import { CycleTable } from "../sim/cycle.js";
import { optimizeBrowserCycleTurns } from "../sim/turn_optimizer.js";
import { WorkerSnapshotPayload } from "../sim/worker.js";

export class TournamentPanel {
  private readonly host: HTMLElement | null;
  private latestSnap: WorkerSnapshotPayload | null = null;
  private statusText = "Run 2x2 plaquette surgery, bitplane compression, or agent duel.";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#tournament-panel-body");
    if (this.host) {
      this.render();
    }
  }

  public setLatestSnapshot(snap: WorkerSnapshotPayload): void {
    this.latestSnap = snap;
  }

  private render(): void {
    if (!this.host) return;
    this.host.innerHTML = `
      <div class="btn-row">
        <button id="btn-opt-turns" class="btn">Optimize 16x16 Turns</button>
        <button id="btn-bitplane-bench" class="btn">Encode HGBITP01</button>
        <button id="btn-native-duel" class="btn">Native Duel</button>
      </div>
      <div id="tournament-out" class="muted">${this.statusText}</div>
    `;

    this.host.querySelector("#btn-opt-turns")?.addEventListener("click", () => {
      const tbl = CycleTable.build(16, 16, false, "block_quad_itai");
      if (!tbl) return;
      const res = optimizeBrowserCycleTurns(tbl, 4);
      this.statusText = `16x16 BlockQuad: ${res.report.initialTurns} -> ${res.report.finalTurns} turns (-${res.report.turnsReduced}, ${res.report.reductionPct.toFixed(1)}%, flips=${res.report.flipsAccepted}, max_corridor=${res.report.maxCorridorLen})`;
      const el = this.host?.querySelector("#tournament-out");
      if (el) el.textContent = this.statusText;
    });

    this.host.querySelector("#btn-bitplane-bench")?.addEventListener("click", () => {
      if (this.latestSnap) {
        this.statusText = this.summarizeBitplane(this.latestSnap);
      } else {
        this.statusText = "Waiting for initial worker snapshot...";
      }
      const el = this.host?.querySelector("#tournament-out");
      if (el) el.textContent = this.statusText;
    });

    this.host.querySelector("#btn-native-duel")?.addEventListener("click", () => {
      void this.runNativeDuel();
    });
  }

  public summarizeBitplane(snap: WorkerSnapshotPayload): string {
    const enc = encodeOccupancyBitplane(snap.gridW, snap.gridH, snap.kinds);
    const dec = decodeOccupancyBitplane(enc.bytes);
    const valid = dec.kinds.length === snap.kinds.length;
    return `HGBITP01: ${enc.packedBytes} B / ${enc.rawBytes} B (${(enc.compressionRatio * 100).toFixed(2)}%, elided=${enc.uniformTilesElided}, verified=${valid})`;
  }

  private async runNativeDuel(): Promise<void> {
    try {
      const res = await fetch("/api/duel?w=16&h=16&seed=20261213&ticks=800");
      if (!res.ok) {
        this.statusText = `Native duel endpoint returned HTTP ${res.status}`;
      } else {
        const d = (await res.json()) as Record<string, unknown>;
        const champ = String(d["champion"] ?? "unknown");
        const ticks = String(d["total_ticks"] ?? 0);
        this.statusText = `Rust 16x16 Duel: champion=${champ} after ${ticks} ticks.`;
      }
    } catch {
      this.statusText = "Standalone Worker mode: native duel endpoint requires `hamilton-grid serve`.";
    }
    const el = this.host?.querySelector("#tournament-out");
    if (el) el.textContent = this.statusText;
  }
}
