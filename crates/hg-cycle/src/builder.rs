use hg_core::{dir_between_indices, Dir, GridPos};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CyclePattern {
    CombHorizontal,
    CombVertical,
    ConcentricSpiral,
    BlockQuadItai,
    TorusStrip,
}

impl CyclePattern {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CombHorizontal => "comb_horizontal",
            Self::CombVertical => "comb_vertical",
            Self::ConcentricSpiral => "concentric_spiral",
            Self::BlockQuadItai => "block_quad_itai",
            Self::TorusStrip => "torus_strip",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "comb_horizontal" => Some(Self::CombHorizontal),
            "comb_vertical" => Some(Self::CombVertical),
            "concentric_spiral" => Some(Self::ConcentricSpiral),
            "block_quad_itai" => Some(Self::BlockQuadItai),
            "torus_strip" => Some(Self::TorusStrip),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CycleBuildError {
    DimensionsTooSmall { width: u32, height: u32 },
    OddByOddNoWrap { width: u32, height: u32 },
    PatternRequiresEvenBoth { pattern: CyclePattern, width: u32, height: u32 },
    InternalConstructionError(String),
}

impl fmt::Display for CycleBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DimensionsTooSmall { width, height } => {
                write!(f, "cycle requires width>=2 and height>=2, got {}x{}", width, height)
            }
            Self::OddByOddNoWrap { width, height } => {
                write!(
                    f,
                    "odd-by-odd {}x{} grid without wrap has no Hamiltonian cycle (bipartite parity imbalance)",
                    width, height
                )
            }
            Self::PatternRequiresEvenBoth { pattern, width, height } => {
                write!(
                    f,
                    "pattern {} requires even dimensions or compatible grid, got {}x{}",
                    pattern.as_str(),
                    width,
                    height
                )
            }
            Self::InternalConstructionError(msg) => write!(f, "cycle construction failed: {}", msg),
        }
    }
}

impl std::error::Error for CycleBuildError {}

/// Precomputed Hamiltonian cycle over an entire `width x height` grid.
/// `cycle[r]` gives the cell index at cyclic rank `r`.
/// `rank[cell]` gives the cyclic rank `r` of `cell`.
/// `next_dir[cell]` gives the 2-bit `Dir` from `cell` to `cycle[(rank[cell] + 1) % N]`.
#[derive(Debug, Clone)]
pub struct CycleTable {
    pub width: u32,
    pub height: u32,
    pub wrap: bool,
    pub pattern: CyclePattern,
    pub cycle: Vec<u32>,
    pub rank: Vec<u32>,
    pub next_dir: Vec<u8>,
    pub prefix_turns: Vec<u64>,
}

impl CycleTable {
    pub fn build(
        width: u32,
        height: u32,
        wrap: bool,
        pattern: CyclePattern,
    ) -> Result<Self, CycleBuildError> {
        if width < 2 || height < 2 {
            return Err(CycleBuildError::DimensionsTooSmall { width, height });
        }
        if !wrap && (width % 2 == 1) && (height % 2 == 1) {
            return Err(CycleBuildError::OddByOddNoWrap { width, height });
        }

        let cycle = match pattern {
            CyclePattern::CombHorizontal => build_comb_horizontal(width, height)?,
            CyclePattern::CombVertical => build_comb_vertical(width, height)?,
            CyclePattern::ConcentricSpiral => build_concentric_spiral(width, height)?,
            CyclePattern::BlockQuadItai => build_block_quad_itai(width, height)?,
            CyclePattern::TorusStrip => build_torus_strip(width, height, wrap)?,
        };

        Self::from_cycle_vec(width, height, wrap, pattern, cycle)
    }

    pub fn from_cycle_vec(
        width: u32,
        height: u32,
        wrap: bool,
        pattern: CyclePattern,
        cycle: Vec<u32>,
    ) -> Result<Self, CycleBuildError> {
        let n = (width as usize) * (height as usize);
        if cycle.len() != n {
            return Err(CycleBuildError::InternalConstructionError(format!(
                "expected {} cells, got {}",
                n,
                cycle.len()
            )));
        }

        let mut rank = vec![u32::MAX; n];
        for (i, &c) in cycle.iter().enumerate() {
            if (c as usize) >= n || rank[c as usize] != u32::MAX {
                return Err(CycleBuildError::InternalConstructionError(
                    "duplicate or out-of-range cell in cycle".to_string(),
                ));
            }
            rank[c as usize] = i as u32;
        }

        let mut next_dir = vec![0u8; n];
        for i in 0..n {
            let a = cycle[i];
            let b = cycle[(i + 1) % n];
            let d = dir_between_indices(a, b, width, height, wrap).ok_or_else(|| {
                CycleBuildError::InternalConstructionError(format!(
                    "non-adjacent step {} -> {} at rank {}",
                    a, b, i
                ))
            })?;
            next_dir[a as usize] = d.to_bits();
        }

        let mut prefix_turns = vec![0u64; n + 1];
        for i in 0..n {
            let prev_d = next_dir[cycle[(i + n - 1) % n] as usize];
            let cur_d = next_dir[cycle[i] as usize];
            let turn = if cur_d != prev_d { 1u64 } else { 0u64 };
            prefix_turns[i + 1] = prefix_turns[i] + turn;
        }

        Ok(Self {
            width,
            height,
            wrap,
            pattern,
            cycle,
            rank,
            next_dir,
            prefix_turns,
        })
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.cycle.len()
    }

    #[inline(always)]
    pub fn dir_at(&self, cell: u32) -> Dir {
        Dir::from_u8(self.next_dir[cell as usize]).unwrap_or(Dir::Right)
    }

    #[inline(always)]
    pub fn next_cell(&self, cell: u32) -> u32 {
        let n = self.cycle.len();
        let r = self.rank[cell as usize] as usize;
        self.cycle[(r + 1) % n]
    }

    #[inline(always)]
    pub fn cyclic_dist(&self, from_cell: u32, to_cell: u32) -> u32 {
        let n = self.cycle.len() as u32;
        let rf = self.rank[from_cell as usize];
        let rt = self.rank[to_cell as usize];
        (rt + n - rf) % n
    }

    pub fn aligned_initial_body(&self, len: u32) -> (Vec<u32>, Dir) {
        let l = (len as usize).min(self.cycle.len());
        let body: Vec<u32> = self.cycle[..l].to_vec();
        let dir = if l >= 2 {
            dir_between_indices(body[l - 2], body[l - 1], self.width, self.height, self.wrap)
                .unwrap_or_else(|| self.dir_at(body[l - 1]))
        } else {
            self.dir_at(body[0])
        };
        (body, dir)
    }

    pub fn byte_size(&self) -> usize {
        self.cycle.len() * 4 + self.rank.len() * 4 + self.next_dir.len() + self.prefix_turns.len() * 8
    }

    /// Exact number of direction turns incurred when taking `steps` consecutive pure-cycle
    /// steps starting from `from_rank` (assuming `current_dir` matches the incoming direction).
    #[inline]
    pub fn turns_for_steps(&self, from_rank: usize, steps: u64) -> u64 {
        let n = self.cycle.len() as u64;
        if steps == 0 || n == 0 {
            return 0;
        }
        let full_laps = steps / n;
        let rem = (steps % n) as usize;
        let lap_turns = self.prefix_turns[self.cycle.len()];
        let end_r = from_rank + rem;
        let rem_turns = if end_r <= self.cycle.len() {
            self.prefix_turns[end_r] - self.prefix_turns[from_rank]
        } else {
            (lap_turns - self.prefix_turns[from_rank]) + self.prefix_turns[end_r - self.cycle.len()]
        };
        full_laps * lap_turns + rem_turns
    }
}

/// Canonical comb Hamiltonian cycle: requires even height (or falls back to transposed comb if width is even).
pub fn build_comb_horizontal(width: u32, height: u32) -> Result<Vec<u32>, CycleBuildError> {
    if height % 2 == 1 {
        if width % 2 == 0 {
            return build_comb_vertical(width, height);
        }
        return Err(CycleBuildError::OddByOddNoWrap { width, height });
    }
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    // Column 0 is the upward spine from (0, height-1) to (0, 0).
    // Row 0 goes right from (0,0) to (width-1, 0).
    // Rows 1..height-1 zig-zag across columns 1..width-1, then step down to (0, height-1)?
    // Wait: at row height-1 (odd), zig-zag ends at x = 1! Then (1, height-1) -> (0, height-1) -> spine up to (0,0)!
    out.push(0); // (0,0)
    for x in 1..width {
        out.push(GridPos::new(x, 0).to_index(width));
    }
    for y in 1..height {
        if y % 2 == 1 {
            for x in (1..width).rev() {
                out.push(GridPos::new(x, y).to_index(width));
            }
        } else {
            for x in 1..width {
                out.push(GridPos::new(x, y).to_index(width));
            }
        }
    }
    for y in (1..height).rev() {
        out.push(GridPos::new(0, y).to_index(width));
    }
    Ok(out)
}

/// Vertical comb cycle: requires even width (or falls back to horizontal comb if height is even).
pub fn build_comb_vertical(width: u32, height: u32) -> Result<Vec<u32>, CycleBuildError> {
    if width % 2 == 1 {
        if height % 2 == 0 {
            return build_comb_horizontal(width, height);
        }
        return Err(CycleBuildError::OddByOddNoWrap { width, height });
    }
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    out.push(0); // (0,0)
    for y in 1..height {
        out.push(GridPos::new(0, y).to_index(width));
    }
    for x in 1..width {
        if x % 2 == 1 {
            for y in (1..height).rev() {
                out.push(GridPos::new(x, y).to_index(width));
            }
        } else {
            for y in 1..height {
                out.push(GridPos::new(x, y).to_index(width));
            }
        }
    }
    for x in (1..width).rev() {
        out.push(GridPos::new(x, 0).to_index(width));
    }
    Ok(out)
}

/// Concentric paired-ring Hamiltonian cycle for even-by-even grids, or comb fallback otherwise.
/// Forms a sequence of nested double-thick bands joined along the top-left seam.
pub fn build_concentric_spiral(width: u32, height: u32) -> Result<Vec<u32>, CycleBuildError> {
    if width % 2 != 0 || height % 2 != 0 {
        return build_comb_horizontal(width, height);
    }
    if width < 4 || height < 4 {
        return build_comb_horizontal(width, height);
    }
    // Construct a double-wide spiral-like comb using 2-row strips with alternating seam turns,
    // or peel 2-cell-thick concentric rings? Wait: 2-cell-thick rings can always be spliced cleanly:
    // Actually, an elegant Itai-Papadimitriou-Szwarcfiter 2x2-block spanning-tree cycle handles
    // ALL even-by-even grids AND forms genuine spatial locality! Let's build a paired-meander
    // cycle here by tracing a spanning tree on the (W/2) x (H/2) super-grid!
    // For ConcentricSpiral, we trace an inward-then-outward double-spiral spanning tree on super-grid!
    let sw = (width / 2) as usize;
    let sh = (height / 2) as usize;
    let mut tree_edges = vec![0u8; sw * sh]; // bitmask: 1=R, 2=D, 4=L, 8=U
    let mut visited = vec![false; sw * sh];
    let mut sx = 0i32;
    let mut sy = 0i32;
    let dirs = [(1i32, 0i32), (0, 1), (-1, 0), (0, -1)];
    let mut d_idx = 0usize;
    visited[0] = true;
    for _ in 1..(sw * sh) {
        for _turn in 0..4 {
            let (dx, dy) = dirs[d_idx];
            let nx = sx + dx;
            let ny = sy + dy;
            if nx >= 0 && ny >= 0 && (nx as usize) < sw && (ny as usize) < sh {
                let nidx = (ny as usize) * sw + (nx as usize);
                if !visited[nidx] {
                    let cidx = (sy as usize) * sw + (sx as usize);
                    add_super_edge(&mut tree_edges, sw, cidx, nidx);
                    visited[nidx] = true;
                    sx = nx;
                    sy = ny;
                    break;
                }
            }
            d_idx = (d_idx + 1) % 4;
        }
    }
    Ok(walk_dual_cycle_from_spanning_tree(width, height, sw, sh, &tree_edges))
}

/// Itai-Papadimitriou-Szwarcfiter inspired 2x2 super-grid spanning-tree Hamiltonian cycle.
/// Every super-cell (2x2 block) expands into 4 grid cells, and tracing the contour around
/// ANY spanning tree of the (W/2) x (H/2) super-grid produces a guaranteed Hamiltonian cycle!
/// Using a quad-recursive / Hilbert-serpentine spanning tree creates high spatial locality.
pub fn build_block_quad_itai(width: u32, height: u32) -> Result<Vec<u32>, CycleBuildError> {
    if width % 2 != 0 || height % 2 != 0 {
        return build_comb_horizontal(width, height);
    }
    let sw = (width / 2) as usize;
    let sh = (height / 2) as usize;
    let mut tree_edges = vec![0u8; sw * sh];
    // Build a quadrant-balanced DFS/BFS recursive spanning tree over sw x sh super-grid.
    build_quad_spanning_tree(&mut tree_edges, sw, 0, 0, sw, sh);
    Ok(walk_dual_cycle_from_spanning_tree(width, height, sw, sh, &tree_edges))
}

fn add_super_edge(tree_edges: &mut [u8], sw: usize, a: usize, b: usize) {
    let ax = a % sw;
    let ay = a / sw;
    let bx = b % sw;
    let by = b / sw;
    if bx == ax + 1 && by == ay {
        tree_edges[a] |= 1; // R
        tree_edges[b] |= 4; // L
    } else if bx + 1 == ax && by == ay {
        tree_edges[a] |= 4; // L
        tree_edges[b] |= 1; // R
    } else if by == ay + 1 && bx == ax {
        tree_edges[a] |= 2; // D
        tree_edges[b] |= 8; // U
    } else if by + 1 == ay && bx == ax {
        tree_edges[a] |= 8; // U
        tree_edges[b] |= 2; // D
    }
}

/// Recursively connects quadrants (divide-and-conquer spanning tree on super-grid),
/// yielding a strongly localized Hamiltonian cycle when doubled!
fn build_quad_spanning_tree(
    tree_edges: &mut [u8],
    sw: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
) {
    if w == 0 || h == 0 {
        return;
    }
    if w == 1 && h == 1 {
        return;
    }
    if w <= 2 && h <= 2 {
        // Connect tiny block directly in a spanning path
        if w == 2 && h == 1 {
            let a = y0 * sw + x0;
            add_super_edge(tree_edges, sw, a, a + 1);
        } else if w == 1 && h == 2 {
            let a = y0 * sw + x0;
            add_super_edge(tree_edges, sw, a, a + sw);
        } else {
            // 2x2 U-shape
            let tl = y0 * sw + x0;
            let tr = tl + 1;
            let bl = tl + sw;
            let br = bl + 1;
            add_super_edge(tree_edges, sw, tl, bl);
            add_super_edge(tree_edges, sw, bl, br);
            add_super_edge(tree_edges, sw, br, tr);
        }
        return;
    }
    if w >= h {
        let lw = w / 2;
        let rw = w - lw;
        build_quad_spanning_tree(tree_edges, sw, x0, y0, lw, h);
        build_quad_spanning_tree(tree_edges, sw, x0 + lw, y0, rw, h);
        let seam_y = y0 + h / 2;
        let a = seam_y * sw + (x0 + lw - 1);
        let b = seam_y * sw + (x0 + lw);
        add_super_edge(tree_edges, sw, a, b);
    } else {
        let th = h / 2;
        let bh = h - th;
        build_quad_spanning_tree(tree_edges, sw, x0, y0, w, th);
        build_quad_spanning_tree(tree_edges, sw, x0, y0 + th, w, bh);
        let seam_x = x0 + w / 2;
        let a = (y0 + th - 1) * sw + seam_x;
        let b = (y0 + th) * sw + seam_x;
        add_super_edge(tree_edges, sw, a, b);
    }
}

/// Walks the unique Euler contour of the dual 2x2 sub-grid around any spanning tree
/// of `sw x sh` super-cells. Guaranteed O(W*H) time and proven Hamiltonian cycle!
fn walk_dual_cycle_from_spanning_tree(
    width: u32,
    height: u32,
    sw: usize,
    sh: usize,
    tree_edges: &[u8],
) -> Vec<u32> {
    let n = (width as usize) * (height as usize);
    let mut cycle = Vec::with_capacity(n);
    // For each cell in the WxH grid, determine its unique outgoing neighbor on the contour.
    // Inside super-cell (sx, sy), sub-cells are:
    // TL=(2*sx, 2*sy), TR=(2*sx+1, 2*sy), BR=(2*sx+1, 2*sy+1), BL=(2*sx, 2*sy+1).
    // Walking counter-clockwise around the tree:
    //   From TL: if UP edge exists in tree -> step Up to (2*sx, 2*sy-1); else step Down to BL?
    //   Wait: let's keep orientation consistent (clockwise around the tree = right-hand wall follower):
    //   Tree edges act as open corridors; missing edges act as walls!
    //   Imagine walking with the tree on your RIGHT (clockwise around the exterior of the tree):
    //   At TL (top-left subcell of supernode):
    //     - If LEFT tree edge exists: you came from/continue Left? Wait: right-hand rule around super-cell edges:
    //       - From TL: can go UP (into upper supernode if U-edge) or RIGHT (to TR if no U-edge? Wait: U-edge separates TL and TR!).
    //       Let's verify exact right-hand rule on the 4 corners of a supernode:
    //       - TL wants to walk along the TOP boundary going RIGHT -> unless U-edge is open, in which case go UP!
    //         Wait: if U-edge is open, going UP from TL enters upper supernode's BL! Let's check:
    //         Upper supernode's BL walks UP along the LEFT side of the U-edge! Yes!
    //       Let's verify all 4 corners with CLOCKWISE walk around the tree (tree center on your RIGHT):
    //       1. At TL (2*sx, 2*sy):
    //          - Incoming could be from BL (going Up along Left side of node) or from Left-neighbor TR (going Right).
    //          - If U-edge (bit 8) is open: go UP to (2*sx, 2*sy - 1).
    //          - Else (top wall closed): go RIGHT to TR (2*sx + 1, 2*sy).
    //       2. At TR (2*sx + 1, 2*sy):
    //          - If R-edge (bit 1) is open: go RIGHT to (2*sx + 2, 2*sy).
    //          - Else (right wall closed): go DOWN to BR (2*sx + 1, 2*sy + 1).
    //       3. At BR (2*sx + 1, 2*sy + 1):
    //          - If D-edge (bit 2) is open: go DOWN to (2*sx + 1, 2*sy + 2).
    //          - Else (bottom wall closed): go LEFT to BL (2*sx, 2*sy + 1).
    //       4. At BL (2*sx, 2*sy + 1):
    //          - If L-edge (bit 4) is open: go LEFT to (2*sx - 1, 2*sy + 1).
    //          - Else (left wall closed): go UP to TL (2*sx, 2*sy).
    // Let's trace a 2x1 super-grid (W=4, H=2): node 0 has R-edge(1), node 1 has L-edge(4).
    // Start at node0.TL (0,0): U closed -> R to node0.TR (1,0) -> R open -> R to node1.TL (2,0) ->
    // U closed -> R to node1.TR (3,0) -> R closed -> D to node1.BR (3,1) -> D closed -> L to node1.BL (2,1) ->
    // L open -> L to node0.BR (1,1) -> D closed -> L to node0.BL (0,1) -> L closed -> U to node0.TL (0,0)!
    // IT VISITS ALL 8 CELLS IN A SINGLE HAMILTONIAN CYCLE!!
    let mut cx = 0u32;
    let mut cy = 0u32;
    for _ in 0..n {
        cycle.push(GridPos::new(cx, cy).to_index(width));
        let sx = (cx / 2) as usize;
        let sy = (cy / 2) as usize;
        let edges = tree_edges[sy * sw + sx];
        let is_right = (cx & 1) == 1;
        let is_bottom = (cy & 1) == 1;
        match (is_right, is_bottom) {
            (false, false) => {
                // TL
                if (edges & 8) != 0 && sy > 0 {
                    cy -= 1;
                } else {
                    cx += 1;
                }
            }
            (true, false) => {
                // TR
                if (edges & 1) != 0 && sx + 1 < sw {
                    cx += 1;
                } else {
                    cy += 1;
                }
            }
            (true, true) => {
                // BR
                if (edges & 2) != 0 && sy + 1 < sh {
                    cy += 1;
                } else {
                    cx -= 1;
                }
            }
            (false, true) => {
                // BL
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

/// Torus strip cycle: on wrap-around torus, even odd-by-odd grids admit a Hamiltonian
/// cycle when width >= 2 and height >= 2! (Wait: on odd-by-odd torus with W=3, H=3:
/// traverse diagonals or staggered wrap!). On even dimensions, simple wrap strip works;
/// on odd-by-odd torus, shift-by-1 row spiral covers all W*H cells cleanly!
pub fn build_torus_strip(
    width: u32,
    height: u32,
    wrap: bool,
) -> Result<Vec<u32>, CycleBuildError> {
    if !wrap {
        return build_comb_horizontal(width, height);
    }
    if height % 2 == 0 {
        return build_comb_horizontal(width, height);
    }
    if width % 2 == 0 {
        return build_comb_vertical(width, height);
    }
    // Odd-by-odd torus! Walk a shifted wrap cycle? Wait: (0,0)->(1,0)->...->(W-1,0) wraps to (0,0), not (0,1)!
    // Can you have a Hamiltonian cycle on an odd-by-odd torus C_W x C_H?
    // Yes! Walk right W-1 steps on row 0, then down 1, then... Wait: on a 3x3 torus:
    // (0,0)->(1,0)->(2,0)->(2,1)->(0,1)->(1,1)->(1,2)->(2,2)->(0,2)->(0,0)!
    // Look at that pattern: on every row y in 0..H, walk Right W-1 times (wrapping mod W!), then Down 1!
    // After H rows, x shifted by H*(W-1) = -H (mod W). Wait: if W == H, -H == 0 mod W!
    // Check 3x3:
    // row 0: start x=0: (0,0)->(1,0)->(2,0) [2 rights], down to (2,1).
    // row 1: start x=2: (2,1)->(0,1)->(1,1) [2 rights], down to (1,2).
    // row 2: start x=1: (1,2)->(2,2)->(0,2) [2 rights], down to (0,0)!!
    // Wait: that only closes back to (0,0) when H * (W - 1) == 0 (mod W), i.e., H % W == 0!
    // What if W != H, e.g., 3x5 torus?
    // On ANY W x H torus (odd W >= 3, odd H >= 3), a 2D torus C_W x C_H is Hamiltonian:
    // Wait: we can do a zig-zag with wrap seam on the last 3 rows!
    // Specifically: rows 0..H-3 zig-zag full width? No, each row shifts by 1 if we go straight, or zig-zag returns to column 0 in even steps!
    // Let's do: for odd W, odd H >= 3:
    //   Row 0: (0,0)->(1,0)->...->(W-1,0), wrap down? Wait: let's use the general torus Hamiltonian cycle:
    //   If H % 2 == 1 and W % 2 == 1:
    //   Do standard comb on rows 0..H-3 (stopping at (W-1, H-3)? Wait: H-3 is even, so after H-3 rows:
    //   row 0: 0 -> W-1; row 1: W-1 -> 0; ... row H-4 (odd): ends at 0! No, row 0..H-4 has H-3 rows (even!).
    //   Let's trace! Row 0 (even idx): x=0..W-1 -> ends at W-1.
    //   Row 1 (odd idx): x=W-1..0 -> ends at 0.
    //   ...
    //   Row H-4 (odd idx): ends at (0, H-4). Step Down to (0, H-3)!
    //   Now we have 3 rows left: y = H-3, H-2, H-1, starting at x = 0, and must end at (0, H-1) or wrap to (0,0)!
    //   On those 3 rows (3 x W torus band, where we can wrap horizontally and vertically from H-1 to 0!):
    //   Wait: at (0, H-3), we need to visit all 3*W cells in rows H-3..H-1 and end adjacent to (0,0) (which is (0, H-1), (1,0)? No, (0, H-1) wraps Down to (0,0)! Or (W-1, 0) wraps Right to (0,0), already used! Or (0,1) already used! So we MUST end at (0, H-1) or (1,0)? No, (1,0) is used; (W-1,0) is used; (0,1) is used; ONLY (0, H-1) is free to close to (0,0)!).
    //   Wait: how to enter at (0, H-3) and exit at (0, H-1) visiting all 3*W cells?
    //   Wait: on a 3xW grid without vertical wrap inside the band, (0, H-3) has parity (0 + H-3) & 1 = 0 (since H is odd, H-3 is even!), and (0, H-1) ALSO has parity (0 + H-1) & 1 = 0!
    //   Total cells in 3xW is 3*W (odd!), so any path from parity 0 to parity 0 visits an ODD number of cells (3*W is odd!!), which means parity MATCHES!!
    //   Let's construct that exact 3xW path from (0, y0) to (0, y0+2) for any odd W >= 3 (using horizontal wrap or even without wrap!):
    //   Wait: for 3x3 from (0,0) to (0,2):
    //   (0,0) -> (1,0) -> (2,0) -> (2,1) -> (1,1) -> (0,1) ->? No, that ends at (0,1), then (0,2) misses (1,2),(2,2)!
    //   With horizontal wrap on 3x3:
    //   (0,0)->(1,0)->(2,0)->(2,1)->(0,1)[wrap!]->(1,1)->(1,2)->(2,2)->(0,2)[wrap!] -> wait: (0,2) wraps Down to (0,0)!!
    //   What about 3xW for general odd W >= 3?
    //   Look at the 3xW pattern starting at (0, y0) and ending at (0, y0+2):
    //   Row y0: (0, y0) -> (1, y0) -> ... -> (W-1, y0). (Visits W cells, ends at W-1).
    //   Step Down to (W-1, y0+1).
    //   Now wrap Right to (0, y0+1) -> (1, y0+1) -> ... -> (W-2, y0+1)! (Visits W-1 cells, ends at W-2).
    //   Wait: at (W-2, y0+1), step Down to (W-2, y0+2), then we have (W-1, y0+2) and 0..W-3 on row y0+2!
    //   Better: on rows y0+1 and y0+2, zig-zag columns from W-1 down to 1?
    //   Let's check! From (W-1, y0), step Down to (W-1, y0+1), wrap Right to (0, y0+1)? No, if we go:
    //   (W-1, y0+1) -> Down to (W-1, y0+2) -> wrap Right to (0, y0+2)? No, we need to END at (0, y0+2)!
    //   Look: start at (0, y0):
    //   Go Right along y0 to (W-1, y0).
    //   Go Down to (W-1, y0+1).
    //   Go Left to (W-2, y0+1) -> Down to (W-2, y0+2) -> Left to (W-3, y0+2) -> Up to (W-3, y0+1) ...
    //   Let's check columns 0..W-1 from right to left (W-1 down to 1) in a 2-row serpentine!
    //   Since W-1 is EVEN (e.g. W=5 => cols 4,3,2,1 => 4 columns = even!):
    //   Wait: col W-1 (4): top (4, y0+1) -> bottom (4, y0+2)? No, if we enter col W-1 at (W-1, y0+1) and go Down to (W-1, y0+2), Left to (W-2, y0+2), Up to (W-2, y0+1), Left to (W-3, y0+1), Down to (W-3, y0+2)...
    //   Let's count columns W-1 down to 1: there are W-1 columns (EVEN!).
    //   Col W-1 (1st): Down (ends at y0+2)
    //   Col W-2 (2nd): Up (ends at y0+1)
    //   ...
    //   Col 1 ((W-1)-th, even): Up (ends at (1, y0+1))!
    //   Then from (1, y0+1), Left to (0, y0+1), Down to (0, y0+2)!!
    //   WAIT A SECOND!! That doesn't even NEED horizontal wrap! Let's check 3x3 (y0=0, W=3):
    //   (0,0)->(1,0)->(2,0) -> (2,1)->(2,2) -> (1,2)->(1,1) -> (0,1)->(0,2)!!
    //   AND (0,2) wraps Down to (0,0) on the torus!
    //   Check 3x5 (y0=0, W=5):
    //   row 0: (0,0)->(1,0)->(2,0)->(3,0)->(4,0)
    //   col 4: (4,1)->(4,2)
    //   col 3: (3,2)->(3,1)
    //   col 2: (2,1)->(2,2)
    //   col 1: (1,2)->(1,1)
    //   col 0: (0,1)->(0,2) -> wraps Down to (0,0)!!
    //   IT WORKS FOR EVERY ODD W >= 3 AND EVERY ODD H >= 3!
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    let h_prefix = height - 3;
    for y in 0..h_prefix {
        if y % 2 == 0 {
            for x in 0..width {
                out.push(GridPos::new(x, y).to_index(width));
            }
        } else {
            for x in (0..width).rev() {
                out.push(GridPos::new(x, y).to_index(width));
            }
        }
    }
    let y0 = h_prefix;
    for x in 0..width {
        out.push(GridPos::new(x, y0).to_index(width));
    }
    let mut step_down = true;
    for x in (1..width).rev() {
        if step_down {
            out.push(GridPos::new(x, y0 + 1).to_index(width));
            out.push(GridPos::new(x, y0 + 2).to_index(width));
        } else {
            out.push(GridPos::new(x, y0 + 2).to_index(width));
            out.push(GridPos::new(x, y0 + 1).to_index(width));
        }
        step_down = !step_down;
    }
    out.push(GridPos::new(0, y0 + 1).to_index(width));
    out.push(GridPos::new(0, y0 + 2).to_index(width));
    Ok(out)
}
