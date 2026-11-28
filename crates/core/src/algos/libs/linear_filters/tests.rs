//! # linear_filters tests
//!
//! Every filter against a plain per-pixel reference of the same convention
//! (bit for bit, NaN equal to NaN), on many sizes - 1×1, single rows and
//! columns, kernels larger than the image - with one and three channels.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::*;
use kornia_image::ImageSize;

const SIZES: [(usize, usize); 10] = [
    (1, 1),
    (1, 9),
    (9, 1),
    (2, 2),
    (3, 5),
    (5, 3),
    (17, 13),
    (64, 48),
    (131, 7),
    (7, 131),
];

fn noise(n: usize, seed: u64) -> Vec<f32> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            // Negative and positive, a few exact zeros, varied magnitudes.
            let v = (s % 20001) as f32 - 10000.0;
            if s % 17 == 0 { 0.0 } else { v * 0.013 }
        })
        .collect()
}

fn image<const C: usize>(w: usize, h: usize, seed: u64) -> Image<f32, C> {
    Image::new(
        ImageSize {
            width: w,
            height: h,
        },
        noise(w * h * C, seed),
    )
    .unwrap()
}

fn zeros<const C: usize>(w: usize, h: usize) -> Image<f32, C> {
    Image::from_size_val(
        ImageSize {
            width: w,
            height: h,
        },
        0.0,
    )
    .unwrap()
}

fn assert_bits_eq(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: length");
    for (i, (&x, &y)) in a.iter().zip(b).enumerate() {
        let same = x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan());
        assert!(same, "{what}: element {i}: {x:e} vs {y:e}");
    }
}

// --- Plain references --------------------------------------------------

/// Separable correlation, zero outside: taps outside the image are left
/// out, inside summed in kernel order from `0.0` - horizontal first.
fn reference_separable<const C: usize>(
    src: &Image<f32, C>,
    kernel_x: &[f32],
    kernel_y: &[f32],
) -> Vec<f32> {
    let (w, h) = (src.width() as isize, src.height() as isize);
    let s = src.as_slice();
    let at = |x: isize, y: isize, c: usize| (y as usize * w as usize + x as usize) * C + c;
    let mut temp = vec![0.0f32; s.len()];
    let (hx, hy) = (kernel_x.len() as isize / 2, kernel_y.len() as isize / 2);
    for y in 0..h {
        for x in 0..w {
            for c in 0..C {
                let mut acc = 0.0f32;
                for (j, &k) in kernel_x.iter().enumerate() {
                    let xx = x + j as isize - hx;
                    if (0..w).contains(&xx) {
                        acc += s[at(xx, y, c)] * k;
                    }
                }
                temp[at(x, y, c)] = acc;
            }
        }
    }
    let mut out = vec![0.0f32; s.len()];
    for y in 0..h {
        for x in 0..w {
            for c in 0..C {
                let mut acc = 0.0f32;
                for (j, &k) in kernel_y.iter().enumerate() {
                    let yy = y + j as isize - hy;
                    if (0..h).contains(&yy) {
                        acc += temp[at(x, yy, c)] * k;
                    }
                }
                out[at(x, y, c)] = acc;
            }
        }
    }
    out
}

/// The normalized 3×3 Sobel, edge pixels replicated, 9 taps row by row.
fn reference_gradient<const C: usize>(src: &Image<f32, C>) -> (Vec<f32>, Vec<f32>) {
    let kx = [
        [-0.125f32, 0.0, 0.125],
        [-0.25, 0.0, 0.25],
        [-0.125, 0.0, 0.125],
    ];
    let ky = [
        [-0.125f32, -0.25, -0.125],
        [0.0, 0.0, 0.0],
        [0.125, 0.25, 0.125],
    ];
    let (w, h) = (src.width() as isize, src.height() as isize);
    let s = src.as_slice();
    let mut gx = vec![0.0f32; s.len()];
    let mut gy = vec![0.0f32; s.len()];
    for y in 0..h {
        for x in 0..w {
            for c in 0..C {
                let (mut ax, mut ay) = (0.0f32, 0.0f32);
                for (j, (rx, ry)) in kx.iter().zip(&ky).enumerate() {
                    let yy = (y + j as isize - 1).clamp(0, h - 1);
                    for i in 0..3 {
                        let xx = (x + i as isize - 1).clamp(0, w - 1);
                        let v = s[(yy as usize * w as usize + xx as usize) * C + c];
                        ax += v * rx[i];
                        ay += v * ry[i];
                    }
                }
                let o = (y as usize * w as usize + x as usize) * C + c;
                gx[o] = ax;
                gy[o] = ay;
            }
        }
    }
    (gx, gy)
}

/// Nearest neighbour on the half-pixel grid, per output pixel.
fn reference_resize<const C: usize>(src: &Image<f32, C>, dw: usize, dh: usize) -> Vec<f32> {
    let (sw, sh) = (src.width(), src.height());
    let coord = |i: usize, s: usize, d: usize| {
        let a = s as f32 / d as f32;
        let u = (a * i as f32 + (0.5 * a - 0.5)).clamp(0.0, (s - 1) as f32);
        (u.round() as usize).min(s - 1)
    };
    let mut out = Vec::with_capacity(dw * dh * C);
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = (coord(x, sw, dw), coord(y, sh, dh));
            for c in 0..C {
                out.push(src.as_slice()[(sy * sw + sx) * C + c]);
            }
        }
    }
    out
}

// --- Gaussian ------------------------------------------------------------

const GAUSS: [((usize, usize), (f32, f32)); 8] = [
    ((3, 3), (1.0, 1.0)),
    ((7, 7), (2.0, 2.0)),
    ((5, 5), (0.0, 0.0)),
    ((0, 0), (1.5, 0.0)),
    ((0, 0), (0.3, 2.2)),
    ((9, 3), (3.0, 0.7)),
    ((49, 49), (10.0, 10.0)),
    ((1, 1), (1.0, 1.0)),
];

fn check_gaussian<const C: usize>() {
    for (seed, &(w, h)) in SIZES.iter().enumerate() {
        let src = image::<C>(w, h, seed as u64);
        for &(ks, sigma) in &GAUSS {
            let mut dst = zeros::<C>(w, h);
            gaussian_blur(&src, &mut dst, ks, sigma).unwrap();
            let ((kx, ky), (sx, sy)) = gaussian_params(ks, sigma).unwrap();
            let expected = reference_separable(
                &src,
                &gaussian_kernel_1d(kx, sx),
                &gaussian_kernel_1d(ky, sy),
            );
            let what = format!("gaussian C{C} {w}x{h} {ks:?} {sigma:?}");
            assert_bits_eq(dst.as_slice(), &expected, &what);
        }
    }
}

#[test]
fn gaussian_matches_the_reference_gray() {
    check_gaussian::<1>();
}

#[test]
fn gaussian_matches_the_reference_rgb() {
    check_gaussian::<3>();
}

#[test]
fn gaussian_params_follow_the_size_and_sigma_rules() {
    // Size from sigma: 2 * round(4 sigma) + 1.
    assert_eq!(
        gaussian_params((0, 0), (1.5, 0.0)).unwrap(),
        ((13, 13), (1.5, 1.5))
    );
    // Sigma from size: (size - 1) / 8.
    assert_eq!(
        gaussian_params((9, 9), (0.0, 0.0)).unwrap(),
        ((9, 9), (1.0, 1.0))
    );
    // A missing sigma.1 is sigma.0.
    assert_eq!(
        gaussian_params((3, 5), (0.5, -1.0)).unwrap(),
        ((3, 5), (0.5, 0.5))
    );
    assert!(gaussian_params((4, 3), (1.0, 1.0)).is_err());
    assert!(gaussian_params((0, 0), (0.0, 0.0)).is_err());
}

#[test]
fn gaussian_kernel_is_normalized_and_symmetric() {
    let k = gaussian_kernel_1d(7, 1.3);
    assert!((k.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    for i in 0..3 {
        assert_eq!(k[i], k[6 - i]);
    }
    assert!(k[3] > k[2] && k[2] > k[1]);
}

#[test]
fn gaussian_rejects_a_differently_sized_output() {
    let src = image::<1>(4, 4, 1);
    let mut dst = zeros::<1>(4, 5);
    assert!(gaussian_blur(&src, &mut dst, (3, 3), (1.0, 1.0)).is_err());
}

// --- Sobel ---------------------------------------------------------------

fn check_sobel<const C: usize>() {
    let kernels: [(&[f32], &[f32]); 2] = [
        (&[-1.0, 0.0, 1.0], &[1.0, 2.0, 1.0]),
        (&[-1.0, -2.0, 0.0, 2.0, 1.0], &[1.0, 4.0, 6.0, 4.0, 1.0]),
    ];
    for (seed, &(w, h)) in SIZES.iter().enumerate() {
        let src = image::<C>(w, h, seed as u64 + 100);
        for (size, (d, s)) in [3, 5].into_iter().zip(kernels) {
            let mut dst = zeros::<C>(w, h);
            sobel_magnitude(&src, &mut dst, size).unwrap();
            let gx = reference_separable(&src, d, s);
            let gy = reference_separable(&src, s, d);
            let expected: Vec<f32> = gx
                .iter()
                .zip(&gy)
                .map(|(&x, &y)| (x * x + y * y).sqrt())
                .collect();
            assert_bits_eq(
                dst.as_slice(),
                &expected,
                &format!("sobel C{C} {w}x{h} k{size}"),
            );
        }
    }
}

#[test]
fn sobel_matches_the_reference_gray() {
    check_sobel::<1>();
}

#[test]
fn sobel_matches_the_reference_rgb() {
    check_sobel::<3>();
}

#[test]
fn sobel_rejects_other_kernel_sizes() {
    let src = image::<1>(4, 4, 1);
    let mut dst = zeros::<1>(4, 4);
    assert!(sobel_magnitude(&src, &mut dst, 7).is_err());
}

#[test]
fn sobel_of_a_vertical_step_is_strongest_at_the_step() {
    let mut data = vec![0.0f32; 8 * 6];
    for (i, v) in data.iter_mut().enumerate() {
        if i % 8 >= 4 {
            *v = 10.0;
        }
    }
    let src = Image::<f32, 1>::new(
        ImageSize {
            width: 8,
            height: 6,
        },
        data,
    )
    .unwrap();
    let mut dst = zeros::<1>(8, 6);
    sobel_magnitude(&src, &mut dst, 3).unwrap();
    let row = &dst.as_slice()[2 * 8..3 * 8];
    // The step between x = 3 and 4: |gx| = 10 * (1 + 2 + 1) = 40.
    assert_eq!(row[3], 40.0);
    assert_eq!(row[4], 40.0);
    assert_eq!(row[1], 0.0);
}

// --- Gradient --------------------------------------------------------------

fn check_gradient<const C: usize>() {
    for (seed, &(w, h)) in SIZES.iter().enumerate() {
        let src = image::<C>(w, h, seed as u64 + 200);
        let (ex, ey) = reference_gradient(&src);
        let mut dx = zeros::<C>(w, h);
        let mut dy = zeros::<C>(w, h);
        spatial_gradient(&src, Some(&mut dx), Some(&mut dy)).unwrap();
        assert_bits_eq(dx.as_slice(), &ex, &format!("gradient x C{C} {w}x{h}"));
        assert_bits_eq(dy.as_slice(), &ey, &format!("gradient y C{C} {w}x{h}"));
        // One output alone is the same as both together.
        let mut only_x = zeros::<C>(w, h);
        spatial_gradient(&src, Some(&mut only_x), None).unwrap();
        assert_bits_eq(
            only_x.as_slice(),
            &ex,
            &format!("gradient x only C{C} {w}x{h}"),
        );
        let mut only_y = zeros::<C>(w, h);
        spatial_gradient(&src, None, Some(&mut only_y)).unwrap();
        assert_bits_eq(
            only_y.as_slice(),
            &ey,
            &format!("gradient y only C{C} {w}x{h}"),
        );
    }
}

#[test]
fn gradient_matches_the_reference_gray() {
    check_gradient::<1>();
}

#[test]
fn gradient_matches_the_reference_rgb() {
    check_gradient::<3>();
}

#[test]
fn gradient_keeps_nan_and_infinity_where_the_taps_reach() {
    // An infinite pixel meets the zero taps too (inf * 0 = NaN), like the
    // reference: the result is the same at every pixel, not just finite ones.
    let mut src = image::<1>(9, 7, 5);
    src.as_slice_mut()[3 * 9 + 4] = f32::INFINITY;
    src.as_slice_mut()[1] = f32::NAN;
    let (ex, ey) = reference_gradient(&src);
    let mut dx = zeros::<1>(9, 7);
    let mut dy = zeros::<1>(9, 7);
    spatial_gradient(&src, Some(&mut dx), Some(&mut dy)).unwrap();
    assert_bits_eq(dx.as_slice(), &ex, "gradient x inf/nan");
    assert_bits_eq(dy.as_slice(), &ey, "gradient y inf/nan");
}

#[test]
fn gradient_of_a_ramp_is_its_slope() {
    // f(x, y) = 2x + 3y: the normalized Sobel gives the slope inside.
    let data: Vec<f32> = (0..6 * 5)
        .map(|i| (2 * (i % 6) + 3 * (i / 6)) as f32)
        .collect();
    let src = Image::<f32, 1>::new(
        ImageSize {
            width: 6,
            height: 5,
        },
        data,
    )
    .unwrap();
    let mut dx = zeros::<1>(6, 5);
    let mut dy = zeros::<1>(6, 5);
    spatial_gradient(&src, Some(&mut dx), Some(&mut dy)).unwrap();
    // The normalized kernel: (f(x+1) - f(x-1)) * (1 + 2 + 1) / 8 = slope.
    assert_eq!(dx.as_slice()[2 * 6 + 2], 2.0);
    assert_eq!(dy.as_slice()[2 * 6 + 2], 3.0);
}

// --- Resize ------------------------------------------------------------------

fn check_resize<const C: usize>() {
    for (seed, &(w, h)) in SIZES.iter().enumerate() {
        let src = image::<C>(w, h, seed as u64 + 300);
        for (dw, dh) in [
            (1, 1),
            (w * 2, h * 2),
            (w.div_ceil(2), h.div_ceil(3)),
            (w + 1, h),
            (37, 5),
        ] {
            let mut dst = zeros::<C>(dw, dh);
            resize_nearest(&src, &mut dst).unwrap();
            let expected = reference_resize(&src, dw, dh);
            assert_bits_eq(
                dst.as_slice(),
                &expected,
                &format!("resize C{C} {w}x{h} -> {dw}x{dh}"),
            );
        }
    }
}

#[test]
fn resize_matches_the_reference_gray() {
    check_resize::<1>();
}

#[test]
fn resize_matches_the_reference_rgb() {
    check_resize::<3>();
}

#[test]
fn resize_to_the_same_size_copies_and_from_empty_fails() {
    let src = image::<1>(5, 4, 9);
    let mut dst = zeros::<1>(5, 4);
    resize_nearest(&src, &mut dst).unwrap();
    assert_bits_eq(dst.as_slice(), src.as_slice(), "same size");
    let empty = zeros::<1>(0, 0);
    assert!(resize_nearest(&empty, &mut dst).is_err());
}
