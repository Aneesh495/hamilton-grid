// Interactive bookmark timeline scrubber and counterfactual branch controller.

import { PolicyKind, SimCheckpointJson } from "../sim/types.js";

export interface TimelineBookmark {
  id: string;
  label: string;
  tick: number;
  length: number;
  occupancyPct: number;
  ckpt: SimCheckpointJson;
}

export class ReplayTimeline {
  private readonly bookmarks: TimelineBookmark[] = [];
  private readonly maxBookmarks = 24;

  addBookmark(label: string, ckpt: SimCheckpointJson): void {
    const total = Math.max(1, ckpt.config.width * ckpt.config.height);
    const bm: TimelineBookmark = {
      id: `bm_${ckpt.tick}_${Date.now()}`,
      label,
      tick: ckpt.tick,
      length: ckpt.bodyTailToHead.length,
      occupancyPct: (ckpt.bodyTailToHead.length * 100) / total,
      ckpt,
    };
    this.bookmarks.push(bm);
    if (this.bookmarks.length > this.maxBookmarks) {
      this.bookmarks.shift();
    }
  }

  list(): readonly TimelineBookmark[] {
    return this.bookmarks;
  }

  get(id: string): TimelineBookmark | undefined {
    return this.bookmarks.find((b) => b.id === id);
  }

  renderList(
    container: HTMLElement,
    onRestore: (bm: TimelineBookmark) => void,
    onBranchPolicy: (bm: TimelineBookmark, policy: PolicyKind) => void,
  ): void {
    if (this.bookmarks.length === 0) {
      container.innerHTML = `<div class="muted">No timeline bookmarks yet. Click Bookmark to capture a branchable state.</div>`;
      return;
    }
    container.innerHTML = "";
    for (let i = this.bookmarks.length - 1; i >= 0; i--) {
      const bm = this.bookmarks[i];
      const row = document.createElement("div");
      row.className = "bm-row";

      const info = document.createElement("div");
      info.className = "bm-info";
      info.innerHTML = `<b>${escapeText(bm.label)}</b> <span>t=${bm.tick.toLocaleString()} len=${bm.length.toLocaleString()} (${bm.occupancyPct.toFixed(1)}%)</span>`;

      const actions = document.createElement("div");
      actions.className = "bm-actions";

      const btnGo = document.createElement("button");
      btnGo.className = "btn";
      btnGo.textContent = "Resume";
      btnGo.addEventListener("click", () => onRestore(bm));

      const btnBranch = document.createElement("button");
      btnBranch.className = "btn";
      btnBranch.textContent = "Fork A*";
      btnBranch.addEventListener("click", () => onBranchPolicy(bm, "tail_safe_astar"));

      actions.appendChild(btnGo);
      actions.appendChild(btnBranch);
      row.appendChild(info);
      row.appendChild(actions);
      container.appendChild(row);
    }
  }
}

function escapeText(s: string): string {
  return s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
}
