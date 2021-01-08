//! CLI runner executing adversarial shortcut corner cases, RNG autocorrelation /
//! Wald-Wolfowitz diagnostics, hazard-corridor survival trials, and cycle surgery checks.

use hg_analysis::{audit_all_rng_deep_diagnostics, run_hazard_avoidance_study};
use hg_cycle::audit_shortcut_invariants_on_adversarial_suite;
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use hg_verify::{run_cycle_surgery_audit, run_differential_matrix_audit};
use std::path::Path;
use std::time::Instant;

pub fn run_adversarial_suite(out_path: &Path, seed: u64) -> Result<(), String> {
    let t0 = Instant::now();

    let shortcut_rep = audit_shortcut_invariants_on_adversarial_suite();
    if !shortcut_rep.passed {
        return Err(format!(
            "adversarial shortcut suite failed: {:?}",
            shortcut_rep.failure_reason
        ));
    }

    let rng_diag = audit_all_rng_deep_diagnostics(seed);
    if !rng_diag.iter().all(|r| r.passed) {
        return Err("one or more PRNG deep diagnostics failed".to_string());
    }

    let hazard_trials = run_hazard_avoidance_study(seed)?;
    if !hazard_trials.iter().all(|t| t.viable && t.deaths == 0) {
        return Err("hazard corridor viability check failed".to_string());
    }

    let surgery = run_cycle_surgery_audit(seed);
    if !surgery.passed {
        return Err(format!(
            "cycle surgery audit failed: {:?}",
            surgery.failure_detail
        ));
    }

    let diff_matrix = run_differential_matrix_audit(seed);
    if !diff_matrix.all_passed {
        return Err(format!(
            "differential matrix failed: {:?}",
            diff_matrix.first_error
        ));
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let doc = json_obj(vec![
        ("passed", JsonValue::Bool(true)),
        ("seed", JsonValue::Number(seed as f64)),
        ("elapsed_ms", JsonValue::Number(elapsed_ms)),
        (
            "adversarial_shortcut_cases",
            JsonValue::Number(shortcut_rep.fixtures_tested as f64),
        ),
        (
            "rng_diagnostics",
            JsonValue::Array(rng_diag.iter().map(|r| r.to_json()).collect()),
        ),
        (
            "hazard_trials",
            JsonValue::Array(hazard_trials.iter().map(|t| t.to_json()).collect()),
        ),
        ("cycle_surgery", surgery.to_json()),
        ("differential_matrix", diff_matrix.to_json()),
    ]);

    write_atomic_bytes(out_path, doc.to_pretty_string().as_bytes())?;
    println!(
        "adversarial-suite passed in {:.1} ms: {} shortcut cases, {} RNGs, {} hazard trials, {} matrix steps",
        elapsed_ms,
        shortcut_rep.fixtures_tested,
        rng_diag.len(),
        hazard_trials.len(),
        diff_matrix.total_steps_audited
    );
    Ok(())
}
