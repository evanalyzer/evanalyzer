//! # Euclidean feature transform
//!
//! For every pixel of a grid the nearest "feature" pixel - a port of SciPy's
//! `ndimage.distance_transform_edt(..., return_indices=True)`
//! (scipy/ndimage/src/ni_morphology.c: `_ComputeFT` / `_VoronoiFT`, Maurer,
//! Qi & Raghavan 2003), 2D, keeping its arithmetic and the order it settles
//! ties in - so objects expanded with it get exactly the pixels of that
//! SciPy call, and a pixel equally far from two objects always goes to the
//! same one, deterministically.
//!
//! First every column is scanned on its own (the nearest feature in the
//! column), then every row picks among its columns' candidates the lower
//! envelope of their distance parabolas.
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Portions ported from SciPy, Copyright (c) 2001-2002 Enthought, Inc.
//! 2003, SciPy Developers, BSD-3-Clause - see the third-party notices
//! (About > Licenses).

/// The nearest feature of every pixel of a grid (row-major), 8 bytes per
/// pixel.
pub(crate) struct NearestFeatures {
    /// (row, column) per pixel; row -1: the grid has no feature.
    ft: Vec<[i32; 2]>,
}

impl NearestFeatures {
    /// Pixel `i`'s nearest feature as (row, column).
    pub(crate) fn get(&self, i: usize) -> Option<(i64, i64)> {
        let [r, c] = self.ft[i];
        (r >= 0).then_some((r as i64, c as i64))
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.ft.len()
    }
}

/// The nearest feature of every pixel of a `width` x `height` grid
/// (row-major) - none when the grid has no feature.
pub(crate) fn nearest_features(
    width: usize,
    height: usize,
    is_feature: impl Fn(usize, usize) -> bool,
) -> NearestFeatures {
    // The column pass's candidates, each row then replaced by its nearest.
    let mut ft: Vec<[i32; 2]> = column_pass(width, height, is_feature);
    if width.max(height) <= EXACT_IN_I64 {
        let mut envelope = Vec::with_capacity(width);
        for y in 0..height {
            voronoi_row::<i64>(&mut ft[y * width..(y + 1) * width], y as i32, &mut envelope);
        }
    } else {
        let mut envelope = Vec::with_capacity(width);
        for y in 0..height {
            voronoi_row::<f64>(&mut ft[y * width..(y + 1) * width], y as i32, &mut envelope);
        }
    }
    NearestFeatures { ft }
}

/// [`nearest_features`] for the pixels of `rows` only, a row at a time:
/// `each_row(y, nearest)` with row `y`'s nearest features as (row,
/// column), row -1: none - the same as [`nearest_features`] gives for it.
/// Holds 4 bytes per pixel of the grid (the column pass), not 8.
pub(crate) fn nearest_features_by_row(
    width: usize,
    height: usize,
    rows: std::ops::Range<usize>,
    is_feature: impl Fn(usize, usize) -> bool,
    mut each_row: impl FnMut(usize, &[[i32; 2]]),
) {
    // Each pixel's nearest feature in its column: the row, -1: none.
    let columns: Vec<i32> = column_pass(width, height, is_feature);
    let rows = rows.start.min(height)..rows.end.min(height);
    let mut nearest: Vec<[i32; 2]> = vec![[-1, 0]; width];
    if width.max(height) <= EXACT_IN_I64 {
        let mut envelope = Vec::with_capacity(width);
        for y in rows {
            let line = &columns[y * width..(y + 1) * width];
            row_envelope::<i64>(line.iter().copied(), y as i32, &mut envelope);
            nearest_on_envelope(&envelope, &mut nearest, [-1, 0]);
            each_row(y, &nearest);
        }
    } else {
        let mut envelope = Vec::with_capacity(width);
        for y in rows {
            let line = &columns[y * width..(y + 1) * width];
            row_envelope::<f64>(line.iter().copied(), y as i32, &mut envelope);
            nearest_on_envelope(&envelope, &mut nearest, [-1, 0]);
            each_row(y, &nearest);
        }
    }
}

/// A column pass candidate: the feature's row (-1: none), and where kept
/// its column.
trait ColumnCandidate: Copy {
    const NONE: Self;
    fn at(row: i32, column: i32) -> Self;
    fn row(self) -> i32;
}

impl ColumnCandidate for i32 {
    const NONE: Self = -1;
    fn at(row: i32, _: i32) -> Self {
        row
    }
    fn row(self) -> i32 {
        self
    }
}

impl ColumnCandidate for [i32; 2] {
    const NONE: Self = [-1, 0];
    fn at(row: i32, column: i32) -> Self {
        [row, column]
    }
    fn row(self) -> i32 {
        self[0]
    }
}

/// Along the rows of each column (SciPy's d = 0): the column's features.
/// On a column all candidates lie on the line, so SciPy's pass there is
/// the nearest feature in the column, a tie to the upper one (each stays
/// on the envelope; the earlier wins a tie) - here worked out row by row
/// for all columns at once (the memory in order, not one column at a time
/// across all rows): down, the nearest feature above (or on) each pixel,
/// then up, the one below if it is nearer.
fn column_pass<T: ColumnCandidate>(
    width: usize,
    height: usize,
    is_feature: impl Fn(usize, usize) -> bool,
) -> Vec<T> {
    let mut ft: Vec<T> = vec![T::NONE; width * height];
    for y in 0..height {
        let (done, rest) = ft.split_at_mut(y * width);
        let row = &mut rest[..width];
        let yi = y as i32;
        match y.checked_sub(1) {
            None => {
                for (x, candidate) in row.iter_mut().enumerate() {
                    if is_feature(x, y) {
                        *candidate = T::at(yi, x as i32);
                    }
                }
            }
            Some(a) => {
                let above = &done[a * width..];
                for (x, (candidate, above)) in row.iter_mut().zip(above).enumerate() {
                    *candidate = if is_feature(x, y) {
                        T::at(yi, x as i32)
                    } else {
                        *above
                    };
                }
            }
        }
    }
    let mut below: Vec<i32> = vec![-1; width];
    for y in (0..height).rev() {
        let row = &mut ft[y * width..(y + 1) * width];
        let y = y as i32;
        for (x, (candidate, below)) in row.iter_mut().zip(below.iter_mut()).enumerate() {
            let up = candidate.row();
            if up == y {
                *below = up;
            } else if *below >= 0 && (up < 0 || *below - y < y - up) {
                *candidate = T::at(*below, x as i32);
            }
        }
    }
    ft
}

/// Grid sides up to which the row pass computes in `i64`: its terms are at
/// most 4 · side³ (2^50 here), so f64 holds them exactly too - the same
/// results either way.
const EXACT_IN_I64: usize = 1 << 16;

/// The row pass of [`nearest_features`] on its own: `line` holds row `y`'s
/// candidates (each column's nearest feature in that column as (row,
/// column) - the column its position -, row -1: none); afterwards each position holds the nearest of
/// them - the same as [`nearest_features`] gives for that row when the
/// candidates are its column pass's. `envelope` is scratch space.
pub(crate) fn nearest_in_row(line: &mut [[i32; 2]], y: usize, envelope: &mut RowEnvelope) {
    voronoi_row::<f64>(line, y as i32, &mut envelope.0);
}

/// Scratch space of [`nearest_in_row`].
#[derive(Default)]
pub(crate) struct RowEnvelope(Vec<Candidate<f64>>);

impl RowEnvelope {
    pub(crate) fn with_capacity(width: usize) -> Self {
        Self(Vec::with_capacity(width))
    }
}

/// The numbers the row pass computes in: `i64`, or `f64` as SciPy.
trait Number:
    Copy
    + PartialOrd
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<Output = Self>
{
    const ZERO: Self;
    fn of(v: i64) -> Self;
}

impl Number for i64 {
    const ZERO: Self = 0;
    fn of(v: i64) -> Self {
        v
    }
}

impl Number for f64 {
    const ZERO: Self = 0.0;
    fn of(v: i64) -> Self {
        v as f64
    }
}

/// A candidate on a row's lower envelope: its column, its squared distance
/// across (rows away from the line), and itself.
#[derive(Clone, Copy)]
pub(crate) struct Candidate<T> {
    along: T,
    across2: T,
    at: [i32; 2],
}

/// SciPy's `_VoronoiFT` along row `y` (d = 1, the candidates' column the
/// coordinate along it), in place: `line` holds the column pass's
/// candidates (row -1: none; the column their position), afterwards each
/// position the candidate nearest to it.
fn voronoi_row<T: Number>(line: &mut [[i32; 2]], y: i32, g: &mut Vec<Candidate<T>>) {
    row_envelope::<T>(line.iter().map(|c| c[0]), y, g);
    // Without candidates the line keeps its (none).
    nearest_on_envelope(g, line, [-1, 0]);
}

/// The lower envelope `g` of row `y`'s candidates (`rows`: each column's
/// candidate row in order, -1: none): the same arithmetic and comparisons
/// as SciPy's general loop; it keeps what it needs of each candidate, so
/// the row isn't copied first.
fn row_envelope<T: Number>(rows: impl Iterator<Item = i32>, y: i32, g: &mut Vec<Candidate<T>>) {
    g.clear();
    for (x, row) in rows.enumerate() {
        if row < 0 {
            continue;
        }
        let fd = T::of(x as i64);
        let tw = T::of(i64::from(row - y));
        let w_r = tw * tw;
        while g.len() >= 2 {
            let (c1, c2) = (g[g.len() - 1], g[g.len() - 2]);
            let a = c1.along - c2.along;
            let b = fd - c1.along;
            let (u_r, v_r) = (c2.across2, c1.across2);
            let c = a + b;
            if c * v_r - b * u_r - a * w_r - a * b * c <= T::ZERO {
                break;
            }
            g.pop();
        }
        g.push(Candidate {
            along: fd,
            across2: w_r,
            at: [row, x as i32],
        });
    }
}

/// Each position of `out` the candidate of envelope `g` nearest to it (as
/// SciPy walks it); all `none` without candidates.
fn nearest_on_envelope<T: Number>(g: &[Candidate<T>], out: &mut [[i32; 2]], none: [i32; 2]) {
    if g.is_empty() {
        out.fill(none);
        return;
    }
    // The squared distance from position `ii` to candidate `k`.
    let distance = |k: &Candidate<T>, ii: usize| -> T {
        let along = k.along - T::of(ii as i64);
        along * along + k.across2
    };
    let mut l = 0;
    for (ii, out) in out.iter_mut().enumerate() {
        let mut delta1 = distance(&g[l], ii);
        while l + 1 < g.len() {
            let delta2 = distance(&g[l + 1], ii);
            if delta1 <= delta2 {
                break;
            }
            delta1 = delta2;
            l += 1;
        }
        *out = g[l].at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brute force: the nearest feature's squared distance.
    fn nearest_distance2(
        width: usize,
        height: usize,
        features: &[(usize, usize)],
        x: usize,
        y: usize,
    ) -> i64 {
        features
            .iter()
            .map(|&(fx, fy)| {
                let (dx, dy) = (fx as i64 - x as i64, fy as i64 - y as i64);
                dx * dx + dy * dy
            })
            .min()
            .unwrap_or_else(|| panic!("no feature in {width}x{height}"))
    }

    #[test]
    fn every_pixel_gets_a_nearest_feature() {
        let (width, height) = (23, 17);
        // A deterministic scatter of features.
        let features: Vec<(usize, usize)> = (0..30)
            .map(|i| ((i * 7 + 3) % width, (i * 11 + 5) % height))
            .collect();
        let ft = nearest_features(width, height, |x, y| features.contains(&(x, y)));
        for y in 0..height {
            for x in 0..width {
                let (r, c) = ft.get(y * width + x).unwrap();
                assert!(features.contains(&(c as usize, r as usize)));
                let (dx, dy) = (c - x as i64, r - y as i64);
                assert_eq!(
                    dx * dx + dy * dy,
                    nearest_distance2(width, height, &features, x, y),
                    "pixel ({x}, {y})"
                );
            }
        }
    }

    /// The column pass gives what SciPy's `_VoronoiFT` down each column
    /// gives (the original way: column by column), ties included.
    #[test]
    fn the_column_pass_is_scipys() {
        let mut seed = 3u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 33
        };
        for (width, height, every) in [(1, 1, 1), (5, 9, 3), (31, 40, 7), (64, 17, 2), (13, 50, 40)]
        {
            let features: Vec<bool> = (0..width * height).map(|_| next() % every == 0).collect();
            let is_feature = |x: usize, y: usize| features[y * width + x];
            // The reference: SciPy's column pass, then its row pass.
            let mut expected = vec![[-1i32, 0]; width * height];
            let (mut g, mut f) = (Vec::new(), Vec::new());
            for x in 0..width {
                let mut line: Vec<[i32; 2]> = (0..height)
                    .map(|y| {
                        if is_feature(x, y) {
                            [y as i32, x as i32]
                        } else {
                            [-1, 0]
                        }
                    })
                    .collect();
                voronoi_ft(&mut line, [0, x as i32], 0, &mut g, &mut f);
                for (y, c) in line.iter().enumerate() {
                    expected[y * width + x] = *c;
                }
            }
            for y in 0..height {
                voronoi_ft(
                    &mut expected[y * width..(y + 1) * width],
                    [y as i32, 0],
                    1,
                    &mut g,
                    &mut f,
                );
            }
            let ft = nearest_features(width, height, is_feature);
            assert_eq!(ft.ft, expected, "{width}x{height}");
        }
    }

    /// SciPy's `_VoronoiFT` along one line - the reference: the general loop,
    /// as ported (the row pass is it for d = 1).
    /// (`d`: the axis it runs along, 0 =
    /// down a column, 1 = along a row; `coor`: the line's coordinate on the
    /// other axis): each position gets the candidate (row -1: none) nearest to
    /// it. `g` and `f` are scratch space.
    fn voronoi_ft(
        line: &mut [[i32; 2]],
        coor: [i32; 2],
        d: usize,
        g: &mut Vec<usize>,
        f: &mut Vec<[i32; 2]>,
    ) {
        let other = 1 - d;
        f.clear();
        f.extend_from_slice(line);
        let f = &*f;
        g.clear();
        for (ii, fi) in f.iter().enumerate() {
            if fi[0] < 0 {
                continue;
            }
            let fd = fi[d] as f64;
            let tw = (fi[other] - coor[other]) as f64;
            let w_r = tw * tw;
            while g.len() >= 2 {
                let idx1 = g[g.len() - 1];
                let idx2 = g[g.len() - 2];
                let f1 = f[idx1][d] as f64;
                let a = f1 - f[idx2][d] as f64;
                let b = fd - f1;
                let tu = (f[idx2][other] - coor[other]) as f64;
                let tv = (f[idx1][other] - coor[other]) as f64;
                let (u_r, v_r) = (tu * tu, tv * tv);
                let c = a + b;
                if c * v_r - b * u_r - a * w_r - a * b * c <= 0.0 {
                    break;
                }
                g.pop();
            }
            g.push(ii);
        }
        if g.is_empty() {
            return;
        }
        // The squared distance from position `ii` to candidate `f[k]`.
        let distance = |k: usize, ii: usize| -> f64 {
            let along = (f[k][d] as i64 - ii as i64) as f64;
            let across = (f[k][other] - coor[other]) as f64;
            along * along + across * across
        };
        let mut l = 0;
        for (ii, out) in line.iter_mut().enumerate() {
            let mut delta1 = distance(g[l], ii);
            while l + 1 < g.len() {
                let delta2 = distance(g[l + 1], ii);
                if delta1 <= delta2 {
                    break;
                }
                delta1 = delta2;
                l += 1;
            }
            *out = f[g[l]];
        }
    }

    /// The row pass in `i64` and in `f64` and SciPy's general loop give the
    /// same, ties included (many equally far candidates); the rows asked
    /// for alone are the whole grid's.
    #[test]
    fn the_row_pass_is_scipys_in_both_number_types() {
        let mut seed = 17u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 33
        };
        for (width, height, every) in [
            (1, 3, 1),
            (7, 7, 2),
            (40, 33, 5),
            (120, 90, 60),
            (200, 9, 3),
        ] {
            let features: Vec<bool> = (0..width * height).map(|_| next() % every == 0).collect();
            let is_feature = |x: usize, y: usize| features[y * width + x];
            let whole = nearest_features(width, height, is_feature);
            // The column pass alone, then each row three ways.
            let columns: Vec<[i32; 2]> = column_pass(width, height, is_feature);
            let (mut g, mut f) = (Vec::new(), Vec::new());
            let (mut exact, mut wide) = (Vec::new(), Vec::new());
            for y in 0..height {
                let row = &columns[y * width..(y + 1) * width];
                let mut scipy = row.to_vec();
                voronoi_ft(&mut scipy, [y as i32, 0], 1, &mut g, &mut f);
                let mut in_i64 = row.to_vec();
                voronoi_row::<i64>(&mut in_i64, y as i32, &mut exact);
                let mut in_f64 = row.to_vec();
                voronoi_row::<f64>(&mut in_f64, y as i32, &mut wide);
                assert_eq!(in_i64, scipy, "{width}x{height} row {y}");
                assert_eq!(in_f64, scipy, "{width}x{height} row {y}");
                assert_eq!(&whole.ft[y * width..(y + 1) * width], &scipy[..]);
            }
            // Row by row (the 4-byte column pass), only the rows asked for.
            let (from, to) = (height / 3, height - height / 4);
            let mut seen = Vec::new();
            nearest_features_by_row(width, height, from..to, is_feature, |y, nearest| {
                assert_eq!(nearest, &whole.ft[y * width..(y + 1) * width], "row {y}");
                seen.push(y);
            });
            assert_eq!(seen, (from..to).collect::<Vec<_>>());
        }
    }

    #[test]
    fn without_features_nothing_is_nearest() {
        let ft = nearest_features(4, 3, |_, _| false);
        assert!((0..ft.len()).all(|i| ft.get(i).is_none()));
        nearest_features_by_row(
            4,
            3,
            0..3,
            |_, _| false,
            |_, nearest| {
                assert!(nearest.iter().all(|c| c[0] < 0));
            },
        );
    }
}
