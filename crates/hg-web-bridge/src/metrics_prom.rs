//! OpenMetrics / Prometheus text exporter and structured JSON telemetry endpoints
//! for live native simulation monitoring.

use crate::tile_session::StreamSession;
use hg_arena::run_infinite_arena_session;
use hg_cycle::{analyze_graph_topology, build_cycle_around_2x2_obstacles};
use hg_replay::{json_obj, JsonValue};

pub fn render_openmetrics_text(session: &StreamSession) -> String {
    let mem = session.sim.memory_accounting();
    format!(
        "# HELP hg_sim_tick Total simulation ticks evaluated\n\
         # TYPE hg_sim_tick counter\n\
         hg_sim_tick {}\n\
         # HELP hg_sim_snake_length Current snake segment length\n\
         # TYPE hg_sim_snake_length gauge\n\
         hg_sim_snake_length {}\n\
         # HELP hg_sim_foods_eaten Total foods consumed\n\
         # TYPE hg_sim_foods_eaten counter\n\
         hg_sim_foods_eaten {}\n\
         # HELP hg_sim_ram_bytes Engine memory footprint in bytes\n\
         # TYPE hg_sim_ram_bytes gauge\n\
         hg_sim_ram_bytes {}\n\
         # HELP hg_stream_frames_sent Tile frames streamed to client\n\
         # TYPE hg_stream_frames_sent counter\n\
         hg_stream_frames_sent {}\n",
        session.sim.tick,
        session.sim.body.len(),
        session.sim.foods_eaten,
        mem.total_bytes() + session.cycle.byte_size() + session.pyramid.byte_size(),
        session.frames_sent
    )
}

pub fn handle_topology_lab_query(
    width: u32,
    height: u32,
    wrap: bool,
    blocked_2x2_x: Option<u32>,
    blocked_2x2_y: Option<u32>,
) -> JsonValue {
    let mut blocked = vec![false; (width as usize) * (height as usize)];
    let mut repaired_cycle_len = None;
    if let (Some(bx), Some(by)) = (blocked_2x2_x, blocked_2x2_y) {
        if let Ok(res) = build_cycle_around_2x2_obstacles(width, height, &[(bx, by)]) {
            blocked = res.blocked_mask;
            if res.valid {
                repaired_cycle_len = Some(res.playable_count);
            }
        }
    }
    let rep = analyze_graph_topology(width, height, wrap, &blocked, Some(0));
    json_obj(vec![
        ("width", JsonValue::Number(width as f64)),
        ("height", JsonValue::Number(height as f64)),
        ("wrap", JsonValue::Bool(wrap)),
        ("playable_vertices", JsonValue::Number(rep.playable_vertices as f64)),
        ("connected_components", JsonValue::Number(rep.connected_components as f64)),
        ("bipartite_even", JsonValue::Number(rep.bipartite_even_count as f64)),
        ("bipartite_odd", JsonValue::Number(rep.bipartite_odd_count as f64)),
        ("articulation_points", JsonValue::Number(rep.articulation_points as f64)),
        ("dead_end_vertices", JsonValue::Number(rep.dead_end_vertices as f64)),
        ("solvability", JsonValue::String(rep.solvability.as_str().to_string())),
        (
            "repaired_2x2_cycle_len",
            match repaired_cycle_len {
                Some(n) => JsonValue::Number(n as f64),
                None => JsonValue::Null,
            },
        ),
    ])
}

pub fn handle_arena_probe(seed: u64, ticks: u64) -> JsonValue {
    let sum = run_infinite_arena_session(seed, ticks.min(20_000), 32);
    json_obj(vec![
        ("ticks_executed", JsonValue::Number(sum.ticks_executed as f64)),
        ("foods_eaten", JsonValue::Number(sum.foods_eaten as f64)),
        ("pickups_eaten", JsonValue::Number(sum.pickups_eaten as f64)),
        ("final_length", JsonValue::Number(sum.final_length as f64)),
        ("peak_resident_bytes", JsonValue::Number(sum.peak_resident_bytes as f64)),
        ("cache_hits", JsonValue::Number(sum.cache_hits as f64)),
        ("chunk_evictions", JsonValue::Number(sum.chunk_evictions as f64)),
    ])
}
