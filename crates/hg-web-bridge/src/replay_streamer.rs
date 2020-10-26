//! Replay scrubber and frame-cursor engine for stepping forward and seeking
//! inside saved `HGCKPT01` + `HGDELT01` dense tail-traffic recordings.

use hg_core::{DenseSim, Dir, GridPos};
use hg_replay::{json_obj, CheckpointData, DeltaTraceSegment, JsonValue};

#[derive(Debug, Clone)]
pub struct ReplayScrubber {
    pub initial_ckpt: CheckpointData,
    pub actions: Vec<Dir>,
    pub current_sim: DenseSim,
    pub cursor: usize,
}

impl ReplayScrubber {
    pub fn from_parts(ckpt: CheckpointData, delta: &DeltaTraceSegment) -> Result<Self, String> {
        let sim = ckpt.restore_dense(true)?;
        let actions: Vec<Dir> = delta.actions.iter().collect();
        Ok(Self {
            initial_ckpt: ckpt,
            actions,
            current_sim: sim,
            cursor: 0,
        })
    }

    pub fn seek(&mut self, target_offset: usize) -> Result<(), String> {
        let clamped = target_offset.min(self.actions.len());
        if clamped < self.cursor {
            self.current_sim = self.initial_ckpt.restore_dense(true)?;
            self.cursor = 0;
        }
        while self.cursor < clamped {
            let d = self.actions[self.cursor];
            self.current_sim.step(d);
            self.cursor += 1;
        }
        Ok(())
    }

    pub fn step_forward(&mut self, count: usize) -> usize {
        let mut stepped = 0usize;
        while stepped < count && self.cursor < self.actions.len() {
            let d = self.actions[self.cursor];
            self.current_sim.step(d);
            self.cursor += 1;
            stepped += 1;
        }
        stepped
    }

    pub fn status_json(&self) -> JsonValue {
        let w = self.current_sim.config.width;
        let head = self
            .current_sim
            .body
            .head()
            .map(|c| GridPos::from_index(c, w))
            .unwrap_or(GridPos::new(0, 0));
        json_obj(vec![
            ("cursor", JsonValue::Number(self.cursor as f64)),
            ("total_actions", JsonValue::Number(self.actions.len() as f64)),
            ("tick", JsonValue::Number(self.current_sim.tick as f64)),
            ("length", JsonValue::Number(self.current_sim.body.len() as f64)),
            ("head_x", JsonValue::Number(head.x as f64)),
            ("head_y", JsonValue::Number(head.y as f64)),
            (
                "terminal",
                match self.current_sim.terminal {
                    Some(t) => JsonValue::String(t.as_str().to_string()),
                    None => JsonValue::Null,
                },
            ),
        ])
    }
}
