//! Multi-mode telemetry census exporter emitting Welford step statistics,
//! invariant audit trails, HGBITP01 compression ratios, and CSV metrics tables.

use hg_core::{
    encode_occupancy_bitplane, DenseSim, InvariantAuditLedger, SimConfig, TopologyKind,
    TrajectoryStatsTracker,
};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use std::path::Path;

pub fn run_telemetry_export(out_dir: &Path, seed: u64) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {}", out_dir.display(), e))?;
    let sc_cfg = ShortcutConfig::default();

    let scenarios = [
        ("std_32x32", 32u32, 32u32, false, CyclePattern::CombHorizontal),
        ("spiral_32x32", 32u32, 32u32, false, CyclePattern::ConcentricSpiral),
        ("itai_32x32", 32u32, 32u32, false, CyclePattern::BlockQuadItai),
        ("torus_31x31", 31u32, 31u32, true, CyclePattern::TorusStrip),
    ];

    let mut json_rows = Vec::with_capacity(scenarios.len());
    let mut csv = String::from(
        "scenario,width,height,ticks,foods,turns,food_dt_mean,food_dt_std,audit_violations,bitplane_ratio\n",
    );

    for (label, w, h, wrap, pat) in scenarios {
        let cycle = CycleTable::build(w, h, wrap, pat).map_err(|e| format!("{:?}", e))?;
        let (ib, id) = cycle.aligned_initial_body(3);
        let mut cfg = SimConfig::standard_board(w, h, seed);
        if wrap {
            cfg.topology = TopologyKind::TorusWrap;
        }
        let mut sim =
            DenseSim::with_initial_body(cfg, &ib, id, true).map_err(|e| format!("{:?}", e))?;
        let mut tracker = TrajectoryStatsTracker::new();
        let mut ledger = InvariantAuditLedger::new(32);

        for t in 0..4_000 {
            if sim.terminal.is_some() {
                break;
            }
            let d = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg).dir;
            let out = sim.step_with_cycle_ranks(d, Some(&cycle.rank));
            tracker.observe_step(&out);
            if t % 100 == 0 {
                ledger.audit_and_record(&sim)?;
            }
        }
        ledger.audit_and_record(&sim)?;
        let (_packed, bp_stats) = encode_occupancy_bitplane(&sim.occ);

        csv.push_str(&format!(
            "{},{},{},{},{},{},{:.3},{:.3},{},{:.4}\n",
            label,
            w,
            h,
            sim.tick,
            sim.foods_eaten,
            sim.turns,
            tracker.inter_food_ticks.mean(),
            tracker.inter_food_ticks.std_dev(),
            ledger.violations(),
            bp_stats.compression_ratio
        ));

        json_rows.push(json_obj(vec![
            ("scenario", JsonValue::String(label.to_string())),
            ("ticks", JsonValue::Number(sim.tick as f64)),
            ("foods_eaten", JsonValue::Number(sim.foods_eaten as f64)),
            ("turns", JsonValue::Number(sim.turns as f64)),
            (
                "food_dt_mean",
                JsonValue::Number(tracker.inter_food_ticks.mean()),
            ),
            (
                "food_dt_std",
                JsonValue::Number(tracker.inter_food_ticks.std_dev()),
            ),
            (
                "food_dt_skewness",
                JsonValue::Number(tracker.inter_food_ticks.skewness()),
            ),
            (
                "audit_violations",
                JsonValue::Number(ledger.violations() as f64),
            ),
            (
                "bitplane_bytes",
                JsonValue::Number(bp_stats.packed_bytes as f64),
            ),
            (
                "bitplane_ratio",
                JsonValue::Number(bp_stats.compression_ratio),
            ),
        ]));
    }

    let doc = json_obj(vec![
        ("seed", JsonValue::Number(seed as f64)),
        ("scenarios", JsonValue::Array(json_rows)),
    ]);
    write_atomic_bytes(
        &out_dir.join("telemetry_census.json"),
        doc.to_pretty_string().as_bytes(),
    )?;
    write_atomic_bytes(&out_dir.join("telemetry_census.csv"), csv.as_bytes())?;
    println!("telemetry-export wrote 4 scenario traces to {}", out_dir.display());
    Ok(())
}
