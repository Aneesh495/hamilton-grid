//! Version-one native recreational game food ordering. The canonical comb
//! is horizontal when height is even, or its transpose when only width is.
//! Free cells are visited in cyclic order strictly after the current head.
//! This deliberately does not depend on swap-pool insertion history.

fn horizontal_rank(w: u32, h: u32, x: u32, y: u32) -> u32 {
    if x == 0 {
        if y == 0 { 0 } else { w * h - y }
    } else {
        let offset = if y % 2 == 0 { x - 1 } else { w - 1 - x };
        1 + y * (w - 1) + offset
    }
}

fn horizontal_cell(w: u32, h: u32, rank: u32) -> (u32, u32) {
    if rank == 0 {
        (0, 0)
    } else if rank > h * (w - 1) {
        (0, w * h - rank)
    } else {
        let y = (rank - 1) / (w - 1);
        let offset = (rank - 1) % (w - 1);
        let x = if y % 2 == 0 { offset + 1 } else { w - 1 - offset };
        (x, y)
    }
}

pub fn canonical_comb_rank(width: u32, height: u32, cell: u32) -> Option<u32> {
    let n = width.checked_mul(height)?;
    if width < 2 || height < 2 || cell >= n || (width % 2 == 1 && height % 2 == 1) {
        return None;
    }
    let (x, y) = (cell % width, cell / width);
    Some(if height % 2 == 0 {
        horizontal_rank(width, height, x, y)
    } else {
        horizontal_rank(height, width, y, x)
    })
}

pub fn canonical_comb_cell(width: u32, height: u32, rank: u32) -> Option<u32> {
    let n = width.checked_mul(height)?;
    if width < 2 || height < 2 || rank >= n || (width % 2 == 1 && height % 2 == 1) {
        return None;
    }
    let (x, y) = if height % 2 == 0 {
        horizontal_cell(width, height, rank)
    } else {
        let (y, x) = horizontal_cell(height, width, rank);
        (x, y)
    };
    Some(y * width + x)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent literal traversal, not a restatement of the rank formula.
    fn literal_horizontal(w: u32, h: u32) -> Vec<u32> {
        let mut out = vec![0];
        for y in 0..h {
            let row: Vec<u32> = (1..w).map(|x| y * w + x).collect();
            if y % 2 == 0 { out.extend(row); }
            else { out.extend(row.into_iter().rev()); }
        }
        out.extend((1..h).rev().map(|y| y * w));
        out
    }

    #[test]
    fn canonical_comb_rank_is_inverse_of_literal_cycle() {
        for width in 2..=12 {
            for height in 2..=12 {
                if width % 2 == 1 && height % 2 == 1 {
                    assert_eq!(canonical_comb_cell(width, height, 0), None);
                    continue;
                }
                let expected = if height % 2 == 0 {
                    literal_horizontal(width, height)
                } else {
                    literal_horizontal(height, width).into_iter()
                        .map(|cell| (cell % height) * width + cell / height).collect()
                };
                for (rank, cell) in expected.into_iter().enumerate() {
                    assert_eq!(canonical_comb_cell(width, height, rank as u32), Some(cell));
                    assert_eq!(canonical_comb_rank(width, height, cell), Some(rank as u32));
                }
                assert_eq!(canonical_comb_cell(width, height, width * height), None);
            }
        }
    }

    #[test]
    fn native_comb_spawn_ignores_free_pool_permutation_and_matches_literal_rank() {
        use crate::{DenseSim, Dir, RngKind, SimConfig, SpawnRule};
        for kind in [RngKind::SplitMix64, RngKind::Pcg32, RngKind::Xoroshiro256PlusPlus] {
            for (w, h) in [(6, 4), (4, 5), (3, 4)] {
                let literal = if h % 2 == 0 { literal_horizontal(w, h) } else {
                    literal_horizontal(h, w).into_iter()
                        .map(|c| (c % h) * w + c / h).collect()
                };
                let body = [0, 1, w + 1];
                let head_rank = literal.iter().position(|c| *c == body[2]).unwrap();
                let free: Vec<u32> = (1..literal.len()).map(|offset| literal[(head_rank + offset) % literal.len()])
                    .filter(|c| !body.contains(c)).collect();
                for seed in 0..32 {
                    let mut cfg = SimConfig::standard_board(w, h, seed);
                    cfg.rng_kind = kind;
                    cfg.spawn_rule = SpawnRule::CanonicalCombV1;
                    let mut native = DenseSim::with_initial_body_empty(cfg, &body, Dir::Down, false).unwrap();
                    let mut reversed = native.clone();
                    let mut pool = reversed.occ.free_pool.free_slice().to_vec();
                    pool.reverse();
                    reversed.occ.free_pool.restore_exact_order(&pool).unwrap();
                    let mut rng = native.rng.clone();
                    let expected = free[rng.uniform_u32(free.len() as u32) as usize];
                    assert_eq!(native.spawn_next_food(None), Some(expected));
                    assert_eq!(reversed.spawn_next_food(None), Some(expected));
                    assert_eq!(native.rng, rng);
                    assert_eq!(reversed.rng, rng);
                }
            }
        }
    }

    #[test]
    fn unsupported_comb_profiles_fail_closed() {
        use crate::{GameMode, SimConfig, SpawnRule, TopologyKind};
        let mut cfg = SimConfig::standard_board(5, 5, 0);
        cfg.spawn_rule = SpawnRule::CanonicalCombV1;
        assert!(cfg.validate().is_err());
        cfg.width = 6;
        assert!(cfg.validate().is_ok());
        cfg.topology = TopologyKind::TorusWrap;
        assert!(cfg.validate().is_err());
        cfg.topology = TopologyKind::BoundedWall;
        cfg.mode = GameMode::EndlessNoGrowth;
        assert!(cfg.validate().is_err());
    }

}
