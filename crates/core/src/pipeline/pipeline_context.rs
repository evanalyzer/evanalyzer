//! # pipeline_context
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ImageDimensionality;
use crate::image::Point2d;
use crate::image::{Image, ImageSize};
use crate::pipeline::pipeline_cache::KeptImage;
use crate::pipeline::scope::Scope;
use crate::{
    ImagePlane,
    image::{ImageContainer, ImageTypeMarker, ManagedImage, PixelSizes},
    pipeline::pipeline::PipelineImageMeta,
};
use evanalyzer_cfg::core_types::{InternalErrors, PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
use std::path::PathBuf;
use std::sync::Arc;

pub struct PipelineContext {
    // Output path where pipeline artifacts are stored in
    pub output_path: Option<PathBuf>,
    // Image meta data
    pub image_meta: PipelineImageMeta,
    // The "main" image being processed. `Arc`-wrapped so a pipeline that never
    // mutates the image (e.g. pure segmentation/measurement) shares the
    // cache's buffer instead of copying it; `Arc::make_mut` clones lazily the
    // moment something actually needs to write to it.
    pub image: Arc<ImageContainer>,
    // A secondary buffer used as a workspace to avoid re-allocation
    pub scratch_pad: Arc<ImageContainer>,
    // Instance map: Every unique object gets its own unique ID.
    // Segmentation map: Every pixel is assigned a category label (e.g.,
    // "Background", "Cell", "Nucleus").
    // Both `Arc`-wrapped like `image`: a preview's pause or Show shares them
    // with the front end instead of copying them; `Arc::make_mut` copies
    // only when a later command writes to one the front end still holds
    // (in an analysis nobody else holds them: no copy).
    pub instance_map: Option<Arc<Image<u32, 1>>>,
    pub segmentation_map: Option<Arc<Image<u32, 1>>>,
    /// The scope the running command is in - set by the pipeline before
    /// each command. A local class names objects of this scope only.
    pub scope: Scope,
    /// The role the running command works in at its place (see
    /// `crate::pipeline::step_roles`) - set by the pipeline before
    /// each command; `None` outside a pipeline step. Morphological works on
    /// the segmentation mask in the Instance Segmentation role.
    pub role: Option<CommandCategory>,
    /// The image the tile pass kept for the running whole-image command
    /// (`ImageAlgorithm::kept_image`) - set by the pipeline before each
    /// command; `None` for every other command.
    pub kept_image: Option<KeptImage>,
    /// The images the Script step's `show()` calls handed over (R40) -
    /// `Some` only while the step a preview's Show is at runs, so `show()`
    /// keeps nothing in an analysis.
    pub shown: Option<Vec<ShownImage>>,
    /// The running Script step's breakpoints in a preview
    /// (docs/breakpoints_plan.md) - `None` otherwise (the script then runs
    /// without a debugger, at no cost).
    pub script_debug: Option<Box<ScriptDebug>>,
}

/// A Script step's breakpoints, while it runs in a preview.
#[derive(Clone, Debug, Default)]
pub struct ScriptDebug {
    pub pipeline_id: PipelineId,
    /// The step's place (see `BreakPlace::path`).
    pub path: Vec<StepId>,
    /// The lines to pause the interpreter before: the Stops (on the tile
    /// that pauses) and the Show.
    pub lines: Vec<u32>,
    /// The Show line: its image variables go to `shown`.
    pub show_line: Option<u32>,
    /// The debugger steps into the script: pause before its first line.
    pub step_first: bool,
}

/// An image a script's `show(img, "label")` handed to the preview (R40).
#[derive(Clone)]
pub struct ShownImage {
    /// The line of the `show()` call.
    pub line: u32,
    pub label: String,
    pub image: Arc<ImageContainer>,
}

impl ShownImage {
    /// Adds `image` to `list`; a `show()` that runs again (in a loop)
    /// replaces its earlier image, so a run keeps one per call site.
    pub fn record(
        list: &mut Vec<ShownImage>,
        line: u32,
        label: String,
        image: Arc<ImageContainer>,
    ) {
        match list.iter_mut().find(|s| s.line == line && s.label == label) {
            Some(slot) => slot.image = image,
            None => list.push(ShownImage { line, label, image }),
        }
    }
}

impl PipelineContext {
    pub fn full_image_size(&self) -> ImageSize {
        self.image_meta.full_image_width
    }

    pub fn pixel_sizes(&self) -> &PixelSizes {
        &self.image_meta.pixel_sizes
    }

    pub fn new<T: ImageTypeMarker>(
        output_path: PathBuf,
        size: crate::image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
        image_meta: PipelineImageMeta,
    ) -> Result<Self, InternalErrors> {
        let pixel_count: usize = size.width * size.height;
        Ok(Self {
            output_path: Some(output_path),
            scope: Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_debug: None,
            image_meta,
            image: Arc::new(T::create_container(size, tile_offset, plane)?),
            scratch_pad: Arc::new(T::create_container(size, tile_offset, plane)?),
            segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
            instance_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
        })
    }

    /// Takes the initial image as an `Arc` and stores it as-is (no clone): a
    /// pipeline that never mutates `image` (e.g. pure segmentation/measurement)
    /// then never pays for a copy of it. See `Arc::make_mut` usage in
    /// [`Self::get_f32_gray_image_mut`] for where the copy-on-write actually
    /// happens, if it happens at all.
    pub fn new_from_image(
        output_path: PathBuf,
        image_meta: PipelineImageMeta,
        image: Arc<ImageContainer>,
    ) -> Result<Self, InternalErrors> {
        let empty_image = image.clone_empty();
        let size = image.size();
        let pixel_count: usize = size.width * size.height;
        Ok(Self {
            output_path: Some(output_path),
            scope: Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_debug: None,
            image_meta,
            image,
            scratch_pad: Arc::new(empty_image),
            segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
            instance_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
        })
    }

    /// A context without an image yet, for a pipeline whose image source is
    /// `ImageAddress::None`: its first step loads one. The image is a 1x1
    /// placeholder instead of a zeroed tile-sized buffer; the segmentation
    /// and instance maps get the tile's size, the size of the image loaded
    /// next.
    pub fn without_image(
        output_path: PathBuf,
        image_meta: PipelineImageMeta,
    ) -> Result<Self, InternalErrors> {
        let tile = &image_meta.image_tile_info;
        let size = ImageSize {
            width: tile.width,
            height: tile.height,
        };
        let pixel_count = size.width * size.height;
        let placeholder = || {
            Ok::<_, InternalErrors>(Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::new(
                    ImageSize {
                        width: 1,
                        height: 1,
                    },
                    vec![0.0],
                )?,
                tile_offset: Point2d {
                    x: tile.offset_x,
                    y: tile.offset_y,
                },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })))
        };
        Ok(Self {
            output_path: Some(output_path),
            scope: Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_debug: None,
            image: placeholder()?,
            scratch_pad: placeholder()?,
            segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
            instance_map: Some(Arc::new(Image::<u32, 1>::new(
                size,
                vec![0u32; pixel_count],
            )?)),
            image_meta,
        })
    }

    /// Moves the whole context out, leaving a 1x1 placeholder behind - for
    /// code that must own the context for a while (the script step lends it
    /// to the script engine) and puts it back afterwards. The placeholder has
    /// its own buffers, so the moved-out `Arc`s stay unshared and in-place
    /// writes on them don't trigger copy-on-write.
    pub(crate) fn take(&mut self) -> PipelineContext {
        let placeholder = || {
            Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::new(
                    ImageSize {
                        width: 1,
                        height: 1,
                    },
                    vec![0.0],
                )
                .expect("1x1 image with 1 pixel is valid"),
                tile_offset: Point2d::default(),
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            }))
        };
        let empty = PipelineContext {
            output_path: None,
            scope: Scope::Global,
            role: None,
            kept_image: None,
            shown: None,
            script_debug: None,
            image_meta: self.image_meta.clone(),
            image: placeholder(),
            scratch_pad: placeholder(),
            instance_map: None,
            segmentation_map: None,
        };
        std::mem::replace(self, empty)
    }

    /// Swaps the scratch pad and the main image. Since both are `Arc`-wrapped,
    /// this only exchanges two handles - it never touches (or clones) the
    /// underlying pixel data.
    pub fn swap(&mut self) -> Result<(), InternalErrors> {
        // Rule: The scratch_pad cannot become the 'image' if it's U32
        if matches!(self.scratch_pad.as_ref(), ImageContainer::U32(_)) {
            return Err(InternalErrors::FormatMismatch {
                expected: "F32Gray or F32rgb expected".into(),
                found: format!("Input: {:?}", self.scratch_pad),
            });
        }

        // Perform the O(1) pointer swap
        std::mem::swap(&mut self.image, &mut self.scratch_pad);

        Ok(())
    }

    pub fn swap_scratch_with_segmentations(&mut self) -> Result<(), InternalErrors> {
        let segmentation_map =
            self.segmentation_map
                .as_mut()
                .map(Arc::make_mut)
                .ok_or(InternalErrors::Internal(
                    "Cannot swap: Segmentation buffer not initialized".into(),
                ))?;

        // 2. Destructure the scratch_pad to get the other image. scratch_pad is
        // always freshly/uniquely allocated by this point, so make_mut never
        // actually clones here - it's just the API to get a &mut through the Arc.
        if let ImageContainer::U32(scratch_img) = Arc::make_mut(&mut self.scratch_pad) {
            // 3. Now the types match: &mut Image and &mut Image
            std::mem::swap(segmentation_map, scratch_img);
            Ok(())
        } else {
            Err(InternalErrors::FormatMismatch {
                expected: "U32Segmentation scratchpad".into(),
                found: format!("{:?}", self.scratch_pad),
            })
        }
    }

    pub fn get_f32_gray_image(&self) -> Result<&ManagedImage<f32, 1>, InternalErrors> {
        match self.image.as_ref() {
            ImageContainer::F32Gray(img) => Ok(img),
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Gray".into(),
                found: format!("{:?}", self.image),
            }),
        }
    }

    /// Mutable access to the main image. This is the copy-on-write boundary:
    /// `Arc::make_mut` clones the pixel buffer only if something else (the
    /// cache, a sibling pipeline, a mid-pipeline snapshot) still holds a
    /// reference to it: a pipeline that never calls this keeps sharing the
    /// original buffer for free.
    pub fn get_f32_gray_image_mut(&mut self) -> Result<&mut Image<f32, 1>, InternalErrors> {
        // Use a guard pattern to check if the variant is wrong
        if !matches!(self.image.as_ref(), ImageContainer::F32Gray(_)) {
            // Here, the immutable borrow for the 'if' is finished,
            // so we can safely borrow it again for the error message.
            return Err(InternalErrors::FormatMismatch {
                expected: "F32Gray".into(),
                found: format!("{:?}", self.image),
            });
        }

        // Now we know it's the right variant, perform the mutable match
        match Arc::make_mut(&mut self.image) {
            ImageContainer::F32Gray(img) => Ok(img),
            _ => unreachable!(), // We checked this above, so this is safe
        }
    }

    pub fn get_f32_gray_image_and_prep_scratch<M: ImageTypeMarker>(
        &mut self,
    ) -> Result<(&Image<f32, 1>, &mut M::ImageRef), InternalErrors> {
        // Get the size first (this borrow ends immediately)
        let img = self.get_f32_gray_image()?;
        let size = img.size();

        let Some(plane) = img.plane else {
            return Err(InternalErrors::Generic(
                "Image has no plane information!".into(),
            ));
        };

        // Modify scratch_pad if needed
        if let Some(new_buffer) = self.prepare_scratch::<M>(size, img.tile_offset, plane)? {
            self.scratch_pad = Arc::new(M::wrap(new_buffer));
        }

        let input = match self.image.as_ref() {
            ImageContainer::F32Gray(img) => Ok(img),
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Gray".into(),
                found: format!("{:?}", self.image),
            }),
        };

        let scratch = M::get_ref_mut(Arc::make_mut(&mut self.scratch_pad))
            .ok_or_else(|| InternalErrors::Generic("Type mismatch in scratchpad".to_string()))?;

        Ok((input?, scratch))
    }

    pub fn get_scratch_as_f32_gray(&mut self) -> &mut Image<f32, 1> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::F32Gray(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::new(size, vec![0.0; size.width * size.height]).unwrap(),
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }

        match Arc::make_mut(&mut self.scratch_pad) {
            ImageContainer::F32Gray(img) => img,
            _ => unreachable!(),
        }
    }

    pub fn get_scratch_as_f32_rgb(&mut self) -> &mut Image<f32, 3> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::F32Rgb(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::F32Rgb(ManagedImage {
                data: Image::new(size, vec![0.0; size.width * size.height * 3]).unwrap(),
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }

        match Arc::make_mut(&mut self.scratch_pad) {
            ImageContainer::F32Rgb(img) => img,
            _ => unreachable!(),
        }
    }

    pub fn get_scratch_as_u32(&mut self) -> &mut Image<u32, 1> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::U32(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::U32(ManagedImage {
                data: Image::new(size, vec![0u32; size.width * size.height]).unwrap(),
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }

        match Arc::make_mut(&mut self.scratch_pad) {
            ImageContainer::U32(img) => img,
            _ => unreachable!(),
        }
    }

    fn prepare_u32_scratch(&mut self) -> Result<(), InternalErrors> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::U32(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::U32(ManagedImage {
                data: Image::new(size, vec![0u32; size.width * size.height])?,
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }
        Ok(())
    }

    /// Makes the scratch pad the image's type and size - also a size: a
    /// loaded image (Load Image Channel, Image Cache Load) may differ from
    /// the one the scratch pad was made for.
    pub fn prepare_scratch_matching_image(&mut self) -> Result<(), InternalErrors> {
        match self.image.as_ref() {
            ImageContainer::F32Gray(_) => self.prepare_f32_gray_scratch(),
            ImageContainer::F32Rgb(_) => self.prepare_f32_rgb_scratch(),
            _ => Ok(()),
        }
    }

    pub fn prepare_f32_gray_scratch(&mut self) -> Result<(), InternalErrors> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::F32Gray(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::new(size, vec![0f32; size.width * size.height])?,
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }
        Ok(())
    }

    fn prepare_f32_rgb_scratch(&mut self) -> Result<(), InternalErrors> {
        if !matches!(self.scratch_pad.as_ref(), ImageContainer::F32Rgb(_))
            || self.scratch_pad.size() != self.image.size()
        {
            let size = self.image.size();
            self.scratch_pad = Arc::new(ImageContainer::F32Rgb(ManagedImage {
                // Three values (R, G, B) per pixel.
                data: Image::new(size, vec![0f32; size.width * size.height * 3])?,
                tile_offset: self.image.tile_offset(),
                plane: self.image.plane(),
                dimensionality: self.image.dimensionality(),
            }));
        }
        Ok(())
    }

    pub fn get_segmentation_map_u32_buf(
        &mut self,
    ) -> Result<(&Image<u32, 1>, &mut Image<u32, 1>), InternalErrors> {
        self.prepare_segmentation_map()?;
        self.prepare_u32_scratch()?;
        if let ImageContainer::U32(scratch_img) = Arc::make_mut(&mut self.scratch_pad) {
            let segmentation_ref = self.segmentation_map.as_ref().unwrap(); // We just created it this should never happen
            Ok((segmentation_ref, scratch_img))
        } else {
            Err(InternalErrors::FormatMismatch {
                expected: "This should never happen!".into(),
                found: format!("Input: {:?}", self.image),
            })
        }
    }

    pub fn prepare_segmentation_map(&mut self) -> Result<(), InternalErrors> {
        // Ensure Segmentation exists. If not, create it using the current image size.
        if self.segmentation_map.is_none() {
            let size = self.image.size();
            let pixel_count = size.width * size.height;
            self.segmentation_map = Some(Arc::new(
                Image::<u32, 1>::new(size, vec![0u32; pixel_count])
                    .map_err(|e| InternalErrors::Internal(e.to_string()))?,
            ));
        }
        Ok(())
    }

    pub fn get_gray_img_gray_buf(
        &mut self,
    ) -> Result<(&Image<f32, 1>, &mut Image<f32, 1>), InternalErrors> {
        self.prepare_f32_gray_scratch()?;

        match (self.image.as_ref(), Arc::make_mut(&mut self.scratch_pad)) {
            (ImageContainer::F32Gray(img), ImageContainer::F32Gray(scratch)) => Ok((img, scratch)),
            (img_cont, _) if !matches!(img_cont, ImageContainer::F32Gray(_)) => {
                Err(InternalErrors::FormatMismatch {
                    expected: "F32Gray".into(),
                    found: format!("{:?}", img_cont),
                })
            }
            _ => Err(InternalErrors::Generic(
                "Scratchpad initialization failed".into(),
            )),
        }
    }

    pub fn get_rgb_img_rgb_buf(
        &mut self,
    ) -> Result<(&Image<f32, 3>, &mut Image<f32, 3>), InternalErrors> {
        self.prepare_f32_rgb_scratch()?;

        match (self.image.as_ref(), Arc::make_mut(&mut self.scratch_pad)) {
            (ImageContainer::F32Rgb(img), ImageContainer::F32Rgb(scratch)) => Ok((img, scratch)),
            (img_cont, _) if !matches!(img_cont, ImageContainer::F32Rgb(_)) => {
                Err(InternalErrors::FormatMismatch {
                    expected: "F32Rgb".into(),
                    found: format!("{:?}", img_cont),
                })
            }
            _ => Err(InternalErrors::Generic(
                "Scratchpad initialization failed".into(),
            )),
        }
    }

    fn prepare_scratch<M: ImageTypeMarker>(
        &self,
        size: crate::image::ImageSize,
        tile_offset: Point2d,
        plane: ImagePlane,
    ) -> Result<Option<M::ImageRef>, InternalErrors> {
        //  Check if current buffer is usable (same type AND same size)
        let is_compatible =
            M::matches_container(self.scratch_pad.as_ref()) && self.scratch_pad.size() == size;
        if is_compatible {
            // Current scratchpad is fine, return None (no new buffer needed)
            Ok(None)
        } else {
            //  Need a new buffer.
            // We call the trait's static constructor.
            let new_image = M::create_image(size, tile_offset, plane)?;
            Ok(Some(new_image))
        }
    }

    pub fn get_segmentation_map(&self) -> Result<&Image<u32, 1>, InternalErrors> {
        self.segmentation_map
            .as_deref()
            .ok_or(InternalErrors::FormatMismatch {
                expected: "Initialized segmentation buffer".into(),
                found: "None (Buffer not initialized)".into(),
            })
    }

    /// The segmentation map, created on first use, for algorithms that write
    /// it without needing the image in any particular format.
    pub fn get_segmentation_map_mut(&mut self) -> Result<&mut Image<u32, 1>, InternalErrors> {
        self.prepare_segmentation_map()?;
        self.segmentation_map
            .as_mut()
            .map(Arc::make_mut)
            .ok_or(InternalErrors::FormatMismatch {
                expected: "Initialized segmentation buffer".into(),
                found: "None (Buffer not initialized)".into(),
            })
    }

    pub fn get_f32_gray_and_segmentation_mask_mut(
        &mut self,
    ) -> Result<(&Image<f32, 1>, &mut Image<u32, 1>), InternalErrors> {
        let image = match self.image.as_ref() {
            ImageContainer::F32Gray(img) => Ok(img),
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Gray".into(),
                found: format!("{:?}", self.image),
            }),
        }?;

        if self.segmentation_map.is_none() {
            let size = self.image.size();
            let pixel_count = size.width * size.height;
            self.segmentation_map = Some(Arc::new(
                Image::<u32, 1>::new(size, vec![0u32; pixel_count])
                    .map_err(|e| InternalErrors::Internal(e.to_string()))?,
            ));
        }
        let segmentation_ref = self.segmentation_map.as_mut().map(Arc::make_mut).ok_or(
            InternalErrors::FormatMismatch {
                expected: "Initialized segmentation buffer".into(),
                found: "None (Buffer not initialized)".into(),
            },
        )?;
        Ok((image, segmentation_ref))
    }

    /// Like [`Self::get_f32_gray_and_segmentation_mask_mut`], but also exposes a
    /// mutable instance map for algorithms (e.g. StarDist) that assign both a
    /// semantic class and a unique per-object instance ID in one pass.
    pub fn get_f32_gray_segmentation_and_instances_mut(
        &mut self,
    ) -> Result<(&Image<f32, 1>, &mut Image<u32, 1>, &mut Image<u32, 1>), InternalErrors> {
        let image = match self.image.as_ref() {
            ImageContainer::F32Gray(img) => Ok(img),
            _ => Err(InternalErrors::FormatMismatch {
                expected: "F32Gray".into(),
                found: format!("{:?}", self.image),
            }),
        }?;

        let size = self.image.size();
        let pixel_count = size.width * size.height;

        if self.segmentation_map.is_none() {
            self.segmentation_map = Some(Arc::new(
                Image::<u32, 1>::new(size, vec![0u32; pixel_count])
                    .map_err(|e| InternalErrors::Internal(e.to_string()))?,
            ));
        }
        if self.instance_map.is_none() {
            self.instance_map = Some(Arc::new(
                Image::<u32, 1>::new(size, vec![0u32; pixel_count])
                    .map_err(|e| InternalErrors::Internal(e.to_string()))?,
            ));
        }

        let segmentation_mut = self.segmentation_map.as_mut().map(Arc::make_mut).ok_or(
            InternalErrors::FormatMismatch {
                expected: "Initialized segmentation buffer".into(),
                found: "None (Buffer not initialized)".into(),
            },
        )?;
        let instance_mut = self.instance_map.as_mut().map(Arc::make_mut).ok_or(
            InternalErrors::FormatMismatch {
                expected: "Initialized instance buffer".into(),
                found: "None (Buffer not initialized)".into(),
            },
        )?;

        Ok((image, segmentation_mut, instance_mut))
    }

    pub fn get_instance_map(&self) -> Result<&Image<u32, 1>, InternalErrors> {
        let classes = self
            .instance_map
            .as_ref()
            .ok_or(InternalErrors::FormatMismatch {
                expected: "Initialized classes buffer".into(),
                found: "None (Buffer not initialized)".into(),
            })?;
        Ok(classes)
    }

    pub fn get_segmentation_and_instances_mut(
        &mut self,
        create_segmentation_if_not_exist: bool,
    ) -> Result<(&Image<u32, 1>, &mut Image<u32, 1>), InternalErrors> {
        let size = self.image.size();
        let pixel_count = size.width * size.height;

        if self.segmentation_map.is_none() {
            if create_segmentation_if_not_exist {
                self.segmentation_map = Some(Arc::new(
                    Image::new(size, vec![0u32; pixel_count]).map_err(|_e| {
                        InternalErrors::FormatMismatch {
                            expected: "Initialized segmentation buffer".into(),
                            found: "None (Buffer not initialized)".into(),
                        }
                    })?,
                ));
            } else {
                return Err(InternalErrors::FormatMismatch {
                    expected: "Initialized segmentation buffer".into(),
                    found: "None (Buffer not initialized)".into(),
                });
            }
        }

        if self.instance_map.is_none() {
            self.instance_map = Some(Arc::new(
                Image::new(size, vec![0u32; pixel_count]).map_err(|_e| {
                    InternalErrors::FormatMismatch {
                        expected: "Initialized instance buffer".into(),
                        found: "None (Buffer not initialized)".into(),
                    }
                })?,
            ));
        }

        // We get a shared reference from segmentarion and a mut reference from classes
        let segmentation_ref = self.segmentation_map.as_ref().unwrap();
        let instances_mut = self.instance_map.as_mut().map(Arc::make_mut).unwrap();

        Ok((segmentation_ref, instances_mut))
    }

    pub fn get_image_size(&self) -> ImageSize {
        match self.image.as_ref() {
            ImageContainer::F32Gray(image) => image.size(),
            ImageContainer::F32Rgb(image) => image.size(),
            ImageContainer::U32(image) => image.size(),
        }
    }

    pub fn get_image_tile_offset(&self) -> Point2d {
        match self.image.as_ref() {
            ImageContainer::F32Gray(image) => image.tile_offset,
            ImageContainer::F32Rgb(image) => image.tile_offset,
            ImageContainer::U32(image) => image.tile_offset,
        }
    }

    pub fn get_image_plane(&self) -> Option<ImagePlane> {
        match self.image.as_ref() {
            ImageContainer::F32Gray(image) => image.plane,
            ImageContainer::F32Rgb(image) => image.plane,
            ImageContainer::U32(image) => image.plane,
        }
    }

    pub fn does_segmentation_map_exist(&self) -> bool {
        self.segmentation_map.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        F32Gray, F32Rgb, ImageContainer, image::PixelSizes,
        pipeline::pipeline_context::PipelineContext,
    };

    impl PipelineContext {
        pub fn new_from_image_test(input_img: Image<f32, 1>) -> Result<Self, InternalErrors> {
            let image = ImageContainer::F32Gray(ManagedImage {
                data: input_img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            });

            let empty_image = image.clone_empty();
            let size = image.size();
            let pixel_count: usize = size.width * size.height;
            Ok(Self {
                output_path: None,
                scope: Scope::Global,
                role: None,
                kept_image: None,
                shown: None,
                script_debug: None,
                image: Arc::new(image),
                scratch_pad: Arc::new(empty_image),
                segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                instance_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                image_meta: PipelineImageMeta {
                    image_tile_info: crate::ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: size.width,
                        height: size.height,
                    },
                    full_image_width: ImageSize {
                        width: size.width,
                        height: size.height,
                    },
                    is_rgb: false,
                    nr_of_bits: 8,
                    pixel_sizes: PixelSizes {
                        px_size_x: 1.0,
                        px_size_y: 1.0,
                        px_size_z: 1.0,
                    },
                },
            })
        }

        pub fn new_from_image_test_rgb(input_img: Image<f32, 3>) -> Result<Self, InternalErrors> {
            let image = ImageContainer::F32Rgb(ManagedImage {
                data: input_img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            });

            let empty_image = image.clone_empty();
            let size = image.size();
            let pixel_count: usize = size.width * size.height;
            Ok(Self {
                output_path: None,
                scope: Scope::Global,
                role: None,
                kept_image: None,
                shown: None,
                script_debug: None,
                image: Arc::new(image),
                scratch_pad: Arc::new(empty_image),
                segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                instance_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                image_meta: PipelineImageMeta {
                    image_tile_info: crate::ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: size.width,
                        height: size.height,
                    },
                    full_image_width: ImageSize {
                        width: size.width,
                        height: size.height,
                    },
                    is_rgb: false,
                    nr_of_bits: 8,
                    pixel_sizes: PixelSizes {
                        px_size_x: 1.0,
                        px_size_y: 1.0,
                        px_size_z: 1.0,
                    },
                },
            })
        }

        pub fn new_from_u32_image_test(input_img: Image<u32, 1>) -> Result<Self, InternalErrors> {
            let image = ImageContainer::U32(ManagedImage {
                data: input_img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            });

            let empty_image = image.clone_empty();
            let size = image.size();
            let pixel_count: usize = size.width * size.height;
            Ok(Self {
                output_path: None,
                scope: Scope::Global,
                role: None,
                kept_image: None,
                shown: None,
                script_debug: None,
                image: Arc::new(image),
                scratch_pad: Arc::new(empty_image),
                segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                instance_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                image_meta: PipelineImageMeta {
                    image_tile_info: crate::ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: size.width,
                        height: size.height,
                    },
                    full_image_width: ImageSize {
                        width: size.width,
                        height: size.height,
                    },
                    is_rgb: false,
                    nr_of_bits: 8,
                    pixel_sizes: PixelSizes {
                        px_size_x: 1.0,
                        px_size_y: 1.0,
                        px_size_z: 1.0,
                    },
                },
            })
        }

        pub fn new_test<T: ImageTypeMarker>(
            size: crate::image::ImageSize,
        ) -> Result<Self, InternalErrors> {
            let pixel_count: usize = size.width * size.height;
            Ok(Self {
                output_path: Some(PathBuf::default()),
                scope: Scope::Global,
                role: None,
                kept_image: None,
                shown: None,
                script_debug: None,
                image: Arc::new(T::create_container(
                    size,
                    Point2d { x: 0, y: 0 },
                    ImagePlane { z: 0, c: 0, t: 0 },
                )?),
                scratch_pad: Arc::new(T::create_container(
                    size,
                    Point2d { x: 0, y: 0 },
                    ImagePlane { z: 0, c: 0, t: 0 },
                )?),
                segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                instance_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                image_meta: PipelineImageMeta {
                    image_tile_info: crate::ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: size.width,
                        height: size.height,
                    },
                    full_image_width: ImageSize {
                        width: size.width,
                        height: size.height,
                    },
                    is_rgb: false,
                    nr_of_bits: 8,
                    pixel_sizes: PixelSizes {
                        px_size_x: 1.0,
                        px_size_y: 1.0,
                        px_size_z: 1.0,
                    },
                },
            })
        }

        pub fn new_test_with_offset<T: ImageTypeMarker>(
            size: crate::image::ImageSize,
            full_image_size: ImageSize,
            offset: Point2d,
        ) -> Result<Self, InternalErrors> {
            let pixel_count: usize = size.width * size.height;
            Ok(Self {
                output_path: Some(PathBuf::default()),
                scope: Scope::Global,
                role: None,
                kept_image: None,
                shown: None,
                script_debug: None,
                image: Arc::new(T::create_container(
                    size,
                    offset,
                    ImagePlane { z: 0, c: 0, t: 0 },
                )?),
                scratch_pad: Arc::new(T::create_container(
                    size,
                    offset,
                    ImagePlane { z: 0, c: 0, t: 0 },
                )?),
                segmentation_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                instance_map: Some(Arc::new(Image::<u32, 1>::new(
                    size,
                    vec![0u32; pixel_count],
                )?)),
                image_meta: PipelineImageMeta {
                    image_tile_info: crate::ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: size.width,
                        height: size.height,
                    },
                    full_image_width: full_image_size,
                    is_rgb: false,
                    nr_of_bits: 8,
                    pixel_sizes: PixelSizes {
                        px_size_x: 1.0,
                        px_size_y: 1.0,
                        px_size_z: 1.0,
                    },
                },
            })
        }
    }

    impl ImageContainer {
        pub fn new_f32_gray_from_image_test(input_img: Image<f32, 1>) -> ImageContainer {
            ImageContainer::F32Gray(ManagedImage {
                data: input_img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            })
        }

        pub fn new_f32_rgb_from_image_test(input_img: Image<f32, 3>) -> ImageContainer {
            ImageContainer::F32Rgb(ManagedImage {
                data: input_img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            })
        }
    }

    fn test_image_meta(size: ImageSize) -> PipelineImageMeta {
        PipelineImageMeta {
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
        }
    }

    #[test]
    fn new_allocates_image_scratch_pad_and_zeroed_maps_of_the_requested_size() {
        let size = ImageSize {
            width: 4,
            height: 3,
        };
        let ctx = PipelineContext::new::<F32Gray>(
            PathBuf::from("/tmp/out"),
            size,
            Point2d { x: 1, y: 2 },
            ImagePlane { z: 0, c: 0, t: 0 },
            test_image_meta(size),
        )
        .unwrap();

        assert_eq!(ctx.output_path, Some(PathBuf::from("/tmp/out")));
        assert!(matches!(ctx.image.as_ref(), ImageContainer::F32Gray(_)));
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Gray(_)
        ));
        assert_eq!(ctx.get_image_size(), size);
        assert_eq!(ctx.get_image_tile_offset(), Point2d { x: 1, y: 2 });

        let segmentation_map = ctx.get_segmentation_map().unwrap();
        assert_eq!(segmentation_map.size(), size);
        assert!(segmentation_map.as_slice().iter().all(|&v| v == 0));

        let instance_map = ctx.get_instance_map().unwrap();
        assert_eq!(instance_map.size(), size);
        assert!(instance_map.as_slice().iter().all(|&v| v == 0));
    }

    #[test]
    fn get_f32_gray_image_and_prep_scratch_replaces_an_incompatible_scratch_pad() {
        let size = ImageSize {
            width: 2,
            height: 2,
        };
        let input_img = Image::<f32, 1>::new(size, vec![1.0, 2.0, 3.0, 4.0]).unwrap();
        let mut ctx = PipelineContext::new_from_image_test(input_img).unwrap();
        // Freshly constructed via `new_from_image_test`, so the scratch pad
        // starts out as an F32Gray clone of the main image (not F32Rgb).
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Gray(_)
        ));

        let (input, scratch) = ctx.get_f32_gray_image_and_prep_scratch::<F32Rgb>().unwrap();
        assert_eq!(input.as_slice(), &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(scratch.data.size(), size);
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Rgb(_)
        ));
    }

    #[test]
    fn get_f32_gray_image_and_prep_scratch_reuses_an_already_compatible_scratch_pad() {
        let size = ImageSize {
            width: 2,
            height: 2,
        };
        let input_img = Image::<f32, 1>::new(size, vec![0.0, 0.0, 0.0, 0.0]).unwrap();
        let mut ctx = PipelineContext::new_from_image_test(input_img).unwrap();

        // First call replaces the scratch pad with an F32Rgb buffer.
        ctx.get_f32_gray_image_and_prep_scratch::<F32Rgb>().unwrap();
        let scratch_pad_ptr_before = Arc::as_ptr(&ctx.scratch_pad);

        // Second call with the same marker/size finds it already compatible,
        // so it must not reallocate.
        ctx.get_f32_gray_image_and_prep_scratch::<F32Rgb>().unwrap();
        assert_eq!(Arc::as_ptr(&ctx.scratch_pad), scratch_pad_ptr_before);
    }

    #[test]
    fn get_scratch_as_f32_gray_replaces_a_mismatched_scratch_and_reuses_a_matching_one() {
        let img = Image::<f32, 3>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 12],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test_rgb(img).unwrap();
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Rgb(_)
        ));

        {
            let gray = ctx.get_scratch_as_f32_gray();
            assert_eq!(gray.as_slice(), &[0.0, 0.0, 0.0, 0.0]);
        }
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Gray(_)
        ));

        let scratch_pad_ptr_before = Arc::as_ptr(&ctx.scratch_pad);
        ctx.get_scratch_as_f32_gray();
        assert_eq!(Arc::as_ptr(&ctx.scratch_pad), scratch_pad_ptr_before);
    }

    #[test]
    fn get_scratch_as_f32_rgb_replaces_a_mismatched_scratch_and_reuses_a_matching_one() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Gray(_)
        ));

        {
            let rgb = ctx.get_scratch_as_f32_rgb();
            assert_eq!(rgb.as_slice(), &[0.0; 4 * 3]);
        }
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Rgb(_)
        ));

        let scratch_pad_ptr_before = Arc::as_ptr(&ctx.scratch_pad);
        ctx.get_scratch_as_f32_rgb();
        assert_eq!(Arc::as_ptr(&ctx.scratch_pad), scratch_pad_ptr_before);
    }

    #[test]
    fn get_scratch_as_u32_replaces_a_mismatched_scratch_and_reuses_a_matching_one() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        assert!(matches!(
            ctx.scratch_pad.as_ref(),
            ImageContainer::F32Gray(_)
        ));

        {
            let u32_scratch = ctx.get_scratch_as_u32();
            assert_eq!(u32_scratch.as_slice(), &[0u32, 0, 0, 0]);
        }
        assert!(matches!(ctx.scratch_pad.as_ref(), ImageContainer::U32(_)));

        let scratch_pad_ptr_before = Arc::as_ptr(&ctx.scratch_pad);
        ctx.get_scratch_as_u32();
        assert_eq!(Arc::as_ptr(&ctx.scratch_pad), scratch_pad_ptr_before);
    }

    #[test]
    fn prepare_segmentation_map_creates_a_zeroed_map_only_when_none_exists() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        ctx.segmentation_map = None;

        ctx.prepare_segmentation_map().unwrap();
        let segmentation_map = ctx.segmentation_map.as_ref().unwrap();
        assert_eq!(
            segmentation_map.size(),
            ImageSize {
                width: 2,
                height: 2
            }
        );
        assert!(segmentation_map.as_slice().iter().all(|&v| v == 0));
    }

    #[test]
    fn get_f32_gray_segmentation_and_instances_mut_lazily_creates_missing_maps() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![5.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        ctx.segmentation_map = None;
        ctx.instance_map = None;

        let (image, segmentation, instances) =
            ctx.get_f32_gray_segmentation_and_instances_mut().unwrap();
        assert_eq!(image.as_slice(), &[5.0, 5.0, 5.0, 5.0]);
        assert!(segmentation.as_slice().iter().all(|&v| v == 0));
        assert!(instances.as_slice().iter().all(|&v| v == 0));

        assert!(ctx.segmentation_map.is_some());
        assert!(ctx.instance_map.is_some());
    }

    #[test]
    fn get_f32_gray_segmentation_and_instances_mut_fails_for_a_non_gray_image() {
        let img = Image::<f32, 3>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 12],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test_rgb(img).unwrap();

        let result = ctx.get_f32_gray_segmentation_and_instances_mut();
        assert!(matches!(result, Err(InternalErrors::FormatMismatch { .. })));
    }

    // ---- the wrong image type gives an error, never a panic ----

    fn size(w: usize, h: usize) -> ImageSize {
        ImageSize {
            width: w,
            height: h,
        }
    }

    fn rgb_ctx() -> PipelineContext {
        PipelineContext::new_from_image_test_rgb(
            Image::<f32, 3>::new(size(2, 1), vec![0.5; 6]).unwrap(),
        )
        .unwrap()
    }

    fn gray_ctx() -> PipelineContext {
        PipelineContext::new_from_image_test(
            Image::<f32, 1>::new(size(2, 1), vec![0.5; 2]).unwrap(),
        )
        .unwrap()
    }

    fn label_ctx() -> PipelineContext {
        PipelineContext::new_from_u32_image_test(
            Image::<u32, 1>::new(size(2, 1), vec![1, 2]).unwrap(),
        )
        .unwrap()
    }

    fn is_format_mismatch<T>(result: Result<T, InternalErrors>) -> bool {
        matches!(result, Err(InternalErrors::FormatMismatch { .. }))
    }

    #[test]
    fn gray_accessors_reject_an_rgb_image() {
        assert!(is_format_mismatch(rgb_ctx().get_f32_gray_image()));
        assert!(is_format_mismatch(rgb_ctx().get_f32_gray_image_mut()));
        assert!(is_format_mismatch(rgb_ctx().get_gray_img_gray_buf()));
        assert!(is_format_mismatch(
            rgb_ctx().get_f32_gray_and_segmentation_mask_mut()
        ));
        assert!(is_format_mismatch(
            rgb_ctx().get_f32_gray_image_and_prep_scratch::<F32Gray>()
        ));
    }

    #[test]
    fn the_rgb_accessor_rejects_a_gray_image() {
        assert!(is_format_mismatch(gray_ctx().get_rgb_img_rgb_buf()));
    }

    #[test]
    fn an_rgb_image_gets_an_rgb_scratchpad_whatever_the_scratchpad_held_before() {
        // E.g. an earlier step left a gray buffer in the scratchpad.
        let mut ctx = rgb_ctx();
        ctx.prepare_f32_gray_scratch().unwrap();
        let (image, scratch) = ctx
            .get_rgb_img_rgb_buf()
            .expect("the RGB scratchpad must be allocated for all three channels");
        assert_eq!(scratch.size(), image.size());
        assert_eq!(scratch.as_slice().len(), 2 * 1 * 3);
    }

    #[test]
    fn a_label_image_in_the_scratchpad_cannot_become_the_image() {
        let mut ctx = gray_ctx();
        ctx.scratch_pad = Arc::new(ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(size(2, 1), vec![0, 0]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));
        assert!(is_format_mismatch(ctx.swap()));
    }

    #[test]
    fn a_swapped_out_image_used_nowhere_else_is_kept_as_the_scratchpad() {
        let mut ctx = gray_ctx();
        ctx.image = Arc::new((*ctx.image).clone());
        let unshared = Arc::as_ptr(&ctx.image);
        ctx.swap().unwrap();
        assert_eq!(Arc::as_ptr(&ctx.scratch_pad), unshared, "no new buffer");
    }

    #[test]
    fn swapping_segmentations_needs_a_label_scratchpad() {
        let mut ctx = gray_ctx();
        ctx.prepare_segmentation_map().unwrap();
        // The scratchpad holds a gray image, not labels.
        ctx.prepare_f32_gray_scratch().unwrap();
        assert!(is_format_mismatch(ctx.swap_scratch_with_segmentations()));
    }

    #[test]
    fn a_missing_segmentation_map_is_reported() {
        let mut ctx = gray_ctx();
        ctx.segmentation_map = None;
        assert!(is_format_mismatch(ctx.get_segmentation_map()));
        assert!(!ctx.does_segmentation_map_exist());
    }

    #[test]
    fn size_offset_and_plane_are_read_from_every_image_type() {
        let plane = Some(ImagePlane { z: 1, c: 2, t: 3 });
        let offset = Point2d { x: 5, y: 6 };
        let images = [
            ImageContainer::F32Gray(ManagedImage {
                data: Image::<f32, 1>::new(size(2, 1), vec![0.0; 2]).unwrap(),
                tile_offset: offset,
                plane,
                dimensionality: ImageDimensionality::Planar,
            }),
            ImageContainer::F32Rgb(ManagedImage {
                data: Image::<f32, 3>::new(size(2, 1), vec![0.0; 6]).unwrap(),
                tile_offset: offset,
                plane,
                dimensionality: ImageDimensionality::Planar,
            }),
            ImageContainer::U32(ManagedImage {
                data: Image::<u32, 1>::new(size(2, 1), vec![0; 2]).unwrap(),
                tile_offset: offset,
                plane,
                dimensionality: ImageDimensionality::Planar,
            }),
        ];
        for image in images {
            let mut ctx = gray_ctx();
            ctx.image = Arc::new(image);
            assert_eq!(ctx.get_image_size(), size(2, 1));
            assert_eq!(ctx.get_image_tile_offset(), offset);
            assert_eq!(ctx.get_image_plane(), plane);
        }
    }

    #[test]
    fn get_segmentation_and_instances_mut_creates_a_segmentation_map_when_requested() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        ctx.segmentation_map = None;
        ctx.instance_map = None;

        let (segmentation, instances) = ctx.get_segmentation_and_instances_mut(true).unwrap();
        assert!(segmentation.as_slice().iter().all(|&v| v == 0));
        assert!(instances.as_slice().iter().all(|&v| v == 0));
    }

    #[test]
    fn get_segmentation_and_instances_mut_errors_when_segmentation_missing_and_not_allowed_to_create()
     {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        ctx.segmentation_map = None;

        let result = ctx.get_segmentation_and_instances_mut(false);
        assert!(matches!(result, Err(InternalErrors::FormatMismatch { .. })));
    }

    #[test]
    fn does_segmentation_map_exist_reflects_presence_of_the_segmentation_buffer() {
        let img = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(img).unwrap();
        assert!(ctx.does_segmentation_map_exist());

        ctx.segmentation_map = None;
        assert!(!ctx.does_segmentation_map_exist());
    }

    #[test]
    fn the_scratch_pad_follows_a_loaded_image_of_another_size() {
        let tile = crate::ImageTile {
            offset_x: 0,
            offset_y: 0,
            width: 4,
            height: 3,
        };
        let mut ctx = PipelineContext::without_image(
            PathBuf::default(),
            PipelineImageMeta {
                image_tile_info: tile,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            ctx.segmentation_map.as_ref().unwrap().size(),
            ImageSize {
                width: 4,
                height: 3
            },
            "the maps have the tile's size already"
        );
        // What a Load step does: a tile-sized image replaces the placeholder.
        ctx.image = Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::new(
                ImageSize {
                    width: 4,
                    height: 3,
                },
                vec![1.0; 12],
            )
            .unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));
        ctx.prepare_scratch_matching_image().unwrap();
        assert_eq!(ctx.scratch_pad.size(), ctx.image.size());
    }

    /// A gray image without plane information can't get a matching
    /// scratch pad (it would carry no plane): an error saying so.
    #[test]
    fn preparing_a_scratch_pad_for_an_image_without_a_plane_is_refused() {
        let mut ctx = gray_ctx();
        let ImageContainer::F32Gray(image) = Arc::make_mut(&mut ctx.image) else {
            unreachable!()
        };
        image.plane = None;
        let result = ctx.get_f32_gray_image_and_prep_scratch::<F32Gray>();
        assert!(
            matches!(&result, Err(InternalErrors::Generic(msg)) if msg == "Image has no plane information!"),
            "{:?}",
            result.err()
        );
    }

    /// The label scratch pad for the segmentation is made the image's size
    /// when it has another one, and kept when it fits already.
    #[test]
    fn the_label_scratch_pad_follows_the_image_size() {
        let mut ctx = gray_ctx();
        // A label scratch pad of another size (3 x 3, the image is 2 x 1).
        ctx.scratch_pad = Arc::new(ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(size(3, 3), vec![7; 9]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));
        let (segmentation, scratch) = ctx.get_segmentation_map_u32_buf().unwrap();
        assert_eq!(segmentation.size(), size(2, 1));
        assert_eq!(scratch.size(), size(2, 1));
        assert_eq!(scratch.as_slice(), [0, 0], "a new, zeroed buffer");
        scratch.as_slice_mut()[0] = 5;

        let (_, scratch) = ctx.get_segmentation_map_u32_buf().unwrap();
        assert_eq!(scratch.as_slice(), [5, 0], "the same buffer kept");
    }

    /// A label image needs no float scratch pad: the scratch pad is left as
    /// it was.
    #[test]
    fn a_label_image_leaves_the_scratch_pad_as_it_was() {
        let mut ctx = label_ctx();
        let before = Arc::clone(&ctx.scratch_pad);
        ctx.prepare_scratch_matching_image().unwrap();
        assert!(Arc::ptr_eq(&before, &ctx.scratch_pad));
    }

    /// A gray image without a segmentation map gets a zeroed one of its
    /// size.
    #[test]
    fn the_gray_image_and_its_segmentation_create_a_missing_map() {
        let mut ctx = gray_ctx();
        ctx.segmentation_map = None;
        let (image, segmentation) = ctx.get_f32_gray_and_segmentation_mask_mut().unwrap();
        assert_eq!(image.as_slice(), [0.5, 0.5]);
        assert_eq!(segmentation.size(), size(2, 1));
        assert_eq!(segmentation.as_slice(), [0, 0]);
        assert!(ctx.does_segmentation_map_exist());
    }
}
