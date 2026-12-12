//! # morphological_transformation
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-02-01
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod fold;
mod kernel;
mod ops;

use self::kernel::Kernel;
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::{
    algos::{ExecutionScope, ImageAlgorithm},
    image::ImageContainer,
    pipeline::pipeline_context::PipelineContext,
};
use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors};
use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
use macros::CommandsMeta;

/// The specific morphological transformation to perform.
///
/// Morphological operations process images based on shapes, typically used to
/// remove noise, isolate individual elements, or join disparate elements.
#[derive(Debug, Clone, Copy)]
pub enum MorphOps {
    /// Expands the bright regions of an image. Useful for filling small holes.
    Dilate,
    /// Shrinks the bright regions of an image. Useful for removing small noise.
    Erode,
    /// An erosion followed by a dilation. Removes small bright spots (noise)
    /// while preserving the relative size of larger objects.
    Open,
    /// A dilation followed by an erosion. Fills small dark gaps or cracks
    /// within bright objects.
    Close,
    /// The dilation minus the erosion: the edges of bright regions. On a
    /// segmentation mask the outline of every object, inside and outside
    /// its border.
    Gradient,
    /// The image minus its opening: small bright structures (spots, thin
    /// lines) without the background they sit on. On a segmentation mask
    /// the parts Open removes.
    WhiteTopHat,
    /// The closing minus the image: small dark structures (gaps, holes),
    /// shown bright. On a segmentation mask the gaps Close fills.
    BlackTopHat,
}

/// The shape of the kernel (structuring element).
///
/// Disk and Ellipse are one shape (a disk of `radius`, an ellipse of a
/// width and height), so are Square and Rectangle. Diamond, Octagon, Star
/// and the lines have a radius only: in Kernel size mode their width and
/// height must be the same (the diameter, `2 · radius + 1`; a line's
/// length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelShapes {
    /// Every pixel within the radius of the centre, `dx² + dy² <= r²` (the
    /// disk of scikit-image and CellProfiler: radius 1 is a plus of 5
    /// pixels, radius 2 a diamond of 13). With a width and height: the
    /// ellipse. Keeps the round shape of objects.
    Disk,
    /// The ellipse of the width and height, `(dx/rx)² + (dy/ry)² <= 1`;
    /// with a radius: the disk.
    Ellipse,
    /// The full square of `2 · radius + 1` pixels (8-connectivity); with a
    /// width and height: the rectangle.
    Square,
    /// The full rectangle of the width and height; with a radius: the square.
    Rectangle,
    /// Every pixel at most the radius away in steps along rows and columns,
    /// `|dx| + |dy| <= r` (4-connectivity grown by the radius).
    Diamond,
    /// The square with its corners cut at 45°: inside both the square of the
    /// radius and the square turned by 45° (`|dx| + |dy| <= round(r · √2)`).
    /// Closer to a disk than the square, cheaper than a large disk.
    Octagon,
    /// The square and the square turned by 45° together: eight points,
    /// reaching `round(r · √2)` up, down and to the sides.
    Star,
    /// The centre row and column only (4-connectivity); with a width and
    /// height arms of different lengths.
    Cross,
    /// A horizontal line of `2 · radius + 1` pixels (0°): joins or keeps
    /// structures that run from left to right.
    LineHorizontal,
    /// A vertical line (90°): joins or keeps structures that run from top
    /// to bottom.
    LineVertical,
    /// A diagonal line from the lower left to the upper right (45°).
    LineDiagonal45,
    /// A diagonal line from the upper left to the lower right (135°).
    LineDiagonal135,
}

/// How the size of the kernel is given.
#[derive(Debug, Clone, Copy, CommandsMeta)]
pub enum KernelSizing {
    /// One radius for every direction: the kernel reaches `radius` pixels
    /// from its centre pixel, `2 · radius + 1` across.
    ///
    /// At most an analysis tile (4096 px) across: a kernel never sees
    /// further. Lines, squares, rectangles and crosses take the same time
    /// at any size; a disk, ellipse, diamond, octagon or star takes a pass
    /// over the image per row of the kernel, so a large one is slow.
    Radius {
        /// How far the kernel reaches from its centre pixel, in pixels.
        /// 0 is the centre pixel alone.
        #[cmdsmeta(default = 1, min = 0, max = 2048, step = 1)]
        radius: usize,
    },
    /// A width and height of their own (Ellipse, Rectangle, Cross; the
    /// other shapes need both the same). A Rectangle of 1 x 61 is a
    /// vertical line, one of 61 x 1 a horizontal one.
    KernelSize {
        /// The width in pixels. Must be an odd number (1, 3, 5, ...), so
        /// the kernel has a centre pixel - an even size would shift objects.
        #[cmdsmeta(default = 3, min = 1, max = 4097, step = 2)]
        width: usize,
        /// The height in pixels, an odd number like the width.
        #[cmdsmeta(default = 3, min = 1, max = 4097, step = 2)]
        height: usize,
    },
}

impl KernelSizing {
    /// How far a kernel of `shape` reaches from its centre: `(half width,
    /// half height)`.
    ///
    /// # Errors
    ///
    /// [`InternalErrors::InvalidArgument`] for an even width or height (0
    /// included) and for a shape with a radius only whose width and height
    /// differ.
    pub fn half_extents(&self, shape: KernelShapes) -> Result<(usize, usize), InternalErrors> {
        match *self {
            Self::Radius { radius } => Ok((radius, radius)),
            Self::KernelSize { width, height } => {
                for (name, size) in [("width", width), ("height", height)] {
                    if size.is_multiple_of(2) {
                        return Err(InternalErrors::InvalidArgument(format!(
                            "Morphological Transform: the kernel {name} must be an odd number (1, 3, 5, ...), got {size}"
                        )));
                    }
                }
                let radius_only = matches!(
                    shape,
                    KernelShapes::Diamond
                        | KernelShapes::Octagon
                        | KernelShapes::Star
                        | KernelShapes::LineHorizontal
                        | KernelShapes::LineVertical
                        | KernelShapes::LineDiagonal45
                        | KernelShapes::LineDiagonal135
                );
                if radius_only && width != height {
                    return Err(InternalErrors::InvalidArgument(format!(
                        "Morphological Transform: a {shape:?} kernel has one size only - width and height must be the same, got {width} x {height} (or use the Radius)"
                    )));
                }
                Ok((width / 2, height / 2))
            }
        }
    }
}

/// A filter that applies mathematical morphology to an image.
///
/// Morphological operations use a structuring element (kernel) to probe
/// and modify the shapes within an image: a disk, ellipse, square,
/// rectangle, diamond, octagon, star, cross or a line (horizontal,
/// vertical, diagonal), sized by a radius or by a width and height. E.g. a
/// Close with a horizontal line joins the bands of a row into one region,
/// an Open with a vertical one keeps only tall structures.
///
/// Its place in the pipeline decides what it works on: before a
/// segmentation on the image, after one (e.g. a Threshold) on the
/// segmentation mask - every class transformed as its own mask: classes grow
/// into background only (Dilate) and touching classes shrink away from each
/// other equally (Erode), whatever their class numbers.
///
/// Pixels outside the image are ignored: nothing darkens or shrinks from
/// the image border. Close (and Black top-hat) therefore also fills a gap
/// between an object and the border that is narrower than half the kernel.
#[derive(CommandsMeta)]
#[cmdsmeta(category = "Preprocessing, instance_segmentation")]
pub struct MorphologicalCommand {
    /// The transformation type (e.g., Dilate, Erode).
    pub op: MorphOps,

    /// The shape of the structuring element.
    #[cmdsmeta(summary = true)]
    pub kernel_shape: KernelShapes,

    /// The size of the structuring element: a radius, or a width and height.
    #[cmdsmeta(summary = true)]
    pub size: KernelSizing,
}
impl ImageAlgorithm for MorphologicalCommand {
    /// Runs the transformation on the image, or - in the Instance
    /// Segmentation role (after a segmentation) - on the segmentation mask.
    ///
    /// The result for each pixel is the maximum (Dilate) or minimum (Erode)
    /// found in the kernel's window around it, of the pixels inside the
    /// image; the other operations are built from these two (see
    /// [`MorphOps`]). The result is written to the scratch pad, which then
    /// becomes the image (or the mask).
    ///
    /// # Errors
    ///
    /// Returns [`InternalErrors::InvalidArgument`] for a size the shape
    /// can't have (see [`KernelSizing::half_extents`]).
    /// Returns [`InternalErrors::FormatMismatch`] if the image is neither
    /// `F32Gray` nor `F32Rgb`.
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        _cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        let (half_width, half_height) = self.size.half_extents(self.kernel_shape)?;
        let kernel = Kernel::new(self.kernel_shape, half_width, half_height);
        // The role the pipeline runs this step in (see `step_roles`): after a
        // segmentation it works on the mask, else on the image.
        if ctx.role == Some(CommandCategory::InstanceSegmentation) {
            let (labels, scratch) = ctx.get_segmentation_map_u32_buf()?;
            ops::transform_labels(self.op, labels, scratch, &kernel)?;
            ctx.swap_scratch_with_segmentations()?;
            return Ok(());
        }

        match ctx.image.as_ref() {
            ImageContainer::F32Gray(_) => {
                let (image, scratch) = ctx.get_gray_img_gray_buf()?;
                ops::transform_image(self.op, image, scratch, &kernel)?;
                ctx.swap()
            }
            ImageContainer::F32Rgb(_) => {
                let (image, scratch) = ctx.get_rgb_img_rgb_buf()?;
                ops::transform_image(self.op, image, scratch, &kernel)?;
                ctx.swap()
            }
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Gray or F32rgb expected".into(),
                found: format!("Input: {:?}", ctx.image),
            }),
        }
    }

    fn name(&self) -> &'static str {
        "Morphological Transform"
    }

    /// Dilate and Erode hold a few lines only (a box or cross from height 7
    /// on a kernel's height of rows); the other operations one intermediate
    /// plane (4 bytes per pixel of a gray image or a mask). Measured by
    /// `tests::tile_ram` (see the trait method).
    fn ram_per_tile_pixel(&self) -> f64 {
        match self.op {
            MorphOps::Dilate | MorphOps::Erode => 0.0,
            MorphOps::Open
            | MorphOps::Close
            | MorphOps::Gradient
            | MorphOps::WhiteTopHat
            | MorphOps::BlackTopHat => 4.0,
        }
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        vec![
            &CitationMetadata {
                cite_key: "serra1982image",
                title: "Image Analysis and Mathematical Morphology",
                authors: &["Jean Serra"],
                year: 1982,
                container: Some("Academic Press"),
                doi: None,
                url: None,
                pages: None,
            },
            // The running minimum/maximum of the column pass.
            &CitationMetadata {
                cite_key: "vanherk1992fast",
                title: "A fast algorithm for local minimum and maximum filters on rectangular and octagonal kernels",
                authors: &["Marcel van Herk"],
                year: 1992,
                container: Some("Pattern Recognition Letters"),
                doi: Some("10.1016/0167-8655(92)90069-C"),
                url: None,
                pages: Some("517-521"),
            },
            &CitationMetadata {
                cite_key: "gil1993computing",
                title: "Computing 2-D min, median, and max filters",
                authors: &["Joseph Gil", "Michael Werman"],
                year: 1993,
                container: Some("IEEE Transactions on Pattern Analysis and Machine Intelligence"),
                doi: Some("10.1109/34.211471"),
                url: None,
                pages: Some("504-507"),
            },
        ]
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }
}

// --- Test ------------------------------------------------------

#[cfg(test)]
mod tests {
    use crate::F32Gray;

    use super::*;
    use crate::image::{Image, ImageSize};

    /// A width and height (odd) - the old single size was both.
    fn extent(width: usize, height: usize) -> KernelSizing {
        KernelSizing::KernelSize { width, height }
    }

    fn gray(ctx: &PipelineContext) -> &Image<f32, 1> {
        match ctx.image.as_ref() {
            ImageContainer::F32Gray(image) => image,
            other => panic!("not F32Gray: {other:?}"),
        }
    }

    #[test]
    fn test_dilation_expansion() -> Result<(), Box<dyn std::error::Error>> {
        // 1. Create a 5x5 black image with one white pixel in the center
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let mut img = Image::<f32, 1>::filled(size, 0.0);
        img.pixel_mut(2, 2)[0] = 1.0;

        // 2. Setup the Command (3x3 Box Dilation)
        let cmd = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };

        // 3. Setup Context
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        let mut cache = GlobalPipelineCache::default();

        // 4. Execute
        cmd.execute(&mut ctx, &mut cache)?;

        // 5. Verify results
        if let ImageContainer::F32Gray(out_img) = ctx.image.as_ref() {
            // In a 3x3 dilation, the 1.0 at (2,2) should expand to (1,1) through (3,3)
            assert_eq!(
                out_img.pixel(1, 1)[0],
                1.0,
                "Top-left neighbor should be dilated"
            );
            assert_eq!(out_img.pixel(2, 2)[0], 1.0, "Center should remain 1.0");
            assert_eq!(
                out_img.pixel(3, 3)[0],
                1.0,
                "Bottom-right neighbor should be dilated"
            );

            // The corners of the 5x5 image should still be 0.0
            assert_eq!(
                out_img.pixel(0, 0)[0],
                0.0,
                "Edge pixel should remain black"
            );
        } else {
            panic!("Resulting image container was not F32Gray");
        }

        Ok(())
    }

    #[test]
    fn test_label_morphology() -> Result<(), Box<dyn std::error::Error>> {
        let size = ImageSize {
            width: 5,
            height: 5,
        };

        // Input: Black image with one pixel of ID '7'
        let mut img = Image::<u32, 1>::filled(size, 0);
        img.pixel_mut(2, 2)[0] = 7;

        let mut ctx = PipelineContext::new_test::<F32Gray>(size).unwrap();
        ctx.segmentation_map = Some(std::sync::Arc::new(img));
        ctx.role = Some(CommandCategory::InstanceSegmentation);

        let cmd = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };

        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())?;
        let labels = ctx.segmentation_map.as_ref().expect("No labels found");
        // Check that ID 7 has spread to neighbor (1,1)
        assert_eq!(labels.pixel(1, 1)[0], 7);
        // Check that center is still 7
        assert_eq!(labels.pixel(2, 2)[0], 7);
        // Check that corner is still 0
        assert_eq!(labels.pixel(0, 0)[0], 0);

        Ok(())
    }

    /// Outside the Instance Segmentation role (before a segmentation, or
    /// outside a pipeline) it works on the image and leaves the mask alone.
    #[test]
    fn without_the_mask_role_the_image_is_transformed_and_the_mask_kept() {
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let mut img = Image::<f32, 1>::filled(size, 0.0);
        img.pixel_mut(2, 2)[0] = 1.0;
        for role in [None, Some(CommandCategory::Preprocess)] {
            let mut ctx = PipelineContext::new_from_image_test(img.clone()).unwrap();
            let mut labels = Image::<u32, 1>::filled(size, 0);
            labels.pixel_mut(2, 2)[0] = 7;
            ctx.segmentation_map = Some(std::sync::Arc::new(labels.clone()));
            ctx.role = role;
            let cmd = MorphologicalCommand {
                op: MorphOps::Dilate,
                kernel_shape: KernelShapes::Square,
                size: extent(3, 3),
            };
            cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
                .unwrap();
            let ImageContainer::F32Gray(out) = ctx.image.as_ref() else {
                panic!("not F32Gray");
            };
            assert_eq!(out.pixel(1, 1)[0], 1.0, "{role:?}: dilated");
            assert_eq!(
                ctx.segmentation_map.as_ref().unwrap().as_slice(),
                labels.as_slice(),
                "{role:?}: mask untouched"
            );
        }
    }

    /// The "single labeled pixel" fixture of `test_label_morphology`, for
    /// the other operations on the mask.
    fn label_fixture() -> PipelineContext {
        let size = ImageSize {
            width: 5,
            height: 5,
        };
        let mut img = Image::<u32, 1>::filled(size, 0);
        img.pixel_mut(2, 2)[0] = 7;
        let mut ctx = PipelineContext::new_test::<F32Gray>(size).unwrap();
        ctx.segmentation_map = Some(std::sync::Arc::new(img));
        ctx.role = Some(CommandCategory::InstanceSegmentation);
        ctx
    }

    #[test]
    fn test_label_morphology_erode_shrinks_a_single_pixel_label_to_background()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut ctx = label_fixture();
        let cmd = MorphologicalCommand {
            op: MorphOps::Erode,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())?;
        let labels = ctx.segmentation_map.as_ref().expect("no labels found");
        // A single labeled pixel has no fully-labeled neighborhood, so erosion
        // (the neighborhood minimum) wipes it out entirely.
        assert_eq!(labels.pixel(2, 2)[0], 0);
        Ok(())
    }

    #[test]
    fn test_label_morphology_open_removes_the_single_pixel_label()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut ctx = label_fixture();
        let cmd = MorphologicalCommand {
            op: MorphOps::Open,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())?;
        let labels = ctx.segmentation_map.as_ref().expect("no labels found");
        // Open = erode then dilate; eroding away the single-pixel label
        // leaves nothing for the dilate pass to expand back.
        assert_eq!(labels.pixel(2, 2)[0], 0);
        Ok(())
    }

    #[test]
    fn test_label_morphology_close_preserves_and_slightly_grows_the_label()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut ctx = label_fixture();
        let cmd = MorphologicalCommand {
            op: MorphOps::Close,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())?;
        let labels = ctx.segmentation_map.as_ref().expect("no labels found");
        // Close = dilate then erode; the center pixel survives either way.
        assert_eq!(labels.pixel(2, 2)[0], 7);
        Ok(())
    }

    #[test]
    fn test_morph_rgb_ellipse_and_cross() -> Result<(), Box<dyn std::error::Error>> {
        // 1. Create a 3x3 image with a center pixel
        let size = ImageSize {
            width: 3,
            height: 3,
        };
        // RGB: (y*width + x)*3 + c
        let mut data = [0.0f32; 3 * 3 * 3];
        data[(1 * 3 + 1) * 3 + 0] = 1.0; // Center pixel, Red channel

        let img = Image::<f32, 3>::new(size, data.to_vec())?;
        let mut ctx = PipelineContext::new_from_image_test_rgb(img).unwrap();
        let mut cache = GlobalPipelineCache::default();

        // 2. Test Cross kernel (4-connectivity)
        let cmd_cross = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Cross,
            size: extent(3, 3),
        };
        cmd_cross.execute(&mut ctx, &mut cache)?;

        if let ImageContainer::F32Rgb(out) = ctx.image.as_ref() {
            assert_eq!(out.pixel(1, 0)[0], 1.0); // Up
            assert_eq!(out.pixel(0, 1)[0], 1.0); // Left (Cross doesn't hit diagonals)
            assert_eq!(
                out.pixel(0, 0)[0],
                0.0,
                "Top-left diagonal should NOT be dilated"
            );
        }

        // 3. Test Ellipse kernel
        let cmd_ellipse = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Ellipse,
            size: extent(3, 3),
        };
        cmd_ellipse.execute(&mut ctx, &mut cache)?;

        // Ellipse with size 3 is often equivalent to Box, verify center
        if let ImageContainer::F32Rgb(out) = ctx.image.as_ref() {
            assert_eq!(out.pixel(1, 1)[0], 1.0);
        }

        Ok(())
    }

    #[test]
    fn test_morph_format_mismatch_fails() {
        // Attempt to pass an unsupported image type (e.g., U32) to the F32-only logic
        let size = ImageSize {
            width: 1,
            height: 1,
        };
        let data = [0u32; 1];
        let img = Image::<u32, 1>::new(size, data.to_vec()).unwrap();

        // Setup context with a U32 image
        let mut ctx = PipelineContext::new_from_u32_image_test(img).unwrap();
        let mut cache = GlobalPipelineCache::default();

        let cmd = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };

        let result = cmd.execute(&mut ctx, &mut cache);
        assert!(matches!(result, Err(InternalErrors::FormatMismatch { .. })));
    }

    // Helper to create a 3x3 image with a center spike
    fn create_spike_image() -> Image<f32, 1> {
        let size = ImageSize {
            width: 3,
            height: 3,
        };
        let mut img = Image::<f32, 1>::filled(size, 0.0);
        img.pixel_mut(1, 1)[0] = 1.0;
        img
    }

    #[test]
    fn test_erode_removes_spike() {
        let mut ctx = PipelineContext::new_from_image_test(create_spike_image()).unwrap();
        let cmd = MorphologicalCommand {
            op: MorphOps::Erode,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();

        assert_eq!(gray(&ctx).pixel(1, 1)[0], 0.0);
    }

    #[test]
    fn test_open_removes_spike() {
        let mut ctx = PipelineContext::new_from_image_test(create_spike_image()).unwrap();
        let cmd = MorphologicalCommand {
            op: MorphOps::Open,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();

        assert_eq!(gray(&ctx).pixel(1, 1)[0], 0.0);
    }

    #[test]
    fn test_dilate_preserves_spike() {
        let mut ctx = PipelineContext::new_from_image_test(create_spike_image()).unwrap();
        let cmd = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();

        assert_eq!(gray(&ctx).pixel(1, 1)[0], 1.0);
    }

    #[test]
    fn test_close_preserves_spike() {
        let mut ctx = PipelineContext::new_from_image_test(create_spike_image()).unwrap();
        let cmd = MorphologicalCommand {
            op: MorphOps::Close,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();

        assert_eq!(gray(&ctx).pixel(1, 1)[0], 1.0);
    }

    #[test]
    fn test_morphological_command_name() {
        let cmd = MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape: KernelShapes::Square,
            size: extent(3, 3),
        };
        assert_eq!(cmd.name(), "Morphological Transform");
    }

    #[test]
    fn the_declared_ram_follows_the_operation() {
        let ram = |op, kernel_size, kernel_shape| {
            MorphologicalCommand {
                op,
                kernel_shape,
                size: extent(kernel_size, kernel_size),
            }
            .ram_per_tile_pixel()
        };
        assert_eq!(ram(MorphOps::Dilate, 3, KernelShapes::Square), 0.0);
        assert_eq!(ram(MorphOps::Erode, 101, KernelShapes::Ellipse), 0.0);
        assert_eq!(ram(MorphOps::Dilate, 101, KernelShapes::Square), 0.0);
        assert_eq!(ram(MorphOps::Open, 5, KernelShapes::Cross), 4.0);
        assert_eq!(ram(MorphOps::WhiteTopHat, 3, KernelShapes::Square), 4.0);
    }

    // --- Kernel size, and Threshold followed by Morphological -------------

    #[test]
    fn even_kernel_sizes_are_rejected_odd_ones_run() {
        for (size, ok) in [
            (0, false),
            (1, true),
            (2, false),
            (3, true),
            (4, false),
            (5, true),
        ] {
            let mut ctx = label_fixture();
            let cmd = MorphologicalCommand {
                op: MorphOps::Dilate,
                kernel_shape: KernelShapes::Square,
                size: extent(size, size),
            };
            let result = cmd.execute(&mut ctx, &mut GlobalPipelineCache::default());
            if ok {
                assert!(result.is_ok(), "size {size}: {result:?}");
            } else {
                assert!(
                    matches!(result, Err(InternalErrors::InvalidArgument(_))),
                    "size {size}: {result:?}"
                );
            }
        }
    }

    #[test]
    fn an_even_width_or_height_alone_is_rejected() {
        for (kernel_width, kernel_height) in [(4, 3), (3, 4), (1, 0), (0, 1)] {
            let mut ctx = label_fixture();
            let cmd = MorphologicalCommand {
                op: MorphOps::Dilate,
                kernel_shape: KernelShapes::Square,
                size: extent(kernel_width, kernel_height),
            };
            let result = cmd.execute(&mut ctx, &mut GlobalPipelineCache::default());
            assert!(
                matches!(result, Err(InternalErrors::InvalidArgument(_))),
                "{kernel_width}x{kernel_height}: {result:?}"
            );
        }
    }

    /// Bars 5 px wide and 2 px high: three stacked 4 px apart (a column,
    /// like a ladder) and three side by side 4 px apart (a row of bands).
    fn column_and_row_of_bars() -> Image<f32, 1> {
        let mut img = Image::<f32, 1>::filled(
            ImageSize {
                width: 40,
                height: 30,
            },
            0.0,
        );
        let mut bar = |x0: usize, y0: usize| {
            for y in y0..y0 + 2 {
                for x in x0..x0 + 5 {
                    img.pixel_mut(x, y)[0] = 1.0;
                }
            }
        };
        for i in 0..3 {
            bar(2, 3 + 6 * i); // the column, x 2..7
            bar(12 + 9 * i, 24); // the row, y 24..26
        }
        img
    }

    #[test]
    fn a_vertical_line_joins_a_column_of_bars_and_a_horizontal_one_a_row() {
        let closed = |kernel_width, kernel_height| {
            let mut ctx = PipelineContext::new_from_image_test(column_and_row_of_bars()).unwrap();
            MorphologicalCommand {
                op: MorphOps::Close,
                kernel_shape: KernelShapes::Square,
                size: extent(kernel_width, kernel_height),
            }
            .execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();
            gray(&ctx).clone()
        };
        // Vertical 1 x 9: the gaps of the column (rows 5..9, 11..15) fill,
        // the gaps of the row (x 17..21, 26..30) stay.
        let vertical = closed(1, 9);
        assert!(
            (3..17).all(|y| vertical.pixel(4, y)[0] == 1.0),
            "column joined"
        );
        assert_eq!(vertical.pixel(19, 24)[0], 0.0, "row not joined");
        // Horizontal 9 x 1: the other way round.
        let horizontal = closed(9, 1);
        assert!(
            (12..35).all(|x| horizontal.pixel(x, 24)[0] == 1.0),
            "row joined"
        );
        assert_eq!(horizontal.pixel(4, 7)[0], 0.0, "column not joined");
    }

    #[test]
    fn a_tall_open_keeps_only_the_joined_column() {
        // Close 1 x 9 then Open 1 x 13: only structures at least 13 px tall
        // survive - the joined column (14 px), not the bars of the row.
        let mut ctx = PipelineContext::new_from_image_test(column_and_row_of_bars()).unwrap();
        let mut cache = GlobalPipelineCache::default();
        for (op, kernel_height) in [(MorphOps::Close, 9), (MorphOps::Open, 13)] {
            MorphologicalCommand {
                op,
                kernel_shape: KernelShapes::Rectangle,
                size: extent(1, kernel_height),
            }
            .execute(&mut ctx, &mut cache)
            .unwrap();
        }
        let out = gray(&ctx);
        assert!((3..17).all(|y| out.pixel(4, y)[0] == 1.0), "column kept");
        assert!((0..40).all(|x| out.pixel(x, 24)[0] == 0.0), "row removed");
    }

    fn dilated(img: &Image<f32, 1>, kernel_shape: KernelShapes, size: KernelSizing) -> Vec<f32> {
        let mut ctx = PipelineContext::new_from_image_test(img.clone()).unwrap();
        MorphologicalCommand {
            op: MorphOps::Dilate,
            kernel_shape,
            size,
        }
        .execute(&mut ctx, &mut GlobalPipelineCache::default())
        .unwrap();
        gray(&ctx).as_slice().to_vec()
    }

    #[test]
    fn a_radius_is_the_kernel_size_of_its_diameter_for_every_shape() {
        let img = column_and_row_of_bars();
        for shape in super::kernel::tests::ALL_SHAPES {
            for radius in [0usize, 1, 2, 4] {
                let diameter = 2 * radius + 1;
                assert_eq!(
                    dilated(&img, shape, KernelSizing::Radius { radius }),
                    dilated(&img, shape, extent(diameter, diameter)),
                    "{shape:?} radius {radius}"
                );
            }
        }
    }

    #[test]
    fn the_disk_of_radius_one_is_a_plus() {
        // One bright pixel, dilated by the default kernel (Disk, radius 1):
        // the pixel and its four neighbours, not the diagonals.
        let mut img = Image::<f32, 1>::filled(
            ImageSize {
                width: 5,
                height: 5,
            },
            0.0,
        );
        img.pixel_mut(2, 2)[0] = 1.0;
        let out = dilated(&img, KernelShapes::Disk, KernelSizing::Radius { radius: 1 });
        let at = |x: usize, y: usize| out[y * 5 + x];
        assert_eq!([at(2, 2), at(1, 2), at(3, 2), at(2, 1), at(2, 3)], [1.0; 5]);
        assert_eq!([at(1, 1), at(3, 1), at(1, 3), at(3, 3)], [0.0; 4]);
    }

    #[test]
    fn a_shape_with_a_radius_only_needs_the_same_width_and_height() {
        let img = column_and_row_of_bars();
        for shape in [
            KernelShapes::Diamond,
            KernelShapes::Octagon,
            KernelShapes::Star,
            KernelShapes::LineHorizontal,
            KernelShapes::LineVertical,
            KernelShapes::LineDiagonal45,
            KernelShapes::LineDiagonal135,
        ] {
            let mut ctx = PipelineContext::new_from_image_test(img.clone()).unwrap();
            let result = MorphologicalCommand {
                op: MorphOps::Dilate,
                kernel_shape: shape,
                size: extent(5, 3),
            }
            .execute(&mut ctx, &mut GlobalPipelineCache::default());
            assert!(
                matches!(result, Err(InternalErrors::InvalidArgument(_))),
                "{shape:?}: {result:?}"
            );
            // The same width and height run.
            dilated(&img, shape, extent(5, 5));
        }
        // Ellipse, Rectangle, Cross (and Disk, Square) take both.
        for shape in [
            KernelShapes::Disk,
            KernelShapes::Ellipse,
            KernelShapes::Square,
            KernelShapes::Rectangle,
            KernelShapes::Cross,
        ] {
            dilated(&img, shape, extent(5, 3));
        }
    }

    /// A line of the largest radius (2048) reaches across a whole analysis
    /// tile - e.g. from a blot's bands to its ladders.
    #[test]
    fn a_horizontal_line_of_the_largest_radius_reaches_a_tile_across() {
        let size = ImageSize {
            width: 4200,
            height: 3,
        };
        let mut img = Image::<f32, 1>::filled(size, 0.0);
        img.pixel_mut(100, 1)[0] = 1.0;
        let out = dilated(
            &img,
            KernelShapes::LineHorizontal,
            KernelSizing::Radius { radius: 2048 },
        );
        let row: Vec<f32> = out[size.width..2 * size.width].to_vec();
        assert!(row[..=2148].iter().all(|v| *v == 1.0));
        assert!(row[2149..].iter().all(|v| *v == 0.0));
        assert!(
            out[..size.width]
                .iter()
                .chain(&out[2 * size.width..])
                .all(|v| *v == 0.0)
        );
    }

    #[test]
    fn a_diagonal_line_joins_a_diagonal_row_of_dots() {
        // Dots on the falling diagonal, 2 px apart: Close with a 135° line
        // of radius 2 fills the gaps; the 45° line doesn't.
        let mut img = Image::<f32, 1>::filled(
            ImageSize {
                width: 12,
                height: 12,
            },
            0.0,
        );
        for i in (1..11).step_by(2) {
            img.pixel_mut(i, i)[0] = 1.0;
        }
        let closed = |shape| {
            let mut ctx = PipelineContext::new_from_image_test(img.clone()).unwrap();
            MorphologicalCommand {
                op: MorphOps::Close,
                kernel_shape: shape,
                size: KernelSizing::Radius { radius: 2 },
            }
            .execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();
            gray(&ctx).clone()
        };
        let falling = closed(KernelShapes::LineDiagonal135);
        assert!((1..10).all(|i| falling.pixel(i, i)[0] == 1.0), "joined");
        let rising = closed(KernelShapes::LineDiagonal45);
        assert_eq!(rising.pixel(2, 2)[0], 0.0, "not joined");
    }

    #[test]
    fn the_settings_default_is_a_disk_of_radius_one() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            MorphologicalCommandSettings,
            MorphologyMorphologicalTransformationKernelShapesSettings as Shape,
            MorphologyMorphologicalTransformationKernelSizingSettings as Sizing,
        };
        let settings = MorphologicalCommandSettings::default();
        assert_eq!(settings.kernel_shape, Shape::Disk);
        assert_eq!(settings.size, Sizing::Radius { radius: 1 });
        let cmd = MorphologicalCommand::from(settings);
        let mut ctx = label_fixture();
        cmd.execute(&mut ctx, &mut GlobalPipelineCache::default())
            .unwrap();
    }

    /// Runs a manual Threshold (relative ranges → classes) on `img`, then
    /// `morph` on its class map.
    fn threshold_then_morph(
        img: Image<f32, 1>,
        ranges: &[(f32, f32, u32)],
        morph: &MorphologicalCommand,
    ) -> Vec<u32> {
        use crate::algos::segmentation::threshold::{
            Threshold, ThresholdEntry, ThresholdMethod, ThresholdValueSource,
        };
        use evanalyzer_cfg::core_types::{PixelUnits, SegmentationClass};
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        let mut cache = GlobalPipelineCache::default();
        let thresholds = ranges
            .iter()
            .map(|&(min, max, class)| ThresholdEntry {
                method: ThresholdMethod::Manual,
                min_threshold: min,
                max_threshold: max,
                segmentation_class: SegmentationClass(class),
                unit: PixelUnits::Relative,
                value_source: ThresholdValueSource::ActualImage,
            })
            .collect();
        Threshold {
            id: String::new(),
            thresholds,
        }
        .execute(&mut ctx, &mut cache)
        .unwrap();
        // After a threshold the pipeline runs it on the mask.
        ctx.role = Some(CommandCategory::InstanceSegmentation);
        morph.execute(&mut ctx, &mut cache).unwrap();
        ctx.segmentation_map.as_ref().unwrap().as_slice().to_vec()
    }

    #[test]
    fn morphology_after_threshold_does_not_shift_objects() {
        // A bright 7x7 square in the middle of a 21x21 image: every operation
        // with every (symmetric) kernel must give a result that is still
        // centred - mirror symmetric in x and y.
        let n = 21;
        let mut img = Image::<f32, 1>::filled(
            ImageSize {
                width: n,
                height: n,
            },
            0.0,
        );
        for y in 7..14 {
            for x in 7..14 {
                img.pixel_mut(x, y)[0] = 1.0;
            }
        }
        for op in [
            MorphOps::Dilate,
            MorphOps::Erode,
            MorphOps::Open,
            MorphOps::Close,
        ] {
            for shape in [
                KernelShapes::Square,
                KernelShapes::Cross,
                KernelShapes::Ellipse,
            ] {
                for kernel_size in [3, 5, 7] {
                    let cmd = MorphologicalCommand {
                        op,
                        kernel_shape: shape,
                        size: extent(kernel_size, kernel_size),
                    };
                    let out = threshold_then_morph(img.clone(), &[(0.5, 1.0, 1)], &cmd);
                    for y in 0..n {
                        for x in 0..n {
                            let v = out[y * n + x];
                            assert_eq!(
                                v,
                                out[y * n + (n - 1 - x)],
                                "{op:?} {shape:?} {kernel_size}: x shifted"
                            );
                            assert_eq!(
                                v,
                                out[(n - 1 - y) * n + x],
                                "{op:?} {shape:?} {kernel_size}: y shifted"
                            );
                        }
                    }
                    // Open and Close of a square by a kernel smaller than it
                    // keep its centre and never reach the image border.
                    assert_eq!(out[10 * n + 10], 1, "{op:?} {shape:?} {kernel_size}");
                    assert_eq!(out[0], 0, "{op:?} {shape:?} {kernel_size}");
                }
            }
        }
    }

    #[test]
    fn morphology_after_a_threshold_with_two_touching_classes_treats_both_alike() {
        // Left half of a block dim (class 2), right half bright (class 9),
        // two pixels from the border (Close fills a one-pixel gap to it).
        let (w, h) = (16, 9);
        let mut img = Image::<f32, 1>::filled(
            ImageSize {
                width: w,
                height: h,
            },
            0.0,
        );
        for y in 2..7 {
            for x in 2..14 {
                img.pixel_mut(x, y)[0] = if x < 8 { 0.4 } else { 0.9 };
            }
        }
        let ranges = [(0.2, 0.6, 2), (0.6, 1.0, 9)];
        let run = |op| {
            let cmd = MorphologicalCommand {
                op,
                kernel_shape: KernelShapes::Square,
                size: extent(3, 3),
            };
            threshold_then_morph(img.clone(), &ranges, &cmd)
        };
        let row = |v: &[u32]| v[4 * w..5 * w].to_vec();
        // Erode: both classes give up the column at their shared border
        // (a window minimum would let class 2 eat into class 9).
        assert_eq!(
            row(&run(MorphOps::Erode)),
            [0, 0, 0, 2, 2, 2, 2, 0, 0, 9, 9, 9, 9, 0, 0, 0]
        );
        // Dilate: both grow into the background only (a window maximum would
        // let class 9 overwrite a column of class 2).
        assert_eq!(
            row(&run(MorphOps::Dilate)),
            [0, 2, 2, 2, 2, 2, 2, 2, 9, 9, 9, 9, 9, 9, 9, 0]
        );
        // Gradient: each class's outline, also where they touch.
        assert_eq!(
            row(&run(MorphOps::Gradient)),
            [0, 2, 2, 0, 0, 0, 0, 2, 9, 0, 0, 0, 0, 9, 9, 0]
        );
        // Close: no gap opened between them, nothing overwritten.
        let threshold_only = threshold_then_morph(
            img.clone(),
            &ranges,
            &MorphologicalCommand {
                op: MorphOps::Dilate,
                kernel_shape: KernelShapes::Square,
                size: extent(1, 1),
            },
        );
        assert_eq!(run(MorphOps::Close), threshold_only);
    }
}
