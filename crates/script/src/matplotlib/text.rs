//! # text
//!
//! Text extents in DejaVu Sans the way matplotlib's Agg backend measures
//! them: the advance widths of the glyphs, and a line height of at least
//! that of `"lp"` (so labels of one row line up whatever their letters).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::glyphs::{GLYPHS, L_TOP, MISSING_ADVANCE, P_BOTTOM, UNITS_PER_EM};

fn glyph(c: char) -> Option<&'static (u32, u16, i16, i16)> {
    let cp = c as u32;
    GLYPHS
        .binary_search_by_key(&cp, |g| g.0)
        .ok()
        .map(|i| &GLYPHS[i])
}

/// Width, height and descent (points) of one line of `text` at `size`.
pub(crate) struct Extent {
    pub w: f64,
    pub h: f64,
    pub d: f64,
}

pub(crate) fn extent(text: &str, size: f64) -> Extent {
    let scale = size / UNITS_PER_EM;
    let mut w = 0.0;
    let mut top = L_TOP;
    let mut bottom = P_BOTTOM;
    for c in text.chars() {
        match glyph(c) {
            Some(&(_, adv, lo, hi)) => {
                w += f64::from(adv);
                top = top.max(f64::from(hi));
                bottom = bottom.min(f64::from(lo));
            }
            None => w += f64::from(MISSING_ADVANCE),
        }
    }
    Extent {
        w: w * scale,
        h: (top - bottom) * scale,
        d: -bottom * scale,
    }
}

/// Several lines (`\n`): the widest line, lines 1.2 line heights apart.
pub(crate) fn block(text: &str, size: f64) -> Extent {
    let lines: Vec<Extent> = text.split('\n').map(|l| extent(l, size)).collect();
    let n = lines.len();
    let w = lines.iter().map(|e| e.w).fold(0.0, f64::max);
    let lp = extent("lp", size);
    let spacing = 1.2 * size;
    let d = lines.last().map_or(lp.d, |e| e.d);
    let h = lines[0].h - lines[0].d + spacing * (n - 1) as f64 + d;
    Extent { w, h, d }
}
