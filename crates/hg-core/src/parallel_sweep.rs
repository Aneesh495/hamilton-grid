//! Multi-threaded deterministic parameter sweep and seed-campaign coordinator
//! using `std::thread::scope` for parallel headless evaluation across CPU cores.

use crate::coords::Dir;
use crate::engine::DenseSim;
use crate::spec::{SimConfig, TerminalReason};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct SweepTask {
    pub task_id: String,
    pub config: SimConfig,
    pub max_ticks: u64,
}

#[derive(Debug, Clone)]
pub struct SweepOutcome {
    pub task_id: String,
    pub seed: u64,
    pub ticks: u64,
    pub raw_ticks: u64,
    pub final_len: usize,
    pub foods_eaten: u64,
    pub score: u64,
    pub terminal: Option<TerminalReason>,
    pub fast_digest: u64,
    pub wall_ns: u64,
    pub error: Option<String>,
}

/// Executes a batch of independent `SweepTask` runs in parallel across up to
/// `max_workers` threads, using the caller-provided pure-function policy closure.
pub fn run_parallel_sweep<F>(
    tasks: &[SweepTask],
    max_workers: usize,
    policy_fn: F,
) -> Vec<SweepOutcome>
where
    F: Fn(&DenseSim) -> Dir + Sync,
{
    if tasks.is_empty() {
        return Vec::new();
    }
    let workers = max_workers.max(1).min(tasks.len());
    let chunk_size = (tasks.len() + workers - 1) / workers;
    let mut results: Vec<Vec<SweepOutcome>> = vec![Vec::new(); workers];

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for (w_idx, chunk) in tasks.chunks(chunk_size).enumerate() {
            let pf = &policy_fn;
            handles.push((
                w_idx,
                scope.spawn(move || {
                    let mut local = Vec::with_capacity(chunk.len());
                    for task in chunk {
                        local.push(execute_single_task(task, pf));
                    }
                    local
                }),
            ));
        }
        for (w_idx, h) in handles {
            if let Ok(vec) = h.join() {
                results[w_idx] = vec;
            }
        }
    });

    results.into_iter().flatten().collect()
}

fn execute_single_task<F>(task: &SweepTask, policy_fn: &F) -> SweepOutcome
where
    F: Fn(&DenseSim) -> Dir,
{
    let t0 = Instant::now();
    let mut sim = match DenseSim::new_with_options(task.config.clone(), false) {
        Ok(s) => s,
        Err(e) => {
            return SweepOutcome {
                task_id: task.task_id.clone(),
                seed: task.config.seed,
                ticks: 0,
                raw_ticks: 0,
                final_len: 0,
                foods_eaten: 0,
                score: 0,
                terminal: None,
                fast_digest: 0,
                wall_ns: t0.elapsed().as_nanos() as u64,
                error: Some(format!("{}", e)),
            };
        }
    };

    while sim.terminal.is_none() && sim.tick < task.max_ticks {
        let d = policy_fn(&sim);
        sim.step(d);
    }

    SweepOutcome {
        task_id: task.task_id.clone(),
        seed: task.config.seed,
        ticks: sim.tick,
        raw_ticks: sim.raw_ticks,
        final_len: sim.body.len(),
        foods_eaten: sim.foods_eaten,
        score: sim.score,
        terminal: sim.terminal,
        fast_digest: sim.fast_digest(),
        wall_ns: t0.elapsed().as_nanos() as u64,
        error: None,
    }
}

pub fn summarize_sweep(outcomes: &[SweepOutcome]) -> (usize, usize, u64, u64) {
    let mut victories = 0usize;
    let mut errors = 0usize;
    let mut total_ticks = 0u64;
    let mut total_wall_ns = 0u64;
    for o in outcomes {
        if o.terminal == Some(TerminalReason::VictoryFullBoard) {
            victories += 1;
        }
        if o.error.is_some() {
            errors += 1;
        }
        total_ticks += o.ticks;
        total_wall_ns += o.wall_ns;
    }
    (victories, errors, total_ticks, total_wall_ns)
}
