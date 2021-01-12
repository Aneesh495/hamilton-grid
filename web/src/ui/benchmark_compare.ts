// Live frame-budget distribution histogram (<4ms, 4-16ms, >16ms) and
// native vs browser throughput comparator readout panel.

export class FrameBudgetTracker {
  private fastFrames = 0; // <= 8 ms
  private nominalFrames = 0; // 8 .. 16.7 ms
  private slowFrames = 0; // > 16.7 ms
  private lastRenderTs = performance.now();
  private lastUiSyncMs = 0;
  private readonly host: HTMLElement | null;

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#frame-budget-body");
  }

  public observeFrame(nowMs: number, browserTps: number): void {
    const dt = nowMs - this.lastRenderTs;
    this.lastRenderTs = nowMs;
    if (dt > 0 && dt < 500) {
      if (dt <= 8.0) this.fastFrames++;
      else if (dt <= 16.7) this.nominalFrames++;
      else this.slowFrames++;
    }

    if (!this.host || nowMs - this.lastUiSyncMs < 600) return;
    this.lastUiSyncMs = nowMs;

    const total = Math.max(1, this.fastFrames + this.nominalFrames + this.slowFrames);
    const pFast = ((this.fastFrames / total) * 100).toFixed(1);
    const pNom = ((this.nominalFrames / total) * 100).toFixed(1);
    const pSlow = ((this.slowFrames / total) * 100).toFixed(1);

    this.host.innerHTML = `
      <table class="kv-table">
        <tr><td>&lt;= 8 ms (120Hz+)</td><td>${pFast}% (${this.fastFrames})</td></tr>
        <tr><td>8 - 16.7 ms (60Hz)</td><td>${pNom}% (${this.nominalFrames})</td></tr>
        <tr><td>&gt; 16.7 ms (Over)</td><td>${pSlow}% (${this.slowFrames})</td></tr>
        <tr><td>Worker TPS</td><td>${Math.round(browserTps).toLocaleString()} ticks/s</td></tr>
      </table>
    `;
  }
}
