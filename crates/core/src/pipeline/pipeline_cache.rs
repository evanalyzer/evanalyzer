//! # pipeline_cache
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
use crate::pipeline::pipeline_measure::{
    Measurement, MeasurementRegion, MeasurementValues, ObjectValue, PipelineMeasurements,
};
use crate::pipeline::scope::{Scope, ScopeId};
use crate::{
    ImageTile,
    image::{ImageContainer, PixelSizes},
    pipeline::{image_cache::ImageCache, object_cache::ObjectCache, pipeline::PipelineImageMeta},
};
use evanalyzer_cfg::core_types::{
    InternalErrors, MeasurementInfo, MeasurementTarget, MemoryId, MemorySlot, ObjectClass,
    ZProjection,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// An image channel read with its own z-projection (or one z-plane) instead
/// of the project's: what a `LoadChannel` step with a projection other than
/// Auto needs (`ImageAlgorithm::channel_variant`). The executor reads it with
/// the channels and caches it as [`CacheAddress::ChannelVariant`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelVariant {
    pub channel: i32,
    pub projection: ZProjection,
    /// The z-plane - with `ZProjection::None` only; else 0.
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheAddress {
    Scratchpad,
    /// A pipeline or project memory slot - never `MemoryId::ModuleContext`, see
    /// [`CacheAddress::memory`].
    Memory(MemoryId),
    Channel((i32, ImageTile)),
    /// An image channel read with its own z-projection or z-plane, not the
    /// project's - for a `LoadChannel` step that sets one.
    ChannelVariant((ChannelVariant, ImageTile)),
    /// A module instance's memory slot (`MemoryId::ModuleContext`).
    ModuleMemory(ScopeId, MemorySlot),
    /// A tile of an image the tile pass keeps for a whole-image command
    /// (see [`KeptSource`]) - by then the pipeline's image and its memory
    /// slots are gone.
    Kept((KeptImage, ImageTile)),
}

/// The id of an image the tile pass keeps for one whole-image command
/// ([`CacheAddress::Kept`]), unique in a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeptImage(pub u32);

/// What the tile pass keeps for a whole-image command that reads an image
/// other than a channel (`ImageAlgorithm::kept_image`): taken at the
/// command's place in the pipeline, tile by tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptSource {
    /// The pipeline's image as it is at the command's step.
    PipelineStep,
    /// A memory slot as it is at the command's step.
    Memory(MemoryId),
}

impl CacheAddress {
    /// Where memory slot `id` lives for a command running in `scope`: a
    /// module slot belongs to the module instance (each has its own), the
    /// others to the pipeline or project.
    pub fn memory(id: MemoryId, scope: Scope) -> Result<CacheAddress, InternalErrors> {
        match (id, scope) {
            (MemoryId::ModuleContext(slot), Scope::Scoped(scope_id)) => {
                Ok(CacheAddress::ModuleMemory(scope_id, slot))
            }
            (MemoryId::ModuleContext(slot), Scope::Global) => Err(InternalErrors::InvalidArgument(
                format!("module memory slot {slot} is only available inside a module"),
            )),
            (id, _) => Ok(CacheAddress::Memory(id)),
        }
    }
}

#[derive(Clone)]
pub struct GlobalImageMeta {
    /// The size of the original image (not the tile)
    pub full_image_width: ImageSize,
    /// True if this is a RGB image
    pub is_rgb: bool,
    /// Image bit depth: 8, 16, 32
    pub nr_of_bits: u16,
    /// Sizes of the image pixels in nm
    pub pixel_sizes: PixelSizes,
}

impl Default for GlobalImageMeta {
    fn default() -> Self {
        Self {
            full_image_width: ImageSize {
                width: 0,
                height: 0,
            },
            is_rgb: Default::default(),
            nr_of_bits: 16,
            pixel_sizes: Default::default(),
        }
    }
}

/// The image an analysis runs on: plane `z` of frame `t`, or (`z: None`) the
/// z-projection of frame `t`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AnalysedPlane {
    pub z: Option<i32>,
    pub t: i32,
}

#[derive(Default, Clone)]
pub struct GlobalPipelineCache {
    pub image_cache: ImageCache,
    pub image_meta: GlobalImageMeta,
    pub object_cache: ObjectCache,
    /// What the measurement steps measured on this plane.
    pub measurements: PipelineMeasurements,
    pub image_rel_path: PathBuf,
    /// Every object the user annotated by hand on this image (its series):
    /// Load Annotated Objects picks the ones it uses on `analysed_plane`.
    pub annotated_objects:
        std::sync::Arc<Vec<evanalyzer_cfg::settings::object_settings::ObjectMetricSettings>>,
    /// The image being analysed.
    pub analysed_plane: AnalysedPlane,
    /// The project's class colors (`0xRRGGBB`), for commands that draw objects
    pub class_colors: Arc<HashMap<ObjectClass, u32>>,
    /// Set when the analysis is cancelled: steps that can run long on
    /// one tile (a script) stop when they see it. `None`: can't be.
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// The preview's script debugger (R49, Stop) - on the one tile that
    /// pauses; `None` everywhere else.
    pub script_debugger: Option<Arc<crate::algos::script::script_debug::DebugSession>>,
    /// While a preview's whole-image commands run with a debugger: what a
    /// pause shows of the pipeline running.
    pub debug_view: Option<Arc<crate::pipeline::pipeline::DebugView>>,
}

mod tests {
    use crate::image::ImageSize;
    use crate::{image::PixelSizes, pipeline::pipeline_cache::PipelineImageMeta};

    impl Default for PipelineImageMeta {
        fn default() -> Self {
            Self {
                image_tile_info: Default::default(),
                full_image_width: ImageSize {
                    width: 0,
                    height: 0,
                },
                is_rgb: Default::default(),
                nr_of_bits: 16,
                pixel_sizes: PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            }
        }
    }
}

impl GlobalPipelineCache {
    /// Adds a measurement of the image with its values per region (the whole
    /// image, the pixels of a class) - none: it gave no number (e.g. Pearson
    /// of a channel that doesn't vary). `info.target` is set to `Image`.
    pub fn add_image_measurement(
        &mut self,
        mut info: MeasurementInfo,
        values: impl IntoIterator<Item = (MeasurementRegion, f64)>,
    ) {
        info.target = MeasurementTarget::Image;
        self.measurements.measurements.push(Measurement {
            info,
            values: MeasurementValues::Image(values.into_iter().collect()),
        });
    }

    /// Adds a measurement with a value per object - `(ObjectId, f64)` or an
    /// [`ObjectValue`] naming the object it is about. `info.target` is set
    /// to `Object`.
    pub fn add_object_measurement<V: Into<ObjectValue>>(
        &mut self,
        mut info: MeasurementInfo,
        values: impl IntoIterator<Item = V>,
    ) {
        info.target = MeasurementTarget::Object;
        self.measurements.measurements.push(Measurement {
            info,
            values: MeasurementValues::Objects(values.into_iter().map(Into::into).collect()),
        });
    }

    /// After a pipeline: what only it could use goes - its memory slots
    /// (`PipelineContext`), its modules' slots, the scratchpad. The image
    /// channels and the shared slots (`ProjectCache`) stay for the pipelines
    /// after it; [`Self::clear_shared_slots`] frees those. The kept images
    /// stay for their whole-image commands, which free them.
    pub fn clear_pipeline_context(&mut self) {
        self.image_cache.retain(|key| match key {
            CacheAddress::Channel(_)
            | CacheAddress::ChannelVariant(_)
            | CacheAddress::Kept(_)
            | CacheAddress::Memory(MemoryId::ProjectCache(_)) => true,
            CacheAddress::Memory(MemoryId::PipelineContext(_) | MemoryId::ModuleContext(_))
            | CacheAddress::ModuleMemory(..)
            | CacheAddress::Scratchpad => false,
        });
    }

    /// After every pipeline ran (on a tile): the shared slots
    /// (`ProjectCache`) go too - nothing reads them any more, and the tiles'
    /// slots would only pile up when the tiles are merged.
    pub fn clear_shared_slots(&mut self) {
        self.image_cache
            .retain(|key| !matches!(key, CacheAddress::Memory(MemoryId::ProjectCache(_))));
    }

    pub fn add_to_channel_cache(
        &mut self,
        image: Arc<ImageContainer>,
        channel_idx: i32,
        image_tile_info: ImageTile,
    ) {
        self.image_cache
            .insert(CacheAddress::Channel((channel_idx, image_tile_info)), image);
    }

    pub fn get_image_from_channel_cache(
        &self,
        channel_idx: i32,
        image_tile_info: ImageTile,
    ) -> Option<Arc<ImageContainer>> {
        self.image_cache
            .get(&CacheAddress::Channel((channel_idx, image_tile_info)))
    }

    pub fn get_image_from_channel_cache_for_tile(
        &self,
        channel_idx: (i32, ImageTile),
    ) -> Option<Arc<ImageContainer>> {
        self.image_cache.get(&CacheAddress::Channel(channel_idx))
    }

    pub fn get_image_from_memory_cache(&self, memory_id: MemoryId) -> Option<Arc<ImageContainer>> {
        self.image_cache.get(&CacheAddress::Memory(memory_id))
    }

    pub fn get_image_from_cache(
        &self,
        cache_slot: &CacheAddress,
        image_tile_info: ImageTile,
    ) -> Option<Arc<ImageContainer>> {
        match cache_slot {
            CacheAddress::Scratchpad => match self.image_meta.is_rgb {
                true => Some(Arc::new(ImageContainer::F32Rgb(crate::ManagedImage {
                    data: Image::<f32, 3>::new(
                        crate::image::ImageSize {
                            width: image_tile_info.width,
                            height: image_tile_info.height,
                        },
                        vec![0f32; image_tile_info.width * image_tile_info.height * 3],
                    )
                    .expect("Could not allocate memory for image scratchpad"),
                    tile_offset: Point2d {
                        x: image_tile_info.offset_x,
                        y: image_tile_info.offset_y,
                    },
                    plane: None,
                    dimensionality: ImageDimensionality::Planar,
                }))),
                false => Some(Arc::new(ImageContainer::F32Gray(crate::ManagedImage {
                    data: Image::<f32, 1>::new(
                        crate::image::ImageSize {
                            width: image_tile_info.width,
                            height: image_tile_info.height,
                        },
                        vec![0f32; image_tile_info.width * image_tile_info.height],
                    )
                    .expect("Could not allocate memory for image scratchpad"),
                    tile_offset: Point2d {
                        x: image_tile_info.offset_x,
                        y: image_tile_info.offset_y,
                    },
                    plane: None,
                    dimensionality: ImageDimensionality::Planar,
                }))),
            },
            CacheAddress::Memory(memory_id) => self.get_image_from_memory_cache(*memory_id),
            CacheAddress::ModuleMemory(..)
            | CacheAddress::ChannelVariant(_)
            | CacheAddress::Kept(_) => self.image_cache.get(cache_slot),
            CacheAddress::Channel(channel_idx) => {
                self.get_image_from_channel_cache_for_tile(*channel_idx)
            }
        }
    }

    /// Registered `(channel, tile)` keys, without loading any pixel data -
    /// see `ImageCache::keys`. Never touches disk, but does briefly lock the
    /// hot cache (an address may only exist there, not yet spilled).
    pub fn channel_keys(&self) -> impl Iterator<Item = (i32, ImageTile)> + use<> {
        self.image_cache.keys().filter_map(|key| match key {
            CacheAddress::Channel(index) => Some(index),
            _ => None,
        })
    }

    /// Iterates over all Channel images in the cache, loading each from disk
    /// (or the hot cache) as needed - see `ImageCache::get`. Returns an
    /// owned `Arc<ImageContainer>` per entry, not `&ImageContainer`: `get`
    /// can't hand back a borrow once `hot_cache` sits behind an `RwLock`
    /// (see its own doc comment), so this is the same trade for the same
    /// reason - cloning an `Arc` is a cheap refcount bump, not a data copy.
    ///
    /// Loads *every* registered channel entry - for a cache holding more
    /// than the current tile's own channels (e.g. the whole-image phase,
    /// once tiles are merged across the image), prefer
    /// [`resolve_channel_views_for_bbox`](Self::resolve_channel_views_for_bbox)
    /// instead, so a query only pays for the tiles it actually needs.
    pub fn iter_channels(
        &self,
    ) -> impl Iterator<Item = ((i32, ImageTile), Arc<ImageContainer>)> + '_ {
        self.channel_keys()
            .filter_map(|index| Some((index, self.image_cache.get(&CacheAddress::Channel(index))?)))
    }

    /// Resolves every registered channel image into flat pixel slices ready
    /// for direct-index sampling, paired with whether each is RGB (needing
    /// its gray value via [`sample_channel_pixel`]). Used by
    /// `ExtractObjects`, which only ever has one tile's worth of channels
    /// loaded at a time (see `prepare_pipeline_cache`) - "every registered
    /// entry" and "everything relevant" are the same set there, so there's
    /// no bbox to scope by. For anything that can see a larger cache (the
    /// whole-image phase), use
    /// [`resolve_channel_views_for_bbox`](Self::resolve_channel_views_for_bbox).
    pub fn resolve_channel_views(&self) -> Vec<((i32, ImageTile), bool, Arc<ImageContainer>)> {
        self.iter_channels()
            .filter_map(|(idx, container)| {
                let is_rgb = channel_is_rgb(&container)?;
                Some((idx, is_rgb, container))
            })
            .collect()
    }

    /// Like [`resolve_channel_views`](Self::resolve_channel_views), but only
    /// loads the channel entries whose tile bounds actually intersect
    /// `bbox` ([x_min, y_min, x_max, y_max], inclusive - matching
    /// `Object::bbox`), instead of every registered entry.
    ///
    /// `ImageCache` is disk-backed (see its own doc comments): once the
    /// whole-image phase merges every tile's channel images into one cache,
    /// `resolve_channel_views` would force a disk load for *every* tile in
    /// the image just to measure one object's intensities, even though a
    /// single object's mask - the only thing `Object::measure_intensities`
    /// actually samples - typically only touches a handful of tiles.
    /// Filtering by key (cheap - see `channel_keys`) before ever calling
    /// `get` (which may hit disk) keeps that query proportional to the
    /// object's own size, not the whole image's.
    pub fn resolve_channel_views_for_bbox(
        &self,
        bbox: [u32; 4],
    ) -> Vec<((i32, ImageTile), bool, Arc<ImageContainer>)> {
        self.resolve_channels_for_bbox(bbox, |_| true)
    }

    /// [`resolve_channel_views_for_bbox`](Self::resolve_channel_views_for_bbox)
    /// of the channels `wanted` picks only - the others' tiles aren't loaded
    /// at all (a command reading one channel of a 6-channel slide loaded
    /// all six under the box).
    pub fn resolve_channels_for_bbox(
        &self,
        bbox: [u32; 4],
        wanted: impl Fn(i32) -> bool,
    ) -> Vec<((i32, ImageTile), bool, Arc<ImageContainer>)> {
        let [x_min, y_min, x_max, y_max] = bbox;
        self.channel_keys()
            .filter(|(channel, _)| wanted(*channel))
            .filter(|(_, tile)| tile_intersects_bbox(tile, x_min, y_min, x_max, y_max))
            .filter_map(|index| {
                let container = self.image_cache.get(&CacheAddress::Channel(index))?;
                let is_rgb = channel_is_rgb(&container)?;
                Some((index, is_rgb, container))
            })
            .collect()
    }
}

/// Whether a tile ([offset_x, offset_x + width) x [offset_y, offset_y +
/// height), i.e. exclusive upper bounds) overlaps an inclusive pixel bbox
/// ([x_min, x_max] x [y_min, y_max], matching `Object::bbox`'s convention).
fn tile_intersects_bbox(tile: &ImageTile, x_min: u32, y_min: u32, x_max: u32, y_max: u32) -> bool {
    let tile_x_min = tile.offset_x as u32;
    let tile_y_min = tile.offset_y as u32;
    let tile_x_max = tile_x_min + tile.width as u32;
    let tile_y_max = tile_y_min + tile.height as u32;
    tile_x_min <= x_max && x_min < tile_x_max && tile_y_min <= y_max && y_min < tile_y_max
}

/// Whether a channel container carries `f32` pixel data sampleable by
/// [`sample_channel_pixel`] - `Some(is_rgb)` for `F32Gray`/`F32Rgb`, `None`
/// for `U32` (label/instance maps, never intensity data).
fn channel_is_rgb(container: &ImageContainer) -> Option<bool> {
    match container {
        ImageContainer::F32Gray(_) => Some(false),
        ImageContainer::F32Rgb(_) => Some(true),
        ImageContainer::U32(_) => None,
    }
}

/// Extracts the flat pixel slice from a channel container resolved by
/// [`GlobalPipelineCache::resolve_channel_views`]/
/// [`resolve_channel_views_for_bbox`](GlobalPipelineCache::resolve_channel_views_for_bbox),
/// for use with [`sample_channel_pixel`]. `None` for `U32` - both resolvers
/// already filter those out via `channel_is_rgb`, so this should never
/// actually return `None` for anything they returned.
pub fn channel_pixel_slice(container: &ImageContainer) -> Option<&[f32]> {
    match container {
        ImageContainer::F32Gray(img) => Some(img.as_slice()),
        ImageContainer::F32Rgb(img) => Some(img.as_slice()),
        ImageContainer::U32(_) => None,
    }
}

/// Samples one pixel from a channel view resolved by [`GlobalPipelineCache::resolve_channel_views`].
/// A colour pixel (`is_rgb`) as its gray value: the mean of red, green and
/// blue, (R + G + B) / 3 - as ImageJ measures an RGB image; a gray image
/// stored as RGB (R = G = B) keeps its value.
pub fn sample_channel_pixel(is_rgb: bool, slice: &[f32], sample: usize) -> f32 {
    if is_rgb {
        let idx = sample * 3;
        ((slice[idx] + slice[idx + 1] + slice[idx + 2]) / 3.0).max(0.0)
    } else {
        slice[sample]
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::ManagedImage;
    use crate::image::Point2d;
    use crate::image::{Image, ImageSize};

    fn gray_container(width: usize, height: usize, data: Vec<f32>) -> Arc<ImageContainer> {
        Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(ImageSize { width, height }, data).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }))
    }

    fn rgb_container(width: usize, height: usize, data: Vec<f32>) -> Arc<ImageContainer> {
        Arc::new(ImageContainer::F32Rgb(ManagedImage {
            data: Image::<f32, 3>::new(ImageSize { width, height }, data).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }))
    }

    fn u32_container(width: usize, height: usize, data: Vec<u32>) -> Arc<ImageContainer> {
        Arc::new(ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(ImageSize { width, height }, data).unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }))
    }

    // ---- clear_pipeline_context ----

    #[test]
    fn clear_pipeline_context_keeps_channel_entries() {
        let mut cache = GlobalPipelineCache::default();
        cache.add_to_channel_cache(gray_container(1, 1, vec![1.0]), 0, ImageTile::default());

        cache.clear_pipeline_context();

        assert!(
            cache
                .get_image_from_channel_cache(0, ImageTile::default())
                .is_some()
        );
    }

    #[test]
    fn clear_pipeline_context_drops_pipeline_context_memory_entries() {
        let mut cache = GlobalPipelineCache::default();
        cache.image_cache.insert(
            CacheAddress::Memory(MemoryId::PipelineContext(1)),
            gray_container(1, 1, vec![1.0]),
        );

        cache.clear_pipeline_context();

        assert!(
            cache
                .get_image_from_memory_cache(MemoryId::PipelineContext(1))
                .is_none()
        );
    }

    /// A pipeline's own leftovers go, the shared slots stay for the next
    /// pipelines - until `clear_shared_slots`. (This test used to pin the
    /// shared slots being dropped too, which made passing an image from one
    /// pipeline to the next impossible.)
    #[test]
    fn clear_pipeline_context_keeps_the_shared_slots_for_the_next_pipelines() {
        let mut cache = GlobalPipelineCache::default();
        cache
            .image_cache
            .insert(CacheAddress::Scratchpad, gray_container(1, 1, vec![2.0]));
        cache.image_cache.insert(
            CacheAddress::Memory(MemoryId::ProjectCache(7)),
            gray_container(1, 1, vec![3.0]),
        );
        cache.add_to_channel_cache(gray_container(1, 1, vec![4.0]), 5, ImageTile::default());

        cache.clear_pipeline_context();

        // Channel entry survives.
        assert!(
            cache
                .get_image_from_channel_cache(5, ImageTile::default())
                .is_some()
        );
        assert!(!cache.image_cache.contains_key(&CacheAddress::Scratchpad));
        let shared = CacheAddress::Memory(MemoryId::ProjectCache(7));
        assert!(
            cache.image_cache.contains_key(&shared),
            "for the next pipelines"
        );
        assert_eq!(cache.image_cache.len(), 2);

        cache.clear_shared_slots();
        assert!(!cache.image_cache.contains_key(&shared));
        assert_eq!(cache.image_cache.len(), 1, "the channel stays");
    }

    // ---- add_to_channel_cache / get_image_from_channel_cache ----

    #[test]
    fn channel_cache_round_trip() {
        let mut cache = GlobalPipelineCache::default();
        let image = gray_container(1, 1, vec![42.0]);

        cache.add_to_channel_cache(image.clone(), 3, ImageTile::default());

        let fetched = cache
            .get_image_from_channel_cache(3, ImageTile::default())
            .unwrap();
        // Not `Arc::ptr_eq`: `ImageCache` is disk-backed, so a fetched image may be
        // a freshly reconstructed `Arc` (same content, different allocation) rather
        // than the exact one inserted - see `ImageCache::get`'s own doc comment.
        assert_eq!(channel_pixel_slice(&fetched), channel_pixel_slice(&image));
    }

    #[test]
    fn channel_cache_miss_returns_none() {
        let cache = GlobalPipelineCache::default();
        assert!(
            cache
                .get_image_from_channel_cache(99, ImageTile::default())
                .is_none()
        );
    }

    // ---- get_image_from_memory_cache ----

    #[test]
    fn memory_cache_round_trip() {
        let mut cache = GlobalPipelineCache::default();
        let image = gray_container(1, 1, vec![7.0]);
        let id = MemoryId::PipelineContext(2);
        cache
            .image_cache
            .insert(CacheAddress::Memory(id), image.clone());

        let fetched = cache.get_image_from_memory_cache(id).unwrap();
        // Not `Arc::ptr_eq` - see `channel_cache_round_trip`'s comment.
        assert_eq!(channel_pixel_slice(&fetched), channel_pixel_slice(&image));
    }

    #[test]
    fn memory_cache_miss_returns_none() {
        let cache = GlobalPipelineCache::default();
        assert!(
            cache
                .get_image_from_memory_cache(MemoryId::PipelineContext(1))
                .is_none()
        );
    }

    // ---- get_image_from_cache ----

    #[test]
    fn get_image_from_cache_scratchpad_gray_is_zeroed_and_sized() {
        let mut cache = GlobalPipelineCache::default();
        cache.image_meta.is_rgb = false;

        let result = cache
            .get_image_from_cache(
                &CacheAddress::Scratchpad,
                ImageTile {
                    width: 3,
                    height: 2,
                    ..Default::default()
                },
            )
            .unwrap();

        match result.as_ref() {
            ImageContainer::F32Gray(img) => {
                assert_eq!(img.data.width(), 3);
                assert_eq!(img.data.height(), 2);
                assert!(img.as_slice().iter().all(|&v| v == 0.0));
            }
            other => panic!("expected F32Gray, got {other:?}"),
        }
    }

    #[test]
    fn get_image_from_cache_scratchpad_rgb_is_zeroed_and_sized() {
        let mut cache = GlobalPipelineCache::default();
        cache.image_meta.is_rgb = true;

        let result = cache
            .get_image_from_cache(
                &CacheAddress::Scratchpad,
                ImageTile {
                    width: 2,
                    height: 2,
                    ..Default::default()
                },
            )
            .unwrap();

        match result.as_ref() {
            ImageContainer::F32Rgb(img) => {
                assert_eq!(img.data.width(), 2);
                assert_eq!(img.data.height(), 2);
                assert!(img.as_slice().iter().all(|&v| v == 0.0));
            }
            other => panic!("expected F32Rgb, got {other:?}"),
        }
    }

    #[test]
    fn get_image_from_cache_memory_delegates() {
        let mut cache = GlobalPipelineCache::default();
        let image = gray_container(1, 1, vec![9.0]);
        let id = MemoryId::PipelineContext(4);
        cache
            .image_cache
            .insert(CacheAddress::Memory(id), image.clone());

        let fetched = cache
            .get_image_from_cache(&CacheAddress::Memory(id), ImageTile::default())
            .unwrap();
        // Not `Arc::ptr_eq` - see `channel_cache_round_trip`'s comment.
        assert_eq!(channel_pixel_slice(&fetched), channel_pixel_slice(&image));
    }

    #[test]
    fn get_image_from_cache_channel_delegates() {
        let mut cache = GlobalPipelineCache::default();
        let image = gray_container(1, 1, vec![11.0]);
        cache.add_to_channel_cache(image.clone(), 6, ImageTile::default());

        let fetched = cache
            .get_image_from_cache(
                &CacheAddress::Channel((6, ImageTile::default())),
                ImageTile::default(),
            )
            .unwrap();
        // Not `Arc::ptr_eq` - see `channel_cache_round_trip`'s comment.
        assert_eq!(channel_pixel_slice(&fetched), channel_pixel_slice(&image));
    }

    // ---- iter_channels ----

    #[test]
    fn iter_channels_only_yields_channel_entries() {
        let mut cache = GlobalPipelineCache::default();
        cache.add_to_channel_cache(gray_container(1, 1, vec![1.0]), 0, ImageTile::default());
        cache.add_to_channel_cache(gray_container(1, 1, vec![2.0]), 1, ImageTile::default());
        cache.image_cache.insert(
            CacheAddress::Memory(MemoryId::PipelineContext(1)),
            gray_container(1, 1, vec![3.0]),
        );
        cache
            .image_cache
            .insert(CacheAddress::Scratchpad, gray_container(1, 1, vec![4.0]));

        let mut indices: Vec<(i32, ImageTile)> =
            cache.iter_channels().map(|(idx, _)| idx).collect();
        indices.sort();

        assert_eq!(
            indices,
            vec![(0, ImageTile::default()), (1, ImageTile::default())]
        );
    }

    // ---- resolve_channel_views ----

    #[test]
    fn resolve_channel_views_returns_gray_and_rgb_but_skips_u32() {
        let mut cache = GlobalPipelineCache::default();
        cache.add_to_channel_cache(gray_container(1, 1, vec![5.0]), 0, ImageTile::default());
        cache.add_to_channel_cache(
            rgb_container(1, 1, vec![1.0, 2.0, 3.0]),
            1,
            ImageTile::default(),
        );
        cache.add_to_channel_cache(u32_container(1, 1, vec![7]), 2, ImageTile::default());

        let mut views = cache.resolve_channel_views();
        views.sort_by_key(|(idx, _, _)| *idx);

        assert_eq!(views.len(), 2);

        let (idx0, is_rgb0, container0) = &views[0];
        assert_eq!(idx0.0, 0);
        assert!(!is_rgb0);
        assert_eq!(channel_pixel_slice(container0), Some([5.0].as_slice()));

        let (idx1, is_rgb1, container1) = &views[1];
        assert_eq!(idx1.0, 1);
        assert!(is_rgb1);
        assert_eq!(
            channel_pixel_slice(container1),
            Some([1.0, 2.0, 3.0].as_slice())
        );
    }

    // ---- sample_channel_pixel ----

    #[test]
    fn sample_channel_pixel_rgb_is_the_mean_of_red_green_and_blue() {
        let slice = [10.0f32, 20.0, 30.0];

        let result = sample_channel_pixel(true, &slice, 0);

        assert!((result - 20.0).abs() < 1e-6, "{result}");
    }

    #[test]
    fn sample_channel_pixel_keeps_a_gray_pixel_stored_as_rgb() {
        let slice = [0.4f32, 0.4, 0.4];

        assert_eq!(sample_channel_pixel(true, &slice, 0), 0.4);
    }

    #[test]
    fn sample_channel_pixel_gray_is_passthrough() {
        let slice = [1.0f32, 2.0, 3.0];

        assert_eq!(sample_channel_pixel(false, &slice, 2), 3.0);
    }
}
