# Walkthrough 03: Browser WebGL2 Rendering and WebWorker Bridge Architecture

This walkthrough traces how the browser UI keeps `1000 x 1000` simulation off the UI thread and crisp zoomed vector inspection without blocking user input.

## Step 1: Off-Thread Worker Simulation Loop
`web/src/ui/app.ts` spawns `web/src/sim/worker.ts` as an ES module worker. On every `requestAnimationFrame`:
- When running and no earlier request is outstanding, `HamiltonApp` posts a bounded `step` followed by a correlated `snapshot_request`; manual input steps exactly once.
- `worker.ts` caps any single `step` burst at `35 ms` wall-clock to prevent starvation under extreme fast-forward settings (`10^4+` requested steps/frame).
- `app.ts` requests `{ type: "snapshot_request", requestId, x0, y0, vw, vh, fullGrid }`. A lifecycle reset invalidates older requests and the controller will not accept stale acknowledgements.
- `worker.ts` transfers `kinds: Uint8Array` and `heat: Uint8Array` using `[snap.kinds.buffer, snap.heat.buffer]` zero-copy Transferable objects.

## Step 2: Dual WebGL2 + Canvas2D Layer Stack
Two co-located `<canvas>` elements inside `#canvas-stage` (`web/index.html`) separate raster fill from precision vector geometry:
1. **Base Raster (`#grid-canvas`, `WebGL2GridRenderer` in `web/src/render/webgl_renderer.ts`)**:
   Uploads `R8UI` integer cell kind and log-normalized heatmap textures once per identified immutable worker snapshot (unknown IDs always upload), then redraws the shader every RAF for pan, zoom and animation. The shader executes mapping cell values against the active `ThemePalette` (`obsidian`, `blueprint`, `solaris`, `thermal`). Falls back seamlessly to `renderFallbackCanvas2D` (`web/src/render/canvas_overlay.ts`) if WebGL2 context creation returns null.
2. **Vector Overlays (`#overlay-canvas`)**:
   - `renderVectorOverlay`: draws cycle edges when zoomed (`vw, vh <= 45`) and active shortcut chords.
   - `renderCoordinateRulerAndContours` (`web/src/render/contour_heatmap.ts`): draws world-coordinate axis ticks and board border rectangle.
   - `renderCycleDecompositionOverlay` (`web/src/render/cycle_decomposition.ts`) & `renderZoomedCycleChevrons` (`web/src/render/cycle_arrows.ts`): draw checkerboard parity shading, `2x2` super-cell grid lines, and edge flow arrowheads.
   - `renderShortcutRibbons` (`web/src/render/shortcut_ribbon.ts`) & `renderQuadtreeBlockOverlay` (`web/src/render/quadtree_hud.ts`): draw Bezier jump arcs (`+delta` badges) and active `16x16` block boundaries.

The worker maintains a bounded index of visited dense heat cells while at most one eighth of the board is hot. Each snapshot owns a new transferable byte plane (no stale detached buffers). Sparse mode converts exactly the indexed visited cells; dense mode releases the index and scans the entire array. Visit counts saturate at the Uint32 limit rather than wrapping to cold, and byte accounting includes the sparse index. The actual browser profile records worker heat-encoding time and examined cells independently from WebGL draws; it does not measure GPU execution completion.

A successful native CI run retains a source-commit/tree-bound Linux soak-runner binary and checksum manifest for independently managed uninterrupted observation. A downloaded runner or short smoke test is not a 24-hour soak result.

The HUD separates render-loop FPS from fresh drawn snapshots per second. A repeated RAF of the same request ID is not a fresh snapshot, and neither rate claims physical display presentation. Restart and restore reset both measurement windows and cached texture identity. The full-grid pair contains 2,000,000 texture bytes; avoiding 99 duplicate uploads across 100 redraws eliminates 198,000,000 bytes of redundant upload calls in that deterministic workload, not a claim about actual GPU bus traffic.

## Step 3: Interactive Bridge Endpoints
When launched via `hamilton-grid serve` (`make demo`), `crates/hg-cli/src/server.rs` + `crates/hg-web-bridge` serve `/api/status`, `/api/certificate`, `/api/evidence`, `/api/topology-lab`, `/api/arena-probe`, `/api/duel`, `/api/bitplane`, `/api/turn-optimize`, `/api/biome-census`, `/api/health-slo`, `/api/analysis-summary`, `/metrics`, and `/ws` WebSocket slices, letting the browser verify parity against `/evidence/golden_vectors.json`.
