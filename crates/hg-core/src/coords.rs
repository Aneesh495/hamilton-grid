use crate::spec::TopologyKind;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Dir {
    Up = 0,
    Right = 1,
    Down = 2,
    Left = 3,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

    #[inline(always)]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v & 3 {
            0 => Some(Self::Up),
            1 => Some(Self::Right),
            2 => Some(Self::Down),
            3 => Some(Self::Left),
            _ => None,
        }
    }

    #[inline(always)]
    pub const fn to_bits(self) -> u8 {
        self as u8
    }

    #[inline(always)]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }

    #[inline(always)]
    pub const fn turn_cw(self) -> Self {
        match self {
            Self::Up => Self::Right,
            Self::Right => Self::Down,
            Self::Down => Self::Left,
            Self::Left => Self::Up,
        }
    }

    #[inline(always)]
    pub const fn turn_ccw(self) -> Self {
        match self {
            Self::Up => Self::Left,
            Self::Left => Self::Down,
            Self::Down => Self::Right,
            Self::Right => Self::Up,
        }
    }

    #[inline(always)]
    pub const fn delta(self) -> (i64, i64) {
        match self {
            Self::Up => (0, -1),
            Self::Right => (1, 0),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
        }
    }

    #[inline(always)]
    pub const fn short_char(self) -> char {
        match self {
            Self::Up => 'U',
            Self::Right => 'R',
            Self::Down => 'D',
            Self::Left => 'L',
        }
    }

    pub fn from_char(c: char) -> Option<Self> {
        match c {
            'U' | 'u' | '^' => Some(Self::Up),
            'R' | 'r' | '>' => Some(Self::Right),
            'D' | 'd' | 'v' => Some(Self::Down),
            'L' | 'l' | '<' => Some(Self::Left),
            _ => None,
        }
    }
}

impl fmt::Display for Dir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.short_char())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GridPos {
    pub x: u32,
    pub y: u32,
}

impl GridPos {
    #[inline(always)]
    pub const fn new(x: u32, y: u32) -> Self {
        Self { x, y }
    }

    #[inline(always)]
    pub const fn to_index(self, width: u32) -> u32 {
        self.y * width + self.x
    }

    #[inline(always)]
    pub const fn from_index(idx: u32, width: u32) -> Self {
        Self {
            x: idx % width,
            y: idx / width,
        }
    }

    #[inline(always)]
    pub const fn manhattan(self, other: Self) -> u32 {
        self.x.abs_diff(other.x) + self.y.abs_diff(other.y)
    }

    #[inline(always)]
    pub fn torus_manhattan(self, other: Self, width: u32, height: u32) -> u32 {
        let dx = self.x.abs_diff(other.x);
        let dy = self.y.abs_diff(other.y);
        dx.min(width - dx) + dy.min(height - dy)
    }

    #[inline(always)]
    pub const fn parity(self) -> u8 {
        ((self.x ^ self.y) & 1) as u8
    }

    #[inline(always)]
    pub fn step(self, dir: Dir, width: u32, height: u32, wrap: bool) -> Option<Self> {
        let (dx, dy) = dir.delta();
        let nx = self.x as i64 + dx;
        let ny = self.y as i64 + dy;
        if wrap {
            let wx = nx.rem_euclid(width as i64) as u32;
            let wy = ny.rem_euclid(height as i64) as u32;
            Some(Self::new(wx, wy))
        } else if nx >= 0 && ny >= 0 && (nx as u32) < width && (ny as u32) < height {
            Some(Self::new(nx as u32, ny as u32))
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn to_world(self) -> WorldPos {
        WorldPos::new(self.x as i64, self.y as i64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorldPos {
    pub x: i64,
    pub y: i64,
}

impl WorldPos {
    #[inline(always)]
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }

    #[inline(always)]
    pub const fn step_unbounded(self, dir: Dir) -> Self {
        let (dx, dy) = dir.delta();
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }

    #[inline(always)]
    pub const fn manhattan(self, other: Self) -> u64 {
        self.x.abs_diff(other.x) + self.y.abs_diff(other.y)
    }

    #[inline(always)]
    pub fn direction_to(self, next: Self, width: u32, height: u32, topology: TopologyKind) -> Option<Dir> {
        if topology == TopologyKind::InfiniteChunked {
            let dx = next.x.checked_sub(self.x)?;
            let dy = next.y.checked_sub(self.y)?;
            return match (dx, dy) {
                (0, -1) => Some(Dir::Up),
                (1, 0) => Some(Dir::Right),
                (0, 1) => Some(Dir::Down),
                (-1, 0) => Some(Dir::Left),
                _ => None,
            };
        }
        let valid = |p: Self| {
            p.x >= 0 && p.y >= 0 && p.x < i64::from(width) && p.y < i64::from(height)
        };
        if !valid(self) || !valid(next) {
            return None;
        }
        let wrap = topology.wraps();
        let p0 = GridPos::new(self.x as u32, self.y as u32);
        let p1 = GridPos::new(next.x as u32, next.y as u32);
        for d in Dir::ALL {
            if p0.step(d, width, height, wrap) == Some(p1) {
                return Some(d);
            }
        }
        None
    }

    #[inline(always)]
    pub const fn chunk_coord(self, chunk_size: i64) -> (i32, i32) {
        (
            self.x.div_euclid(chunk_size) as i32,
            self.y.div_euclid(chunk_size) as i32,
        )
    }

    #[inline(always)]
    pub const fn chunk_local(self, chunk_size: i64) -> (u8, u8) {
        (
            self.x.rem_euclid(chunk_size) as u8,
            self.y.rem_euclid(chunk_size) as u8,
        )
    }
}

#[inline(always)]
pub fn step_index(idx: u32, dir: Dir, width: u32, height: u32, wrap: bool) -> Option<u32> {
    let x = idx % width;
    let y = idx / width;
    match dir {
        Dir::Up => {
            if y > 0 {
                Some(idx - width)
            } else if wrap {
                Some((height - 1) * width + x)
            } else {
                None
            }
        }
        Dir::Right => {
            if x + 1 < width {
                Some(idx + 1)
            } else if wrap {
                Some(y * width)
            } else {
                None
            }
        }
        Dir::Down => {
            if y + 1 < height {
                Some(idx + width)
            } else if wrap {
                Some(x)
            } else {
                None
            }
        }
        Dir::Left => {
            if x > 0 {
                Some(idx - 1)
            } else if wrap {
                Some(y * width + (width - 1))
            } else {
                None
            }
        }
    }
}

#[inline(always)]
pub fn morton_encode_u16(x: u16, y: u16) -> u32 {
    fn spread(v: u16) -> u32 {
        let mut x = v as u32;
        x = (x | (x << 8)) & 0x00ff_00ff;
        x = (x | (x << 4)) & 0x0f0f_0f0f;
        x = (x | (x << 2)) & 0x3333_3333;
        x = (x | (x << 1)) & 0x5555_5555;
        x
    }
    spread(x) | (spread(y) << 1)
}

#[inline(always)]
pub fn morton_decode_u16(code: u32) -> (u16, u16) {
    fn compact(mut x: u32) -> u16 {
        x &= 0x5555_5555;
        x = (x | (x >> 1)) & 0x3333_3333;
        x = (x | (x >> 2)) & 0x0f0f_0f0f;
        x = (x | (x >> 4)) & 0x00ff_00ff;
        x = (x | (x >> 8)) & 0x0000_ffff;
        x as u16
    }
    (compact(code), compact(code >> 1))
}

#[inline(always)]
pub fn are_adjacent(a: u32, b: u32, width: u32, height: u32, wrap: bool) -> bool {
    for d in Dir::ALL {
        if step_index(a, d, width, height, wrap) == Some(b) {
            return true;
        }
    }
    false
}

#[inline(always)]
pub fn dir_between_indices(a: u32, b: u32, width: u32, height: u32, wrap: bool) -> Option<Dir> {
    for d in Dir::ALL {
        if step_index(a, d, width, height, wrap) == Some(b) {
            return Some(d);
        }
    }
    None
}

#[cfg(test)]
mod coordinate_domain_tests {
    use super::*;

    #[test]
    fn finite_direction_does_not_alias_out_of_domain_world_coordinates() {
        let topology = TopologyKind::BoundedWall;
        let origin = WorldPos::new(0, 0);
        let right = WorldPos::new(1, 0);
        assert_eq!(origin.direction_to(right, 4, 4, topology), Some(Dir::Right));
        for invalid in [WorldPos::new(1_i64 << 32, 0), WorldPos::new(4, 0), WorldPos::new(-1, 0)] {
            assert_eq!(invalid.direction_to(right, 4, 4, topology), None);
        }
        assert_eq!(origin.direction_to(WorldPos::new((1_i64 << 32) + 1, 0), 4, 4, topology), None);
        assert_eq!(origin.direction_to(right, 0, 4, TopologyKind::TorusWrap), None);
        assert_eq!(WorldPos::new(3, 0).direction_to(origin, 4, 4, TopologyKind::TorusWrap), Some(Dir::Right));
        assert_eq!(WorldPos::new(i64::MIN, 0).direction_to(WorldPos::new(i64::MAX, 0), 0, 0, TopologyKind::InfiniteChunked), None);
    }
}
