//! Native browser-bridge crate providing `HGTILE01` dirty-tile streaming,
//! replay scrubbing, OpenMetrics telemetry, and topology lab API helpers.

pub mod arena_stream;
pub mod command_router;
pub mod metrics_prom;
pub mod prom_alerts;
pub mod replay_streamer;
pub mod session_recorder;
pub mod tile_session;

pub use arena_stream::{sample_arena_viewport, ArenaViewportSlice};
pub use command_router::{dispatch_bridge_command, BridgeCommand};
pub use metrics_prom::{handle_arena_probe, handle_topology_lab_query, render_openmetrics_text};
pub use prom_alerts::{evaluate_session_slo, HealthSloEvaluation};
pub use replay_streamer::ReplayScrubber;
pub use session_recorder::LiveSessionRecorder;
pub use tile_session::{StreamSession, ViewportRect};

#[cfg(test)]
mod tests {
    use super::*;
    use hg_core::{DenseSim, SimConfig};
    use hg_cycle::{CyclePattern, CycleTable};
    use hg_replay::{CheckpointData, DeltaTraceSegment, PackedActions, TileStreamFrame};

    #[test]
    fn test_stream_session_scrubber_and_openmetrics() {
        let cyc = CycleTable::build(32, 32, false, CyclePattern::CombHorizontal).unwrap();
        let (ib, id) = cyc.aligned_initial_body(3);
        let sim = DenseSim::with_initial_body(SimConfig::standard_board(32, 32, 7), &ib, id, true)
            .unwrap();
        let mut sess = StreamSession::new("test_sess", sim.clone(), cyc);
        let bytes = sess.advance_and_encode_tile_frame(20, 8, true);
        let dec = TileStreamFrame::decode_bytes(&bytes).unwrap();
        assert_eq!(dec.tick, 20);
        let om = render_openmetrics_text(&sess);
        assert!(om.contains("hg_sim_tick 20"));

        let ckpt = CheckpointData::from_dense(&sim);
        let actions = PackedActions::from_dirs(&[hg_core::Dir::Right; 10]);
        let seg = DeltaTraceSegment {
            start_tick: 0,
            start_digest: sim.fast_digest(),
            end_digest: 0,
            actions,
        };
        let mut scrub = ReplayScrubber::from_parts(ckpt, &seg).unwrap();
        assert_eq!(scrub.step_forward(6), 6);
        scrub.seek(2).unwrap();
        assert_eq!(scrub.cursor, 2);

        let topo = handle_topology_lab_query(8, 8, false, Some(2), Some(2));
        assert_eq!(topo.get("repaired_2x2_cycle_len").and_then(|v| v.as_u64()), Some(60));

        let duel_res = dispatch_bridge_command(
            &mut sess,
            BridgeCommand::RunAgentDuel {
                width: 12,
                height: 12,
                seed: 2026,
                max_ticks: 300,
            },
        )
        .unwrap();
        assert!(duel_res.get("total_ticks").and_then(|v| v.as_u64()).unwrap_or(0) > 5);

        let bp = dispatch_bridge_command(&mut sess, BridgeCommand::EncodeBitplane).unwrap();
        assert_eq!(bp.get("format").and_then(|v| v.as_str()), Some("HGBITP01"));

        let mut rec = LiveSessionRecorder::new(16);
        let mut pyr = hg_core::SpatialMipmapPyramid::new(32, 32);
        rec.capture_if_budgeted(sess.sim.tick, sess.sim.body.len() as u32, &sess.sim.occ, &mut pyr, true);
        assert!(rec.seek_tick(sess.sim.tick).unwrap().is_some());

        let vs = sample_arena_viewport(2026, hg_core::WorldPos::new(128, -96), 24, 24);
        assert_eq!(vs.width, 24);

        let slo = evaluate_session_slo(&sess, 64 * 1024 * 1024);
        assert_eq!(slo.status, "healthy");
        assert!(slo.zero_resets_ok && slo.memory_budget_ok);
    }
}
