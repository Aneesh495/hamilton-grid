# Walkthrough 02: Cycle Certification, Parity Repair, and 2x2 Plaquette Surgery

This walkthrough documents how Hamilton Grid constructs, certifies, repairs, and turn-optimizes Hamiltonian cycles across rectangular, toroidal, and obstacle-bearing grids.

## Step 1: Graph Classification and Honest Rejection
`analyze_graph_topology` (`crates/hg-cycle/src/graph_solver.rs`) and `analyzeBrowserGraphTopology` (`web/src/sim/graph_solver.ts`) run four sequential topological checks:
1. Build 4-neighbor adjacency over playable cells (skipping `blocked[i] == true`).
2. Verify single connected component and zero dead-end degree-1 vertices (`dead_end_vertices == 0`).
3. On non-wrapping grids, compare bipartite checkerboard counts `bipartite_even_count` vs `bipartite_odd_count`; if imbalanced (e.g., bounded `15x15` has 113 even vs 112 odd cells), mark `UnsolvableProven` for cycles (while identifying path-only feasibility if starting from majority parity).
4. Run Tarjan DFS (`crates/hg-cycle/src/bridge_detector.rs`) to detect articulation cut-vertices and bridge edges (`is_2_connected`).

## Step 2: Repairing Defective Graphs
- **Odd-by-Odd Bounded Parity Repair**: `compute_minimal_parity_repair` (`crates/hg-cycle/src/parity_repair.rs`) selects majority-color perimeter corner cells (e.g., `(0, 0)` on `15x15`) whose eviction equalizes `Even == Odd` without splitting components or introducing dead ends. Accessible via `hamilton-grid repair-parity`.
- **2x2 Super-Cell Obstacle Carving**: `build_cycle_around_2x2_obstacles` (`crates/hg-cycle/src/cycle_repair.rs`) constructs a spanning tree over non-blocked `(W/2) x (H/2)` blocks and walks the perimeter of that spanning tree, producing a certified Hamiltonian cycle over all remaining playable cells.
- **Torus Strip Construction**: When `wrap == true`, `CyclePattern::TorusStrip` (`crates/hg-cycle/src/builder.rs`) connects modular wrap boundaries cleanly so even odd-by-odd tori like `15x15 wrap=true` achieve full Hamiltonian coverage.

## Step 3: Post-Build 2x2 Plaquette Turn Optimization
`optimize_cycle_turns` (`crates/hg-cycle/src/turn_optimizer.rs`) and `optimizeBrowserCycleTurns` (`web/src/sim/turn_optimizer.ts`) scan every `(W-1) x (H-1)` square for co-directional parallel cycle edges `(u -> v)` and `(p -> q)`:
1. Reversing only the internal arc between `(v..p)` leaves internal turn counts along the reversed arc unchanged, so total turn change depends exclusively on the four endpoints `{u, v, p, q}` and their immediate neighbors.
2. Whenever `after_local < before_local`, `reverse_directed_arc` swaps attachments `(u -> p)` and `(v -> q)` while verifying single-cycle ordering so no disjoint subcycles are ever created.
3. Finally `CycleTable::from_cycle_vec` recomputes `next_dir` and `prefix_turns`, verified end-to-end by `run_cycle_surgery_audit` (`crates/hg-verify/src/cycle_surgery_audit.rs`).
