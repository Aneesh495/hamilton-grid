//! Exports Graphviz DOT and SVG visualizations of small/medium Hamiltonian cycles
//! and monotone shortcut arc proofs for inspection and documentation.

use crate::builder::CycleTable;
use crate::checker::verify_cycle_certificate;
use hg_core::GridPos;

/// Renders a Hamiltonian cycle (up to 32x32) to a standalone SVG diagram showing
/// cyclic rank gradient, directional edges, and closure edge.
pub fn render_cycle_svg(table: &CycleTable, cell_px: u32) -> String {
    let w = table.width;
    let h = table.height;
    let svg_w = w * cell_px + 20;
    let svg_h = h * cell_px + 20;
    let n = table.cycle.len().max(1);

    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
        svg_w, svg_h, svg_w, svg_h
    ));
    out.push_str(&format!(
        "  <rect width=\"{}\" height=\"{}\" fill=\"#0b1220\"/>\n",
        svg_w, svg_h
    ));

    // Grid cells
    for y in 0..h {
        for x in 0..w {
            let rx = 10 + x * cell_px;
            let ry = 10 + y * cell_px;
            out.push_str(&format!(
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#111c2e\" stroke=\"#1e293b\" stroke-width=\"1\"/>\n",
                rx, ry, cell_px, cell_px
            ));
        }
    }

    // Cycle edges with rank-based color interpolation
    for i in 0..n {
        let a = GridPos::from_index(table.cycle[i], w);
        let b = GridPos::from_index(table.cycle[(i + 1) % n], w);
        if a.x.abs_diff(b.x) > 1 || a.y.abs_diff(b.y) > 1 {
            continue; // skip wrap jump across SVG
        }
        let t = (i as f64) / (n as f64);
        let r = (34.0 + 200.0 * t) as u8;
        let g = (211.0 - 90.0 * t) as u8;
        let bl = (238.0 - 140.0 * t) as u8;
        let x1 = 10 + a.x * cell_px + cell_px / 2;
        let y1 = 10 + a.y * cell_px + cell_px / 2;
        let x2 = 10 + b.x * cell_px + cell_px / 2;
        let y2 = 10 + b.y * cell_px + cell_px / 2;
        out.push_str(&format!(
            "  <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"rgb({},{},{})\" stroke-width=\"2.4\" stroke-linecap=\"round\"/>\n",
            x1, y1, x2, y2, r, g, bl
        ));
    }

    let cert = verify_cycle_certificate(table);
    out.push_str(&format!(
        "  <text x=\"12\" y=\"{}\" fill=\"#cbd5e1\" font-family=\"monospace\" font-size=\"11\">{}x{} {} valid={} digest={:016x}</text>\n",
        svg_h - 3, w, h, table.pattern.as_str(), cert.valid, cert.cycle_digest_u64
    ));
    out.push_str("</svg>\n");
    out
}

pub fn export_cycle_dot(table: &CycleTable) -> String {
    let mut out = String::from("digraph CycleSample {\n  rankdir=LR;\n  node [shape=circle, fontsize=9];\n");
    let limit = table.cycle.len().min(64);
    for i in 0..limit {
        let a = table.cycle[i];
        let b = table.cycle[(i + 1) % table.cycle.len()];
        out.push_str(&format!("  c{} -> c{};\n", a, b));
    }
    out.push_str("}\n");
    out
}
