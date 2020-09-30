//! Recursive Hilbert-curve super-grid spanning-tree Hamiltonian cycle constructor.
//! On even-by-even grids (especially power-of-2 sizes like 16x16, 64x64, 256x256,
//! 1024x1024 and general even rectangles), ordering super-cells along a Hilbert-like
//! recursive traversal yields strong multi-scale 2D locality.

use crate::builder::{CycleBuildError, CyclePattern, CycleTable};
use hg_core::GridPos;

pub fn build_hilbert_localized_cycle(width: u32, height: u32) -> Result<CycleTable, CycleBuildError> {
    if width < 2 || height < 2 {
        return Err(CycleBuildError::DimensionsTooSmall { width, height });
    }
    if width % 2 != 0 || height % 2 != 0 {
        return CycleTable::build(width, height, false, CyclePattern::CombHorizontal);
    }
    let sw = (width / 2) as usize;
    let sh = (height / 2) as usize;
    let mut tree_edges = vec![0u8; sw * sh];
    let mut visited = vec![false; sw * sh];

    // Sort all super-cells by recursive Hilbert/Peano order on the enclosing power-of-2 square
    // and connect consecutive reachable neighbors or DFS-bridge via nearest visited neighbor.
    let side = sw.max(sh).next_power_of_two();
    let mut order: Vec<(usize, usize)> = Vec::with_capacity(sw * sh);
    for sy in 0..sh {
        for sx in 0..sw {
            let d = hilbert_d(side, sx, sy);
            order.push((d, sy * sw + sx));
        }
    }
    order.sort_unstable_by_key(|&(d, _)| d);

    // Prim/DFS-like tree following Hilbert rank preference so tree paths hug Hilbert curve
    let mut rank_of = vec![0usize; sw * sh];
    for (r, &(_, idx)) in order.iter().enumerate() {
        rank_of[idx] = r;
    }

    let mut stack = vec![0usize];
    visited[0] = true;
    while let Some(&u) = stack.last() {
        let ux = u % sw;
        let uy = u / sw;
        let mut cands = Vec::with_capacity(4);
        if ux + 1 < sw {
            let v = uy * sw + ux + 1;
            if !visited[v] {
                cands.push((rank_of[v], v));
            }
        }
        if uy + 1 < sh {
            let v = (uy + 1) * sw + ux;
            if !visited[v] {
                cands.push((rank_of[v], v));
            }
        }
        if ux > 0 {
            let v = uy * sw + ux - 1;
            if !visited[v] {
                cands.push((rank_of[v], v));
            }
        }
        if uy > 0 {
            let v = (uy - 1) * sw + ux;
            if !visited[v] {
                cands.push((rank_of[v], v));
            }
        }
        if let Some(&(_, next_v)) = cands.iter().min_by_key(|&&(r, _)| r) {
            connect_super(&mut tree_edges, sw, u, next_v);
            visited[next_v] = true;
            stack.push(next_v);
        } else {
            stack.pop();
        }
    }

    let cycle = walk_dual_contour(width, height, sw, sh, &tree_edges);
    let n = cycle.len();
    let mut rank = vec![u32::MAX; n];
    for (i, &c) in cycle.iter().enumerate() {
        rank[c as usize] = i as u32;
    }
    let mut next_dir = vec![0u8; n];
    for i in 0..n {
        let a = cycle[i];
        let b = cycle[(i + 1) % n];
        if let Some(d) = hg_core::dir_between_indices(a, b, width, height, false) {
            next_dir[a as usize] = d.to_bits();
        }
    }
    let mut prefix_turns = vec![0u64; n + 1];
    for i in 0..n {
        let prev_d = next_dir[cycle[(i + n - 1) % n] as usize];
        let cur_d = next_dir[cycle[i] as usize];
        prefix_turns[i + 1] = prefix_turns[i] + if cur_d != prev_d { 1 } else { 0 };
    }

    Ok(CycleTable {
        width,
        height,
        wrap: false,
        pattern: CyclePattern::BlockQuadItai,
        cycle,
        rank,
        next_dir,
        prefix_turns,
    })
}

fn connect_super(edges: &mut [u8], sw: usize, a: usize, b: usize) {
    let ax = a % sw;
    let ay = a / sw;
    let bx = b % sw;
    let by = b / sw;
    if bx == ax + 1 {
        edges[a] |= 1;
        edges[b] |= 4;
    } else if ax == bx + 1 {
        edges[a] |= 4;
        edges[b] |= 1;
    } else if by == ay + 1 {
        edges[a] |= 2;
        edges[b] |= 8;
    } else if ay == by + 1 {
        edges[a] |= 8;
        edges[b] |= 2;
    }
}

fn walk_dual_contour(
    width: u32,
    height: u32,
    sw: usize,
    sh: usize,
    tree_edges: &[u8],
) -> Vec<u32> {
    let n = (width as usize) * (height as usize);
    let mut cycle = Vec::with_capacity(n);
    let mut cx = 0u32;
    let mut cy = 0u32;
    for _ in 0..n {
        cycle.push(GridPos::new(cx, cy).to_index(width));
        let sx = (cx / 2) as usize;
        let sy = (cy / 2) as usize;
        let edges = tree_edges[sy * sw + sx];
        let is_r = (cx & 1) == 1;
        let is_b = (cy & 1) == 1;
        match (is_r, is_b) {
            (false, false) => {
                if (edges & 8) != 0 && sy > 0 {
                    cy -= 1;
                } else {
                    cx += 1;
                }
            }
            (true, false) => {
                if (edges & 1) != 0 && sx + 1 < sw {
                    cx += 1;
                } else {
                    cy += 1;
                }
            }
            (true, true) => {
                if (edges & 2) != 0 && sy + 1 < sh {
                    cy += 1;
                } else {
                    cx -= 1;
                }
            }
            (false, true) => {
                if (edges & 4) != 0 && sx > 0 {
                    cx -= 1;
                } else {
                    cy -= 1;
                }
            }
        }
    }
    cycle
}

fn hilbert_d(n: usize, mut x: usize, mut y: usize) -> usize {
    let mut d = 0usize;
    let mut s = n / 2;
    while s > 0 {
        let rx = usize::from((x & s) > 0);
        let ry = usize::from((y & s) > 0);
        d += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = n - 1 - x;
                y = n - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    d
}
