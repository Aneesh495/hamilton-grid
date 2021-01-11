//! Terminal Unicode box-drawing and compact glyph grid renderers for
//! inspecting small simulations, checkpoints, and blocked topology defects.

use crate::engine::DenseSim;
use crate::occupancy::CellKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsciiStyle {
    CompactAscii,
    UnicodeBox,
}

pub fn render_grid_window(
    sim: &DenseSim,
    x0: u32,
    y0: u32,
    vw: u32,
    vh: u32,
    style: AsciiStyle,
) -> String {
    let w = sim.config.width;
    let h = sim.config.height;
    let xe = (x0 + vw).min(w);
    let ye = (y0 + vh).min(h);
    let mut out = String::new();

    if style == AsciiStyle::UnicodeBox {
        out.push('┌');
        for _ in x0..xe {
            out.push('─');
        }
        out.push_str("┐\n");
    }

    for y in y0..ye {
        if style == AsciiStyle::UnicodeBox {
            out.push('│');
        }
        for x in x0..xe {
            let idx = y * w + x;
            let ch = match sim.occ.kind(idx) {
                CellKind::Empty => {
                    if style == AsciiStyle::UnicodeBox {
                        '·'
                    } else {
                        '.'
                    }
                }
                CellKind::Body => {
                    if style == AsciiStyle::UnicodeBox {
                        '█'
                    } else {
                        'o'
                    }
                }
                CellKind::Head => '@',
                CellKind::Tail => {
                    if style == AsciiStyle::UnicodeBox {
                        '▒'
                    } else {
                        't'
                    }
                }
                CellKind::Food => '*',
                CellKind::Obstacle => '#',
                CellKind::Pickup => '+',
                CellKind::Hazard => 'X',
            };
            out.push(ch);
        }
        if style == AsciiStyle::UnicodeBox {
            out.push('│');
        }
        out.push('\n');
    }

    if style == AsciiStyle::UnicodeBox {
        out.push('└');
        for _ in x0..xe {
            out.push('─');
        }
        out.push_str("┘\n");
    }

    out.push_str(&format!(
        "tick={} len={} food={:?} score={} resets={}\n",
        sim.tick,
        sim.body.len(),
        sim.food_cell,
        sim.score,
        sim.resets
    ));
    out
}

pub fn render_cycle_direction_glyphs(
    width: u32,
    height: u32,
    dirs_next: &[u8],
) -> String {
    let mut out = String::new();
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            let g = match dirs_next.get(idx).copied().unwrap_or(1) & 3 {
                0 => '↑',
                1 => '→',
                2 => '↓',
                _ => '←',
            };
            out.push(g);
        }
        out.push('\n');
    }
    out
}
