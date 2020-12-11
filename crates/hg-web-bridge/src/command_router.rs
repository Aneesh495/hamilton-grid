//! Typed WebSocket/REST command router exposing live simulation stepping,
//! HGBITP01 binary bitplane export, 2x2 plaquette turn optimization, and arena duels.

use crate::tile_session::StreamSession;
use hg_arena::{run_competitive_duel, sample_biome_census};
use hg_core::encode_occupancy_bitplane;
use hg_cycle::optimize_cycle_turns;
use hg_replay::{base64_encode, json_obj, JsonValue};

#[derive(Debug, Clone)]
pub enum BridgeCommand {
    Step { steps: u64, ai: bool },
    OptimizeCycleTurns { max_passes: usize },
    EncodeBitplane,
    RunAgentDuel { width: u32, height: u32, seed: u64, max_ticks: u64 },
    BiomeCensus { seed: u64, radius: i32 },
    Summary,
}

impl BridgeCommand {
    pub fn parse_json(val: &JsonValue) -> Result<Self, String> {
        let cmd = val
            .get("cmd")
            .and_then(|v| v.as_str())
            .ok_or("missing 'cmd' field")?;
        match cmd {
            "step" => Ok(Self::Step {
                steps: val.get("steps").and_then(|v| v.as_u64()).unwrap_or(1).min(200_000),
                ai: val.get("ai").and_then(|v| v.as_bool()).unwrap_or(true),
            }),
            "optimize_turns" => Ok(Self::OptimizeCycleTurns {
                max_passes: val
                    .get("max_passes")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(3)
                    .min(8) as usize,
            }),
            "encode_bitplane" => Ok(Self::EncodeBitplane),
            "duel" => Ok(Self::RunAgentDuel {
                width: val.get("width").and_then(|v| v.as_u64()).unwrap_or(16).clamp(8, 64) as u32,
                height: val.get("height").and_then(|v| v.as_u64()).unwrap_or(16).clamp(8, 64) as u32,
                seed: val.get("seed").and_then(|v| v.as_u64()).unwrap_or(20261213),
                max_ticks: val.get("max_ticks").and_then(|v| v.as_u64()).unwrap_or(800).min(10_000),
            }),
            "biome_census" => Ok(Self::BiomeCensus {
                seed: val.get("seed").and_then(|v| v.as_u64()).unwrap_or(20261213),
                radius: val.get("radius").and_then(|v| v.as_u64()).unwrap_or(3).min(8) as i32,
            }),
            "summary" => Ok(Self::Summary),
            other => Err(format!("unknown bridge command: {}", other)),
        }
    }
}

pub fn dispatch_bridge_command(
    session: &mut StreamSession,
    cmd: BridgeCommand,
) -> Result<JsonValue, String> {
    match cmd {
        BridgeCommand::Step { steps, ai } => {
            let _ = session.advance_and_encode_tile_frame(steps, if ai { 8 } else { 0 }, false);
            Ok(session.summary_json())
        }
        BridgeCommand::OptimizeCycleTurns { max_passes } => {
            let (opt, rep) = optimize_cycle_turns(&session.cycle, max_passes)
                .map_err(|e| format!("{:?}", e))?;
            session.cycle = opt;
            Ok(json_obj(vec![
                ("ok", JsonValue::Bool(true)),
                ("initial_turns", JsonValue::Number(rep.initial_turns as f64)),
                ("final_turns", JsonValue::Number(rep.final_turns as f64)),
                ("turns_reduced", JsonValue::Number(rep.turns_reduced as f64)),
                ("reduction_pct", JsonValue::Number(rep.reduction_pct)),
                ("flips_accepted", JsonValue::Number(rep.flips_accepted as f64)),
                ("elapsed_ms", JsonValue::Number(rep.elapsed_ms)),
            ]))
        }
        BridgeCommand::EncodeBitplane => {
            let (bytes, stats) = encode_occupancy_bitplane(&session.sim.occ);
            let b64 = if bytes.len() <= 65_536 {
                base64_encode(&bytes)
            } else {
                base64_encode(&bytes[..4096])
            };
            Ok(json_obj(vec![
                ("format", JsonValue::String("HGBITP01".to_string())),
                ("width", JsonValue::Number(stats.width as f64)),
                ("height", JsonValue::Number(stats.height as f64)),
                ("raw_bytes", JsonValue::Number(stats.raw_bytes as f64)),
                ("packed_bytes", JsonValue::Number(stats.packed_bytes as f64)),
                (
                    "uniform_tiles_elided",
                    JsonValue::Number(stats.uniform_tiles_elided as f64),
                ),
                (
                    "detailed_tiles",
                    JsonValue::Number(stats.detailed_tiles as f64),
                ),
                (
                    "compression_ratio",
                    JsonValue::Number(stats.compression_ratio),
                ),
                ("payload_b64_prefix", JsonValue::String(b64)),
            ]))
        }
        BridgeCommand::RunAgentDuel {
            width,
            height,
            seed,
            max_ticks,
        } => {
            let rep = run_competitive_duel(width, height, seed, max_ticks)?;
            Ok(rep.to_json())
        }
        BridgeCommand::BiomeCensus { seed, radius } => {
            let rows = sample_biome_census(seed, radius);
            Ok(json_obj(vec![
                ("seed", JsonValue::Number(seed as f64)),
                ("radius_chunks", JsonValue::Number(radius as f64)),
                (
                    "biomes",
                    JsonValue::Array(rows.iter().map(|r| r.to_json()).collect()),
                ),
            ]))
        }
        BridgeCommand::Summary => Ok(session.summary_json()),
    }
}
