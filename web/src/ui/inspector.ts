// Trace, Hamiltonian Certificate, Native Evidence, and Checkpoint Inspector drawer.

import { CycleCertificateInfo, ShortcutArc, SimCheckpointJson, SimTelemetry } from "../sim/types.js";

export interface InspectorCallbacks {
  onLoadDenseTailReplay: (actionsPrefix: string) => void;
  onExportCheckpoint: () => void;
  onRestoreCheckpoint: (ckpt: SimCheckpointJson) => void;
  onShowError: (msg: string) => void;
}

export class CertificateInspector {
  private readonly root: HTMLElement;
  private readonly callbacks: InspectorCallbacks;

  constructor(root: HTMLElement, callbacks: InspectorCallbacks) {
    this.root = root;
    this.callbacks = callbacks;
  }

  updateCertificate(cert: CycleCertificateInfo, tel: SimTelemetry, arcs: ShortcutArc[]): void {
    const certEl = this.root.querySelector("#inspector-cert-body");
    if (certEl) {
      const badge = cert.avoidance
        ? cert.avoidance.valid
          ? `<span class="badge ok">CERTIFIED PERIMETER</span>`
          : `<span class="badge warn">HEURISTIC AVOIDANCE ONLY</span>`
        : cert.valid
        ? `<span class="badge ok">CERTIFIED CYCLE</span>`
        : `<span class="badge warn">${escapeHtml(cert.solvability)}</span>`;
      const monoBadge = cert.avoidance
        ? `<span class="badge warn">FIXED-LENGTH ROUTE; NOT A FULL-BOARD WIN OR SOAK</span>`
        : tel.monotoneInvariantOk
        ? `<span class="badge ok">MONOTONE INVARIANT OK</span>`
        : `<span class="badge err">INVARIANT VIOLATION</span>`;

      certEl.innerHTML = `
        <div class="cert-badges">${badge} ${monoBadge}</div>
        <table class="kv-table">
          <tr><td>Grid</td><td>${cert.width} x ${cert.height} (${cert.totalCells.toLocaleString()} cells)</td></tr>
          ${cert.avoidance
            ? `<tr><td>Active avoidance route</td><td>${cert.avoidance.valid ? `${cert.avoidance.routeCells} perimeter cells, ${cert.avoidance.bodyLength} body, ${cert.avoidance.freeHeadroom} free` : "No verified closed route"}</td></tr>`
            : ""}
          <tr><td>Hamiltonian geometry pattern</td><td><code>${escapeHtml(cert.pattern)}</code> (wrap=${cert.wrap})</td></tr>
          <tr><td>Full-board geometry bijection</td><td>${cert.isBijective}</td></tr>
          <tr><td>4-Adjacency</td><td>${cert.isAdjacent} (closure=${cert.closureAdjacent})</td></tr>
          <tr><td>Inverse rank / direction table</td><td>${cert.rankConsistent} / ${cert.dirTableConsistent}</td></tr>
          <tr><td>Cycle Digest</td><td><code>${escapeHtml(cert.digestHex)}</code></td></tr>
          <tr><td>Gap to Tail</td><td>${tel.gapToTail.toLocaleString()} (headroom >= ${tel.headroom})</td></tr>
          <tr><td>Last Step Delta</td><td>+${tel.lastDelta.toLocaleString()} (shortcuts=${tel.shortcutsTaken.toLocaleString()})</td></tr>
          <tr><td>Engine RAM</td><td>${(tel.memoryBytes / (1024 * 1024)).toFixed(2)} MiB</td></tr>
        </table>
      `;
    }

    const traceEl = this.root.querySelector("#inspector-trace-body");
    if (traceEl) {
      if (arcs.length === 0) {
        traceEl.innerHTML = `<div class="muted">No shortcuts recorded in current window yet.</div>`;
      } else {
        const rows = arcs
          .slice(-10)
          .reverse()
          .map(
            (a) =>
              `<tr><td>#${a.tick.toLocaleString()}</td><td>(${a.fromX},${a.fromY}) -&gt; (${a.toX},${a.toY})</td><td>+${a.delta.toLocaleString()}</td></tr>`,
          )
          .join("");
        traceEl.innerHTML = `<table class="kv-table"><tr><th>Tick</th><th>Shortcut Vector</th><th>Delta</th></tr>${rows}</table>`;
      }
    }
  }

  async refreshNativeEvidence(): Promise<void> {
    const el = this.root.querySelector("#inspector-native-body");
    if (!el) return;
    try {
      const resp = await fetch("/api/evidence", { cache: "no-store" });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = (await resp.json()) as Record<string, unknown>;
      const tailResp = await fetch("/api/dense-tail-replay", { cache: "no-store" });
      const tailData = tailResp.ok ? ((await tailResp.json()) as Record<string, unknown>) : null;

      const summary = data.bundle_summary as Record<string, unknown> | undefined;
      const ver = data.verification_report as Record<string, unknown> | undefined;
      const neg = data.neg_controls_report as Record<string, unknown> | undefined;

      const tailAvail = Boolean(tailData && tailData.available);
      const tailLen = Number(tailData?.body_length ?? 0);
      const tailTicks = Number(tailData?.action_count ?? 0);

      el.innerHTML = `
        <div class="native-grid">
          <div><b>Bundle Verified:</b> ${ver ? String(ver.passed) : "not generated yet"}</div>
          <div><b>Oracle Replayed Ticks:</b> ${ver ? Number(ver.ticks_replayed_against_oracle ?? 0).toLocaleString() : "0"}</div>
          <div><b>Negative Controls:</b> ${neg ? `${neg.passed_controls}/${neg.total_controls} rejected` : "pending"}</div>
          <div><b>1000x1000 Full Fill:</b> ${summary ? String(summary.gate2_full_fill_passed) : "pending"}</div>
          <div><b>24h Soak Gate:</b> ${summary ? (summary.gate3_24h_soak_passed ? "passed" : "open (pilot verified)") : "pending"}</div>
        </div>
        ${
          tailAvail
            ? `<button id="btn-load-dense-tail" class="btn accent">Replay Dense Tail Witness (${tailLen.toLocaleString()} cells, ${tailTicks.toLocaleString()} ticks)</button>`
            : `<div class="muted">Run <code>make full-fill</code> or <code>make acceptance</code> to attach native dense tail witness.</div>`
        }
      `;

      const btn = el.querySelector("#btn-load-dense-tail");
      if (btn && tailData && typeof tailData.actions_prefix === "string") {
        btn.addEventListener("click", () => {
          this.callbacks.onLoadDenseTailReplay(tailData.actions_prefix as string);
        });
      }
    } catch {
      el.innerHTML = `<div class="muted">Standalone browser mode (start via <code>make demo</code> to bridge native Rust verifier & 1000x1000 witness).</div>`;
    }
  }

  bindCheckpointControls(): void {
    const saveBtn = this.root.querySelector("#btn-save-ckpt");
    const fileInput = this.root.querySelector("#input-load-ckpt") as HTMLInputElement | null;
    if (saveBtn) {
      saveBtn.addEventListener("click", () => this.callbacks.onExportCheckpoint());
    }
    if (fileInput) {
      fileInput.addEventListener("change", async () => {
        const f = fileInput.files?.[0];
        if (!f) return;
        try {
          const text = await f.text();
          const parsed = JSON.parse(text) as SimCheckpointJson;
          if (parsed.format !== "HG_WEB_CKPT_V1" || !Array.isArray(parsed.bodyTailToHead)) {
            throw new Error("Invalid checkpoint schema: expected HG_WEB_CKPT_V1");
          }
          this.callbacks.onRestoreCheckpoint(parsed);
        } catch (err) {
          this.callbacks.onShowError(
            err instanceof Error ? err.message : "Failed to load checkpoint JSON",
          );
        } finally {
          fileInput.value = "";
        }
      });
    }
  }
}

function escapeHtml(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}
