//! Icons drawn with lines, so they stay crisp at any scale.

use crate::gfx::{Align, Canvas};
use crate::theme::{mix, Color, WHITE};

#[derive(Clone, Copy)]
pub enum Icon {
    Check,
    Trash,
    Undo,
    Bullets,
    Numbers,
    Boxes,
    Repeat,
    Bell,
    Target,
    Grid,
}

fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    (0..=16)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / 16.0).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn arrow_head(c: &Canvas, tip: (f32, f32), from: (f32, f32), len: f32, width: f32, col: Color) {
    let back = (from.1 - tip.1).atan2(from.0 - tip.0);
    for side in [-0.62f32, 0.62] {
        let a = back + side;
        c.line(&[tip, (tip.0 + len * a.cos(), tip.1 + len * a.sin())], width, col);
    }
}

pub fn draw(c: &Canvas, icon: Icon, cx: f32, cy: f32, s: f32, col: Color) {
    let p = |x: f32, y: f32| (cx + x * s, cy + y * s);
    match icon {
        Icon::Check => c.line(&[p(-0.42, 0.02), p(-0.12, 0.32), p(0.42, -0.30)], 2.2, col),
        Icon::Trash => {
            c.line(&[p(-0.42, -0.28), p(0.42, -0.28)], 1.8, col);
            c.line(&[p(-0.14, -0.28), p(-0.14, -0.42), p(0.14, -0.42), p(0.14, -0.28)], 1.8, col);
            c.stroke(cx - 0.3 * s, cy - 0.28 * s, 0.6 * s, 0.76 * s, 2.0, col, 1.8);
            for dx in [-0.1, 0.1] {
                c.line(&[p(dx, -0.06), p(dx, 0.30)], 1.4, col);
            }
        }
        Icon::Undo => {
            let pts = arc(cx, cy + 0.04 * s, 0.34 * s, -130.0, 140.0);
            c.line(&pts, 2.0, col);
            arrow_head(c, pts[0], pts[2], 0.26 * s, 2.0, col);
        }
        Icon::Bullets | Icon::Numbers | Icon::Boxes => {
            for (n, k) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
                let y = cy + k * 0.34 * s;
                match icon {
                    Icon::Bullets => c.circle(cx - 0.38 * s, y, 0.1 * s, col),
                    Icon::Numbers => c.label(cx - 0.38 * s, y, &(n + 1).to_string(), s * 0.46, 700, col, Align::Center),
                    _ => c.stroke(cx - 0.46 * s, y - 0.12 * s, 0.24 * s, 0.24 * s, 1.5, col, 1.4),
                }
                c.line(&[(cx - 0.08 * s, y), (cx + 0.43 * s, y)], 1.8, col);
            }
        }
        Icon::Repeat => {
            for from in [-60.0, 120.0] {
                let pts = arc(cx, cy, 0.34 * s, from, from + 140.0);
                c.line(&pts, 1.9, col);
                arrow_head(c, pts[16], pts[13], 0.24 * s, 1.9, col);
            }
        }
        Icon::Bell => {
            c.line(
                &[p(-0.34, 0.2), p(-0.26, 0.1), p(-0.22, -0.1), p(-0.12, -0.32), p(0.0, -0.38), p(0.12, -0.32),
                  p(0.22, -0.1), p(0.26, 0.1), p(0.34, 0.2), p(-0.34, 0.2)],
                1.8,
                col,
            );
            c.line(&[p(-0.1, 0.34), p(0.1, 0.34)], 1.8, col);
        }
        Icon::Target => {
            c.ring(cx, cy, 0.48 * s, col, 1.8);
            c.ring(cx, cy, 0.27 * s, col, 1.8);
            c.circle(cx, cy, 0.07 * s, col);
        }
        Icon::Grid => {
            for i in -1i32..=1 {
                for j in -1i32..=1 {
                    let fill = if (i + j) % 2 == 0 { col } else { mix(col, WHITE, 0.45) };
                    let (x, y) = (cx + i as f32 * 0.34 * s, cy + j as f32 * 0.34 * s);
                    c.fill(x - 0.11 * s, y - 0.11 * s, 0.22 * s, 0.22 * s, 1.5, fill);
                }
            }
        }
    }
}
