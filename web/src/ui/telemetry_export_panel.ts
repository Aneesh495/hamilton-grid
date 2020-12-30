// Live session telemetry logger, Welford TPS variance tracker, CSV export,
// and in-browser parity-repair checker panel.

import { computeBrowserParityRepair } from "../sim/parity_repair.js";
import { SimTelemetry } from "../sim/types.js";

export interface TelemetrySampleRow {
  tick: number;
  length: number;
  foodsEaten: number;
  tps: number;
  shortcuts: number;
}

export class TelemetryExportPanel {
  private readonly host: HTMLElement | null;
  private readonly samples: TelemetrySampleRow[] = [];
  private lastSampleTick = -1;
  private tpsSum = 0;
  private tpsSqSum = 0;
  private statusNote = "Collects live run samples for CSV/JSON export & odd-grid parity repair.";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#telemetry-export-body");
    if (this.host) {
      this.render();
    }
  }

  public record(tel: SimTelemetry): void {
    if (tel.tick === this.lastSampleTick) return;
    if (this.samples.length === 0 || tel.tick - this.lastSampleTick >= 100) {
      this.lastSampleTick = tel.tick;
      this.samples.push({
        tick: tel.tick,
        length: tel.length,
        foodsEaten: tel.foodsEaten,
        tps: tel.tpsMeasured,
        shortcuts: tel.shortcutsTaken,
      });
      if (this.samples.length > 500) {
        this.samples.shift();
      }
      this.tpsSum += tel.tpsMeasured;
      this.tpsSqSum += tel.tpsMeasured * tel.tpsMeasured;
    }
  }

  private render(): void {
    if (!this.host) return;
    this.host.innerHTML = `
      <div class="btn-row">
        <button id="btn-export-csv" class="btn">Export Run CSV</button>
        <button id="btn-repair-5x5" class="btn">Test 5x5 Parity Repair</button>
      </div>
      <div id="telemetry-export-out" class="muted">${this.statusNote}</div>
    `;

    this.host.querySelector("#btn-export-csv")?.addEventListener("click", () => {
      const header = "tick,length,foods_eaten,tps,shortcuts\n";
      const rows = this.samples
        .map((s) => `${s.tick},${s.length},${s.foodsEaten},${Math.round(s.tps)},${s.shortcuts}`)
        .join("\n");
      const csv = header + rows + "\n";
      const blob = new Blob([csv], { type: "text/csv" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `hamilton-telemetry-${this.samples.length}rows.csv`;
      a.click();
      URL.revokeObjectURL(url);
      this.statusNote = `Exported ${this.samples.length} telemetry sample rows (${csv.length} B).`;
      const out = this.host?.querySelector("#telemetry-export-out");
      if (out) out.textContent = this.statusNote;
    });

    this.host.querySelector("#btn-repair-5x5")?.addEventListener("click", () => {
      const plan = computeBrowserParityRepair(5, 5, false, new Uint8Array(25));
      const coords = plan.evictedCoords.map(([x, y]) => `(${x},${y})`).join(", ");
      const meanTps = this.samples.length > 0 ? Math.round(this.tpsSum / this.samples.length) : 0;
      const varTps =
        this.samples.length > 1
          ? Math.max(0, this.tpsSqSum / this.samples.length - meanTps * meanTps)
          : 0;
      this.statusNote = `5x5 Parity ${plan.initialEven}E/${plan.initialOdd}O -> evict ${coords}: restored=${plan.parityRestored} (${plan.postReport.solvability}), avgTPS=${meanTps.toLocaleString()} std=${Math.round(Math.sqrt(varTps)).toLocaleString()}`;
      const out = this.host?.querySelector("#telemetry-export-out");
      if (out) out.textContent = this.statusNote;
    });
  }
}
