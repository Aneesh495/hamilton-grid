# ADR-0003: Explicit Hamiltonian Cycle Tables Across Five Construction Patterns

## Status
Accepted

## Context
Pure implicit formula routing (such as row/column modular parity rules) cannot seamlessly generalize across rectangular shapes, even/odd boundary combinations, toroidal odd-by-odd wrap topologies, `2x2` blocked obstacle carving, or post-construction local edge surgery.

## Decision
`CycleTable` (`crates/hg-cycle/src/builder.rs`) precomputes three flat lookup tables indexed by cell/rank: `cycle[rank] -> cell`, `rank[cell] -> rank`, `next_dir[cell] -> Dir`, plus `prefix_turns[rank]` for $O(1)$ range turn counting. Five deterministic constructors cover the parameter space: `CombHorizontal`, `CombVertical`, `ConcentricSpiral`, `BlockQuadItai`, and `TorusStrip`. Every constructed cycle passes `verify_cycle_certificate` before simulation use.

## Consequences
- Lookup cost during stepping is $O(1)$ memory index (`rank[cell]`) regardless of pattern geometry.
- Post-construction transformations (`optimize_cycle_turns`, `build_cycle_around_2x2_obstacles`, `build_hilbert_localized_cycle`, `apply_dihedral_symmetry`) work uniformly through `CycleTable::from_cycle_vec`.
- `1000 x 1000` cycle tables consume ~16 MiB total (`cycle`, `rank`, `next_dir`, `prefix_turns`) and build/certify in ~80 ms.
