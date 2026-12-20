//! # special
//!
//! The special functions behind `scipy.stats`' p-values, written from
//! their mathematical definitions: log-gamma (Lanczos), the regularized
//! incomplete beta function (continued fraction, DLMF 8.17.22) and the
//! regularized upper incomplete gamma function (series, DLMF 8.11.4, and
//! continued fraction, DLMF 8.9.2). The tails of Student's t, F, χ² and
//! the normal distribution follow from them. Every tail is computed
//! directly (never as `1 - other tail`) where it is small, so tiny
//! p-values keep their digits.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::f64::consts::PI;

const EPS: f64 = 1e-16;
const TINY: f64 = 1e-300;
const MAX_ITER: usize = 10_000;

/// Lanczos coefficients for g = 7, n = 9 (the published set).
const LANCZOS: [f64; 9] = [
    0.999_999_999_999_809_9,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_1,
    -176.615_029_162_140_6,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];

/// `ln |Γ(x)|`.
pub(crate) fn lgamma(x: f64) -> f64 {
    if x < 0.5 {
        // Reflection: Γ(x) Γ(1 - x) = π / sin(πx).
        return (PI / (PI * x).sin().abs()).ln() - lgamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = LANCZOS[0];
    for (i, c) in LANCZOS.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    let t = x + 7.5;
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

fn lbeta(a: f64, b: f64) -> f64 {
    lgamma(a) + lgamma(b) - lgamma(a + b)
}

/// The regularized incomplete beta function `I_x(a, b)`, with `y = 1 - x`
/// given separately (so it keeps its digits when `x` is near 1).
pub(crate) fn betainc(a: f64, b: f64, x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() || a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if x <= 0.0 {
        return 0.0;
    }
    if y <= 0.0 {
        return 1.0;
    }
    // The fraction converges fast for x < (a + 1) / (a + b + 2); else by
    // symmetry I_x(a, b) = 1 - I_y(b, a).
    if x * (a + b + 2.0) < a + 1.0 {
        beta_fraction(a, b, x, y)
    } else {
        1.0 - beta_fraction(b, a, y, x)
    }
}

/// `x^a y^b / (a B(a, b))` times the continued fraction of DLMF 8.17.22.
fn beta_fraction(a: f64, b: f64, x: f64, y: f64) -> f64 {
    let front = (a * x.ln() + b * y.ln() - lbeta(a, b)).exp() / a;
    // Modified Lentz on 1 / (1 + d1 / (1 + d2 / (1 + ...))).
    let mut f = 1.0;
    let mut c = 1.0;
    let mut d = 0.0;
    for i in 0..=MAX_ITER {
        let m = (i / 2) as f64;
        let numerator = if i == 0 {
            1.0
        } else if i % 2 == 0 {
            m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m))
        } else {
            -((a + m) * (a + b + m) * x) / ((a + 2.0 * m) * (a + 2.0 * m + 1.0))
        };
        d = 1.0 + numerator * d;
        if d.abs() < TINY {
            d = TINY;
        }
        d = 1.0 / d;
        c = 1.0 + numerator / c;
        if c.abs() < TINY {
            c = TINY;
        }
        let step = c * d;
        f *= step;
        if (1.0 - step).abs() < EPS {
            break;
        }
    }
    front * (f - 1.0)
}

/// The regularized upper incomplete gamma function `Q(a, x)`.
pub(crate) fn gammaincc(a: f64, x: f64) -> f64 {
    if x.is_nan() || a.is_nan() {
        return f64::NAN;
    }
    if x <= 0.0 {
        return 1.0;
    }
    if x.is_infinite() {
        return 0.0;
    }
    let front = (a * x.ln() - x - lgamma(a)).exp();
    if x < a + 1.0 {
        // Series for P(a, x) (DLMF 8.11.4): Q = 1 - P.
        let mut term = 1.0 / a;
        let mut sum = term;
        for n in 1..MAX_ITER {
            term *= x / (a + n as f64);
            sum += term;
            if term.abs() < sum.abs() * EPS {
                break;
            }
        }
        return 1.0 - front * sum;
    }
    // Continued fraction (DLMF 8.9.2), modified Lentz.
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..MAX_ITER {
        let an = -(i as f64) * (i as f64 - a);
        b += 2.0;
        d = an * d + b;
        if d.abs() < TINY {
            d = TINY;
        }
        c = b + an / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        let step = d * c;
        h *= step;
        if (step - 1.0).abs() < EPS {
            break;
        }
    }
    front * h
}

/// The normal distribution's upper tail `P(Z > z)`.
pub(crate) fn norm_sf(z: f64) -> f64 {
    if z.is_nan() {
        return f64::NAN;
    }
    // erfc(t) = Q(1/2, t²) for t ≥ 0.
    let t = z / std::f64::consts::SQRT_2;
    if z >= 0.0 {
        0.5 * gammaincc(0.5, t * t)
    } else {
        1.0 - 0.5 * gammaincc(0.5, t * t)
    }
}

/// Student's t upper tail `P(T > t)` with `df` degrees of freedom.
pub(crate) fn t_sf(t: f64, df: f64) -> f64 {
    if t.is_nan() || df.is_nan() || df <= 0.0 {
        return f64::NAN;
    }
    if t.is_infinite() {
        return if t > 0.0 { 0.0 } else { 1.0 };
    }
    let t2 = t * t;
    // P(|T| > |t|) = I_{df/(df+t²)}(df/2, 1/2).
    let tail = 0.5 * betainc(df / 2.0, 0.5, df / (df + t2), t2 / (df + t2));
    if t >= 0.0 { tail } else { 1.0 - tail }
}

/// The F distribution's upper tail `P(F > f)`.
pub(crate) fn f_sf(f: f64, dfn: f64, dfd: f64) -> f64 {
    if f.is_nan() || dfn.is_nan() || dfd.is_nan() || dfn <= 0.0 || dfd <= 0.0 {
        return f64::NAN;
    }
    if f <= 0.0 {
        return 1.0;
    }
    if f.is_infinite() {
        return 0.0;
    }
    let denominator = dfd + dfn * f;
    betainc(
        dfd / 2.0,
        dfn / 2.0,
        dfd / denominator,
        dfn * f / denominator,
    )
}

/// The χ² distribution's upper tail `P(X > x)`.
pub(crate) fn chi2_sf(x: f64, df: f64) -> f64 {
    if x.is_nan() || df.is_nan() || df <= 0.0 {
        return f64::NAN;
    }
    gammaincc(df / 2.0, x / 2.0)
}

/// Ranks 1..n, ties getting their mean rank, and the sizes of the tie
/// groups (of more than one).
pub(crate) fn rank_average(xs: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let mut order: Vec<usize> = (0..xs.len()).collect();
    order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
    let mut ranks = vec![0.0; xs.len()];
    let mut ties = Vec::new();
    let mut i = 0;
    while i < order.len() {
        let mut j = i + 1;
        while j < order.len() && xs[order[j]] == xs[order[i]] {
            j += 1;
        }
        // Ranks i+1 ..= j, their mean.
        let rank = (i + 1 + j) as f64 / 2.0;
        for &k in &order[i..j] {
            ranks[k] = rank;
        }
        if j - i > 1 {
            ties.push(j - i);
        }
        i = j;
    }
    (ranks, ties)
}

/// `Σ (t³ - t)` over the tie groups.
pub(crate) fn tie_sum(ties: &[usize]) -> f64 {
    ties.iter()
        .map(|&t| {
            let t = t as f64;
            t * t * t - t
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(f64::MIN_POSITIVE)
    }

    #[test]
    fn lgamma_matches_factorials() {
        let mut fact = 1.0_f64;
        for n in 1..30 {
            fact *= n as f64;
            assert!((lgamma(n as f64 + 1.0) - fact.ln()).abs() < 1e-12, "{n}!");
        }
        assert!(close(lgamma(0.5), PI.sqrt().ln(), 1e-14));
        assert!(close(lgamma(100.0), 359.134_205_369_575_4, 1e-14));
    }

    /// Known quantiles: each upper tail is what its table says.
    #[test]
    fn tails_at_known_quantiles() {
        assert!(close(norm_sf(1.959_963_984_540_054), 0.025, 1e-13));
        assert!(close(norm_sf(-1.959_963_984_540_054), 0.975, 1e-13));
        assert!(close(norm_sf(0.0), 0.5, 1e-15));
        assert!(close(t_sf(2.228_138_851_986_274, 10.0), 0.025, 1e-12));
        assert!(close(t_sf(-2.228_138_851_986_274, 10.0), 0.975, 1e-12));
        assert!(close(t_sf(1.0, 1.0), 0.25, 1e-14), "Cauchy");
        assert!(close(f_sf(4.964_602_743_730_711, 1.0, 10.0), 0.05, 1e-12));
        assert!(close(chi2_sf(3.841_458_820_694_124, 1.0), 0.05, 1e-12));
        assert!(close(chi2_sf(2.0, 2.0), (-1.0_f64).exp(), 1e-14));
        // Far tails keep their digits.
        assert!(close(norm_sf(10.0), 7.619_853_024_160_527e-24, 1e-12));
        assert!(close(chi2_sf(100.0, 2.0), (-50.0_f64).exp(), 1e-12));
    }

    #[test]
    fn ties_get_their_mean_rank() {
        let (ranks, ties) = rank_average(&[10.0, 20.0, 10.0, 30.0, 10.0]);
        assert_eq!(ranks, [2.0, 4.0, 2.0, 5.0, 2.0]);
        assert_eq!(ties, [3]);
        assert_eq!(tie_sum(&ties), 24.0);
    }

    /// Missing values give NaN; the ends of each range give 0 or 1 exactly.
    #[test]
    fn the_edges_of_each_function() {
        // Below 0.5 by reflection: Γ(1/4) and |Γ(-1/2)| = 2√π.
        assert!(close(lgamma(0.25), 3.625_609_908_221_908_f64.ln(), 1e-13));
        assert!(close(lgamma(-0.5), (2.0 * PI.sqrt()).ln(), 1e-13));
        let nan = f64::NAN;
        assert!(betainc(nan, 1.0, 0.5, 0.5).is_nan());
        assert_eq!(betainc(2.0, 3.0, 0.0, 1.0), 0.0);
        assert_eq!(betainc(2.0, 3.0, 1.0, 0.0), 1.0);
        assert!(gammaincc(1.0, nan).is_nan());
        assert_eq!(gammaincc(1.0, 0.0), 1.0);
        assert_eq!(gammaincc(1.0, f64::INFINITY), 0.0);
        assert!(norm_sf(nan).is_nan());
        assert!(t_sf(1.0, 0.0).is_nan() && t_sf(nan, 3.0).is_nan());
        assert_eq!(t_sf(f64::INFINITY, 3.0), 0.0);
        assert_eq!(t_sf(f64::NEG_INFINITY, 3.0), 1.0);
        assert!(f_sf(1.0, 0.0, 2.0).is_nan());
        assert_eq!(f_sf(0.0, 1.0, 2.0), 1.0);
        assert_eq!(f_sf(f64::INFINITY, 1.0, 2.0), 0.0);
        assert!(chi2_sf(1.0, 0.0).is_nan() && chi2_sf(nan, 1.0).is_nan());
    }
}
