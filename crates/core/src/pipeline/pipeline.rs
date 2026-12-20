//! # pipeline
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_debug::{DebugPlace, DebugStep, Paused, PausedVariable};
use crate::algos::script::script_recorder::RecordedVariable;
use crate::image::ImageSize;
use crate::pipeline::pipeline_cache::KeptImage;
use crate::pipeline::scope::Scope;
use crate::{
    ImageTile,
    algos::ImageAlgorithm,
    image::{Image, ImageContainer, PixelSizes},
    pipeline::{
        pipeline_cache::{CacheAddress, GlobalPipelineCache},
        pipeline_context::{PipelineContext, ShownImage},
    },
};
use evanalyzer_cfg::core_types::BreakPlace;
use evanalyzer_cfg::core_types::{ImageAddress, InternalErrors, MemoryId, PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
use log::info;
use std::sync::Arc;
use std::{path::PathBuf, time::Instant};

/// The buffers captured at a breakpoint, all from the same pipeline step so
/// the UI can switch between views instantly with no pipeline re-run.
#[derive(Clone)]
pub struct BreakpointCapture {
    pub image: Arc<ImageContainer>,
    /// `None` if this pipeline step runs before segmentation (e.g. before
    /// `Threshold`).
    pub segmentation: Option<Arc<Image<u32, 1>>>,
    /// `None` if this pipeline step runs before instance labeling (e.g.
    /// before `ConnectedComponents`/`Watershed`).
    pub instances: Option<Arc<Image<u32, 1>>>,
    /// The images the step's script handed to `show()`, in call
    /// order; empty for every other step.
    pub shown: Vec<ShownImage>,
}

pub struct PipelineResult {
    pub image: Arc<ImageContainer>,
    pub cache: GlobalPipelineCache,
    /// Populated when the preview's Show was reached: the image plus
    /// segmentation/instance maps captured at that step.
    pub breakpoint_capture: Option<BreakpointCapture>,
    /// With breakpoints: what is there after the last command - what a
    /// pause after a whole-image command shows ([`DebugView`]).
    pub end: Option<BreakpointCapture>,
}

/// What a pause after one of a pipeline's whole-image commands shows
/// besides the objects: the breakpoint tile as the tile pass left it (a
/// whole-image command has no image of its own).
#[derive(Clone)]
pub struct DebugView {
    pub capture: BreakpointCapture,
    pub tile: ImageTile,
    /// The channel the pipeline starts from, if it is one.
    pub channel_idx: Option<i32>,
}

/// What a command of a preview with breakpoints does about them
/// - see `Pipeline::debug`.
#[derive(Clone, Debug, Default)]
pub struct CommandDebug {
    /// The places that end after this command, deepest first: the lines of
    /// a Script step, then its step; a module's last inner step before the
    /// module.
    pub ends: Vec<PlaceEnd>,
}

/// A place a breakpoint can be at, ending after a command.
#[derive(Clone, Debug, Default)]
pub struct PlaceEnd {
    /// The step (see `BreakPlace::path`).
    pub path: Vec<StepId>,
    /// A line of the Script step at `path`.
    pub line: Option<LineEnd>,
    /// The preview's Show is here.
    pub show: bool,
    /// Only for the Show: the place goes on with whole-image commands, a
    /// Stop acts after those.
    pub show_only: bool,
}

impl PlaceEnd {
    /// After the step at `path`.
    pub fn step(path: Vec<StepId>, show: bool) -> Self {
        Self {
            path,
            line: None,
            show,
            show_only: false,
        }
    }

    /// How deep the place is: a step inside a module one deeper than the
    /// module, a line one deeper than its step and one more per call.
    fn depth(&self) -> usize {
        self.path.len() + self.line.as_ref().map_or(0, |l| 1 + l.level)
    }

    pub(crate) fn at(&self, pipeline_id: PipelineId) -> DebugPlace<'_> {
        DebugPlace {
            pipeline_id,
            path: &self.path,
            line: self.line.as_ref().map(|l| l.lines),
        }
    }
}

/// A line of a script that called a command.
#[derive(Clone, Debug, Default)]
pub struct LineEnd {
    pub line: u32,
    /// The lines whose breakpoints act here, see [`DebugPlace::line`].
    pub lines: (u32, u32),
    /// How many of the script's functions are around it.
    pub level: usize,
    pub function: String,
    pub variables: Vec<RecordedVariable>,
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
    /// A preview's breakpoints, per command that ends a place
    /// (`StepPlace::debug` indexes it) - empty in an analysis and in a
    /// preview without breakpoints.
    pub debug: Vec<CommandDebug>,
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
    /// Its entry in `Pipeline::debug` - `None` without breakpoints.
    pub debug: Option<u32>,
    /// The line of the script that called it; 0 for a step's command.
    pub line: u32,
}

impl StepPlace {
    /// The global scope, no role: a command that isn't a project step.
    pub const GLOBAL: StepPlace = StepPlace {
        scope: Scope::Global,
        role: None,
        kept: None,
        debug: None,
        line: 0,
    };
}

/// `e` with the line of the script that called the command (0: a step's).
fn at_line(e: InternalErrors, line: u32) -> InternalErrors {
    match e {
        InternalErrors::Cancelled => e,
        _ if line == 0 => e,
        e => InternalErrors::Generic(format!("line {line}: {e}")),
    }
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
            debug: Vec::new(),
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
    /// `breakpoints`: this run acts on the preview's breakpoints (see
    /// `debug`): it captures the Show (returned in `breakpoint_capture`)
    /// and, with the cache's debugger (one tile), pauses at the Stops and
    /// where the debugger steps to. A Stop answered with Stop ends the run
    /// as cancelled.
    pub fn run_commands(
        &self,
        output_path: PathBuf,
        tile: Option<ImageTile>,
        mut cache: GlobalPipelineCache,
        breakpoints: bool,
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
        if breakpoints && self.debug.iter().any(|d| d.ends.iter().any(|e| e.show)) {
            ctx.shown = Some(Vec::new());
        }

        for (step_id, place, command) in &self.commands {
            let step_id = *step_id;
            ctx.scope = place.scope;
            ctx.role = place.role;
            ctx.kept_image = place.kept;
            let step_start = Instant::now();
            // One check of an `Option` per command without breakpoints.
            let debug = place
                .debug
                .filter(|_| breakpoints)
                .and_then(|i| self.debug.get(i as usize));
            // Which step failed: front ends point at it.
            command
                .run(&mut ctx, &mut cache)
                .map_err(|e| at_line(e, place.line).in_step(self.id, step_id))?;
            let duration = step_start.elapsed();
            log::debug!("Executed {} in {:?}", command.name(), duration);
            if let Some(debug) = debug {
                self.after_command(debug, &mut ctx, &cache, &mut breakpoint_capture)?;
            }
        }

        let end = breakpoints.then(|| Self::capture(&ctx, Vec::new()));
        cache.clear_pipeline_context();
        log::debug!(
            "Executed pipeline steps {} in {:?}",
            self.id,
            start.elapsed()
        );
        Ok(PipelineResult {
            image: ctx.image,
            cache,
            breakpoint_capture,
            end,
        })
    }

    /// A preview's breakpoints after a command, at each place that ends
    /// there (deepest first): the Show is captured, a Stop or a step of the
    /// debugger waits for the front end.
    fn after_command(
        &self,
        debug: &CommandDebug,
        ctx: &mut PipelineContext,
        cache: &GlobalPipelineCache,
        capture: &mut Option<BreakpointCapture>,
    ) -> Result<(), InternalErrors> {
        for end in &debug.ends {
            if end.show {
                // At a line also the images its variables stand for.
                let mut shown = ctx.shown.clone().unwrap_or_default();
                if let Some(line) = &end.line {
                    shown.extend(Self::line_images(line, ctx, cache));
                }
                *capture = Some(Self::capture(ctx, shown));
            }
            if end.show_only {
                continue;
            }
            let here = end.at(self.id);
            let Some(session) = cache
                .script_debugger
                .as_deref()
                .filter(|s| s.pauses_after(&here, end.depth()))
            else {
                continue;
            };
            // After a whole-image command: the objects, over the tile as the
            // tile pass left it - its images are gone.
            let view = cache.debug_view.as_deref();
            let now = view.map_or_else(|| Self::capture(ctx, Vec::new()), |v| v.capture.clone());
            let tile = view.map_or(ctx.image_meta.image_tile_info, |v| v.tile);
            let line = end.line.as_ref();
            let paused = Paused {
                at_breakpoint: session.stops_at(&here),
                place: BreakPlace {
                    pipeline_id: self.id,
                    path: end.path.clone(),
                    line: line.map(|l| l.line),
                },
                function: line.map_or_else(String::new, |l| l.function.clone()),
                variables: line.map_or_else(Vec::new, |l| {
                    l.variables
                        .iter()
                        .map(|v| PausedVariable {
                            name: v.name.clone(),
                            type_name: v.type_name.clone(),
                            value: v.value.clone(),
                        })
                        .collect()
                }),
                images: line
                    .filter(|_| view.is_none())
                    .map_or_else(Vec::new, |l| Self::line_images(l, ctx, cache)),
                objects: view.map(|_| {
                    cache
                        .object_cache
                        .values()
                        // Modules' internal objects aren't shown.
                        .filter(|o| o.scope() == Scope::Global)
                        .map(|o| o.to_object_settings())
                        .collect()
                }),
                image: now.image,
                segmentation: now.segmentation,
                instances: now.instances,
                channel_idx: match (view, self.settings.start_image) {
                    (Some(v), _) => v.channel_idx,
                    (None, ImageAddress::Channel(idx)) => Some(idx),
                    _ => None,
                },
                tile_offset_x: tile.offset_x,
                tile_offset_y: tile.offset_y,
                tile_width: tile.width,
                tile_height: tile.height,
                nr_bits: ctx.image_meta.nr_of_bits,
            };
            let answer = session.wait(paused, &here, end.depth(), cache.cancel.as_deref());
            if answer == DebugStep::Stop {
                info!(
                    "Stopped in the debugger after step {:?} of pipeline {}",
                    end.path, self.id
                );
                return Err(InternalErrors::Cancelled);
            }
        }
        Ok(())
    }

    /// The images the variables at `line` stand for - those still there.
    fn line_images(
        line: &LineEnd,
        ctx: &PipelineContext,
        cache: &GlobalPipelineCache,
    ) -> Vec<ShownImage> {
        line.variables
            .iter()
            .filter_map(|v| {
                let image = match v.image?.slot {
                    None => ctx.image.clone(),
                    Some(slot) => cache
                        .image_cache
                        .get(&CacheAddress::memory(slot, ctx.scope).ok()?)?,
                };
                Some(ShownImage {
                    line: line.line,
                    label: v.name.clone(),
                    image,
                })
            })
            .collect()
    }

    /// The image and label maps as they are now, with `shown`: shared
    /// with the run, not copied (a later command that writes to one copies
    /// it then).
    fn capture(ctx: &PipelineContext, shown: Vec<ShownImage>) -> BreakpointCapture {
        BreakpointCapture {
            shown,
            image: ctx.image.clone(),
            segmentation: ctx.segmentation_map.clone(),
            instances: ctx.instance_map.clone(),
        }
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
            ctx.segmentation_map = Some(std::sync::Arc::new(
                Image::<u32, 1>::new(size, seg).unwrap(),
            ));
            ctx.instance_map = Some(std::sync::Arc::new(
                Image::<u32, 1>::new(size, inst).unwrap(),
            ));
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
                    false,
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
            .run_commands(PathBuf::default(), None, whole_image_cache, false)
            .expect("whole-image stage must not fail");

        result.cache
    }

    /// A pause shares the label maps with the front end (no copy); a
    /// command writing to them afterwards gets its own, the pause keeps
    /// what it showed.
    #[test]
    fn a_pause_shares_the_label_maps_and_a_later_write_copies_them() {
        let image = Image::<f32, 1>::new(
            ImageSize {
                width: 2,
                height: 2,
            },
            vec![0.0; 4],
        )
        .unwrap();
        let mut ctx = PipelineContext::new_from_image_test(image).unwrap();
        ctx.get_segmentation_map_mut().unwrap().as_slice_mut()[0] = 1;
        let capture = Pipeline::capture(&ctx, Vec::new());
        let shared = capture.segmentation.expect("segmentation captured");
        assert!(Arc::ptr_eq(&shared, ctx.segmentation_map.as_ref().unwrap()));
        assert!(Arc::ptr_eq(&capture.image, &ctx.image));

        ctx.get_segmentation_map_mut().unwrap().as_slice_mut()[0] = 7;
        assert_eq!(shared.as_slice()[0], 1, "the pause keeps what it showed");
        assert_eq!(ctx.get_segmentation_map().unwrap().as_slice()[0], 7);
        assert!(!Arc::ptr_eq(
            &shared,
            ctx.segmentation_map.as_ref().unwrap()
        ));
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
                false,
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
                false,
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
                false,
            )
            .expect("color_filter followed by sobel must not FormatMismatch on the scratch pad");

        assert!(
            matches!(result.image.as_ref(), ImageContainer::F32Gray(_)),
            "expected F32Gray output, got {:?}",
            result.image
        );
    }

    fn run_from(start_image: ImageAddress) -> Result<PipelineResult, InternalErrors> {
        let size = ImageSize {
            width: 2,
            height: 2,
        };
        let cache = GlobalPipelineCache {
            image_meta: default_image_meta(size),
            ..Default::default()
        };
        Pipeline::new(PipelineId(3), CorePipelineSettings { start_image }).run_commands(
            PathBuf::default(),
            Some(crate::ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: 2,
                height: 2,
            }),
            cache,
            false,
        )
    }

    /// A start image that isn't there: a cache miss saying which one and
    /// what to do about it.
    #[test]
    fn a_missing_start_image_says_which_one() {
        let message = |start| match run_from(start) {
            Err(InternalErrors::CacheMiss(m)) => m,
            Err(other) => panic!("expected a cache miss, got {other}"),
            Ok(_) => panic!("expected a cache miss"),
        };
        let m = message(ImageAddress::Channel(4));
        assert!(
            m.contains("pipeline Pipeline(3) reads image channel 4"),
            "{m}"
        );
        for slot in [MemoryId::PipelineContext(2), MemoryId::ProjectCache(2)] {
            let m = message(ImageAddress::Memory(slot));
            assert!(m.contains("shared memory slot 2"), "{m}");
            assert!(m.contains("Image Cache"), "{m}");
        }
        // The scratch pad always gives a blank image of the tile.
        let blank = run_from(ImageAddress::Scratchpad).expect("a blank start image");
        assert_eq!(blank.image.as_f32_slice().unwrap(), &[0.0f32; 4][..]);
        // A pipeline doesn't start inside a module.
        assert!(matches!(
            run_from(ImageAddress::Memory(MemoryId::ModuleContext(1))),
            Err(InternalErrors::InvalidArgument(_))
        ));
    }

    /// A script's command errors carry the script's line; a step's (line
    /// 0) and a cancel stay as they are.
    #[test]
    fn errors_get_the_scripts_line() {
        assert!(matches!(
            at_line(InternalErrors::Cancelled, 7),
            InternalErrors::Cancelled
        ));
        assert!(matches!(
            at_line(InternalErrors::Internal("x".into()), 0),
            InternalErrors::Internal(m) if m == "x"
        ));
        match at_line(InternalErrors::InvalidArgument("bad".into()), 12) {
            InternalErrors::Generic(m) => {
                assert!(m.starts_with("line 12: "), "{m}");
                assert!(m.contains("bad"), "{m}");
            }
            other => panic!("{other}"),
        }
    }
}
