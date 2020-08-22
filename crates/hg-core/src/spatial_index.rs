//! Hierarchical 2D spatial mipmap pyramid and dirty-tile tracker for bounded
//! viewport-culled render batches on boards up to 1000x1000.

use hg_core_types_bridge::*;

mod hg_core_types_bridge {
    pub use crate::occupancy::{CellKind, DenseOccupancy};
}

pub const TILE_SIZE: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyTileCoord {
    pub tx: u32,
    pub ty: u32,
}

#[derive(Debug, Clone)]
pub struct SpatialMipmapPyramid {
    pub width: u32,
    pub height: u32,
    pub l1_w: u32,
    pub l1_h: u32,
    pub l2_w: u32,
    pub l2_h: u32,
    /// 4x4 downsampled priority kind map (Head > Food > Pickup > Hazard > Tail > Body > Obstacle)
    pub level1_kinds: Vec<u8>,
    /// 4x4 downsampled body occupancy count (0..=16)
    pub level1_density: Vec<u8>,
    /// 16x16 downsampled priority kind map
    pub level2_kinds: Vec<u8>,
    /// 16x16 downsampled body occupancy count (0..=255)
    pub level2_density: Vec<u8>,
    pub tiles_x: u32,
    pub tiles_y: u32,
    dirty_tiles: Vec<bool>,
}

impl SpatialMipmapPyramid {
    pub fn new(width: u32, height: u32) -> Self {
        let l1_w = (width + 3) / 4;
        let l1_h = (height + 3) / 4;
        let l2_w = (width + 15) / 16;
        let l2_h = (height + 15) / 16;
        let tiles_x = (width + TILE_SIZE - 1) / TILE_SIZE;
        let tiles_y = (height + TILE_SIZE - 1) / TILE_SIZE;
        let tile_total = (tiles_x as usize) * (tiles_y as usize);
        Self {
            width,
            height,
            l1_w,
            l1_h,
            l2_w,
            l2_h,
            level1_kinds: vec![0; (l1_w as usize) * (l1_h as usize)],
            level1_density: vec![0; (l1_w as usize) * (l1_h as usize)],
            level2_kinds: vec![0; (l2_w as usize) * (l2_h as usize)],
            level2_density: vec![0; (l2_w as usize) * (l2_h as usize)],
            tiles_x,
            tiles_y,
            dirty_tiles: vec![true; tile_total],
        }
    }

    #[inline(always)]
    pub fn mark_cell_dirty(&mut self, cell: u32) {
        let x = cell % self.width;
        let y = cell / self.width;
        let tx = x / TILE_SIZE;
        let ty = y / TILE_SIZE;
        let tidx = (ty * self.tiles_x + tx) as usize;
        if tidx < self.dirty_tiles.len() {
            self.dirty_tiles[tidx] = true;
        }
    }

    pub fn mark_all_dirty(&mut self) {
        self.dirty_tiles.fill(true);
    }

    pub fn drain_dirty_tiles(&mut self, max_tiles: usize) -> Vec<DirtyTileCoord> {
        let mut out = Vec::new();
        for (idx, dirty) in self.dirty_tiles.iter_mut().enumerate() {
            if *dirty {
                *dirty = false;
                let tx = (idx as u32) % self.tiles_x;
                let ty = (idx as u32) / self.tiles_x;
                out.push(DirtyTileCoord { tx, ty });
                if out.len() >= max_tiles {
                    break;
                }
            }
        }
        out
    }

    pub fn rebuild_from_occupancy(&mut self, occ: &DenseOccupancy) {
        self.level1_kinds.fill(0);
        self.level1_density.fill(0);
        self.level2_kinds.fill(0);
        self.level2_density.fill(0);

        let w = occ.width;
        let h = occ.height;
        for y in 0..h {
            let row = (y * w) as usize;
            let l1y = (y / 4) as usize;
            let l2y = (y / 16) as usize;
            for x in 0..w {
                let k = occ.kinds[row + x as usize];
                if k == 0 {
                    continue;
                }
                let l1i = l1y * (self.l1_w as usize) + ((x / 4) as usize);
                if priority_of(k) > priority_of(self.level1_kinds[l1i]) {
                    self.level1_kinds[l1i] = k;
                }
                if CellKind::from_u8(k).is_snake() {
                    self.level1_density[l1i] = self.level1_density[l1i].saturating_add(1);
                }

                let l2i = l2y * (self.l2_w as usize) + ((x / 16) as usize);
                if priority_of(k) > priority_of(self.level2_kinds[l2i]) {
                    self.level2_kinds[l2i] = k;
                }
                if CellKind::from_u8(k).is_snake() {
                    self.level2_density[l2i] = self.level2_density[l2i].saturating_add(1);
                }
            }
        }
    }

    pub fn extract_tile_kinds(&self, occ: &DenseOccupancy, tile: DirtyTileCoord) -> (u32, u32, u32, u32, Vec<u8>) {
        let x0 = tile.tx * TILE_SIZE;
        let y0 = tile.ty * TILE_SIZE;
        let tw = TILE_SIZE.min(self.width.saturating_sub(x0));
        let th = TILE_SIZE.min(self.height.saturating_sub(y0));
        let mut buf = Vec::with_capacity((tw * th) as usize);
        for dy in 0..th {
            let row = ((y0 + dy) * occ.width + x0) as usize;
            buf.extend_from_slice(&occ.kinds[row..row + (tw as usize)]);
        }
        (x0, y0, tw, th, buf)
    }

    pub fn byte_size(&self) -> usize {
        self.level1_kinds.len()
            + self.level1_density.len()
            + self.level2_kinds.len()
            + self.level2_density.len()
            + self.dirty_tiles.len()
    }
}

#[inline(always)]
fn priority_of(kind: u8) -> u8 {
    match kind {
        2 => 7, // Head
        4 => 6, // Food
        6 => 5, // Pickup
        7 => 4, // Hazard
        3 => 3, // Tail
        1 => 2, // Body
        5 => 1, // Obstacle
        _ => 0,
    }
}
