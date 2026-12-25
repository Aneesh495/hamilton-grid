use crate::builder::{CyclePattern, CycleTable};
use hg_core::{are_adjacent, dir_between_indices, DenseSim, Dir, SimConfig, TerminalReason};
use std::collections::{BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleCertificate {
    pub width: u32,
    pub height: u32,
    pub wrap: bool,
    pub pattern: CyclePattern,
    pub total_cells: usize,
    pub is_bijective: bool,
    pub is_adjacent: bool,
    pub closure_adjacent: bool,
    pub rank_consistent: bool,
    pub dir_table_consistent: bool,
    pub cycle_digest_u64: u64,
    pub valid: bool,
    pub errors: Vec<String>,
}

/// Independently verifies every mathematical property of a `CycleTable`:
/// 1. Bijective coverage of all `width * height` cells.
/// 2. Orthogonal 4-neighbor adjacency for every edge `(cycle[i], cycle[i+1])`.
/// 3. Closure edge `(cycle[N-1], cycle[0])` respects wrap setting.
/// 4. Rank array is exact inverse of `cycle`.
/// 5. `next_dir` matches `dir_between_indices`.
pub fn verify_cycle_certificate(table: &CycleTable) -> CycleCertificate {
    let n = (table.width as usize) * (table.height as usize);
    // Match the domain of CycleTable::build: an empty/degenerate board
    // is not an admissible Hamiltonian cycle, even if every array is empty.
    if table.width < 2 || table.height < 2 {
        return CycleCertificate {
            width: table.width,
            height: table.height,
            wrap: table.wrap,
            pattern: table.pattern,
            total_cells: n,
            is_bijective: false,
            is_adjacent: false,
            closure_adjacent: false,
            rank_consistent: false,
            dir_table_consistent: false,
            cycle_digest_u64: 0,
            valid: false,
            errors: vec!["cycle grid dimensions must both be at least two".to_string()],
        };
    }
    let mut errors = Vec::new();
    let mut seen = vec![false; n];
    let mut is_bijective = table.cycle.len() == n;
    if !is_bijective {
        errors.push(format!("cycle length {} != expected {}", table.cycle.len(), n));
    }

    for (idx, &cell) in table.cycle.iter().enumerate() {
        let cu = cell as usize;
        if cu >= n {
            is_bijective = false;
            errors.push(format!("cycle[{}]={} out of bounds {}", idx, cell, n));
            continue;
        }
        if seen[cu] {
            is_bijective = false;
            errors.push(format!("duplicate cell {} at cycle[{}]", cell, idx));
        }
        seen[cu] = true;
    }
    if seen.iter().any(|&v| !v) {
        is_bijective = false;
        errors.push("cycle misses at least one grid cell".to_string());
    }

    let mut is_adjacent = true;
    let mut closure_adjacent = true;
    let mut dir_table_consistent = table.next_dir.len() == n;
    for i in 0..table.cycle.len() {
        let a = table.cycle[i];
        let b = table.cycle[(i + 1) % table.cycle.len()];
        if !are_adjacent(a, b, table.width, table.height, table.wrap) {
            if i + 1 == table.cycle.len() {
                closure_adjacent = false;
            } else {
                is_adjacent = false;
            }
            if errors.len() < 16 {
                errors.push(format!("non-adjacent edge {} -> {} at step {}", a, b, i));
            }
        } else if dir_table_consistent {
            let expected_d = dir_between_indices(a, b, table.width, table.height, table.wrap);
            let stored_d = Dir::from_u8(table.next_dir[a as usize]);
            if expected_d != stored_d {
                dir_table_consistent = false;
                if errors.len() < 16 {
                    errors.push(format!(
                        "next_dir mismatch at cell {}: stored {:?} != expected {:?}",
                        a, stored_d, expected_d
                    ));
                }
            }
        }
    }

    let mut rank_consistent = table.rank.len() == n;
    if rank_consistent && is_bijective {
        for (i, &c) in table.cycle.iter().enumerate() {
            if table.rank[c as usize] as usize != i {
                rank_consistent = false;
                if errors.len() < 16 {
                    errors.push(format!(
                        "rank[{}]={} != cycle index {}",
                        c, table.rank[c as usize], i
                    ));
                }
                break;
            }
        }
    }

    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in &table.cycle {
        digest ^= c as u64;
        digest = digest.wrapping_mul(0x1000_0000_01b3);
    }

    let valid = is_bijective
        && is_adjacent
        && closure_adjacent
        && rank_consistent
        && dir_table_consistent
        && errors.is_empty();

    CycleCertificate {
        width: table.width,
        height: table.height,
        wrap: table.wrap,
        pattern: table.pattern,
        total_cells: n,
        is_bijective,
        is_adjacent,
        closure_adjacent,
        rank_consistent,
        dir_table_consistent,
        cycle_digest_u64: digest,
        valid,
        errors,
    }
}

/// Verifies that the snake body from tail `b_0` to head `b_{L-1}` has strictly
/// increasing cyclic rank relative to `b_0`, and that `gap(head, tail) >= pending_growth + 1`.
pub fn verify_monotone_body_order(
    body_tail_to_head: &[u32],
    cycle_rank: &[u32],
    pending_growth: u32,
) -> Result<(), String> {
    if body_tail_to_head.is_empty() {
        return Err("empty snake body".to_string());
    }
    let n = cycle_rank.len() as u32;
    let tail_rank = cycle_rank[body_tail_to_head[0] as usize];
    let mut prev_rel = 0u32;
    for (idx, &cell) in body_tail_to_head.iter().enumerate().skip(1) {
        let rel = (cycle_rank[cell as usize] + n - tail_rank) % n;
        if rel <= prev_rel {
            return Err(format!(
                "monotone cyclic order violated at segment {}: prev_rel={} cur_rel={}",
                idx, prev_rel, rel
            ));
        }
        prev_rel = rel;
    }
    if body_tail_to_head.len() < n as usize {
        let head = *body_tail_to_head.last().unwrap();
        let tail = body_tail_to_head[0];
        let gap_head_to_tail = (cycle_rank[tail as usize] + n - cycle_rank[head as usize]) % n;
        if gap_head_to_tail < pending_growth + 1 && pending_growth > 0 {
            return Err(format!(
                "insufficient gap_head_to_tail={} for pending_growth={}",
                gap_head_to_tail, pending_growth
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExhaustiveAuditReport {
    pub width: u32,
    pub height: u32,
    pub wrap: bool,
    pub states_visited: usize,
    pub transitions_checked: usize,
    pub victories_reached: usize,
    pub collisions_observed: usize,
    pub same_tick_tail_vacates: usize,
    pub full_board_no_spawn_verified: usize,
    pub passed: bool,
    pub failure_reason: Option<String>,
}

/// Exhaustively explores the reachable state graph under the certified Hamiltonian
/// cycle policy starting from an aligned length-2 snake across all possible food
/// placements at every growth step (true nondeterministic branching over food spawn!).
pub fn exhaustive_tiny_state_walk(
    width: u32,
    height: u32,
    wrap: bool,
    max_states: usize,
) -> ExhaustiveAuditReport {
    let table = match CycleTable::build(width, height, wrap, CyclePattern::CombHorizontal) {
        Ok(t) => t,
        Err(e) => {
            return ExhaustiveAuditReport {
                width,
                height,
                wrap,
                states_visited: 0,
                transitions_checked: 0,
                victories_reached: 0,
                collisions_observed: 0,
                same_tick_tail_vacates: 0,
                full_board_no_spawn_verified: 0,
                passed: false,
                failure_reason: Some(format!("{}", e)),
            };
        }
    };

    let cert = verify_cycle_certificate(&table);
    if !cert.valid {
        return ExhaustiveAuditReport {
            width,
            height,
            wrap,
            states_visited: 0,
            transitions_checked: 0,
            victories_reached: 0,
            collisions_observed: 0,
            same_tick_tail_vacates: 0,
            full_board_no_spawn_verified: 0,
            passed: false,
            failure_reason: Some(cert.errors.join("; ")),
        };
    }

    let n = table.len();
    let (init_body, init_dir) = table.aligned_initial_body(2);
    let mut queue: VecDeque<(Vec<u32>, Dir, Option<u32>)> = VecDeque::new();
    let mut visited: BTreeSet<(Vec<u32>, Option<u32>)> = BTreeSet::new();

    for f in 0..n as u32 {
        if !init_body.contains(&f) {
            let key = (init_body.clone(), Some(f));
            if visited.insert(key.clone()) {
                queue.push_back((init_body.clone(), init_dir, Some(f)));
            }
        }
    }

    let mut transitions_checked = 0usize;
    let mut victories_reached = 0usize;
    let mut collisions_observed = 0usize;
    let mut same_tick_tail_vacates = 0usize;
    let mut full_board_no_spawn_verified = 0usize;

    while let Some((body, dir, food)) = queue.pop_front() {
        if visited.len() > max_states {
            break;
        }
        let head = *body.last().unwrap();
        let next_dir = table.dir_at(head);

        let mut cfg = SimConfig::standard_board(width, height, 1);
        if wrap {
            cfg.topology = hg_core::TopologyKind::TorusWrap;
        }
        let mut sim = match DenseSim::with_initial_body(cfg, &body, dir, false) {
            Ok(s) => s,
            Err(e) => {
                return ExhaustiveAuditReport {
                    width,
                    height,
                    wrap,
                    states_visited: visited.len(),
                    transitions_checked,
                    victories_reached,
                    collisions_observed,
                    same_tick_tail_vacates,
                    full_board_no_spawn_verified,
                    passed: false,
                    failure_reason: Some(format!("{}", e)),
                };
            }
        };
        if let Some(old_f) = sim.food_cell {
            sim.occ.clear_item(old_f);
            sim.food_cell = None;
        }
        if let Some(f) = food {
            sim.occ.place_item(f, hg_core::CellKind::Food);
            sim.food_cell = Some(f);
        }

        let prev_tail = sim.body.tail();
        let next_cell = table.next_cell(head);
        let out = sim.step(next_dir);
        transitions_checked += 1;

        if out.vacated_tail.is_some() && Some(next_cell) == prev_tail && out.terminal.is_none() {
            same_tick_tail_vacates += 1;
        }

        if let Some(term) = out.terminal {
            if term == TerminalReason::VictoryFullBoard {
                victories_reached += 1;
                if sim.food_cell.is_none() && out.spawned_food.is_none() && sim.body.len() == n {
                    full_board_no_spawn_verified += 1;
                } else {
                    return ExhaustiveAuditReport {
                        width,
                        height,
                        wrap,
                        states_visited: visited.len(),
                        transitions_checked,
                        victories_reached,
                        collisions_observed,
                        same_tick_tail_vacates,
                        full_board_no_spawn_verified,
                        passed: false,
                        failure_reason: Some("victory violated full-board no-spawn invariant".to_string()),
                    };
                }
            } else {
                collisions_observed += 1;
                return ExhaustiveAuditReport {
                    width,
                    height,
                    wrap,
                    states_visited: visited.len(),
                    transitions_checked,
                    victories_reached,
                    collisions_observed,
                    same_tick_tail_vacates,
                    full_board_no_spawn_verified,
                    passed: false,
                    failure_reason: Some(format!("unexpected collision {:?} under certified cycle", term)),
                };
            }
            continue;
        }

        let next_body = sim.body.to_vec_tail_to_head();
        if let Err(e) = verify_monotone_body_order(&next_body, &table.rank, sim.pending_growth) {
            return ExhaustiveAuditReport {
                width,
                height,
                wrap,
                states_visited: visited.len(),
                transitions_checked,
                victories_reached,
                collisions_observed,
                same_tick_tail_vacates,
                full_board_no_spawn_verified,
                passed: false,
                failure_reason: Some(e),
            };
        }

        if out.ate_food {
            // Clear auto-spawned food first so free_slice includes every non-body cell,
            // then branch over ALL free cells for next food placement!
            if let Some(auto_f) = sim.food_cell {
                sim.occ.clear_item(auto_f);
                sim.food_cell = None;
            }
            for &free_cell in sim.occ.free_pool.free_slice() {
                let key = (next_body.clone(), Some(free_cell));
                if visited.insert(key) {
                    queue.push_back((next_body.clone(), sim.current_dir, Some(free_cell)));
                }
            }
        } else {
            let key = (next_body.clone(), sim.food_cell);
            if visited.insert(key) {
                queue.push_back((next_body, sim.current_dir, sim.food_cell));
            }
        }
    }

    ExhaustiveAuditReport {
        width,
        height,
        wrap,
        states_visited: visited.len(),
        transitions_checked,
        victories_reached,
        collisions_observed,
        same_tick_tail_vacates,
        full_board_no_spawn_verified,
        passed: collisions_observed == 0 && victories_reached > 0,
        failure_reason: None,
    }
}


#[cfg(test)]
mod certificate_dimension_tests {
    use super::*;

    #[test]
    fn empty_grid_is_not_a_hamiltonian_cycle_certificate() {
        for (width, height) in [(0, 0), (0, 2), (2, 0)] {
            let table = CycleTable {
                width,
                height,
                wrap: false,
                pattern: CyclePattern::CombHorizontal,
                cycle: vec![],
                rank: vec![],
                next_dir: vec![],
                prefix_turns: vec![],
            };
            assert!(!verify_cycle_certificate(&table).valid);
        }
        let square = CycleTable::build(2, 2, false, CyclePattern::CombHorizontal).unwrap();
        assert!(verify_cycle_certificate(&square).valid);
    }
}
