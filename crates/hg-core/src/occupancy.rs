use crate::coords::WorldPos;
use crate::rng::DeterministicRng;
use crate::spec::MemoryAccounting;
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CellKind {
    Empty = 0,
    Body = 1,
    Head = 2,
    Tail = 3,
    Food = 4,
    Obstacle = 5,
    Pickup = 6,
    Hazard = 7,
}

impl CellKind {
    #[inline(always)]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Empty,
            1 => Self::Body,
            2 => Self::Head,
            3 => Self::Tail,
            4 => Self::Food,
            5 => Self::Obstacle,
            6 => Self::Pickup,
            7 => Self::Hazard,
            _ => Self::Empty,
        }
    }

    #[inline(always)]
    pub const fn is_snake(self) -> bool {
        matches!(self, Self::Body | Self::Head | Self::Tail)
    }

    #[inline(always)]
    pub const fn is_free_for_spawn(self) -> bool {
        matches!(self, Self::Empty)
    }
}

/// Dense 64-bit word bitset over [0, len) cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitGrid {
    words: Vec<u64>,
    len: u32,
    ones: u32,
}

impl BitGrid {
    pub fn new(len: u32) -> Self {
        let word_count = ((len as usize) + 63) / 64;
        Self {
            words: vec![0u64; word_count],
            len,
            ones: 0,
        }
    }

    #[inline(always)]
    pub fn len(&self) -> u32 {
        self.len
    }

    #[inline(always)]
    pub fn ones(&self) -> u32 {
        self.ones
    }

    #[inline(always)]
    pub fn zeros(&self) -> u32 {
        self.len - self.ones
    }

    #[inline(always)]
    pub fn get(&self, idx: u32) -> bool {
        let w = (idx >> 6) as usize;
        let b = idx & 63;
        ((self.words[w] >> b) & 1) != 0
    }

    #[inline(always)]
    pub fn set(&mut self, idx: u32) -> bool {
        let w = (idx >> 6) as usize;
        let b = idx & 63;
        let mask = 1u64 << b;
        let prev = (self.words[w] & mask) != 0;
        if !prev {
            self.words[w] |= mask;
            self.ones += 1;
        }
        !prev
    }

    #[inline(always)]
    pub fn clear(&mut self, idx: u32) -> bool {
        let w = (idx >> 6) as usize;
        let b = idx & 63;
        let mask = 1u64 << b;
        let prev = (self.words[w] & mask) != 0;
        if prev {
            self.words[w] &= !mask;
            self.ones -= 1;
        }
        prev
    }

    pub fn clear_all(&mut self) {
        self.words.fill(0);
        self.ones = 0;
    }

    pub fn byte_size(&self) -> usize {
        self.words.len() * std::mem::size_of::<u64>()
    }

    #[inline(always)]
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    pub fn from_words(len: u32, mut words: Vec<u64>) -> Self {
        let word_count = ((len as usize) + 63) / 64;
        words.resize(word_count, 0);
        if let Some(last) = words.last_mut() {
            let rem = (len as usize) % 64;
            if rem != 0 {
                *last &= (1u64 << rem) - 1;
            }
        }
        let ones: u32 = words.iter().map(|w| w.count_ones()).sum();
        Self { words, len, ones }
    }

    /// Selects the k-th zero bit (0-indexed among unset bits) in O(N/64) time for auditing.
    pub fn select_kth_zero(&self, mut k: u32) -> Option<u32> {
        if k >= self.zeros() {
            return None;
        }
        for (wi, &word) in self.words.iter().enumerate() {
            let valid_bits = ((self.len as usize).saturating_sub(wi * 64)).min(64);
            let valid_mask = if valid_bits == 64 {
                u64::MAX
            } else {
                (1u64 << valid_bits) - 1
            };
            let zero_mask = (!word) & valid_mask;
            let zc = zero_mask.count_ones();
            if k < zc {
                let mut m = zero_mask;
                for _ in 0..k {
                    m &= m - 1;
                }
                let bit = m.trailing_zeros();
                return Some((wi as u32) * 64 + bit);
            }
            k -= zc;
        }
        None
    }
}

/// O(1) swap-index free cell pool enabling exact uniform sampling and instant
/// full-board detection (free_count == 0 returns None with zero loops).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapFreePool {
    cells: Vec<u32>,
    pos: Vec<u32>,
    free_count: u32,
}

pub const NOT_IN_FREE_POOL: u32 = u32::MAX;

impl SwapFreePool {
    pub fn new(total_cells: u32) -> Self {
        let mut cells = Vec::with_capacity(total_cells as usize);
        let mut pos = Vec::with_capacity(total_cells as usize);
        for i in 0..total_cells {
            cells.push(i);
            pos.push(i);
        }
        Self {
            cells,
            pos,
            free_count: total_cells,
        }
    }

    #[inline(always)]
    pub fn free_count(&self) -> u32 {
        self.free_count
    }

    #[inline(always)]
    pub fn capacity(&self) -> u32 {
        self.pos.len() as u32
    }

    #[inline(always)]
    pub fn is_free(&self, cell: u32) -> bool {
        self.pos[cell as usize] != NOT_IN_FREE_POOL
    }

    #[inline(always)]
    pub fn remove(&mut self, cell: u32) -> bool {
        let idx = self.pos[cell as usize];
        if idx == NOT_IN_FREE_POOL {
            return false;
        }
        self.free_count -= 1;
        let last_idx = self.free_count;
        if idx != last_idx {
            let swapped = self.cells[last_idx as usize];
            self.cells[idx as usize] = swapped;
            self.pos[swapped as usize] = idx;
        }
        self.pos[cell as usize] = NOT_IN_FREE_POOL;
        true
    }

    #[inline(always)]
    pub fn insert(&mut self, cell: u32) -> bool {
        if self.pos[cell as usize] != NOT_IN_FREE_POOL {
            return false;
        }
        let idx = self.free_count;
        self.cells[idx as usize] = cell;
        self.pos[cell as usize] = idx;
        self.free_count += 1;
        true
    }

    /// Samples uniformly from currently free cells in O(1).
    /// Returns None immediately when free_count == 0 (full board).
    #[inline(always)]
    pub fn sample_uniform(&self, rng: &mut DeterministicRng) -> Option<u32> {
        if self.free_count == 0 {
            return None;
        }
        let pick = rng.uniform_u32(self.free_count);
        Some(self.cells[pick as usize])
    }

    pub fn free_slice(&self) -> &[u32] {
        &self.cells[..self.free_count as usize]
    }

    pub fn restore_exact_order(&mut self, ordered_free: &[u32]) -> Result<(), String> {
        let cap = self.pos.len();
        if ordered_free.len() > cap {
            return Err("ordered_free exceeds pool capacity".to_string());
        }
        self.pos.fill(NOT_IN_FREE_POOL);
        for (i, &cell) in ordered_free.iter().enumerate() {
            if (cell as usize) >= cap || self.pos[cell as usize] != NOT_IN_FREE_POOL {
                return Err(format!("invalid or duplicate free cell {}", cell));
            }
            self.cells[i] = cell;
            self.pos[cell as usize] = i as u32;
        }
        self.free_count = ordered_free.len() as u32;
        Ok(())
    }

    pub fn byte_size(&self) -> usize {
        (self.cells.len() + self.pos.len()) * std::mem::size_of::<u32>()
    }

    pub fn verify_bijection(&self) -> Result<(), String> {
        let n = self.pos.len();
        let fc = self.free_count as usize;
        if fc > n {
            return Err(format!("free_count {} exceeds capacity {}", fc, n));
        }
        let mut seen_free = 0usize;
        for i in 0..fc {
            let cell = self.cells[i] as usize;
            if cell >= n {
                return Err(format!("cell {} out of range {}", cell, n));
            }
            if self.pos[cell] as usize != i {
                return Err(format!("pos[{}]={} != {}", cell, self.pos[cell], i));
            }
            seen_free += 1;
        }
        let pos_free = self.pos.iter().filter(|&&p| p != NOT_IN_FREE_POOL).count();
        if pos_free != seen_free {
            return Err(format!("pos_free {} != seen_free {}", pos_free, seen_free));
        }
        Ok(())
    }
}

/// Fenwick tree (Binary Indexed Tree) over free cells for O(log N) rank/select
/// verification against SwapFreePool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FenwickFreeSet {
    tree: Vec<u32>,
    present: Vec<u8>,
    n: usize,
    total_free: u32,
}

impl FenwickFreeSet {
    pub fn new(n: usize) -> Self {
        let mut s = Self {
            tree: vec![0u32; n + 1],
            present: vec![1u8; n],
            n,
            total_free: n as u32,
        };
        for i in 1..=n {
            s.tree[i] += 1;
            let parent = i + (i & i.wrapping_neg());
            if parent <= n {
                s.tree[parent] += s.tree[i];
            }
        }
        s
    }

    #[inline(always)]
    pub fn free_count(&self) -> u32 {
        self.total_free
    }

    pub fn set_free(&mut self, idx: usize, free: bool) {
        let want = if free { 1u8 } else { 0u8 };
        if self.present[idx] == want {
            return;
        }
        self.present[idx] = want;
        let mut i = idx + 1;
        if free {
            self.total_free += 1;
            while i <= self.n {
                self.tree[i] += 1;
                i += i & i.wrapping_neg();
            }
        } else {
            self.total_free -= 1;
            while i <= self.n {
                self.tree[i] -= 1;
                i += i & i.wrapping_neg();
            }
        }
    }

    /// Returns 0-indexed k-th free cell in O(log N).
    pub fn select(&self, mut k: u32) -> Option<u32> {
        if k >= self.total_free {
            return None;
        }
        let mut idx = 0usize;
        let mut bit = self.n.next_power_of_two();
        while bit > 0 {
            let next = idx + bit;
            if next <= self.n && self.tree[next] <= k {
                k -= self.tree[next];
                idx = next;
            }
            bit >>= 1;
        }
        Some(idx as u32)
    }
}

#[derive(Debug, Clone)]
pub struct DenseOccupancy {
    pub width: u32,
    pub height: u32,
    pub kinds: Vec<u8>,
    pub occupied: BitGrid,
    pub obstacles: BitGrid,
    pub free_pool: SwapFreePool,
    pub heatmap: Vec<u32>,
    pub track_heatmap: bool,
    canonical_free: Option<crate::comb_spawn::CombFreeIndex>,
}

impl DenseOccupancy {
    pub fn new(width: u32, height: u32, track_heatmap: bool) -> Self {
        let total = width * height;
        let heatmap = if track_heatmap {
            vec![0u32; total as usize]
        } else {
            Vec::new()
        };
        Self {
            width,
            height,
            kinds: vec![CellKind::Empty as u8; total as usize],
            occupied: BitGrid::new(total),
            obstacles: BitGrid::new(total),
            free_pool: SwapFreePool::new(total),
            heatmap,
            track_heatmap,
            canonical_free: None,
        }
    }

    /// Attach only to a freshly initialized, validated canonical board.
    pub(crate) fn enable_canonical_free_index(&mut self) {
        if crate::comb_spawn::canonical_comb_rank(self.width, self.height, 0).is_some() {
            debug_assert_eq!(self.free_pool.free_count(), self.total_cells());
            self.canonical_free = Some(crate::comb_spawn::CombFreeIndex::new(self.total_cells()));
        }
    }

    #[inline]
    fn update_canonical_free(&mut self, cell: u32, free: bool) {
        if let Some(index) = &mut self.canonical_free {
            let rank = crate::comb_spawn::canonical_comb_rank(self.width, self.height, cell)
                .expect("validated canonical board cell");
            index.set_free(rank, free);
        }
    }

    pub(crate) fn canonical_free_after(&self, head_rank: u32, ordinal: u32) -> Option<u32> {
        let index = self.canonical_free.as_ref()?;
        if index.free_count() != self.free_pool.free_count() { return None; }
        let rank = index.select_after(head_rank, ordinal)?;
        let cell = crate::comb_spawn::canonical_comb_cell(self.width, self.height, rank)?;
        (self.kind(cell) == CellKind::Empty).then_some(cell)
    }

    #[inline(always)]
    pub fn total_cells(&self) -> u32 {
        self.width * self.height
    }

    #[inline(always)]
    pub fn playable_cells(&self) -> u32 {
        self.total_cells() - self.obstacles.ones()
    }

    #[inline(always)]
    pub fn kind(&self, cell: u32) -> CellKind {
        CellKind::from_u8(self.kinds[cell as usize])
    }

    #[inline(always)]
    pub fn is_snake(&self, cell: u32) -> bool {
        self.occupied.get(cell)
    }

    #[inline(always)]
    pub fn is_obstacle(&self, cell: u32) -> bool {
        self.obstacles.get(cell)
    }

    #[inline(always)]
    pub fn mark_snake(&mut self, cell: u32, kind: CellKind) {
        self.kinds[cell as usize] = kind as u8;
        self.occupied.set(cell);
        self.free_pool.remove(cell);
        self.update_canonical_free(cell, false);
        if self.track_heatmap && kind == CellKind::Head {
            let h = &mut self.heatmap[cell as usize];
            *h = h.saturating_add(1);
        }
    }

    #[inline(always)]
    pub fn retag_snake(&mut self, cell: u32, kind: CellKind) {
        self.kinds[cell as usize] = kind as u8;
    }

    #[inline(always)]
    pub fn clear_snake(&mut self, cell: u32) {
        self.kinds[cell as usize] = CellKind::Empty as u8;
        self.occupied.clear(cell);
        self.free_pool.insert(cell);
        self.update_canonical_free(cell, true);
    }

    #[inline(always)]
    pub fn place_item(&mut self, cell: u32, kind: CellKind) {
        self.kinds[cell as usize] = kind as u8;
        if kind == CellKind::Obstacle {
            self.obstacles.set(cell);
        }
        self.free_pool.remove(cell);
        self.update_canonical_free(cell, false);
    }

    #[inline(always)]
    pub fn clear_item(&mut self, cell: u32) {
        self.kinds[cell as usize] = CellKind::Empty as u8;
        self.obstacles.clear(cell);
        self.free_pool.insert(cell);
        self.update_canonical_free(cell, true);
    }

    pub fn memory_accounting(&self) -> MemoryAccounting {
        MemoryAccounting {
            occupancy_bytes: self.kinds.len()
                + self.occupied.byte_size()
                + self.obstacles.byte_size(),
            body_ring_bytes: 0,
            free_pool_bytes: self.free_pool.byte_size()
                + self.canonical_free.as_ref().map_or(0, |index| index.byte_size()),
            heatmap_bytes: self.heatmap.len() * std::mem::size_of::<u32>(),
            cycle_aux_bytes: 0,
            sparse_chunk_bytes: 0,
        }
    }
}

pub const CHUNK_DIM: usize = 64;
pub const CHUNK_CELLS: usize = CHUNK_DIM * CHUNK_DIM;

#[derive(Debug, Clone)]
pub struct SparseChunk {
    pub coord: (i32, i32),
    pub cells: Vec<u8>,
    pub heatmap: Vec<u32>,
    pub last_touched_tick: u64,
    pub non_empty_count: u16,
}

impl SparseChunk {
    pub fn new(coord: (i32, i32), tick: u64) -> Self {
        Self {
            coord,
            cells: vec![CellKind::Empty as u8; CHUNK_CELLS],
            heatmap: vec![0u32; CHUNK_CELLS],
            last_touched_tick: tick,
            non_empty_count: 0,
        }
    }

    #[inline(always)]
    fn local_idx(lx: u8, ly: u8) -> usize {
        (ly as usize) * CHUNK_DIM + (lx as usize)
    }

    pub fn get(&self, lx: u8, ly: u8) -> CellKind {
        CellKind::from_u8(self.cells[Self::local_idx(lx, ly)])
    }

    pub fn set(&mut self, lx: u8, ly: u8, kind: CellKind, tick: u64) {
        let idx = Self::local_idx(lx, ly);
        let prev = CellKind::from_u8(self.cells[idx]);
        if prev == CellKind::Empty && kind != CellKind::Empty {
            self.non_empty_count += 1;
        } else if prev != CellKind::Empty && kind == CellKind::Empty {
            self.non_empty_count = self.non_empty_count.saturating_sub(1);
        }
        self.cells[idx] = kind as u8;
        if kind == CellKind::Head {
            self.heatmap[idx] = self.heatmap[idx].saturating_add(1);
        }
        self.last_touched_tick = tick;
    }

    pub fn byte_size(&self) -> usize {
        self.cells.len() + self.heatmap.len() * std::mem::size_of::<u32>()
    }
}

/// Bounded-memory chunked sparse occupancy map for the infinite non-finite arena.
/// Active chunks beyond `lru_cap` that contain no active snake/item cells are evicted
/// in deterministic LRU order; any persistent obstacle chunk is regenerated lazily from seed.
#[derive(Debug, Clone)]
pub struct SparseChunkMap {
    pub chunks: BTreeMap<(i32, i32), SparseChunk>,
    pub lru: VecDeque<(i32, i32)>,
    pub lru_cap: usize,
    pub evicted_chunks: u64,
}

impl SparseChunkMap {
    pub fn new(lru_cap: usize) -> Self {
        Self {
            chunks: BTreeMap::new(),
            lru: VecDeque::new(),
            lru_cap: lru_cap.max(16),
            evicted_chunks: 0,
        }
    }

    pub fn get(&self, pos: WorldPos) -> CellKind {
        let cc = pos.chunk_coord(CHUNK_DIM as i64);
        let (lx, ly) = pos.chunk_local(CHUNK_DIM as i64);
        self.chunks
            .get(&cc)
            .map(|c| c.get(lx, ly))
            .unwrap_or(CellKind::Empty)
    }

    pub fn set(&mut self, pos: WorldPos, kind: CellKind, tick: u64) {
        let cc = pos.chunk_coord(CHUNK_DIM as i64);
        let (lx, ly) = pos.chunk_local(CHUNK_DIM as i64);
        if !self.chunks.contains_key(&cc) {
            if kind == CellKind::Empty {
                return;
            }
            self.evict_if_needed();
            self.chunks.insert(cc, SparseChunk::new(cc, tick));
            self.lru.push_back(cc);
        }
        if let Some(chunk) = self.chunks.get_mut(&cc) {
            chunk.set(lx, ly, kind, tick);
        }
    }

    fn evict_if_needed(&mut self) {
        let attempts = self.lru.len();
        let mut checked = 0usize;
        while self.chunks.len() >= self.lru_cap && checked < attempts {
            if let Some(oldest) = self.lru.pop_front() {
                let removable = self
                    .chunks
                    .get(&oldest)
                    .map(|c| c.non_empty_count == 0)
                    .unwrap_or(true);
                if removable {
                    self.chunks.remove(&oldest);
                    self.evicted_chunks += 1;
                } else {
                    self.lru.push_back(oldest);
                }
            }
            checked += 1;
        }
    }

    pub fn byte_size(&self) -> usize {
        self.chunks.values().map(|c| c.byte_size()).sum()
    }
}
