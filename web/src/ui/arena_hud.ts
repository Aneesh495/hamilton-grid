// Dedicated InfiniteArena chunk coordinate telemetry HUD, procedural biome
// hash decoder, LRU cache meter, and native /api/arena-probe benchmark button.

import { chunkBiomeAt, generateArenaChunkCells, ARENA_CHUNK_DIM } from "../sim/sparse_arena.js";
import { SimTelemetry } from "../sim/types.js";

export class ArenaHudPanel {
  private readonly host: HTMLElement | null;
  private nativeProbeText = "";

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#arena-hud-body");
    if (this.host) {
      this.host.innerHTML = `<div class="muted">Switch preset to Infinite Non-Finite Arena to stream unbounded chunks.</div>`;
    }
  }

  public update(tel: SimTelemetry, seedNum: number, activeMode: string): void {
    if (!this.host) return;
    if (activeMode !== "infinite_arena") {
      this.host.innerHTML = `<div class="muted">Finite bounded simulation active (zero chunk evictions).</div>`;
      return;
    }

    const cx = Math.floor(tel.headX / ARENA_CHUNK_DIM);
    const cy = Math.floor(tel.headY / ARENA_CHUNK_DIM);
    const biome = chunkBiomeAt(cx, cy, seedNum | 0);
    const chunkStats = generateArenaChunkCells(cx, cy, seedNum | 0);
    const ramMiB = (tel.memoryBytes / (1024 * 1024)).toFixed(2);

    this.host.innerHTML = `
      <table class="kv-table">
        <tr><td>Chunk Coord</td><td>(${cx}, ${cy}) [64x64]</td></tr>
        <tr><td>World Head</td><td>(${tel.headX}, ${tel.headY})</td></tr>
        <tr><td>Active Biome</td><td><code>${biome}</code></td></tr>
        <tr><td>Chunk Features</td><td>obs=${chunkStats.obstacles}, haz=${chunkStats.hazards}, pk=${chunkStats.pickups}</td></tr>
        <tr><td>Resident Mem</td><td>${ramMiB} MiB</td></tr>
      </table>
      <button id="btn-arena-probe" class="btn">Run Native 2000-Tick Arena Probe</button>
      ${this.nativeProbeText ? `<div class="muted">${this.nativeProbeText}</div>` : ""}
    `;

    this.host.querySelector("#btn-arena-probe")?.addEventListener("click", () => {
      void this.runNativeProbe();
    });
  }

  private async runNativeProbe(): Promise<void> {
    try {
      const res = await fetch("/api/arena-probe?seed=20261213&ticks=2000");
      if (!res.ok) {
        this.nativeProbeText = `HTTP ${res.status} from /api/arena-probe`;
      } else {
        const data = (await res.json()) as Record<string, unknown>;
        const ticks = String(data["ticks_executed"] ?? 0);
        const chunks = String(data["unique_chunks_visited"] ?? 0);
        const peakKb = Math.round(Number(data["peak_resident_bytes"] ?? 0) / 1024);
        this.nativeProbeText = `Rust Arena: ${ticks} ticks, ${chunks} chunks, peak ${peakKb} KiB RAM`;
      }
    } catch {
      this.nativeProbeText = "Rust /api/arena-probe unavailable in static browser mode.";
    }
  }
}
