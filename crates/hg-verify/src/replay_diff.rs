//! Binary checkpoint (`HGCKPT01`) and delta trace (`HGDELT01`) structural inspector
//! and ASCII board visualizer for CLI diagnostics and verification reports.

use hg_core::{CellKind, DenseSim};
use hg_replay::{json_obj, CheckpointData, DeltaTraceSegment, JsonValue};
use std::fs;
use std::path::Path;

pub fn inspect_checkpoint_file(path: &Path) -> Result<JsonValue, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    let ckpt = CheckpointData::decode_bytes(&bytes)?;
    let sim = ckpt.restore_dense(false)?;

    let preview = if sim.config.width <= 64 && sim.config.height <= 64 {
        render_ascii_window(&sim, 0, 0, sim.config.width, sim.config.height)
    } else {
        let head = sim.body.head().unwrap_or(0);
        let hx = head % sim.config.width;
        let hy = head / sim.config.width;
        let x0 = hx.saturating_sub(16);
        let y0 = hy.saturating_sub(16);
        render_ascii_window(&sim, x0, y0, 32, 32)
    };

    Ok(json_obj(vec![
        ("kind", JsonValue::String("HGCKPT01".to_string())),
        ("file_bytes", JsonValue::Number(bytes.len() as f64)),
        ("width", JsonValue::Number(ckpt.config.width as f64)),
        ("height", JsonValue::Number(ckpt.config.height as f64)),
        ("topology", JsonValue::String(ckpt.config.topology.as_str().to_string())),
        ("mode", JsonValue::String(ckpt.config.mode.as_str().to_string())),
        ("tick", JsonValue::Number(ckpt.tick as f64)),
        ("raw_ticks", JsonValue::Number(ckpt.raw_ticks as f64)),
        ("batched_ticks", JsonValue::Number(ckpt.batched_ticks as f64)),
        ("body_len", JsonValue::Number(ckpt.body_tail_to_head.len() as f64)),
        ("foods_eaten", JsonValue::Number(ckpt.foods_eaten as f64)),
        (
            "terminal",
            match ckpt.terminal {
                Some(t) => JsonValue::String(t.as_str().to_string()),
                None => JsonValue::Null,
            },
        ),
        ("digest_hex", JsonValue::String(format!("{:016x}", ckpt.digest_u64))),
        ("ascii_preview", JsonValue::String(preview)),
    ]))
}

pub fn inspect_delta_file(path: &Path) -> Result<JsonValue, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    let seg = DeltaTraceSegment::decode_bytes(&bytes)?;
    let prefix: String = seg.actions.iter().take(64).map(|d| d.short_char()).collect();
    Ok(json_obj(vec![
        ("kind", JsonValue::String("HGDELT01".to_string())),
        ("file_bytes", JsonValue::Number(bytes.len() as f64)),
        ("start_tick", JsonValue::Number(seg.start_tick as f64)),
        ("action_count", JsonValue::Number(seg.actions.tick_count as f64)),
        ("start_digest_hex", JsonValue::String(format!("{:016x}", seg.start_digest))),
        ("end_digest_hex", JsonValue::String(format!("{:016x}", seg.end_digest))),
        ("actions_preview", JsonValue::String(prefix)),
    ]))
}

pub fn render_ascii_window(sim: &DenseSim, x0: u32, y0: u32, vw: u32, vh: u32) -> String {
    let w = sim.config.width;
    let h = sim.config.height;
    let x1 = (x0 + vw).min(w);
    let y1 = (y0 + vh).min(h);
    let mut out = String::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let k = sim.occ.kind(y * w + x);
            let ch = match k {
                CellKind::Empty => '.',
                CellKind::Body => 'o',
                CellKind::Head => '@',
                CellKind::Tail => 't',
                CellKind::Food => '*',
                CellKind::Obstacle => '#',
                CellKind::Pickup => '+',
                CellKind::Hazard => 'X',
            };
            out.push(ch);
        }
        out.push('\n');
    }
    out
}
