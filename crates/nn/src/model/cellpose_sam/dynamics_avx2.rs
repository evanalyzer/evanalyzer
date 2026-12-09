//! # dynamics_avx2
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-09
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Cellpose's interpolated dynamics with AVX2: 8 cell pixels follow the
//! flows at once (the bilinear lookups as gathers). Lane by lane the same
//! operations in the same order as `post::follow_flows_interpolated`'s
//! scalar loop - no FMA - so the positions are bit-identical: a corner
//! outside the image gets weight `+0.0` instead of being skipped, which
//! adds an exact zero (the flows are finite).

use std::arch::x86_64::*;

/// Lanes per step.
const LANES: usize = 8;

/// Writes the final `(y, x)` of every cell pixel into `ends` (non-cell
/// entries are left as they are). `flows` holds `(dy, dx)` per pixel,
/// already masked and divided by the flow scale. Needs `width` and
/// `height` of at least 2 and `2 * width * height <= i32::MAX`.
///
/// # Safety
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn follow_flows_interpolated(
    flows: &[[f32; 2]],
    is_cell: &[bool],
    width: usize,
    height: usize,
    flow_iterations: usize,
    ends: &mut [(usize, usize)],
) {
    debug_assert!(width >= 2 && height >= 2);
    debug_assert!(2 * width * height <= i32::MAX as usize);
    debug_assert_eq!(flows.len(), width * height);
    let mut batch = [0usize; LANES];
    let mut n = 0;
    for (i, _) in is_cell.iter().enumerate().filter(|(_, c)| **c) {
        batch[n] = i;
        n += 1;
        if n == LANES {
            // SAFETY: AVX2 is enabled for this function; the caller
            // guarantees the sizes.
            unsafe { step_batch(flows, &batch, n, width, height, flow_iterations, ends) };
            n = 0;
        }
    }
    if n > 0 {
        // Unused lanes repeat the first pixel; their results are dropped.
        for lane in n..LANES {
            batch[lane] = batch[0];
        }
        // SAFETY: as above.
        unsafe { step_batch(flows, &batch, n, width, height, flow_iterations, ends) };
    }
}

/// Follows the flows from the `LANES` pixels of `batch`, writes the first
/// `used` results.
#[target_feature(enable = "avx2")]
unsafe fn step_batch(
    flows: &[[f32; 2]],
    batch: &[usize; LANES],
    used: usize,
    width: usize,
    height: usize,
    flow_iterations: usize,
    ends: &mut [(usize, usize)],
) {
    let start_y = batch.map(|i| (i / width) as f32);
    let start_x = batch.map(|i| (i % width) as f32);
    // SAFETY (whole body): AVX2 is enabled; every gather index is a
    // clamped pixel index `< width * height` times 2 (+1 for dx), inside
    // `flows` (the caller guarantees it fits in i32).
    unsafe {
        let mut py = _mm256_loadu_ps(start_y.as_ptr());
        let mut px = _mm256_loadu_ps(start_x.as_ptr());
        let (len_y, len_x) = (_mm256_set1_ps(height as f32), _mm256_set1_ps(width as f32));
        let (len1_y, len1_x) = (
            _mm256_set1_ps((height - 1) as f32),
            _mm256_set1_ps((width - 1) as f32),
        );
        let (half, one, zero) = (
            _mm256_set1_ps(0.5),
            _mm256_set1_ps(1.0),
            _mm256_setzero_ps(),
        );
        let (h_i, w_i) = (
            _mm256_set1_epi32(height as i32),
            _mm256_set1_epi32(width as i32),
        );
        let (h1_i, w1_i) = (
            _mm256_set1_epi32(height as i32 - 1),
            _mm256_set1_epi32(width as i32 - 1),
        );
        let (zero_i, minus1_i, one_i) = (
            _mm256_setzero_si256(),
            _mm256_set1_epi32(-1),
            _mm256_set1_epi32(1),
        );
        let base = flows.as_ptr() as *const f32;
        for _ in 0..flow_iterations.max(1) {
            // Sampling coordinates: `p * len / (len - 1) - 0.5`.
            let uy = _mm256_sub_ps(_mm256_div_ps(_mm256_mul_ps(py, len_y), len1_y), half);
            let ux = _mm256_sub_ps(_mm256_div_ps(_mm256_mul_ps(px, len_x), len1_x), half);
            let (y0, x0) = (_mm256_floor_ps(uy), _mm256_floor_ps(ux));
            let (ty, tx) = (_mm256_sub_ps(uy, y0), _mm256_sub_ps(ux, x0));
            let wy = [_mm256_sub_ps(one, ty), ty];
            let wx = [_mm256_sub_ps(one, tx), tx];
            let yi0 = _mm256_cvttps_epi32(y0);
            let xi0 = _mm256_cvttps_epi32(x0);
            let yi = [yi0, _mm256_add_epi32(yi0, one_i)];
            let xi = [xi0, _mm256_add_epi32(xi0, one_i)];
            // Inside the image (`0 <= v < len`), and clamped into it.
            let inside = |v: __m256i, len: __m256i| {
                _mm256_and_si256(_mm256_cmpgt_epi32(v, minus1_i), _mm256_cmpgt_epi32(len, v))
            };
            let clamp =
                |v: __m256i, max: __m256i| _mm256_min_epi32(_mm256_max_epi32(v, zero_i), max);
            let in_y = [inside(yi[0], h_i), inside(yi[1], h_i)];
            let in_x = [inside(xi[0], w_i), inside(xi[1], w_i)];
            let row = [
                _mm256_mullo_epi32(clamp(yi[0], h1_i), w_i),
                _mm256_mullo_epi32(clamp(yi[1], h1_i), w_i),
            ];
            let col = [clamp(xi[0], w1_i), clamp(xi[1], w1_i)];
            let (mut vy, mut vx) = (zero, zero);
            for dy in 0..2 {
                for dx in 0..2 {
                    let valid = _mm256_castsi256_ps(_mm256_and_si256(in_y[dy], in_x[dx]));
                    let w = _mm256_and_ps(_mm256_mul_ps(wy[dy], wx[dx]), valid);
                    let idx = _mm256_slli_epi32::<1>(_mm256_add_epi32(row[dy], col[dx]));
                    let fy = _mm256_i32gather_ps::<4>(base, idx);
                    let fx = _mm256_i32gather_ps::<4>(base.add(1), idx);
                    vy = _mm256_add_ps(vy, _mm256_mul_ps(w, fy));
                    vx = _mm256_add_ps(vx, _mm256_mul_ps(w, fx));
                }
            }
            // `(p + step).clamp(0, len - 1)`.
            py = _mm256_min_ps(_mm256_max_ps(_mm256_add_ps(py, vy), zero), len1_y);
            px = _mm256_min_ps(_mm256_max_ps(_mm256_add_ps(px, vx), zero), len1_x);
        }
        let (mut out_y, mut out_x) = ([0i32; LANES], [0i32; LANES]);
        _mm256_storeu_si256(out_y.as_mut_ptr() as *mut __m256i, _mm256_cvttps_epi32(py));
        _mm256_storeu_si256(out_x.as_mut_ptr() as *mut __m256i, _mm256_cvttps_epi32(px));
        for lane in 0..used {
            ends[batch[lane]] = (out_y[lane] as usize, out_x[lane] as usize);
        }
    }
}
