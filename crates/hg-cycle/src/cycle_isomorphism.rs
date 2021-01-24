//! D4 dihedral group isomorphism and canonical orbit digest calculator for
//! rectangular and square Hamiltonian cycles.

use crate::builder::{CycleBuildError, CycleTable};
use hg_core::GridPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DihedralSymmetry {
    Identity,
    Rot180,
    FlipX,
    FlipY,
    Rot90,
    Rot270,
    Transpose,
    AntiTranspose,
}

impl DihedralSymmetry {
    pub fn transform_coords(
        self,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<(u32, u32, u32, u32), String> {
        match self {
            Self::Identity => Ok((x, y, w, h)),
            Self::Rot180 => Ok((w - 1 - x, h - 1 - y, w, h)),
            Self::FlipX => Ok((w - 1 - x, y, w, h)),
            Self::FlipY => Ok((x, h - 1 - y, w, h)),
            Self::Rot90 => Ok((h - 1 - y, x, h, w)),
            Self::Rot270 => Ok((y, w - 1 - x, h, w)),
            Self::Transpose => Ok((y, x, h, w)),
            Self::AntiTranspose => Ok((h - 1 - y, w - 1 - x, h, w)),
        }
    }

    pub fn applicable_symmetries(w: u32, h: u32) -> Vec<Self> {
        if w == h {
            vec![
                Self::Identity,
                Self::Rot90,
                Self::Rot180,
                Self::Rot270,
                Self::FlipX,
                Self::FlipY,
                Self::Transpose,
                Self::AntiTranspose,
            ]
        } else {
            vec![Self::Identity, Self::Rot180, Self::FlipX, Self::FlipY]
        }
    }
}

pub fn apply_dihedral_symmetry(
    table: &CycleTable,
    sym: DihedralSymmetry,
) -> Result<CycleTable, CycleBuildError> {
    let w = table.width;
    let h = table.height;
    let mut transformed = Vec::with_capacity(table.len());
    let mut out_w = w;
    let mut out_h = h;

    for &cell in &table.cycle {
        let gp = GridPos::from_index(cell, w);
        let (nx, ny, nw, nh) = sym
            .transform_coords(gp.x, gp.y, w, h)
            .map_err(CycleBuildError::InternalConstructionError)?;
        out_w = nw;
        out_h = nh;
        transformed.push(ny * nw + nx);
    }

    CycleTable::from_cycle_vec(out_w, out_h, table.wrap, table.pattern, transformed)
}

/// Computes an orientation-invariant canonical 64-bit hash over the D4 orbit
/// of closed undirected cycle edges (rotation, reflection, and cycle reversal invariant).
pub fn canonical_dihedral_cycle_digest(table: &CycleTable) -> Result<u64, CycleBuildError> {
    let syms = DihedralSymmetry::applicable_symmetries(table.width, table.height);
    let mut min_hash = u64::MAX;

    for sym in syms {
        let img = apply_dihedral_symmetry(table, sym)?;
        // Evaluate lexicographically normalized forward & backward direction sequences from index-0 cell
        let n = img.len();
        let pos0 = img.rank[0] as usize;
        for rev in [false, true] {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for step in 0..n {
                let idx = if rev {
                    (pos0 + n - step) % n
                } else {
                    (pos0 + step) % n
                };
                h ^= img.cycle[idx] as u64;
                h = h.wrapping_mul(0x1000_0000_01b3);
            }
            if h < min_hash {
                min_hash = h;
            }
        }
    }
    Ok(min_hash)
}
