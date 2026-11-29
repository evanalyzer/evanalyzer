//! # linear_filters
//!
//! Gaussian blur, Sobel magnitude, the 3×3 spatial gradient and the
//! nearest-neighbour resize the commands use - with the conventions of
//! `kornia-imgproc` 0.2 they replace, bit for bit:
//!
//! - [`gaussian_blur`] / [`sobel_magnitude`]: separable correlation, the
//!   horizontal pass first, **zero** outside the image; the kernel's taps
//!   are summed in their order, starting from `0.0`.
//! - [`spatial_gradient`]: the normalized 3×3 Sobel (`/8`), edge pixels
//!   **replicated**; per pixel the 9 taps row by row, x and y together.
//! - [`resize_nearest`]: the half-pixel grid (`a·x + b`, `a = src/dst`,
//!   `b = a/2 - 1/2`), clamped and rounded.
//!
//! Each output pixel sees the same multiplies and adds in the same order
//! as before, only many pixels at once: the inner loops run over whole rows
//! (vectorized by the compiler) instead of pixel by pixel with bounds checks,
//! the image border comes from a padded row instead of a check per tap, and
//! the separable passes keep only the kernel's rows of the intermediate
//! result instead of a full image.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::Image;
use evanalyzer_cfg::core_types::InternalErrors;
use rayon::prelude::*;

#[cfg(test)]
mod tests;

/// A normalized 1-D Gaussian of `kernel_size` taps centred on the middle.
pub(crate) fn gaussian_kernel_1d(kernel_size: usize, sigma: f32) -> Vec<f32> {
    let mean = kernel_size.saturating_sub(1) as f32 / 2.0;
    let sigma_sq = sigma * sigma;
    let mut kernel: Vec<f32> = (0..kernel_size)
        .map(|i| {
            let x = i as f32 - mean;
            (-(x * x) / (2.0 * sigma_sq)).exp()
        })
        .collect();
    let norm = kernel.iter().sum::<f32>();
    kernel.iter_mut().for_each(|k| *k /= norm);
    kernel
}

/// The kernel sizes and sigmas [`gaussian_blur`] runs with: a size of `0`
/// comes from its sigma (`2·round(4σ) + 1`), a sigma of `0` from its size
/// (`(size - 1) / 8`), a missing `sigma.1` is `sigma.0`.
fn gaussian_params(
    kernel_size: (usize, usize),
    sigma: (f32, f32),
) -> Result<((usize, usize), (f32, f32)), InternalErrors> {
    let (mut kx, mut ky) = kernel_size;
    let (mut sx, mut sy) = sigma;
    if sy <= 0.0 {
        sy = sx;
    }
    if kx == 0 && sx > 0.0 {
        kx = (2.0 * (4.0 * sx).round() + 1.0) as usize | 1;
    }
    if ky == 0 && sy > 0.0 {
        ky = (2.0 * (4.0 * sy).round() + 1.0) as usize | 1;
    }
    if !(kx > 0 && kx % 2 == 1 && ky > 0 && ky % 2 == 1) {
        return Err(InternalErrors::Generic(format!(
            "Gaussian blur: kernel size {kernel_size:?} with sigma {sigma:?} - \
             the kernel size must be odd, or 0 with a positive sigma"
        )));
    }
    sx = sx.max(0.0);
    sy = sy.max(0.0);
    if sx == 0.0 {
        sx = (kx as f32 - 1.0) / 8.0;
    }
    if sy == 0.0 {
        sy = (ky as f32 - 1.0) / 8.0;
    }
    Ok(((kx, ky), (sx, sy)))
}

/// Blurs `src` into `dst` with a Gaussian of `kernel_size` taps and
/// `sigma` (x, y) - see [`gaussian_params`] for the zeros. Zero outside the
/// image.
pub(crate) fn gaussian_blur<const C: usize>(
    src: &Image<f32, C>,
    dst: &mut Image<f32, C>,
    kernel_size: (usize, usize),
    sigma: (f32, f32),
) -> Result<(), InternalErrors> {
    let ((kx, ky), (sx, sy)) = gaussian_params(kernel_size, sigma)?;
    let kernel_x = gaussian_kernel_1d(kx, sx);
    let kernel_y = gaussian_kernel_1d(ky, sy);
    check_same_size(src, dst)?;
    let (width, height) = (src.width(), src.height());
    let mut pass = SeparablePass::<C>::new(src.as_slice(), width, height, &kernel_x, &kernel_y);
    let stride = width * C;
    if stride == 0 {
        return Ok(());
    }
    for (r, out) in dst.as_slice_mut().chunks_exact_mut(stride).enumerate() {
        pass.row_into(r, out);
    }
    Ok(())
}

/// The gradient magnitude `sqrt(gx² + gy²)` of the Sobel operator with
/// `kernel_size` 3 or 5, zero outside the image.
pub(crate) fn sobel_magnitude<const C: usize>(
    src: &Image<f32, C>,
    dst: &mut Image<f32, C>,
    kernel_size: usize,
) -> Result<(), InternalErrors> {
    let (derivative, smoothing): (&[f32], &[f32]) = match kernel_size {
        3 => (&[-1.0, 0.0, 1.0], &[1.0, 2.0, 1.0]),
        5 => (&[-1.0, -2.0, 0.0, 2.0, 1.0], &[1.0, 4.0, 6.0, 4.0, 1.0]),
        _ => {
            return Err(InternalErrors::Generic(format!(
                "Sobel: kernel size {kernel_size} - only 3 and 5 are supported"
            )));
        }
    };
    check_same_size(src, dst)?;
    let (width, height) = (src.width(), src.height());
    let stride = width * C;
    if stride == 0 {
        return Ok(());
    }
    let data = src.as_slice();
    let mut along_x = SeparablePass::<C>::new(data, width, height, derivative, smoothing);
    let mut along_y = SeparablePass::<C>::new(data, width, height, smoothing, derivative);
    let mut gx = vec![0.0f32; stride];
    let mut gy = vec![0.0f32; stride];
    for (r, out) in dst.as_slice_mut().chunks_exact_mut(stride).enumerate() {
        along_x.row_into(r, &mut gx);
        along_y.row_into(r, &mut gy);
        for ((o, &x), &y) in out.iter_mut().zip(&gx).zip(&gy) {
            *o = (x * x + y * y).sqrt();
        }
    }
    Ok(())
}

/// The 3×3 normalized Sobel derivatives of `src` along x into `dx` and
/// along y into `dy` - only the ones asked for. Edge pixels are replicated.
pub(crate) fn spatial_gradient<const C: usize>(
    src: &Image<f32, C>,
    mut dx: Option<&mut Image<f32, C>>,
    mut dy: Option<&mut Image<f32, C>>,
) -> Result<(), InternalErrors> {
    if let Some(d) = dx.as_deref() {
        check_same_size(src, d)?;
    }
    if let Some(d) = dy.as_deref() {
        check_same_size(src, d)?;
    }
    const KX: [[f32; 3]; 3] = [
        [-0.125, 0.0, 0.125],
        [-0.25, 0.0, 0.25],
        [-0.125, 0.0, 0.125],
    ];
    const KY: [[f32; 3]; 3] = [
        [-0.125, -0.25, -0.125],
        [0.0, 0.0, 0.0],
        [0.125, 0.25, 0.125],
    ];
    let (width, height) = (src.width(), src.height());
    let stride = width * C;
    if stride == 0 || height == 0 {
        return Ok(());
    }
    let data = src.as_slice();
    // Each source row once with its edge pixels replicated, three of them
    // kept: the rows above, at and below the output row.
    let padded_len = stride + 2 * C;
    let mut padded = vec![0.0f32; 3 * padded_len];
    let mut slot_of = [usize::MAX; 3];
    let fill = |padded: &mut [f32], slot: usize, y: usize| {
        let p = &mut padded[slot * padded_len..(slot + 1) * padded_len];
        let row = &data[y * stride..(y + 1) * stride];
        p[C..C + stride].copy_from_slice(row);
        p[..C].copy_from_slice(&row[..C]);
        p[C + stride..].copy_from_slice(&row[stride - C..]);
    };
    for r in 0..height {
        let rows = [r.saturating_sub(1), r, (r + 1).min(height - 1)];
        // Source row y lives in slot y % 3, so the three rows never collide.
        for &y in &rows {
            if slot_of[y % 3] != y {
                fill(&mut padded, y % 3, y);
                slot_of[y % 3] = y;
            }
        }
        let range = r * stride..(r + 1) * stride;
        let mut out_x = dx
            .as_deref_mut()
            .map(|d| &mut d.as_slice_mut()[range.clone()]);
        let mut out_y = dy.as_deref_mut().map(|d| &mut d.as_slice_mut()[range]);
        if let Some(o) = out_x.as_deref_mut() {
            o.fill(0.0);
        }
        if let Some(o) = out_y.as_deref_mut() {
            o.fill(0.0);
        }
        for (ky, &y) in rows.iter().enumerate() {
            let p = &padded[(y % 3) * padded_len..(y % 3 + 1) * padded_len];
            for kx in 0..3 {
                let taps = &p[kx * C..kx * C + stride];
                if let Some(o) = out_x.as_deref_mut() {
                    axpy(o, taps, KX[ky][kx]);
                }
                if let Some(o) = out_y.as_deref_mut() {
                    axpy(o, taps, KY[ky][kx]);
                }
            }
        }
    }
    Ok(())
}

/// Resizes `src` into `dst`'s size, each output pixel the nearest source
/// pixel on the half-pixel grid. Rows in parallel.
pub fn resize_nearest<const C: usize>(
    src: &Image<f32, C>,
    dst: &mut Image<f32, C>,
) -> Result<(), InternalErrors> {
    if src.size() == dst.size() {
        dst.as_slice_mut().copy_from_slice(src.as_slice());
        return Ok(());
    }
    let (dst_w, dst_h) = (dst.width(), dst.height());
    if dst_w == 0 || dst_h == 0 {
        return Ok(());
    }
    let (src_w, src_h) = (src.width(), src.height());
    if src_w == 0 || src_h == 0 {
        return Err(InternalErrors::Generic(format!(
            "Resize: the source image is empty ({src_w}x{src_h})"
        )));
    }
    // The coordinate as `a * i + b` exactly, then rounded and clamped.
    let nearest = |src_len: usize, dst_len: usize| -> Vec<usize> {
        let a = src_len as f32 / dst_len as f32;
        let b = 0.5 * a - 0.5;
        let max = (src_len - 1) as f32;
        (0..dst_len)
            .map(|i| ((a * i as f32 + b).clamp(0.0, max).round() as usize).min(src_len - 1))
            .collect()
    };
    let xs = nearest(src_w, dst_w);
    let ys = nearest(src_h, dst_h);
    let data = src.as_slice();
    dst.as_slice_mut()
        .par_chunks_exact_mut(dst_w * C)
        .zip(ys.par_iter())
        .for_each(|(out, &y)| {
            let row = &data[y * src_w * C..(y + 1) * src_w * C];
            for (o, &x) in out.as_chunks_mut::<C>().0.iter_mut().zip(&xs) {
                o.copy_from_slice(&row[x * C..(x + 1) * C]);
            }
        });
    Ok(())
}

fn check_same_size<const C: usize>(
    src: &Image<f32, C>,
    dst: &Image<f32, C>,
) -> Result<(), InternalErrors> {
    if src.size() != dst.size() {
        return Err(InternalErrors::Generic(format!(
            "Filter: the output is {}x{}, the input {}x{}",
            dst.width(),
            dst.height(),
            src.width(),
            src.height()
        )));
    }
    Ok(())
}

/// `out[i] += taps[i] * k` - the one operation all passes are made of.
#[inline(always)]
fn axpy(out: &mut [f32], taps: &[f32], k: f32) {
    for (o, &v) in out.iter_mut().zip(taps) {
        *o += v * k;
    }
}

/// A separable correlation with zero outside the image, one output row at
/// a time (in order): the horizontal pass of the rows the vertical kernel
/// reaches is kept in a ring of `kernel_y.len()` rows (at most the image's
/// height) instead of a full intermediate image.
struct SeparablePass<'a, const C: usize> {
    src: &'a [f32],
    width: usize,
    height: usize,
    kernel_x: &'a [f32],
    kernel_y: &'a [f32],
    /// One source row with `kernel_x.len() / 2` zero pixels on each side.
    padded: Vec<f32>,
    /// Horizontal pass of source row `y` in slot `y % ring_rows`.
    ring: Vec<f32>,
    ring_rows: usize,
    /// The next source row whose horizontal pass isn't in the ring yet.
    next: usize,
}

impl<'a, const C: usize> SeparablePass<'a, C> {
    fn new(
        src: &'a [f32],
        width: usize,
        height: usize,
        kernel_x: &'a [f32],
        kernel_y: &'a [f32],
    ) -> Self {
        let stride = width * C;
        let half_x = kernel_x.len() / 2;
        let ring_rows = kernel_y.len().min(height).max(1);
        Self {
            src,
            width,
            height,
            kernel_x,
            kernel_y,
            padded: vec![0.0; stride + 2 * half_x * C],
            ring: vec![0.0; ring_rows * stride],
            ring_rows,
            next: 0,
        }
    }

    /// Writes output row `r` into `out`. `r` counts up from 0, one by one.
    fn row_into(&mut self, r: usize, out: &mut [f32]) {
        let stride = self.width * C;
        let half_y = self.kernel_y.len() / 2;
        let last = (r + half_y).min(self.height - 1);
        while self.next <= last {
            self.horizontal(self.next);
            self.next += 1;
        }
        out.fill(0.0);
        for (j, &k) in self.kernel_y.iter().enumerate() {
            let y = r as isize + j as isize - half_y as isize;
            if y < 0 || y >= self.height as isize {
                continue;
            }
            let slot = y as usize % self.ring_rows;
            axpy(out, &self.ring[slot * stride..(slot + 1) * stride], k);
        }
    }

    fn horizontal(&mut self, y: usize) {
        let stride = self.width * C;
        let half_x = self.kernel_x.len() / 2;
        let start = half_x * C;
        self.padded[start..start + stride].copy_from_slice(&self.src[y * stride..(y + 1) * stride]);
        let slot = y % self.ring_rows;
        let out = &mut self.ring[slot * stride..(slot + 1) * stride];
        out.fill(0.0);
        for (j, &k) in self.kernel_x.iter().enumerate() {
            axpy(out, &self.padded[j * C..j * C + stride], k);
        }
    }
}
