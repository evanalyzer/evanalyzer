//! # blur
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-02-01
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//! Behaves as ImageJ 1.x (public domain, https://imagej.net/ij/disclaimer.html).

use std::f32::consts::E;
use std::sync::Arc;

use crate::algos::{ExecutionScope, GlobalPipelineCache, ImageAlgorithm, PipelineContext};
use crate::image::ImageContainer;
use crate::image::{Image, ImageSize};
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
        if self.kernel_size % 2 == 0 {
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

/// Rows the pass along the rows works off together. Each row's running sum
/// is a chain of additions, every pixel waiting for the one before; several
/// rows at once keep the processor busy with independent chains.
const ROWS_AT_ONCE: usize = 8;

impl Blur {
    /// Box-blurs `src` into `dst` (made `src`'s size if it isn't), the pixels
    /// outside the image taken from the nearest edge pixel - as ImageJ's
    /// `Process > Smooth` does (`filter3x3`, `BLUR_MORE`).
    ///
    /// A box filter's weights are all the same, so a window's sum follows
    /// from its neighbour's: add the pixel entering the window, subtract the
    /// one leaving it - one step per pixel whatever the kernel size. Two
    /// passes, each dividing by the kernel size:
    ///
    /// 1. along the rows, into a ring of the few rows the second pass needs
    ///    (the kernel's height, plus the rows worked off together);
    /// 2. along the columns: one line of column sums, moved down row by row
    ///    by the first pass's row entering and the one leaving - a loop
    ///    across the row (SIMD), written straight into `dst`.
    ///
    /// No image-sized buffer besides `dst`.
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
        let inv_window = 1.0 / (2 * radius + 1) as f32;
        let src = src.as_slice();

        // Output row `y` needs the first pass's rows `y - radius - 1` to
        // `y + radius`; rows are added `ROWS_AT_ONCE` at a time. A row's
        // place is its number modulo the ring's rows - a multiple of
        // `ROWS_AT_ONCE`, so the rows added together lie side by side.
        let ring_rows = (2 * radius + 1 + ROWS_AT_ONCE).next_multiple_of(ROWS_AT_ONCE);
        let mut ring = vec![0.0f32; ring_rows * stride];
        let mut rows_done = 0;
        let mut sums = vec![0.0f32; stride];

        for (y, out) in dst.as_slice_mut().chunks_exact_mut(stride).enumerate() {
            let enter = (y + radius).min(height - 1);
            while rows_done <= enter {
                let rows = ROWS_AT_ONCE.min(height - rows_done);
                let at = rows_done % ring_rows * stride;
                Self::blur_along_rows::<C>(
                    &src[rows_done * stride..(rows_done + rows) * stride],
                    &mut ring[at..at + rows * stride],
                    width,
                    radius,
                );
                rows_done += rows;
            }
            let row = |y: usize| {
                let at = y % ring_rows * stride;
                &ring[at..at + stride]
            };

            if y == 0 {
                // `radius + 1` copies of the top row (the rows above the
                // image and the row itself) plus the rows below.
                for (sum, &v) in sums.iter_mut().zip(row(0)) {
                    *sum = v * (radius + 1) as f32;
                }
                for k in 1..=radius {
                    for (sum, &v) in sums.iter_mut().zip(row(k.min(height - 1))) {
                        *sum += v;
                    }
                }
                for (o, &sum) in out.iter_mut().zip(&sums) {
                    *o = sum * inv_window;
                }
            } else {
                let leave = (y - 1).saturating_sub(radius);
                let moved = row(enter).iter().zip(row(leave));
                for ((o, sum), (&enter, &leave)) in out.iter_mut().zip(sums.iter_mut()).zip(moved) {
                    *sum += enter - leave;
                    *o = *sum * inv_window;
                }
            }
        }
    }

    /// The pass along the rows for a few rows (`src` and `dst`: the same
    /// number of rows of `width` pixels), their running sums side by side.
    ///
    /// A window reaching over the row's end takes the edge pixel instead:
    /// the sum starts as `radius + 1` copies of the first pixel plus the
    /// `radius` pixels after it, and the pixel entering or leaving is the
    /// edge pixel while the window hangs over.
    fn blur_along_rows<const C: usize>(src: &[f32], dst: &mut [f32], width: usize, radius: usize) {
        let stride = width * C;
        let rows = src.len() / stride;
        let inv_window = 1.0 / (2 * radius + 1) as f32;
        let mut sums = [0.0f32; ROWS_AT_ONCE * 4];
        let sums = &mut sums[..rows * C];

        for (i, sum) in sums.iter_mut().enumerate() {
            let (row, ch) = (i / C * stride, i % C);
            *sum = src[row + ch] * (radius + 1) as f32;
            for k in 1..=radius {
                *sum += src[row + k.min(width - 1) * C + ch];
            }
            dst[row + ch] = *sum * inv_window;
        }
        for x in 1..width {
            let leave = (x - 1).saturating_sub(radius) * C;
            let enter = (x + radius).min(width - 1) * C;
            let rows = src.chunks_exact(stride).zip(dst.chunks_exact_mut(stride));
            for ((src, dst), sums) in rows.zip(sums.chunks_exact_mut(C)) {
                let (enter, leave) = (&src[enter..enter + C], &src[leave..leave + C]);
                let out = &mut dst[x * C..(x + 1) * C];
                for (((sum, o), &enter), &leave) in sums.iter_mut().zip(out).zip(enter).zip(leave) {
                    *sum += enter - leave;
                    *o = *sum * inv_window;
                }
            }
        }
    }
}

/// The previous implementation (two passes over the whole image, the
/// second on the transposed first): the reference the results must equal
/// bit for bit.
#[cfg(test)]
mod reference {
    use super::*;

    /// Both passes; edge pixels repeated at the border.
    pub fn box_blur_edge_replicate<const C: usize>(
        src: &Image<f32, C>,
        kernel_size: usize,
    ) -> Result<Image<f32, C>, InternalErrors> {
        let (w, h) = (src.width(), src.height());
        let radius = kernel_size / 2;

        let mut transposed = vec![0.0f32; w * h * C];
        box_blur_pass_transposed::<C>(src.as_slice(), &mut transposed, w, h, radius);

        let mut out = vec![0.0f32; w * h * C];
        box_blur_pass_transposed::<C>(&transposed, &mut out, h, w, radius);

        Image::<f32, C>::new(
            ImageSize {
                width: w,
                height: h,
            },
            out,
        )
    }

    /// One pass along `src`'s rows, written transposed (`dst[x][y]`), in
    /// blocks of rows.
    fn box_blur_pass_transposed<const C: usize>(
        src: &[f32],
        dst: &mut [f32],
        width: usize,
        height: usize,
        radius: usize,
    ) {
        const TARGET_BLOCK_BYTES: usize = 256 * 1024;
        let block_rows = (TARGET_BLOCK_BYTES / (width.max(1) * C * size_of::<f32>()))
            .clamp(8, 256)
            .min(height.max(1));

        let inv_window = 1.0 / (2 * radius + 1) as f32;
        let mut sums = vec![0.0f32; block_rows * C];
        let mut y0 = 0;
        while y0 < height {
            let bh = block_rows.min(height - y0);

            for yl in 0..bh {
                let row = (y0 + yl) * width * C;
                for ch in 0..C {
                    let mut sum = src[row + ch] * (radius + 1) as f32;
                    for k in 1..=radius {
                        sum += src[row + k.min(width - 1) * C + ch];
                    }
                    sums[yl * C + ch] = sum;
                    dst[(y0 + yl) * C + ch] = sum * inv_window;
                }
            }

            for x in 1..width {
                let leave = (x as isize - 1 - radius as isize).max(0) as usize;
                let enter = (x + radius).min(width - 1);
                for yl in 0..bh {
                    let row = (y0 + yl) * width * C;
                    for ch in 0..C {
                        let idx = yl * C + ch;
                        sums[idx] += src[row + enter * C + ch] - src[row + leave * C + ch];
                        dst[x * height * C + (y0 + yl) * C + ch] = sums[idx] * inv_window;
                    }
                }
            }

            y0 += bh;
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
            prediction: Default::default(),
            kept_image: None,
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

    /// The results equal the previous implementation's bit for bit: every
    /// kernel size, gray and colour, images smaller than the kernel, as high
    /// as the ring of rows and higher, and a scratch pad holding old values.
    #[test]
    fn the_blur_equals_the_reference_bit_for_bit() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / 16_777_216.0
        };
        let sizes = [
            (1, 1),
            (1, 9),
            (9, 1),
            (2, 3),
            (7, 5),
            (16, 16),
            (33, 40),
            (61, 97),
        ];
        for (width, height) in sizes {
            let size = ImageSize { width, height };
            let gray = Image::<f32, 1>::from_fn(size, |_, _| [next()]);
            let rgb = Image::<f32, 3>::from_fn(size, |_, _| [next(), 100.0 * next(), next() - 0.5]);
            for kernel_size in (1..=27).step_by(2) {
                let expected = reference::box_blur_edge_replicate(&gray, kernel_size).unwrap();
                let mut got = Image::<f32, 1>::filled(size, f32::NAN);
                Blur::box_blur_edge_replicate(&gray, &mut got, kernel_size);
                let bits = |v: &[f32]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
                assert_eq!(
                    bits(got.as_slice()),
                    bits(expected.as_slice()),
                    "gray {width}x{height}, kernel {kernel_size}"
                );
                let expected = reference::box_blur_edge_replicate(&rgb, kernel_size).unwrap();
                let mut got = Image::<f32, 3>::filled(size, f32::NAN);
                Blur::box_blur_edge_replicate(&rgb, &mut got, kernel_size);
                assert_eq!(
                    bits(got.as_slice()),
                    bits(expected.as_slice()),
                    "colour {width}x{height}, kernel {kernel_size}"
                );
            }
        }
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
            prediction: Default::default(),
            kept_image: None,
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
