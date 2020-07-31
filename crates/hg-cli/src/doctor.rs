//! System, toolchain, memory budget, and storage diagnostics (`doctor`).

use hg_core::{DenseSim, SimConfig};
use hg_cycle::{CyclePattern, CycleTable};
use hg_replay::{json_obj, HardwareProfile, JsonValue};
use std::path::Path;
use std::process::Command;

pub fn run_doctor(repo_root: &Path) -> Result<(), String> {
    let hw = HardwareProfile::detect(repo_root);
    // Measure exact memory footprint of a real 1000x1000 dense simulation + cycle table
    let cfg = SimConfig::standard_board(1000, 1000, 20261213);
    let sim = DenseSim::new(cfg).map_err(|e| format!("{}", e))?;
    let mem = sim.memory_accounting();
    let cycle = CycleTable::build(1000, 1000, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;

    let tools = [
        ("git", "--version"),
        ("rustc", "--version"),
        ("cargo", "--version"),
        ("python3", "--version"),
        ("node", "--version"),
        ("dot", "-V"),
    ];
    let mut tool_json = Vec::new();
    for (bin, flag) in tools {
        let out = Command::new(bin).arg(flag).output();
        let status = match out {
            Ok(o) if o.status.success() => {
                let s = String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let s2 = if s.is_empty() {
                    String::from_utf8_lossy(&o.stderr)
                        .trim()
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string()
                } else {
                    s
                };
                s2
            }
            _ => "missing".to_string(),
        };
        tool_json.push(json_obj(vec![
            ("tool", JsonValue::String(bin.to_string())),
            ("version", JsonValue::String(status)),
        ]));
    }

    let report = json_obj(vec![
        ("hardware", hw.to_json()),
        (
            "memory_1000x1000_bytes",
            json_obj(vec![
                ("occupancy", JsonValue::Number(mem.occupancy_bytes as f64)),
                ("body_ring", JsonValue::Number(mem.body_ring_bytes as f64)),
                ("free_pool", JsonValue::Number(mem.free_pool_bytes as f64)),
                ("heatmap", JsonValue::Number(mem.heatmap_bytes as f64)),
                ("cycle_table", JsonValue::Number(cycle.byte_size() as f64)),
                (
                    "total_engine_bytes",
                    JsonValue::Number((mem.total_bytes() + cycle.byte_size()) as f64),
                ),
            ]),
        ),
        ("toolchain", JsonValue::Array(tool_json)),
    ]);

    println!("{}", report.to_pretty_string());
    Ok(())
}
