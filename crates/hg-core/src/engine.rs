use crate::body_ring::{DenseBodyRing, SparseBodyRing};
use crate::coords::{step_index, Dir, GridPos, WorldPos};
use crate::occupancy::{CellKind, DenseOccupancy, SparseChunkMap};
use crate::rng::DeterministicRng;
use crate::spec::{
    GameMode, MemoryAccounting, ObstaclePreset, ReversalPolicy, SimConfig, SpawnRule, SpecError,
    TailVacateRule, TerminalReason, TopologyKind,
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    pub tick: u64,
    pub dir: Dir,
    pub prev_head: WorldPos,
    pub next_head: WorldPos,
    pub ate_food: bool,
    pub ate_pickup: bool,
    pub vacated_tail: Option<WorldPos>,
    pub spawned_food: Option<WorldPos>,
    pub terminal: Option<TerminalReason>,
    pub batch_steps: u64,
    pub fast_digest: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimSnapshot {
    pub config: SimConfig,
    pub tick: u64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub score: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub turns: u64,
    pub resets: u64,
    pub terminal: Option<TerminalReason>,
    pub rng_words: [u64; 4],
    pub food: Option<WorldPos>,
    pub body_tail_to_head: Vec<WorldPos>,
    pub obstacles: Vec<WorldPos>,
    pub pickups: Vec<WorldPos>,
    pub hazards: Vec<WorldPos>,
}

#[inline(always)]
fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[derive(Debug, Clone)]
pub struct DenseSim {
    pub config: SimConfig,
    pub occ: DenseOccupancy,
    pub body: DenseBodyRing,
    pub rng: DeterministicRng,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub food_cell: Option<u32>,
    pub pickup_cells: Vec<u32>,
    pub hazard_cells: Vec<u32>,
    pub tick: u64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub score: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub turns: u64,
    pub resets: u64,
    pub terminal: Option<TerminalReason>,
    pub body_xor_hash: u64,
}

impl DenseSim {
    pub fn new(config: SimConfig) -> Result<Self, SpecError> {
        Self::new_with_options(config, true)
    }

    pub fn new_with_options(config: SimConfig, track_heatmap: bool) -> Result<Self, SpecError> {
        config.validate()?;
        if !config.topology.is_finite() {
            return Err(SpecError::ModeTopologyMismatch {
                mode: config.mode,
                topology: config.topology,
            });
        }
        let w = config.width;
        let h = config.height;
        let total = (w * h) as usize;
        let mut occ = DenseOccupancy::new(w, h, track_heatmap);
        if config.spawn_rule == SpawnRule::CanonicalCombV1 {
            occ.enable_canonical_free_index();
        }
        let mut body = DenseBodyRing::with_capacity(total);
        let rng = DeterministicRng::new(config.rng_kind, config.seed);

        // Place default horizontal snake in safe interior or top-left for small boards
        let init_len = config.initial_length;
        let start_y = if h > 2 { h / 2 } else { 0 };
        let start_x = if w >= init_len + 2 {
            (w - init_len) / 2
        } else {
            0
        };
        let mut body_xor_hash = 0u64;
        for i in 0..init_len {
            let x = (start_x + i) % w;
            let y = (start_y + (start_x + i) / w) % h;
            let idx = GridPos::new(x, y).to_index(w);
            let kind = if i == init_len - 1 {
                CellKind::Head
            } else if i == 0 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            body.push_head(idx);
            occ.mark_snake(idx, kind);
            body_xor_hash ^= mix64(idx as u64 + 1);
        }

        let mut sim = Self {
            config,
            occ,
            body,
            rng,
            current_dir: Dir::Right,
            pending_growth: 0,
            food_cell: None,
            pickup_cells: Vec::new(),
            hazard_cells: Vec::new(),
            tick: 0,
            raw_ticks: 0,
            batched_ticks: 0,
            score: 0,
            foods_eaten: 0,
            pickups_eaten: 0,
            turns: 0,
            resets: 0,
            terminal: None,
            body_xor_hash,
        };

        sim.populate_obstacles();
        sim.populate_initial_items();
        Ok(sim)
    }

    pub fn with_initial_body(
        config: SimConfig,
        body_tail_to_head: &[u32],
        initial_dir: Dir,
        track_heatmap: bool,
    ) -> Result<Self, SpecError> {
        let mut sim = Self::with_initial_body_empty(
            config,
            body_tail_to_head,
            initial_dir,
            track_heatmap,
        )?;
        sim.populate_obstacles();
        sim.populate_initial_items();
        Ok(sim)
    }

    pub fn with_initial_body_empty(
        config: SimConfig,
        body_tail_to_head: &[u32],
        initial_dir: Dir,
        track_heatmap: bool,
    ) -> Result<Self, SpecError> {
        config.validate()?;
        if body_tail_to_head.is_empty() {
            return Err(SpecError::InvalidInitialLength(0));
        }
        let w = config.width;
        let h = config.height;
        let total = (w * h) as usize;
        let mut occ = DenseOccupancy::new(w, h, track_heatmap);
        if config.spawn_rule == SpawnRule::CanonicalCombV1 {
            occ.enable_canonical_free_index();
        }
        let mut body = DenseBodyRing::with_capacity(total);
        let rng = DeterministicRng::new(config.rng_kind, config.seed);

        let mut body_xor_hash = 0u64;
        let len = body_tail_to_head.len();
        for (i, &cell) in body_tail_to_head.iter().enumerate() {
            let kind = if i + 1 == len {
                CellKind::Head
            } else if i == 0 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            body.push_head(cell);
            occ.mark_snake(cell, kind);
            body_xor_hash ^= mix64(cell as u64 + 1);
        }

        Ok(Self {
            config,
            occ,
            body,
            rng,
            current_dir: initial_dir,
            pending_growth: 0,
            food_cell: None,
            pickup_cells: Vec::new(),
            hazard_cells: Vec::new(),
            tick: 0,
            raw_ticks: 0,
            batched_ticks: 0,
            score: 0,
            foods_eaten: 0,
            pickups_eaten: 0,
            turns: 0,
            resets: 0,
            terminal: None,
            body_xor_hash,
        })
    }

    fn populate_obstacles(&mut self) {
        let w = self.config.width;
        let h = self.config.height;
        let preset = self.config.obstacle_preset;
        if preset == ObstaclePreset::None {
            return;
        }
        match preset {
            ObstaclePreset::None => {}
            ObstaclePreset::SymmetricPillars => {
                if w >= 8 && h >= 8 {
                    let coords = [
                        (w / 4, h / 4),
                        (3 * w / 4, h / 4),
                        (w / 4, 3 * h / 4),
                        (3 * w / 4, 3 * h / 4),
                    ];
                    for (px, py) in coords {
                        let idx = GridPos::new(px, py).to_index(w);
                        if self.occ.kind(idx) == CellKind::Empty {
                            self.occ.place_item(idx, CellKind::Obstacle);
                        }
                    }
                }
            }
            ObstaclePreset::CrossGates => {
                if w >= 12 && h >= 12 {
                    let cx = w / 2;
                    let cy = h / 2;
                    for d in 2..=(w.min(h) / 5) {
                        for &(px, py) in &[(cx - d, cy), (cx + d, cy), (cx, cy - d), (cx, cy + d)] {
                            let idx = GridPos::new(px, py).to_index(w);
                            if self.occ.kind(idx) == CellKind::Empty {
                                self.occ.place_item(idx, CellKind::Obstacle);
                            }
                        }
                    }
                }
            }
            ObstaclePreset::DeterministicSparse => {
                let target = ((self.occ.total_cells() as u64)
                    * (self.config.obstacle_density_bps as u64)
                    / 10_000) as usize;
                let mut obs_rng = self.rng.fork(0x0b57_ac1e);
                let mut placed = 0usize;
                let mut tries = 0usize;
                while placed < target && tries < target * 8 + 64 {
                    tries += 1;
                    if let Some(cell) = self.occ.free_pool.sample_uniform(&mut obs_rng) {
                        self.occ.place_item(cell, CellKind::Obstacle);
                        placed += 1;
                    } else {
                        break;
                    }
                }
            }
        }
    }

    fn populate_initial_items(&mut self) {
        if self.occ.occupied.ones() == self.occ.playable_cells() {
            self.terminal = Some(TerminalReason::VictoryFullBoard);
            return;
        }
        // Place hazard tokens first if TotalTokenAvoid or configured
        for _ in 0..self.config.hazard_token_count {
            if let Some(cell) = self.occ.free_pool.sample_uniform(&mut self.rng) {
                self.occ.place_item(cell, CellKind::Hazard);
                self.hazard_cells.push(cell);
            }
        }
        // Place non-growing pickups if configured
        for _ in 0..self.config.non_growth_pickup_count {
            if let Some(cell) = self.occ.free_pool.sample_uniform(&mut self.rng) {
                self.occ.place_item(cell, CellKind::Pickup);
                self.pickup_cells.push(cell);
            }
        }
        // Place primary food unless mode is purely TotalTokenAvoid without food
        if self.config.mode != GameMode::TotalTokenAvoid {
            self.spawn_next_food(None);
        }
    }

    pub fn spawn_next_food(&mut self, cycle_rank: Option<&[u32]>) -> Option<u32> {
        if self.occ.occupied.ones() >= self.occ.playable_cells() {
            self.food_cell = None;
            self.terminal = Some(TerminalReason::VictoryFullBoard);
            return None;
        }
        let chosen = match self.config.spawn_rule {
            SpawnRule::UniformFreeCell => self.occ.free_pool.sample_uniform(&mut self.rng),
            SpawnRule::CanonicalCombV1 => self.sample_canonical_comb(),
            SpawnRule::AdversarialFarCorner => self.sample_adversarial_far_corner(),
            SpawnRule::AdversarialOppositeCycle => self.sample_adversarial_opposite_cycle(cycle_rank),
        };
        if let Some(cell) = chosen {
            self.occ.place_item(cell, CellKind::Food);
            self.food_cell = Some(cell);
            Some(cell)
        } else {
            self.food_cell = None;
            if self.occ.occupied.ones() >= self.occ.playable_cells() {
                self.terminal = Some(TerminalReason::VictoryFullBoard);
            } else {
                self.terminal = Some(TerminalReason::NoFreeSpawn);
            }
            None
        }
    }

    // Indexed canonical ranking handles noncontiguous bodies after legal shortcuts.
    // The uniform draw remains independent of swap-index pool ordering. The literal
    // scan is retained when the index is absent or its count/selected cell fails
    // a cheap consistency check. The mutation API is the supported state boundary.
    fn sample_canonical_comb(&mut self) -> Option<u32> {
        use crate::comb_spawn::{canonical_comb_cell, canonical_comb_rank};
        let width = self.config.width;
        let height = self.config.height;
        let n = width.checked_mul(height)?;
        let head = canonical_comb_rank(width, height, self.body.head()?)?;
        let free = self.occ.free_pool.free_count();
        if free == 0 { return None; }
        let mut pick = self.rng.uniform_u32(free);
        if let Some(cell) = self.occ.canonical_free_after(head, pick) {
            return Some(cell);
        }
        for offset in 1..n {
            let rank = (head + offset) % n;
            let cell = canonical_comb_cell(width, height, rank)?;
            if self.occ.kind(cell) == CellKind::Empty {
                if pick == 0 { return Some(cell); }
                pick -= 1;
            }
        }
        None
    }

    fn sample_adversarial_far_corner(&mut self) -> Option<u32> {
        let free = self.occ.free_pool.free_slice();
        if free.is_empty() {
            return None;
        }
        let head = self.body.head().unwrap_or(0);
        let hp = GridPos::from_index(head, self.config.width);
        let sample_count = free.len().min(64);
        let mut best_cell = free[0];
        let mut best_dist = 0u32;
        for i in 0..sample_count {
            let cand = if free.len() <= 64 {
                free[i]
            } else {
                let idx = self.rng.uniform_u32(free.len() as u32) as usize;
                free[idx]
            };
            let cp = GridPos::from_index(cand, self.config.width);
            let d = hp.manhattan(cp);
            if d >= best_dist {
                best_dist = d;
                best_cell = cand;
            }
        }
        Some(best_cell)
    }

    fn sample_adversarial_opposite_cycle(&mut self, cycle_rank: Option<&[u32]>) -> Option<u32> {
        let ranks = match cycle_rank {
            Some(r) => r,
            None => return self.sample_adversarial_far_corner(),
        };
        let free = self.occ.free_pool.free_slice();
        if free.is_empty() {
            return None;
        }
        let n = ranks.len() as u32;
        let head = self.body.head().unwrap_or(0) as usize;
        let h_rank = ranks[head];
        let tail = self.body.tail().unwrap_or(0) as usize;
        let t_rank = ranks[tail];
        // Adversarial placement places food just behind tail or at maximum cyclic distance ahead of head
        let sample_count = free.len().min(64);
        let mut best_cell = free[0];
        let mut best_score = 0u32;
        for i in 0..sample_count {
            let cand = if free.len() <= 64 {
                free[i]
            } else {
                let idx = self.rng.uniform_u32(free.len() as u32) as usize;
                free[idx]
            };
            let cr = ranks[cand as usize];
            let d_ahead = (cr + n - h_rank) % n;
            let d_tail = (t_rank + n - cr) % n;
            let score = d_ahead.saturating_add(if d_tail <= 4 { n } else { 0 });
            if score >= best_score {
                best_score = score;
                best_cell = cand;
            }
        }
        Some(best_cell)
    }

    #[inline(always)]
    pub fn resolve_dir(&self, requested: Dir) -> Dir {
        if self.body.len() >= 2
            && self.config.reversal_policy == ReversalPolicy::RejectReverseWhenLenGt1
            && requested == self.current_dir.opposite()
        {
            self.current_dir
        } else {
            requested
        }
    }

    #[inline(always)]
    pub fn fast_digest(&self) -> u64 {
        let h = self.body.head().unwrap_or(0) as u64;
        let t = self.body.tail().unwrap_or(0) as u64;
        let f = self.food_cell.unwrap_or(u32::MAX) as u64;
        let r = self.rng.state_words();
        mix64(
            self.body_xor_hash
                ^ mix64(self.tick)
                ^ mix64((h << 32) | t)
                ^ mix64((self.body.len() as u64) << 32 | f)
                ^ mix64(r[0] ^ r[1]),
        )
    }

    pub fn step(&mut self, requested_dir: Dir) -> StepOutcome {
        self.step_with_cycle_ranks(requested_dir, None)
    }

    pub fn step_with_cycle_ranks(
        &mut self,
        requested_dir: Dir,
        cycle_rank: Option<&[u32]>,
    ) -> StepOutcome {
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
                fast_digest: self.fast_digest(),
            };
        }
        if let Some(max_t) = self.config.max_ticks {
            if self.tick >= max_t {
                self.terminal = Some(TerminalReason::TickBudgetReached);
                return StepOutcome {
                    tick: self.tick,
                    dir: self.current_dir,
                    prev_head,
                    next_head: prev_head,
                    ate_food: false,
                    ate_pickup: false,
                    vacated_tail: None,
                    spawned_food: None,
                    terminal: self.terminal,
                    batch_steps: 0,
                    fast_digest: self.fast_digest(),
                };
            }
        }

        let dir = self.resolve_dir(requested_dir);
        if dir != self.current_dir {
            self.turns += 1;
        }
        self.current_dir = dir;

        let wrap = self.config.topology.wraps();
        let next_idx = match step_index(prev_head_idx, dir, self.config.width, self.config.height, wrap) {
            Some(n) => n,
            None => {
                self.tick += 1;
                self.raw_ticks += 1;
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
                    fast_digest: self.fast_digest(),
                };
            }
        };
        let next_head = GridPos::from_index(next_idx, self.config.width).to_world();

        let next_kind = self.occ.kind(next_idx);
        if next_kind == CellKind::Obstacle {
            self.tick += 1;
            self.raw_ticks += 1;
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
                fast_digest: self.fast_digest(),
            };
        }
        if next_kind == CellKind::Hazard {
            self.tick += 1;
            self.raw_ticks += 1;
            self.terminal = Some(TerminalReason::CollisionHazard);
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
                fast_digest: self.fast_digest(),
            };
        }

        let ate_food = self.food_cell == Some(next_idx);
        let ate_pickup = next_kind == CellKind::Pickup;
        let growth_from_food = if ate_food && self.config.mode.grows_on_food() {
            self.config.growth_per_food
        } else {
            0
        };
        let will_grow = self.pending_growth > 0 || growth_from_food > 0;

        let mut vacated_tail: Option<WorldPos> = None;
        if !will_grow && self.config.tail_rule == TailVacateRule::VacateBeforeCollision {
            if let Some(old_tail) = self.body.pop_tail() {
                self.occ.clear_snake(old_tail);
                self.body_xor_hash ^= mix64(old_tail as u64 + 1);
                vacated_tail = Some(GridPos::from_index(old_tail, self.config.width).to_world());
                if let Some(new_tail) = self.body.tail() {
                    if self.body.len() > 1 {
                        self.occ.retag_snake(new_tail, CellKind::Tail);
                    }
                }
            }
        }

        if self.occ.is_snake(next_idx) {
            self.tick += 1;
            self.raw_ticks += 1;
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
                fast_digest: self.fast_digest(),
            };
        }

        if ate_food {
            self.occ.clear_item(next_idx);
            self.food_cell = None;
            self.foods_eaten += 1;
            self.score += 1;
            self.pending_growth = self.pending_growth.saturating_add(growth_from_food);
        } else if ate_pickup {
            self.occ.clear_item(next_idx);
            if let Some(pos) = self.pickup_cells.iter().position(|&c| c == next_idx) {
                self.pickup_cells.swap_remove(pos);
            }
            self.pickups_eaten += 1;
            self.score += 1;
        }

        if let Some(old_head) = self.body.head() {
            let tag = if self.body.len() == 1 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            self.occ.retag_snake(old_head, tag);
        }
        self.body.push_head(next_idx);
        self.occ.mark_snake(next_idx, CellKind::Head);
        self.body_xor_hash ^= mix64(next_idx as u64 + 1);

        if self.pending_growth > 0 {
            self.pending_growth -= 1;
        } else if self.config.tail_rule == TailVacateRule::StrictOccupied {
            if let Some(old_tail) = self.body.pop_tail() {
                self.occ.clear_snake(old_tail);
                self.body_xor_hash ^= mix64(old_tail as u64 + 1);
                vacated_tail = Some(GridPos::from_index(old_tail, self.config.width).to_world());
                if let Some(new_tail) = self.body.tail() {
                    if self.body.len() > 1 {
                        self.occ.retag_snake(new_tail, CellKind::Tail);
                    }
                }
            }
        }

        let mut spawned_food = None;
        if ate_food {
            if let Some(nf) = self.spawn_next_food(cycle_rank) {
                spawned_food = Some(GridPos::from_index(nf, self.config.width).to_world());
            }
        } else if ate_pickup && self.config.mode == GameMode::EndlessNoGrowth {
            if let Some(np) = self.occ.free_pool.sample_uniform(&mut self.rng) {
                self.occ.place_item(np, CellKind::Pickup);
                self.pickup_cells.push(np);
            }
        }

        self.tick += 1;
        self.raw_ticks += 1;

        StepOutcome {
            tick: self.tick,
            dir,
            prev_head,
            next_head,
            ate_food,
            ate_pickup,
            vacated_tail,
            spawned_food,
            terminal: self.terminal,
            batch_steps: 1,
            fast_digest: self.fast_digest(),
        }
    }

    /// Resets the board for EndlessRerun mode while preserving cumulative resets count.
    pub fn reset_for_rerun(&mut self, next_seed: u64) -> Result<(), SpecError> {
        let prev_resets = self.resets + 1;
        let mut cfg = self.config.clone();
        cfg.seed = next_seed;
        let mut fresh = Self::new_with_options(cfg, self.occ.track_heatmap)?;
        fresh.resets = prev_resets;
        *self = fresh;
        Ok(())
    }

    pub fn memory_accounting(&self) -> MemoryAccounting {
        let mut acc = self.occ.memory_accounting();
        acc.body_ring_bytes = self.body.byte_size();
        acc
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let w = self.config.width;
        let body_tail_to_head = self
            .body
            .to_vec_tail_to_head()
            .into_iter()
            .map(|c| GridPos::from_index(c, w).to_world())
            .collect();
        let mut obstacles = Vec::new();
        for idx in 0..self.occ.total_cells() {
            if self.occ.is_obstacle(idx) {
                obstacles.push(GridPos::from_index(idx, w).to_world());
            }
        }
        SimSnapshot {
            config: self.config.clone(),
            tick: self.tick,
            raw_ticks: self.raw_ticks,
            batched_ticks: self.batched_ticks,
            current_dir: self.current_dir,
            pending_growth: self.pending_growth,
            score: self.score,
            foods_eaten: self.foods_eaten,
            pickups_eaten: self.pickups_eaten,
            turns: self.turns,
            resets: self.resets,
            terminal: self.terminal,
            rng_words: self.rng.state_words(),
            food: self.food_cell.map(|c| GridPos::from_index(c, w).to_world()),
            body_tail_to_head,
            obstacles,
            pickups: self
                .pickup_cells
                .iter()
                .map(|&c| GridPos::from_index(c, w).to_world())
                .collect(),
            hazards: self
                .hazard_cells
                .iter()
                .map(|&c| GridPos::from_index(c, w).to_world())
                .collect(),
        }
    }
}

/// Unbounded sparse coordinate simulation for the optional InfiniteArena mode.
#[derive(Debug, Clone)]
pub struct SparseSim {
    pub config: SimConfig,
    pub map: SparseChunkMap,
    pub body: SparseBodyRing,
    pub occupied_set: BTreeSet<WorldPos>,
    pub rng: DeterministicRng,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub food: Option<WorldPos>,
    pub pickups: BTreeSet<WorldPos>,
    pub hazards: BTreeSet<WorldPos>,
    pub tick: u64,
    pub score: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub turns: u64,
    pub terminal: Option<TerminalReason>,
}

impl SparseSim {
    pub fn new(config: SimConfig) -> Result<Self, SpecError> {
        config.validate()?;
        if config.topology != TopologyKind::InfiniteChunked {
            return Err(SpecError::ModeTopologyMismatch {
                mode: config.mode,
                topology: config.topology,
            });
        }
        let mut map = SparseChunkMap::new(config.chunk_lru_cap);
        let mut body = SparseBodyRing::with_capacity(config.initial_length as usize + 64);
        let mut occupied_set = BTreeSet::new();
        let rng = DeterministicRng::new(config.rng_kind, config.seed);

        let len = config.initial_length as i64;
        for i in 0..len {
            let p = WorldPos::new(i, 0);
            let kind = if i + 1 == len {
                CellKind::Head
            } else if i == 0 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            body.push_head(p);
            occupied_set.insert(p);
            map.set(p, kind, 0);
        }

        let mut sim = Self {
            config,
            map,
            body,
            occupied_set,
            rng,
            current_dir: Dir::Right,
            pending_growth: 0,
            food: None,
            pickups: BTreeSet::new(),
            hazards: BTreeSet::new(),
            tick: 0,
            score: 0,
            foods_eaten: 0,
            pickups_eaten: 0,
            turns: 0,
            terminal: None,
        };
        sim.spawn_food_near_head();
        Ok(sim)
    }

    fn is_procedural_obstacle(&self, pos: WorldPos) -> bool {
        if self.config.obstacle_preset == ObstaclePreset::None || pos.y == 0 && pos.x.abs() <= 16 {
            return false;
        }
        let h = mix64((pos.x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (pos.y as u64) ^ self.config.seed);
        let density = (self.config.obstacle_density_bps as u64).max(150);
        (h % 10_000) < density
    }

    fn spawn_food_near_head(&mut self) {
        let head = self.body.head().unwrap_or(WorldPos::new(0, 0));
        for _ in 0..1024 {
            let dx = (self.rng.uniform_u32(49) as i64) - 24;
            let dy = (self.rng.uniform_u32(49) as i64) - 24;
            let cand = WorldPos::new(head.x + dx, head.y + dy);
            if !self.occupied_set.contains(&cand)
                && !self.is_procedural_obstacle(cand)
                && !self.hazards.contains(&cand)
            {
                self.food = Some(cand);
                self.map.set(cand, CellKind::Food, self.tick);
                return;
            }
        }
    }

    pub fn step(&mut self, requested_dir: Dir) -> StepOutcome {
        let prev_head = self.body.head().unwrap_or(WorldPos::new(0, 0));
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

        let next_head = prev_head.step_unbounded(dir);
        if self.is_procedural_obstacle(next_head) {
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
        if self.hazards.contains(&next_head) {
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionHazard);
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

        let ate_food = self.food == Some(next_head);
        let ate_pickup = self.pickups.remove(&next_head);
        let growth = if ate_food { self.config.growth_per_food } else { 0 };
        let will_grow = self.pending_growth > 0 || growth > 0;
        let mut vacated_tail = None;

        if !will_grow && self.config.tail_rule == TailVacateRule::VacateBeforeCollision {
            if let Some(t) = self.body.pop_tail() {
                self.occupied_set.remove(&t);
                self.map.set(t, CellKind::Empty, self.tick);
                vacated_tail = Some(t);
            }
        }

        if self.occupied_set.contains(&next_head) {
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
            self.food = None;
            self.foods_eaten += 1;
            self.score += 1;
            self.pending_growth = self.pending_growth.saturating_add(growth);
        } else if ate_pickup {
            self.pickups_eaten += 1;
            self.score += 1;
        }

        if let Some(old_head) = self.body.head() {
            self.map.set(old_head, CellKind::Body, self.tick);
        }
        self.body.push_head(next_head);
        self.occupied_set.insert(next_head);
        self.map.set(next_head, CellKind::Head, self.tick);

        if self.pending_growth > 0 {
            self.pending_growth -= 1;
        } else if self.config.tail_rule == TailVacateRule::StrictOccupied {
            if let Some(t) = self.body.pop_tail() {
                self.occupied_set.remove(&t);
                self.map.set(t, CellKind::Empty, self.tick);
                vacated_tail = Some(t);
            }
        }

        if ate_food {
            self.spawn_food_near_head();
        }
        self.tick += 1;
        StepOutcome {
            tick: self.tick,
            dir,
            prev_head,
            next_head,
            ate_food,
            ate_pickup,
            vacated_tail,
            spawned_food: if ate_food { self.food } else { None },
            terminal: self.terminal,
            batch_steps: 1,
            fast_digest: self.tick ^ (next_head.x as u64).wrapping_mul(31),
        }
    }

    pub fn memory_accounting(&self) -> MemoryAccounting {
        MemoryAccounting {
            occupancy_bytes: self.occupied_set.len() * 32,
            body_ring_bytes: self.body.byte_size(),
            free_pool_bytes: 0,
            heatmap_bytes: 0,
            cycle_aux_bytes: 0,
            sparse_chunk_bytes: self.map.byte_size(),
        }
    }
}
