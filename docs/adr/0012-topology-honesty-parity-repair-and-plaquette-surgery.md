# ADR-0012: Fail-Closed Topology Honesty, Parity Defect Eviction, and Plaquette Surgery

## Status
Accepted

## Context
Arbitrary user-configured grids or obstacle patterns frequently violate necessary conditions for Hamiltonian cycles (bipartite parity imbalance on bounded odd-by-odd boards, disconnected rooms, degree-1 dead ends, or Tarjan articulation cut-vertices). Treating such grids as solvable violates mathematical truth.

## Decision
1. Both `hg-cycle::graph_solver` and `web/src/sim/graph_solver.ts` classify grids strictly into `CertifiedCycle`, `CertifiedPathOnly`, `HeuristicSearchOnly`, or `UnsolvableProven`, rejecting invalid `certified_*` configs with actionable diagnostics in UI (`#status-banner`) and CLI.
2. When users seek repairs, `hg-cycle::parity_repair` computes minimal majority-color perimeter eviction plans (`repair-parity`), `hg-cycle::bridge_detector` computes Tarjan Biconnected Components & unblock candidates, and `hg-cycle::cycle_repair` synthesizes certified spanning-tree cycles around `2x2` super-cell obstacles.
3. For valid cycles, `optimize_cycle_turns` (`crates/hg-cycle/src/turn_optimizer.rs`) greedily executes co-directional `2x2` plaquette edge swaps with internal arc reversal to reduce 90-degree bends while strictly preserving single-cycle closure.

## Consequences
- Every topology guarantee exposed in UI, CLI, and documentation aligns strictly with provable graph theory.
