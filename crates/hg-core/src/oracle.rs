use crate::coords::{Dir, GridPos, WorldPos};
use crate::engine::{DenseSim, SimSnapshot, StepOutcome};
use crate::spec::{GameMode, ReversalPolicy, SimConfig, SpecError, TailVacateRule, TerminalReason};
use std::collections::{BTreeSet, VecDeque};

/// Independent scalar reference simulation built from naive `VecDeque<WorldPos>`
/// and `BTreeSet<WorldPos>`. Shares zero data structures with `DenseSim`.
#[derive(Debug, Clone)]
pub struct OracleSim {
    pub config: SimConfig,
    pub body: VecDeque<WorldPos>,
    pub snake_set: BTreeSet<WorldPos>,
    pub obstacles: BTreeSet<WorldPos>,
    pub pickups: BTreeSet<WorldPos>,
    pub hazards: BTreeSet<WorldPos>,
    pub food: Option<WorldPos>,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub tick: u64,
    pub score: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub terminal: Option<TerminalReason>,
}

impl OracleSim {
    pub fn from_snapshot(snap: &SimSnapshot) -> Result<Self, SpecError> {
        snap.config.validate()?;
        let mut body = VecDeque::with_capacity(snap.body_tail_to_head.len());
        let mut snake_set = BTreeSet::new();
        for &p in &snap.body_tail_to_head {
            body.push_back(p);
            snake_set.insert(p);
        }
        let obstacles: BTreeSet<WorldPos> = snap.obstacles.iter().copied().collect();
        let pickups: BTreeSet<WorldPos> = snap.pickups.iter().copied().collect();
        let hazards: BTreeSet<WorldPos> = snap.hazards.iter().copied().collect();
        Ok(Self {
            config: snap.config.clone(),
            body,
            snake_set,
            obstacles,
            pickups,
            hazards,
            food: snap.food,
            current_dir: snap.current_dir,
            pending_growth: snap.pending_growth,
            tick: snap.tick,
            score: snap.score,
            foods_eaten: snap.foods_eaten,
            pickups_eaten: snap.pickups_eaten,
            terminal: snap.terminal,
        })
    }

    pub fn playable_cells(&self) -> u64 {
        (self.config.width as u64) * (self.config.height as u64) - (self.obstacles.len() as u64)
    }

    pub fn step_with_observed_food(
        &mut self,
        requested_dir: Dir,
        observed_spawned_food: Option<WorldPos>,
    ) -> Result<StepOutcome, String> {
        self.step_with_observed_items(requested_dir, observed_spawned_food, None)
    }

    /// The scalar oracle independently evolves body and item sets. Only the
    /// random placement coordinate is observed from the optimized engine;
    /// its event, free-cell eligibility and resulting state are checked here.
    pub fn step_with_observed_items(
        &mut self,
        requested_dir: Dir,
        observed_spawned_food: Option<WorldPos>,
        observed_spawned_pickup: Option<WorldPos>,
    ) -> Result<StepOutcome, String> {
        let prev_head = *self.body.back().ok_or("empty oracle body")?;
        if let Some(term) = self.terminal {
            if observed_spawned_pickup.is_some() { return Err("pickup spawn after terminal".into()); }
            return Ok(StepOutcome {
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
                fast_digest: 0,
            });
        }
        if let Some(max_t) = self.config.max_ticks {
            if self.tick >= max_t {
                if observed_spawned_pickup.is_some() { return Err("pickup spawn after tick budget".into()); }
                self.terminal = Some(TerminalReason::TickBudgetReached);
                return Ok(StepOutcome {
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
                    fast_digest: 0,
                });
            }
        }

        let dir = if self.body.len() >= 2
            && self.config.reversal_policy == ReversalPolicy::RejectReverseWhenLenGt1
            && requested_dir == self.current_dir.opposite()
        {
            self.current_dir
        } else {
            requested_dir
        };
        self.current_dir = dir;

        let p = GridPos::new(prev_head.x as u32, prev_head.y as u32);
        let next_grid = p.step(
            dir,
            self.config.width,
            self.config.height,
            self.config.topology.wraps(),
        );
        let next_head = match next_grid {
            Some(g) => g.to_world(),
            None => {
                if observed_spawned_pickup.is_some() { return Err("pickup spawn on wall collision".into()); }
                self.tick += 1;
                self.terminal = Some(TerminalReason::CollisionWall);
                return Ok(StepOutcome {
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
                    fast_digest: 0,
                });
            }
        };

        if self.obstacles.contains(&next_head) {
            if observed_spawned_pickup.is_some() { return Err("pickup spawn on obstacle collision".into()); }
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionObstacle);
            return Ok(StepOutcome {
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
                fast_digest: 0,
            });
        }
        if self.hazards.contains(&next_head) {
            if observed_spawned_pickup.is_some() { return Err("pickup spawn on hazard collision".into()); }
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionHazard);
            return Ok(StepOutcome {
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
                fast_digest: 0,
            });
        }

        let ate_food = self.food == Some(next_head);
        let ate_pickup = self.pickups.contains(&next_head);
        let replaces_pickup = ate_pickup && !ate_food && self.config.mode == GameMode::EndlessNoGrowth;
        if observed_spawned_pickup.is_some() && !replaces_pickup {
            return Err("unexpected pickup spawn without a no-growth collection".into());
        }
        let growth = if ate_food && self.config.mode.grows_on_food() {
            self.config.growth_per_food
        } else {
            0
        };
        let will_grow = self.pending_growth > 0 || growth > 0;
        let mut vacated_tail = None;

        if !will_grow && self.config.tail_rule == TailVacateRule::VacateBeforeCollision {
            if let Some(t) = self.body.pop_front() {
                self.snake_set.remove(&t);
                vacated_tail = Some(t);
            }
        }

        if self.snake_set.contains(&next_head) {
            if observed_spawned_pickup.is_some() { return Err("pickup spawn on self collision".into()); }
            self.tick += 1;
            self.terminal = Some(TerminalReason::CollisionSelf);
            return Ok(StepOutcome {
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
                fast_digest: 0,
            });
        }

        if ate_food {
            self.food = None;
            self.foods_eaten += 1;
            self.score += 1;
            self.pending_growth = self.pending_growth.saturating_add(growth);
        } else if ate_pickup {
            self.pickups.remove(&next_head);
            self.pickups_eaten += 1;
            self.score += 1;
        }

        self.body.push_back(next_head);
        self.snake_set.insert(next_head);

        if self.pending_growth > 0 {
            self.pending_growth -= 1;
        } else if self.config.tail_rule == TailVacateRule::StrictOccupied {
            if let Some(t) = self.body.pop_front() {
                self.snake_set.remove(&t);
                vacated_tail = Some(t);
            }
        }

        if ate_food {
            let full = (self.snake_set.len() as u64) >= self.playable_cells();
            if full {
                if observed_spawned_food.is_some() {
                    return Err("engine spawned food on a full board".to_string());
                }
                self.food = None;
                self.terminal = Some(TerminalReason::VictoryFullBoard);
            } else {
                let nf = observed_spawned_food
                    .ok_or_else(|| "engine failed to spawn food on non-full board".to_string())?;
                if nf.x < 0
                    || nf.y < 0
                    || nf.x >= self.config.width as i64
                    || nf.y >= self.config.height as i64
                {
                    return Err(format!("spawned food {:?} out of bounds", nf));
                }
                if self.snake_set.contains(&nf)
                    || self.obstacles.contains(&nf)
                    || self.hazards.contains(&nf)
                    || self.pickups.contains(&nf)
                {
                    return Err(format!("spawned food {:?} on occupied cell", nf));
                }
                self.food = Some(nf);
            }
        }

        if replaces_pickup {
            let used = self.snake_set.len() as u64 + self.obstacles.len() as u64
                + self.hazards.len() as u64 + self.pickups.len() as u64
                + u64::from(self.food.is_some());
            let total = u64::from(self.config.width) * u64::from(self.config.height);
            match observed_spawned_pickup {
                Some(p) => {
                    if p.x < 0 || p.y < 0 || p.x >= i64::from(self.config.width)
                        || p.y >= i64::from(self.config.height) || used >= total
                        || self.snake_set.contains(&p) || self.obstacles.contains(&p)
                        || self.hazards.contains(&p) || self.pickups.contains(&p)
                        || self.food == Some(p)
                    {
                        return Err(format!("invalid replacement pickup position {p:?}"));
                    }
                    self.pickups.insert(p);
                }
                None if used < total => return Err("missing replacement pickup with free space".into()),
                None => {}
            }
        }

        self.tick += 1;
        Ok(StepOutcome {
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
            fast_digest: 0,
        })
    }

    pub fn verify_matches_dense(&self, dense: &DenseSim) -> Result<(), String> {
        if self.tick != dense.tick {
            return Err(format!("tick mismatch: oracle={} dense={}", self.tick, dense.tick));
        }
        if self.terminal != dense.terminal {
            return Err(format!(
                "terminal mismatch: oracle={:?} dense={:?}",
                self.terminal, dense.terminal
            ));
        }
        if self.score != dense.score {
            return Err(format!(
                "score mismatch: oracle={} dense={}",
                self.score, dense.score
            ));
        }
        if self.foods_eaten != dense.foods_eaten {
            return Err(format!(
                "foods_eaten mismatch: oracle={} dense={}",
                self.foods_eaten, dense.foods_eaten
            ));
        }
        if self.pickups_eaten != dense.pickups_eaten {
            return Err(format!("pickup count mismatch: oracle={} dense={}", self.pickups_eaten, dense.pickups_eaten));
        }
        let mut dense_pickups = BTreeSet::new();
        for &cell in &dense.pickup_cells {
            if u64::from(cell) >= u64::from(dense.config.width) * u64::from(dense.config.height)
                || dense.occ.kind(cell) != crate::occupancy::CellKind::Pickup
                || !dense_pickups.insert(GridPos::from_index(cell, dense.config.width).to_world())
            {
                return Err("dense pickup index is inconsistent".into());
            }
        }
        if dense_pickups != self.pickups {
            return Err("pickup set mismatch".into());
        }
        if self.pending_growth != dense.pending_growth {
            return Err(format!(
                "pending_growth mismatch: oracle={} dense={}",
                self.pending_growth, dense.pending_growth
            ));
        }
        if self.current_dir != dense.current_dir {
            return Err(format!(
                "dir mismatch: oracle={:?} dense={:?}",
                self.current_dir, dense.current_dir
            ));
        }
        let w = dense.config.width;
        let dense_food = dense
            .food_cell
            .map(|c| GridPos::from_index(c, w).to_world());
        if self.food != dense_food {
            return Err(format!(
                "food mismatch: oracle={:?} dense={:?}",
                self.food, dense_food
            ));
        }
        let dense_body: Vec<WorldPos> = dense
            .body
            .to_vec_tail_to_head()
            .into_iter()
            .map(|c| GridPos::from_index(c, w).to_world())
            .collect();
        let oracle_body: Vec<WorldPos> = self.body.iter().copied().collect();
        if oracle_body != dense_body {
            return Err(format!(
                "body sequence mismatch at tick {}: len oracle={} dense={}",
                self.tick,
                oracle_body.len(),
                dense_body.len()
            ));
        }
        if dense.occ.occupied.ones() as usize != self.snake_set.len() {
            return Err(format!(
                "occupied bitcount mismatch: dense={} oracle={}",
                dense.occ.occupied.ones(),
                self.snake_set.len()
            ));
        }
        dense.occ.free_pool.verify_bijection()?;
        Ok(())
    }
}

pub struct DifferentialAuditor {
    pub oracle: OracleSim,
    pub steps_audited: u64,
}

impl DifferentialAuditor {
    pub fn from_dense(dense: &DenseSim) -> Result<Self, SpecError> {
        let snap = dense.snapshot();
        let oracle = OracleSim::from_snapshot(&snap)?;
        Ok(Self {
            oracle,
            steps_audited: 0,
        })
    }

    pub fn audit_step(
        &mut self,
        dense: &mut DenseSim,
        requested_dir: Dir,
    ) -> Result<StepOutcome, String> {
        let out_dense = dense.step(requested_dir);
        // Extract only the observed replacement coordinate, never overwrite
        // the scalar state from dense state. Extra additions fail immediately.
        let mut observed_pickup = None;
        for &cell in &dense.pickup_cells {
            let pos = GridPos::from_index(cell, dense.config.width).to_world();
            if !self.oracle.pickups.contains(&pos) {
                if observed_pickup.replace(pos).is_some() {
                    return Err("multiple replacement pickups in one step".into());
                }
            }
        }
        let out_oracle = self.oracle.step_with_observed_items(
            requested_dir, out_dense.spawned_food, observed_pickup)?;

        if out_dense.dir != out_oracle.dir
            || out_dense.next_head != out_oracle.next_head
            || out_dense.ate_food != out_oracle.ate_food
            || out_dense.ate_pickup != out_oracle.ate_pickup
            || out_dense.tick != out_oracle.tick
            || out_dense.prev_head != out_oracle.prev_head
            || out_dense.vacated_tail != out_oracle.vacated_tail
            || out_dense.spawned_food != out_oracle.spawned_food
            || out_dense.batch_steps != out_oracle.batch_steps
            || out_dense.terminal != out_oracle.terminal
        {
            return Err(format!(
                "step outcome mismatch at tick {}: dense={:?} oracle={:?}",
                dense.tick, out_dense, out_oracle
            ));
        }
        self.oracle.verify_matches_dense(dense)?;
        self.steps_audited += 1;
        Ok(out_dense)
    }
}
