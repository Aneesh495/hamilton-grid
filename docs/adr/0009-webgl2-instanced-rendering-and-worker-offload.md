# ADR-0009: WebGL2 R8UI Texture Rendering Paired with Off-Thread Web Worker

## Status
Accepted

## Context
Stepping `1000 x 1000` grids (1,000,000 cells) at high fast-forward speeds or rendering a million cells via individual DOM or Canvas2D `fillRect` calls stalls main-thread event handling and destroys keyboard input responsiveness.

## Decision
Simulation execution runs inside a dedicated ES-module Web Worker (`web/src/sim/worker.ts`) capping synchronous tick bursts at 35 ms per frame and transferring zero-copy `Uint8Array` cell-kind and log-scaled heatmap buffers back via Transferable ArrayBuffers. `WebGL2GridRenderer` (`web/src/render/webgl_renderer.ts`) uploads viewport-clipped or downsampled `R8UI` integer textures to a fragment shader with GPU theme palettes, while `Canvas2D` vector layers draw crisp coordinate rulers, zoomed Hamiltonian cycle arrows, `16x16` block quadtree wireframes, Voronoi contours, and Bezier shortcut jump arcs. A pure Canvas2D renderer remains as an automatic fallback when WebGL2 is unavailable.

## Consequences
- Keyboard/D-pad events, pan/zoom gestures, and multi-panel telemetry stay responsive even during heavy fast-forward simulation.
- Noticeable under software WebGL (headless SwiftShader ~2-13 FPS); explicit `requestImmediateSnapshot()` after manual Step / D-Pad commands keeps step feedback immediate without polling delays.
