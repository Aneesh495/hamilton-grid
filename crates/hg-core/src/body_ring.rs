use crate::coords::WorldPos;

/// Constant-time circular buffer storing snake segment cell indices from tail to head.
/// Preallocated to board capacity for zero-allocation execution on 1000x1000 grids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenseBodyRing {
    buf: Vec<u32>,
    tail_idx: usize,
    len: usize,
    capacity: usize,
}

impl DenseBodyRing {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: vec![0u32; capacity.max(1)],
            tail_idx: 0,
            len: 0,
            capacity: capacity.max(1),
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline(always)]
    pub fn head(&self) -> Option<u32> {
        if self.len == 0 {
            None
        } else {
            let idx = (self.tail_idx + self.len - 1) % self.capacity;
            Some(self.buf[idx])
        }
    }

    #[inline(always)]
    pub fn neck(&self) -> Option<u32> {
        if self.len < 2 {
            None
        } else {
            let idx = (self.tail_idx + self.len - 2) % self.capacity;
            Some(self.buf[idx])
        }
    }

    #[inline(always)]
    pub fn tail(&self) -> Option<u32> {
        if self.len == 0 {
            None
        } else {
            Some(self.buf[self.tail_idx])
        }
    }

    #[inline(always)]
    pub fn get_from_tail(&self, offset: usize) -> Option<u32> {
        if offset >= self.len {
            None
        } else {
            let idx = (self.tail_idx + offset) % self.capacity;
            Some(self.buf[idx])
        }
    }

    #[inline(always)]
    pub fn push_head(&mut self, cell: u32) -> bool {
        if self.len >= self.capacity {
            return false;
        }
        let idx = (self.tail_idx + self.len) % self.capacity;
        self.buf[idx] = cell;
        self.len += 1;
        true
    }

    #[inline(always)]
    pub fn pop_tail(&mut self) -> Option<u32> {
        if self.len == 0 {
            return None;
        }
        let val = self.buf[self.tail_idx];
        self.tail_idx += 1;
        if self.tail_idx == self.capacity {
            self.tail_idx = 0;
        }
        self.len -= 1;
        Some(val)
    }

    /// Fast simultaneous pop-tail and push-head when length stays constant.
    #[inline(always)]
    pub fn advance_no_grow(&mut self, new_head: u32) -> Option<u32> {
        if self.len == 0 {
            self.push_head(new_head);
            return None;
        }
        let old_tail = self.buf[self.tail_idx];
        let write_idx = (self.tail_idx + self.len) % self.capacity;
        self.buf[write_idx] = new_head;
        self.tail_idx += 1;
        if self.tail_idx == self.capacity {
            self.tail_idx = 0;
        }
        Some(old_tail)
    }

    pub fn to_vec_tail_to_head(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.len);
        for i in 0..self.len {
            out.push(self.buf[(self.tail_idx + i) % self.capacity]);
        }
        out
    }

    pub fn byte_size(&self) -> usize {
        self.buf.len() * std::mem::size_of::<u32>()
    }
}

/// Growable circular buffer of unbounded world coordinates for InfiniteArena mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparseBodyRing {
    buf: Vec<WorldPos>,
    tail_idx: usize,
    len: usize,
}

impl SparseBodyRing {
    pub fn with_capacity(initial_cap: usize) -> Self {
        Self {
            buf: vec![WorldPos::new(0, 0); initial_cap.max(64)],
            tail_idx: 0,
            len: 0,
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    pub fn head(&self) -> Option<WorldPos> {
        if self.len == 0 {
            None
        } else {
            let cap = self.buf.len();
            Some(self.buf[(self.tail_idx + self.len - 1) % cap])
        }
    }

    #[inline(always)]
    pub fn neck(&self) -> Option<WorldPos> {
        if self.len < 2 {
            None
        } else {
            let cap = self.buf.len();
            Some(self.buf[(self.tail_idx + self.len - 2) % cap])
        }
    }

    #[inline(always)]
    pub fn tail(&self) -> Option<WorldPos> {
        if self.len == 0 {
            None
        } else {
            Some(self.buf[self.tail_idx])
        }
    }

    pub fn push_head(&mut self, pos: WorldPos) {
        if self.len == self.buf.len() {
            self.grow();
        }
        let cap = self.buf.len();
        let idx = (self.tail_idx + self.len) % cap;
        self.buf[idx] = pos;
        self.len += 1;
    }

    pub fn pop_tail(&mut self) -> Option<WorldPos> {
        if self.len == 0 {
            return None;
        }
        let val = self.buf[self.tail_idx];
        self.tail_idx = (self.tail_idx + 1) % self.buf.len();
        self.len -= 1;
        Some(val)
    }

    fn grow(&mut self) {
        let old_cap = self.buf.len();
        let new_cap = old_cap * 2;
        let mut next = vec![WorldPos::new(0, 0); new_cap];
        for i in 0..self.len {
            next[i] = self.buf[(self.tail_idx + i) % old_cap];
        }
        self.buf = next;
        self.tail_idx = 0;
    }

    pub fn to_vec_tail_to_head(&self) -> Vec<WorldPos> {
        let cap = self.buf.len();
        let mut out = Vec::with_capacity(self.len);
        for i in 0..self.len {
            out.push(self.buf[(self.tail_idx + i) % cap]);
        }
        out
    }

    pub fn byte_size(&self) -> usize {
        self.buf.len() * std::mem::size_of::<WorldPos>()
    }
}
