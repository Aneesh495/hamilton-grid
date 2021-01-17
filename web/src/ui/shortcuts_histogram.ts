// Live shortcut rank-jump bucket histogram (delta +1, +2..4, +5..16, +17..64, +65+)
// rendered inside the inspector drawer for live fill efficiency diagnostics.

import { mixU64Hex } from "../sim/canonical_hash_web.js";
import { ShortcutArc } from "../sim/types.js";

export class ShortcutHistogramPanel {
  private readonly host: HTMLElement | null;
  private readonly buckets = [0, 0, 0, 0]; // 2..4, 5..16, 17..64, 65+
  private lastTickSeen = -1;
  private sampleDigest = "0000000000000000";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#shortcut-hist-body");
  }

  public observeArcs(arcs: ShortcutArc[], tick: number, bodyLen: number): void {
    let added = false;
    for (const a of arcs) {
      if (a.tick <= this.lastTickSeen) continue;
      this.lastTickSeen = a.tick;
      if (a.delta <= 4) this.buckets[0]++;
      else if (a.delta <= 16) this.buckets[1]++;
      else if (a.delta <= 64) this.buckets[2]++;
      else this.buckets[3]++;
      added = true;
    }
    if (added) {
      this.sampleDigest = mixU64Hex(tick, [bodyLen, this.buckets[0], this.buckets[1]], null, null);
      this.render();
    }
  }

  private render(): void {
    if (!this.host) return;
    const total = Math.max(1, this.buckets[0] + this.buckets[1] + this.buckets[2] + this.buckets[3]);
    const labels = ["+2..4", "+5..16", "+17..64", "+65+"];
    const rows = this.buckets
      .map((cnt, i) => {
        const pct = ((cnt / total) * 100).toFixed(1);
        return `<tr><td>${labels[i]}</td><td>${cnt} (${pct}%)</td></tr>`;
      })
      .join("");
    this.host.innerHTML = `<table class="kv-table">${rows}<tr><td>Stream Hash</td><td><code>${this.sampleDigest}</code></td></tr></table>`;
  }
}
