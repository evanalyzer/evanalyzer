//! # stats
//!
//! The computations of the `scipy.stats` subset on plain numbers:
//! each test's statistic and p-value as SciPy 1.18 defines them
//! (documented behaviour: which statistic is reported, when the exact
//! distribution is used, continuity and tie corrections). NaN handling and
//! argument checks are the caller's (`scipy.rs`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::special::{betainc, chi2_sf, f_sf, norm_sf, rank_average, t_sf, tie_sum};

/// `alternative=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alternative {
    TwoSided,
    Less,
    Greater,
}

/// Exact or normal approximation (`method=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Auto,
    Exact,
    Asymptotic,
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Sum of squared deviations from the mean.
fn ss(xs: &[f64]) -> f64 {
    let m = mean(xs);
    xs.iter().map(|x| (x - m) * (x - m)).sum()
}

/// The p-value of a t statistic.
fn t_pvalue(t: f64, df: f64, alternative: Alternative) -> f64 {
    match alternative {
        Alternative::TwoSided => (2.0 * t_sf(t.abs(), df)).min(1.0),
        Alternative::Greater => t_sf(t, df),
        Alternative::Less => t_sf(-t, df),
    }
}

/// The p-value of a z statistic.
fn z_pvalue(z: f64, alternative: Alternative) -> f64 {
    match alternative {
        Alternative::TwoSided => (2.0 * norm_sf(z.abs())).min(1.0),
        Alternative::Greater => norm_sf(z),
        Alternative::Less => norm_sf(-z),
    }
}

/// `ttest_ind`: (t, p, df); Welch's test unless `equal_var`.
pub(crate) fn ttest_ind(
    a: &[f64],
    b: &[f64],
    equal_var: bool,
    alternative: Alternative,
) -> (f64, f64, f64) {
    let (n1, n2) = (a.len() as f64, b.len() as f64);
    let (v1, v2) = (ss(a) / (n1 - 1.0), ss(b) / (n2 - 1.0));
    let difference = mean(a) - mean(b);
    let (se, df) = if equal_var {
        let df = n1 + n2 - 2.0;
        let pooled = ((n1 - 1.0) * v1 + (n2 - 1.0) * v2) / df;
        ((pooled * (1.0 / n1 + 1.0 / n2)).sqrt(), df)
    } else {
        let (q1, q2) = (v1 / n1, v2 / n2);
        let df = (q1 + q2) * (q1 + q2) / (q1 * q1 / (n1 - 1.0) + q2 * q2 / (n2 - 1.0));
        ((q1 + q2).sqrt(), df)
    };
    let t = difference / se;
    (t, t_pvalue(t, df, alternative), df)
}

/// `ttest_rel`: (t, p, df) of the differences.
pub(crate) fn ttest_rel(a: &[f64], b: &[f64], alternative: Alternative) -> (f64, f64, f64) {
    let d: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    let n = d.len() as f64;
    let df = n - 1.0;
    let sd = (ss(&d) / df).sqrt();
    let t = mean(&d) / (sd / n.sqrt());
    (t, t_pvalue(t, df, alternative), df)
}

/// `mannwhitneyu`: (U of `x`, p). `Err`: the asked-for method can't be
/// used.
pub(crate) fn mannwhitneyu(
    x: &[f64],
    y: &[f64],
    use_continuity: bool,
    alternative: Alternative,
    method: Method,
) -> Result<(f64, f64), String> {
    let (n1, n2) = (x.len(), y.len());
    let all: Vec<f64> = x.iter().chain(y).copied().collect();
    let (ranks, ties) = rank_average(&all);
    let r1: f64 = ranks[..n1].iter().sum();
    let (f1, f2) = (n1 as f64, n2 as f64);
    let u1 = r1 - f1 * (f1 + 1.0) / 2.0;
    let u2 = f1 * f2 - u1;
    let method = match method {
        Method::Auto if (n1 > 8 && n2 > 8) || !ties.is_empty() => Method::Asymptotic,
        Method::Auto => Method::Exact,
        m => m,
    };
    // The U whose upper tail is the p-value.
    let u = match alternative {
        Alternative::TwoSided => u1.max(u2),
        Alternative::Greater => u1,
        Alternative::Less => u2,
    };
    let mut p = if method == Method::Exact {
        if !ties.is_empty() {
            return Err("method='exact' with tied values is not supported internally".into());
        }
        let counts = mwu_counts(n1.min(n2), n1.max(n2)).ok_or_else(|| {
            "the samples are too large for method='exact' - use 'asymptotic'".to_string()
        })?;
        let total: f64 = counts.iter().map(|&c| c as f64).sum();
        let from = u.ceil().max(0.0) as usize;
        counts.iter().skip(from).map(|&c| c as f64).sum::<f64>() / total
    } else {
        let n = f1 + f2;
        let mu = f1 * f2 / 2.0;
        let s = (f1 * f2 / 12.0 * ((n + 1.0) - tie_sum(&ties) / (n * (n - 1.0)))).sqrt();
        let correction = if use_continuity { 0.5 } else { 0.0 };
        norm_sf((u - mu - correction) / s)
    };
    if alternative == Alternative::TwoSided {
        p *= 2.0;
    }
    Ok((u1, p.clamp(0.0, 1.0)))
}

/// The longest table of exact counts.
const MAX_EXACT: usize = 1 << 24;

/// How many arrangements of `m` and `n` values give each U = 0..=mn: the
/// coefficients of the Gaussian binomial `[m+n choose m]_q`. `None` when
/// they don't fit.
fn mwu_counts(m: usize, n: usize) -> Option<Vec<i128>> {
    // Far above what fits - and no table for it made first.
    let len = m.checked_mul(n).filter(|l| *l <= MAX_EXACT)? + 1;
    let mut c = vec![0i128; len];
    c[0] = 1;
    // ∏_{i=1..m} (1 - q^{n+i}) / (1 - q^i).
    for i in 1..=m {
        let k = n + i;
        for j in (k..len).rev() {
            c[j] = c[j].checked_sub(c[j - k])?;
        }
        for j in i..len {
            c[j] = c[j].checked_add(c[j - i])?;
        }
    }
    Some(c)
}

/// `wilcoxon` (`zero_method="wilcox"`): (T, p).
pub(crate) fn wilcoxon(
    d: &[f64],
    correction: bool,
    alternative: Alternative,
    method: Method,
) -> Result<(f64, f64), String> {
    let had_zeros = d.contains(&0.0);
    let given = d.len();
    let d: Vec<f64> = d.iter().copied().filter(|v| *v != 0.0).collect();
    let n = d.len();
    let magnitudes: Vec<f64> = d.iter().map(|v| v.abs()).collect();
    let (ranks, ties) = rank_average(&magnitudes);
    let r_plus: f64 = d
        .iter()
        .zip(&ranks)
        .filter(|(v, _)| **v > 0.0)
        .map(|(_, r)| r)
        .sum();
    let r_minus: f64 = d
        .iter()
        .zip(&ranks)
        .filter(|(v, _)| **v < 0.0)
        .map(|(_, r)| r)
        .sum();
    let statistic = if alternative == Alternative::TwoSided {
        r_plus.min(r_minus)
    } else {
        r_plus
    };
    // SciPy 1.18's choice: exact without ties and zeros; with them a
    // permutation test (every sign pattern) while that is at most 2^13
    // patterns; else (and above 50 values) the normal approximation.
    let permutation = method == Method::Auto && given <= 13 && (!ties.is_empty() || had_zeros);
    let method = match method {
        Method::Auto if given <= 50 && ties.is_empty() && !had_zeros => Method::Exact,
        Method::Auto => Method::Asymptotic,
        m => m,
    };
    let nf = n as f64;
    let tails = |at_most: f64, at_least: f64| match alternative {
        Alternative::TwoSided => (2.0 * at_most.min(at_least)).clamp(0.0, 1.0),
        Alternative::Greater => at_least,
        Alternative::Less => at_most,
    };
    let p = if permutation {
        let (at_most, at_least) = signed_rank_permutation(&ranks, r_plus);
        tails(at_most, at_least)
    } else if method == Method::Exact {
        // With ties or zeros the statistic can be a half: rounded to the
        // conservative side in each tail, as SciPy does.
        // 2^n patterns: more don't fit into a float.
        if n > 1000 {
            return Err(
                "the samples are too large for method='exact' - use 'asymptotic'".to_string(),
            );
        }
        let counts = signed_rank_counts(n);
        let total: f64 = counts.iter().sum();
        let last = counts.len() - 1;
        let up = (r_plus.ceil() as usize).min(last);
        let down = (r_plus.floor() as usize).min(last);
        let at_most = counts[..=up].iter().sum::<f64>() / total;
        let at_least = counts[down..].iter().sum::<f64>() / total;
        tails(at_most, at_least)
    } else {
        let mn = nf * (nf + 1.0) / 4.0;
        let se = (nf * (nf + 1.0) * (2.0 * nf + 1.0) / 24.0 - tie_sum(&ties) / 48.0).sqrt();
        let shift = if !correction {
            0.0
        } else {
            match alternative {
                Alternative::TwoSided => 0.5 * (r_plus - mn).signum(),
                Alternative::Greater => 0.5,
                Alternative::Less => -0.5,
            }
        };
        z_pvalue((r_plus - mn - shift) / se, alternative)
    };
    Ok((statistic, p))
}

/// The share of sign patterns of `ranks` whose positive sum is at most and
/// at least `observed` (a permutation test over all 2^n patterns).
fn signed_rank_permutation(ranks: &[f64], observed: f64) -> (f64, f64) {
    let gamma = 1e-14 * observed.abs().max(1.0);
    let (mut at_most, mut at_least) = (0u64, 0u64);
    let patterns = 1u64 << ranks.len();
    for pattern in 0..patterns {
        let sum: f64 = ranks
            .iter()
            .enumerate()
            .filter(|(i, _)| pattern >> i & 1 == 1)
            .map(|(_, r)| r)
            .sum();
        at_most += u64::from(sum <= observed + gamma);
        at_least += u64::from(sum >= observed - gamma);
    }
    (
        at_most as f64 / patterns as f64,
        at_least as f64 / patterns as f64,
    )
}

/// How many sign patterns of ranks 1..=n give each sum of the positive
/// ranks 0..=n(n+1)/2.
fn signed_rank_counts(n: usize) -> Vec<f64> {
    let max = n * (n + 1) / 2;
    let mut c = vec![0.0; max + 1];
    c[0] = 1.0;
    for k in 1..=n {
        for s in (k..=max).rev() {
            c[s] += c[s - k];
        }
    }
    c
}

/// `f_oneway`: (F, p).
pub(crate) fn f_oneway(groups: &[Vec<f64>]) -> (f64, f64) {
    let k = groups.len() as f64;
    let n: f64 = groups.iter().map(|g| g.len() as f64).sum();
    let grand = groups.iter().flatten().sum::<f64>() / n;
    let between: f64 = groups
        .iter()
        .map(|g| {
            let d = mean(g) - grand;
            g.len() as f64 * d * d
        })
        .sum();
    let within: f64 = groups.iter().map(|g| ss(g)).sum();
    let (dfb, dfw) = (k - 1.0, n - k);
    let f = (between / dfb) / (within / dfw);
    (f, f_sf(f, dfb, dfw))
}

/// `kruskal`: (H, p). `Err`: every value the same.
pub(crate) fn kruskal(groups: &[Vec<f64>]) -> Result<(f64, f64), String> {
    let all: Vec<f64> = groups.iter().flatten().copied().collect();
    let n = all.len() as f64;
    let (ranks, ties) = rank_average(&all);
    let correction = 1.0 - tie_sum(&ties) / (n * n * n - n);
    if correction == 0.0 {
        return Err("All numbers are identical in kruskal".into());
    }
    let mut at = 0;
    let mut sum = 0.0;
    for g in groups {
        let r: f64 = ranks[at..at + g.len()].iter().sum();
        sum += r * r / g.len() as f64;
        at += g.len();
    }
    let h = (12.0 / (n * (n + 1.0)) * sum - 3.0 * (n + 1.0)) / correction;
    Ok((h, chi2_sf(h, groups.len() as f64 - 1.0)))
}

/// Pearson's r (NaN for a constant input).
fn correlation(x: &[f64], y: &[f64]) -> f64 {
    let (mx, my) = (mean(x), mean(y));
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        let (dx, dy) = (a - mx, b - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    (sxy / (sxx * syy).sqrt()).clamp(-1.0, 1.0)
}

/// r as NumPy's `corrcoef` computes it - the covariance divided by each
/// standard deviation in turn (SciPy's `spearmanr`; the last bit decides
/// whether a perfect ρ is 1 or 0.9999999999999999).
fn corrcoef(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    let (mx, my) = (mean(x), mean(y));
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        let (dx, dy) = (a - mx, b - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    let ddof = n - 1.0;
    (sxy / ddof / (sxx / ddof).sqrt() / (syy / ddof).sqrt()).clamp(-1.0, 1.0)
}

/// `pearsonr`: (r, p); r is NaN for a constant input.
pub(crate) fn pearsonr(x: &[f64], y: &[f64], alternative: Alternative) -> (f64, f64) {
    let n = x.len() as f64;
    let r = correlation(x, y);
    if r.is_nan() {
        return (f64::NAN, f64::NAN);
    }
    if x.len() == 2 {
        return (r, 1.0);
    }
    // r of uncorrelated normals: Beta(n/2 - 1, n/2 - 1) on [-1, 1].
    let ab = n / 2.0 - 1.0;
    let cdf = |r: f64| betainc(ab, ab, (1.0 + r) / 2.0, (1.0 - r) / 2.0);
    let sf = |r: f64| betainc(ab, ab, (1.0 - r) / 2.0, (1.0 + r) / 2.0);
    let p = match alternative {
        Alternative::TwoSided => (2.0 * sf(r.abs())).min(1.0),
        Alternative::Greater => sf(r),
        Alternative::Less => cdf(r),
    };
    (r, p)
}

/// `spearmanr`: (ρ, p).
pub(crate) fn spearmanr(a: &[f64], b: &[f64], alternative: Alternative) -> (f64, f64) {
    let (ra, _) = rank_average(a);
    let (rb, _) = rank_average(b);
    let rho = corrcoef(&ra, &rb);
    if rho.is_nan() {
        return (f64::NAN, f64::NAN);
    }
    let df = a.len() as f64 - 2.0;
    let t = rho * (df / ((rho + 1.0) * (1.0 - rho))).max(0.0).sqrt();
    (rho, t_pvalue(t, df, alternative))
}

/// `linregress`: slope, intercept, r, p, stderr, intercept_stderr.
pub(crate) struct Line {
    pub slope: f64,
    pub intercept: f64,
    pub rvalue: f64,
    pub pvalue: f64,
    pub stderr: f64,
    pub intercept_stderr: f64,
}

/// `Err`: every x the same.
pub(crate) fn linregress(x: &[f64], y: &[f64], alternative: Alternative) -> Result<Line, String> {
    let n = x.len() as f64;
    let (xm, ym) = (mean(x), mean(y));
    // The biased (1/n) covariances, as SciPy takes them.
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        sxx += (a - xm) * (a - xm);
        sxy += (a - xm) * (b - ym);
        syy += (b - ym) * (b - ym);
    }
    let (sxx, sxy, syy) = (sxx / n, sxy / n, syy / n);
    if sxx == 0.0 {
        return Err("Cannot calculate a linear regression if all x values are identical".into());
    }
    let slope = sxy / sxx;
    let intercept = ym - slope * xm;
    let denominator = (sxx * syy).sqrt();
    let r = if denominator == 0.0 {
        0.0
    } else {
        (sxy / denominator).clamp(-1.0, 1.0)
    };
    if x.len() == 2 {
        let pvalue = if y[0] == y[1] { 1.0 } else { 0.0 };
        return Ok(Line {
            slope,
            intercept,
            rvalue: r,
            pvalue,
            stderr: 0.0,
            intercept_stderr: 0.0,
        });
    }
    let df = n - 2.0;
    // SciPy's tiny offset keeps r = ±1 finite.
    const OFFSET: f64 = 1.0e-20;
    let t = r * (df / ((1.0 - r + OFFSET) * (1.0 + r + OFFSET))).sqrt();
    let stderr = ((1.0 - r * r) * syy / sxx / df).sqrt();
    Ok(Line {
        slope,
        intercept,
        rvalue: r,
        pvalue: t_pvalue(t, df, alternative),
        stderr,
        intercept_stderr: stderr * (sxx + xm * xm).sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_counts_are_the_number_of_arrangements() {
        let c = mwu_counts(3, 4).unwrap();
        assert_eq!(c.len(), 13);
        assert_eq!(c.iter().sum::<i128>(), 35, "C(7, 3)");
        assert_eq!(c, [1, 1, 2, 3, 4, 4, 5, 4, 4, 3, 2, 1, 1]);
        let w = signed_rank_counts(4);
        assert_eq!(w.iter().sum::<f64>(), 16.0);
        assert_eq!(w, [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn the_exact_mann_whitney_tail() {
        // x all below y: U = 0, the most extreme of C(8, 4) = 70.
        let (u, p) = mannwhitneyu(
            &[1.0, 2.0, 3.0, 4.0],
            &[5.0, 6.0, 7.0, 8.0],
            true,
            Alternative::Less,
            Method::Auto,
        )
        .unwrap();
        assert_eq!((u, p), (0.0, 1.0 / 70.0));
    }
}
