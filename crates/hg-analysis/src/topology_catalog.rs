//! Systematic grid topology catalog & blocked-graph solvability matrix
//! auditing even/odd dimensions, wrap-around tori, symmetric pillars, cross gates,
//! and 2x2 obstacle decompositions.

use hg_core::{generate_connected_obstacles, ArenaBiome, CellKind, DenseOccupancy};
use hg_cycle::{
    analyze_graph_topology, build_cycle_around_2x2_obstacles, GraphSolvability,
    GraphTopologyReport,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct TopologyCatalogEntry {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub wrap: bool,
    pub preset_label: String,
    pub topology_report: GraphTopologyReport,
    pub blocked_2x2_cycle_len: Option<usize>,
    pub expected_status: String,
    pub invariant_matched: bool,
}

impl TopologyCatalogEntry {
    pub fn to_json(&self) -> JsonValue {
        let mut obj_items = vec![
            ("name", JsonValue::String(self.name.clone())),
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("wrap", JsonValue::Bool(self.wrap)),
            ("preset", JsonValue::String(self.preset_label.clone())),
            (
                "status",
                JsonValue::String(self.topology_report.solvability.as_str().to_string()),
            ),
            (
                "playable_vertices",
                JsonValue::Number(self.topology_report.playable_vertices as f64),
            ),
            (
                "connected_components",
                JsonValue::Number(self.topology_report.connected_components as f64),
            ),
            (
                "bipartite_even_count",
                JsonValue::Number(self.topology_report.bipartite_even_count as f64),
            ),
            (
                "bipartite_odd_count",
                JsonValue::Number(self.topology_report.bipartite_odd_count as f64),
            ),
            (
                "articulation_points",
                JsonValue::Number(self.topology_report.articulation_points as f64),
            ),
            (
                "dead_end_vertices",
                JsonValue::Number(self.topology_report.dead_end_vertices as f64),
            ),
            (
                "blocked_2x2_cycle_len",
                self.blocked_2x2_cycle_len
                    .map(|v| JsonValue::Number(v as f64))
                    .unwrap_or(JsonValue::Null),
            ),
            (
                "expected_status",
                JsonValue::String(self.expected_status.clone()),
            ),
            ("invariant_matched", JsonValue::Bool(self.invariant_matched)),
        ];
        if let GraphSolvability::UnsolvableProven { reason } = &self.topology_report.solvability {
            obj_items.push(("unsolvable_reason", JsonValue::String(reason.clone())));
        }
        json_obj(obj_items)
    }
}

pub fn build_default_topology_catalog() -> Vec<TopologyCatalogEntry> {
    let mut entries = Vec::new();

    // 1. Standard bounded even x even (<= 49 vertices triggers exact backtracking certificate)
    entries.push(inspect_case(
        "bounded_6x6_open",
        6,
        6,
        false,
        "none",
        vec![false; 36],
        None,
        "certified_cycle",
    ));

    // 2. Bounded odd x even
    entries.push(inspect_case(
        "bounded_5x6_odd_even",
        5,
        6,
        false,
        "none",
        vec![false; 30],
        None,
        "certified_cycle",
    ));

    // 3. Bounded odd x odd from majority-color corner (0,0): no cycle exists, path only!
    entries.push(inspect_case(
        "bounded_5x5_odd_odd_path_only",
        5,
        5,
        false,
        "none",
        vec![false; 25],
        None,
        "certified_path_only",
    ));

    // 4. Torus odd x odd (non-bipartite 5x5 torus)
    entries.push(inspect_case(
        "torus_5x5_odd_odd_wrap",
        5,
        5,
        true,
        "none",
        vec![false; 25],
        None,
        "certified_cycle",
    ));

    // 5. Connected 2x2 obstacle blocks inside 8x8 grid
    let mut blocked_2x2 = vec![false; 64];
    for dy in 0..2usize {
        for dx in 0..2usize {
            blocked_2x2[(2 + dy) * 8 + (2 + dx)] = true;
        }
    }
    let obs_2x2 = [(1u32, 1u32)];
    entries.push(inspect_case(
        "bounded_8x8_single_2x2_block",
        8,
        8,
        false,
        "single_2x2_block",
        blocked_2x2,
        Some((8, 8, &obs_2x2)),
        "heuristic_search_only",
    ));

    // 6. Procedural 1x1 PillarFields place obstacles on even parity coordinates -> bipartite imbalance proven!
    let mut occ = DenseOccupancy::new(16, 16, false);
    generate_connected_obstacles(&mut occ, false, ArenaBiome::PillarFields, 600, 99, 0);
    let pillar_mask: Vec<bool> = (0..256)
        .map(|i| occ.kind(i as u32) == CellKind::Obstacle)
        .collect();
    entries.push(inspect_case(
        "bounded_16x16_pillar_field_parity_fail",
        16,
        16,
        false,
        "pillar_fields",
        pillar_mask,
        None,
        "unsolvable_proven",
    ));

    // 7. Balanced orthogonal 1x2 domino obstacle inside 16x16 -> preserves parity, large heuristic search!
    let mut domino_mask = vec![false; 256];
    domino_mask[7 * 16 + 7] = true;
    domino_mask[7 * 16 + 8] = true;
    entries.push(inspect_case(
        "bounded_16x16_balanced_domino_obstacle",
        16,
        16,
        false,
        "balanced_domino",
        domino_mask,
        None,
        "heuristic_search_only",
    ));

    // 8. Cut vertex articulation on 6x6 bridge -> proves no closed cycle exists, only a one-way bridge path
    let mut bridge_obstacles = vec![false; 36];
    for y in 0..6usize {
        if y != 2 {
            bridge_obstacles[y * 6 + 3] = true;
        }
    }
    entries.push(inspect_case(
        "bounded_6x6_cut_vertex_bridge",
        6,
        6,
        false,
        "cut_vertex_wall",
        bridge_obstacles,
        None,
        "certified_path_only",
    ));

    // 9. Triple degree-1 corner leaves on 6x6 -> connected, >2 dead-end leaves -> strictly unsolvable even for a path
    let mut three_leaves = vec![false; 36];
    three_leaves[1] = true; // isolates (0,0) to degree 1
    three_leaves[4] = true; // isolates (5,0) to degree 1
    three_leaves[5 * 6 + 1] = true; // isolates (0,5) to degree 1
    entries.push(inspect_case(
        "bounded_6x6_three_dead_end_leaves",
        6,
        6,
        false,
        "three_dead_end_leaves",
        three_leaves,
        None,
        "unsolvable_proven",
    ));

    // 8. Disconnected two-room barrier on 8x8
    let mut wall_obs = vec![false; 64];
    for y in 0..8usize {
        wall_obs[y * 8 + 4] = true;
    }
    entries.push(inspect_case(
        "bounded_8x8_disconnected_wall",
        8,
        8,
        false,
        "vertical_split_wall",
        wall_obs,
        None,
        "unsolvable_proven",
    ));

    entries
}

#[allow(clippy::too_many_arguments)]
fn inspect_case(
    name: &str,
    width: u32,
    height: u32,
    wrap: bool,
    preset_label: &str,
    blocked_mask: Vec<bool>,
    obs_2x2: Option<(u32, u32, &[(u32, u32)])>,
    expected_status: &str,
) -> TopologyCatalogEntry {
    let report = analyze_graph_topology(width, height, wrap, &blocked_mask, Some(0));
    let blocked_2x2_cycle_len = if let Some((bw, bh, blocks)) = obs_2x2 {
        build_cycle_around_2x2_obstacles(bw, bh, blocks)
            .ok()
            .map(|res| res.cycle.len())
    } else {
        None
    };

    let actual = report.solvability.as_str();
    let invariant_matched = if let Some(expected_len) = blocked_2x2_cycle_len {
        expected_len == report.playable_vertices
    } else {
        actual == expected_status
    };

    TopologyCatalogEntry {
        name: name.to_string(),
        width,
        height,
        wrap,
        preset_label: preset_label.to_string(),
        topology_report: report,
        blocked_2x2_cycle_len,
        expected_status: expected_status.to_string(),
        invariant_matched,
    }
}

pub fn catalog_to_json(entries: &[TopologyCatalogEntry]) -> JsonValue {
    let passed = entries.iter().filter(|e| e.invariant_matched).count();
    json_obj(vec![
        ("total_cases", JsonValue::Number(entries.len() as f64)),
        ("passed_cases", JsonValue::Number(passed as f64)),
        (
            "entries",
            JsonValue::Array(entries.iter().map(|e| e.to_json()).collect()),
        ),
    ])
}

pub fn catalog_to_csv(entries: &[TopologyCatalogEntry]) -> String {
    let mut out = String::from(
        "name,width,height,wrap,preset,status,playable_vertices,connected_components,bipartite_even,bipartite_odd,articulation_points,dead_end_vertices,expected_status,invariant_matched\n",
    );
    for e in entries {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            e.name,
            e.width,
            e.height,
            e.wrap,
            e.preset_label,
            e.topology_report.solvability.as_str(),
            e.topology_report.playable_vertices,
            e.topology_report.connected_components,
            e.topology_report.bipartite_even_count,
            e.topology_report.bipartite_odd_count,
            e.topology_report.articulation_points,
            e.topology_report.dead_end_vertices,
            e.expected_status,
            e.invariant_matched
        ));
    }
    out
}
