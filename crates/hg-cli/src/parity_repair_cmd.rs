//! CLI command computing minimal checkerboard parity-defect eviction plans
//! and printing certified blocked-cycle repair layouts.

use hg_cycle::{compute_minimal_parity_repair, describe_repair_coords};
use hg_replay::{json_obj, JsonValue};

pub fn run_repair_parity(width: u32, height: u32, wrap: bool) -> Result<(), String> {
    if !(2..=64).contains(&width) || !(2..=64).contains(&height) {
        return Err("repair-parity supports dimensions 2..=64".to_string());
    }
    let plan = compute_minimal_parity_repair(width, height, wrap, &[]);
    let coords = describe_repair_coords(&plan);
    let evicted_json: Vec<JsonValue> = coords
        .iter()
        .map(|&(x, y)| JsonValue::Array(vec![JsonValue::Number(x as f64), JsonValue::Number(y as f64)]))
        .collect();

    let out = json_obj(vec![
        ("width", JsonValue::Number(width as f64)),
        ("height", JsonValue::Number(height as f64)),
        ("wrap", JsonValue::Bool(wrap)),
        ("initial_even", JsonValue::Number(plan.initial_even as f64)),
        ("initial_odd", JsonValue::Number(plan.initial_odd as f64)),
        ("imbalance", JsonValue::Number(plan.imbalance as f64)),
        ("evicted_coords", JsonValue::Array(evicted_json)),
        ("parity_restored", JsonValue::Bool(plan.parity_restored)),
        (
            "post_solvability",
            JsonValue::String(plan.post_repair_report.solvability.as_str().to_string()),
        ),
    ]);
    println!("{}", out.to_pretty_string());
    Ok(())
}
