//! Native browser-bridge crate providing `HGTILE01` dirty-tile streaming,
//! replay scrubbing, OpenMetrics telemetry, and topology lab API helpers.

pub mod metrics_prom;
pub mod replay_streamer;
pub mod tile_session;

pub use metrics_prom::{handle_arena_probe, handle_topology_lab_query, render_openmetrics_text};
pub use replay_streamer::ReplayScrubber;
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
    }
}
