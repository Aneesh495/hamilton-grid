//! Exports deterministic golden simulation vectors so the TypeScript browser engine
//! can be cross-verified bit-for-bit against the Rust reference implementation.

use hg_core::{DenseSim, Dir, RngKind, SimConfig};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use std::path::Path;

pub fn export_golden_vectors(out_path: &Path) -> Result<(), String> {
    let cycle = CycleTable::build(16, 16, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let (ib, id) = cycle.aligned_initial_body(3);
    let mut cfg = SimConfig::standard_board(16, 16, 20261213);
    cfg.rng_kind = RngKind::Xoroshiro256PlusPlus;
    let mut sim = DenseSim::with_initial_body(cfg, &ib, id, true).map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();

    let mut steps = Vec::new();
    for _ in 0..400 {
        if sim.terminal.is_some() {
            break;
        }
        let dec = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg);
        let out = sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
        steps.push(json_obj(vec![
            ("tick", JsonValue::Number(out.tick as f64)),
            ("dir", JsonValue::String(out.dir.short_char().to_string())),
            ("head_x", JsonValue::Number(out.next_head.x as f64)),
            ("head_y", JsonValue::Number(out.next_head.y as f64)),
            ("ate_food", JsonValue::Bool(out.ate_food)),
            ("len", JsonValue::Number(sim.body.len() as f64)),
            (
                "food",
                match sim.food_cell {
                    Some(c) => {
                        let gp = hg_core::GridPos::from_index(c, 16);
                        JsonValue::Array(vec![
                            JsonValue::Number(gp.x as f64),
                            JsonValue::Number(gp.y as f64),
                        ])
                    }
                    None => JsonValue::Null,
                },
            ),
        ]));
    }

    // Also include a manual 8x8 same-tick tail vacate sequence
    let mut cfg8 = SimConfig::no_growth_board(8, 8, 99, 0);
    cfg8.non_growth_pickup_count = 0;
    let mut sim8 = DenseSim::with_initial_body(cfg8, &[0, 1, 9, 8], Dir::Left, false)
        .map_err(|e| format!("{}", e))?;
    let out8 = sim8.step(Dir::Up);

    let payload = json_obj(vec![
        ("spec", JsonValue::String(hg_core::SIM_SPEC_TAG.to_string())),
        ("board_width", JsonValue::Number(16.0)),
        ("board_height", JsonValue::Number(16.0)),
        ("seed", JsonValue::Number(20261213.0)),
        ("steps", JsonValue::Array(steps)),
        (
            "tail_vacate_fixture",
            json_obj(vec![
                ("head_x", JsonValue::Number(out8.next_head.x as f64)),
                ("head_y", JsonValue::Number(out8.next_head.y as f64)),
                (
                    "terminal",
                    match out8.terminal {
                        Some(t) => JsonValue::String(t.as_str().to_string()),
                        None => JsonValue::Null,
                    },
                ),
            ]),
        ),
    ]);
    write_atomic_bytes(out_path, payload.to_pretty_string().as_bytes())
}
