
//! Independently audited native gameplay windows. Food is placed outside the
//! window so this isolates the cost of raw occupancy movement, not spawning.

use hg_core::{CellKind, DenseSim, Dir, GridPos, SimConfig, SpawnRule};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use std::path::Path;
use std::time::Instant;

#[derive(Debug)]
struct Window {
    occupied_eighths: u32,
    rule: SpawnRule,
    ticks: u64,
    elapsed_ns: u128,
    memory_bytes: usize,
}

fn horizontal(w: u32, h: u32) -> Vec<u32> {
    let mut cycle = Vec::with_capacity((w * h) as usize);
    cycle.push(0);
    for y in 0..h {
        if y % 2 == 0 {
            cycle.extend((1..w).map(|x| y * w + x));
        } else {
            cycle.extend((1..w).rev().map(|x| y * w + x));
        }
    }
    cycle.extend((1..h).rev().map(|y| y * w));
    cycle
}

fn literal_cycle(w: u32, h: u32) -> Vec<u32> {
    if h % 2 == 0 { horizontal(w, h) }
    else { horizontal(h, w).into_iter().map(|c| (c % h) * w + c / h).collect() }
}

fn direction(a: u32, b: u32, width: u32) -> Result<Dir, String> {
    if a / width == b / width && b == a + 1 { Ok(Dir::Right) }
    else if a / width == b / width && a == b + 1 { Ok(Dir::Left) }
    else if b == a + width { Ok(Dir::Down) }
    else if a == b + width { Ok(Dir::Up) }
    else { Err("literal game cycle has nonadjacent cells".into()) }
}

fn verify(width: u32, height: u32, requested: u64, seed: u64) -> Result<Vec<Window>, String> {
    if !(4..=1000).contains(&width) || !(4..=1000).contains(&height)
        || (width % 2 == 1 && height % 2 == 1) || !(1..=100_000).contains(&requested)
    {
        return Err("canonical-window-check requires dimensions 4..1000, one even, and 1..100000 ticks".into());
    }
    let cycle = literal_cycle(width, height);
    let n = cycle.len();
    let mut rows = Vec::new();
    for occupied_eighths in [1, 4, 7] {
        let len = (n * occupied_eighths as usize / 8).max(2);
        let ticks = requested.min((n - len - 1) as u64);
        if ticks == 0 { return Err("no available non-growth raw ticks".into()); }
        let food = cycle[n - 1];
        let initial_dir = direction(cycle[len - 2], cycle[len - 1], width)?;
        for rule in [SpawnRule::UniformFreeCell, SpawnRule::CanonicalCombV1] {
            let mut config = SimConfig::standard_board(width, height, seed);
            config.initial_length = len as u32;
            config.spawn_rule = rule;
            let mut sim = DenseSim::with_initial_body_empty(config, &cycle[..len], initial_dir, false)
                .map_err(|e| e.to_string())?;
            sim.occ.place_item(food, CellKind::Food);
            sim.food_cell = Some(food);
            let original_rng = sim.rng.clone();
            let memory_bytes = sim.memory_accounting().total_bytes();
            let started = Instant::now();
            for i in 0..ticks as usize {
                let head = cycle[len + i];
                let tail = cycle[i];
                let previous_head = cycle[len + i - 1];
                let requested_dir = direction(previous_head, head, width)?;
                let out = sim.step(requested_dir);
                let expected_world = GridPos::from_index(head, width).to_world();
                let tail_world = GridPos::from_index(tail, width).to_world();
                if out.tick != i as u64 + 1 || out.next_head != expected_world
                    || out.vacated_tail != Some(tail_world) || out.dir != requested_dir
                    || out.ate_food || out.ate_pickup || out.spawned_food.is_some()
                    || out.terminal.is_some() || out.batch_steps != 1
                    || sim.body.head() != Some(head) || sim.body.tail() != Some(cycle[i + 1])
                    || sim.body.len() != len || sim.raw_ticks != i as u64 + 1
                    || sim.occ.kind(tail) != CellKind::Empty || sim.occ.kind(head) != CellKind::Head
                    || sim.occ.free_pool.free_count() as usize != n - len - 1
                    || sim.food_cell != Some(food)
                {
                    return Err(format!("independent raw window mismatch at tick {}", i + 1));
                }
            }
            let elapsed_ns = started.elapsed().as_nanos();
            let first = ticks as usize;
            let end = first + len;
            if sim.body.to_vec_tail_to_head() != cycle[first..end] || sim.rng != original_rng
                || sim.raw_ticks != ticks || sim.batched_ticks != 0 || sim.foods_eaten != 0
            {
                return Err("raw window final body or count mismatch".into());
            }
            for (rank, &cell) in cycle.iter().enumerate() {
                let occupied = rank >= first && rank < end;
                let kind = if rank == first { CellKind::Tail }
                    else if rank + 1 == end { CellKind::Head }
                    else if occupied { CellKind::Body }
                    else if cell == food { CellKind::Food }
                    else { CellKind::Empty };
                if sim.occ.is_snake(cell) != occupied || sim.occ.kind(cell) != kind
                    || sim.occ.free_pool.is_free(cell) != (kind == CellKind::Empty)
                {
                    return Err(format!("raw window final occupancy mismatch at rank {rank}"));
                }
            }
            sim.occ.free_pool.verify_bijection()?;
            rows.push(Window { occupied_eighths, rule, ticks, elapsed_ns, memory_bytes });
        }
    }
    Ok(rows)
}

pub fn run(width: u32, height: u32, ticks: u64, seed: u64, out: &Path) -> Result<(), String> {
    let rows = verify(width, height, ticks, seed)?;
    let results = rows.into_iter().map(|r| json_obj(vec![
        ("occupied_eighths", JsonValue::Number(r.occupied_eighths as f64)),
        ("spawn_rule", JsonValue::String(r.rule.as_str().into())),
        ("audited_raw_ticks", JsonValue::Number(r.ticks as f64)),
        ("elapsed_ns_decimal", JsonValue::String(r.elapsed_ns.to_string())),
        ("engine_memory_bytes", JsonValue::Number(r.memory_bytes as f64)),
    ])).collect();
    let report = json_obj(vec![
        ("format", JsonValue::String("canonical_raw_window_v1".into())),
        ("scope", JsonValue::String("native non-growth movement windows; food fixed outside window; timing includes per-step checker".into())),
        ("width", JsonValue::Number(width as f64)),
        ("height", JsonValue::Number(height as f64)),
        ("requested_ticks_per_profile", JsonValue::Number(ticks as f64)),
        ("seed_decimal", JsonValue::String(seed.to_string())),
        ("profiles", JsonValue::Array(results)),
    ]);
    write_atomic_bytes(out, report.to_pretty_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn actual_million_cell_raw_windows_match_independent_literal_motion() {
        let rows = verify(1000, 1000, 50_000, 71).unwrap();
        assert_eq!(rows.len(), 6);
        for r in rows {
            assert_eq!(r.ticks, 50_000);
            writeln!(std::io::stdout(),
                "canonical-window-check width=1000 height=1000 occupied_eighths={} rule={} audited_raw_ticks={} elapsed_ns={} engine_memory_bytes={}",
                r.occupied_eighths, r.rule.as_str(), r.ticks, r.elapsed_ns, r.memory_bytes).unwrap();
        }
        let capped = verify(6, 4, 100, 71).unwrap();
        assert!(capped.iter().all(|r| r.ticks < 100));
        assert!(verify(5, 5, 1, 71).is_err());
    }
}
