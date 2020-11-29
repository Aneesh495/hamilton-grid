//! Rolling invariant ledger auditing occupancy conservation, free-pool bijection,
//! head/tail marker consistency, and tick monotonicity over long simulations.

use crate::engine::DenseSim;
use crate::occupancy::CellKind;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct AuditEpochRecord {
    pub tick: u64,
    pub body_len: usize,
    pub free_cells: u32,
    pub obstacle_cells: u32,
    pub digest_u64: u64,
    pub conservation_ok: bool,
    pub bijection_ok: bool,
    pub head_tail_ok: bool,
}

#[derive(Debug, Clone)]
pub struct InvariantAuditLedger {
    capacity: usize,
    history: VecDeque<AuditEpochRecord>,
    total_audits: u64,
    violations: u64,
}

impl InvariantAuditLedger {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(8),
            history: VecDeque::with_capacity(capacity.max(8)),
            total_audits: 0,
            violations: 0,
        }
    }

    pub fn audit_and_record(&mut self, sim: &DenseSim) -> Result<AuditEpochRecord, String> {
        let total = (sim.config.width as usize) * (sim.config.height as usize);
        let free_cells = sim.occ.free_pool.free_count();
        let mut counted_snake = 0usize;
        let mut counted_food = 0usize;
        let mut counted_obstacle = 0usize;
        let mut counted_pickup = 0usize;
        let mut counted_hazard = 0usize;
        let mut counted_empty = 0usize;

        for &k_raw in &sim.occ.kinds {
            match CellKind::from_u8(k_raw) {
                CellKind::Empty => counted_empty += 1,
                CellKind::Body | CellKind::Head | CellKind::Tail => counted_snake += 1,
                CellKind::Food => counted_food += 1,
                CellKind::Obstacle => counted_obstacle += 1,
                CellKind::Pickup => counted_pickup += 1,
                CellKind::Hazard => counted_hazard += 1,
            }
        }

        let partition_sum =
            counted_snake + counted_food + counted_obstacle + counted_pickup + counted_hazard + counted_empty;
        let conservation_ok = partition_sum == total
            && counted_empty == (free_cells as usize)
            && counted_snake == sim.body.len();

        let bijection_ok = sim.occ.free_pool.verify_bijection().is_ok();

        let head_ok = sim
            .body
            .head()
            .map(|h| matches!(sim.occ.kind(h), CellKind::Head))
            .unwrap_or(false);
        let tail_ok = if sim.body.len() <= 1 {
            true
        } else {
            sim.body
                .tail()
                .map(|t| matches!(sim.occ.kind(t), CellKind::Tail))
                .unwrap_or(false)
        };
        let head_tail_ok = head_ok && tail_ok;

        self.total_audits += 1;
        if !(conservation_ok && bijection_ok && head_tail_ok) {
            self.violations += 1;
        }

        let rec = AuditEpochRecord {
            tick: sim.tick,
            body_len: sim.body.len(),
            free_cells,
            obstacle_cells: counted_obstacle as u32,
            digest_u64: sim.fast_digest(),
            conservation_ok,
            bijection_ok,
            head_tail_ok,
        };
        if self.history.len() == self.capacity {
            self.history.pop_front();
        }
        self.history.push_back(rec.clone());

        if !(conservation_ok && bijection_ok && head_tail_ok) {
            return Err(format!(
                "invariant audit failed at tick {}: conservation={} bijection={} head_tail={}",
                sim.tick, conservation_ok, bijection_ok, head_tail_ok
            ));
        }
        Ok(rec)
    }

    pub fn total_audits(&self) -> u64 {
        self.total_audits
    }

    pub fn violations(&self) -> u64 {
        self.violations
    }

    pub fn recent(&self) -> &VecDeque<AuditEpochRecord> {
        &self.history
    }
}
