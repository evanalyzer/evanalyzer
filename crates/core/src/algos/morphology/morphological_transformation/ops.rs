//! # ops
//!
//! The operations of Morphological Transformation on images and on label
//! maps, built from the window folds of [`fold`](super::fold).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::MorphOps;
use super::fold::{Agree, GrowIntoBackground, Max, Min, check_sizes, fold_image};
use super::kernel::Kernel;
use crate::image::Image;
use evanalyzer_cfg::core_types::InternalErrors;

// --- Images ---------------------------------------------------------------

/// Runs `op` on an intensity image, channel by channel.
///
/// Pixels outside the image are ignored, so nothing darkens or brightens
/// towards the border. With that the opening never exceeds the image and
/// the closing never falls below it: the gradient and both top-hats are
/// never negative.
pub fn transform_image<const C: usize>(
    op: MorphOps,
    src: &Image<f32, C>,
    dst: &mut Image<f32, C>,
    kernel: &Kernel,
) -> Result<(), InternalErrors> {
    match op {
        MorphOps::Dilate => fold_image(src, dst, kernel, Max),
        MorphOps::Erode => fold_image(src, dst, kernel, Min),
        MorphOps::Open => open(src, dst, kernel),
        MorphOps::Close => close(src, dst, kernel),
        MorphOps::Gradient => {
            let mut eroded = Image::filled(src.size(), 0.0);
            fold_image(src, &mut eroded, kernel, Min)?;
            fold_image(src, dst, kernel, Max)?;
            each_pair(dst.as_slice_mut(), eroded.as_slice(), |d, e| *d -= e);
            Ok(())
        }
        MorphOps::WhiteTopHat => {
            open(src, dst, kernel)?;
            each_pair(dst.as_slice_mut(), src.as_slice(), |d, s| *d = s - *d);
            Ok(())
        }
        MorphOps::BlackTopHat => {
            close(src, dst, kernel)?;
            each_pair(dst.as_slice_mut(), src.as_slice(), |d, s| *d -= s);
            Ok(())
        }
    }
}

/// Opening: the erosion, dilated.
fn open<T, const C: usize>(
    src: &Image<T, C>,
    dst: &mut Image<T, C>,
    kernel: &Kernel,
) -> Result<(), InternalErrors>
where
    T: Copy + Default + PartialOrd,
{
    check_sizes(src, dst)?;
    let mut eroded = Image::filled(src.size(), T::default());
    fold_image(src, &mut eroded, kernel, Min)?;
    fold_image(&eroded, dst, kernel, Max)
}

/// Closing: the dilation, eroded.
fn close<T, const C: usize>(
    src: &Image<T, C>,
    dst: &mut Image<T, C>,
    kernel: &Kernel,
) -> Result<(), InternalErrors>
where
    T: Copy + Default + PartialOrd,
{
    check_sizes(src, dst)?;
    let mut dilated = Image::filled(src.size(), T::default());
    fold_image(src, &mut dilated, kernel, Max)?;
    fold_image(&dilated, dst, kernel, Min)
}

// --- Label maps (class ids, 0 = background) -------------------------------

/// Runs `op` on a label map, every class as its own binary mask - the
/// result never depends on how the classes are numbered, and with one class
/// it is the operation on that mask. Pixels outside the image are ignored:
/// an object at the image border isn't eroded from the border.
///
/// - Dilate: every class grows into the background, a labelled pixel keeps
///   its class. Where several classes reach the same background pixel, the
///   highest class id wins.
/// - Erode: a pixel keeps its class only where its whole window has that
///   class; touching classes shrink away from each other equally.
/// - Open, Close: each class opened / closed on its own (see
///   [`close_labels`] for where closings overlap).
/// - Gradient: each class's outline - its dilation without its erosion. A
///   labelled pixel there keeps its class, a background pixel takes the
///   highest class reaching it.
/// - White top-hat: what the opening removes of each class.
/// - Black top-hat: the background pixels the closing fills, with the class
///   that fills them.
pub fn transform_labels(
    op: MorphOps,
    src: &Image<u32, 1>,
    dst: &mut Image<u32, 1>,
    kernel: &Kernel,
) -> Result<(), InternalErrors> {
    match op {
        MorphOps::Dilate => fold_image(src, dst, kernel, GrowIntoBackground),
        MorphOps::Erode => fold_image(src, dst, kernel, Agree),
        MorphOps::Open => open_labels(src, dst, kernel),
        MorphOps::Close => close_labels(src, dst, kernel),
        MorphOps::Gradient => {
            let mut eroded = Image::filled(src.size(), 0);
            fold_image(src, &mut eroded, kernel, Agree)?;
            fold_image(src, dst, kernel, GrowIntoBackground)?;
            // A pixel inside its class's erosion is reached by no other
            // class (its whole window is its own class).
            each_pair(dst.as_slice_mut(), eroded.as_slice(), |d, e| {
                if e != 0 {
                    *d = 0;
                }
            });
            Ok(())
        }
        MorphOps::WhiteTopHat => {
            open_labels(src, dst, kernel)?;
            // The opening of a pixel is its own class or background.
            each_pair(dst.as_slice_mut(), src.as_slice(), |d, s| {
                *d = if *d != 0 { 0 } else { s };
            });
            Ok(())
        }
        MorphOps::BlackTopHat => {
            close_labels(src, dst, kernel)?;
            each_pair(dst.as_slice_mut(), src.as_slice(), |d, s| {
                if s != 0 {
                    *d = 0;
                }
            });
            Ok(())
        }
    }
}

/// Label opening: each class opened on its own.
///
/// The label erosion followed by a plain maximum is exact: a pixel `q`
/// survives the erosion with class `d` only if `q`'s whole window is `d`,
/// so (the kernel being symmetric) every pixel whose window contains `q` is
/// itself `d` in the input. The maximum's window of any pixel therefore
/// holds only that pixel's own class or background - no class can spread
/// into another.
fn open_labels(
    src: &Image<u32, 1>,
    dst: &mut Image<u32, 1>,
    kernel: &Kernel,
) -> Result<(), InternalErrors> {
    check_sizes(src, dst)?;
    let mut eroded = Image::filled(src.size(), 0);
    fold_image(src, &mut eroded, kernel, Agree)?;
    fold_image(&eroded, dst, kernel, Max)
}

/// Label closing: each class closed on its own; a pixel keeps its class
/// where that class's closing still covers it, any other pixel takes the
/// highest class whose closing covers it.
///
/// Unlike openings, the classes' closings can overlap (a class may bridge
/// over a thin line of another), so with two or more classes each class is
/// closed as its own one-byte mask. With one class (the usual case after a
/// Threshold) the map is closed directly.
fn close_labels(
    src: &Image<u32, 1>,
    dst: &mut Image<u32, 1>,
    kernel: &Kernel,
) -> Result<(), InternalErrors> {
    check_sizes(src, dst)?;
    let labels = src.as_slice();
    if !has_several_classes(labels) {
        let mut dilated = Image::filled(src.size(), 0);
        fold_image(src, &mut dilated, kernel, Max)?;
        // One class: "all the same" is the minimum.
        return fold_image(&dilated, dst, kernel, Agree);
    }

    dst.as_slice_mut().fill(0);
    let mut mask = Image::<u8, 1>::filled(src.size(), 0);
    let mut dilated = Image::<u8, 1>::filled(src.size(), 0);
    let mut closed = Image::<u8, 1>::filled(src.size(), 0);
    // Ascending, so a later (higher) class wins a pixel - unless the pixel's
    // own class already covers it.
    for class in distinct_classes(labels) {
        each_pair(mask.as_slice_mut(), labels, |m, s| *m = (s == class) as u8);
        fold_image(&mask, &mut dilated, kernel, Max)?;
        fold_image(&dilated, &mut closed, kernel, Min)?;
        let covered = labels.iter().zip(closed.as_slice());
        for (d, (&s, &c)) in dst.as_slice_mut().iter_mut().zip(covered) {
            if c != 0 && (s == 0 || *d != s) {
                *d = class;
            }
        }
    }
    Ok(())
}

/// Whether a label map holds two or more classes (besides background).
fn has_several_classes(labels: &[u32]) -> bool {
    let Some(&first) = labels.iter().find(|&&v| v != 0) else {
        return false;
    };
    // In pieces: a second class ends the search early, and each piece is a
    // plain compare per value (SIMD).
    labels.chunks(1 << 15).any(|chunk| {
        !chunk
            .iter()
            .fold(true, |one, &v| one & ((v == 0) | (v == first)))
    })
}

/// The distinct non-background values of a label map, ascending.
fn distinct_classes(labels: &[u32]) -> Vec<u32> {
    let mut classes: Vec<u32> = Vec::new();
    let mut last = 0u32;
    for &v in labels {
        if v != last {
            last = v;
            if v != 0 && !classes.contains(&v) {
                classes.push(v);
            }
        }
    }
    classes.sort_unstable();
    classes
}

/// `f(&mut a[i], b[i])` for every `i`.
#[inline(always)]
fn each_pair<T, U: Copy>(a: &mut [T], b: &[U], f: impl Fn(&mut T, U)) {
    for (a, &b) in a.iter_mut().zip(b) {
        f(a, b);
    }
}

// --- Test ------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::super::KernelShapes;
    use super::super::fold::Fold;
    use super::*;
    use crate::image::ImageSize;

    /// One rectangle (Square), two (Cross), one per row width (Disk).
    const SHAPES: [KernelShapes; 3] = [
        KernelShapes::Square,
        KernelShapes::Cross,
        KernelShapes::Disk,
    ];
    /// The other ways a kernel is built: rows of other widths (Diamond,
    /// Octagon, Star) and the diagonal lines.
    const MORE_SHAPES: [KernelShapes; 5] = [
        KernelShapes::Diamond,
        KernelShapes::Octagon,
        KernelShapes::Star,
        KernelShapes::LineDiagonal45,
        KernelShapes::LineDiagonal135,
    ];
    const OPS: [MorphOps; 7] = [
        MorphOps::Dilate,
        MorphOps::Erode,
        MorphOps::Open,
        MorphOps::Close,
        MorphOps::Gradient,
        MorphOps::WhiteTopHat,
        MorphOps::BlackTopHat,
    ];
    /// Wider and higher than the largest kernel below, and smaller than the
    /// smallest.
    const SIZES: [(usize, usize); 6] = [(1, 1), (1, 9), (9, 1), (5, 4), (37, 29), (45, 83)];
    const KERNEL_SIZES: [usize; 9] = [1, 3, 5, 7, 9, 11, 15, 21, 33];

    fn size(width: usize, height: usize) -> ImageSize {
        ImageSize { width, height }
    }

    /// Reproducible pseudo-random numbers.
    fn noise(seed: u64) -> impl FnMut() -> u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state >> 16
        }
    }

    fn gray<const C: usize>(width: usize, height: usize, seed: u64) -> Image<f32, C> {
        let mut next = noise(seed);
        // Negative values too: a border treated as 0 would show.
        let data = (0..width * height * C)
            .map(|_| (next() % 1000) as f32 / 10.0 - 30.0)
            .collect();
        Image::new(size(width, height), data).unwrap()
    }

    /// Blobs of `classes` classes on background, touching each other.
    fn labels(width: usize, height: usize, classes: u32, seed: u64) -> Image<u32, 1> {
        let mut next = noise(seed);
        let mut data = vec![0u32; width * height];
        for _ in 0..(width * height).div_ceil(12) {
            let class = 1 + (next() % classes as u64) as u32 * 3;
            let (cx, cy) = (next() as usize % width, next() as usize % height);
            let (w, h) = (1 + next() as usize % 6, 1 + next() as usize % 6);
            for y in cy..(cy + h).min(height) {
                for x in cx..(cx + w).min(width) {
                    data[y * width + x] = class;
                }
            }
        }
        Image::new(size(width, height), data).unwrap()
    }

    /// The definition: every pixel's fold over the kernel's pixels inside
    /// the image, one by one.
    fn reference<T, F, const C: usize>(src: &Image<T, C>, kernel: &Kernel, fold: F) -> Image<T, C>
    where
        T: Copy + Default,
        F: Fold<T>,
    {
        let (width, height) = (src.width() as isize, src.height() as isize);
        let (rx, ry) = (kernel.half_width() as isize, kernel.half_height() as isize);
        Image::from_fn(src.size(), |x, y| {
            let center = *src.pixel(x, y);
            let mut acc = center;
            for dy in -ry..=ry {
                for dx in -rx..=rx {
                    let (px, py) = (x as isize + dx, y as isize + dy);
                    if kernel.contains(dx, dy) && px >= 0 && py >= 0 && px < width && py < height {
                        let p = src.pixel(px as usize, py as usize);
                        for c in 0..C {
                            acc[c] = fold.combine(acc[c], p[c]);
                        }
                    }
                }
            }
            std::array::from_fn(|c| fold.finish(center[c], acc[c]))
        })
    }

    fn folded<T, F, const C: usize>(src: &Image<T, C>, kernel: &Kernel, fold: F) -> Image<T, C>
    where
        T: Copy + Default,
        F: Fold<T>,
    {
        let mut dst = Image::filled(src.size(), T::default());
        fold_image(src, &mut dst, kernel, fold).unwrap();
        dst
    }

    fn image_op<const C: usize>(op: MorphOps, src: &Image<f32, C>, kernel: &Kernel) -> Vec<f32> {
        let mut dst = Image::filled(src.size(), f32::NAN);
        transform_image(op, src, &mut dst, kernel).unwrap();
        dst.into_vec()
    }

    fn labels_op(op: MorphOps, src: &Image<u32, 1>, kernel: &Kernel) -> Vec<u32> {
        let mut dst = Image::filled(src.size(), u32::MAX);
        transform_labels(op, src, &mut dst, kernel).unwrap();
        dst.into_vec()
    }

    #[test]
    fn every_fold_equals_its_definition_for_all_kernels_and_image_sizes() {
        for (n, &(width, height)) in SIZES.iter().enumerate() {
            let gray1 = gray::<1>(width, height, n as u64);
            let gray3 = gray::<3>(width, height, 10 + n as u64);
            let map = labels(width, height, 3, 20 + n as u64);
            let bytes = map.map(|&v| (v % 5) as u8);
            for shape in SHAPES {
                for kernel_size in KERNEL_SIZES {
                    let kernel = Kernel::new(shape, kernel_size / 2, kernel_size / 2);
                    let case = format!("{width}x{height} {shape:?} {kernel_size}");
                    for (got, expected) in [
                        (
                            folded(&gray1, &kernel, Max),
                            reference(&gray1, &kernel, Max),
                        ),
                        (
                            folded(&gray1, &kernel, Min),
                            reference(&gray1, &kernel, Min),
                        ),
                    ] {
                        assert_eq!(got.as_slice(), expected.as_slice(), "gray {case}");
                    }
                    for (got, expected) in [
                        (
                            folded(&gray3, &kernel, Max),
                            reference(&gray3, &kernel, Max),
                        ),
                        (
                            folded(&gray3, &kernel, Min),
                            reference(&gray3, &kernel, Min),
                        ),
                    ] {
                        assert_eq!(got.as_slice(), expected.as_slice(), "colour {case}");
                    }
                    for (got, expected) in [
                        (
                            folded(&bytes, &kernel, Max),
                            reference(&bytes, &kernel, Max),
                        ),
                        (
                            folded(&bytes, &kernel, Min),
                            reference(&bytes, &kernel, Min),
                        ),
                    ] {
                        assert_eq!(got.as_slice(), expected.as_slice(), "bytes {case}");
                    }
                    for (got, expected) in [
                        (folded(&map, &kernel, Max), reference(&map, &kernel, Max)),
                        (folded(&map, &kernel, Min), reference(&map, &kernel, Min)),
                        (
                            folded(&map, &kernel, Agree),
                            reference(&map, &kernel, Agree),
                        ),
                        (
                            folded(&map, &kernel, GrowIntoBackground),
                            reference(&map, &kernel, GrowIntoBackground),
                        ),
                    ] {
                        assert_eq!(got.as_slice(), expected.as_slice(), "labels {case}");
                    }
                }
            }
        }
    }

    /// Kernels of a different width and height: lines (the row pass alone,
    /// the running column pass alone), flat and tall boxes, crosses and
    /// ellipses - folded like their definition.
    const RECT_KERNELS: [(usize, usize); 10] = [
        (1, 3),
        (3, 1),
        (1, 61),
        (61, 1),
        (3, 61),
        (61, 3),
        (5, 9),
        (9, 5),
        (7, 15),
        (21, 3),
    ];

    #[test]
    fn every_fold_equals_its_definition_for_kernels_of_a_different_width_and_height() {
        for (n, &(width, height)) in SIZES.iter().enumerate() {
            let gray1 = gray::<1>(width, height, 50 + n as u64);
            let gray3 = gray::<3>(width, height, 60 + n as u64);
            let map = labels(width, height, 3, 70 + n as u64);
            for shape in SHAPES {
                for (kw, kh) in RECT_KERNELS {
                    let kernel = Kernel::new(shape, kw / 2, kh / 2);
                    let case = format!("{width}x{height} {shape:?} {kw}x{kh}");
                    assert_eq!(
                        folded(&gray1, &kernel, Max).as_slice(),
                        reference(&gray1, &kernel, Max).as_slice(),
                        "gray max {case}"
                    );
                    assert_eq!(
                        folded(&gray1, &kernel, Min).as_slice(),
                        reference(&gray1, &kernel, Min).as_slice(),
                        "gray min {case}"
                    );
                    assert_eq!(
                        folded(&gray3, &kernel, Max).as_slice(),
                        reference(&gray3, &kernel, Max).as_slice(),
                        "colour max {case}"
                    );
                    for fold_result in [
                        (
                            folded(&map, &kernel, Agree),
                            reference(&map, &kernel, Agree),
                        ),
                        (
                            folded(&map, &kernel, GrowIntoBackground),
                            reference(&map, &kernel, GrowIntoBackground),
                        ),
                    ] {
                        assert_eq!(
                            fold_result.0.as_slice(),
                            fold_result.1.as_slice(),
                            "labels {case}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn label_operations_with_kernels_of_a_different_width_and_height_follow_each_class() {
        let src = labels(45, 37, 3, 81);
        for shape in SHAPES {
            for (kw, kh) in RECT_KERNELS {
                let kernel = Kernel::new(shape, kw / 2, kh / 2);
                for op in OPS {
                    assert_eq!(
                        labels_op(op, &src, &kernel),
                        per_class_reference(op, &src, &kernel),
                        "{op:?} {shape:?} {kw}x{kh}"
                    );
                }
            }
        }
    }

    #[test]
    fn diamond_octagon_star_and_diagonal_lines_equal_their_definition() {
        for (n, &(width, height)) in SIZES.iter().enumerate() {
            let gray3 = gray::<3>(width, height, 90 + n as u64);
            let map = labels(width, height, 3, 95 + n as u64);
            for shape in MORE_SHAPES {
                for radius in [0, 1, 2, 4, 9] {
                    let kernel = Kernel::new(shape, radius, radius);
                    let case = format!("{width}x{height} {shape:?} {radius}");
                    for fold_result in [
                        (
                            folded(&gray3, &kernel, Max),
                            reference(&gray3, &kernel, Max),
                        ),
                        (
                            folded(&gray3, &kernel, Min),
                            reference(&gray3, &kernel, Min),
                        ),
                    ] {
                        assert_eq!(
                            fold_result.0.as_slice(),
                            fold_result.1.as_slice(),
                            "colour {case}"
                        );
                    }
                    for fold_result in [
                        (
                            folded(&map, &kernel, Agree),
                            reference(&map, &kernel, Agree),
                        ),
                        (
                            folded(&map, &kernel, GrowIntoBackground),
                            reference(&map, &kernel, GrowIntoBackground),
                        ),
                    ] {
                        assert_eq!(
                            fold_result.0.as_slice(),
                            fold_result.1.as_slice(),
                            "labels {case}"
                        );
                    }
                }
                for op in OPS {
                    let kernel = Kernel::new(shape, 3, 3);
                    assert_eq!(
                        labels_op(op, &map, &kernel),
                        per_class_reference(op, &map, &kernel),
                        "{op:?} {width}x{height} {shape:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_largest_kernel_equals_its_definition() {
        let src = gray::<1>(130, 117, 5);
        for shape in SHAPES {
            let kernel = Kernel::new(shape, 50, 50);
            for (got, expected) in [
                (folded(&src, &kernel, Max), reference(&src, &kernel, Max)),
                (folded(&src, &kernel, Min), reference(&src, &kernel, Min)),
            ] {
                assert_eq!(got.as_slice(), expected.as_slice(), "{shape:?}");
            }
        }
    }

    #[test]
    fn image_operations_are_built_from_minimum_and_maximum() {
        for (n, &(width, height)) in SIZES.iter().enumerate() {
            let src = gray::<3>(width, height, 30 + n as u64);
            for shape in SHAPES {
                for kernel_size in [1, 3, 5, 9] {
                    let kernel = Kernel::new(shape, kernel_size / 2, kernel_size / 2);
                    let max = reference(&src, &kernel, Max);
                    let min = reference(&src, &kernel, Min);
                    let opened = reference(&min, &kernel, Max);
                    let closed = reference(&max, &kernel, Min);
                    let minus = |a: &Image<f32, 3>, b: &Image<f32, 3>| -> Vec<f32> {
                        a.as_slice()
                            .iter()
                            .zip(b.as_slice())
                            .map(|(a, b)| a - b)
                            .collect()
                    };
                    for (op, expected) in [
                        (MorphOps::Dilate, max.as_slice().to_vec()),
                        (MorphOps::Erode, min.as_slice().to_vec()),
                        (MorphOps::Open, opened.as_slice().to_vec()),
                        (MorphOps::Close, closed.as_slice().to_vec()),
                        (MorphOps::Gradient, minus(&max, &min)),
                        (MorphOps::WhiteTopHat, minus(&src, &opened)),
                        (MorphOps::BlackTopHat, minus(&closed, &src)),
                    ] {
                        let got = image_op(op, &src, &kernel);
                        assert_eq!(
                            got, expected,
                            "{op:?} {width}x{height} {shape:?} {kernel_size}"
                        );
                        if matches!(
                            op,
                            MorphOps::Gradient | MorphOps::WhiteTopHat | MorphOps::BlackTopHat
                        ) {
                            assert!(got.iter().all(|&v| v >= 0.0), "{op:?} negative");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pixels_outside_the_image_are_ignored() {
        // A flat image stays flat under every operation - nothing comes in
        // from the border (a border of 0 would darken Erode and Close).
        let src = Image::<f32, 1>::filled(size(12, 9), 5.0);
        for shape in SHAPES {
            let kernel = Kernel::new(shape, 2, 2);
            for op in [
                MorphOps::Dilate,
                MorphOps::Erode,
                MorphOps::Open,
                MorphOps::Close,
            ] {
                assert!(
                    image_op(op, &src, &kernel).iter().all(|&v| v == 5.0),
                    "{op:?} {shape:?}"
                );
            }
            for op in [
                MorphOps::Gradient,
                MorphOps::WhiteTopHat,
                MorphOps::BlackTopHat,
            ] {
                assert!(
                    image_op(op, &src, &kernel).iter().all(|&v| v == 0.0),
                    "{op:?} {shape:?}"
                );
            }
        }
        // An object filling the map's left half up to the border: eroded
        // from its one inner side only, and kept whole by Close.
        let map = Image::<u32, 1>::from_fn(size(10, 6), |x, _| [if x < 5 { 4 } else { 0 }]);
        let kernel = Kernel::new(KernelShapes::Square, 1, 1);
        let eroded = labels_op(MorphOps::Erode, &map, &kernel);
        for y in 0..6 {
            assert_eq!(eroded[y * 10..(y + 1) * 10], [4, 4, 4, 4, 0, 0, 0, 0, 0, 0]);
        }
        assert_eq!(labels_op(MorphOps::Close, &map, &kernel), map.as_slice());
        assert_eq!(labels_op(MorphOps::Open, &map, &kernel), map.as_slice());
    }

    /// Every class transformed as its own binary mask (by the definition),
    /// merged as [`transform_labels`] documents.
    fn per_class_reference(op: MorphOps, src: &Image<u32, 1>, kernel: &Kernel) -> Vec<u32> {
        let labels = src.as_slice();
        let mut out = vec![0u32; labels.len()];
        for class in distinct_classes(labels) {
            let mask = src.map(|&v| (v == class) as u8);
            let dilated = reference(&mask, kernel, Max);
            let eroded = reference(&mask, kernel, Min);
            let opened = reference(&eroded, kernel, Max);
            let closed = reference(&dilated, kernel, Min);
            let mask = mask.as_slice();
            let of_class: Vec<bool> = (0..labels.len())
                .map(|i| match op {
                    MorphOps::Dilate => dilated.as_slice()[i] != 0,
                    MorphOps::Erode => eroded.as_slice()[i] != 0,
                    MorphOps::Open => opened.as_slice()[i] != 0,
                    MorphOps::Close => closed.as_slice()[i] != 0,
                    MorphOps::Gradient => dilated.as_slice()[i] != 0 && eroded.as_slice()[i] == 0,
                    MorphOps::WhiteTopHat => mask[i] != 0 && opened.as_slice()[i] == 0,
                    // Only background is filled.
                    MorphOps::BlackTopHat => closed.as_slice()[i] != 0 && labels[i] == 0,
                })
                .collect();
            // Ascending classes: the highest wins, a pixel's own class
            // before all others.
            for (i, covered) in of_class.into_iter().enumerate() {
                if covered && (labels[i] == 0 || out[i] != labels[i]) {
                    out[i] = class;
                }
            }
        }
        out
    }

    #[test]
    fn label_operations_equal_every_class_transformed_as_its_own_mask() {
        for (n, &(width, height)) in SIZES.iter().enumerate() {
            for classes in [1, 2, 4] {
                let src = labels(width, height, classes, 40 + n as u64);
                for shape in SHAPES {
                    for kernel_size in [1, 3, 5, 9] {
                        let kernel = Kernel::new(shape, kernel_size / 2, kernel_size / 2);
                        for op in OPS {
                            assert_eq!(
                                labels_op(op, &src, &kernel),
                                per_class_reference(op, &src, &kernel),
                                "{op:?} {width}x{height} {classes} classes {shape:?} {kernel_size}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn label_operations_with_one_class_equal_the_image_operations() {
        let src = labels(41, 33, 1, 7);
        let as_image = src.map(|&v| v as f32);
        for shape in SHAPES {
            for kernel_size in [3, 7] {
                let kernel = Kernel::new(shape, kernel_size / 2, kernel_size / 2);
                for op in OPS {
                    let expected: Vec<u32> = image_op(op, &as_image, &kernel)
                        .iter()
                        .map(|&v| v as u32)
                        .collect();
                    assert_eq!(
                        labels_op(op, &src, &kernel),
                        expected,
                        "{op:?} {shape:?} {kernel_size}"
                    );
                }
            }
        }
    }

    #[test]
    fn label_operations_do_not_depend_on_the_class_numbers() {
        let src = labels(40, 30, 2, 3);
        // Classes 1 and 4 swapped.
        let swapped = src.map(|&v| match v {
            1 => 4,
            4 => 1,
            other => other,
        });
        let kernel = Kernel::new(KernelShapes::Disk, 2, 2);
        // Where both classes claim a pixel the higher id wins - that part
        // depends on the numbers by definition, so compare what each class
        // covers on its own: the operations without such ties.
        for op in [MorphOps::Erode, MorphOps::Open, MorphOps::WhiteTopHat] {
            let back: Vec<u32> = labels_op(op, &swapped, &kernel)
                .into_iter()
                .map(|v| match v {
                    1 => 4,
                    4 => 1,
                    other => other,
                })
                .collect();
            assert_eq!(labels_op(op, &src, &kernel), back, "{op:?}");
        }
    }

    #[test]
    fn label_dilation_gives_a_background_pixel_reached_by_two_classes_the_higher_one() {
        let src = Image::new(size(5, 1), vec![1u32, 0, 3, 0, 0]).unwrap();
        let kernel = Kernel::new(KernelShapes::Square, 1, 1);
        assert_eq!(labels_op(MorphOps::Dilate, &src, &kernel), [1, 3, 3, 3, 0]);
    }

    #[test]
    fn the_gradient_of_a_mask_is_its_outline_and_the_top_hats_its_small_parts_and_gaps() {
        // A 6x5 block and a single pixel beside it, two pixels from the
        // border.
        let mut solid = Image::<u32, 1>::filled(size(14, 9), 0);
        for y in 2..7 {
            for x in 2..8 {
                solid.pixel_mut(x, y)[0] = 2;
            }
        }
        solid.pixel_mut(11, 4)[0] = 2;
        // The same with a one-pixel hole in the block.
        let mut holed = solid.clone();
        holed.pixel_mut(4, 4)[0] = 0;
        let kernel = Kernel::new(KernelShapes::Square, 1, 1);
        let row = |v: &[u32], y: usize| v[y * 14..(y + 1) * 14].to_vec();

        // White top-hat: the single pixel (the block is opened to itself).
        let white = labels_op(MorphOps::WhiteTopHat, &solid, &kernel);
        assert_eq!(white.iter().filter(|&&v| v != 0).count(), 1);
        assert_eq!(white[4 * 14 + 11], 2);

        // Black top-hat: the hole.
        let black = labels_op(MorphOps::BlackTopHat, &holed, &kernel);
        assert_eq!(black.iter().filter(|&&v| v != 0).count(), 1);
        assert_eq!(black[4 * 14 + 4], 2);

        // Gradient: above the block its outer outline, in the block's last
        // row outer and inner outline, and nothing of its inside.
        let gradient = labels_op(MorphOps::Gradient, &solid, &kernel);
        let outline = [0, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0];
        assert_eq!(row(&gradient, 1), outline);
        assert_eq!(row(&gradient, 6), outline);
        assert_eq!(
            row(&gradient, 4),
            [0, 2, 2, 0, 0, 0, 0, 2, 2, 0, 2, 2, 2, 0]
        );
        assert_eq!(row(&gradient, 0), [0; 14]);
    }

    #[test]
    fn mismatched_sizes_are_an_error() {
        let src = Image::<f32, 1>::filled(size(4, 4), 0.0);
        let kernel = Kernel::new(KernelShapes::Square, 1, 1);
        for op in OPS {
            let mut dst = Image::<f32, 1>::filled(size(4, 5), 0.0);
            assert!(matches!(
                transform_image(op, &src, &mut dst, &kernel),
                Err(InternalErrors::ImageSize { .. })
            ));
            let labels = Image::<u32, 1>::filled(size(4, 4), 1);
            let mut dst = Image::<u32, 1>::filled(size(5, 4), 0);
            assert!(matches!(
                transform_labels(op, &labels, &mut dst, &kernel),
                Err(InternalErrors::ImageSize { .. })
            ));
        }
    }

    #[test]
    fn several_classes_are_found_anywhere() {
        assert!(!has_several_classes(&[]));
        assert!(!has_several_classes(&[0, 0, 0]));
        assert!(!has_several_classes(&[0, 5, 5, 0]));
        assert!(has_several_classes(&[0, 5, 6, 0]));
        let mut big = vec![0u32; 300_000];
        big[10] = 3;
        assert!(!has_several_classes(&big));
        big[299_999] = 4;
        assert!(has_several_classes(&big));
        assert_eq!(distinct_classes(&big), [3, 4]);
    }
}
