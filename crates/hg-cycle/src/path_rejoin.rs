//! Cycle-rejoin planner: determines when an arbitrary non-Hamiltonian or manual
//! snake configuration on an eligible grid already satisfies monotone cyclic order
//! or can safely navigate back into monotone alignment without self-collision.

use crate::builder::CycleTable;
use crate::checker::verify_monotone_body_order;
use hg_core::{step_index, DenseSim, Dir};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejoinStatus {
    AlreadyMonotone,
    RejoinableViaNextMove(Dir),
    NonMonotoneManualState { violation_reason: String },
}

/// Checks whether `sim` is currently in certified monotone order along `cycle`, or if
/// an immediate safe step moves onto a cycle-consistent head continuation when length <= 3.
pub fn check_cycle_alignment_and_rejoin(sim: &DenseSim, cycle: &CycleTable) -> RejoinStatus {
    let body = sim.body.to_vec_tail_to_head();
    if let Err(reason) = verify_monotone_body_order(&body, &cycle.rank, sim.pending_growth) {
        // Check if body has length <= 2 and any non-reverse safe move yields a monotone body
        if body.len() <= 2 {
            let head = *body.last().unwrap();
            let rev = if body.len() == 2 {
                Some(sim.current_dir.opposite())
            } else {
                None
            };
            for d in Dir::ALL {
                if Some(d) == rev {
                    continue;
                }
                if let Some(nc) = step_index(head, d, cycle.width, cycle.height, cycle.wrap) {
                    if !sim.occ.is_obstacle(nc) && !sim.occ.is_snake(nc) {
                        let cand_body = if body.len() == 2 {
                            vec![body[1], nc]
                        } else {
                            vec![nc]
                        };
                        if verify_monotone_body_order(&cand_body, &cycle.rank, sim.pending_growth).is_ok() {
                            return RejoinStatus::RejoinableViaNextMove(d);
                        }
                    }
                }
            }
        }
        return RejoinStatus::NonMonotoneManualState {
            violation_reason: reason,
        };
    }
    RejoinStatus::AlreadyMonotone
}
