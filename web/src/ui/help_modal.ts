// Interactive help & mathematical invariant specification modal.

export function bindHelpModal(modalEl: HTMLElement, openBtn: HTMLElement, closeBtn: HTMLElement): void {
  openBtn.addEventListener("click", () => {
    modalEl.classList.remove("hidden");
  });
  closeBtn.addEventListener("click", () => {
    modalEl.classList.add("hidden");
  });
  modalEl.addEventListener("click", (ev) => {
    if (ev.target === modalEl) {
      modalEl.classList.add("hidden");
    }
  });
}

export function renderHelpContent(target: HTMLElement): void {
  target.innerHTML = `
    <h3>Controls &amp; Navigation</h3>
    <ul>
      <li><code>WASD</code> or <code>Arrow Keys</code>: Switch to manual control and steer immediately.</li>
      <li><code>Space</code>: Pause / Resume simulation.</li>
      <li><code>Mouse Wheel</code> / <code>Drag</code>: Zoom anchored at cursor and pan across 1000x1000 cells.</li>
      <li><code>H</code> / <code>C</code> / <code>F</code> / <code>R</code>: Toggle Heatmap, Cycle Overlay, Fit Grid, Reset.</li>
    </ul>
    <h3>Certified Routing &amp; Shortcut Invariant</h3>
    <p>
      For any eligible rectangle with a verified Hamiltonian cycle of <code>N = W * H</code> cells,
      every body segment maintains strictly increasing cyclic rank relative to the tail:
      <code>0 = rel(b_0) &lt; rel(b_1) &lt; ... &lt; rel(head) &lt; N</code>.
      Shortcuts jump forward by <code>delta &gt; 1</code> only when <code>delta &lt;= gap_to_tail - 1 - headroom</code>
      and never overshoot food inside the free arc, guaranteeing zero self-collision and full-board completion.
    </p>
    <h3>Game Modes</h3>
    <ul>
      <li><b>Finite Standard</b>: Fills up to 1,000,000 cells and terminates with <code>victory_full_board</code>.</li>
      <li><b>Endless Rerun</b>: Automatically increments run count and seed on completion or reset.</li>
      <li><b>Endless No-Growth</b>: Fixed-length course collecting non-growing pickups.</li>
      <li><b>Total-Token-Avoid</b>: Zero-contact avoidance across certified 4-spaced interior hazards.</li>
      <li><b>Infinite Arena</b>: Unbounded chunked sparse coordinate space with LRU tile eviction.</li>
    </ul>
  `;
}
