//! Bounded ring-buffered simulation event recorder for audit diagnostics.

use crate::coords::Dir;
use crate::engine::StepOutcome;
use crate::spec::TerminalReason;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    FoodEaten,
    PickupEaten,
    TurnMade,
    BatchSkipped,
    TerminalReached,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimEvent {
    pub tick: u64,
    pub kind: EventKind,
    pub dir: Dir,
    pub x: i64,
    pub y: i64,
    pub aux: u64,
    pub terminal: Option<TerminalReason>,
}

#[derive(Debug, Clone)]
pub struct BoundedEventRing {
    buf: Vec<SimEvent>,
    cap: usize,
    total_recorded: u64,
}

impl BoundedEventRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity.min(4096)),
            cap: capacity.max(16),
            total_recorded: 0,
        }
    }

    pub fn push(&mut self, ev: SimEvent) {
        self.total_recorded += 1;
        if self.buf.len() >= self.cap {
            self.buf.remove(0);
        }
        self.buf.push(ev);
    }

    pub fn record_step(&mut self, out: &StepOutcome, prev_dir: Dir) {
        if out.batch_steps > 1 {
            self.push(SimEvent {
                tick: out.tick,
                kind: EventKind::BatchSkipped,
                dir: out.dir,
                x: out.next_head.x,
                y: out.next_head.y,
                aux: out.batch_steps,
                terminal: None,
            });
        }
        if out.dir != prev_dir {
            self.push(SimEvent {
                tick: out.tick,
                kind: EventKind::TurnMade,
                dir: out.dir,
                x: out.next_head.x,
                y: out.next_head.y,
                aux: 0,
                terminal: None,
            });
        }
        if out.ate_food {
            self.push(SimEvent {
                tick: out.tick,
                kind: EventKind::FoodEaten,
                dir: out.dir,
                x: out.next_head.x,
                y: out.next_head.y,
                aux: 1,
                terminal: None,
            });
        }
        if out.ate_pickup {
            self.push(SimEvent {
                tick: out.tick,
                kind: EventKind::PickupEaten,
                dir: out.dir,
                x: out.next_head.x,
                y: out.next_head.y,
                aux: 1,
                terminal: None,
            });
        }
        if let Some(term) = out.terminal {
            self.push(SimEvent {
                tick: out.tick,
                kind: EventKind::TerminalReached,
                dir: out.dir,
                x: out.next_head.x,
                y: out.next_head.y,
                aux: 0,
                terminal: Some(term),
            });
        }
    }

    pub fn events(&self) -> &[SimEvent] {
        &self.buf
    }

    pub fn total_recorded(&self) -> u64 {
        self.total_recorded
    }
}
