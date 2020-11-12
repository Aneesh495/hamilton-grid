//! Deterministic multi-subsystem end-to-end verification harness exercising
//! core sim, cycle certification, oracle differential parity, binary checkpoints,
//! indexed tile stream recording, InfiniteArena streaming, and analysis checks.

use hg_analysis::{audit_tiny_board_suite, build_default_topology_catalog};
use hg_arena::run_infinite_arena_session;
use hg_core::{
    DenseSim, DifferentialAuditor, GameMode, SimConfig, SpatialMipmapPyramid, TerminalReason,
};
use hg_cycle::{
    choose_certified_shortcut_dir, verify_cycle_certificate, CyclePattern, CycleTable,
    ShortcutConfig,
};
use hg_replay::{
    diff_binary_checkpoints, json_obj, write_atomic_bytes, CheckpointData, IndexedTileRecording,
    JsonValue, TileStreamFrame,
};
use std::path::Path;
use std::time::Instant;

pub fn run_e2e_harness(out_path: &Path) -> Result<(), String> {
    let t0 = Instant::now();

    // 1. Cycle certificate & aligned initialization across all patterns
    for pat in [
        CyclePattern::CombHorizontal,
        CyclePattern::CombVertical,
        CyclePattern::ConcentricSpiral,
        CyclePattern::BlockQuadItai,
        CyclePattern::TorusStrip,
    ] {
        let wrap = pat == CyclePattern::TorusStrip;
        let tbl = CycleTable::build(16, 16, wrap, pat).map_err(|e| format!("{:?}", e))?;
        let cert = verify_cycle_certificate(&tbl);
        if !cert.valid {
            return Err(format!("pattern {:?} invalid: {:?}", pat, cert.errors));
        }
    }

    // 2. Full-fill 24x24 with differential Oracle parity + indexed tile stream recording + binary checkpoint diff
    let cycle24 = CycleTable::build(24, 24, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (init_body, init_dir) = cycle24.aligned_initial_body(3);
    let cfg = SimConfig::standard_board(24, 24, 20261213);
    let mut dense =
        DenseSim::with_initial_body(cfg, &init_body, init_dir, true).map_err(|e| format!("{:?}", e))?;
    let mut auditor =
        DifferentialAuditor::from_dense(&dense).map_err(|e| format!("{:?}", e))?;
    let sc_cfg = ShortcutConfig::default();

    let mut pyramid = SpatialMipmapPyramid::new(24, 24);
    let mut recording = IndexedTileRecording::new();
    let mut mid_checkpoint: Option<CheckpointData> = None;

    while dense.terminal.is_none() {
        let d = choose_certified_shortcut_dir(&dense, &cycle24, &sc_cfg).dir;
        auditor.audit_step(&mut dense, d)?;

        if dense.tick % 25 == 0 {
            let frame = TileStreamFrame::from_dirty(
                dense.tick,
                dense.body.len() as u32,
                &dense.occ,
                &mut pyramid,
                8,
                true,
            );
            recording.push_frame(&frame);
        }
        if dense.tick == 200 {
            mid_checkpoint = Some(CheckpointData::from_dense(&dense));
        }
    }
    let oracle_checked_ticks = auditor.steps_audited;
    if dense.terminal != Some(TerminalReason::VictoryFullBoard) {
        return Err(format!(
            "24x24 full fill failed with {:?}",
            dense.terminal
        ));
    }

    // Verify HGCKPT01 roundtrip and binary comparator
    let ckpt = mid_checkpoint.ok_or("missing tick-200 checkpoint")?;
    let ckpt_bytes = ckpt.encode_bytes();
    let ckpt_decoded = CheckpointData::decode_bytes(&ckpt_bytes)?;
    let self_diff = diff_binary_checkpoints(&ckpt, &ckpt_decoded);
    if !self_diff.identical {
        return Err(format!(
            "checkpoint roundtrip mismatch: {:?}",
            self_diff.field_mismatches
        ));
    }

    // Verify HGSTRM01 recording encode/decode/binary-search seek
    let strm_bytes = recording.encode_container();
    let strm_dec = IndexedTileRecording::decode_container(&strm_bytes)?;
    let seek_res = strm_dec.seek_at_or_before_tick(110)?;
    if seek_res.map(|f| f.tick) != Some(100) {
        return Err("HGSTRM01 seek_at_or_before_tick(110) did not resolve tick 100".to_string());
    }

    // 3. No-growth mode determinism & zero death sanity check
    let ng_cycle = CycleTable::build(16, 16, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (ng_body, ng_dir) = ng_cycle.aligned_initial_body(8);
    let mut ng_cfg = SimConfig::standard_board(16, 16, 8080);
    ng_cfg.mode = GameMode::EndlessNoGrowth;
    let mut ng_sim =
        DenseSim::with_initial_body(ng_cfg, &ng_body, ng_dir, false).map_err(|e| format!("{:?}", e))?;
    for _ in 0..2000 {
        let d = choose_certified_shortcut_dir(&ng_sim, &ng_cycle, &sc_cfg).dir;
        let out = ng_sim.step_with_cycle_ranks(d, Some(&ng_cycle.rank));
        if out.terminal.map(|t| t.is_death()).unwrap_or(false) {
            return Err("unexpected death in EndlessNoGrowth".to_string());
        }
    }

    // 4. InfiniteArena bounded-horizon A* runner
    let arena = run_infinite_arena_session(9911, 1200, 32);
    if arena.ticks_executed == 0 {
        return Err("run_infinite_arena_session failed to advance".to_string());
    }

    // 5. State graph & topology catalog checks
    let graphs = audit_tiny_board_suite()?;
    if graphs.iter().any(|g| g.hamiltonian_dead_ends > 0) {
        return Err("tiny state graph reported Hamiltonian dead end".to_string());
    }
    let catalog = build_default_topology_catalog();
    if catalog.iter().any(|e| !e.invariant_matched) {
        return Err("topology catalog reported mismatch".to_string());
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let report = json_obj(vec![
        ("passed", JsonValue::Bool(true)),
        ("elapsed_ms", JsonValue::Number(elapsed_ms)),
        (
            "oracle_checked_ticks",
            JsonValue::Number(oracle_checked_ticks as f64),
        ),
        (
            "stream_frames_recorded",
            JsonValue::Number(strm_dec.frame_count() as f64),
        ),
        (
            "stream_container_bytes",
            JsonValue::Number(strm_bytes.len() as f64),
        ),
        ("arena_ticks", JsonValue::Number(arena.ticks_executed as f64)),
        (
            "state_graphs_verified",
            JsonValue::Number(graphs.len() as f64),
        ),
        (
            "topology_cases_verified",
            JsonValue::Number(catalog.len() as f64),
        ),
        (
            "no_growth_final_len",
            JsonValue::Number(ng_sim.body.len() as f64),
        ),
    ]);

    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!(
        "e2e-harness passed in {:.1} ms (oracle_ticks={}, stream_frames={}, topology={}/{})",
        elapsed_ms,
        oracle_checked_ticks,
        strm_dec.frame_count(),
        catalog.len(),
        catalog.len()
    );
    Ok(())
}

pub fn run_diff_ckpt(path_a: &Path, path_b: &Path) -> Result<(), String> {
    let bytes_a = std::fs::read(path_a).map_err(|e| format!("read {}: {}", path_a.display(), e))?;
    let bytes_b = std::fs::read(path_b).map_err(|e| format!("read {}: {}", path_b.display(), e))?;
    let diff = hg_replay::diff_checkpoint_bytes(&bytes_a, &bytes_b)?;
    println!("{}", diff.to_json().to_pretty_string());
    Ok(())
}
