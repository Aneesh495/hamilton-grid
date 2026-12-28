//! Separately viable, explicitly constructed hazard-free perimeter route for
//! TotalTokenAvoid. This is a game-only fixed-length cyclic certificate; no
//! reachable-cell count or heuristic path is treated as proof of a closed loop.

use crate::builder::{CyclePattern, CycleTable};
use crate::workload::place_certified_interior_hazards;
use hg_core::{are_adjacent, dir_between_indices, CellKind, DenseSim, DifferentialAuditor,
    Dir, GameMode, GridPos, SimConfig, TopologyKind};

#[derive(Debug, Clone)]
pub struct AvoidanceViabilityProof {
    pub width: u32,
    pub height: u32,
    pub snake_len: u32,
    pub hazard_count: usize,
    pub safe_cycle_len: usize,
    pub horizon_tested: u64,
    pub deaths_observed: u64,
    pub viable: bool,
}

fn perimeter_cells(w: u32, h: u32) -> Result<Vec<u32>, String> {
    if w < 2 || h < 2 || w.checked_mul(h).is_none() {
        return Err("invalid perimeter dimensions".into());
    }
    let mut cells = Vec::new();
    for x in 0..w { cells.push(GridPos::new(x,0).to_index(w)); }
    for y in 1..h { cells.push(GridPos::new(w-1,y).to_index(w)); }
    for x in (0..w-1).rev() { cells.push(GridPos::new(x,h-1).to_index(w)); }
    for y in (1..h-1).rev() { cells.push(GridPos::new(0,y).to_index(w)); }
    Ok(cells)
}

/// Frozen clockwise perimeter with at least four free cells ahead of the
/// contiguous fixed-length body. No hazard, obstacle or collectible is on
/// the route. Revalidate the state before every certified step.
#[derive(Debug, Clone)]
pub struct CertifiedAvoidanceRing {
    width: u32,
    height: u32,
    length: usize,
    cells: Vec<u32>,
}

impl CertifiedAvoidanceRing {
    pub fn certify(sim: &DenseSim) -> Result<Self, String> {
        sim.config.validate().map_err(|e|e.to_string())?;
        let width = sim.config.width;
        let height = sim.config.height;
        let cells = perimeter_cells(width,height)?;
        let unique: std::collections::BTreeSet<_> = cells.iter().copied().collect();
        if unique.len() != cells.len()
            || !cells.windows(2).all(|pair|are_adjacent(pair[0],pair[1],width,height,false))
            || !are_adjacent(*cells.last().unwrap(),cells[0],width,height,false)
        {
            return Err("perimeter is not a simple closed route".into());
        }
        let route = Self {width,height,length:sim.body.len(),cells};
        route.verify_state(sim)?;
        Ok(route)
    }

    pub fn len(&self) -> usize { self.cells.len() }

    /// The body must occupy an oriented contiguous cyclic interval, and
    /// every perimeter cell must still be free of obstacles and tokens.
    fn verify_state(&self, sim: &DenseSim) -> Result<usize,String> {
        if sim.config.width != self.width || sim.config.height != self.height
            || sim.config.topology != TopologyKind::BoundedWall
            || sim.config.mode != GameMode::TotalTokenAvoid
            || sim.config.growth_per_food != 0 || sim.pending_growth != 0
            || sim.terminal.is_some() || sim.body.len() != self.length
            || self.length == 0 || self.length + 4 > self.cells.len()
            || sim.food_cell.is_some() || !sim.pickup_cells.is_empty()
        {
            return Err("state does not satisfy fixed-length avoidance conditions".into());
        }
        if self.cells.iter().any(|&c| matches!(sim.occ.kind(c),
            CellKind::Obstacle | CellKind::Hazard | CellKind::Pickup | CellKind::Food)) {
            return Err("perimeter contains a blocked or token cell".into());
        }
        let body = sim.body.to_vec_tail_to_head();
        let tail = self.cells.iter().position(|&c|c==body[0]).ok_or("tail off perimeter")?;
        if body.iter().enumerate().any(|(i,&c)|c!=self.cells[(tail+i)%self.cells.len()]) {
            return Err("body is not a contiguous clockwise perimeter segment".into());
        }
        if body.len()>1 {
            let prev=body[body.len()-2];
            let head=*body.last().unwrap();
            if dir_between_indices(prev,head,self.width,self.height,false) != Some(sim.current_dir) {
                return Err("direction disagrees with oriented body".into());
            }
        }
        Ok((tail+self.length-1)%self.cells.len())
    }

    pub fn next_dir(&self, sim: &DenseSim) -> Result<Dir,String> {
        let head = self.verify_state(sim)?;
        let next = self.cells[(head+1)%self.cells.len()];
        if sim.occ.kind(next) != CellKind::Empty {
            return Err("next certified perimeter cell is not free".into());
        }
        dir_between_indices(self.cells[head],next,self.width,self.height,false)
            .ok_or("invalid perimeter direction".into())
    }
}

/// Construct the body on the proven route, rather than starting on an
/// unrelated full-board Hamiltonian cycle. Interior placement reuses the
/// deterministic game workload generator.
pub fn build_certified_perimeter_avoid_sim(
    width:u32,height:u32,snake_len:u32,max_tokens:u32,seed:u64,
) -> Result<(DenseSim,CertifiedAvoidanceRing),String> {
    let mut cfg = SimConfig::no_growth_board(width,height,seed,0);
    cfg.mode = GameMode::TotalTokenAvoid;
    cfg.initial_length = snake_len;
    cfg.non_growth_pickup_count = 0;
    cfg.validate().map_err(|e|e.to_string())?;
    let route = perimeter_cells(width,height)?;
    let n = snake_len as usize;
    if n == 0 || n.checked_add(4).map_or(true, |len|len>route.len()) {
        return Err("insufficient perimeter headroom".into());
    }
    let dir = if n>=2 {
        dir_between_indices(route[n-2],route[n-1],width,height,false).ok_or("invalid initial direction")?
    } else {
        dir_between_indices(route[0],route[1],width,height,false).ok_or("invalid initial direction")?
    };
    let mut sim = DenseSim::with_initial_body_empty(cfg,&route[..n],dir,true)
        .map_err(|e|e.to_string())?;
    place_certified_interior_hazards(&mut sim,max_tokens,seed);
    let certificate = CertifiedAvoidanceRing::certify(&sim)?;
    Ok((sim,certificate))
}

/// Prove the closed-route invariant for the supplied layout, then run an
/// actual independently reconciled native horizon. This is not a wall-clock
/// soak or proof of solvability for arbitrary blocked graphs.
pub fn prove_token_avoid_corridor_viability(
    width:u32,height:u32,snake_len:u32,max_tokens:u32,seed:u64,horizon_ticks:u64,
) -> Result<AvoidanceViabilityProof,String> {
    let (mut sim,route) = build_certified_perimeter_avoid_sim(width,height,snake_len,max_tokens,seed)?;
    let hazard_count = sim.hazard_cells.len();
    let mut auditor = DifferentialAuditor::from_dense(&sim).map_err(|e|e.to_string())?;
    let mut deaths = 0;
    for _ in 0..horizon_ticks {
        let dir = route.next_dir(&sim)?;
        let out = auditor.audit_step(&mut sim,dir)?;
        if out.terminal.is_some() { deaths += 1; break; }
    }
    Ok(AvoidanceViabilityProof {
        width,height,snake_len,hazard_count,safe_cycle_len:route.len(),
        horizon_tested:sim.raw_ticks,deaths_observed:deaths,
        viable:deaths==0 && sim.raw_ticks==horizon_ticks && auditor.steps_audited==sim.raw_ticks,
    })
}

pub fn default_certified_avoid_cycle(width:u32,height:u32) -> Result<CycleTable,String> {
    CycleTable::build(width,height,false,CyclePattern::CombHorizontal).map_err(|e|e.to_string())
}

#[cfg(test)]
fn verify_hazard_free_bypass_loop(sim:&DenseSim,_cycle:&CycleTable)->usize {
    CertifiedAvoidanceRing::certify(sim).map_or(0, |route|route.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reachable_tree_is_not_a_closed_avoidance_certificate() {
        let mut cfg = hg_core::SimConfig::no_growth_board(4,4,11,0);
        cfg.mode=hg_core::GameMode::TotalTokenAvoid;
        cfg.initial_length=2;
        cfg.non_growth_pickup_count=0;
        let mut sim=hg_core::DenseSim::with_initial_body_empty(cfg,&[0,1],hg_core::Dir::Right,false).unwrap();
        let free=[0,1,2,3,7,11,15];
        for cell in 0..16 {
            if !free.contains(&cell) {
                sim.occ.place_item(cell,hg_core::CellKind::Hazard);
                sim.hazard_cells.push(cell);
            }
        }
        let cycle=CycleTable::build(4,4,false,CyclePattern::CombHorizontal).unwrap();
        assert_eq!(verify_hazard_free_bypass_loop(&sim,&cycle),0,
            "reachable cells do not establish a closed cycle");
    }

    #[test]
    fn browser_preset_literal_hazard_placement_matches_native() {
        let (sim, route)=build_certified_perimeter_avoid_sim(32,32,10,28,20261213).unwrap();
        assert_eq!(route.len(),124);
        assert_eq!(sim.body.to_vec_tail_to_head(),(0..10).collect::<Vec<_>>());
        assert_eq!(sim.hazard_cells,vec![218,834,578,858,594,590,602,850,454,470,722,90,854,586,202,582,70,846,730,462,74,450,338,466,838,78,82,322]);
    }

    #[test]
    fn certified_perimeter_routes_preserve_fixed_body_and_avoid_all_tokens() {
        for (w,h,len,ticks) in [(8,8,24,1024),(9,7,6,1024),(16,12,32,2048),(64,64,16,8192)] {
            let (mut sim,route)=build_certified_perimeter_avoid_sim(w,h,len,120,71).unwrap();
            assert_eq!(route.len(),2*(w+h) as usize-4);
            let hazards=sim.hazard_cells.clone();
            assert!(sim.pickup_cells.is_empty());
            let mut oracle=DifferentialAuditor::from_dense(&sim).unwrap();
            // Independent coordinate oracle, not the producer's route list.
            let perimeter=(2*(w+h)-4) as usize;
            let literal_at=|position:usize| {
                let i=(position%perimeter) as u32;
                if i<w { i }
                else if i<w+h-1 { (i-w+1)*w+w-1 }
                else if i<2*w+h-2 { (h-1)*w+w-2-(i-(w+h-1)) }
                else { (2*(w+h)-4-i)*w }
            };
            for step in 0..ticks {
                let d=route.next_dir(&sim).unwrap();
                let result=oracle.audit_step(&mut sim,d).unwrap();
                assert_eq!(result.terminal,None);
                assert_eq!(sim.body.len(),len as usize);
                assert_eq!(sim.body.head(),Some(literal_at(len as usize+step)));
                if step%64==0 {
                    assert_eq!(sim.body.to_vec_tail_to_head(),
                        (0..len as usize).map(|offset|literal_at(step+1+offset)).collect::<Vec<_>>());
                }
                assert_eq!(sim.hazard_cells,hazards);
                assert_eq!(sim.score,0);
            }
            assert_eq!(oracle.steps_audited,ticks as u64);
            assert_eq!(sim.raw_ticks,ticks as u64);
            use std::io::Write;
            writeln!(std::io::stderr(),"certified perimeter {}x{} length={} route={} hazards={} raw={} oracle={}",
                w,h,len,route.len(),hazards.len(),sim.raw_ticks,oracle.steps_audited).unwrap();
        }

        let (mut sim,route)=build_certified_perimeter_avoid_sim(8,8,6,1,71).unwrap();
        let head=sim.body.head().unwrap();
        let next=hg_core::step_index(head,route.next_dir(&sim).unwrap(),8,8,false).unwrap();
        sim.occ.place_item(next,CellKind::Obstacle);
        assert!(route.next_dir(&sim).is_err());
        assert!(CertifiedAvoidanceRing::certify(&sim).is_err());

        assert!(build_certified_perimeter_avoid_sim(8,8,25,0,71).is_err());
        assert!(build_certified_perimeter_avoid_sim(u32::MAX,2,2,0,71).is_err());
        let mut cfg=SimConfig::no_growth_board(8,8,71,0);
        cfg.mode=GameMode::TotalTokenAvoid;
        cfg.non_growth_pickup_count=0;
        let reverse=DenseSim::with_initial_body_empty(cfg,&[2,1,0],Dir::Left,false).unwrap();
        assert!(CertifiedAvoidanceRing::certify(&reverse).is_err());
    }
}
