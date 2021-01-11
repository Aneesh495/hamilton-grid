//! Tarjan Biconnected Components (BCC), bridge edge detector, and minimal single-cell
//! unblock recommender for repairing articulation failures on blocked grid graphs.

use hg_core::{step_index, Dir, GridPos};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct BiconnectedReport {
    pub width: u32,
    pub height: u32,
    pub playable_vertices: usize,
    pub articulation_vertices: Vec<u32>,
    pub bridge_edges: Vec<(u32, u32)>,
    pub biconnected_component_sizes: Vec<usize>,
    pub is_2_connected: bool,
    pub recommended_unblock_cells: Vec<(u32, u32)>,
}

pub fn analyze_biconnectivity_and_bridges(
    width: u32,
    height: u32,
    wrap: bool,
    blocked: &[bool],
) -> BiconnectedReport {
    let n = (width as usize) * (height as usize);
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut playable_vertices = 0usize;

    for i in 0..n {
        if blocked.get(i).copied().unwrap_or(false) {
            continue;
        }
        playable_vertices += 1;
        for d in Dir::ALL {
            if let Some(nb) = step_index(i as u32, d, width, height, wrap) {
                let nu = nb as usize;
                if !blocked.get(nu).copied().unwrap_or(false) {
                    adj[i].push(nu);
                }
            }
        }
    }

    let mut disc = vec![0u32; n];
    let mut low = vec![0u32; n];
    let mut timer = 0u32;
    let mut art_set: BTreeSet<u32> = BTreeSet::new();
    let mut bridge_edges: Vec<(u32, u32)> = Vec::new();
    let mut edge_stack: Vec<(usize, usize)> = Vec::new();
    let mut bcc_sizes: Vec<usize> = Vec::new();

    for start in 0..n {
        if blocked.get(start).copied().unwrap_or(false) || disc[start] != 0 {
            continue;
        }
        dfs_bcc(
            start,
            usize::MAX,
            &adj,
            &mut disc,
            &mut low,
            &mut timer,
            &mut art_set,
            &mut bridge_edges,
            &mut edge_stack,
            &mut bcc_sizes,
        );
        if !edge_stack.is_empty() {
            let mut verts = BTreeSet::new();
            while let Some((u, v)) = edge_stack.pop() {
                verts.insert(u);
                verts.insert(v);
            }
            bcc_sizes.push(verts.len());
        }
    }

    let articulation_vertices: Vec<u32> = art_set.into_iter().collect();
    let is_2_connected = playable_vertices >= 3
        && articulation_vertices.is_empty()
        && bridge_edges.is_empty()
        && bcc_sizes.len() <= 1;

    let mut recommended_unblock_cells = Vec::new();
    if !is_2_connected {
        // Test candidate blocked cells adjacent to any articulation point to restore 2-connectivity
        for &art in &articulation_vertices {
            for d in Dir::ALL {
                if let Some(nb) = step_index(art, d, width, height, wrap) {
                    let ni = nb as usize;
                    if blocked.get(ni).copied().unwrap_or(false) {
                        let mut trial = blocked.to_vec();
                        trial[ni] = false;
                        if count_articulations_fast(width, height, wrap, &trial)
                            < articulation_vertices.len()
                        {
                            let gp = GridPos::from_index(nb, width);
                            let coord = (gp.x, gp.y);
                            if !recommended_unblock_cells.contains(&coord) {
                                recommended_unblock_cells.push(coord);
                            }
                        }
                    }
                }
            }
        }
    }

    BiconnectedReport {
        width,
        height,
        playable_vertices,
        articulation_vertices,
        bridge_edges,
        biconnected_component_sizes: bcc_sizes,
        is_2_connected,
        recommended_unblock_cells,
    }
}

#[allow(clippy::too_many_arguments)]
fn dfs_bcc(
    u: usize,
    parent: usize,
    adj: &[Vec<usize>],
    disc: &mut [u32],
    low: &mut [u32],
    timer: &mut u32,
    art_set: &mut BTreeSet<u32>,
    bridges: &mut Vec<(u32, u32)>,
    edge_stack: &mut Vec<(usize, usize)>,
    bcc_sizes: &mut Vec<usize>,
) {
    *timer += 1;
    disc[u] = *timer;
    low[u] = *timer;
    let mut children = 0usize;

    for &v in &adj[u] {
        if v == parent {
            continue;
        }
        if disc[v] == 0 {
            children += 1;
            edge_stack.push((u, v));
            dfs_bcc(
                v,
                u,
                adj,
                disc,
                low,
                timer,
                art_set,
                bridges,
                edge_stack,
                bcc_sizes,
            );
            low[u] = low[u].min(low[v]);

            if low[v] > disc[u] {
                let (a, b) = if u < v { (u as u32, v as u32) } else { (v as u32, u as u32) };
                bridges.push((a, b));
            }
            if (parent == usize::MAX && children > 1) || (parent != usize::MAX && low[v] >= disc[u]) {
                art_set.insert(u as u32);
                let mut comp_verts = BTreeSet::new();
                while let Some((ea, eb)) = edge_stack.pop() {
                    comp_verts.insert(ea);
                    comp_verts.insert(eb);
                    if (ea == u && eb == v) || (ea == v && eb == u) {
                        break;
                    }
                }
                if !comp_verts.is_empty() {
                    bcc_sizes.push(comp_verts.len());
                }
            }
        } else if disc[v] < disc[u] {
            edge_stack.push((u, v));
            low[u] = low[u].min(disc[v]);
        }
    }
}

fn count_articulations_fast(width: u32, height: u32, wrap: bool, blocked: &[bool]) -> usize {
    let n = (width as usize) * (height as usize);
    let mut adj = vec![Vec::new(); n];
    for i in 0..n {
        if blocked.get(i).copied().unwrap_or(false) {
            continue;
        }
        for d in Dir::ALL {
            if let Some(nb) = step_index(i as u32, d, width, height, wrap) {
                if !blocked.get(nb as usize).copied().unwrap_or(false) {
                    adj[i].push(nb as usize);
                }
            }
        }
    }
    let mut disc = vec![0u32; n];
    let mut low = vec![0u32; n];
    let mut timer = 0u32;
    let mut art_set = BTreeSet::new();
    let mut bridges = Vec::new();
    let mut stack = Vec::new();
    let mut sizes = Vec::new();
    for s in 0..n {
        if !blocked.get(s).copied().unwrap_or(false) && disc[s] == 0 {
            dfs_bcc(
                s,
                usize::MAX,
                &adj,
                &mut disc,
                &mut low,
                &mut timer,
                &mut art_set,
                &mut bridges,
                &mut stack,
                &mut sizes,
            );
        }
    }
    art_set.len()
}
