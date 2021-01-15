//! CLI command capturing host provenance, arena navigation benchmarks, hash-chained
//! state digest audit proofs, and deterministic boundary fuzz summaries.

use hg_arena::benchmark_arena_nav_across_biomes;
use hg_core::{DenseSim, HashChainedAuditTrail, SimConfig};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue, ProvenanceRecord};
use hg_verify::run_deterministic_fuzz_harness;
use std::path::Path;

pub fn run_provenance_and_audit(out_path: &Path, seed: u64) -> Result<(), String> {
    let exe = std::env::current_exe().ok();
    let prov = ProvenanceRecord::capture(exe.as_deref());
    let nav_rows = benchmark_arena_nav_across_biomes(seed);
    let fuzz = run_deterministic_fuzz_harness(seed);
    if !fuzz.passed {
        return Err(format!("deterministic fuzz harness failed: {:?}", fuzz.first_failure));
    }

    // Build and verify 1000-tick hash-chained state digest trail on 24x24 grid
    let cycle = CycleTable::build(24, 24, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (ib, id) = cycle.aligned_initial_body(3);
    let mut sim = DenseSim::with_initial_body(SimConfig::standard_board(24, 24, seed), &ib, id, false)
        .map_err(|e| format!("{:?}", e))?;
    let sc = ShortcutConfig::default();
    let mut trail = HashChainedAuditTrail::new(seed);
    trail.record(&sim);
    for t in 1..=1000 {
        if sim.terminal.is_some() {
            break;
        }
        let d = choose_certified_shortcut_dir(&sim, &cycle, &sc).dir;
        sim.step_with_cycle_ranks(d, Some(&cycle.rank));
        if t % 50 == 0 {
            trail.record(&sim);
        }
    }
    let links_verified = trail.verify_chain(seed)?;

    let report = json_obj(vec![
        ("provenance", prov.to_json()),
        (
            "arena_nav_benchmarks",
            JsonValue::Array(nav_rows.iter().map(|r| r.to_json()).collect()),
        ),
        ("fuzz_harness", fuzz.to_json()),
        ("hash_chain_links_verified", JsonValue::Number(links_verified as f64)),
        (
            "hash_chain_tail_hex",
            JsonValue::String(format!("{:016x}", trail.tail_hash())),
        ),
    ]);
    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!(
        "provenance-audit passed: {} fuzz steps, {} chain links (tail={:016x}), {} biome probes",
        fuzz.total_steps_fuzzed,
        links_verified,
        trail.tail_hash(),
        nav_rows.len()
    );
    Ok(())
}
