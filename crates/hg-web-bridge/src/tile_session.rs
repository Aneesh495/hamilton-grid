//! Per-session viewport frustum subscription and bounded dirty-tile / mipmap
//! binary streamer (`HGTILE01`) for native 1000x1000 browser connections.

use hg_core::{DenseSim, GridPos, SpatialMipmapPyramid};
use hg_cycle::{choose_certified_shortcut_dir, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, JsonValue, TileStreamFrame};

#[derive(Debug, Clone, Copy)]
pub struct ViewportRect {
    pub x0: u32,
    pub y0: u32,
    pub vw: u32,
    pub vh: u32,
}

impl ViewportRect {
    pub fn clamp(self, grid_w: u32, grid_h: u32) -> Self {
        let vw = self.vw.max(8).min(grid_w);
        let vh = self.vh.max(8).min(grid_h);
        let x0 = self.x0.min(grid_w.saturating_sub(vw));
        let y0 = self.y0.min(grid_h.saturating_sub(vh));
        Self { x0, y0, vw, vh }
    }
}

pub struct StreamSession {
    pub session_id: String,
    pub sim: DenseSim,
    pub cycle: CycleTable,
    pub pyramid: SpatialMipmapPyramid,
    pub shortcut_cfg: ShortcutConfig,
    pub viewport: ViewportRect,
    pub frames_sent: u64,
    pub bytes_sent: u64,
}

impl StreamSession {
    pub fn new(session_id: &str, sim: DenseSim, cycle: CycleTable) -> Self {
        let w = sim.config.width;
        let h = sim.config.height;
        let mut pyramid = SpatialMipmapPyramid::new(w, h);
        pyramid.rebuild_from_occupancy(&sim.occ);
        Self {
            session_id: session_id.to_string(),
            sim,
            cycle,
            pyramid,
            shortcut_cfg: ShortcutConfig::default(),
            viewport: ViewportRect {
                x0: 0,
                y0: 0,
                vw: w.min(128),
                vh: h.min(128),
            },
            frames_sent: 0,
            bytes_sent: 0,
        }
    }

    pub fn advance_and_encode_tile_frame(
        &mut self,
        steps: u64,
        max_tiles: usize,
        include_l2: bool,
    ) -> Vec<u8> {
        for _ in 0..steps {
            if self.sim.terminal.is_some() {
                break;
            }
            let prev_head = self.sim.body.head();
            let prev_tail = self.sim.body.tail();
            let prev_food = self.sim.food_cell;
            let dec = choose_certified_shortcut_dir(&self.sim, &self.cycle, &self.shortcut_cfg);
            self.sim
                .step_with_cycle_ranks(dec.dir, Some(&self.cycle.rank));

            if let Some(ph) = prev_head {
                self.pyramid.mark_cell_dirty(ph);
            }
            if let Some(pt) = prev_tail {
                self.pyramid.mark_cell_dirty(pt);
            }
            if let Some(pf) = prev_food {
                self.pyramid.mark_cell_dirty(pf);
            }
            if let Some(nh) = self.sim.body.head() {
                self.pyramid.mark_cell_dirty(nh);
            }
            if let Some(nf) = self.sim.food_cell {
                self.pyramid.mark_cell_dirty(nf);
            }
        }

        let frame = TileStreamFrame::from_dirty(
            self.sim.tick,
            self.sim.body.len() as u32,
            &self.sim.occ,
            &mut self.pyramid,
            max_tiles,
            include_l2,
        );
        let bytes = frame.encode_bytes();
        self.frames_sent += 1;
        self.bytes_sent += bytes.len() as u64;
        bytes
    }

    pub fn summary_json(&self) -> JsonValue {
        let head = self
            .sim
            .body
            .head()
            .map(|c| GridPos::from_index(c, self.sim.config.width))
            .unwrap_or(GridPos::new(0, 0));
        json_obj(vec![
            ("session_id", JsonValue::String(self.session_id.clone())),
            ("tick", JsonValue::Number(self.sim.tick as f64)),
            ("length", JsonValue::Number(self.sim.body.len() as f64)),
            ("head_x", JsonValue::Number(head.x as f64)),
            ("head_y", JsonValue::Number(head.y as f64)),
            ("frames_sent", JsonValue::Number(self.frames_sent as f64)),
            ("bytes_sent", JsonValue::Number(self.bytes_sent as f64)),
        ])
    }
}
