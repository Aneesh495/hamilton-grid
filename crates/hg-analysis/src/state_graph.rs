//! Exact finite-state Markov / BFS reachability graph builder and trap-state
//! analyzer for small rectangular and toroidal Hamilton Grid boards.

use hg_core::{DenseSim, Dir, SimConfig, TerminalReason};
use hg_cycle::{
    choose_certified_shortcut_dir, verify_monotone_body_order, CyclePattern, CycleTable,
    ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompactBoardState {
    pub body: Vec<u32>,
    pub food: Option<u32>,
    pub dir: u8,
}

impl CompactBoardState {
    pub fn from_sim(sim: &DenseSim) -> Self {
        let body = sim.body.to_vec_tail_to_head();
        let dir = match sim.current_dir {
            Dir::Up => 0,
            Dir::Right => 1,
            Dir::Down => 2,
            Dir::Left => 3,
        };
        Self {
            body,
            food: sim.food_cell,
            dir,
        }
    }

    pub fn head(&self) -> Option<u32> {
        self.body.last().copied()
    }
}

#[derive(Debug, Clone)]
pub struct StateGraphMetrics {
    pub width: u32,
    pub height: u32,
    pub wrap: bool,
    pub total_cells: usize,
    pub states_visited: usize,
    pub hamiltonian_invariant_states: usize,
    pub edges_explored: usize,
    pub max_bfs_depth: usize,
    pub victory_states: usize,
    pub collision_states: usize,
    pub hamiltonian_dead_ends: usize,
    pub unaligned_dead_ends: usize,
    pub max_length_reached: usize,
    pub min_ticks_to_victory: Option<usize>,
    pub bounded_out: bool,
    pub length_histogram: BTreeMap<usize, usize>,
}

impl StateGraphMetrics {
    pub fn to_json(&self) -> JsonValue {
        let mut hist_items = BTreeMap::new();
        for (&len, &count) in &self.length_histogram {
            hist_items.insert(len.to_string(), JsonValue::Number(count as f64));
        }
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("wrap", JsonValue::Bool(self.wrap)),
            ("total_cells", JsonValue::Number(self.total_cells as f64)),
            ("states_visited", JsonValue::Number(self.states_visited as f64)),
            (
                "hamiltonian_invariant_states",
                JsonValue::Number(self.hamiltonian_invariant_states as f64),
            ),
            ("edges_explored", JsonValue::Number(self.edges_explored as f64)),
            ("max_bfs_depth", JsonValue::Number(self.max_bfs_depth as f64)),
            ("victory_states", JsonValue::Number(self.victory_states as f64)),
            (
                "collision_states",
                JsonValue::Number(self.collision_states as f64),
            ),
            (
                "hamiltonian_dead_ends",
                JsonValue::Number(self.hamiltonian_dead_ends as f64),
            ),
            (
                "unaligned_dead_ends",
                JsonValue::Number(self.unaligned_dead_ends as f64),
            ),
            (
                "max_length_reached",
                JsonValue::Number(self.max_length_reached as f64),
            ),
            (
                "min_ticks_to_victory",
                self.min_ticks_to_victory
                    .map(|v| JsonValue::Number(v as f64))
                    .unwrap_or(JsonValue::Null),
            ),
            ("bounded_out", JsonValue::Bool(self.bounded_out)),
            ("length_histogram", JsonValue::Object(hist_items)),
        ])
    }
}

#[derive(Debug, Clone)]
struct QueueNode {
    sim: DenseSim,
    depth: usize,
}

/// Performs an exact BFS exploration of the reachable state space under
/// legal moves, verifying that from any reachable non-terminal state explored,
/// the certified Hamiltonian policy (or shortcut fallback) produces zero dead ends
/// if started from a Hamiltonian-aligned configuration.
pub fn analyze_tiny_state_graph(
    width: u32,
    height: u32,
    wrap: bool,
    max_states: usize,
) -> Result<StateGraphMetrics, String> {
    let total_cells = (width as usize) * (height as usize);
    if total_cells == 0 || total_cells > 20 {
        return Err(format!(
            "tiny state graph analyzer supports 1..=20 cells, got {}x{} ({})",
            width, height, total_cells
        ));
    }

    let pattern = if wrap && (width % 2 == 1 || height % 2 == 1) {
        CyclePattern::TorusStrip
    } else {
        CyclePattern::CombHorizontal
    };
    let cycle = CycleTable::build(width, height, wrap, pattern).map_err(|e| format!("{:?}", e))?;
    let (init_body, init_dir) = cycle.aligned_initial_body(2);
    let mut cfg = SimConfig::standard_board(width, height, 101);
    cfg.topology = if wrap {
        hg_core::TopologyKind::TorusWrap
    } else {
        hg_core::TopologyKind::BoundedWall
    };

    let init_sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, true)
        .map_err(|e| format!("{:?}", e))?;

    let shortcut_cfg = ShortcutConfig::default();

    let mut visited: BTreeMap<CompactBoardState, usize> = BTreeMap::new();
    let mut queue: VecDeque<QueueNode> = VecDeque::new();
    let mut length_histogram: BTreeMap<usize, usize> = BTreeMap::new();

    let start_key = CompactBoardState::from_sim(&init_sim);
    visited.insert(start_key, 0);
    queue.push_back(QueueNode {
        sim: init_sim,
        depth: 0,
    });

    let mut edges_explored = 0usize;
    let mut hamiltonian_invariant_states = 0usize;
    let mut max_bfs_depth = 0usize;
    let mut victory_states = 0usize;
    let mut collision_states = 0usize;
    let mut hamiltonian_dead_ends = 0usize;
    let mut unaligned_dead_ends = 0usize;
    let mut max_length_reached = 2usize;
    let mut min_ticks_to_victory: Option<usize> = None;
    let mut bounded_out = false;

    while let Some(node) = queue.pop_front() {
        max_bfs_depth = max_bfs_depth.max(node.depth);
        let len = node.sim.body.len();
        max_length_reached = max_length_reached.max(len);
        *length_histogram.entry(len).or_insert(0) += 1;

        if let Some(term) = node.sim.terminal {
            match term {
                TerminalReason::VictoryFullBoard => {
                    victory_states += 1;
                    min_ticks_to_victory = Some(match min_ticks_to_victory {
                        Some(prev) => prev.min(node.depth),
                        None => node.depth,
                    });
                }
                _ => {
                    collision_states += 1;
                }
            }
            continue;
        }

        // Check Hamiltonian shortcut choice safety from every state on the reversal-free monotone manifold.
        let body_vec = node.sim.body.to_vec_tail_to_head();
        let head_cell = node.sim.body.head().unwrap_or(0);
        let non_reversing =
            node.sim.body.len() < 2 || cycle.dir_at(head_cell) != node.sim.current_dir.opposite();
        let on_manifold = non_reversing
            && verify_monotone_body_order(&body_vec, &cycle.rank, node.sim.pending_growth).is_ok();
        if on_manifold {
            hamiltonian_invariant_states += 1;
        }
        let decision = choose_certified_shortcut_dir(&node.sim, &cycle, &shortcut_cfg);
        let mut h_probe = node.sim.clone();
        let h_out = h_probe.step_with_cycle_ranks(decision.dir, Some(&cycle.rank));
        if h_out.terminal.map(|t| t.is_death()).unwrap_or(false) {
            if on_manifold {
                hamiltonian_dead_ends += 1;
            } else {
                unaligned_dead_ends += 1;
            }
        }

        // Expand Hamiltonian-safe follow move + any safe cycle-order-preserving move.
        let candidate_dirs = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];
        for &d in &candidate_dirs {
            if d == node.sim.current_dir.opposite() {
                continue;
            }
            edges_explored += 1;
            let mut next_sim = node.sim.clone();
            let outcome = next_sim.step_with_cycle_ranks(d, Some(&cycle.rank));
            if outcome.terminal.map(|t| t.is_death()).unwrap_or(false) {
                collision_states += 1;
                continue;
            }
            let key = CompactBoardState::from_sim(&next_sim);
            if visited.contains_key(&key) {
                continue;
            }
            if visited.len() >= max_states {
                bounded_out = true;
                continue;
            }
            visited.insert(key, node.depth + 1);
            queue.push_back(QueueNode {
                sim: next_sim,
                depth: node.depth + 1,
            });
        }
    }

    Ok(StateGraphMetrics {
        width,
        height,
        wrap,
        total_cells,
        states_visited: visited.len(),
        hamiltonian_invariant_states,
        edges_explored,
        max_bfs_depth,
        victory_states,
        collision_states,
        hamiltonian_dead_ends,
        unaligned_dead_ends,
        max_length_reached,
        min_ticks_to_victory,
        bounded_out,
        length_histogram,
    })
}

/// Evaluates whether the certified Hamiltonian cycle solver guarantees zero
/// dead ends over a deterministic roll-out on tiny boards of varying aspect ratios.
pub fn audit_tiny_board_suite() -> Result<Vec<StateGraphMetrics>, String> {
    let cases = [
        (2, 2, false, 4_000),
        (2, 4, false, 12_000),
        (4, 2, false, 12_000),
        (3, 4, false, 20_000),
        (3, 3, true, 12_000),
    ];
    let mut reports = Vec::with_capacity(cases.len());
    for (w, h, wrap, limit) in cases {
        let rep = analyze_tiny_state_graph(w, h, wrap, limit)?;
        reports.push(rep);
    }
    Ok(reports)
}

#[cfg(test)]
mod compact_state_tests {
    use super::*;
    #[test]
    fn compact_head_matches_tail_to_head_representation() {
        let state = CompactBoardState { body: vec![2, 6, 10, 11], food: None, dir: 1 };
        assert_eq!(state.head(), Some(11));
        let empty = CompactBoardState { body: vec![], food: None, dir: 1 };
        assert_eq!(empty.head(), None);
        let singleton = CompactBoardState { body: vec![7], food: None, dir: 1 };
        assert_eq!(singleton.head(), Some(7));
    }
}
