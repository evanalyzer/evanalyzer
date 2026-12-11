//! # blur
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-02-01
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//! Behaves as ImageJ 1.x (public domain, https://imagej.net/ij/disclaimer.html).

use std::sync::Arc;

use crate::algos::{ExecutionScope, GlobalPipelineCache, ImageAlgorithm, PipelineContext};
use crate::image::Image;
use crate::image::ImageContainer;
use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors};
use macros::CommandsMeta;

/// Smooths an image by averaging pixel intensities within a local neighborhood.
///
/// This algorithm applies a uniform box filter where every pixel within the moving
/// window contributes equally to the final value. It is a computationally fast
/// method used for general image smoothing, blending variations, and rapid noise
/// suppression where edge precision is less critical.
#[derive(CommandsMeta)]
#[cmdsmeta(category = "Preprocessing")]
pub struct Blur {
    /// The size of the blur matrix.
    ///
    /// Must be an odd number (e.g., 3, 5, 7)
    #[cmdsmeta(
        default = 3,
        min = 3,
        max = 27,
        display_name = "Kernel size",
        summary = true,
        step = 2
    )]
    pub kernel_size: usize,
}

impl ImageAlgorithm for Blur {
    /// Applies a spatial box blur to the current image context.
    ///
    /// This implementation performs the blur in-place (via a scratch pad)
    /// and automatically swaps the buffers upon successful completion.
    ///
    /// ### Supported Image Types
    /// * `F32Gray` - Single channel floating point.
    /// * `F32Rgb` - Three channel floating point.
    ///
    /// # Errors
    /// Returns [`InternalErrors::FormatMismatch`] if the image and scratch pad types
    /// do not align or are not supported by the box blur kernel.
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        _cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        if self.kernel_size.is_multiple_of(2) {
            return Err(InternalErrors::Internal("kernel_size must be odd".into()));
        }

        match (ctx.image.as_ref(), Arc::make_mut(&mut ctx.scratch_pad)) {
            // Handle Grayscale (1 Channel)
            (ImageContainer::F32Gray(input), ImageContainer::F32Gray(output)) => {
                Self::box_blur_edge_replicate(input, &mut output.data, self.kernel_size);
                ctx.swap()?;
                Ok(())
            }
            // Handle RGB (3 Channel)
            (ImageContainer::F32Rgb(input), ImageContainer::F32Rgb(output)) => {
                Self::box_blur_edge_replicate(input, &mut output.data, self.kernel_size);
                ctx.swap()?;

                Ok(())
            }
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Rgb or F32Gray".into(),
                found: format!("{:?}", ctx.image),
            }),
        }
    }

    fn name(&self) -> &'static str {
        "Blur"
    }

    /// A few rows only (see `box_blur_edge_replicate`). Measured by
    /// `tests::tile_ram` (see the trait method).
    fn ram_per_tile_pixel(&self) -> f64 {
        0.0
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        vec![&CitationMetadata::IMAGEJ]
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }
}

/// How a window of an odd number of neighbours is put together from fixed
/// pieces: runs of 2, 4, 8, ... neighbours and the single last one.
struct WindowPieces {
    /// The run lengths in use, ascending: every power of two up to the
    /// window.
    lengths: Vec<usize>,
    /// The window's pieces, longest first: the index of its run length
    /// (`None`: a single neighbour) and where it starts in the window.
    parts: Vec<(Option<usize>, usize)>,
}

impl WindowPieces {
    /// E.g. 27 neighbours: runs of 16, 8 and 2 and one neighbour, starting
    /// at 0, 16, 24 and 26.
    fn new(window: usize) -> Self {
        let lengths: Vec<usize> = std::iter::successors(Some(2usize), |l| l.checked_mul(2))
            .take_while(|&l| l <= window)
            .collect();
        let mut parts = Vec::new();
        let mut start = 0;
        for (level, &length) in lengths.iter().enumerate().rev() {
            if window & length != 0 {
                parts.push((Some(level), start));
                start += length;
            }
        }
        parts.push((None, start));
        Self { lengths, parts }
    }

    /// How many sums of the run length `level` are in use at a time, moving
    /// along a line: from the oldest still read - the window's piece of
    /// that length (at its start in the window), or the first half of the
    /// newest sum of twice the length - to the newest, which ends at the
    /// window's end.
    fn rows_kept(&self, level: usize, window: usize) -> usize {
        let length = self.lengths[level];
        let newest = window - length;
        let as_piece = self
            .parts
            .iter()
            .find(|&&(l, _)| l == Some(level))
            .map(|&(_, start)| start);
        let as_half = (level + 1 < self.lengths.len()).then(|| window - 2 * length);
        let oldest = as_piece.into_iter().chain(as_half).min().unwrap_or(newest);
        newest - oldest + 1
    }
}

impl Blur {
    /// Box-blurs `src` into `dst` (made `src`'s size if it isn't), the pixels
    /// outside the image taken from the nearest edge pixel - as ImageJ's
    /// `Process > Smooth` does (`filter3x3`, `BLUR_MORE`).
    ///
    /// Every pixel is the sum of its own window, divided once by the number
    /// of pixels in it - no sum carried from pixel to pixel (a running sum's
    /// rounding errors stay behind an object: background there was no longer
    /// exactly 0). So a pixel depends on its window only, and a window of
    /// zeros gives exactly 0.
    ///
    /// The window's sum is built from fixed pieces ([`WindowPieces`]): the
    /// sums of 2, 4, 8, ... neighbours, each from two of half the length,
    /// and the window from the pieces that add up to its size - for a
    /// kernel of 3 two additions, for 27 seven, all of them over whole lines
    /// (SIMD). First down the columns (the sums of 2, 4, ... rows kept in a
    /// ring of rows each), then along the row, straight into `dst`. No
    /// image-sized buffer besides `dst`.
    fn box_blur_edge_replicate<const C: usize>(
        src: &Image<f32, C>,
        dst: &mut Image<f32, C>,
        kernel_size: usize,
    ) {
        let (width, height) = (src.width(), src.height());
        if dst.size() != src.size() {
            dst.reset_to(src.size(), 0.0);
        }
        let stride = width * C;
        if stride == 0 || height == 0 {
            return;
        }
        let radius = kernel_size / 2;
        let window = 2 * radius + 1;
        let per_pixel = 1.0 / (window * window) as f32;
        let pieces = WindowPieces::new(window);
        let src = src.as_slice();

        // The rows from `radius` above the image to `radius` below it,
        // numbered from 0; one outside the image is the nearest inside.
        let row = |n: usize| {
            let y = n.saturating_sub(radius).min(height - 1);
            &src[y * stride..(y + 1) * stride]
        };
        // Per run length a ring of row sums: the sum of the rows `n` to
        // `n + length - 1` at place `n` modulo the ring's rows - as many
        // rows as lie between the newest sum and the oldest still read (as
        // a piece of the window, or as the first half of the next longer
        // sum), so the rings stay small enough for the cache.
        let ring_rows: Vec<usize> = (0..pieces.lengths.len())
            .map(|level| pieces.rows_kept(level, window))
            .collect();
        let mut rings: Vec<Vec<f32>> = ring_rows
            .iter()
            .map(|rows| vec![0.0f32; rows * stride])
            .collect();
        let at = |level: usize, n: usize| {
            let from = n % ring_rows[level] * stride;
            from..from + stride
        };

        // The column sums of one output row, with the edge pixels repeated
        // `radius` times on both sides, and the sums of 2, 4, ... of its
        // neighbours.
        let margin = radius * C;
        let mut line = vec![0.0f32; stride + 2 * margin];
        let mut runs: Vec<Vec<f32>> = pieces
            .lengths
            .iter()
            .map(|_| vec![0.0f32; line.len()])
            .collect();

        let out = dst.as_slice_mut();
        for newest in 0..height + 2 * radius {
            // The row sums that end at the row just reached.
            for (level, &length) in pieces.lengths.iter().enumerate() {
                let Some(first) = (newest + 1).checked_sub(length) else {
                    break;
                };
                if level == 0 {
                    add(&mut rings[0][at(0, first)], row(first), row(first + 1));
                } else {
                    let (shorter, longer) = rings.split_at_mut(level);
                    let shorter = &shorter[level - 1];
                    add(
                        &mut longer[0][at(level, first)],
                        &shorter[at(level - 1, first)],
                        &shorter[at(level - 1, first + length / 2)],
                    );
                }
            }
            // Output row `y`'s window is the rows `y` to `y + 2 * radius`.
            let Some(y) = newest.checked_sub(2 * radius) else {
                continue;
            };

            let mut parts = [&[] as &[f32]; usize::BITS as usize];
            for (part, &(level, start)) in parts.iter_mut().zip(&pieces.parts) {
                *part = match level {
                    Some(level) => &rings[level][at(level, y + start)],
                    None => row(y + start),
                };
            }
            sum_of(
                &mut line[margin..margin + stride],
                &parts[..pieces.parts.len()],
                |sum| sum,
            );
            for i in 0..margin {
                line[i] = line[margin + i % C];
                line[margin + stride + i] = line[margin + stride - C + i % C];
            }

            // Along the row: the sums of 2, 4, ... neighbours starting at
            // each pixel (fewer of them at the line's end the longer they
            // are).
            let mut len = line.len();
            for (level, &length) in pieces.lengths.iter().enumerate() {
                let shift = length / 2 * C;
                len -= shift;
                if level == 0 {
                    add(&mut runs[0][..len], &line[..len], &line[shift..]);
                } else {
                    let (shorter, longer) = runs.split_at_mut(level);
                    let shorter = &shorter[level - 1];
                    add(&mut longer[0][..len], &shorter[..len], &shorter[shift..]);
                }
            }
            let mut parts = [&[] as &[f32]; usize::BITS as usize];
            for (part, &(level, start)) in parts.iter_mut().zip(&pieces.parts) {
                let from = start * C;
                *part = match level {
                    Some(level) => &runs[level][from..from + stride],
                    None => &line[from..from + stride],
                };
            }
            sum_of(
                &mut out[y * stride..(y + 1) * stride],
                &parts[..pieces.parts.len()],
                |sum| sum * per_pixel,
            );
        }
    }
}

/// `out[i] = a[i] + b[i]`.
#[inline(always)]
fn add(out: &mut [f32], a: &[f32], b: &[f32]) {
    for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
        *o = a + b;
    }
}

/// `out[i] = finish(parts[0][i] + parts[1][i] + ...)`, added in this order -
/// up to four parts (a kernel up to 29) in one pass.
#[inline(always)]
fn sum_of(out: &mut [f32], parts: &[&[f32]], finish: impl Fn(f32) -> f32) {
    match *parts {
        [] => {}
        [a] => {
            for (o, &a) in out.iter_mut().zip(a) {
                *o = finish(a);
            }
        }
        [a, b] => {
            for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
                *o = finish(a + b);
            }
        }
        [a, b, c] => {
            for (((o, &a), &b), &c) in out.iter_mut().zip(a).zip(b).zip(c) {
                *o = finish(a + b + c);
            }
        }
        [a, b, c, d] => {
            for ((((o, &a), &b), &c), &d) in out.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                *o = finish(a + b + c + d);
            }
        }
        [a, b, ref more @ ..] => {
            add(out, a, b);
            for part in more {
                for (o, &v) in out.iter_mut().zip(*part) {
                    *o += v;
                }
            }
            for o in out.iter_mut() {
                *o = finish(*o);
            }
        }
    }
}

// --- Test ------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;
    use crate::image::ImageSize;
    use crate::image::PixelSizes;
    use crate::pipeline::pipeline::PipelineImageMeta;
    use crate::pipeline::scope::Scope;

    #[test]
    fn test_box_blur_grayscale() {
        // 1. Setup a 5x5 image with a single white pixel in the center
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let mut data = vec![0.0f32; 25];
        data[12] = 1.0; // Center pixel (x=2, y=2)

        let input_img = Image::new(size, data).unwrap();

        let blur_cmd = Blur { kernel_size: 3 };

        let mut ctx = PipelineContext::new_from_image_test(input_img).unwrap();

        let mut cache = GlobalPipelineCache::default();

        // 2. Execute
        blur_cmd
            .execute(&mut ctx, &mut cache)
            .expect("Blur execution failed");

        // 3. Verify results
        // Because of ctx.swap(), the result is now in ctx.image
        if let ImageContainer::F32Gray(result_img) = ctx.image.as_ref() {
            let pixels = result_img.as_slice();

            // In a 3x3 box blur, the energy of that 1.0 pixel
            // is spread over 9 pixels. 1.0 / 9.0 = 0.1111...
            let expected_val = 1.0 / 9.0;
            let center_val = pixels[12];
            let neighbor_val = pixels[11]; // one to the left
            let corner_val = pixels[0]; // top left (should be 0.0)

            // Check center and immediate neighbor
            assert!(
                (center_val - expected_val).abs() < 1e-5,
                "Center pixel value incorrect"
            );
            assert!(
                (neighbor_val - expected_val).abs() < 1e-5,
                "Neighbor pixel value incorrect"
            );

            // Check far corner (outside the 3x3 reach)
            assert_eq!(corner_val, 0.0, "Far corner should remain black");
        } else {
            panic!("Expected F32Gray in ctx.image after swap");
        }
    }

    /// ImageJ's `Process > Smooth` (`filter3x3`, `BLUR_MORE`) replicates edge
    /// pixels at the image border - a bare `{"type": "blur"}` step runs this
    /// path. `kornia_imgproc::filter::box_blur`
    /// always zero-pads instead ("NOTE: This function uses a constant
    /// border type"), which would make every border pixel - and, for tiled
    /// processing, every tile seam - systematically darker than the
    /// reference. A single bright corner pixel makes the difference exact
    /// and unambiguous: zero-padding blurs it to `1/9`, edge-replicate to
    /// `4/9` (the corner's own value gets counted for all 5 out-of-bounds
    /// neighbor positions that clamp back onto it).
    #[test]
    fn test_box_blur_edge_replicates_at_border() {
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let mut data = vec![0.0f32; 25];
        data[0] = 1.0; // top-left corner pixel

        let input_img = Image::new(size, data).unwrap();
        let blur_cmd = Blur { kernel_size: 3 };
        let mut ctx = PipelineContext::new_from_image_test(input_img).unwrap();
        let mut cache = GlobalPipelineCache::default();
        blur_cmd
            .execute(&mut ctx, &mut cache)
            .expect("Blur execution failed");

        if let ImageContainer::F32Gray(result_img) = ctx.image.as_ref() {
            let pixels = result_img.as_slice();
            let expected_corner = 4.0 / 9.0;
            assert!(
                (pixels[0] - expected_corner).abs() < 1e-5,
                "corner pixel: got {}, expected {} (edge-replicate); a value near {} means \
                 the border is being zero-padded instead",
                pixels[0],
                expected_corner,
                1.0 / 9.0
            );
        } else {
            panic!("Expected F32Gray in ctx.image after swap");
        }
    }

    #[test]
    fn test_box_blur_rgb() {
        // 1. Setup a 5x5 RGB image
        // We'll put 1.0 in the RED channel at the center,
        // and 0.0 everywhere else.
        let size = ImageSize {
            width: 5,
            height: 5,
        };

        // RGB data length: width * height * 3
        let mut data = vec![0.0f32; 5 * 5 * 3];

        // Center pixel is at (x=2, y=2).
        // In a flat RGB array: index = (y * width + x) * 3
        let center_idx = (2 * 5 + 2) * 3;
        data[center_idx] = 1.0; // Red channel of center pixel
        // data[center_idx + 1] = 0.0; // Green (already 0)
        // data[center_idx + 2] = 0.0; // Blue (already 0)

        let input_img = Image::new(size, data).unwrap();
        let blur_cmd = Blur { kernel_size: 3 };

        // Create context with F32Rgb
        let mut ctx = PipelineContext::new_from_image_test_rgb(input_img)
            .expect("Failed to create RGB context");
        let mut cache = GlobalPipelineCache::default();

        // 2. Execute
        blur_cmd
            .execute(&mut ctx, &mut cache)
            .expect("RGB Blur execution failed");

        // 3. Verify
        if let ImageContainer::F32Rgb(result_img) = ctx.image.as_ref() {
            let pixels = result_img.as_slice();
            let expected_val = 1.0 / 9.0;

            // Check the RED channel at the center
            let center_red = pixels[center_idx];
            assert!(
                (center_red - expected_val).abs() < 1e-5,
                "Center RED channel value incorrect. Got: {}",
                center_red
            );

            // Check a neighbor's RED channel (should also have energy)
            let neighbor_red = pixels[center_idx - 3]; // one pixel left
            assert!(
                (neighbor_red - expected_val).abs() < 1e-5,
                "Neighbor RED channel value incorrect"
            );

            // CRITICAL: Check the GREEN channel at the center
            // It should still be 0.0 because the input green channel was empty.
            let center_green = pixels[center_idx + 1];
            assert_eq!(center_green, 0.0, "Green channel should remain 0.0");

            // Check a far corner RED channel (outside 3x3 kernel reach)
            assert_eq!(pixels[0], 0.0, "Far corner RED should remain 0.0");
        } else {
            panic!("Expected F32Rgb in ctx.image after swap");
        }
    }
    /// Builds a context whose `scratch_pad` is `F32Rgb` while `image` is a
    /// 5x5 `F32Gray` - the state `ctx.scratch_pad` is left in after e.g.
    /// `ColorFilterCommand` swaps an `F32Rgb` input out for an `F32Gray`
    /// result, since `swap` hands the old `image` container straight to
    /// `scratch_pad` without retyping it.
    fn ctx_with_mismatched_scratch_pad_type() -> PipelineContext {
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let gray_img = Image::new(size, vec![0.0f32; 25]).unwrap();
        let rgb_img = Image::new(size, vec![0.0f32; 75]).unwrap();

        PipelineContext {
            output_path: None,
            scope: crate::pipeline::scope::Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_lines: Vec::new(),
            image: ImageContainer::new_f32_gray_from_image_test(gray_img).into(),
            scratch_pad: ImageContainer::new_f32_rgb_from_image_test(rgb_img).into(),
            instance_map: None,
            segmentation_map: None,
            image_meta: PipelineImageMeta {
                image_tile_info: crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                },
                full_image_width: size,
                is_rgb: false,
                nr_of_bits: 8,
                pixel_sizes: PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            },
        }
    }

    #[test]
    fn test_blur_execute_format_mismatch_on_a_mismatched_scratch_pad_type() {
        // Calling `execute` directly (bypassing the `ImageAlgorithm::run`
        // wrapper that pipeline dispatchers use) exercises Blur's own raw
        // precondition: it assumes `scratch_pad` already matches `image`'s
        // container type and does not retype it itself - that's now the
        // dispatcher's job (see `prepare_scratch_matching_image_runs_before_a_command_whose_scratch_is_workspace`
        // in `pipeline.rs`), not each command's.
        let mut ctx = ctx_with_mismatched_scratch_pad_type();
        let blur_cmd = Blur { kernel_size: 3 };
        let mut cache = GlobalPipelineCache::default();

        let result = blur_cmd.execute(&mut ctx, &mut cache);

        match result {
            Err(InternalErrors::FormatMismatch { expected, found }) => {
                assert_eq!(expected, "F32Rgb or F32Gray");
                assert!(
                    found.contains("F32Gray"),
                    "Error message should mention the actual image format"
                );
            }
            other => panic!("Expected FormatMismatch error, but got: {:?}", other),
        }
    }

    #[test]
    fn test_blur_run_recovers_from_a_mismatched_scratch_pad_type() {
        // `run` (what pipeline dispatchers actually call) prepares
        // `scratch_pad` first, so it transparently recovers from the same
        // mismatched state that `execute` alone rejects above.
        let mut ctx = ctx_with_mismatched_scratch_pad_type();
        let blur_cmd = Blur { kernel_size: 3 };
        let mut cache = GlobalPipelineCache::default();

        blur_cmd
            .run(&mut ctx, &mut cache)
            .expect("run should recover from a mismatched scratch pad type, not error");

        match ctx.image.as_ref() {
            ImageContainer::F32Gray(out_img) => {
                assert_eq!(out_img.width(), 5);
                assert_eq!(out_img.height(), 5);
            }
            other => panic!("Output should be F32Gray, got {:?}", other),
        }
    }

    /// Reproducible pseudo-random numbers in 0..1.
    fn noise() -> impl FnMut() -> f32 {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / 16_777_216.0
        }
    }

    fn blurred<const C: usize>(src: &Image<f32, C>, kernel_size: usize) -> Image<f32, C> {
        // A scratch pad holding old values.
        let mut dst = Image::<f32, C>::filled(src.size(), f32::NAN);
        Blur::box_blur_edge_replicate(src, &mut dst, kernel_size);
        dst
    }

    /// The definition: the mean of every pixel's window, pixels outside the
    /// image taken from the nearest edge pixel, summed one by one in f64.
    fn mean_of_window<const C: usize>(src: &Image<f32, C>, kernel_size: usize) -> Vec<f64> {
        let (w, h) = (src.width() as isize, src.height() as isize);
        let r = (kernel_size / 2) as isize;
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                for c in 0..C {
                    let mut sum = 0.0f64;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let px = (x + dx).clamp(0, w - 1) as usize;
                            let py = (y + dy).clamp(0, h - 1) as usize;
                            sum += src.pixel(px, py)[c] as f64;
                        }
                    }
                    out.push(sum / ((2 * r + 1) * (2 * r + 1)) as f64);
                }
            }
        }
        out
    }

    /// Every kernel size (also above the settings' 27: five pieces from 31
    /// on), gray and colour, images smaller than the kernel and larger.
    #[test]
    fn the_blur_is_the_mean_of_every_pixels_window() {
        let mut next = noise();
        for (width, height) in [(1, 1), (1, 9), (9, 1), (2, 3), (7, 5), (33, 40), (61, 47)] {
            let size = ImageSize { width, height };
            let gray = Image::<f32, 1>::from_fn(size, |_, _| [next()]);
            let rgb = Image::<f32, 3>::from_fn(size, |_, _| [next(), 100.0 * next(), next() - 0.5]);
            for kernel_size in (1..=35).step_by(2) {
                let case = format!("{width}x{height}, kernel {kernel_size}");
                let got = blurred(&gray, kernel_size);
                for (&got, expected) in got
                    .as_slice()
                    .iter()
                    .zip(mean_of_window(&gray, kernel_size))
                {
                    assert!((got as f64 - expected).abs() < 1e-6, "gray {case}");
                }
                let got = blurred(&rgb, kernel_size);
                for (&got, expected) in got.as_slice().iter().zip(mean_of_window(&rgb, kernel_size))
                {
                    assert!((got as f64 - expected).abs() < 1e-4, "colour {case}");
                }
            }
        }
    }

    /// A running sum left rounding errors behind an object; every window is
    /// summed on its own now.
    #[test]
    fn background_beside_an_object_stays_exactly_zero() {
        let mut next = noise();
        let size = ImageSize {
            width: 90,
            height: 70,
        };
        let object = |x: usize, y: usize| (20..30).contains(&x) && (15..28).contains(&y);
        let src = Image::<f32, 1>::from_fn(size, |x, y| [if object(x, y) { next() } else { 0.0 }]);
        for kernel_size in (3..=27).step_by(2) {
            let r = kernel_size / 2;
            let got = blurred(&src, kernel_size);
            let mut zeros = 0;
            for y in 0..size.height {
                for x in 0..size.width {
                    let reaches_object = x + r >= 20 && x < 30 + r && y + r >= 15 && y < 28 + r;
                    if !reaches_object {
                        assert_eq!(
                            got.pixel(x, y)[0].to_bits(),
                            0.0f32.to_bits(),
                            "kernel {kernel_size} at ({x}, {y})"
                        );
                        zeros += 1;
                    } else {
                        assert!(got.pixel(x, y)[0] >= 0.0);
                    }
                }
            }
            assert!(zeros > 0);
        }
    }

    /// The same window gives the same value bit for bit wherever it lies in
    /// the image and whatever lies around it.
    #[test]
    fn a_pixel_depends_on_its_window_only() {
        let mut next = noise();
        let size = ImageSize {
            width: 80,
            height: 64,
        };
        let src = Image::<f32, 3>::from_fn(size, |_, _| [next(), next(), next()]);
        // The same picture moved by (5, 3), other values around it.
        let moved = Image::<f32, 3>::from_fn(size, |x, y| {
            if x >= 5 && y >= 3 {
                *src.pixel(x - 5, y - 3)
            } else {
                [next(), next(), next()]
            }
        });
        for kernel_size in [3, 9, 27] {
            let r = kernel_size / 2;
            let (a, b) = (blurred(&src, kernel_size), blurred(&moved, kernel_size));
            let mut compared = 0;
            for y in r..size.height - r - 3 {
                for x in r..size.width - r - 5 {
                    let (p, q) = (a.pixel(x, y), b.pixel(x + 5, y + 3));
                    assert_eq!(
                        p.map(f32::to_bits),
                        q.map(f32::to_bits),
                        "kernel {kernel_size} at ({x}, {y})"
                    );
                    compared += 1;
                }
            }
            assert!(compared > 0);
        }
    }

    #[test]
    fn a_window_is_put_together_from_runs_of_doubled_lengths() {
        let pieces = WindowPieces::new(27);
        assert_eq!(pieces.lengths, [2, 4, 8, 16]);
        assert_eq!(
            pieces.parts,
            [(Some(3), 0), (Some(2), 16), (Some(0), 24), (None, 26)]
        );
        let pieces = WindowPieces::new(3);
        assert_eq!(pieces.lengths, [2]);
        assert_eq!(pieces.parts, [(Some(0), 0), (None, 2)]);
        // Rows kept per run length of 27: far fewer than the window's 27.
        let pieces = WindowPieces::new(27);
        let kept: Vec<usize> = (0..4).map(|level| pieces.rows_kept(level, 27)).collect();
        assert_eq!(kept, [3, 5, 9, 12]);
        let pieces = WindowPieces::new(1);
        assert!(pieces.lengths.is_empty());
        assert_eq!(pieces.parts, [(None, 0)]);
    }

    #[test]
    fn test_blur_metadata() {
        let blur = Blur { kernel_size: 5 };
        assert_eq!(blur.name(), "Blur");

        // Cover the Debug implementation and the format! string
        let size = ImageSize {
            width: 1,
            height: 1,
        };
        let img = Image::new(size, vec![0.0f32]).unwrap();
        let container = ImageContainer::new_f32_gray_from_image_test(img);

        // This ensures the code generated for Debug is executed
        let debug_str = format!("{:?}", container);
        assert!(debug_str.contains("F32Gray"));
    }

    #[test]
    fn zero_kernel_size_returns_error_instead_of_dividing_by_it() {
        // `kernel_size` is only validated as `min = 3` at the UI/schema layer
        // - a hand-edited or API-produced pipeline file could smuggle 0
        // through to `box_blur_edge_replicate`'s `pad = kernel_size / 2`.
        // Already covered structurally (0 is even, and the odd-kernel-size
        // check above rejects it), but pin it down explicitly rather than
        // relying on that being a coincidence of the current implementation.
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let img = Image::new(size, vec![0.0f32; 25]).unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        let blur_cmd = Blur { kernel_size: 0 };
        let mut cache = GlobalPipelineCache::default();

        let result = blur_cmd.execute(&mut ctx, &mut cache);
        assert!(result.is_err(), "kernel_size=0 should be rejected");
    }

    #[test]
    fn test_blur_kernel_error_path() {
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let img = Image::new(size, vec![0.0f32; 25]).unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();

        // Force an error: Use an even kernel size (most libs reject this)
        let blur_cmd = Blur { kernel_size: 2 };
        let mut cache = GlobalPipelineCache::default();

        let result = blur_cmd.execute(&mut ctx, &mut cache);

        // This triggers the '?' error branch for box_blur
        assert!(result.is_err());
    }

    #[test]
    fn test_blur_recovers_from_a_mismatched_scratch_pad() {
        // 1. Create a valid 5x5 Gray image
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let img = Image::new(size, vec![0.0f32; 25]).unwrap();

        // 2. Create a 3x3 "Wrong" scratch pad
        let wrong_size = ImageSize {
            width: 3,
            height: 3,
        };
        let wrong_scratch = Image::new(wrong_size, vec![0.0f32; 9]).unwrap();

        // 3. Manually build a context whose scratch pad doesn't match the
        // image size.
        let mut ctx = PipelineContext {
            output_path: None,
            scope: crate::pipeline::scope::Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_lines: Vec::new(),
            image: ImageContainer::new_f32_gray_from_image_test(img).into(),
            scratch_pad: ImageContainer::new_f32_gray_from_image_test(wrong_scratch).into(), // Mismatched size!
            instance_map: None,
            segmentation_map: None,
            image_meta: PipelineImageMeta {
                image_tile_info: crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                },
                full_image_width: size,
                is_rgb: false,
                nr_of_bits: 8,
                pixel_sizes: PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            },
        };

        let blur_cmd = Blur { kernel_size: 3 };
        let mut cache = GlobalPipelineCache::default();

        // 4. Execute. `box_blur_edge_replicate` makes its output the
        // input's size first, so a stale/mismatched scratch pad size doesn't
        // matter.
        let result = blur_cmd.execute(&mut ctx, &mut cache);

        assert!(
            result.is_ok(),
            "Blur should recover from a mismatched scratch pad by reconstructing its own \
             correctly-sized output: {result:?}"
        );
        if let ImageContainer::F32Gray(result_img) = ctx.image.as_ref() {
            assert_eq!(result_img.size(), size);
        } else {
            panic!("Expected F32Gray in ctx.image after swap");
        }
    }
}
