# Domain Specification (`SimSpecV1`)

## 1. Discrete Grid and Coordinate Topologies
Every finite simulation occupies a grid of width $W \ge 2$ and height $H \ge 2$, indexed linearly as `idx = y * W + x`. Unbounded arenas use signed 64-bit world coordinates `WorldPos(i64, i64)` partitioned into `64 x 64` chunks (`ARENA_CHUNK_DIM = 64`).

| Topology | Boundary Behavior | Hamiltonian Cycle Condition |
| --- | --- | --- |
| `bounded_wall` | Stepping outside `[0, W) x [0, H)` triggers `CollisionWall` | Exists iff at least one of $W, H$ is even (`W * H >= 4`) |
| `torus_wrap` | Coordinates wrap modulo `(W, H)` on all four edges | Exists for every $W \ge 2, H \ge 2$, including odd-by-odd via `TorusStrip` |
| `blocked_graph` | Static obstacle cells act as non-traversable walls | Exists iff graph is connected, 2-connected, parity-balanced, and degree $\ge 2$ (e.g., valid `2x2` super-cell cuts) |
| `infinite_chunked` | Unbounded 2D integer lattice with procedural hash biomes | No finite cycle; governed by survival search (`Tail-Safe A*`) |

## 2. Step Semantics and Tail Vacate Timing
1. **Reversal Policy (`RejectReverseWhenLenGt1`)**: When snake length $L \ge 2$, requesting `dir == current_dir.opposite()` preserves `current_dir` rather than colliding instantly into the neck. (Configurable `ReverseIsSelfCollision` triggers `CollisionSelf` for adversarial testing.)
2. **Same-Tick Tail Vacate (`VacateBeforeCollision`)**:
   - Compute `next_head = step(head, dir)`.
   - Determine `ate_food = (next_head == food_cell)`.
   - If `!ate_food && pending_growth == 0`, pop and vacate the current tail **before** collision checks. Moving directly onto the immediately vacating tail cell is legal (`test_same_tick_tail_vacate_and_full_board_victory`).
   - Eating food adds `+1` score and `+growth_per_food` pending growth (for growing modes); tail stays pinned while pending growth $> 0$.
   - When `body.len() == playable_cells` (`W * H - obstacles`), terminal state becomes `VictoryFullBoard`.

## 3. Game Modes
- `finite_standard`: Stops cleanly at `VictoryFullBoard` or collision.
- `endless_rerun`: Resets deterministically with derived seed after victory or collision.
- `endless_no_growth`: Zero growth on food (`growth_per_food = 0`), used alongside continuous course traversal and Gate 3 soak verification.
- `total_token_avoid`: Zero growth with `CellKind::Hazard` tokens positioned along interior 4-spaced lattice points guaranteeing bypass corridors.
- `infinite_arena`: Unbounded chunked world backed by LRU cache and deterministic hash biomes.

## 4. Cycle Invariants and Safe Batching
- **Cycle Certificate**: `CycleTable::cycle` is a bijection on `0..N` where consecutive indices `cycle[i]` and `cycle[(i+1) mod N]` are 4-adjacent (`is_adjacent && closure_adjacent`).
- **Shortcut Monotonicity**: Any move `d` maintains strictly increasing cyclic ranks from `tail` to `head` modulo $N$, `delta <= gap_to_tail - 1 - headroom`, `delta <= gap_to_food` when food lies inside `(head, tail)`, and `cycle.dir_at(next_cell) != d.opposite()`.
- **Batch Equivalence**: `ContiguousBatchRunner` advances strictly when `is_body_contiguous_on_cycle == true` and `pending_growth == 0`, accounting skipped empty cells to `batched_ticks` and food steps to `raw_ticks`.
