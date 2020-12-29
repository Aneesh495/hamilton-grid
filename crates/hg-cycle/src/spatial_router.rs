//! Hierarchical super-block rank profiler partitioning large certified cycles
//! into spatial blocks to measure locality, cross-block edge cuts, and jump envelopes.

use crate::builder::CycleTable;
use hg_core::GridPos;

#[derive(Debug, Clone)]
pub struct BlockLocalityStats {
    pub block_size: u32,
    pub blocks_x: u32,
    pub blocks_y: u32,
    pub cross_block_edges: usize,
    pub intra_block_edges: usize,
    pub locality_ratio: f64,
    pub min_rank_span_per_block: u32,
    pub max_rank_span_per_block: u32,
}

pub fn analyze_block_locality(table: &CycleTable, block_size: u32) -> BlockLocalityStats {
    let bs = block_size.max(2);
    let w = table.width;
    let h = table.height;
    let n = table.len();
    let blocks_x = w.div_ceil(bs);
    let blocks_y = h.div_ceil(bs);
    let num_blocks = (blocks_x as usize) * (blocks_y as usize);

    let mut min_r = vec![u32::MAX; num_blocks];
    let mut max_r = vec![0u32; num_blocks];
    let mut cross_block_edges = 0usize;
    let mut intra_block_edges = 0usize;

    for r in 0..n {
        let u = table.cycle[r];
        let v = table.cycle[(r + 1) % n];
        let pu = GridPos::from_index(u, w);
        let pv = GridPos::from_index(v, w);
        let bu = ((pu.y / bs) * blocks_x + (pu.x / bs)) as usize;
        let bv = ((pv.y / bs) * blocks_x + (pv.x / bs)) as usize;
        if bu == bv {
            intra_block_edges += 1;
        } else {
            cross_block_edges += 1;
        }
        let ru = r as u32;
        if ru < min_r[bu] {
            min_r[bu] = ru;
        }
        if ru > max_r[bu] {
            max_r[bu] = ru;
        }
    }

    let mut min_span = u32::MAX;
    let mut max_span = 0u32;
    for b in 0..num_blocks {
        if min_r[b] <= max_r[b] {
            let span = max_r[b] - min_r[b] + 1;
            min_span = min_span.min(span);
            max_span = max_span.max(span);
        }
    }
    if min_span == u32::MAX {
        min_span = 0;
    }

    BlockLocalityStats {
        block_size: bs,
        blocks_x,
        blocks_y,
        cross_block_edges,
        intra_block_edges,
        locality_ratio: if n > 0 {
            intra_block_edges as f64 / n as f64
        } else {
            0.0
        },
        min_rank_span_per_block: min_span,
        max_rank_span_per_block: max_span,
    }
}

/// Computes an admissible Manhattan distance heuristic lower bound to target along blocked corridors,
/// accounting for toroidal wrap-around shortest axis delta when `wrap == true`.
#[inline]
pub fn torus_aware_manhattan(a: u32, b: u32, w: u32, h: u32, wrap: bool) -> u32 {
    let pa = GridPos::from_index(a, w);
    let pb = GridPos::from_index(b, w);
    let dx = pa.x.abs_diff(pb.x);
    let dy = pa.y.abs_diff(pb.y);
    if wrap {
        dx.min(w - dx) + dy.min(h - dy)
    } else {
        dx + dy
    }
}
