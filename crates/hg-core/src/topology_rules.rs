//! Dynamic topology rules: deterministic moving patrol hazards and periodic
//! gate barriers for testing `TotalTokenAvoid` dynamic evasion and gate scheduling.

use crate::coords::{step_index, Dir, GridPos};
use crate::engine::DenseSim;
use crate::occupancy::CellKind;

#[derive(Debug, Clone)]
pub struct PatrolHazard {
    pub cell: u32,
    pub dir: Dir,
    pub min_x: u32,
    pub max_x: u32,
    pub min_y: u32,
    pub max_y: u32,
}

#[derive(Debug, Clone)]
pub struct PatrolSchedule {
    pub step_every_ticks: u64,
    pub patrols: Vec<PatrolHazard>,
}

impl PatrolSchedule {
    pub fn new(step_every_ticks: u64) -> Self {
        Self {
            step_every_ticks: step_every_ticks.max(1),
            patrols: Vec::new(),
        }
    }

    pub fn add_horizontal_patrol(
        &mut self,
        sim: &mut DenseSim,
        y: u32,
        min_x: u32,
        max_x: u32,
        start_x: u32,
        dir: Dir,
    ) -> bool {
        let cell = GridPos::new(start_x, y).to_index(sim.config.width);
        if sim.occ.kind(cell) != CellKind::Empty {
            return false;
        }
        sim.occ.place_item(cell, CellKind::Hazard);
        sim.hazard_cells.push(cell);
        self.patrols.push(PatrolHazard {
            cell,
            dir,
            min_x,
            max_x,
            min_y: y,
            max_y: y,
        });
        true
    }

    /// Advances all patrolling hazard tokens by 1 cell when `sim.tick % step_every_ticks == 0`,
    /// bouncing cleanly off patrol bounds and never stepping directly onto snake segments.
    pub fn advance_if_due(&mut self, sim: &mut DenseSim) {
        if sim.tick % self.step_every_ticks != 0 || sim.terminal.is_some() {
            return;
        }
        let w = sim.config.width;
        let h = sim.config.height;
        let wrap = sim.config.topology.wraps();

        for p in &mut self.patrols {
            let mut next_d = p.dir;
            let mut cand = step_index(p.cell, next_d, w, h, wrap);
            let mut valid = cand.map(|c| {
                let gp = GridPos::from_index(c, w);
                gp.x >= p.min_x
                    && gp.x <= p.max_x
                    && gp.y >= p.min_y
                    && gp.y <= p.max_y
                    && sim.occ.kind(c) == CellKind::Empty
            });
            if valid != Some(true) {
                next_d = next_d.opposite();
                cand = step_index(p.cell, next_d, w, h, wrap);
                valid = cand.map(|c| {
                    let gp = GridPos::from_index(c, w);
                    gp.x >= p.min_x
                        && gp.x <= p.max_x
                        && gp.y >= p.min_y
                        && gp.y <= p.max_y
                        && sim.occ.kind(c) == CellKind::Empty
                });
            }
            if valid == Some(true) {
                if let Some(nc) = cand {
                    sim.occ.clear_item(p.cell);
                    sim.occ.place_item(nc, CellKind::Hazard);
                    if let Some(pos) = sim.hazard_cells.iter().position(|&c| c == p.cell) {
                        sim.hazard_cells[pos] = nc;
                    }
                    p.cell = nc;
                    p.dir = next_d;
                }
            }
        }
    }
}
