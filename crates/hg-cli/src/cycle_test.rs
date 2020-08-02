//! Gate 1 execution: Hamiltonian cycle proofs, exhaustive tiny state walks,
//! parity/obstacle graph solver checks, RNG uniformity, and scalar oracle differential audits.

use hg_core::{DenseSim, DifferentialAuditor, Dir, GameMode, ObstaclePreset, SimConfig, TopologyKind};
use hg_cycle::{
    analyze_graph_topology, build_certified_token_avoid_sim, choose_certified_shortcut_dir,
    choose_token_avoid_dir, exhaustive_tiny_state_walk, verify_cycle_certificate,
    verify_monotone_body_order, CyclePattern, CycleTable, GraphSolvability, ShortcutConfig,
};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use hg_verify::run_rng_suite_uniformity;
use std::path::Path;
use std::time::Instant;

pub fn run_cycle_test(out_path: &Path) -> Result<JsonValue, String> {
    let t0 = Instant::now();
    let mut cert_results = Vec::new();
    let mut all_ok = true;

    let matrix = [
        (4u32, 4u32, false, CyclePattern::CombHorizontal),
        (16, 12, false, CyclePattern::CombVertical),
        (24, 24, false, CyclePattern::ConcentricSpiral),
        (32, 32, false, CyclePattern::BlockQuadItai),
        (7, 5, true, CyclePattern::TorusStrip),
        (15, 15, true, CyclePattern::TorusStrip),
        (1000, 1000, false, CyclePattern::CombHorizontal),
        (1000, 1000, true, CyclePattern::CombHorizontal),
        (1000, 1000, false, CyclePattern::BlockQuadItai),
    ];

    for (w, h, wrap, pat) in matrix {
        let tbl = CycleTable::build(w, h, wrap, pat).map_err(|e| format!("{}", e))?;
        let cert = verify_cycle_certificate(&tbl);
        if !cert.valid {
            all_ok = false;
        }
        cert_results.push(json_obj(vec![
            ("width", JsonValue::Number(w as f64)),
            ("height", JsonValue::Number(h as f64)),
            ("wrap", JsonValue::Bool(wrap)),
            ("pattern", JsonValue::String(pat.as_str().to_string())),
            ("total_cells", JsonValue::Number(cert.total_cells as f64)),
            ("is_bijective", JsonValue::Bool(cert.is_bijective)),
            ("is_adjacent", JsonValue::Bool(cert.is_adjacent)),
            ("closure_adjacent", JsonValue::Bool(cert.closure_adjacent)),
            ("digest_hex", JsonValue::String(format!("{:016x}", cert.cycle_digest_u64))),
            ("valid", JsonValue::Bool(cert.valid)),
        ]));
    }

    // Exhaustive tiny state walks
    let w22 = exhaustive_tiny_state_walk(2, 2, false, 10_000);
    let w24 = exhaustive_tiny_state_walk(2, 4, false, 100_000);
    let w42 = exhaustive_tiny_state_walk(4, 2, false, 100_000);
    if !w22.passed || !w24.passed || !w42.passed {
        all_ok = false;
    }

    let tiny_walks = vec![w22, w24, w42]
        .into_iter()
        .map(|r| {
            json_obj(vec![
                ("board", JsonValue::String(format!("{}x{}", r.width, r.height))),
                ("states_visited", JsonValue::Number(r.states_visited as f64)),
                ("transitions_checked", JsonValue::Number(r.transitions_checked as f64)),
                ("victories_reached", JsonValue::Number(r.victories_reached as f64)),
                ("collisions_observed", JsonValue::Number(r.collisions_observed as f64)),
                (
                    "full_board_no_spawn_verified",
                    JsonValue::Number(r.full_board_no_spawn_verified as f64),
                ),
                ("passed", JsonValue::Bool(r.passed)),
            ])
        })
        .collect();

    // Parity and obstacle graph solver checks
    let odd15 = analyze_graph_topology(15, 15, false, &vec![false; 225], None);
    let odd5 = analyze_graph_topology(5, 5, false, &vec![false; 25], Some(0));
    let mut blocked_4x4 = vec![false; 16];
    blocked_4x4[0] = true;
    let blk4 = analyze_graph_topology(4, 4, false, &blocked_4x4, Some(1));
    let solver_ok = matches!(odd15.solvability, GraphSolvability::UnsolvableProven { .. })
        && odd5.solvability == GraphSolvability::CertifiedPathOnly
        && blk4.solvability == GraphSolvability::CertifiedPathOnly;
    if !solver_ok {
        all_ok = false;
    }

    // RNG + SwapFreePool chi-squared uniformity audit
    let rng_reports = run_rng_suite_uniformity(20261213);
    let mut rng_json = Vec::new();
    for (name, rep) in rng_reports {
        if !rep.passed {
            all_ok = false;
        }
        rng_json.push(json_obj(vec![
            ("generator", JsonValue::String(name)),
            ("buckets", JsonValue::Number(rep.buckets as f64)),
            ("samples", JsonValue::Number(rep.samples as f64)),
            ("chi_squared", JsonValue::Number(rep.chi_squared)),
            ("max_rel_dev", JsonValue::Number(rep.max_rel_dev)),
            ("passed", JsonValue::Bool(rep.passed)),
        ]));
    }

    // Oracle differential audit on 16x16 shortcut full fill + 16x16 token-avoid
    let c16 = CycleTable::build(16, 16, false, CyclePattern::BlockQuadItai).unwrap();
    let (ib, id) = c16.aligned_initial_body(3);
    let mut sim16 = DenseSim::with_initial_body(SimConfig::standard_board(16, 16, 777), &ib, id, true)
        .map_err(|e| format!("{}", e))?;
    let mut aud16 = DifferentialAuditor::from_dense(&sim16).map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();
    while sim16.terminal.is_none() {
        let dec = choose_certified_shortcut_dir(&sim16, &c16, &sc_cfg);
        aud16.audit_step(&mut sim16, dec.dir)?;
        if sim16.terminal.is_none() {
            verify_monotone_body_order(
                &sim16.body.to_vec_tail_to_head(),
                &c16.rank,
                sim16.pending_growth,
            )?;
        }
    }
    if sim16.terminal != Some(hg_core::TerminalReason::VictoryFullBoard) {
        all_ok = false;
    }

    let (mut avoid_sim, avoid_cycle) = build_certified_token_avoid_sim(20, 20, 6, 16, 909)?;
    for _ in 0..10_000 {
        let d = choose_token_avoid_dir(&avoid_sim, Some(&avoid_cycle));
        let out = avoid_sim.step(d);
        if out.terminal.is_some() {
            all_ok = false;
            break;
        }
    }

    // Check blocked-graph obstacle mode against scalar oracle
    let mut blk_cfg = SimConfig::standard_board(14, 14, 333);
    blk_cfg.topology = TopologyKind::BlockedGraph;
    blk_cfg.mode = GameMode::EndlessNoGrowth;
    blk_cfg.obstacle_preset = ObstaclePreset::SymmetricPillars;
    let mut blk_sim = DenseSim::new(blk_cfg).map_err(|e| format!("{}", e))?;
    let mut blk_aud = DifferentialAuditor::from_dense(&blk_sim).map_err(|e| format!("{}", e))?;
    for i in 0..200 {
        if blk_sim.terminal.is_some() {
            break;
        }
        let d = Dir::from_u8((i % 4) as u8).unwrap();
        blk_aud.audit_step(&mut blk_sim, d)?;
    }

    let report = json_obj(vec![
        ("passed", JsonValue::Bool(all_ok)),
        ("wall_ms", JsonValue::Number(t0.elapsed().as_secs_f64() * 1000.0)),
        ("cycle_certificates", JsonValue::Array(cert_results)),
        ("exhaustive_tiny_walks", JsonValue::Array(tiny_walks)),
        (
            "graph_solver_checks",
            json_obj(vec![
                ("passed", JsonValue::Bool(solver_ok)),
                ("odd_15x15", JsonValue::String(odd15.solvability.as_str().to_string())),
                ("odd_5x5", JsonValue::String(odd5.solvability.as_str().to_string())),
                ("blocked_4x4", JsonValue::String(blk4.solvability.as_str().to_string())),
            ]),
        ),
        ("uniformity_audits", JsonValue::Array(rng_json)),
        (
            "oracle_16x16_full_fill",
            json_obj(vec![
                ("ticks_audited", JsonValue::Number(aud16.steps_audited as f64)),
                ("final_len", JsonValue::Number(sim16.body.len() as f64)),
            ]),
        ),
        (
            "token_avoid_20x20_check",
            json_obj(vec![
                ("ticks", JsonValue::Number(avoid_sim.tick as f64)),
                ("hazards", JsonValue::Number(avoid_sim.hazard_cells.len() as f64)),
                ("deaths", JsonValue::Number(if avoid_sim.terminal.is_some() { 1.0 } else { 0.0 })),
            ]),
        ),
    ]);

    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!("cycle-test passed={} ({:.1} ms)", all_ok, t0.elapsed().as_secs_f64() * 1000.0);
    Ok(report)
}
