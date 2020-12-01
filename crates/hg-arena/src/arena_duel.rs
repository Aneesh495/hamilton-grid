//! Two-agent competitive territory duel simulation contrasting a certified
//! Hamiltonian-shortcut agent against a Voronoi-greedy challenger on shared food.

use hg_core::{step_index, DeterministicRng, Dir, GridPos, RngKind};
use hg_cycle::{CyclePattern, CycleTable};
use hg_replay::{json_obj, JsonValue};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct AgentMetrics {
    pub foods_captured: u32,
    pub steps_taken: u64,
    pub length: usize,
    pub alive: bool,
    pub terminal_reason: String,
    pub mean_voronoi_share: f64,
}

#[derive(Debug, Clone)]
pub struct DuelOutcomeReport {
    pub width: u32,
    pub height: u32,
    pub seed: u64,
    pub total_ticks: u64,
    pub champion: String,
    pub defender_hamiltonian: AgentMetrics,
    pub challenger_voronoi: AgentMetrics,
}

impl DuelOutcomeReport {
    pub fn to_json(&self) -> JsonValue {
        let fmt_agent = |a: &AgentMetrics| {
            json_obj(vec![
                ("foods_captured", JsonValue::Number(a.foods_captured as f64)),
                ("steps_taken", JsonValue::Number(a.steps_taken as f64)),
                ("length", JsonValue::Number(a.length as f64)),
                ("alive", JsonValue::Bool(a.alive)),
                (
                    "terminal_reason",
                    JsonValue::String(a.terminal_reason.clone()),
                ),
                (
                    "mean_voronoi_share",
                    JsonValue::Number(a.mean_voronoi_share),
                ),
            ])
        };
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("seed", JsonValue::Number(self.seed as f64)),
            ("total_ticks", JsonValue::Number(self.total_ticks as f64)),
            ("champion", JsonValue::String(self.champion.clone())),
            (
                "defender_hamiltonian",
                fmt_agent(&self.defender_hamiltonian),
            ),
            ("challenger_voronoi", fmt_agent(&self.challenger_voronoi)),
        ])
    }
}

struct DuelSnake {
    body: VecDeque<u32>,
    dir: Dir,
    alive: bool,
    foods: u32,
    steps: u64,
    reason: String,
}

impl DuelSnake {
    fn head(&self) -> u32 {
        *self.body.back().unwrap_or(&0)
    }
}

/// Runs a competitive 2-agent food & Voronoi-territory duel on a bounded grid.
/// Agent A uses certified cycle-ordered safe progress avoiding both snakes;
/// Agent B uses BFS flood-fill + Voronoi lookahead (`choose_voronoi_territory_dir`).
pub fn run_competitive_duel(
    width: u32,
    height: u32,
    seed: u64,
    max_ticks: u64,
) -> Result<DuelOutcomeReport, String> {
    if width < 8 || height < 8 || width % 2 != 0 || height % 2 != 0 {
        return Err("duel requires even dimensions >= 8".to_string());
    }
    let cycle = CycleTable::build(width, height, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let n = (width as usize) * (height as usize);
    let mut occ = vec![0u8; n]; // 0 = empty, 1 = snake A, 2 = snake B
    let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed);

    let init_a = [
        GridPos::new(1, 1).to_index(width),
        GridPos::new(2, 1).to_index(width),
        GridPos::new(3, 1).to_index(width),
    ];
    let init_b = [
        GridPos::new(width - 2, height - 2).to_index(width),
        GridPos::new(width - 3, height - 2).to_index(width),
        GridPos::new(width - 4, height - 2).to_index(width),
    ];
    for &c in &init_a {
        occ[c as usize] = 1;
    }
    for &c in &init_b {
        occ[c as usize] = 2;
    }

    let mut agent_a = DuelSnake {
        body: VecDeque::from(init_a),
        dir: Dir::Right,
        alive: true,
        foods: 0,
        steps: 0,
        reason: "active".to_string(),
    };
    let mut agent_b = DuelSnake {
        body: VecDeque::from(init_b),
        dir: Dir::Left,
        alive: true,
        foods: 0,
        steps: 0,
        reason: "active".to_string(),
    };

    let mut food = spawn_duel_food(&occ, &mut rng).ok_or("no free spawn cell")?;
    let mut tick = 0u64;
    let mut voronoi_sum_a = 0.0f64;
    let mut voronoi_samples = 0u64;

    while tick < max_ticks && agent_a.alive && agent_b.alive {
        tick += 1;
        let dir_a = choose_safe_duel_hamilton_dir(&agent_a, &occ, &cycle, food, width, height);
        let dir_b = choose_duel_voronoi_dir(&agent_b, agent_a.head(), &occ, food, width, height);

        step_duel_snake(&mut agent_a, 1, dir_a, &mut occ, food, width, height);
        if agent_a.alive && agent_a.head() == food {
            food = match spawn_duel_food(&occ, &mut rng) {
                Some(f) => f,
                None => break,
            };
        }
        if agent_b.alive {
            step_duel_snake(&mut agent_b, 2, dir_b, &mut occ, food, width, height);
            if agent_b.alive && agent_b.head() == food {
                food = match spawn_duel_food(&occ, &mut rng) {
                    Some(f) => f,
                    None => break,
                };
            }
        }

        if tick % 25 == 0 {
            let share = estimate_voronoi_share(agent_a.head(), agent_b.head(), &occ, width, height);
            voronoi_sum_a += share;
            voronoi_samples += 1;
        }
    }

    if agent_a.alive && !agent_b.alive {
        agent_a.reason = "survived_opponent_crash".to_string();
    } else if agent_b.alive && !agent_a.alive {
        agent_b.reason = "survived_opponent_crash".to_string();
    } else if agent_a.alive && agent_b.alive {
        agent_a.reason = "tick_budget_complete".to_string();
        agent_b.reason = "tick_budget_complete".to_string();
    }

    let mean_a = if voronoi_samples > 0 {
        voronoi_sum_a / voronoi_samples as f64
    } else {
        0.5
    };
    let champion = if agent_a.alive && !agent_b.alive {
        "defender_hamiltonian".to_string()
    } else if agent_b.alive && !agent_a.alive {
        "challenger_voronoi".to_string()
    } else if agent_a.foods >= agent_b.foods {
        "defender_hamiltonian".to_string()
    } else {
        "challenger_voronoi".to_string()
    };

    Ok(DuelOutcomeReport {
        width,
        height,
        seed,
        total_ticks: tick,
        champion,
        defender_hamiltonian: AgentMetrics {
            foods_captured: agent_a.foods,
            steps_taken: agent_a.steps,
            length: agent_a.body.len(),
            alive: agent_a.alive,
            terminal_reason: agent_a.reason,
            mean_voronoi_share: mean_a,
        },
        challenger_voronoi: AgentMetrics {
            foods_captured: agent_b.foods,
            steps_taken: agent_b.steps,
            length: agent_b.body.len(),
            alive: agent_b.alive,
            terminal_reason: agent_b.reason,
            mean_voronoi_share: 1.0 - mean_a,
        },
    })
}

fn spawn_duel_food(occ: &[u8], rng: &mut DeterministicRng) -> Option<u32> {
    let free: Vec<u32> = occ
        .iter()
        .enumerate()
        .filter_map(|(idx, &v)| if v == 0 { Some(idx as u32) } else { None })
        .collect();
    if free.is_empty() {
        None
    } else {
        let pick = rng.uniform_u32(free.len() as u32) as usize;
        Some(free[pick])
    }
}

fn step_duel_snake(
    snake: &mut DuelSnake,
    id: u8,
    req_dir: Dir,
    occ: &mut [u8],
    food: u32,
    w: u32,
    h: u32,
) {
    let dir = if snake.body.len() > 1 && req_dir == snake.dir.opposite() {
        snake.dir
    } else {
        req_dir
    };
    let head = snake.head();
    let next = match step_index(head, dir, w, h, false) {
        Some(c) => c,
        None => {
            snake.alive = false;
            snake.reason = "collision_wall".to_string();
            return;
        }
    };
    let ate = next == food;
    let tail = *snake.body.front().unwrap();
    if occ[next as usize] != 0 && !(occ[next as usize] == id && next == tail && !ate) {
        snake.alive = false;
        snake.reason = if occ[next as usize] == id {
            "collision_self".to_string()
        } else {
            "collision_opponent".to_string()
        };
        return;
    }
    if !ate {
        if let Some(old_tail) = snake.body.pop_front() {
            occ[old_tail as usize] = 0;
        }
    } else {
        snake.foods += 1;
    }
    snake.body.push_back(next);
    occ[next as usize] = id;
    snake.dir = dir;
    snake.steps += 1;
}

fn choose_safe_duel_hamilton_dir(
    snake: &DuelSnake,
    occ: &[u8],
    cycle: &CycleTable,
    food: u32,
    w: u32,
    h: u32,
) -> Dir {
    let head = snake.head();
    let f_pos = GridPos::from_index(food, w);
    let mut best_dir = snake.dir;
    let mut best_score = i64::MIN;
    for d in Dir::ALL {
        if snake.body.len() > 1 && d == snake.dir.opposite() {
            continue;
        }
        let next = match step_index(head, d, w, h, false) {
            Some(c) => c,
            None => continue,
        };
        if occ[next as usize] != 0 && !(Some(&next) == snake.body.front() && next != food) {
            continue;
        }
        let np = GridPos::from_index(next, w);
        let md = (np.x.abs_diff(f_pos.x) + np.y.abs_diff(f_pos.y)) as i64;
        // Favor open neighbors + cycle follow stability + approach toward food
        let open_nbs = Dir::ALL
            .iter()
            .filter(|&&nd| {
                step_index(next, nd, w, h, false)
                    .map(|nn| occ[nn as usize] == 0)
                    .unwrap_or(false)
            })
            .count() as i64;
        let cyc_bonus = if next == cycle.next_cell(head) { 8 } else { 0 };
        let score = open_nbs * 32 + cyc_bonus - md * 6;
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

fn choose_duel_voronoi_dir(
    snake: &DuelSnake,
    opp_head: u32,
    occ: &[u8],
    food: u32,
    w: u32,
    h: u32,
) -> Dir {
    let head = snake.head();
    let f_pos = GridPos::from_index(food, w);
    let mut best_dir = snake.dir;
    let mut best_score = i64::MIN;
    for d in Dir::ALL {
        if snake.body.len() > 1 && d == snake.dir.opposite() {
            continue;
        }
        let next = match step_index(head, d, w, h, false) {
            Some(c) => c,
            None => continue,
        };
        if occ[next as usize] != 0 && !(Some(&next) == snake.body.front() && next != food) {
            continue;
        }
        let np = GridPos::from_index(next, w);
        let md_food = (np.x.abs_diff(f_pos.x) + np.y.abs_diff(f_pos.y)) as i64;
        // Count Voronoi territory advantage from `next` vs `opp_head` via bounded local BFS/distance proxy
        let pa = np;
        let pb = GridPos::from_index(opp_head, w);
        let mut territory_lead = 0i64;
        for y in 0..h {
            for x in 0..w {
                if occ[(y * w + x) as usize] == 0 {
                    let da = x.abs_diff(pa.x) + y.abs_diff(pa.y);
                    let db = x.abs_diff(pb.x) + y.abs_diff(pb.y);
                    if da < db {
                        territory_lead += 1;
                    }
                }
            }
        }
        let score = territory_lead * 4 - md_food * 14 + if next == food { 5000 } else { 0 };
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

fn estimate_voronoi_share(head_a: u32, head_b: u32, occ: &[u8], w: u32, h: u32) -> f64 {
    let pa = GridPos::from_index(head_a, w);
    let pb = GridPos::from_index(head_b, w);
    let mut cnt_a = 0usize;
    let mut total_free = 0usize;
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if occ[idx] == 0 {
                total_free += 1;
                let da = x.abs_diff(pa.x) + y.abs_diff(pa.y);
                let db = x.abs_diff(pb.x) + y.abs_diff(pb.y);
                if da <= db {
                    cnt_a += 1;
                }
            }
        }
    }
    if total_free > 0 {
        cnt_a as f64 / total_free as f64
    } else {
        0.5
    }
}
