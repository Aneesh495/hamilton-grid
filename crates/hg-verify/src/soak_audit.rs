//! Independent Gate 3 observer-clock, heartbeat continuity, zero-death/reset,
//! and binary checkpoint auditor for `soak_report.json` outputs.

use hg_replay::{json_obj, CheckpointData, JsonValue};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SoakAuditResult {
    pub passed: bool,
    pub full_24h_satisfied: bool,
    pub observed_monotonic_secs: f64,
    pub heartbeat_count: usize,
    pub deaths_total: u64,
    pub resets_total: u64,
    pub checkpoints_valid: bool,
    pub reason: String,
}

impl SoakAuditResult {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("passed", JsonValue::Bool(self.passed)),
            ("full_24h_satisfied", JsonValue::Bool(self.full_24h_satisfied)),
            (
                "observed_monotonic_secs",
                JsonValue::Number(self.observed_monotonic_secs),
            ),
            ("heartbeat_count", JsonValue::Number(self.heartbeat_count as f64)),
            ("deaths_total", JsonValue::Number(self.deaths_total as f64)),
            ("resets_total", JsonValue::Number(self.resets_total as f64)),
            ("checkpoints_valid", JsonValue::Bool(self.checkpoints_valid)),
            ("reason", JsonValue::String(self.reason.clone())),
        ])
    }
}

// JSON counters are represented by IEEE doubles in the current report format;
// refuse integers beyond the exact representable counter range.
fn counter(v: &JsonValue, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64()).filter(|n| *n <= 9_007_199_254_740_991)
}
fn number(v: &JsonValue, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64()).filter(|x| x.is_finite())
}

fn check_variant(dir: &Path, variant: &JsonValue, collection: bool) -> Result<(), String> {
    use hg_core::{are_adjacent, GameMode, GridPos, TopologyKind};
    let (file, mode, length) = if collection {
        ("collection_latest.hgckpt", GameMode::EndlessNoGrowth, 24usize)
    } else {
        ("token_avoid_latest.hgckpt", GameMode::TotalTokenAvoid, 16usize)
    };
    let cp = CheckpointData::decode_bytes(&fs::read(dir.join(file)).map_err(|e|e.to_string())?)?;
    let ticks = counter(variant,"ticks").ok_or("missing exact variant ticks")?;
    if variant.get("board").and_then(|v|v.as_str()) != Some("64x64")
        || counter(variant,"fixed_length") != Some(length as u64)
        || counter(variant,"deaths") != Some(0) || counter(variant,"resets") != Some(0)
        || ticks == 0 || cp.tick != ticks || cp.raw_ticks != ticks || cp.batched_ticks != 0
        || cp.config.width != 64 || cp.config.height != 64 || cp.config.mode != mode
        || cp.config.topology != TopologyKind::BoundedWall || cp.config.growth_per_food != 0
        || cp.config.initial_length as usize != length || cp.body_tail_to_head.len() != length
        || cp.pending_growth != 0 || cp.resets != 0 || cp.terminal.is_some()
    {
        return Err(format!("{file}: reported ticks, mode, length or terminal state disagree"));
    }
    if collection {
        if counter(variant,"oracle_steps") != Some(ticks)
            || counter(variant,"foods_eaten") != Some(cp.foods_eaten)
            || counter(variant,"pickups_eaten") != Some(cp.pickups_eaten) {
            return Err("collection checkpoint counters disagree".into());
        }
    } else {
        if counter(variant,"oracle_steps") != Some(ticks)
            || counter(variant,"hazard_tokens") != Some(cp.hazards.len() as u64)
            || counter(variant,"safe_perimeter_cells") != Some(252)
            || cp.hazards.is_empty() || cp.food.is_some() || cp.foods_eaten != 0
            || !cp.pickups.is_empty() || cp.pickups_eaten != 0 || cp.score != 0
        {
            return Err("avoidance checkpoint hazard, route or event evidence disagrees".into());
        }
        // Reconstruct the clockwise perimeter directly from known board
        // coordinates, not from the producer's route certificate.
        let mut perimeter = Vec::new();
        for x in 0..64 { perimeter.push(hg_core::WorldPos::new(x,0)); }
        for y in 1..64 { perimeter.push(hg_core::WorldPos::new(63,y)); }
        for x in (0..63).rev() { perimeter.push(hg_core::WorldPos::new(x,63)); }
        for y in (1..63).rev() { perimeter.push(hg_core::WorldPos::new(0,y)); }
        if cp.hazards.iter().chain(cp.obstacles.iter()).any(|p|perimeter.contains(p)) {
            return Err("avoidance perimeter intersects a blocked cell".into());
        }
        let tail = cp.body_tail_to_head.first().and_then(|p|perimeter.iter().position(|q|q==p))
            .ok_or("avoidance checkpoint tail not on perimeter")?;
        if cp.body_tail_to_head.iter().enumerate().any(|(i,p)| *p != perimeter[(tail+i)%perimeter.len()]) {
            return Err("avoidance body is not on contiguous clockwise perimeter".into());
        }
    }
    // Validate spatial coordinates before operating on dense arrays.
    let valid = |p: &hg_core::WorldPos| p.x >= 0 && p.x < 64 && p.y >= 0 && p.y < 64;
    let mut seen = std::collections::HashSet::new();
    for p in cp.body_tail_to_head.iter().chain(cp.obstacles.iter())
        .chain(cp.pickups.iter()).chain(cp.hazards.iter()).chain(cp.food.iter()) {
        if !valid(p) || !seen.insert((p.x,p.y)) { return Err("invalid or overlapping checkpoint cells".into()); }
    }
    let index = |p: &hg_core::WorldPos| GridPos::new(p.x as u32,p.y as u32).to_index(64);
    if cp.body_tail_to_head.windows(2).any(|pair| !are_adjacent(index(&pair[0]),index(&pair[1]),64,64,false)) {
        return Err("checkpoint body adjacency check failed".into());
    }
    let restored = cp.restore_dense(false)?;
    if restored.fast_digest() != cp.digest_u64 || restored.body.len() != length {
        return Err("restored checkpoint digest or length disagrees".into());
    }
    restored.occ.free_pool.verify_bijection()?;
    Ok(())
}

pub fn audit_soak_directory(soak_dir: &Path) -> SoakAuditResult {
    let mut result = SoakAuditResult {
        passed: false, full_24h_satisfied: false, observed_monotonic_secs: 0.0,
        heartbeat_count: 0, deaths_total: 0, resets_total: 0,
        checkpoints_valid: false, reason: String::new(),
    };
    let check = (|| -> Result<(), String> {
        let raw = fs::read_to_string(soak_dir.join("soak_report.json")).map_err(|e|e.to_string())?;
        let val = JsonValue::parse(&raw).map_err(|e|e.to_string())?;
        let requested = counter(&val,"requested_duration_secs").ok_or("missing requested duration")?;
        let elapsed = number(&val,"observed_monotonic_secs").ok_or("missing monotonic duration")?;
        result.observed_monotonic_secs = elapsed;
        let start = number(&val,"observer_start_utc_secs").ok_or("missing start observer clock")?;
        let end = number(&val,"observer_end_utc_secs").ok_or("missing end observer clock")?;
        let wall_elapsed = end-start;
        if requested == 0 || elapsed < requested as f64 || wall_elapsed <= 0.0
            || (wall_elapsed-elapsed).abs() > 2.0 {
            return Err("incomplete duration or observer clock disagreement".into());
        }
        let collection = val.get("collection_variant").ok_or("missing collection evidence")?;
        let avoidance = val.get("token_avoid_variant").ok_or("missing avoidance evidence")?;
        result.deaths_total = counter(collection,"deaths").ok_or("missing collection deaths")?
            .checked_add(counter(avoidance,"deaths").ok_or("missing avoidance deaths")?)
            .ok_or("death counter overflow")?;
        result.resets_total = counter(collection,"resets").ok_or("missing collection resets")?
            .checked_add(counter(avoidance,"resets").ok_or("missing avoidance resets")?)
            .ok_or("reset counter overflow")?;
        if result.deaths_total != 0 || result.resets_total != 0
            || val.get("pilot_zero_death_passed").and_then(|v|v.as_bool()) != Some(true) {
            return Err("soak not uninterrupted and zero-death".into());
        }
        check_variant(soak_dir,collection,true)?;
        check_variant(soak_dir,avoidance,false)?;
        result.checkpoints_valid = true;
        let col_ticks = counter(collection,"ticks").ok_or("missing collection ticks")?;
        let av_ticks = counter(avoidance,"ticks").ok_or("missing avoidance ticks")?;
        let col_foods = counter(collection,"foods_eaten").ok_or("missing collection foods")?;
        let col_pickups = counter(collection,"pickups_eaten").ok_or("missing collection pickups")?;
        let heartbeats = val.get("heartbeats").and_then(|v|v.as_arr()).ok_or("missing heartbeat array")?;
        result.heartbeat_count = heartbeats.len();
        let (mut prev_m,mut prev_u) = (0.0,start);
        let (mut prev_col,mut prev_av,mut prev_food,mut prev_pickup) = (0,0,0,0);
        let mut max_gap: f64 = 0.0;
        for hb in heartbeats {
            let m = number(hb,"monotonic_elapsed_secs").ok_or("missing heartbeat monotonic clock")?;
            let u = number(hb,"observer_utc_secs").ok_or("missing heartbeat UTC clock")?;
            let c = counter(hb,"collection_ticks").ok_or("missing heartbeat collection progress")?;
            let a = counter(hb,"avoid_ticks").ok_or("missing heartbeat avoidance progress")?;
            let food = counter(hb,"collection_foods").ok_or("missing heartbeat food counter")?;
            let pickups = counter(hb,"collection_pickups").ok_or("missing heartbeat pickup counter")?;
            if counter(hb,"collection_oracle_steps") != Some(c)
                || counter(hb,"avoid_oracle_steps") != Some(a)
                || m <= prev_m || u <= prev_u || m > elapsed || u > end || (u-start-m).abs() > 2.0
                || c <= prev_col || a <= prev_av || c > col_ticks || a > av_ticks
                || food < prev_food || pickups < prev_pickup || food > col_foods || pickups > col_pickups
                || counter(hb,"collection_deaths") != Some(0) || counter(hb,"avoid_deaths") != Some(0) {
                return Err("heartbeat clock, progress or event counters inconsistent with final state".into());
            }
            max_gap = max_gap.max(m-prev_m);
            (prev_m,prev_u,prev_col,prev_av,prev_food,prev_pickup) = (m,u,c,a,food,pickups);
        }
        max_gap = max_gap.max(elapsed-prev_m);
        // Full-duration reports require continuing observation, not merely two
        // endpoint clocks. The producer emits 60s heartbeats for long soaks.
        let full = requested >= 86_400 && elapsed >= requested as f64
            && heartbeats.len() >= (requested / 60).saturating_sub(1) as usize
            && max_gap <= 65.0 && (col_foods > 0 || col_pickups > 0);
        if val.get("full_24h_gate_satisfied").and_then(|v|v.as_bool()) != Some(full) {
            return Err("full soak flag disagrees with independently reconciled duration and heartbeats".into());
        }
        result.full_24h_satisfied = full;
        result.passed = true;
        Ok(())
    })();
    result.reason = match check {
        Err(reason) => reason,
        Ok(()) if result.full_24h_satisfied => "24-hour report internally reconciled against clocks, heartbeat progress and restored game endpoints".into(),
        Ok(()) => format!("pilot soak reconciled ({:.1}s, zero deaths/resets); 24h wall-clock gate remains open",result.observed_monotonic_secs),
    };
    result
}
