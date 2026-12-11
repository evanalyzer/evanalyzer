//! # ticks
//!
//! Where matplotlib puts ticks and what it writes there: the automatic
//! locator (nice steps 1, 2, 2.5, 5, 10, at most 9 intervals and fewer on
//! a short axis), the scalar formatter (as many decimals as the steps
//! need, an offset like `+1e3` or a power like `1e6` at the axis end,
//! a real minus sign) and the decades of a log axis (`10^n`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

const STEPS: [f64; 5] = [1.0, 2.0, 2.5, 5.0, 10.0];
const MINUS: char = '\u{2212}';

/// `nonsingular`: a range of one value (or none) widened.
pub(crate) fn nonsingular(mut v0: f64, mut v1: f64, expander: f64, tiny: f64) -> (f64, f64) {
    if !v0.is_finite() || !v1.is_finite() {
        return (-expander, expander);
    }
    if v1 < v0 {
        std::mem::swap(&mut v0, &mut v1);
    }
    let maxabs = v0.abs().max(v1.abs());
    if maxabs < 1e6 / tiny * f64::MIN_POSITIVE {
        v0 = -expander;
        v1 = expander;
    } else if v1 - v0 <= maxabs * tiny {
        if v1 == 0.0 && v0 == 0.0 {
            v0 = -expander;
            v1 = expander;
        } else {
            v0 -= expander * v0.abs();
            v1 += expander * v1.abs();
        }
    }
    (v0, v1)
}

/// CPython's float `divmod` (floor quotient, remainder with the sign of
/// the divisor).
pub(crate) fn py_divmod(x: f64, y: f64) -> (f64, f64) {
    let mut m = x % y;
    let mut div = (x - m) / y;
    if m != 0.0 {
        if (y < 0.0) != (m < 0.0) {
            m += y;
            div -= 1.0;
        }
    } else {
        m = 0f64.copysign(y);
    }
    let q = if div != 0.0 {
        let f = div.floor();
        if div - f > 0.5 { f + 1.0 } else { f }
    } else {
        0f64.copysign(x / y)
    };
    (q, m)
}

fn scale_range(vmin: f64, vmax: f64, n: f64) -> (f64, f64) {
    let dv = (vmax - vmin).abs();
    let meanv = (vmax + vmin) / 2.0;
    let offset = if meanv.abs() / dv < 100.0 {
        0.0
    } else {
        10f64.powf(meanv.abs().log10().floor()).copysign(meanv)
    };
    let scale = 10f64.powf((dv / n).log10().floor());
    (scale, offset)
}

struct Edge {
    step: f64,
    offset: f64,
}

impl Edge {
    fn closeto(&self, ms: f64, edge: f64) -> bool {
        let tol = if self.offset > 0.0 {
            let digits = (self.offset / self.step).log10();
            10f64.powf(digits - 12.0).clamp(1e-10, 0.4999)
        } else {
            1e-10
        };
        (ms - edge).abs() < tol
    }

    fn divmod(&self, x: f64) -> (f64, f64) {
        py_divmod(x, self.step)
    }

    fn le(&self, x: f64) -> f64 {
        let (d, m) = self.divmod(x);
        if self.closeto(m / self.step, 1.0) {
            d + 1.0
        } else {
            d
        }
    }

    fn ge(&self, x: f64) -> f64 {
        let (d, m) = self.divmod(x);
        if self.closeto(m / self.step, 0.0) {
            d
        } else {
            d + 1.0
        }
    }
}

/// The automatic tick positions for `vmin`…`vmax` with at most `nbins`
/// intervals (`MaxNLocator(nbins, steps=[1, 2, 2.5, 5, 10])`).
pub(crate) fn auto_ticks(vmin: f64, vmax: f64, nbins: usize) -> Vec<f64> {
    let (vmin, vmax) = nonsingular(vmin, vmax, 1e-13, 1e-14);
    let nbins = nbins.clamp(1, 9) as f64;
    let (scale, offset) = scale_range(vmin, vmax, nbins);
    let lo = vmin - offset;
    let hi = vmax - offset;
    // The staircase: a tenth of the steps below, ten times the second above.
    let mut steps: Vec<f64> = STEPS[..STEPS.len() - 1].iter().map(|s| 0.1 * s).collect();
    steps.extend(STEPS);
    steps.push(10.0 * STEPS[1]);
    let steps: Vec<f64> = steps.iter().map(|s| s * scale).collect();
    let raw_step = (hi - lo) / nbins;
    let istep = steps
        .iter()
        .position(|s| *s >= raw_step)
        .unwrap_or(steps.len() - 1);
    let mut ticks = Vec::new();
    for &step in steps[..=istep].iter().rev() {
        let best_vmin = py_divmod(lo, step).0 * step;
        let edge = Edge {
            step,
            offset: offset.abs(),
        };
        let low = edge.le(lo - best_vmin);
        let high = edge.ge(hi - best_vmin);
        ticks = (low as i64..=high as i64)
            .map(|i| i as f64 * step + best_vmin)
            .collect();
        let n = ticks.iter().filter(|t| **t <= hi && **t >= lo).count();
        if n >= 2 {
            break;
        }
    }
    ticks.iter().map(|t| t + offset).collect()
}

/// The ticks inside the view (matplotlib's small tolerance).
pub(crate) fn visible(ticks: &[f64], v0: f64, v1: f64) -> Vec<f64> {
    let (a, b) = if v0 <= v1 { (v0, v1) } else { (v1, v0) };
    let tol = (b - a).abs() * 1e-10;
    ticks
        .iter()
        .copied()
        .filter(|t| *t >= a - tol && *t <= b + tol)
        .collect()
}

/// Python's `'%1.{d}f' % x` with matplotlib's minus sign.
fn fixed(x: f64, decimals: usize) -> String {
    let s = format!("{x:.decimals$}");
    minus(&s)
}

pub(crate) fn minus(s: &str) -> String {
    s.replace('-', &MINUS.to_string())
}

/// The labels of linear ticks plus the text at the axis end (offset
/// and/or power of ten, empty if none) - `ScalarFormatter`.
pub(crate) fn scalar_labels(locs: &[f64], v0: f64, v1: f64) -> (Vec<String>, String) {
    let (vmin, vmax) = if v0 <= v1 { (v0, v1) } else { (v1, v0) };
    let inside: Vec<f64> = locs
        .iter()
        .copied()
        .filter(|l| *l >= vmin && *l <= vmax)
        .collect();
    // Offset.
    let mut offset = 0.0;
    if !inside.is_empty() {
        let lmin = inside.iter().copied().fold(f64::INFINITY, f64::min);
        let lmax = inside.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !(lmin == lmax || (lmin <= 0.0 && 0.0 <= lmax)) {
            let (abs_min, abs_max) = {
                let (a, b) = (lmin.abs(), lmax.abs());
                if a <= b { (a, b) } else { (b, a) }
            };
            let sign = 1f64.copysign(lmin);
            let oom_max = abs_max.log10().ceil();
            let mut oom = oom_max;
            while oom > -400.0
                && (abs_min / 10f64.powf(oom)).floor() == (abs_max / 10f64.powf(oom)).floor()
            {
                oom -= 1.0;
            }
            let mut oom = oom + 1.0;
            if (abs_max - abs_min) / 10f64.powf(oom) <= 1e-2 {
                let mut o = oom_max;
                while o > -400.0 && abs_max - abs_min <= 10f64.powf(o) {
                    o -= 1.0;
                }
                oom = o + 1.0;
            }
            let n = 3.0;
            let q = (abs_max / 10f64.powf(oom)).floor();
            offset = if q >= 10f64.powf(n) {
                sign * q * 10f64.powf(oom)
            } else {
                0.0
            };
        }
    }
    // Order of magnitude (powerlimits -5, 6).
    let oom = {
        let val = if offset != 0.0 {
            None
        } else {
            let m = inside.iter().map(|l| l.abs()).fold(0.0, f64::max);
            Some(m)
        };
        let o = match val {
            None => (vmax - vmin).log10().floor(),
            Some(0.0) => 0.0,
            Some(m) => m.log10().floor(),
        };
        if o <= -5.0 || o >= 6.0 { o as i32 } else { 0 }
    };
    // Decimals.
    let shown: Vec<f64> = if locs.len() < 2 {
        vec![locs.first().copied().unwrap_or(0.0), v0, v1]
    } else {
        locs.to_vec()
    };
    let scaled: Vec<f64> = shown
        .iter()
        .map(|l| (l - offset) / 10f64.powi(oom))
        .collect();
    let max = scaled.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = scaled.iter().copied().fold(f64::INFINITY, f64::min);
    let mut range = max - min;
    if range == 0.0 {
        range = scaled.iter().map(|x| x.abs()).fold(0.0, f64::max);
    }
    if range == 0.0 {
        range = 1.0;
    }
    let check: Vec<f64> = if locs.len() < 2 {
        scaled[..scaled.len() - 2].to_vec()
    } else {
        scaled.clone()
    };
    let range_oom = range.log10().floor() as i32;
    let mut sigfigs = (3 - range_oom).max(0);
    let thresh = 1e-3 * 10f64.powi(range_oom);
    while sigfigs >= 0 {
        let p = 10f64.powi(sigfigs);
        let worst = check
            .iter()
            .map(|x| (x - (x * p).round_ties_even() / p).abs())
            .fold(0.0, f64::max);
        if worst < thresh {
            sigfigs -= 1;
        } else {
            break;
        }
    }
    let decimals = (sigfigs + 1) as usize;
    let labels = locs
        .iter()
        .map(|l| {
            let mut x = (l - offset) / 10f64.powi(oom);
            if x.abs() < 1e-8 {
                x = 0.0;
            }
            fixed(x, decimals)
        })
        .collect();
    let mut end = String::new();
    if oom != 0 {
        end.push_str(&minus(&format!("1e{oom}")));
    }
    if offset != 0.0 {
        let s = sci_short(offset);
        end.push_str(&if offset > 0.0 { format!("+{s}") } else { s });
    }
    (labels, end)
}

/// `'%1.10e'` with the zeros cut (`1e3`, `1.5e4`) and the minus sign.
fn sci_short(x: f64) -> String {
    let s = format!("{x:.10e}");
    let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let mant = mant.trim_end_matches('0').trim_end_matches('.');
    let e: i32 = exp.parse().unwrap_or(0);
    minus(&format!("{mant}e{e}"))
}

/// The decade ticks of a log axis (`LogLocator(base=10)`): major ticks and
/// the minor ticks (2…9 per decade while there are at most 10 decades).
pub(crate) fn log_ticks(vmin: f64, vmax: f64, numticks: usize) -> (Vec<f64>, Vec<f64>) {
    let (vmin, vmax) = if vmin <= vmax {
        (vmin, vmax)
    } else {
        (vmax, vmin)
    };
    let lo = vmin.log10();
    let hi = vmax.log10();
    let numdec = hi.floor() - lo.ceil();
    let numticks = numticks.clamp(2, 9) as f64;
    let stride = ((numdec + 1.0) / numticks).ceil().max(1.0);
    let mut major = Vec::new();
    let mut d = lo.floor() - stride;
    while d <= hi.ceil() + stride {
        major.push(10f64.powf(d));
        d += stride;
    }
    let mut minor = Vec::new();
    if numdec <= 10.0 && stride == 1.0 {
        let mut d = lo.floor() - 1.0;
        while d <= hi.ceil() {
            for s in 2..10 {
                minor.push(f64::from(s) * 10f64.powf(d));
            }
            d += 1.0;
        }
    }
    (major, minor)
}

/// A decade label: the exponent of `10` (`None`: not a decade).
pub(crate) fn decade(x: f64) -> Option<i32> {
    let e = x.log10().round();
    ((10f64.powf(e) - x).abs() <= x * 1e-10).then_some(e as i32)
}
