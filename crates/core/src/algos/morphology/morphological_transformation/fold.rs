//! # fold
//!
//! The minimum/maximum (and the label variants) over a structuring element's
//! window, for every pixel of an image.
//!
//! A [`Kernel`] is a union of centred rectangles. Over one rectangle the
//! window splits into a pass along the columns followed by one along the
//! rows; the rectangles' results are combined into the kernel's. Both passes
//! work on whole lines with a number of steps that barely depends on the
//! kernel's size:
//!
//! - along the columns the running minimum/maximum of van Herk and of Gil
//!   and Werman (rows in blocks of the window's height; a window is the end
//!   of one block and the start of the next): about three steps per pixel
//!   for any height. Kernels with several heights (the disk) and small ones
//!   add the rows above and below one by one instead.
//! - along the rows windows of doubled lengths (2, 4, 8, ...), the last two
//!   overlapping: `log2(width) + 1` steps.
//!
//! Every step runs over a whole line (the compiler turns it into SIMD), and
//! only a few lines are held (for a running fold a window of rows) - no
//! padded copy of the image and no intermediate image.
//!
//! One thread: an analysis runs one image per thread, so nothing is split
//! into tasks here.
//!
//! Pixels outside the image are ignored: a window at the border is folded
//! over its part inside the image. All folds here give the same value for a
//! set of pixels however often each one is seen, so repeating the edge pixel
//! does exactly that (the edge pixel is in every window that reaches over
//! the edge).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::kernel::{Diagonal, Kernel, Rect};
use crate::image::Image;
use evanalyzer_cfg::core_types::InternalErrors;

/// How the values inside a structuring element's window are combined into
/// one output value.
///
/// `combine` must be associative, commutative and idempotent
/// (`combine(a, a) == a`): the passes fold a window in pieces that may
/// overlap, in any order.
pub(super) trait Fold<T>: Copy {
    /// Folds two (partial) window values into one.
    fn combine(self, a: T, b: T) -> T;

    /// Whether [`finish`](Self::finish) reads the window's centre pixel - a
    /// constant, so the folds that don't need it skip that pass.
    const USES_CENTER: bool = false;

    /// Turns the folded window value into the output pixel.
    fn finish(self, _center: T, acc: T) -> T {
        acc
    }
}

/// Grayscale dilation: the window's maximum.
#[derive(Clone, Copy)]
pub(super) struct Max;
impl<T: PartialOrd + Copy> Fold<T> for Max {
    #[inline(always)]
    fn combine(self, a: T, b: T) -> T {
        if a > b { a } else { b }
    }
}

/// Grayscale erosion: the window's minimum.
#[derive(Clone, Copy)]
pub(super) struct Min;
impl<T: PartialOrd + Copy> Fold<T> for Min {
    #[inline(always)]
    fn combine(self, a: T, b: T) -> T {
        if a < b { a } else { b }
    }
}

/// Label erosion: a pixel keeps its class only if every pixel of the window
/// has that same class, otherwise it becomes background (`T::default()`).
///
/// That is each class's mask eroded on its own: where two classes touch,
/// both shrink away from each other by the same amount, independent of the
/// class numbers (a window minimum lets the lower id eat into the higher).
/// With only one class it equals the minimum exactly. Background absorbs:
/// `combine(0, x) == 0`.
#[derive(Clone, Copy)]
pub(super) struct Agree;
impl<T: PartialEq + Default + Copy> Fold<T> for Agree {
    #[inline(always)]
    fn combine(self, a: T, b: T) -> T {
        if a == b { a } else { T::default() }
    }
}

/// Label dilation: classes grow into background only - a labelled pixel
/// keeps its class, a background pixel takes the highest class in its
/// window.
///
/// That is each class's mask dilated on its own, merged so that a pixel
/// that already has a class keeps it (a window maximum lets the higher id
/// overwrite the lower). Where several classes reach the same background
/// pixel the highest id wins - arbitrary but deterministic. With only one
/// class it equals the maximum exactly.
#[derive(Clone, Copy)]
pub(super) struct GrowIntoBackground;
impl<T: PartialOrd + Default + Copy> Fold<T> for GrowIntoBackground {
    #[inline(always)]
    fn combine(self, a: T, b: T) -> T {
        if a > b { a } else { b }
    }

    const USES_CENTER: bool = true;

    #[inline(always)]
    fn finish(self, center: T, acc: T) -> T {
        if center != T::default() { center } else { acc }
    }
}

/// From this half height on (kernel size 7) a single column window runs as
/// a running fold over blocks of rows; below (and for kernels with several
/// heights) the rows above and below are added one by one. Measured: equally
/// fast at size 5, which then needs no block of rows.
const RUNNING_FROM_HALF_HEIGHT: usize = 3;

/// The column window a running fold works on (and a cross's row before
/// it), if `kernel` has exactly one and it is high enough.
fn running_window(kernel: &Kernel) -> Option<(Option<Rect>, Rect)> {
    match kernel.rects() {
        [tall] => Some((None, *tall)),
        [flat, tall] if flat.half_height == 0 => Some((Some(*flat), *tall)),
        _ => None,
    }
    .filter(|(_, tall)| tall.half_height >= RUNNING_FROM_HALF_HEIGHT)
}

/// Writes `fold` over every pixel's `kernel` window of `src` into `dst`
/// (per channel). Pixels outside the image are ignored.
pub(super) fn fold_image<T, F, const C: usize>(
    src: &Image<T, C>,
    dst: &mut Image<T, C>,
    kernel: &Kernel,
    fold: F,
) -> Result<(), InternalErrors>
where
    T: Copy + Default,
    F: Fold<T>,
{
    check_sizes(src, dst)?;
    let rows = Rows {
        data: src.as_slice(),
        stride: src.width() * C,
        height: src.height(),
    };
    if rows.stride == 0 || rows.height == 0 {
        return Ok(());
    }
    if kernel.is_single_pixel() {
        // The window is the pixel itself.
        dst.as_slice_mut().copy_from_slice(rows.data);
        return Ok(());
    }

    let out = dst.as_slice_mut();
    if let Some(diagonal) = kernel.diagonal() {
        rows_diagonal::<T, F, C>(rows, out, diagonal, kernel.half_height(), fold);
        return Ok(());
    }
    // The row pass reaches the kernel's half width to both sides.
    let mut lines = Lines::new(rows.stride, kernel.half_width() * C);
    match running_window(kernel) {
        Some((flat, tall)) => rows_running::<T, F, C>(rows, out, flat, tall, &mut lines, fold),
        None => rows_one_by_one::<T, F, C>(rows, out, kernel.rects(), &mut lines, fold),
    }
    Ok(())
}

pub(super) fn check_sizes<T, U, const C: usize, const D: usize>(
    src: &Image<T, C>,
    dst: &Image<U, D>,
) -> Result<(), InternalErrors> {
    if src.size() != dst.size() {
        return Err(InternalErrors::ImageSize {
            width: dst.width(),
            height: dst.height(),
            channels: D,
            expected: src.width() * src.height() * D,
            found: dst.as_slice().len(),
        });
    }
    Ok(())
}

/// The source image's rows; a row above or below the image is the nearest
/// one inside (see the module documentation).
#[derive(Clone, Copy)]
struct Rows<'a, T> {
    data: &'a [T],
    stride: usize,
    height: usize,
}

impl<'a, T> Rows<'a, T> {
    #[inline]
    fn at(&self, y: isize) -> &'a [T] {
        let y = y.clamp(0, self.height as isize - 1) as usize;
        &self.data[y * self.stride..(y + 1) * self.stride]
    }
}

/// The line buffers of the row pass.
struct Lines<T> {
    /// The line the row pass reads - the result of the column pass - with
    /// room for the kernel's half width of edge pixels on both sides.
    padded: Vec<T>,
    /// Window values of the row pass, written in turns.
    even: Vec<T>,
    odd: Vec<T>,
    margin: usize,
    stride: usize,
}

impl<T: Copy + Default> Lines<T> {
    fn new(stride: usize, margin: usize) -> Self {
        let len = stride + 2 * margin;
        Self {
            padded: vec![T::default(); len],
            even: vec![T::default(); len],
            odd: vec![T::default(); len],
            margin,
            stride,
        }
    }

    /// The line the column pass writes.
    #[inline]
    fn column(&mut self) -> &mut [T] {
        &mut self.padded[self.margin..self.margin + self.stride]
    }

    /// Folds [`column`](Self::column) along the row, each pixel over
    /// `half_width` pixels to both sides, into `out` - replacing it
    /// (`first`) or combined with what it holds.
    fn along_row<F: Fold<T>, const C: usize>(
        &mut self,
        half_width: usize,
        out: &mut [T],
        first: bool,
        fold: F,
    ) {
        let Self {
            padded,
            even,
            odd,
            margin,
            stride,
        } = self;
        let (margin, stride) = (*margin, *stride);
        if half_width == 0 {
            let line = &padded[margin..margin + stride];
            if first {
                out.copy_from_slice(line);
            } else {
                for (o, &v) in out.iter_mut().zip(line) {
                    *o = fold.combine(*o, v);
                }
            }
            return;
        }

        // The edge pixels repeated on both sides.
        let reach = half_width * C;
        for i in 0..reach {
            padded[margin - reach + i] = padded[margin + i % C];
            padded[margin + stride + i] = padded[margin + stride - C + i % C];
        }
        let line = &padded[margin - reach..margin + stride + reach];

        if half_width == 1 {
            // Three neighbours in one pass.
            let (left, mid, right) = (&line[..stride], &line[C..C + stride], &line[2 * C..]);
            let window = left.iter().zip(mid).zip(right);
            if first {
                for (o, ((&a, &b), &c)) in out.iter_mut().zip(window) {
                    *o = fold.combine(fold.combine(a, b), c);
                }
            } else {
                for (o, ((&a, &b), &c)) in out.iter_mut().zip(window) {
                    *o = fold.combine(*o, fold.combine(fold.combine(a, b), c));
                }
            }
            return;
        }

        // Windows of 2, 4, 8, ... pixels starting at each position, each
        // from two of half the length; the full window is two of the
        // longest that fit, overlapping.
        let window = 2 * half_width + 1;
        let mut len = line.len() - C;
        pairs(&mut even[..len], &line[..len], &line[C..], fold);
        let mut covered = 2;
        let (mut current, mut next) = (even, odd);
        while 2 * covered <= window {
            let shift = covered * C;
            len -= shift;
            pairs(&mut next[..len], &current[..len], &current[shift..], fold);
            covered *= 2;
            std::mem::swap(&mut current, &mut next);
        }
        let shift = (window - covered) * C;
        let (a, b) = (&current[..stride], &current[shift..shift + stride]);
        if first {
            pairs(out, a, b, fold);
        } else {
            for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
                *o = fold.combine(*o, fold.combine(a, b));
            }
        }
    }
}

/// `out[i] = combine(a[i], b[i])`.
#[inline(always)]
fn pairs<T: Copy, F: Fold<T>>(out: &mut [T], a: &[T], b: &[T], fold: F) {
    for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
        *o = fold.combine(a, b);
    }
}

#[inline(always)]
fn finish_row<T: Copy, F: Fold<T>>(out: &mut [T], center: &[T], fold: F) {
    if F::USES_CENTER {
        for (o, &c) in out.iter_mut().zip(center) {
            *o = fold.finish(c, *o);
        }
    }
}

/// Any kernel, row by row: the column window grows from one rectangle's
/// height to the next's by the rows above and below, and each rectangle's
/// row pass is combined into the output row.
fn rows_one_by_one<T, F, const C: usize>(
    rows: Rows<T>,
    out: &mut [T],
    rects: &[Rect],
    lines: &mut Lines<T>,
    fold: F,
) where
    T: Copy + Default,
    F: Fold<T>,
{
    for (i, out) in out.chunks_exact_mut(rows.stride).enumerate() {
        let y = i as isize;
        lines.column().copy_from_slice(rows.at(y));
        let mut reach = 0;
        for (n, rect) in rects.iter().enumerate() {
            while reach < rect.half_height {
                reach += 1;
                let (above, below) = (rows.at(y - reach as isize), rows.at(y + reach as isize));
                for ((v, &a), &b) in lines.column().iter_mut().zip(above).zip(below) {
                    *v = fold.combine(fold.combine(*v, a), b);
                }
            }
            lines.along_row::<F, C>(rect.half_width, out, n == 0, fold);
        }
        finish_row(out, rows.at(y), fold);
    }
}

/// A kernel with one column window (`tall`; `flat` is a cross's row), the
/// column pass as a running fold: the rows in blocks of the window's
/// height, `suffix[j]` the fold from a block's row `j` to its end and
/// `prefix` the fold of the next block's first rows - the window that
/// starts at row `j` is `combine(suffix[j], prefix of j rows)`.
fn rows_running<T, F, const C: usize>(
    rows: Rows<T>,
    out: &mut [T],
    flat: Option<Rect>,
    tall: Rect,
    lines: &mut Lines<T>,
    fold: F,
) where
    T: Copy + Default,
    F: Fold<T>,
{
    let stride = rows.stride;
    let window = 2 * tall.half_height + 1;
    let mut suffix = vec![T::default(); window * stride];
    let mut prefix = vec![T::default(); stride];

    for (block, out) in out.chunks_mut(window * stride).enumerate() {
        // The first row of the block of source rows: the top of the window
        // of this block's first output row.
        let block_row = block * window;
        let top = block_row as isize - tall.half_height as isize;

        suffix[(window - 1) * stride..].copy_from_slice(rows.at(top + window as isize - 1));
        for j in (0..window - 1).rev() {
            let (head, below) = suffix.split_at_mut((j + 1) * stride);
            pairs(
                &mut head[j * stride..],
                rows.at(top + j as isize),
                &below[..stride],
                fold,
            );
        }

        for (j, out) in out.chunks_exact_mut(stride).enumerate() {
            let y = (block_row + j) as isize;
            if let Some(flat) = flat {
                lines.column().copy_from_slice(rows.at(y));
                lines.along_row::<F, C>(flat.half_width, out, true, fold);
            }
            let from_block = &suffix[j * stride..(j + 1) * stride];
            let column = lines.column();
            match j {
                0 => column.copy_from_slice(from_block),
                1 => {
                    prefix.copy_from_slice(rows.at(top + window as isize));
                    pairs(column, from_block, &prefix, fold);
                }
                _ => {
                    let row = rows.at(top + (window + j) as isize - 1);
                    let next_block = prefix.iter_mut().zip(row);
                    for ((v, &s), (p, &r)) in column.iter_mut().zip(from_block).zip(next_block) {
                        *p = fold.combine(*p, r);
                        *v = fold.combine(s, *p);
                    }
                }
            }
            lines.along_row::<F, C>(tall.half_width, out, flat.is_none(), fold);
            finish_row(out, rows.at(y), fold);
        }
    }
}

/// A diagonal line of `reach` pixels to both sides of the centre: each
/// output row is the centre row combined with the rows above and below,
/// each shifted along the line - one pass over a row per pixel of the line
/// (no running fold: a diagonal line is rare and short). The parts of a
/// shifted row outside the image are left out.
fn rows_diagonal<T, F, const C: usize>(
    rows: Rows<T>,
    out: &mut [T],
    diagonal: Diagonal,
    reach: usize,
    fold: F,
) where
    T: Copy + Default,
    F: Fold<T>,
{
    let stride = rows.stride;
    let height = rows.height as isize;
    for (y, out) in out.chunks_exact_mut(stride).enumerate() {
        let y = y as isize;
        let centre = rows.at(y);
        out.copy_from_slice(centre);
        for step in 1..=reach as isize {
            for dy in [-step, step] {
                let sy = y + dy;
                if sy < 0 || sy >= height {
                    continue;
                }
                let src = rows.at(sy);
                // The pixel (x + dx, y + dy) for every output pixel x.
                let shift = diagonal.dx(dy).unsigned_abs() * C;
                if shift >= stride {
                    continue;
                }
                let (out_part, src_part) = if diagonal.dx(dy) > 0 {
                    (&mut out[..stride - shift], &src[shift..])
                } else {
                    (&mut out[shift..], &src[..stride - shift])
                };
                for (o, &v) in out_part.iter_mut().zip(src_part) {
                    *o = fold.combine(*o, v);
                }
            }
        }
        finish_row(out, centre, fold);
    }
}
