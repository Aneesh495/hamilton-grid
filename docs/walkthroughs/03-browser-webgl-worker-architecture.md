# Walkthrough 03: Browser WebGL2 Rendering and WebWorker Bridge Architecture

This walkthrough traces how the browser UI achieves zero-jank `1000 x 1000` simulation and crisp zoomed vector inspection without blocking user input.

## Step 1: Off-Thread Worker Simulation Loop
`web/src/ui/app.ts` spawns `web/src/sim/worker.ts` as an ES module worker. On every `requestAnimationFrame`:
- When running, `HamiltonApp` posts `{ type: "step", count: stepsPerFrame, dir }` without waiting synchronously on execution.
- `worker.ts` caps any single `step` burst at `35 ms` wall-clock to prevent starvation under extreme fast-forward settings (`10^4+` requested steps/frame).
- `app.ts` polls `{ type: "snapshot_request", x0, y0, vw, vh, fullGrid }` (or dispatches `requestImmediateSnapshot()` right after paused manual Step/Arrow events).
- `worker.ts` transfers `kinds: Uint8Array` and `heat: Uint8Array` using `[snap.kinds.buffer, snap.heat.buffer]` zero-copy Transferable objects.

## Step 2: Dual WebGL2 + Canvas2D Layer Stack
Two co-located `<canvas>` elements inside `#canvas-stage` (`web/index.html`) separate raster fill from precision vector geometry:
1. **Base Raster (`#grid-canvas`, `WebGL2GridRenderer` in `web/src/render/webgl_renderer.ts`)**:
   Uploads `R8UI` integer cell kind and log-normalized heatmap textures and executes a fragment shader mapping cell values against the active `ThemePalette` (`obsidian`, `blueprint`, `solaris`, `thermal`). Falls back seamlessly to `renderFallbackCanvas2D` (`web/src/render/canvas_overlay.ts`) if WebGL2 context creation returns null.
2. **Vector Overlays (`#overlay-canvas`)**:
   - `renderVectorOverlay`: draws cycle edges when zoomed (`vw, vh <= 45`) and active shortcut chords.
   - `renderCoordinateRulerAndContours` (`web/src/render/contour_heatmap.ts`): draws world-coordinate axis ticks and board border rectangle.
   - `renderCycleDecompositionOverlay` (`web/src/render/cycle_decomposition.ts`) & `renderZoomedCycleChevrons` (`web/src/render/cycle_arrows.ts`): draw checkerboard parity shading, `2x2` super-cell grid lines, and edge flow arrowheads.
   - `renderShortcutRibbons` (`web/src/render/shortcut_ribbon.ts`) & `renderQuadtreeBlockOverlay` (`web/src/render/quadtree_hud.ts`): draw Bezier jump arcs (`+delta` badges) and active `16x16` block boundaries.

## Step 3: Interactive Bridge Endpoints
When launched via `hamilton-grid serve` (`make demo`), `crates/hg-cli/src/server.rs` + `crates/hg-web-bridge` serve `/api/status`, `/api/certificate`, `/api/evidence`, `/api/topology-lab`, `/api/arena-probe`, `/api/duel`, `/api/bitplane`, `/api/turn-optimize`, `/api/biome-census`, `/api/health-slo`, `/api/analysis-summary`, `/metrics`, and `/ws` WebSocket slices, letting the browser verify parity against `/evidence/golden_vectors.json`.
