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


/// Compact index over canonical ranks, not row-major cell IDs. Each word owns
/// up to 64 free bits and a Fenwick tree stores word populations. Updating a
/// cell or selecting an ordinal touches logarithmically many words, with at
/// most 63 local bit removals. Unused final-word bits are never free.
#[derive(Debug, Clone)]
pub(crate) struct CombFreeIndex {
    words: Vec<u64>,
    tree: Vec<u32>,
    count: u32,
    len: u32,
}

impl CombFreeIndex {
    pub(crate) fn new(len: u32) -> Self {
        let blocks = (len as usize).div_ceil(64);
        let mut words = vec![u64::MAX; blocks];
        if len % 64 != 0 {
            if let Some(last) = words.last_mut() {
                *last = (1u64 << (len % 64)) - 1;
            }
        }
        let mut tree = vec![0u32; blocks + 1];
        for i in 1..=blocks {
            tree[i] += words[i - 1].count_ones();
            let parent = i + (i & i.wrapping_neg());
            if parent <= blocks {
                tree[parent] += tree[i];
            }
        }
        Self { words, tree, count: len, len }
    }

    pub(crate) fn free_count(&self) -> u32 { self.count }

    pub(crate) fn byte_size(&self) -> usize {
        self.words.len() * std::mem::size_of::<u64>()
            + self.tree.len() * std::mem::size_of::<u32>()
    }

    pub(crate) fn set_free(&mut self, rank: u32, free: bool) {
        debug_assert!(rank < self.len);
        let word = (rank / 64) as usize;
        let bit = 1u64 << (rank % 64);
        if (self.words[word] & bit != 0) == free { return; }
        if free {
            self.words[word] |= bit;
            self.count += 1;
        } else {
            self.words[word] &= !bit;
            self.count -= 1;
        }
        let mut i = word + 1;
        while i < self.tree.len() {
            if free { self.tree[i] += 1; } else { self.tree[i] -= 1; }
            i += i & i.wrapping_neg();
        }
    }

    fn prefix_through(&self, rank: u32) -> u32 {
        let word = (rank / 64) as usize;
        let bit = rank % 64;
        let mut i = word;
        let mut total = 0u32;
        while i > 0 {
            total += self.tree[i];
            i -= i & i.wrapping_neg();
        }
        let mask = u64::MAX >> (63 - bit);
        total + (self.words[word] & mask).count_ones()
    }

    fn select(&self, mut ordinal: u32) -> Option<u32> {
        if ordinal >= self.count { return None; }
        let n = self.words.len();
        let mut index = 0usize;
        let mut bit = n.next_power_of_two();
        while bit > 0 {
            let next = index + bit;
            if next <= n && self.tree[next] <= ordinal {
                ordinal -= self.tree[next];
                index = next;
            }
            bit >>= 1;
        }
        let mut word = *self.words.get(index)?;
        for _ in 0..ordinal { word &= word - 1; }
        if word == 0 { return None; }
        let rank = index as u32 * 64 + word.trailing_zeros();
        (rank < self.len).then_some(rank)
    }

    /// Cyclic rank ordinal begins strictly after the occupied head.
    pub(crate) fn select_after(&self, head: u32, ordinal: u32) -> Option<u32> {
        if head >= self.len || ordinal >= self.count { return None; }
        let sorted = ((u64::from(self.prefix_through(head)) + u64::from(ordinal))
            % u64::from(self.count)) as u32;
        self.select(sorted)
    }
}


#[cfg(test)]
mod indexed_tests {
    use super::*;
    use crate::{CellKind, DenseOccupancy, DenseSim, Dir, SimConfig, SpawnRule};

    #[test]
    fn block_rank_index_matches_literal_masks_and_word_boundaries() {
        for len in 2u32..=10 {
            for mask in 0..(1u32 << len) {
                let mut index = CombFreeIndex::new(len);
                for rank in 0..len { index.set_free(rank, mask & (1 << rank) != 0); }
                assert_eq!(index.free_count(), mask.count_ones());
                for head in 0..len {
                    if mask & (1 << head) != 0 { continue; }
                    let expected: Vec<_> = (1..len).map(|off| (head + off) % len)
                        .filter(|rank| mask & (1 << rank) != 0).collect();
                    for (i, &rank) in expected.iter().enumerate() {
                        assert_eq!(index.select_after(head, i as u32), Some(rank));
                    }
                    assert_eq!(index.select_after(head, expected.len() as u32), None);
                }
            }
        }
        for len in [63, 64, 65, 127, 128, 129, 257] {
            let mut index = CombFreeIndex::new(len);
            let mut literal = vec![true; len as usize];
            for round in 0..5 {
                for rank in 0..len {
                    let is_free = (rank + round) % 7 < 3;
                    index.set_free(rank, is_free);
                    literal[rank as usize] = is_free;
                }
                for head in [0, 1, len / 2, len - 1] {
                    // The simulator always has a nonfree head.
                    index.set_free(head, false);
                    literal[head as usize] = false;
                    let expected: Vec<_> = (1..len).map(|off| (head + off) % len)
                        .filter(|&rank| literal[rank as usize])
                        .collect();
                    for (i, &rank) in expected.iter().enumerate() {
                        assert_eq!(index.select_after(head, i as u32), Some(rank));
                    }
                    assert_eq!(index.select_after(head, expected.len() as u32), None);
                }
                assert_eq!(index.select_after(len, 0), None);
            }
            assert_eq!(index.byte_size(), (len as usize).div_ceil(64) * 12 + 4);
        }
    }

    fn assert_literal(occ: &DenseOccupancy, head: u32) {
        let n = occ.total_cells();
        let rank = canonical_comb_rank(occ.width, occ.height, head).unwrap();
        let free: Vec<_> = (1..n)
            .map(|off| canonical_comb_cell(occ.width, occ.height, (rank + off) % n).unwrap())
            .filter(|&cell| occ.kind(cell) == CellKind::Empty).collect();
        assert_eq!(occ.free_pool.free_count() as usize, free.len());
        for (ordinal, &cell) in free.iter().enumerate() {
            assert_eq!(occ.canonical_free_after(rank, ordinal as u32), Some(cell));
        }
        assert_eq!(occ.canonical_free_after(rank, free.len() as u32), None);
    }

    #[test]
    fn actual_occupancy_mutations_keep_compact_rank_index_in_sync() {
        let mut occ = DenseOccupancy::new(13, 10, false);
        let legacy_bytes = occ.memory_accounting().free_pool_bytes;
        occ.enable_canonical_free_index();
        assert_eq!(occ.memory_accounting().free_pool_bytes - legacy_bytes, 40);
        occ.mark_snake(0, CellKind::Head);
        occ.mark_snake(1, CellKind::Tail);
        occ.place_item(63, CellKind::Food);
        occ.place_item(64, CellKind::Obstacle);
        occ.place_item(129, CellKind::Pickup);
        assert_literal(&occ, 0);
        occ.retag_snake(0, CellKind::Body);
        occ.clear_snake(1);
        occ.clear_item(63);
        occ.clear_item(64);
        occ.clear_item(129);
        occ.mark_snake(129, CellKind::Head);
        assert_literal(&occ, 129);
        let mut permuted = occ.clone();
        let mut pool = permuted.free_pool.free_slice().to_vec();
        pool.reverse();
        permuted.free_pool.restore_exact_order(&pool).unwrap();
        assert_literal(&permuted, 129);
    }

    #[test]
    fn production_raw_game_updates_index_through_turns_growth_and_terminal() {
        let (w, h) = (8, 6);
        let n = w * h;
        for seed in 0..8 {
            let mut cfg = SimConfig::standard_board(w, h, seed);
            cfg.spawn_rule = SpawnRule::CanonicalCombV1;
            let first = canonical_comb_cell(w, h, 0).unwrap();
            let second = canonical_comb_cell(w, h, 1).unwrap();
            let mut sim = DenseSim::with_initial_body(cfg, &[first, second], Dir::Right, false).unwrap();
            let mut steps = 0;
            while sim.terminal.is_none() && steps < n * n {
                let head = sim.body.head().unwrap();
                assert_literal(&sim.occ, head);
                let rank = canonical_comb_rank(w, h, head).unwrap();
                let next = canonical_comb_cell(w, h, (rank + 1) % n).unwrap();
                let direction = if next == head + 1 { Dir::Right }
                    else if next + 1 == head { Dir::Left }
                    else if next == head + w { Dir::Down }
                    else { assert_eq!(next + w, head); Dir::Up };
                sim.step(direction);
                steps += 1;
            }
            assert_eq!(sim.terminal, Some(crate::TerminalReason::VictoryFullBoard));
            assert_eq!(sim.occ.free_pool.free_count(), 0);
            assert_literal(&sim.occ, sim.body.head().unwrap());
        }
    }
}


/// Same deterministic occupancy and ordinal inputs for both native paths.
/// Timings measure selection only, not game tick throughput or rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalIndexBenchRow {
    pub occupied_eighths: u32,
    pub free_cells: u32,
    pub index_bytes: usize,
    pub queries: u32,
    pub matched: u32,
    pub literal_cells_examined: u64,
    pub indexed_ns: u128,
    pub literal_scan_ns: u128,
}

pub fn benchmark_canonical_index(
    width: u32,
    height: u32,
    queries: u32,
    seed: u64,
) -> Result<Vec<CanonicalIndexBenchRow>, String> {
    use crate::{CellKind, DenseOccupancy, DeterministicRng, RngKind};
    use std::time::Instant;
    if !(2..=1000).contains(&width) || !(2..=1000).contains(&height)
        || (width % 2 == 1 && height % 2 == 1) || !(1..=128).contains(&queries)
    {
        return Err("canonical-index-bench expects dimensions 2..1000, at least one even, and 1..128 queries".into());
    }
    let n = width * height;
    let mut rows = Vec::new();
    for occupied_eighths in [1, 4, 7] {
        let mut occ = DenseOccupancy::new(width, height, false);
        let baseline_bytes = occ.memory_accounting().free_pool_bytes;
        occ.enable_canonical_free_index();
        for rank in 0..n {
            // Never occupy the final rank: even the smallest supported board
            // keeps one free cell at every synthetic density.
            if rank % 8 < occupied_eighths && rank + 1 < n {
                let cell = canonical_comb_cell(width, height, rank).ok_or("invalid benchmark rank")?;
                occ.mark_snake(cell, CellKind::Body);
            }
        }
        let free = occ.free_pool.free_count();
        let index_bytes = occ.memory_accounting().free_pool_bytes - baseline_bytes;
        let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed);
        let groups = (n - 1).div_ceil(8);
        let inputs: Vec<(u32, u32)> = (0..queries).map(|_| {
            // Rank at each group start is occupied by construction.
            (8 * rng.uniform_u32(groups), rng.uniform_u32(free))
        }).collect();
        let mut indexed = Vec::with_capacity(inputs.len());
        let t = Instant::now();
        for &(head, ordinal) in &inputs {
            indexed.push(occ.canonical_free_after(head, ordinal).ok_or("index failed to select")?);
        }
        let indexed_ns = t.elapsed().as_nanos();
        let mut literal = Vec::with_capacity(inputs.len());
        let mut literal_cells_examined = 0u64;
        let t = Instant::now();
        for &(head, mut ordinal) in &inputs {
            let mut selected = None;
            for offset in 1..n {
                literal_cells_examined += 1;
                let cell = canonical_comb_cell(width, height, (head + offset) % n)
                    .ok_or("invalid literal scan rank")?;
                if occ.kind(cell) == CellKind::Empty {
                    if ordinal == 0 { selected = Some(cell); break; }
                    ordinal -= 1;
                }
            }
            literal.push(selected.ok_or("literal rank scan failed to select")?);
        }
        let literal_scan_ns = t.elapsed().as_nanos();
        let matched = indexed.iter().zip(&literal).filter(|(a, b)| a == b).count() as u32;
        if matched != queries { return Err("indexed and literal benchmark selections differ".into()); }
        rows.push(CanonicalIndexBenchRow {
            occupied_eighths, free_cells: free, index_bytes, queries, matched,
            literal_cells_examined, indexed_ns, literal_scan_ns,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod benchmark_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn measured_million_cell_index_selection_matches_literal_scan() {
        let rows = benchmark_canonical_index(1000, 1000, 32, 71).unwrap();
        assert_eq!(rows.len(), 3);
        for row in rows {
            assert_eq!(row.matched, 32);
            assert_eq!(row.index_bytes, 187504);
            assert!(row.literal_cells_examined >= 32);
            // Direct stdout is visible in the standard hosted test log.
            writeln!(std::io::stdout(), "canonical-index-bench width=1000 height=1000 occupied_eighths={} queries={} exact_matches={} index_bytes={} literal_cells_examined={} indexed_ns={} literal_scan_ns={}",
                row.occupied_eighths, row.queries, row.matched, row.index_bytes,
                row.literal_cells_examined, row.indexed_ns, row.literal_scan_ns).unwrap();
        }
        assert!(benchmark_canonical_index(999, 999, 32, 71).is_err());
        assert!(benchmark_canonical_index(1000, 1000, 0, 71).is_err());
    }
}
