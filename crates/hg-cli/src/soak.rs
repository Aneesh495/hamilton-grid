//! Gate 3 execution: uninterrupted real-time no-growth safe mode with both
//! collection (`EndlessNoGrowth`) and zero-contact avoidance (`TotalTokenAvoid`)
//! variants on certified layouts, exact monotonic + UTC observer clocks, heartbeat
//! telemetry, atomic resume checkpoints, and zero-death/reset verification.

use hg_core::{DenseSim, DifferentialAuditor, GameMode, SimConfig, TerminalReason};
use hg_cycle::{
    build_certified_perimeter_avoid_sim, choose_certified_shortcut_dir,
    CyclePattern, CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, sha256_hex, write_atomic_bytes, CheckpointData, JsonValue};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn run_soak(
    duration_secs: u64,
    seed: u64,
    out_dir: &Path,
) -> Result<JsonValue, String> {
    if duration_secs==0 || duration_secs>120_000 {
        return Err("soak duration must be 1..120000 seconds".into());
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {}", out_dir.display(), e))?;
    // Never overwrite an interrupted observation or its completed evidence.
    // A fresh run needs a new output directory, not a resume or stitched clock.
    for name in ["soak_progress.json","soak_report.json","heartbeats",
                 "collection_latest.hgckpt","token_avoid_latest.hgckpt"] {
        if out_dir.join(name).exists() {
            return Err(format!("existing soak evidence {name}; choose a fresh output directory"));
        }
    }
    std::fs::create_dir(out_dir.join("heartbeats")).map_err(|e|e.to_string())?;

    // Variant A: Certified EndlessNoGrowth collection (fixed length 24 on 64x64)
    let cycle_col = CycleTable::build(64, 64, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let (ib_col, id_col) = cycle_col.aligned_initial_body(24);
    let mut cfg_col = SimConfig::no_growth_board(64, 64, seed, 0);
    cfg_col.mode = GameMode::EndlessNoGrowth;
    cfg_col.initial_length = 24;
    cfg_col.non_growth_pickup_count = 4;
    let mut sim_col = DenseSim::with_initial_body(cfg_col, &ib_col, id_col, true)
        .map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();
    let mut collection_audit = DifferentialAuditor::from_dense(&sim_col).map_err(|e|e.to_string())?;

    // Variant B: Certified TotalTokenAvoid zero-contact avoidance (fixed length 16 on 64x64 with 120 tokens)
    let (mut sim_avoid, mut route_avoid) = build_certified_perimeter_avoid_sim(64, 64, 16, 120, seed + 1)?;
    let mut avoidance_audit = DifferentialAuditor::from_dense(&sim_avoid).map_err(|e|e.to_string())?;

    // Start the observer clocks only after both variants are ready to step.
    let wall_start_utc = unix_epoch_secs_f64();
    let mono_start = Instant::now();
    let target_dur = Duration::from_secs(duration_secs);
    write_progress(out_dir,duration_secs,seed,wall_start_utc,0.0,wall_start_utc,0,0,0,None)?;
    let mut deaths_collection = 0u64;
    let mut deaths_avoid = 0u64;
    let mut resets_collection = 0u64;
    let mut resets_avoid = 0u64;

    let mut heartbeats = Vec::new();
    let heartbeat_interval = if duration_secs >= 3600 {
        Duration::from_secs(60)
    } else if duration_secs >= 60 {
        Duration::from_secs(10)
    } else {
        Duration::from_secs(2)
    };
    let mut next_heartbeat = mono_start + heartbeat_interval;

    // Real-time pacing: ~250 observer steps/sec on each variant -> smooth real-time cadence
    let step_period = Duration::from_millis(4);
    let mut next_step = mono_start;

    while mono_start.elapsed() < target_dur {
        let now = Instant::now();
        if now < next_step {
            let sleep_for = (next_step - now).min(Duration::from_millis(50));
            std::thread::sleep(sleep_for);
        }
        next_step += step_period;

        // Step Collection variant
        let d_col = choose_certified_shortcut_dir(&sim_col, &cycle_col, &sc_cfg).dir;
        let out_col = collection_audit.audit_step(&mut sim_col, d_col)?;
        if let Some(term) = out_col.terminal {
            if term.is_death() {
                deaths_collection += 1;
            }
            resets_collection += 1;
            let (ib, id) = cycle_col.aligned_initial_body(24);
            let mut cfg = sim_col.config.clone();
            cfg.seed = cfg.seed.wrapping_add(1);
            sim_col = DenseSim::with_initial_body(cfg, &ib, id, true)
                .map_err(|e| format!("{}", e))?;
            collection_audit = DifferentialAuditor::from_dense(&sim_col).map_err(|e|e.to_string())?;
        }

        // Step Zero-Contact Avoidance variant
        let d_av = route_avoid.next_dir(&sim_avoid)?;
        let out_av = avoidance_audit.audit_step(&mut sim_avoid,d_av)?;
        if let Some(term) = out_av.terminal {
            if term.is_death() || term == TerminalReason::CollisionHazard {
                deaths_avoid += 1;
            }
            resets_avoid += 1;
            let (s_fresh, new_route) = build_certified_perimeter_avoid_sim(
                64,
                64,
                16,
                120,
                seed.wrapping_add(resets_avoid + 100),
            )?;
            sim_avoid = s_fresh;
            route_avoid = new_route;
            avoidance_audit = DifferentialAuditor::from_dense(&sim_avoid).map_err(|e|e.to_string())?;
        }

        if Instant::now() >= next_heartbeat {
            let elapsed_s = mono_start.elapsed().as_secs_f64();
            let utc_s = unix_epoch_secs_f64();
            // Keep each checkpoint pair, plus a small atomic progress marker.
            // The latest copies remain useful for inspection but never imply
            // that a restarted process can resume an uninterrupted wall clock.
            let number=heartbeats.len()+1;
            let col=CheckpointData::from_dense(&sim_col).encode_bytes();
            let av=CheckpointData::from_dense(&sim_avoid).encode_bytes();
            let hb_dir=out_dir.join("heartbeats");
            write_atomic_bytes(&hb_dir.join(format!("{number:04}-collection.hgckpt")),&col)?;
            write_atomic_bytes(&hb_dir.join(format!("{number:04}-avoidance.hgckpt")),&av)?;
            write_atomic_bytes(&out_dir.join("collection_latest.hgckpt"),&col)?;
            write_atomic_bytes(&out_dir.join("token_avoid_latest.hgckpt"),&av)?;
            let heartbeat=json_obj(vec![
                ("sequence",JsonValue::Number(number as f64)),
                ("monotonic_elapsed_secs", JsonValue::Number(elapsed_s)),
                ("observer_utc_secs", JsonValue::Number(utc_s)),
                ("collection_ticks", JsonValue::Number(sim_col.tick as f64)),
                ("collection_oracle_steps", JsonValue::Number(collection_audit.steps_audited as f64)),
                ("collection_foods", JsonValue::Number(sim_col.foods_eaten as f64)),
                ("collection_pickups", JsonValue::Number(sim_col.pickups_eaten as f64)),
                ("collection_deaths", JsonValue::Number(deaths_collection as f64)),
                ("collection_resets", JsonValue::Number(resets_collection as f64)),
                ("collection_checkpoint_sha256",JsonValue::String(sha256_hex(&col))),
                ("avoid_ticks", JsonValue::Number(sim_avoid.tick as f64)),
                ("avoid_oracle_steps", JsonValue::Number(avoidance_audit.steps_audited as f64)),
                ("avoid_deaths", JsonValue::Number(deaths_avoid as f64)),
                ("avoid_resets", JsonValue::Number(resets_avoid as f64)),
                ("avoid_checkpoint_sha256",JsonValue::String(sha256_hex(&av))),
            ]);
            write_atomic_bytes(&hb_dir.join(format!("{number:04}.json")),heartbeat.to_pretty_string().as_bytes())?;
            heartbeats.push(heartbeat);
            write_progress(out_dir,duration_secs,seed,wall_start_utc,elapsed_s,utc_s,number,
                sim_col.tick,sim_avoid.tick,None)?;
            next_heartbeat += heartbeat_interval;
        }
    }

    let elapsed_secs = mono_start.elapsed().as_secs_f64();
    let wall_end_utc = unix_epoch_secs_f64();
    let pilot_passed = deaths_collection == 0
        && deaths_avoid == 0
        && resets_collection == 0
        && resets_avoid == 0
        && sim_col.tick > 0
        && collection_audit.steps_audited == sim_col.tick
        && sim_avoid.tick > 0
        && avoidance_audit.steps_audited == sim_avoid.tick;
    let mut previous=0.0_f64;
    let mut max_gap=0.0_f64;
    for heartbeat in &heartbeats {
        let at=heartbeat.get("monotonic_elapsed_secs").and_then(JsonValue::as_f64).unwrap_or(0.0);
        max_gap=max_gap.max(at-previous);
        previous=at;
    }
    max_gap=max_gap.max(elapsed_secs-previous);
    let full_24h_satisfied = full_24h_gate(duration_secs, elapsed_secs, deaths_collection, deaths_avoid, pilot_passed)
        && (wall_end_utc-wall_start_utc-elapsed_secs).abs()<=2.0
        && heartbeats.len() >= (duration_secs/60).saturating_sub(1) as usize
        && max_gap<=65.0 && (sim_col.foods_eaten>0 || sim_col.pickups_eaten>0);

    let final_col=CheckpointData::from_dense(&sim_col).encode_bytes();
    let final_av=CheckpointData::from_dense(&sim_avoid).encode_bytes();
    write_atomic_bytes(&out_dir.join("collection_latest.hgckpt"),&final_col)?;
    write_atomic_bytes(&out_dir.join("token_avoid_latest.hgckpt"),&final_av)?;
    let col_hash=sha256_hex(&final_col);
    let av_hash=sha256_hex(&final_av);
    let heartbeat_count=heartbeats.len();

    let report = json_obj(vec![
        ("soak_evidence_version",JsonValue::Number(2.0)),
        ("seed_decimal",JsonValue::String(seed.to_string())),
        ("collection_checkpoint_sha256",JsonValue::String(col_hash.clone())),
        ("avoid_checkpoint_sha256",JsonValue::String(av_hash.clone())),
        ("requested_duration_secs", JsonValue::Number(duration_secs as f64)),
        ("observed_monotonic_secs", JsonValue::Number(elapsed_secs)),
        ("observer_start_utc_secs", JsonValue::Number(wall_start_utc)),
        ("observer_end_utc_secs", JsonValue::Number(wall_end_utc)),
        ("full_24h_gate_satisfied", JsonValue::Bool(full_24h_satisfied)),
        ("pilot_zero_death_passed", JsonValue::Bool(pilot_passed)),
        (
            "collection_variant",
            json_obj(vec![
                ("board", JsonValue::String("64x64".to_string())),
                ("fixed_length", JsonValue::Number(sim_col.body.len() as f64)),
                ("ticks", JsonValue::Number(sim_col.tick as f64)),
                ("oracle_steps", JsonValue::Number(collection_audit.steps_audited as f64)),
                ("foods_eaten", JsonValue::Number(sim_col.foods_eaten as f64)),
                ("pickups_eaten", JsonValue::Number(sim_col.pickups_eaten as f64)),
                ("deaths", JsonValue::Number(deaths_collection as f64)),
                ("resets", JsonValue::Number(resets_collection as f64)),
            ]),
        ),
        (
            "token_avoid_variant",
            json_obj(vec![
                ("board", JsonValue::String("64x64".to_string())),
                ("fixed_length", JsonValue::Number(sim_avoid.body.len() as f64)),
                ("hazard_tokens", JsonValue::Number(sim_avoid.hazard_cells.len() as f64)),
                ("ticks", JsonValue::Number(sim_avoid.tick as f64)),
                ("oracle_steps", JsonValue::Number(avoidance_audit.steps_audited as f64)),
                ("safe_perimeter_cells", JsonValue::Number(route_avoid.len() as f64)),
                ("deaths", JsonValue::Number(deaths_avoid as f64)),
                ("resets", JsonValue::Number(resets_avoid as f64)),
            ]),
        ),
        ("heartbeats", JsonValue::Array(heartbeats)),
    ]);

    write_atomic_bytes(
        &out_dir.join("soak_report.json"),
        report.to_pretty_string().as_bytes(),
    )?;

    // Complete only after the final report and both checkpoint bytes exist.
    write_progress(out_dir,duration_secs,seed,wall_start_utc,elapsed_secs,wall_end_utc,
        heartbeat_count,sim_col.tick,sim_avoid.tick,Some((col_hash,av_hash)))?;

    println!(
        "soak: observed={:.2}s (requested={}s), col_ticks={} (deaths={}), avoid_ticks={} (deaths={}), 24h_gate={}",
        elapsed_secs,
        duration_secs,
        sim_col.tick,
        deaths_collection,
        sim_avoid.tick,
        deaths_avoid,
        full_24h_satisfied
    );
    Ok(report)
}

// The marker is small, atomic and useful even after an interrupted process.
// A running marker is never a completed gate or a restart token.
fn write_progress(out_dir:&Path,requested:u64,seed:u64,start:f64,elapsed:f64,utc:f64,count:usize,
    collection:u64,avoidance:u64,final_hashes:Option<(String,String)>)->Result<(),String>{
    let complete=final_hashes.is_some();
    let (col_hash,av_hash)=final_hashes.map(|(a,b)|(JsonValue::String(a),JsonValue::String(b)))
        .unwrap_or((JsonValue::Null,JsonValue::Null));
    let progress=json_obj(vec![
        ("format",JsonValue::String("hamilton-grid-soak-progress-v2".into())),
        ("status",JsonValue::String((if complete{"complete"}else{"running"}).into())),
        ("seed_decimal",JsonValue::String(seed.to_string())),
        ("requested_duration_secs",JsonValue::Number(requested as f64)),
        ("observer_start_utc_secs",JsonValue::Number(start)),
        ("last_monotonic_secs",JsonValue::Number(elapsed)),
        ("last_observer_utc_secs",JsonValue::Number(utc)),
        ("heartbeat_count",JsonValue::Number(count as f64)),
        ("collection_ticks",JsonValue::Number(collection as f64)),
        ("avoid_ticks",JsonValue::Number(avoidance as f64)),
        ("collection_checkpoint_sha256",col_hash),("avoid_checkpoint_sha256",av_hash),
    ]);
    write_atomic_bytes(&out_dir.join("soak_progress.json"),progress.to_pretty_string().as_bytes())
}

fn unix_epoch_secs_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}


// The full gate requires a genuine completed 24-hour-or-longer observation,
// and the same uninterrupted, positive-tick conditions as the pilot.
fn full_24h_gate(
    requested: u64,
    elapsed: f64,
    collection_deaths: u64,
    avoid_deaths: u64,
    pilot_passed: bool,
) -> bool {
    requested >= 86_400 && elapsed.is_finite() && elapsed >= requested as f64
        && collection_deaths == 0 && avoid_deaths == 0 && pilot_passed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_gate_requires_uninterrupted_progress_in_both_variants() {
        assert!(full_24h_gate(86_400, 86_400.0, 0, 0, true));
        assert!(!full_24h_gate(86_400, 86_400.0, 0, 0, false),
            "a reset or zero-progress variant is not an uninterrupted full soak");
        assert!(!full_24h_gate(86_400, 86_400.0, 1, 0, true));
        assert!(!full_24h_gate(86_400, 86_400.0, 0, 1, true));
    }


    #[test]
    fn actual_short_soak_writes_checkpoints_without_claiming_full_gate() {
        let path = std::env::temp_dir().join(format!("hg-soak-gate-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let report = run_soak(1, 20261213, &path).unwrap();
        assert_eq!(report.get("full_24h_gate_satisfied").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(report.get("pilot_zero_death_passed").and_then(|v| v.as_bool()), Some(true));
        assert!(path.join("collection_latest.hgckpt").is_file());
        assert!(path.join("token_avoid_latest.hgckpt").is_file());
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn full_gate_rejects_short_requests_incomplete_runs_and_invalid_clock() {
        assert!(!full_24h_gate(60, 86_400.0, 0, 0, true));
        assert!(!full_24h_gate(86_400, 86_399.999, 0, 0, true));
        assert!(!full_24h_gate(90_000, 86_400.0, 0, 0, true));
        assert!(!full_24h_gate(86_400, f64::INFINITY, 0, 0, true));
        assert!(!full_24h_gate(86_400, f64::NAN, 0, 0, true));
        assert!(full_24h_gate(90_000, 90_001.0, 0, 0, true));
    }

    #[test]
    fn soak_heartbeat_progress_must_match_its_captured_checkpoint() {
        use hg_verify::audit_soak_directory;
        let path=std::env::temp_dir().join(format!("hg-soak-hb-bound-{}-{}",std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let report=run_soak(3,20261213,&path).unwrap();
        assert!(audit_soak_directory(&path).passed);
        let mut altered=report.clone();
        if let JsonValue::Object(root)=&mut altered {
            if let Some(JsonValue::Array(hbs))=root.get_mut("heartbeats") {
                let hb=hbs[0].as_obj_mut().unwrap();
                let old=hb["collection_ticks"].as_u64().unwrap();
                assert!(old>1);
                hb.insert("collection_ticks".into(),JsonValue::Number((old-1) as f64));
                hb.insert("collection_oracle_steps".into(),JsonValue::Number((old-1) as f64));
            }
        }
        write_atomic_bytes(&path.join("soak_report.json"),altered.to_pretty_string().as_bytes()).unwrap();
        let invalid=audit_soak_directory(&path);
        assert!(!invalid.passed,"plausible but false heartbeat progress should not pass");
        // Alter both JSON records, leaving the genuine referenced checkpoint.
        // This must fail semantic reconciliation, not merely report equality.
        let hb=&altered.get("heartbeats").unwrap().as_arr().unwrap()[0];
        write_atomic_bytes(&path.join("heartbeats/0001.json"),hb.to_pretty_string().as_bytes()).unwrap();
        let invalid=audit_soak_directory(&path);
        assert!(!invalid.passed && invalid.reason.contains("reported ticks"),"{}",invalid.reason);
        let original=&report.get("heartbeats").unwrap().as_arr().unwrap()[0];
        write_atomic_bytes(&path.join("heartbeats/0001.json"),original.to_pretty_string().as_bytes()).unwrap();
        write_atomic_bytes(&path.join("soak_report.json"),report.to_pretty_string().as_bytes()).unwrap();
        assert!(audit_soak_directory(&path).passed);
        assert!(run_soak(1,20261213,&path).is_err(),"do not overwrite a prior observation");
        let cp_path=path.join("heartbeats/0001-collection.hgckpt");
        let cp=std::fs::read(&cp_path).unwrap();
        std::fs::copy(path.join("heartbeats/0001-avoidance.hgckpt"),&cp_path).unwrap();
        assert!(!audit_soak_directory(&path).passed,"incorrect checkpoint hash");
        write_atomic_bytes(&cp_path,&cp).unwrap();
        let marker=path.join("soak_progress.json");
        let marker_bytes=std::fs::read(&marker).unwrap();
        let mut progress=JsonValue::parse(std::str::from_utf8(&marker_bytes).unwrap()).unwrap();
        progress.as_obj_mut().unwrap().insert("status".into(),JsonValue::String("running".into()));
        write_atomic_bytes(&marker,progress.to_pretty_string().as_bytes()).unwrap();
        assert!(!audit_soak_directory(&path).passed,"incomplete marker cannot qualify");
        write_atomic_bytes(&marker,&marker_bytes).unwrap();
        assert!(audit_soak_directory(&path).passed);
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn actual_soak_auditor_rejects_inconsistent_report_and_checkpoint_evidence() {
        use hg_verify::audit_soak_directory;
        let path = std::env::temp_dir().join(format!("hg-soak-audit-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let report = run_soak(3, 20261213, &path).unwrap();
        let baseline = audit_soak_directory(&path);
        assert!(baseline.passed && !baseline.full_24h_satisfied, "{}", baseline.reason);
        assert!(baseline.heartbeat_count > 0);
        let collection = report.get("collection_variant").unwrap();
        assert_eq!(collection.get("oracle_steps").and_then(|v|v.as_u64()),
            collection.get("ticks").and_then(|v|v.as_u64()));
        let avoidance=report.get("token_avoid_variant").unwrap();
        assert_eq!(avoidance.get("oracle_steps").and_then(|v|v.as_u64()),
            avoidance.get("ticks").and_then(|v|v.as_u64()));
        assert_eq!(avoidance.get("safe_perimeter_cells").and_then(|v|v.as_u64()),Some(252));
        use std::io::Write;
        writeln!(std::io::stderr(),"real-time oracle soak secs={:.3} collection_ticks={} foods={} pickups={} avoid_ticks={} route=252",
            report.get("observed_monotonic_secs").and_then(|v|v.as_f64()).unwrap(),
            collection.get("ticks").and_then(|v|v.as_u64()).unwrap(),
            collection.get("foods_eaten").and_then(|v|v.as_u64()).unwrap(),
            collection.get("pickups_eaten").and_then(|v|v.as_u64()).unwrap(),
            avoidance.get("ticks").and_then(|v|v.as_u64()).unwrap()).unwrap();
        let report_path = path.join("soak_report.json");
        let replace = |value: &JsonValue| write_atomic_bytes(&report_path, value.to_pretty_string().as_bytes()).unwrap();

        let mut bad = report.clone();
        if let JsonValue::Object(root) = &mut bad {
            root.insert("full_24h_gate_satisfied".into(), JsonValue::Bool(true));
        }
        replace(&bad);
        let invalid = audit_soak_directory(&path);
        assert!(!invalid.passed && !invalid.full_24h_satisfied,
            "short genuine pilot cannot become a full soak by changing one flag");

        let mut bad = report.clone();
        if let JsonValue::Object(root) = &mut bad {
            if let Some(JsonValue::Object(col)) = root.get_mut("collection_variant") {
                let count = col["ticks"].as_u64().unwrap();
                col.insert("ticks".into(), JsonValue::Number((count+1) as f64));
            }
        }
        replace(&bad);
        assert!(!audit_soak_directory(&path).passed, "report tick count must match restored checkpoint");

        let mut bad = report.clone();
        if let JsonValue::Object(root) = &mut bad {
            if let Some(JsonValue::Object(col)) = root.get_mut("collection_variant") {
                col.remove("deaths");
            }
        }
        replace(&bad);
        assert!(!audit_soak_directory(&path).passed, "missing zero-death evidence is not zero deaths");

        let mut bad = report.clone();
        if let JsonValue::Object(root) = &mut bad {
            if let Some(JsonValue::Array(hbs)) = root.get_mut("heartbeats") {
                if let Some(JsonValue::Object(hb)) = hbs.first_mut() {
                    hb.insert("avoid_ticks".into(), JsonValue::Number(0.0));
                }
            }
        }
        replace(&bad);
        assert!(!audit_soak_directory(&path).passed, "zero progress heartbeat cannot support a successful soak");

        let mut bad = report.clone();
        if let JsonValue::Object(root) = &mut bad {
            if let Some(JsonValue::Object(col)) = root.get_mut("collection_variant") {
                col.insert("oracle_steps".into(), JsonValue::Number(0.0));
            }
        }
        replace(&bad);
        assert!(!audit_soak_directory(&path).passed, "missing scalar replay progress cannot satisfy the soak");

        let mut bad = report.clone();
        if let JsonValue::Object(root)=&mut bad {
            if let Some(JsonValue::Object(av))=root.get_mut("token_avoid_variant") {
                av.insert("safe_perimeter_cells".into(),JsonValue::Number(251.0));
            }
        }
        replace(&bad);
        assert!(!audit_soak_directory(&path).passed,"false perimeter length must fail the audit");

        replace(&report);
        let collection = path.join("collection_latest.hgckpt");
        let avoidance = path.join("token_avoid_latest.hgckpt");
        let original = std::fs::read(&collection).unwrap();
        std::fs::copy(&avoidance,&collection).unwrap();
        assert!(!audit_soak_directory(&path).passed, "a valid but wrong-mode checkpoint must not satisfy collection");
        write_atomic_bytes(&collection,&original).unwrap();
        assert!(audit_soak_directory(&path).passed);
        std::fs::remove_dir_all(&path).unwrap();
    }
}
