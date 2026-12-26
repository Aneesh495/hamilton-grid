//! Simulation telemetry accumulator, per-food path histogram, and resource-cap watchdog.

use crate::engine::StepOutcome;

#[derive(Debug, Clone)]
pub struct RunTelemetryTracker {
    pub ticks_since_last_food: u64,
    pub food_path_lengths: Vec<u64>,
    pub min_food_path: u64,
    pub max_food_path: u64,
    pub total_food_path: u64,
    /// Count of all completed food paths, independent of the retained sample cap.
    pub food_events: u64,
    pub decile_ticks: [u64; 10],
    pub max_ram_budget_bytes: usize,
    pub peak_ram_bytes: usize,
}

impl RunTelemetryTracker {
    pub fn new(max_ram_budget_bytes: usize) -> Self {
        Self {
            ticks_since_last_food: 0,
            food_path_lengths: Vec::new(),
            min_food_path: u64::MAX,
            max_food_path: 0,
            total_food_path: 0,
            food_events: 0,
            decile_ticks: [0; 10],
            max_ram_budget_bytes,
            peak_ram_bytes: 0,
        }
    }

    pub fn observe_step(
        &mut self,
        out: &StepOutcome,
        current_len: usize,
        total_cells: usize,
        current_ram_bytes: usize,
    ) -> Result<(), String> {
        if current_ram_bytes > self.peak_ram_bytes {
            self.peak_ram_bytes = current_ram_bytes;
        }
        if self.max_ram_budget_bytes > 0 && current_ram_bytes > self.max_ram_budget_bytes {
            return Err(format!(
                "engine RAM {} bytes exceeded cap {}",
                current_ram_bytes, self.max_ram_budget_bytes
            ));
        }

        let decile = if total_cells > 0 {
            ((current_len * 10) / total_cells).min(9)
        } else {
            0
        };
        self.decile_ticks[decile] += out.batch_steps.max(1);
        self.ticks_since_last_food += out.batch_steps.max(1);

        if out.ate_food {
            let p = self.ticks_since_last_food;
            if self.food_path_lengths.len() < 100_000 {
                self.food_path_lengths.push(p);
            }
            self.min_food_path = self.min_food_path.min(p);
            self.max_food_path = self.max_food_path.max(p);
            self.total_food_path += p;
            self.food_events += 1;
            self.ticks_since_last_food = 0;
        }
        Ok(())
    }

    pub fn mean_food_path(&self) -> f64 {
        if self.food_events == 0 {
            0.0
        } else {
            (self.total_food_path as f64) / (self.food_events as f64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::{Dir, WorldPos};

    #[test]
    fn mean_uses_all_food_events_after_retained_sample_cap() {
        let mut tracker = RunTelemetryTracker::new(0);
        let mut event = StepOutcome {
            tick: 0, dir: Dir::Right, prev_head: WorldPos::new(0, 0),
            next_head: WorldPos::new(1, 0), ate_food: true, ate_pickup: false,
            vacated_tail: None, spawned_food: None, terminal: None,
            batch_steps: 2, fast_digest: 0,
        };
        assert_eq!(tracker.mean_food_path(), 0.0);
        for _ in 0..100_000 {
            tracker.observe_step(&event, 1, 10, 0).unwrap();
        }
        assert_eq!(tracker.mean_food_path(), 2.0);
        event.batch_steps = 100_002;
        tracker.observe_step(&event, 1, 10, 0).unwrap();
        assert_eq!(tracker.food_path_lengths.len(), 100_000);
        assert_eq!(tracker.total_food_path, 300_002);
        assert_eq!(tracker.food_events, 100_001);
        assert_eq!(tracker.mean_food_path(), 300_002.0 / 100_001.0);
    }
}
