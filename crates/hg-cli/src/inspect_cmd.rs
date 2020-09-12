//! CLI `inspect` command for inspecting HGCKPT01 checkpoints, HGDELT01 delta
//! traces, and printing cycle/shortcut proof diagrams in SVG or DOT format.

use hg_cycle::{export_cycle_dot, render_cycle_svg, CyclePattern, CycleTable};
use hg_replay::write_atomic_bytes;
use hg_verify::{inspect_checkpoint_file, inspect_delta_file};
use std::path::Path;

pub fn run_inspect(target: &Path) -> Result<(), String> {
    let ext = target.extension().and_then(|e| e.to_str()).unwrap_or("");
    let json = match ext {
        "hgckpt" => inspect_checkpoint_file(target)?,
        "hgdelt" => inspect_delta_file(target)?,
        _ => {
            return Err(format!(
                "unsupported file extension '.{}' (expected .hgckpt or .hgdelt)",
                ext
            ))
        }
    };
    println!("{}", json.to_pretty_string());
    Ok(())
}

pub fn run_export_cycle_diagram(
    width: u32,
    height: u32,
    wrap: bool,
    pattern: CyclePattern,
    out_svg: &Path,
    out_dot: &Path,
) -> Result<(), String> {
    let table = CycleTable::build(width, height, wrap, pattern).map_err(|e| format!("{}", e))?;
    let svg = render_cycle_svg(&table, 24);
    let dot = export_cycle_dot(&table);
    write_atomic_bytes(out_svg, svg.as_bytes())?;
    write_atomic_bytes(out_dot, dot.as_bytes())?;
    Ok(())
}
