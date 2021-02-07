# ADR-0004: Certified Shortcut Routing via Monotone Cyclic Rank and Reversal Guard

## Status
Accepted

## Context
Following a static Hamiltonian cycle strictly (`delta == 1`) requires $\Theta(N^2)$ ticks to fill an $N$-cell board (~$5 \times 10^{11}$ ticks on `1000 x 1000`). Greedy shortcuts without global invariants can easily invert snake body order along the cycle, pinch the tail, or place `pure_dir` directly opposite `current_dir` (causing forced reversal failure into self or wall).

## Decision
`choose_certified_shortcut_dir` (`crates/hg-cycle/src/shortcut.rs`) enforces three formal inductive invariants at every step:
1. Monotone cyclic rank order (`verify_monotone_body_order`): tail-to-head segment ranks remain strictly increasing modulo $N$.
2. Conservative gap & headroom bound: shortcuts are only allowed below `pure_cycle_cutoff_bps` and satisfy `delta <= gap_to_tail - 1 - headroom` (where headroom scales up with pending growth and occupancy > 75%), and `delta <= gap_to_food` if food lies in the free arc `(head, tail)`.
3. Reversal-free continuation guard: never enter `next_cell` along direction `d` if `cycle.dir_at(next_cell) == d.opposite()`.

## Consequences
- Exhaustive tiny-state BFS verification (`hg-analysis/src/state_graph.rs`) proves zero dead ends on the reversal-free monotone manifold across tiny bounded and toroidal test suites.
- Low-to-mid occupancy traversal gains huge speedups safely while falling back deterministically to `delta == 1` as the board fills.
