use std::fmt;

pub const SIM_SPEC_VERSION: u32 = 1;
pub const SIM_SPEC_TAG: &str = "SimSpecV1";
pub const MAX_FINITE_DIM: u32 = 4096;
pub const MAX_FINITE_CELLS: u64 = 16_777_216;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TopologyKind {
    BoundedWall = 0,
    TorusWrap = 1,
    BlockedGraph = 2,
    InfiniteChunked = 3,
}

impl TopologyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BoundedWall => "bounded_wall",
            Self::TorusWrap => "torus_wrap",
            Self::BlockedGraph => "blocked_graph",
            Self::InfiniteChunked => "infinite_chunked",
        }
    }

    pub fn from_str(s: &str) -> Result<Self, SpecError> {
        match s {
            "bounded_wall" => Ok(Self::BoundedWall),
            "torus_wrap" => Ok(Self::TorusWrap),
            "blocked_graph" => Ok(Self::BlockedGraph),
            "infinite_chunked" => Ok(Self::InfiniteChunked),
            _ => Err(SpecError::InvalidTopology(s.to_string())),
        }
    }

    pub fn is_finite(self) -> bool {
        !matches!(self, Self::InfiniteChunked)
    }

    pub fn wraps(self) -> bool {
        matches!(self, Self::TorusWrap)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GameMode {
    FiniteStandard = 0,
    EndlessRerun = 1,
    EndlessNoGrowth = 2,
    TotalTokenAvoid = 3,
    InfiniteArena = 4,
}

impl GameMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FiniteStandard => "finite_standard",
            Self::EndlessRerun => "endless_rerun",
            Self::EndlessNoGrowth => "endless_no_growth",
            Self::TotalTokenAvoid => "total_token_avoid",
            Self::InfiniteArena => "infinite_arena",
        }
    }

    pub fn from_str(s: &str) -> Result<Self, SpecError> {
        match s {
            "finite_standard" => Ok(Self::FiniteStandard),
            "endless_rerun" => Ok(Self::EndlessRerun),
            "endless_no_growth" => Ok(Self::EndlessNoGrowth),
            "total_token_avoid" => Ok(Self::TotalTokenAvoid),
            "infinite_arena" => Ok(Self::InfiniteArena),
            _ => Err(SpecError::InvalidGameMode(s.to_string())),
        }
    }

    pub fn grows_on_food(self) -> bool {
        matches!(
            self,
            Self::FiniteStandard | Self::EndlessRerun | Self::InfiniteArena
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TailVacateRule {
    VacateBeforeCollision = 0,
    StrictOccupied = 1,
}

impl TailVacateRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VacateBeforeCollision => "vacate_before_collision",
            Self::StrictOccupied => "strict_occupied",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ReversalPolicy {
    RejectReverseWhenLenGt1 = 0,
    ReverseIsSelfCollision = 1,
}

impl ReversalPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RejectReverseWhenLenGt1 => "reject_reverse_when_len_gt_1",
            Self::ReverseIsSelfCollision => "reverse_is_self_collision",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RngKind {
    SplitMix64 = 0,
    Pcg32 = 1,
    Xoroshiro256PlusPlus = 2,
}

impl RngKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SplitMix64 => "splitmix64",
            Self::Pcg32 => "pcg32",
            Self::Xoroshiro256PlusPlus => "xoroshiro256pp",
        }
    }

    pub fn from_str(s: &str) -> Result<Self, SpecError> {
        match s {
            "splitmix64" => Ok(Self::SplitMix64),
            "pcg32" => Ok(Self::Pcg32),
            "xoroshiro256pp" => Ok(Self::Xoroshiro256PlusPlus),
            _ => Err(SpecError::InvalidRngKind(s.to_string())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SpawnRule {
    UniformFreeCell = 0,
    AdversarialFarCorner = 1,
    AdversarialOppositeCycle = 2,
    CanonicalCombV1 = 3,
}

impl SpawnRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UniformFreeCell => "uniform_free_cell",
            Self::AdversarialFarCorner => "adversarial_far_corner",
            Self::AdversarialOppositeCycle => "adversarial_opposite_cycle",
            Self::CanonicalCombV1 => "canonical_comb_v1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ObstaclePreset {
    None = 0,
    SymmetricPillars = 1,
    CrossGates = 2,
    DeterministicSparse = 3,
}

impl ObstaclePreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SymmetricPillars => "symmetric_pillars",
            Self::CrossGates => "cross_gates",
            Self::DeterministicSparse => "deterministic_sparse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TerminalReason {
    VictoryFullBoard = 1,
    CollisionWall = 2,
    CollisionSelf = 3,
    CollisionObstacle = 4,
    CollisionHazard = 5,
    TickBudgetReached = 6,
    NoFreeSpawn = 7,
    UserAbort = 8,
}

impl TerminalReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VictoryFullBoard => "victory_full_board",
            Self::CollisionWall => "collision_wall",
            Self::CollisionSelf => "collision_self",
            Self::CollisionObstacle => "collision_obstacle",
            Self::CollisionHazard => "collision_hazard",
            Self::TickBudgetReached => "tick_budget_reached",
            Self::NoFreeSpawn => "no_free_spawn",
            Self::UserAbort => "user_abort",
        }
    }

    pub fn is_death(self) -> bool {
        matches!(
            self,
            Self::CollisionWall
                | Self::CollisionSelf
                | Self::CollisionObstacle
                | Self::CollisionHazard
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    ZeroDimension,
    DimensionTooLarge { width: u32, height: u32 },
    InvalidInitialLength(u32),
    ModeTopologyMismatch { mode: GameMode, topology: TopologyKind },
    InvalidTopology(String),
    InvalidGameMode(String),
    InvalidRngKind(String),
    InvalidObstacleDensity(u16),
    UnsupportedCanonicalCombV1,
    CanonicalCombEngineUnavailable,
    InsufficientFreeCells { required: u64, available: u64 },
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroDimension => write!(f, "grid width and height must be positive"),
            Self::DimensionTooLarge { width, height } => {
                write!(f, "grid dimensions {}x{} exceed cap", width, height)
            }
            Self::InvalidInitialLength(len) => {
                write!(f, "initial snake length {} must be >= 1", len)
            }
            Self::ModeTopologyMismatch { mode, topology } => {
                write!(
                    f,
                    "game mode {} is incompatible with topology {}",
                    mode.as_str(),
                    topology.as_str()
                )
            }
            Self::InvalidTopology(s) => write!(f, "unknown topology: {}", s),
            Self::InvalidGameMode(s) => write!(f, "unknown game mode: {}", s),
            Self::InvalidRngKind(s) => write!(f, "unknown RNG kind: {}", s),
            Self::InvalidObstacleDensity(bps) => {
                write!(f, "obstacle density {} bps must be <= 4000", bps)
            }
            Self::CanonicalCombEngineUnavailable => write!(f, "canonical_comb_v1 is not implemented by this simulation engine"),
            Self::UnsupportedCanonicalCombV1 => write!(f, "canonical_comb_v1 requires a bounded, unobstructed finite standard game with unit growth and an even comb dimension"),
            Self::InsufficientFreeCells {
                required,
                available,
            } => write!(
                f,
                "insufficient free cells: required {}, available {}",
                required, available
            ),
        }
    }
}

impl std::error::Error for SpecError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimConfig {
    pub spec_version: u32,
    pub width: u32,
    pub height: u32,
    pub topology: TopologyKind,
    pub mode: GameMode,
    pub tail_rule: TailVacateRule,
    pub reversal_policy: ReversalPolicy,
    pub rng_kind: RngKind,
    pub spawn_rule: SpawnRule,
    pub seed: u64,
    pub initial_length: u32,
    pub growth_per_food: u32,
    pub obstacle_preset: ObstaclePreset,
    pub obstacle_density_bps: u16,
    pub non_growth_pickup_count: u32,
    pub hazard_token_count: u32,
    pub max_ticks: Option<u64>,
    pub chunk_lru_cap: usize,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            spec_version: SIM_SPEC_VERSION,
            width: 1000,
            height: 1000,
            topology: TopologyKind::BoundedWall,
            mode: GameMode::FiniteStandard,
            tail_rule: TailVacateRule::VacateBeforeCollision,
            reversal_policy: ReversalPolicy::RejectReverseWhenLenGt1,
            rng_kind: RngKind::Xoroshiro256PlusPlus,
            spawn_rule: SpawnRule::UniformFreeCell,
            seed: 20261213,
            initial_length: 3,
            growth_per_food: 1,
            obstacle_preset: ObstaclePreset::None,
            obstacle_density_bps: 0,
            non_growth_pickup_count: 0,
            hazard_token_count: 0,
            max_ticks: None,
            chunk_lru_cap: 256,
        }
    }
}

impl SimConfig {
    pub fn standard_board(width: u32, height: u32, seed: u64) -> Self {
        Self {
            width,
            height,
            seed,
            ..Self::default()
        }
    }

    pub fn no_growth_board(width: u32, height: u32, seed: u64, avoid_tokens: u32) -> Self {
        Self {
            width,
            height,
            seed,
            mode: if avoid_tokens > 0 {
                GameMode::TotalTokenAvoid
            } else {
                GameMode::EndlessNoGrowth
            },
            growth_per_food: 0,
            hazard_token_count: avoid_tokens,
            non_growth_pickup_count: if avoid_tokens > 0 { 0 } else { 1 },
            ..Self::default()
        }
    }

    pub fn infinite_arena(seed: u64) -> Self {
        Self {
            width: 0,
            height: 0,
            topology: TopologyKind::InfiniteChunked,
            mode: GameMode::InfiniteArena,
            seed,
            non_growth_pickup_count: 8,
            hazard_token_count: 4,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<(), SpecError> {
        if self.initial_length == 0 {
            return Err(SpecError::InvalidInitialLength(self.initial_length));
        }
        if self.obstacle_density_bps > 4000 {
            return Err(SpecError::InvalidObstacleDensity(self.obstacle_density_bps));
        }
        if self.spawn_rule == SpawnRule::CanonicalCombV1
            && (self.topology != TopologyKind::BoundedWall
                || self.mode != GameMode::FiniteStandard
                || self.width < 2 || self.height < 2
                || (self.width % 2 == 1 && self.height % 2 == 1)
                || self.growth_per_food != 1
                || self.obstacle_preset != ObstaclePreset::None
                || self.hazard_token_count != 0 || self.non_growth_pickup_count != 0)
        {
            return Err(SpecError::UnsupportedCanonicalCombV1);
        }
        if self.topology == TopologyKind::InfiniteChunked {
            if self.mode != GameMode::InfiniteArena {
                return Err(SpecError::ModeTopologyMismatch {
                    mode: self.mode,
                    topology: self.topology,
                });
            }
            return Ok(());
        }
        if self.mode == GameMode::InfiniteArena {
            return Err(SpecError::ModeTopologyMismatch {
                mode: self.mode,
                topology: self.topology,
            });
        }
        if self.width == 0 || self.height == 0 {
            return Err(SpecError::ZeroDimension);
        }
        let cells = (self.width as u64) * (self.height as u64);
        if self.width > MAX_FINITE_DIM
            || self.height > MAX_FINITE_DIM
            || cells > MAX_FINITE_CELLS
        {
            return Err(SpecError::DimensionTooLarge {
                width: self.width,
                height: self.height,
            });
        }
        let needed = (self.initial_length as u64) + (self.hazard_token_count as u64) + 1;
        if cells < needed {
            return Err(SpecError::InsufficientFreeCells {
                required: needed,
                available: cells,
            });
        }
        Ok(())
    }

    pub fn total_cells(&self) -> Option<u64> {
        if self.topology.is_finite() {
            Some((self.width as u64) * (self.height as u64))
        } else {
            None
        }
    }

    pub fn config_fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mix = |acc: &mut u64, v: u64| {
            *acc ^= v;
            *acc = acc.wrapping_mul(0x100000001b3);
        };
        mix(&mut h, self.spec_version as u64);
        mix(&mut h, self.width as u64);
        mix(&mut h, self.height as u64);
        mix(&mut h, self.topology as u64);
        mix(&mut h, self.mode as u64);
        mix(&mut h, self.tail_rule as u64);
        mix(&mut h, self.reversal_policy as u64);
        mix(&mut h, self.rng_kind as u64);
        mix(&mut h, self.spawn_rule as u64);
        mix(&mut h, self.seed);
        mix(&mut h, self.initial_length as u64);
        mix(&mut h, self.growth_per_food as u64);
        mix(&mut h, self.obstacle_preset as u64);
        mix(&mut h, self.obstacle_density_bps as u64);
        mix(&mut h, self.non_growth_pickup_count as u64);
        mix(&mut h, self.hazard_token_count as u64);
        mix(&mut h, self.max_ticks.unwrap_or(u64::MAX));
        h
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryAccounting {
    pub occupancy_bytes: usize,
    pub body_ring_bytes: usize,
    pub free_pool_bytes: usize,
    pub heatmap_bytes: usize,
    pub cycle_aux_bytes: usize,
    pub sparse_chunk_bytes: usize,
}

impl MemoryAccounting {
    pub fn total_bytes(&self) -> usize {
        self.occupancy_bytes
            + self.body_ring_bytes
            + self.free_pool_bytes
            + self.heatmap_bytes
            + self.cycle_aux_bytes
            + self.sparse_chunk_bytes
    }
}
