//! Word-aligned 64-bit `BitGrid` algebraic operations, row/column Hamming
//! projections, morphological dilation, and connected component segmentation.

use crate::occupancy::BitGrid;
use std::collections::VecDeque;

pub fn bitgrid_union(a: &BitGrid, b: &BitGrid) -> Result<BitGrid, String> {
    if a.len() != b.len() {
        return Err(format!("bitgrid_union len mismatch: {} vs {}", a.len(), b.len()));
    }
    let words: Vec<u64> = a
        .words()
        .iter()
        .zip(b.words().iter())
        .map(|(&x, &y)| x | y)
        .collect();
    Ok(BitGrid::from_words(a.len(), words))
}

pub fn bitgrid_intersect(a: &BitGrid, b: &BitGrid) -> Result<BitGrid, String> {
    if a.len() != b.len() {
        return Err(format!(
            "bitgrid_intersect len mismatch: {} vs {}",
            a.len(),
            b.len()
        ));
    }
    let words: Vec<u64> = a
        .words()
        .iter()
        .zip(b.words().iter())
        .map(|(&x, &y)| x & y)
        .collect();
    Ok(BitGrid::from_words(a.len(), words))
}

pub fn bitgrid_xor(a: &BitGrid, b: &BitGrid) -> Result<BitGrid, String> {
    if a.len() != b.len() {
        return Err(format!("bitgrid_xor len mismatch: {} vs {}", a.len(), b.len()));
    }
    let words: Vec<u64> = a
        .words()
        .iter()
        .zip(b.words().iter())
        .map(|(&x, &y)| x ^ y)
        .collect();
    Ok(BitGrid::from_words(a.len(), words))
}

pub fn bitgrid_difference(a: &BitGrid, b: &BitGrid) -> Result<BitGrid, String> {
    if a.len() != b.len() {
        return Err(format!(
            "bitgrid_difference len mismatch: {} vs {}",
            a.len(),
            b.len()
        ));
    }
    let words: Vec<u64> = a
        .words()
        .iter()
        .zip(b.words().iter())
        .map(|(&x, &y)| x & !y)
        .collect();
    Ok(BitGrid::from_words(a.len(), words))
}

pub fn row_popcount_histogram(grid: &BitGrid, width: u32, height: u32) -> Result<Vec<u32>, String> {
    if (width as u64) * (height as u64) != grid.len() as u64 {
        return Err("dimensions do not match BitGrid length".to_string());
    }
    let mut rows = Vec::with_capacity(height as usize);
    for y in 0..height {
        let mut cnt = 0u32;
        let base = y * width;
        for x in 0..width {
            if grid.get(base + x) {
                cnt += 1;
            }
        }
        rows.push(cnt);
    }
    Ok(rows)
}

pub fn dilate_4_connected(grid: &BitGrid, width: u32, height: u32, wrap: bool) -> Result<BitGrid, String> {
    if (width as u64) * (height as u64) != grid.len() as u64 {
        return Err("dimensions do not match BitGrid length".to_string());
    }
    let mut out = BitGrid::new(grid.len());
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if !grid.get(idx) {
                continue;
            }
            out.set(idx);
            let nbs: [(i64, i64); 4] = [
                (x as i64, y as i64 - 1),
                (x as i64 + 1, y as i64),
                (x as i64, y as i64 + 1),
                (x as i64 - 1, y as i64),
            ];
            for (nx, ny) in nbs {
                if wrap {
                    let wx = nx.rem_euclid(width as i64) as u32;
                    let wy = ny.rem_euclid(height as i64) as u32;
                    out.set(wy * width + wx);
                } else if nx >= 0 && ny >= 0 && nx < width as i64 && ny < height as i64 {
                    out.set((ny as u32) * width + (nx as u32));
                }
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct ComponentSegmentation {
    pub component_count: usize,
    pub largest_component: usize,
    pub smallest_component: usize,
    pub total_foreground_cells: usize,
}

/// Counts 4-connected foreground (`grid.get(i) == true`) components using zero-recursion BFS.
pub fn segment_foreground_components(
    grid: &BitGrid,
    width: u32,
    height: u32,
    wrap: bool,
) -> Result<ComponentSegmentation, String> {
    let n = (width as usize) * (height as usize);
    if n != grid.len() as usize {
        return Err("dimensions do not match BitGrid length".to_string());
    }
    let mut seen = BitGrid::new(grid.len());
    let mut queue = VecDeque::new();
    let mut component_count = 0usize;
    let mut largest_component = 0usize;
    let mut smallest_component = usize::MAX;
    let mut total_foreground_cells = 0usize;

    for start in 0..n as u32 {
        if !grid.get(start) || seen.get(start) {
            continue;
        }
        component_count += 1;
        seen.set(start);
        queue.push_back(start);
        let mut comp_sz = 0usize;

        while let Some(u) = queue.pop_front() {
            comp_sz += 1;
            total_foreground_cells += 1;
            let ux = (u % width) as i64;
            let uy = (u / width) as i64;
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let mut nx = ux + dx;
                let mut ny = uy + dy;
                if wrap {
                    nx = nx.rem_euclid(width as i64);
                    ny = ny.rem_euclid(height as i64);
                } else if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let v = (ny as u32) * width + (nx as u32);
                if grid.get(v) && !seen.get(v) {
                    seen.set(v);
                    queue.push_back(v);
                }
            }
        }

        largest_component = largest_component.max(comp_sz);
        smallest_component = smallest_component.min(comp_sz);
    }

    if component_count == 0 {
        smallest_component = 0;
    }

    Ok(ComponentSegmentation {
        component_count,
        largest_component,
        smallest_component,
        total_foreground_cells,
    })
}
