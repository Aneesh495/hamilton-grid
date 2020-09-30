//! Adversarial fixture & worst-case scenario generator for stress-testing
//! shortcut headroom, near-full tail chasing, and blocked-graph fallbacks.

use crate::builder::CycleTable;
use hg_core::{CellKind, DenseSim, Dir, GridPos, SimConfig};

#[derive(Debug, Clone)]
pub struct AdversarialFixture {
    pub name: String,
    pub sim: DenseSim,
    pub description: String,
}

/// Generates a suite of worst-case near-full and adversarial-food fixtures:
/// 1. `near_full_last_2_cells`: length = N-2 with food at tail-1 and pending_growth=1.
/// 2. `stretched_gap_trapped_tail`: snake stretched across 90% of cycle with gap_to_tail = 5.
/// 3. `checker_corridor_obstacles`: dense symmetric obstacles testing fallback search.
pub fn build_adversarial_fixtures(cycle: &CycleTable) -> Result<Vec<AdversarialFixture>, String> {
    let w = cycle.width;
    let h = cycle.height;
    let n = cycle.len();
    if n < 16 {
        return Err("adversarial fixtures require at least 16 cells".to_string());
    }

    let mut fixtures = Vec::new();

    // Fixture 1: Near-full board with only 2 free cells left and food right ahead of head
    {
        let (body, dir) = cycle.aligned_initial_body((n - 2) as u32);
        let cfg = SimConfig::standard_board(w, h, 9001);
        let mut sim = DenseSim::with_initial_body_empty(cfg, &body, dir, false)
            .map_err(|e| format!("{}", e))?;
        let food_c = cycle.cycle[n - 2];
        sim.occ.place_item(food_c, CellKind::Food);
        sim.food_cell = Some(food_c);
        fixtures.push(AdversarialFixture {
            name: "near_full_last_2_cells".to_string(),
            sim,
            description: "Length N-2 with 2 free cells remaining directly ahead of head".to_string(),
        });
    }

    // Fixture 2: Stretched shortcut body leaving tight gap_to_tail = 5 with pending_growth = 1
    {
        let body = vec![cycle.cycle[0], cycle.cycle[2], cycle.cycle[n - 5]];
        let cfg = SimConfig::standard_board(w, h, 9002);
        let mut sim = DenseSim::with_initial_body_empty(cfg, &body, cycle.dir_at(cycle.cycle[n - 5]), false)
            .map_err(|e| format!("{}", e))?;
        sim.pending_growth = 1;
        let food_c = cycle.cycle[n - 2];
        sim.occ.place_item(food_c, CellKind::Food);
        sim.food_cell = Some(food_c);
        fixtures.push(AdversarialFixture {
            name: "stretched_gap_trapped_tail".to_string(),
            sim,
            description: "Stretched shortcut arc leaving gap_to_tail=5 while pending_growth=1".to_string(),
        });
    }

    // Fixture 3: Blocked obstacle maze on interior cells
    {
        let mut cfg = SimConfig::standard_board(w, h, 9003);
        cfg.topology = hg_core::TopologyKind::BlockedGraph;
        let mut sim = DenseSim::with_initial_body_empty(
            cfg,
            &[GridPos::new(0, 0).to_index(w), GridPos::new(1, 0).to_index(w)],
            Dir::Right,
            false,
        )
        .map_err(|e| format!("{}", e))?;
        for y in (2..h.saturating_sub(2)).step_by(3) {
            for x in (2..w.saturating_sub(2)).step_by(3) {
                let c = GridPos::new(x, y).to_index(w);
                if sim.occ.kind(c) == CellKind::Empty {
                    sim.occ.place_item(c, CellKind::Obstacle);
                }
            }
        }
        sim.spawn_next_food(None);
        fixtures.push(AdversarialFixture {
            name: "blocked_pillar_maze".to_string(),
            sim,
            description: "Regular 3-stride obstacle lattice testing search fallback".to_string(),
        });
    }

    Ok(fixtures)
}
