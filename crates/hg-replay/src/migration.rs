//! Controlled schema migration and validation for legacy/JSON checkpoint records
//! and evidence manifests into SimSpecV1.

use crate::format::CheckpointData;
use crate::json::{json_obj, JsonValue};
use hg_core::{
    Dir, GameMode, ObstaclePreset, ReversalPolicy, RngKind, SimConfig, SpawnRule, TailVacateRule,
    TopologyKind, WorldPos, SIM_SPEC_VERSION,
};

#[derive(Debug, Clone)]
pub struct MigrationReport {
    pub source_version: u32,
    pub target_version: u32,
    pub migrated_fields: Vec<String>,
    pub valid_after_migration: bool,
}

/// Migrates a legacy JSON checkpoint object (`spec_version` 0 or 1) into a validated
/// `CheckpointData` conforming to `SimSpecV1`, reporting every upgraded default field.
pub fn migrate_json_checkpoint_v0_to_v1(val: &JsonValue) -> Result<(CheckpointData, MigrationReport), String> {
    let source_version = val.get("spec_version").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    if source_version > SIM_SPEC_VERSION {
        return Err(format!(
            "cannot downgrade future checkpoint version {} > {}",
            source_version, SIM_SPEC_VERSION
        ));
    }

    let mut migrated = Vec::new();
    let width = val
        .get("width")
        .and_then(|v| v.as_u64())
        .ok_or("checkpoint missing width")? as u32;
    let height = val
        .get("height")
        .and_then(|v| v.as_u64())
        .ok_or("checkpoint missing height")? as u32;

    let topology = match val.get("topology").and_then(|v| v.as_str()) {
        Some(s) => TopologyKind::from_str(s).map_err(|e| format!("{}", e))?,
        None => {
            migrated.push("topology=bounded_wall".to_string());
            TopologyKind::BoundedWall
        }
    };
    let mode = match val.get("mode").and_then(|v| v.as_str()) {
        Some(s) => GameMode::from_str(s).map_err(|e| format!("{}", e))?,
        None => {
            migrated.push("mode=finite_standard".to_string());
            GameMode::FiniteStandard
        }
    };
    let rng_kind = match val.get("rng_kind").and_then(|v| v.as_str()) {
        Some(s) => RngKind::from_str(s).map_err(|e| format!("{}", e))?,
        None => {
            migrated.push("rng_kind=splitmix64".to_string());
            RngKind::SplitMix64
        }
    };
    let seed = val.get("seed").and_then(|v| v.as_u64()).unwrap_or_else(|| {
        migrated.push("seed=1".to_string());
        1
    });

    let body_arr = val
        .get("body_tail_to_head")
        .and_then(|v| v.as_arr())
        .ok_or("checkpoint missing body_tail_to_head")?;
    let mut body = Vec::with_capacity(body_arr.len());
    for item in body_arr {
        let pair = item.as_arr().ok_or("body coordinate must be [x,y]")?;
        if pair.len() != 2 {
            return Err("body coordinate length != 2".to_string());
        }
        let x = pair[0].as_i64().ok_or("invalid x")?;
        let y = pair[1].as_i64().ok_or("invalid y")?;
        body.push(WorldPos::new(x, y));
    }
    if body.is_empty() {
        return Err("migrated body cannot be empty".to_string());
    }

    let food = match val.get("food") {
        Some(JsonValue::Array(pair)) if pair.len() == 2 => {
            Some(WorldPos::new(pair[0].as_i64().unwrap_or(0), pair[1].as_i64().unwrap_or(0)))
        }
        _ => None,
    };

    let cfg = SimConfig {
        spec_version: SIM_SPEC_VERSION,
        width,
        height,
        topology,
        mode,
        tail_rule: TailVacateRule::VacateBeforeCollision,
        reversal_policy: ReversalPolicy::RejectReverseWhenLenGt1,
        rng_kind,
        spawn_rule: SpawnRule::UniformFreeCell,
        seed,
        initial_length: body.len() as u32,
        growth_per_food: if mode.grows_on_food() { 1 } else { 0 },
        obstacle_preset: ObstaclePreset::None,
        obstacle_density_bps: 0,
        non_growth_pickup_count: 0,
        hazard_token_count: 0,
        max_ticks: None,
        chunk_lru_cap: 256,
    };
    cfg.validate().map_err(|e| format!("{}", e))?;

    let ckpt = CheckpointData {
        config: cfg,
        tick: val.get("tick").and_then(|v| v.as_u64()).unwrap_or(0),
        raw_ticks: val.get("raw_ticks").and_then(|v| v.as_u64()).unwrap_or(0),
        batched_ticks: val.get("batched_ticks").and_then(|v| v.as_u64()).unwrap_or(0),
        current_dir: val
            .get("dir")
            .and_then(|v| v.as_str())
            .and_then(|s| s.chars().next())
            .and_then(Dir::from_char)
            .unwrap_or(Dir::Right),
        pending_growth: val.get("pending_growth").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        score: val.get("score").and_then(|v| v.as_u64()).unwrap_or(0),
        foods_eaten: val.get("foods_eaten").and_then(|v| v.as_u64()).unwrap_or(0),
        pickups_eaten: 0,
        turns: 0,
        resets: 0,
        terminal: None,
        rng_words: [seed, 0, 0, 0],
        food,
        body_tail_to_head: body,
        obstacles: Vec::new(),
        pickups: Vec::new(),
        hazards: Vec::new(),
        free_pool_cells: Vec::new(),
        digest_u64: 0,
    };
    let mut restored = ckpt.restore_dense(false)?;
    let canonical = CheckpointData::from_dense(&restored);
    restored.tick = canonical.tick;

    Ok((
        canonical,
        MigrationReport {
            source_version,
            target_version: SIM_SPEC_VERSION,
            migrated_fields: migrated,
            valid_after_migration: true,
        },
    ))
}

pub fn migration_report_to_json(rep: &MigrationReport) -> JsonValue {
    json_obj(vec![
        ("source_version", JsonValue::Number(rep.source_version as f64)),
        ("target_version", JsonValue::Number(rep.target_version as f64)),
        (
            "migrated_fields",
            JsonValue::Array(
                rep.migrated_fields
                    .iter()
                    .map(|s| JsonValue::String(s.clone()))
                    .collect(),
            ),
        ),
        (
            "valid_after_migration",
            JsonValue::Bool(rep.valid_after_migration),
        ),
    ])
}
