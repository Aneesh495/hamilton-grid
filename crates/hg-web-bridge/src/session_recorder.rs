//! Bounded live session recorder capturing compressed `HGSTRM01` tile frames
//! with instant tick seeking and diagnostic container export.

use hg_core::{DenseOccupancy, SpatialMipmapPyramid};
use hg_replay::{json_obj, IndexedTileRecording, JsonValue, TileStreamFrame};

pub struct LiveSessionRecorder {
    max_frames: usize,
    recording: IndexedTileRecording,
    frames_dropped: u64,
}

impl LiveSessionRecorder {
    pub fn new(max_frames: usize) -> Self {
        Self {
            max_frames: max_frames.max(8),
            recording: IndexedTileRecording::new(),
            frames_dropped: 0,
        }
    }

    pub fn capture_if_budgeted(
        &mut self,
        tick: u64,
        length: u32,
        occ: &DenseOccupancy,
        pyramid: &mut SpatialMipmapPyramid,
        include_l2: bool,
    ) {
        if self.recording.frame_count() >= self.max_frames {
            self.frames_dropped += 1;
            return;
        }
        let frame = TileStreamFrame::from_dirty(tick, length, occ, pyramid, 12, include_l2);
        self.recording.push_frame(&frame);
    }

    pub fn seek_tick(&self, target_tick: u64) -> Result<Option<JsonValue>, String> {
        let found = self.recording.seek_at_or_before_tick(target_tick)?;
        Ok(found.map(|f| {
            json_obj(vec![
                ("tick", JsonValue::Number(f.tick as f64)),
                ("length", JsonValue::Number(f.length as f64)),
                ("patch_count", JsonValue::Number(f.patches.len() as f64)),
                ("has_l2_mipmap", JsonValue::Bool(f.l2_kinds.is_some())),
            ])
        }))
    }

    pub fn export_container_bytes(&self) -> Vec<u8> {
        self.recording.encode_container()
    }

    pub fn stats_json(&self) -> JsonValue {
        json_obj(vec![
            (
                "frames_captured",
                JsonValue::Number(self.recording.frame_count() as f64),
            ),
            (
                "payload_bytes",
                JsonValue::Number(self.recording.payload_blob.len() as f64),
            ),
            (
                "frames_dropped",
                JsonValue::Number(self.frames_dropped as f64),
            ),
            ("max_frames", JsonValue::Number(self.max_frames as f64)),
        ])
    }
}
