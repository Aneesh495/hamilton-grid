//! Alternative permutation-independent `FenwickFreeSet`-backed simulation engine
//! (`FenwickSim`) used to cross-verify `DenseSim` transitions and uniform sampling.

use crate::body_ring::DenseBodyRing;
use crate::coords::{step_index, Dir, GridPos};
use crate::engine::StepOutcome;
use crate::occupancy::{BitGrid, CellKind, FenwickFreeSet};
use crate::rng::DeterministicRng;
use crate::spec::{ReversalPolicy, SimConfig, SpecError, TailVacateRule, TerminalReason};

#[derive(Debug, Clone)]
pub struct FenwickSim {
    pub config: SimConfig,
    pub kinds: Vec<u8>,
    pub occupied: BitGrid,
    pub obstacles: BitGrid,
    pub fenwick: FenwickFreeSet,
    pub body: DenseBodyRing,
    pub rng: DeterministicRng,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub food_cell: Option<u32>,
    pub tick: u64,
    pub score: u64,
    pub foods_eaten: u64,
    pub turns: u64,
    pub terminal: Option<TerminalReason>,
}

impl FenwickSim {
    pub fn with_initial_body(
        config: SimConfig,
        body_tail_to_head: &[u32],
        initial_dir: Dir,
    ) -> Result<Self, SpecError> {
        config.validate()?;
        if config.spawn_rule == crate::spec::SpawnRule::CanonicalCombV1 {
            return Err(SpecError::CanonicalCombEngineUnavailable);
        }
        if body_tail_to_head.is_empty() {
            return Err(SpecError::InvalidInitialLength(0));
        }
        let w = config.width;
        let h = config.height;
        let total = (w * h) as usize;
        let mut kinds = vec![CellKind::Empty as u8; total];
        let mut occupied = BitGrid::new(total as u32);
        let obstacles = BitGrid::new(total as u32);
        let mut fenwick = FenwickFreeSet::new(total);
        let mut body = DenseBodyRing::with_capacity(total);
        let rng = DeterministicRng::new(config.rng_kind, config.seed);

        let len = body_tail_to_head.len();
        for (i, &c) in body_tail_to_head.iter().enumerate() {
            let k = if i + 1 == len {
                CellKind::Head
            } else if i == 0 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            body.push_head(c);
            kinds[c as usize] = k as u8;
            occupied.set(c);
            fenwick.set_free(c as usize, false);
        }

        let mut sim = Self {
            config,
            kinds,
            occupied,
            obstacles,
            fenwick,
            body,
            rng,
            current_dir: initial_dir,
            pending_growth: 0,
            food_cell: None,
            tick: 0,
            score: 0,
            foods_eaten: 0,
            turns: 0,
            terminal: None,
        };
        sim.spawn_food_canonical();
        Ok(sim)
    }

    pub fn spawn_food_canonical(&mut self) -> Option<u32> {
        let free_n = self.fenwick.free_count();
        if free_n == 0 {
            self.food_cell = None;
            self.terminal = Some(TerminalReason::VictoryFullBoard);
            return None;
        }
        let k = self.rng.uniform_u32(free_n);
        let cell = self.fenwick.select(k)?;
        self.kinds[cell as usize] = CellKind::Food as u8;
        self.fenwick.set_free(cell as usize, false);
        self.food_cell = Some(cell);
        Some(cell)
    }

    pub fn step(&mut self, requested_dir: Dir) -> StepOutcome {
        let prev_head_idx = self.body.head().unwrap_or(0);
        let prev_head = GridPos::from_index(prev_head_idx, self.config.width).to_world();
        if let Some(term) = self.terminal {
            return StepOutcome {
                tick: self.tick,
                dir: self.current_dir,
                prev_head,
                next_head: prev_head,
                ate_food: false,
                ate_pickup: false,
                vacated_tail: None,
                spawned_food: None,
                terminal: Some(term),
                batch_steps: 0,
                fast_digest: self.tick,
            };
        }

        let dir = if self.body.len() >= 2
            && self.config.reversal_policy == ReversalPolicy::RejectReverseWhenLenGt1
            && requested_dir == self.current_dir.opposite()
        {
            self.current_dir
        } else {
            requested_dir
        };
        if dir != self.current_dir {
            self.turns += 1;
        }
        self.current_dir = dir;

        let wrap = self.config.topology.wraps();
        let next_idx = match step_index(prev_head_idx, dir, self.config.width, self.config.height, wrap) {
            Some(c) => c,
            None => {
                self.tick += 1;
                self.terminal = Some(TerminalReason::CollisionWall);
                return StepOutcome {
                    tick: self.tick,
                    dir,
                    prev_head,
                    next_head: prev_head.step_unbounded(dir),
                    ate_food: false,
                    ate_pickup: false,
                    vacated_tail: None,
                    spawned_food: None,
                    terminal: self.terminal,
                    batch_steps: 1,
                    fast_digest: self.tick,
                };
            }
        };
        let next_head = GridPos::from_index(next_idx, self.config.width).to_world();

        if self.obstacles.get(next_idx) {
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionObstacle);
            return StepOutcome {
                tick: self.tick,
                dir,
                prev_head,
                next_head,
                ate_food: false,
                ate_pickup: false,
                vacated_tail: None,
                spawned_food: None,
                terminal: self.terminal,
                batch_steps: 1,
                fast_digest: self.tick,
            };
        }

        let ate_food = self.food_cell == Some(next_idx);
        let growth = if ate_food && self.config.mode.grows_on_food() {
            self.config.growth_per_food
        } else {
            0
        };
        let will_grow = self.pending_growth > 0 || growth > 0;
        let mut vacated_tail = None;

        if !will_grow && self.config.tail_rule == TailVacateRule::VacateBeforeCollision {
            if let Some(old_tail) = self.body.pop_tail() {
                self.kinds[old_tail as usize] = CellKind::Empty as u8;
                self.occupied.clear(old_tail);
                self.fenwick.set_free(old_tail as usize, true);
                vacated_tail = Some(GridPos::from_index(old_tail, self.config.width).to_world());
                if let Some(nt) = self.body.tail() {
                    if self.body.len() > 1 {
                        self.kinds[nt as usize] = CellKind::Tail as u8;
                    }
                }
            }
        }

        if self.occupied.get(next_idx) {
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionSelf);
            return StepOutcome {
                tick: self.tick,
                dir,
                prev_head,
                next_head,
                ate_food: false,
                ate_pickup: false,
                vacated_tail,
                spawned_food: None,
                terminal: self.terminal,
                batch_steps: 1,
                fast_digest: self.tick,
            };
        }

        if ate_food {
            self.kinds[next_idx as usize] = CellKind::Empty as u8;
            self.fenwick.set_free(next_idx as usize, true);
            self.food_cell = None;
            self.foods_eaten += 1;
            self.score += 1;
            self.pending_growth = self.pending_growth.saturating_add(growth);
        }

        if let Some(old_head) = self.body.head() {
            self.kinds[old_head as usize] = if self.body.len() == 1 {
                CellKind::Tail as u8
            } else {
                CellKind::Body as u8
            };
        }
        self.body.push_head(next_idx);
        self.kinds[next_idx as usize] = CellKind::Head as u8;
        self.occupied.set(next_idx);
        self.fenwick.set_free(next_idx as usize, false);

        if self.pending_growth > 0 {
            self.pending_growth -= 1;
        }

        let mut spawned_food = None;
        if ate_food {
            if let Some(nf) = self.spawn_food_canonical() {
                spawned_food = Some(GridPos::from_index(nf, self.config.width).to_world());
            }
        }
        self.tick += 1;

        StepOutcome {
            tick: self.tick,
            dir,
            prev_head,
            next_head,
            ate_food,
            ate_pickup: false,
            vacated_tail,
            spawned_food,
            terminal: self.terminal,
            batch_steps: 1,
            fast_digest: self.tick ^ (next_idx as u64),
        }
    }
}
