//! Empirical hazard-avoidance and patrol-survivability study across varying
//! corridor widths, hazard counts, and snake lengths in no-growth safety mode.

use hg_cycle::prove_token_avoid_corridor_viability;
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct HazardAvoidanceTrial {
    pub width: u32,
    pub height: u32,
    pub snake_len: u32,
    pub hazard_count: usize,
    pub safe_cycle_len: usize,
    pub ticks_executed: u64,
    pub deaths: u64,
    pub viable: bool,
}

impl HazardAvoidanceTrial {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("snake_len", JsonValue::Number(self.snake_len as f64)),
            ("hazard_count", JsonValue::Number(self.hazard_count as f64)),
            ("safe_cycle_len", JsonValue::Number(self.safe_cycle_len as f64)),
            (
                "ticks_executed",
                JsonValue::Number(self.ticks_executed as f64),
            ),
            ("deaths", JsonValue::Number(self.deaths as f64)),
            ("viable", JsonValue::Bool(self.viable)),
        ])
    }
}

pub fn run_hazard_avoidance_study(seed: u64) -> Result<Vec<HazardAvoidanceTrial>, String> {
    let configs = [
        (16u32, 16u32, 6u32, 8u32, 4_000u64),
        (16, 16, 12, 14, 4_000),
        (24, 24, 10, 20, 5_000),
        (24, 24, 20, 32, 5_000),
        (32, 32, 16, 48, 6_000),
    ];

    let mut trials = Vec::with_capacity(configs.len());
    for (idx, (w, h, len, haz, ticks)) in configs.into_iter().enumerate() {
        let proof = prove_token_avoid_corridor_viability(
            w,
            h,
            len,
            haz,
            seed.wrapping_add((idx as u64) * 31),
            ticks,
        )?;
        trials.push(HazardAvoidanceTrial {
            width: w,
            height: h,
            snake_len: len,
            hazard_count: proof.hazard_count,
            safe_cycle_len: proof.safe_cycle_len,
            ticks_executed: proof.horizon_tested,
            deaths: proof.deaths_observed,
            viable: proof.viable,
        });
    }
    Ok(trials)
}
