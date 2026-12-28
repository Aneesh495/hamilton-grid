use crate::builder::{CyclePattern, CycleTable};
use crate::competitive::PolicyKind;
use crate::shortcut::ShortcutConfig;
use hg_core::{
    CellKind, DenseSim, DeterministicRng, GameMode, GridPos, ObstaclePreset, RngKind, SimConfig,
    SpawnRule, TopologyKind,
};

/// Constructs a certified `TotalTokenAvoid` simulation on an even-by-even grid (`W >= 8, H >= 8`)
/// where all hazard tokens are placed at well-separated interior coordinates (`>= 2` cells from
/// borders and `>= 4` Manhattan spacing), providing interior hazard separation for the dynamic bypass policy.
/// The dynamic policy is not itself a closed-route proof; use the separate
/// certified perimeter builder for an indefinite zero-contact route.
pub fn build_certified_token_avoid_sim(
    width: u32,
    height: u32,
    snake_len: u32,
    max_tokens: u32,
    seed: u64,
) -> Result<(DenseSim, CycleTable), String> {
    let cycle = CycleTable::build(width, height, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let (init_body, init_dir) = cycle.aligned_initial_body(snake_len);
    let mut cfg = SimConfig::no_growth_board(width, height, seed, 0);
    cfg.mode = GameMode::TotalTokenAvoid;
    cfg.initial_length = snake_len;
    let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, true)
        .map_err(|e| format!("{}", e))?;

    place_certified_interior_hazards(&mut sim, max_tokens, seed);
    Ok((sim, cycle))
}

pub(crate) fn place_certified_interior_hazards(sim: &mut DenseSim, max_tokens: u32, seed: u64) {
    let width = sim.config.width;
    let height = sim.config.height;
    let mut candidates = Vec::new();
    for y in (2..height.saturating_sub(2)).step_by(4) {
        for x in (2..width.saturating_sub(2)).step_by(4) {
            let idx = GridPos::new(x, y).to_index(width);
            if !sim.occ.is_snake(idx) {
                candidates.push(idx);
            }
        }
    }

    let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed ^ 0xa01d_706b);
    let target = (max_tokens as usize).min(candidates.len());
    // Fisher-Yates partial shuffle for deterministic placement
    for i in 0..target {
        let j = i + rng.uniform_u32((candidates.len() - i) as u32) as usize;
        candidates.swap(i, j);
        let cell = candidates[i];
        sim.occ.place_item(cell, CellKind::Hazard);
        sim.hazard_cells.push(cell);
    }

}

#[derive(Debug, Clone)]
pub struct PreregisteredWorkload {
    pub id: String,
    pub description: String,
    pub config: SimConfig,
    pub policy: PolicyKind,
    pub cycle_pattern: CyclePattern,
    pub shortcut_config: ShortcutConfig,
    pub expected_victory: bool,
    pub max_tick_budget: u64,
}

/// Returns the preregistered representative and adversarial workloads for Gate 2 & Gate 4.
pub fn preregistered_workloads() -> Vec<PreregisteredWorkload> {
    vec![
        PreregisteredWorkload {
            id: "rep_1000x1000_full_fill".to_string(),
            description: "Representative 1000x1000 even-by-even uniform food full-fill witness".to_string(),
            config: SimConfig {
                width: 1000,
                height: 1000,
                topology: TopologyKind::BoundedWall,
                mode: GameMode::FiniteStandard,
                rng_kind: RngKind::Xoroshiro256PlusPlus,
                spawn_rule: SpawnRule::UniformFreeCell,
                seed: 20261213,
                initial_length: 3,
                ..SimConfig::default()
            },
            policy: PolicyKind::CertifiedShortcut,
            cycle_pattern: CyclePattern::CombHorizontal,
            shortcut_config: ShortcutConfig {
                pure_cycle_cutoff_bps: 9920,
                base_headroom: 3,
                max_jump_pct: 85,
                minimize_turns: true,
            },
            expected_victory: true,
            max_tick_budget: 2_000_000_000,
        },
        PreregisteredWorkload {
            id: "adv_64x64_opposite_cycle".to_string(),
            description: "Adversarial opposite-cycle food placement on 64x64 grid (completed witness)".to_string(),
            config: SimConfig {
                width: 64,
                height: 64,
                topology: TopologyKind::BoundedWall,
                mode: GameMode::FiniteStandard,
                rng_kind: RngKind::Pcg32,
                spawn_rule: SpawnRule::AdversarialOppositeCycle,
                seed: 987654321,
                initial_length: 3,
                ..SimConfig::default()
            },
            policy: PolicyKind::CertifiedShortcut,
            cycle_pattern: CyclePattern::CombHorizontal,
            shortcut_config: ShortcutConfig {
                pure_cycle_cutoff_bps: 9800,
                base_headroom: 4,
                max_jump_pct: 80,
                minimize_turns: true,
            },
            expected_victory: true,
            max_tick_budget: 30_000_000,
        },
        PreregisteredWorkload {
            id: "adv_200x200_opposite_cycle_budget".to_string(),
            description: "Adversarial 200x200 opposite-cycle bounded tick-budget probe (reports timeout honestly)".to_string(),
            config: SimConfig {
                width: 200,
                height: 200,
                topology: TopologyKind::BoundedWall,
                mode: GameMode::FiniteStandard,
                rng_kind: RngKind::Pcg32,
                spawn_rule: SpawnRule::AdversarialOppositeCycle,
                seed: 987654321,
                initial_length: 3,
                ..SimConfig::default()
            },
            policy: PolicyKind::CertifiedShortcut,
            cycle_pattern: CyclePattern::CombHorizontal,
            shortcut_config: ShortcutConfig {
                pure_cycle_cutoff_bps: 9800,
                base_headroom: 4,
                max_jump_pct: 80,
                minimize_turns: true,
            },
            expected_victory: false,
            max_tick_budget: 2_000_000,
        },
        PreregisteredWorkload {
            id: "rep_64x64_block_itai".to_string(),
            description: "Medium 64x64 full fill using Itai-Papadimitriou-Szwarcfiter 2x2 quad cycle".to_string(),
            config: SimConfig::standard_board(64, 64, 4444),
            policy: PolicyKind::CertifiedShortcut,
            cycle_pattern: CyclePattern::BlockQuadItai,
            shortcut_config: ShortcutConfig::default(),
            expected_victory: true,
            max_tick_budget: 20_000_000,
        },
        PreregisteredWorkload {
            id: "comp_32x32_tail_safe_astar".to_string(),
            description: "Competitive TailSafeAStar benchmark on 32x32 grid".to_string(),
            config: SimConfig::standard_board(32, 32, 7777),
            policy: PolicyKind::TailSafeAStar,
            cycle_pattern: CyclePattern::CombHorizontal,
            shortcut_config: ShortcutConfig::default(),
            expected_victory: false,
            max_tick_budget: 500_000,
        },
        PreregisteredWorkload {
            id: "adv_15x15_odd_blocked".to_string(),
            description: "Adversarial odd-by-odd 15x15 no-wrap blocked obstacle fallback (no cycle proof)".to_string(),
            config: SimConfig {
                width: 15,
                height: 15,
                topology: TopologyKind::BlockedGraph,
                mode: GameMode::FiniteStandard,
                obstacle_preset: ObstaclePreset::SymmetricPillars,
                seed: 31415,
                max_ticks: Some(25_000),
                ..SimConfig::default()
            },
            policy: PolicyKind::TailSafeAStar,
            cycle_pattern: CyclePattern::CombHorizontal,
            shortcut_config: ShortcutConfig::default(),
            expected_victory: false,
            max_tick_budget: 25_000,
        },
    ]
}
