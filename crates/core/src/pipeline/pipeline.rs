//! # pipeline
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::ImageSize;
use crate::pipeline::pipeline_cache::KeptImage;
use crate::pipeline::scope::Scope;
use crate::{
    ImageTile, ManagedImage,
    algos::ImageAlgorithm,
    image::{ImageContainer, PixelSizes},
    pipeline::{
        pipeline_cache::{CacheAddress, GlobalPipelineCache},
        pipeline_context::PipelineContext,
    },
};
use evanalyzer_cfg::core_types::{
    ImageAddress, InternalErrors, MemoryId, ObjectClass, ObjectId, PipelineId, SegmentationClass,
    StepId,
};
use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
use log::info;
use std::sync::Arc;
use std::{path::PathBuf, time::Instant};

/// What a pixel classifier step predicted for one tile, for the prediction
/// overlay: per pixel the class (an index into `classes`) and how probable
/// it is (0..=255 for 0..=100 %). One byte each, so a 512² tile is 512 KB.
/// Made only when the run asks for it (`run_commands`' `prediction_step`).
#[derive(Clone, Debug, PartialEq)]
pub struct PredictionCapture {
    pub width: usize,
    pub height: usize,
    /// The model's classes, in its own order.
    pub classes: Vec<PredictedClass>,
    pub class_of_pixel: Vec<u8>,
    pub probability: Vec<u8>,
}

/// A class a pixel classifier predicts, and the project class its pixels
/// go to (`SegmentationClass::BACKGROUND` when the step maps it nowhere).
#[derive(Clone, Debug, PartialEq)]
pub struct PredictedClass {
    pub name: String,
    pub segmentation_class: SegmentationClass,
}

/// What an AI object classifier step predicted for each object it scored,
/// for the prediction overlay: the class (an index into `classes`) and how
/// probable it is (0..=255 for 0..=100 %). Made only when the run asks for
/// it, like [`PredictionCapture`].
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectPredictionCapture {
    /// The model's classes, in its own order.
    pub classes: Vec<PredictedObjectClass>,
    /// Each scored object: (its id, class index, probability).
    pub objects: Vec<(ObjectId, u8, u8)>,
}

/// A class an object classifier predicts, and the project class its
/// objects get (`ObjectClass::Unset` when the step maps it nowhere).
#[derive(Clone, Debug, PartialEq)]
pub struct PredictedObjectClass {
    pub name: String,
    pub object_class: ObjectClass,
}

/// Whether the running step should capture its prediction - set by the
/// pipeline (see [`PipelineContext::prediction`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PredictionRequest {
    #[default]
    None,
    /// The run wants this step's prediction.
    Asked,
    /// The step's answer - a pixel classifier's.
    Captured(PredictionCapture),
    /// An object classifier's.
    CapturedObjects(ObjectPredictionCapture),
}

/// The buffers captured at a breakpoint, all from the same pipeline step so
/// the UI can switch between views instantly with no pipeline re-run.
#[derive(Clone)]
pub struct BreakpointCapture {
    pub image: Arc<ImageContainer>,
    /// `None` if this pipeline step runs before segmentation (e.g. before
    /// `Threshold`).
    pub segmentation: Option<Arc<ImageContainer>>,
    /// `None` if this pipeline step runs before instance labeling (e.g.
    /// before `ConnectedComponents`/`Watershed`).
    pub instances: Option<Arc<ImageContainer>>,
}

pub struct PipelineResult {
    pub image: Arc<ImageContainer>,
    pub cache: GlobalPipelineCache,
    /// True when the pipeline stopped early due to a Stop breakpoint.
    pub breakpoint_hit: bool,
    /// Populated when a Stop or Snapshot breakpoint was reached: the image
    /// plus segmentation/instance maps captured at that step.
    pub breakpoint_capture: Option<BreakpointCapture>,
    /// The prediction of `run_commands`' `prediction_step`, when it ran -
    /// a pixel classifier's.
    pub prediction_capture: Option<PredictionCapture>,
    /// An object classifier's.
    pub object_prediction: Option<ObjectPredictionCapture>,
}

pub struct CorePipelineSettings {
    pub(crate) start_image: ImageAddress,
}

#[derive(Clone)]
pub struct PipelineImageMeta {
    /// Tile information of the image
    pub image_tile_info: ImageTile,
    /// The size of the original image (not the tile)
    pub full_image_width: ImageSize,
    /// True if this is a RGB image
    pub is_rgb: bool,
    /// Image bit depth: 8, 16, 32
    pub nr_of_bits: u16,
    /// Sizes of the image pixels in nm
    pub pixel_sizes: PixelSizes,
}

pub struct Pipeline {
    pub id: PipelineId,
    pub dependencies: Vec<PipelineId>,
    pub settings: CorePipelineSettings,
    /// The commands, each paired with the id of the project step it came
    /// from (see `add_step`) - what a breakpoint targets, so it resolves
    /// correctly although `Tile` and `WholeImage` commands are split into
    /// two separately-run lists - and with where it runs (see [`StepPlace`]).
    pub commands: Vec<(StepId, StepPlace, Box<dyn ImageAlgorithm>)>,
}

/// Where a command of a pipeline runs: in which scope and in which role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepPlace {
    /// A module instance's scope, or `Global`.
    pub scope: Scope,
    /// The category the command works as at its place (see
    /// `crate::pipeline::step_roles`) - `None` for a command that
    /// isn't a project step (e.g. `TileMerge`).
    pub role: Option<CommandCategory>,
    /// The image the tile pass kept for this whole-image command
    /// (`ImageAlgorithm::kept_image`) - `None` for every other command.
    pub kept: Option<KeptImage>,
}

impl StepPlace {
    /// The global scope, no role: a command that isn't a project step.
    pub const GLOBAL: StepPlace = StepPlace {
        scope: Scope::Global,
        role: None,
        kept: None,
    };
}

/// Pipeline execution pipeline implementation
///
/// # Returns
///
/// - `Self` - Describe the return value.
///
/// # Examples
///
/// ```
/// use crate::...;
///
/// let _ = new();
/// ```
impl Pipeline {
    pub fn new(id: PipelineId, settings: CorePipelineSettings) -> Self {
        Self {
            id,
            dependencies: Vec::new(),
            settings,
            commands: Vec::new(),
        }
    }

    /// Adds the command of project step `id`, running at `place`, to the
    /// end of the pipeline.
    pub fn add_step(&mut self, id: StepId, place: StepPlace, command: Box<dyn ImageAlgorithm>) {
        self.commands.push((id, place, command));
    }

    /// Adds a command that isn't a project step (e.g. `TileMerge`), so no
    /// breakpoint can target it. It runs in the global scope, without a role.
    pub fn add_command(&mut self, command: Box<dyn ImageAlgorithm>) {
        self.add_step(StepId::UNASSIGNED, StepPlace::GLOBAL, command);
    }

    // Add dependency
    pub fn add_dependency(&mut self, pipeline_id: PipelineId) {
        if !self.dependencies.contains(&pipeline_id) {
            self.dependencies.push(pipeline_id);
        }
    }

    /// Says which start image is missing - and what to do about it - when
    /// the pipeline's image isn't available.
    fn missing_start_image_message(&self) -> String {
        match self.settings.start_image {
            ImageAddress::Channel(channel) => format!(
                "pipeline {} reads image channel {channel}, which this image doesn't have \
                 (or which could not be read) - check the pipeline's image source",
                self.id
            ),
            ImageAddress::Memory(slot) => format!(
                "pipeline {} starts from shared memory slot {}, which no earlier pipeline \
                 stored - add an Image Cache step storing to that shared slot to a pipeline \
                 above it",
                self.id,
                match slot {
                    MemoryId::PipelineContext(n)
                    | MemoryId::ProjectCache(n)
                    | MemoryId::ModuleContext(n) => n,
                }
            ),
            ImageAddress::Scratchpad | ImageAddress::None => {
                format!("pipeline {}: its start image is not available", self.id)
            }
        }
    }

    /// Execute this pipeline's per-tile (`ExecutionScope::Tile`) commands.
    ///
    /// Called once per tile, before tile-merge has reconciled the image's
    /// full object set - `ExecutionScope::WholeImage` commands never run
    /// here, see `run_whole_image`.
    ///
    /// `breakpoint_step` is the id of the step (see `add_step`) at which to
    /// act; the id of a `WholeImage` command never matches here. `snapshot_mode`:
    ///   - `false` (Stop) — stop execution at that step and return early.
    ///   - `true`  (Snapshot) — capture the buffers at that step, then
    ///     continue to completion; the capture is returned in
    ///     `breakpoint_capture`.
    ///
    /// `prediction_step`: the step (a pixel classifier) whose prediction the
    /// run wants for the prediction overlay - returned in
    /// `prediction_capture`. Independent of the breakpoint.
    pub fn run_commands(
        &self,
        output_path: PathBuf,
        tile: Option<ImageTile>,
        mut cache: GlobalPipelineCache,
        breakpoint_step: Option<StepId>,
        snapshot_mode: bool,
        prediction_step: Option<StepId>,
    ) -> Result<PipelineResult, InternalErrors> {
        let tile = match tile {
            Some(data) => data,
            // No explicit tile means this is a whole-image-scoped run.
            // No buffer is needed, since this is only called by the post process commands
            // which only contains object commands
            None => ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: 1,
                height: 1,
            },
        };

        let image_meta = PipelineImageMeta {
            image_tile_info: tile,
            full_image_width: cache.image_meta.full_image_width,
            is_rgb: cache.image_meta.is_rgb,
            nr_of_bits: cache.image_meta.nr_of_bits,
            pixel_sizes: cache.image_meta.pixel_sizes.clone(),
        };
        let cache_idx: CacheAddress = match self.settings.start_image {
            ImageAddress::Scratchpad => CacheAddress::Scratchpad,
            // A pipeline's own slots are empty when it starts: a start from a
            // memory slot reads the shared one an earlier pipeline stored.
            // (Projects saved before chose `PipelineContext` here.)
            ImageAddress::Memory(
                MemoryId::PipelineContext(slot) | MemoryId::ProjectCache(slot),
            ) => CacheAddress::Memory(MemoryId::ProjectCache(slot)),
            // A pipeline's start isn't inside a module.
            ImageAddress::Memory(memory_id) => CacheAddress::memory(memory_id, Scope::Global)?,
            ImageAddress::Channel(channel_idx) => CacheAddress::Channel((channel_idx, tile)),
            // No start image: the first step loads one (checked when the
            // job is built).
            ImageAddress::None => CacheAddress::Scratchpad,
        };
        let mut ctx = if self.settings.start_image == ImageAddress::None {
            PipelineContext::without_image(output_path, image_meta)?
        } else {
            let Some(initial_image) = cache.get_image_from_cache(&cache_idx, tile) else {
                return Err(InternalErrors::CacheMiss(
                    self.missing_start_image_message(),
                ));
            };
            PipelineContext::new_from_image(output_path, image_meta, initial_image)?
        };
        let start = Instant::now();
        let mut breakpoint_capture: Option<BreakpointCapture> = None;
        let mut prediction_capture: Option<PredictionCapture> = None;
        let mut object_prediction: Option<ObjectPredictionCapture> = None;

        for (step_id, place, command) in &self.commands {
            let step_id = *step_id;
            ctx.scope = place.scope;
            ctx.role = place.role;
            ctx.kept_image = place.kept;
            let wants_prediction =
                step_id != StepId::UNASSIGNED && prediction_step == Some(step_id);
            if wants_prediction {
                ctx.prediction = PredictionRequest::Asked;
            }
            let step_start = Instant::now();
            // Which step failed: front ends point at it.
            command
                .run(&mut ctx, &mut cache)
                .map_err(|e| e.in_step(self.id, step_id))?;
            if wants_prediction {
                match std::mem::take(&mut ctx.prediction) {
                    PredictionRequest::Captured(capture) => prediction_capture = Some(capture),
                    PredictionRequest::CapturedObjects(capture) => {
                        object_prediction = Some(capture)
                    }
                    _ => {}
                }
            }
            ctx.prediction = PredictionRequest::None;
            let duration = step_start.elapsed();
            log::debug!("Executed {} in {:?}", command.name(), duration);

            // Only capture at the exact breakpoint step - `breakpoint_step`
            // is `None` whenever no breakpoint is set, so this never runs
            // (and never clones segmentation/instance buffers) for a normal
            // run. Comparing against the command's step id (not its
            // position in `commands`) is what lets a breakpoint resolve
            // correctly regardless of which scope's list it's run through.
            if step_id != StepId::UNASSIGNED && breakpoint_step == Some(step_id) {
                let capture = BreakpointCapture {
                    image: ctx.image.clone(),
                    segmentation: ctx.segmentation_map.as_ref().map(|s| {
                        Arc::new(ImageContainer::U32(ManagedImage {
                            data: s.clone(),
                            tile_offset: ctx.image.tile_offset(),
                            plane: ctx.image.plane(),
                            dimensionality: ctx.image.dimensionality(),
                        }))
                    }),
                    instances: ctx.instance_map.as_ref().map(|i| {
                        Arc::new(ImageContainer::U32(ManagedImage {
                            data: i.clone(),
                            tile_offset: ctx.image.tile_offset(),
                            plane: ctx.image.plane(),
                            dimensionality: ctx.image.dimensionality(),
                        }))
                    }),
                };
                if snapshot_mode {
                    // Snapshot: capture but continue running.
                    breakpoint_capture = Some(capture);
                } else {
                    // Stop: return immediately with the intermediate image.
                    cache.clear_pipeline_context();
                    info!(
                        "Breakpoint (stop) at step {} of pipeline {} in {:?}",
                        step_id,
                        self.id,
                        start.elapsed()
                    );
                    return Ok(PipelineResult {
                        image: ctx.image,
                        cache,
                        breakpoint_hit: true,
                        breakpoint_capture: Some(capture),
                        prediction_capture,
                        object_prediction,
                    });
                }
            }
        }

        cache.clear_pipeline_context();
        log::debug!(
            "Executed pipeline steps {} in {:?}",
            self.id,
            start.elapsed()
        );
        Ok(PipelineResult {
            image: ctx.image,
            cache,
            breakpoint_hit: false,
            breakpoint_capture,
            prediction_capture,
            object_prediction,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ImageDimensionality;
    use crate::algos::ExecutionScope;
    use crate::image::Point2d;
    use crate::image::{Image, ImageSize};
    use crate::{
        ManagedImage, Object,
        algos::{ExtractObjects, Voronoi},
        pipeline::pipeline_cache::GlobalImageMeta,
    };
    use evanalyzer_cfg::core_types::{CitationMetadata, ImageAddress, ObjectClass, SizeUnits};

    /// Test-only stand-in for real segmentation (Threshold + ConnectedComponents):
    /// stamps one rectangular object - at tile-local coordinates - directly into
    /// `ctx.segmentation_map`/`ctx.instance_map`, so the test can focus on whether
    /// the *tile-awareness* of downstream steps (ExtractObjects, Voronoi) holds, not on
    /// thresholding behaviour.
    struct FakeSegmenter {
        rect: [usize; 4], // [x_min, y_min, x_max, y_max], tile-local, inclusive
    }

    impl ImageAlgorithm for FakeSegmenter {
        fn execute(
            &self,
            ctx: &mut PipelineContext,
            _cache: &mut GlobalPipelineCache,
        ) -> Result<(), InternalErrors> {
            let size = ctx.get_image_size();
            let (w, h) = (size.width, size.height);
            let mut seg = vec![0u32; w * h];
            let mut inst = vec![0u32; w * h];
            let [x_min, y_min, x_max, y_max] = self.rect;
            for y in y_min..=y_max {
                for x in x_min..=x_max {
                    seg[y * w + x] = 1;
                    inst[y * w + x] = 1;
                }
            }
            ctx.segmentation_map = Some(Image::<u32, 1>::new(size, seg).unwrap());
            ctx.instance_map = Some(Image::<u32, 1>::new(size, inst).unwrap());
            Ok(())
        }

        fn name(&self) -> &'static str {
            "FakeSegmenter"
        }

        fn cite(&self) -> Vec<&'static CitationMetadata> {
            Vec::new()
        }

        fn execution_scope(&self) -> ExecutionScope {
            ExecutionScope::Tile
        }
    }

    /// Runs stage 1 (`FakeSegmenter` + `ExtractObjects`, both `Tile`-scoped)
    /// independently for each `(tile_offset, tile_size, object_rect)` tile via
    /// `run_tile` - exactly as `JobExecutor` runs a tile's first pipeline -
    /// then combines every tile's extracted objects into one whole-image
    /// cache and runs stage 2 (`Voronoi`, `WholeImage`-scoped) exactly once
    /// via `run_whole_image`, simulating `JobExecutor` running it once per
    /// image, after tile-merge, rather than once per tile.
    fn run_pipeline_across_tiles(
        full_w: usize,
        full_h: usize,
        tiles: &[((usize, usize), (usize, usize), [usize; 4])],
    ) -> GlobalPipelineCache {
        let mut whole_image_cache = GlobalPipelineCache {
            image_meta: GlobalImageMeta {
                full_image_width: ImageSize {
                    width: full_w,
                    height: full_h,
                },
                is_rgb: false,
                nr_of_bits: 8,
                pixel_sizes: crate::image::PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            },
            ..Default::default()
        };

        for &(tile_offset, tile_size, object_rect) in tiles {
            let meta = GlobalImageMeta {
                full_image_width: ImageSize {
                    width: full_w,
                    height: full_h,
                },
                is_rgb: false,
                nr_of_bits: 8,
                pixel_sizes: crate::image::PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            };

            let mut cache = GlobalPipelineCache {
                image_meta: meta,
                ..Default::default()
            };
            let channel = Image::<f32, 1>::new(
                ImageSize {
                    width: tile_size.0,
                    height: tile_size.1,
                },
                vec![2.0f32; tile_size.0 * tile_size.1],
            )
            .unwrap();
            cache.add_to_channel_cache(
                std::sync::Arc::new(ImageContainer::F32Gray(ManagedImage {
                    data: channel,
                    tile_offset: Point2d {
                        x: tile_offset.0,
                        y: tile_offset.1,
                    },
                    plane: None,
                    dimensionality: ImageDimensionality::Planar,
                })),
                0,
                crate::ImageTile {
                    offset_x: tile_offset.0,
                    offset_y: tile_offset.1,
                    width: tile_size.0,
                    height: tile_size.1,
                },
            );

            let mut stage1 = Pipeline::new(
                PipelineId(1),
                CorePipelineSettings {
                    start_image: ImageAddress::Channel(0),
                },
            );
            stage1.add_command(Box::new(FakeSegmenter { rect: object_rect }));
            stage1.add_command(Box::new(ExtractObjects {
                max_objects_before_fail: 100_000,
                class_mapping: vec![],
            }));
            let result = stage1
                .run_commands(
                    PathBuf::default(),
                    Some(crate::ImageTile {
                        offset_x: tile_offset.0,
                        offset_y: tile_offset.1,
                        width: tile_size.0,
                        height: tile_size.1,
                    }),
                    cache,
                    None,
                    false,
                    None,
                )
                .expect("tile stage must not fail");

            // Stand-in for tile-merge: union every tile's objects into one
            // whole-image object set. Real `JobExecutor` also reconciles
            // edge-touching fragments here (`merge_pending_fragments`), but
            // these test objects never touch their tile's edge, so a plain
            // union already matches what tile-merge would hand onward.
            whole_image_cache
                .object_cache
                .extend(result.cache.object_cache);
        }

        // Stage 2: Voronoi, sourced from Scratchpad - the recommended setup
        // for a pure object-manipulation step with no pixel input of its
        // own - run exactly once against every tile's combined objects, not
        // once per tile.
        let mut stage2 = Pipeline::new(
            PipelineId(2),
            CorePipelineSettings {
                start_image: ImageAddress::Scratchpad,
            },
        );
        stage2.add_command(Box::new(Voronoi {
            centers: ObjectClass::Global(1),
            center_filter_classes: vec![],
            mask: ObjectClass::Unset,
            mask_filter_classes: vec![],
            output_class: ObjectClass::Global(99),
            unit: SizeUnits::Pixels,
            max_radius: 0.0,
            exclude_areas_at_the_edges: false,
            exclude_areas_with_no_center: false,
        }));
        let result = stage2
            .run_commands(
                PathBuf::default(),
                None,
                whole_image_cache,
                None,
                false,
                None,
            )
            .expect("whole-image stage must not fail");

        result.cache
    }

    #[test]
    fn voronoi_regions_are_computed_once_across_the_whole_image_not_per_tile() {
        // Regression test for the whole bug class: a per-tile algorithm computing
        // pixel coordinates from the *full* image instead of the *current tile*
        // silently corrupts results (or, once intensity sampling reads from the
        // tile-local channel buffer, panics outright) for any image split into more
        // than one tile. Two seed objects placed symmetrically around the tile
        // boundary drive the real ExtractObjects -> Voronoi pipeline chain,
        // exactly as JobExecutor does: `ExtractObjects` per tile, `Voronoi` once
        // for the whole image after both tiles' objects are combined - so each
        // region is bounded by the *other* seed, not by its own tile's edge.
        let full_w = 40;
        let full_h = 20;
        let tile_size = (20, 20);

        let cache = run_pipeline_across_tiles(
            full_w,
            full_h,
            &[
                ((0, 0), tile_size, [8, 8, 11, 11]),
                ((20, 0), tile_size, [8, 8, 11, 11]),
            ],
        );

        let mut regions: Vec<&Object> = cache
            .object_cache
            .values()
            .filter(|r| r.is_of(&ObjectClass::Global(99), Scope::Global))
            .collect();
        regions.sort_by_key(|r| r.bbox[0]);
        assert_eq!(
            regions.len(),
            2,
            "one Voronoi region per seed, computed together over the whole image"
        );

        // The two seeds sit at absolute x-centers 9.5 and 29.5 - symmetric
        // around the tile boundary at x=20 - so a correct whole-image
        // tessellation splits the canvas into two equal halves at that
        // midline, each seed's region bounded by the *other* seed rather
        // than by its own tile's edge.
        let total_area: usize = regions.iter().map(|r| r.area).sum();
        assert_eq!(
            total_area,
            full_w * full_h,
            "the two regions must tile the whole image with no gaps or overlap"
        );
        assert_eq!(regions[0].bbox, [0, 0, 19, 19]);
        assert_eq!(regions[1].bbox, [20, 0, 39, 19]);
    }

    fn default_image_meta(size: ImageSize) -> GlobalImageMeta {
        GlobalImageMeta {
            full_image_width: size,
            is_rgb: false,
            nr_of_bits: 8,
            pixel_sizes: crate::image::PixelSizes {
                px_size_x: 1.0,
                px_size_y: 1.0,
                px_size_z: 1.0,
            },
        }
    }

    /// Mutates a single pixel in place via [`PipelineContext::get_f32_gray_image_mut`],
    /// the copy-on-write boundary. Used to test that boundary directly rather
    /// than through a full algorithm's math.
    struct SetFirstPixel {
        value: f32,
    }

    impl ImageAlgorithm for SetFirstPixel {
        fn execute(
            &self,
            ctx: &mut PipelineContext,
            _cache: &mut GlobalPipelineCache,
        ) -> Result<(), InternalErrors> {
            let img = ctx.get_f32_gray_image_mut()?;
            img.as_slice_mut()[0] = self.value;
            Ok(())
        }

        fn name(&self) -> &'static str {
            "SetFirstPixel"
        }

        fn cite(&self) -> Vec<&'static CitationMetadata> {
            Vec::new()
        }

        fn execution_scope(&self) -> ExecutionScope {
            ExecutionScope::Tile
        }
    }

    /// Answers a prediction request with a capture marked by `marker` (its
    /// width) - a stand-in for the pixel classifier.
    struct FakePredictor {
        marker: usize,
    }

    impl ImageAlgorithm for FakePredictor {
        fn execute(
            &self,
            ctx: &mut PipelineContext,
            _cache: &mut GlobalPipelineCache,
        ) -> Result<(), InternalErrors> {
            if ctx.prediction == PredictionRequest::Asked {
                ctx.prediction = PredictionRequest::Captured(PredictionCapture {
                    width: self.marker,
                    height: 1,
                    classes: Vec::new(),
                    class_of_pixel: Vec::new(),
                    probability: Vec::new(),
                });
            }
            Ok(())
        }

        fn name(&self) -> &'static str {
            "FakePredictor"
        }

        fn cite(&self) -> Vec<&'static CitationMetadata> {
            Vec::new()
        }

        fn execution_scope(&self) -> ExecutionScope {
            ExecutionScope::Tile
        }
    }

    /// Only the requested step is asked for its prediction, and the run
    /// returns that capture - none without a request.
    #[test]
    fn the_prediction_of_the_requested_step_is_returned() {
        let size = ImageSize {
            width: 2,
            height: 2,
        };
        let mut pipeline = Pipeline::new(
            PipelineId(1),
            CorePipelineSettings {
                start_image: ImageAddress::Channel(0),
            },
        );
        pipeline.add_step(
            StepId(1),
            StepPlace::GLOBAL,
            Box::new(FakePredictor { marker: 1 }),
        );
        pipeline.add_step(
            StepId(2),
            StepPlace::GLOBAL,
            Box::new(FakePredictor { marker: 2 }),
        );
        pipeline.add_step(
            StepId(3),
            StepPlace::GLOBAL,
            Box::new(FakePredictor { marker: 3 }),
        );
        let run = |prediction_step: Option<StepId>| {
            let mut cache = GlobalPipelineCache {
                image_meta: default_image_meta(size),
                ..Default::default()
            };
            let tile = crate::ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            };
            cache.add_to_channel_cache(
                Arc::new(ImageContainer::F32Gray(ManagedImage {
                    data: Image::<f32, 1>::new(size, vec![0.0; 4]).unwrap(),
                    tile_offset: Point2d { x: 0, y: 0 },
                    plane: None,
                    dimensionality: ImageDimensionality::Planar,
                })),
                0,
                tile,
            );
            pipeline
                .run_commands(
                    PathBuf::default(),
                    Some(tile),
                    cache,
                    None,
                    false,
                    prediction_step,
                )
                .unwrap()
                .prediction_capture
        };

        assert_eq!(run(Some(StepId(2))).map(|c| c.width), Some(2));
        assert_eq!(run(None), None);
        assert_eq!(run(Some(StepId(9))), None, "no such step");
    }

    #[test]
    fn read_only_pipeline_shares_the_cached_image_without_cloning() {
        let size = ImageSize {
            width: 4,
            height: 4,
        };
        let channel_image = Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(size, vec![2.0f32; 16]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));

        let mut cache = GlobalPipelineCache {
            image_meta: default_image_meta(size),
            ..Default::default()
        };
        cache.add_to_channel_cache(
            Arc::clone(&channel_image),
            0,
            crate::ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );

        // FakeSegmenter only ever touches segmentation_map/instance_map, never
        // ctx.image - exactly the shape of a real segmentation+measurement
        // pipeline (e.g. Cellpose -> ExtractObjects).
        let mut pipeline = Pipeline::new(
            PipelineId(1),
            CorePipelineSettings {
                start_image: ImageAddress::Channel(0),
            },
        );
        pipeline.add_command(Box::new(FakeSegmenter { rect: [0, 0, 1, 1] }));

        let result = pipeline
            .run_commands(
                PathBuf::default(),
                Some(crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                }),
                cache,
                None,
                false,
                None,
            )
            .expect("run must not fail");

        assert!(
            Arc::ptr_eq(&result.image, &channel_image),
            "a pipeline that never mutates the image must share the cache's Arc, not copy it"
        );
    }

    #[test]
    fn mutating_command_clones_before_writing_leaving_the_cached_image_untouched() {
        let size = ImageSize {
            width: 2,
            height: 2,
        };
        let channel_image = Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(size, vec![1.0f32; 4]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));

        let mut cache = GlobalPipelineCache {
            image_meta: default_image_meta(size),
            ..Default::default()
        };
        cache.add_to_channel_cache(
            Arc::clone(&channel_image),
            0,
            crate::ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );

        let mut pipeline = Pipeline::new(
            PipelineId(1),
            CorePipelineSettings {
                start_image: ImageAddress::Channel(0),
            },
        );
        pipeline.add_command(Box::new(SetFirstPixel { value: 9.0 }));

        let result = pipeline
            .run_commands(
                PathBuf::default(),
                Some(crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                }),
                cache,
                None,
                false,
                None,
            )
            .expect("run must not fail");

        // The pipeline's own output reflects the mutation...
        match result.image.as_ref() {
            ImageContainer::F32Gray(img) => assert_eq!(img.as_slice()[0], 9.0),
            other => panic!("expected F32Gray, got {other:?}"),
        }

        // ...but the cache's original Arc must never observe it: make_mut has
        // to clone before writing, not mutate the shared buffer in place.
        match channel_image.as_ref() {
            ImageContainer::F32Gray(img) => {
                assert_eq!(img.as_slice()[0], 1.0, "cached image must remain unmutated")
            }
            other => panic!("expected F32Gray, got {other:?}"),
        }
        assert!(
            !Arc::ptr_eq(&result.image, &channel_image),
            "mutation must have produced a distinct buffer"
        );
    }

    #[test]
    fn a_type_changing_command_followed_by_a_gray_only_command_runs_through_the_real_pipeline() {
        // Regression test for the scratch-pad-type bug: `ColorFilterCommand`
        // converts F32Rgb -> F32Gray via `ctx.swap()`, which leaves the *old*
        // F32Rgb image sitting in `ctx.scratch_pad`. `EdgeDetectionSobel`
        // (like most filters) assumes `scratch_pad` already matches `image`'s
        // type - that assumption only holds because `run_commands` calls
        // `command.run` (not `command.execute` directly), which prepares
        // `scratch_pad` via `ImageAlgorithm::scratch_is_workspace` /
        // `PipelineContext::prepare_scratch_matching_image` before every step.
        use crate::algos::{ColorFilterCommand, EdgeDetectionSobel, HsvRange};

        let size = ImageSize {
            width: 4,
            height: 4,
        };
        let rgb_image = Arc::new(ImageContainer::F32Rgb(ManagedImage {
            data: Image::<f32, 3>::new(size, vec![0.5f32; 16 * 3]).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));

        let mut cache = GlobalPipelineCache {
            image_meta: GlobalImageMeta {
                is_rgb: true,
                ..default_image_meta(size)
            },
            ..Default::default()
        };
        cache.add_to_channel_cache(
            Arc::clone(&rgb_image),
            0,
            crate::ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );

        let mut pipeline = Pipeline::new(
            PipelineId(1),
            CorePipelineSettings {
                start_image: ImageAddress::Channel(0),
            },
        );
        pipeline.add_command(Box::new(ColorFilterCommand {
            range: HsvRange {
                min_h: 0.0,
                max_h: 360.0,
                min_s: 0.0,
                max_s: 1.0,
                min_v: 0.0,
                max_v: 1.0,
            },
        }));
        pipeline.add_command(Box::new(EdgeDetectionSobel { kernel_size: 3 }));

        let result = pipeline
            .run_commands(
                PathBuf::default(),
                Some(crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                }),
                cache,
                None,
                false,
                None,
            )
            .expect("color_filter followed by sobel must not FormatMismatch on the scratch pad");

        assert!(
            matches!(result.image.as_ref(), ImageContainer::F32Gray(_)),
            "expected F32Gray output, got {:?}",
            result.image
        );
    }
}
