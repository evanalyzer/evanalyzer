//! # pixel
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-07-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ZProjection;
use crate::ai_learning::model::SavedClassifier;
use crate::ai_learning::training_job::{self, TrainingImage};
use crate::ai_learning::utils::{bbox_overlaps_tile, masked_pixels_in_tile, tile_grid};
use crate::algos::EdgeDetectionSobel;
use crate::algos::GaussianBlur;
use crate::algos::Hessian;
use crate::algos::ImageAlgorithm;
use crate::algos::Laplacian;
use crate::algos::RankFilter;
use crate::algos::StructureTensor;
use crate::image::{Image, ImageSize};
use crate::image::{ImageContainer, ImageReader, ImageTile, ManagedImage, ReadMode};
use crate::memory::analysis::MAX_TILE_SIZE;
use crate::object::Object;
use crate::object::annotation_plane::ObjectMetricSettingsExt;
use crate::pipeline::pipeline::PipelineImageMeta;
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::pipeline::pipeline_context::PipelineContext;
use evanalyzer_cfg::core_types::TrainingProgressEvent;
use evanalyzer_cfg::core_types::{InternalErrors, SegmentationClass};
use evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings;
use evanalyzer_cfg::settings::ai_learning_pixel_settings::PreprocessingSteps;
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningClassifierSettings, AiLearningSettings, PixelClassLabel, PixelInputColor,
};
use evanalyzer_cfg::settings::images_settings::ZStackHandling;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

/// Computed feature channels for one image, in `compute_pixel_features`
/// order. Every channel is a single-value-per-pixel `F32Gray` image of the
/// bank's size - enforced when the bank is built, so `feature_vector_at`
/// can never silently index into interleaved RGB data instead.
pub struct FeatureBank {
    width: usize,
    height: usize,
    channels: Vec<Arc<ImageContainer>>,
}

impl FeatureBank {
    fn new(
        width: usize,
        height: usize,
        channels: Vec<Arc<ImageContainer>>,
    ) -> Result<Self, InternalErrors> {
        for channel in &channels {
            let ImageContainer::F32Gray(img) = channel.as_ref() else {
                return Err(InternalErrors::FormatMismatch {
                    expected: "F32Gray feature channel".into(),
                    found: format!("{:?}", channel),
                });
            };
            if img.width() != width || img.height() != height {
                return Err(InternalErrors::FormatMismatch {
                    expected: format!("{width}x{height} feature channel"),
                    found: format!("{}x{}", img.width(), img.height()),
                });
            }
        }
        Ok(Self {
            width,
            height,
            channels,
        })
    }

    pub fn n_features(&self) -> usize {
        self.channels.len()
    }

    /// The feature channels' pixels (`FeatureBank::new` only accepts
    /// `F32Gray` ones).
    fn planes(&self) -> impl Iterator<Item = &[f32]> {
        self.channels.iter().map(|c| match c.as_ref() {
            ImageContainer::F32Gray(img) => img.as_slice(),
            _ => unreachable!("FeatureBank::new only accepts F32Gray channels"),
        })
    }

    /// Appends one pixel's features (one value per channel, in `channels`
    /// order) to `out` - a row of the classifiers' row-major samples.
    pub fn push_features_at(&self, x: usize, y: usize, out: &mut Vec<f32>) {
        let i = y * self.width + x;
        out.extend(self.planes().map(|plane| plane[i]));
    }

    /// One pixel's features as a vector (tests).
    #[cfg(test)]
    pub fn feature_vector_at(&self, x: usize, y: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.n_features());
        self.push_features_at(x, y, &mut out);
        out
    }

    /// Every pixel's features, row-major (pixel by pixel, `n_features`
    /// each) - what the classifiers predict on, without a vector per pixel.
    pub fn rows(&self) -> Vec<f32> {
        let n = self.n_features();
        let mut rows = vec![0.0; self.width * self.height * n];
        for (c, plane) in self.planes().enumerate() {
            for (row, &value) in rows.chunks_exact_mut(n).zip(plane) {
                row[c] = value;
            }
        }
        rows
    }
}

/// Builds the feature bank for one image, reusing the exact same optimized
/// `ImageAlgorithm` Commands (and their Arc-shared, scratch-pad/swap buffer model)
/// used by the main pipeline — no separate/duplicated filter math.
///
/// `template` supplies the source image plus the `image_meta`/`output_path` needed
/// to construct fresh per-channel `PipelineContext`s. Each channel gets its own
/// context sharing the same source `Arc` (cheap refcount bump, no pixel copy), so
/// filters never step on each other's input.
///
/// A colour (`F32Rgb`) image is split into its R, G and B planes first and
/// every recipe entry is computed on each of them, so the feature order is
/// entry 0 (R, G, B), entry 1 (R, G, B), ... - three times as many features
/// as for a greyscale image. That's why a model only fits the image kind it
/// was trained on (see `PixelInputColor`).
pub fn compute_pixel_features(
    template: &PipelineContext,
    spec: &AiLearningPixelFeatureSettings,
) -> Result<FeatureBank, InternalErrors> {
    compute_pixel_features_on(template, spec, std::slice::from_ref(&template.image))
}

/// [`compute_pixel_features`] on several images of the same tile - the
/// image channels of `spec.image_channels`, in that order: every recipe
/// entry on the first image, then every entry on the second, ... `template`
/// supplies the image meta and output path.
pub fn compute_pixel_features_on(
    template: &PipelineContext,
    spec: &AiLearningPixelFeatureSettings,
    images: &[Arc<ImageContainer>],
) -> Result<FeatureBank, InternalErrors> {
    let size = template.image.size();
    let mut channels = Vec::new();

    for image in images {
        if image.size() != size {
            return Err(InternalErrors::FormatMismatch {
                expected: format!("{}x{} image channel", size.width, size.height),
                found: format!("{}x{}", image.size().width, image.size().height),
            });
        }
        match image.as_ref() {
            ImageContainer::F32Gray(_) => {
                let ctx = gray_ctx_from(template, image.clone())?;
                for steps in &spec.channels {
                    channels.push(compute_channel(&ctx, steps)?);
                }
            }
            ImageContainer::F32Rgb(rgb) => {
                let planes = split_rgb(rgb)?
                    .into_iter()
                    .map(|plane| gray_ctx_from(template, plane))
                    .collect::<Result<Vec<_>, _>>()?;
                for steps in &spec.channels {
                    for plane in &planes {
                        channels.push(compute_channel(plane, steps)?);
                    }
                }
            }
            ImageContainer::U32(_) => {
                return Err(InternalErrors::FormatMismatch {
                    expected: "F32Gray or F32Rgb image for pixel features".into(),
                    found: format!("{:?}", image),
                });
            }
        }
    }

    FeatureBank::new(size.width, size.height, channels)
}

/// Splits an interleaved RGB image into its three colour planes, in R, G, B
/// order.
fn split_rgb(rgb: &ManagedImage<f32, 3>) -> Result<[Arc<ImageContainer>; 3], InternalErrors> {
    let size = rgb.size();
    let pixels = size.width * size.height;
    let mut planes = [
        Vec::with_capacity(pixels),
        Vec::with_capacity(pixels),
        Vec::with_capacity(pixels),
    ];
    for pixel in rgb.as_slice().as_chunks::<3>().0 {
        for (plane, value) in planes.iter_mut().zip(pixel) {
            plane.push(*value);
        }
    }
    let to_container = |values: Vec<f32>| -> Result<Arc<ImageContainer>, InternalErrors> {
        Ok(Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(size, values)?,
            tile_offset: rgb.tile_offset,
            plane: rgb.plane,
            dimensionality: rgb.dimensionality,
        })))
    };
    let [r, g, b] = planes;
    Ok([to_container(r)?, to_container(g)?, to_container(b)?])
}

/// A context like `template` but holding the greyscale `plane` as its image.
fn gray_ctx_from(
    template: &PipelineContext,
    plane: Arc<ImageContainer>,
) -> Result<PipelineContext, InternalErrors> {
    let mut image_meta = template.image_meta.clone();
    image_meta.is_rgb = false;
    PipelineContext::new_from_image(
        template.output_path.clone().unwrap_or_default(),
        image_meta,
        plane,
    )
}

fn fresh_ctx(template: &PipelineContext) -> Result<PipelineContext, InternalErrors> {
    PipelineContext::new_from_image(
        template.output_path.clone().unwrap_or_default(),
        template.image_meta.clone(),
        template.image.clone(),
    )
}

fn compute_channel(
    template: &PipelineContext,
    steps: &[PreprocessingSteps],
) -> Result<Arc<ImageContainer>, InternalErrors> {
    if steps.is_empty() {
        return Ok(template.image.clone());
    }

    let mut ctx = fresh_ctx(template)?;
    let mut cache = GlobalPipelineCache::default();
    for step in steps {
        match step {
            PreprocessingSteps::GaussianBlur(s) => {
                GaussianBlur::from(s.clone()).run(&mut ctx, &mut cache)?
            }
            PreprocessingSteps::EdgeDetectionSobel(s) => {
                EdgeDetectionSobel::from(s.clone()).run(&mut ctx, &mut cache)?
            }
            PreprocessingSteps::Laplacian(s) => {
                Laplacian::from(s.clone()).run(&mut ctx, &mut cache)?
            }
            PreprocessingSteps::StructureTensor(s) => {
                StructureTensor::from(s.clone()).run(&mut ctx, &mut cache)?
            }
            PreprocessingSteps::Hessian(s) => Hessian::from(s.clone()).run(&mut ctx, &mut cache)?,
            PreprocessingSteps::RankFilter(s) => {
                RankFilter::from(s.clone()).run(&mut ctx, &mut cache)?
            }
        }
    }
    Ok(ctx.image)
}

/// Trains a pixel classifier across a list of images, reading each one
/// tile-by-tile (never loading a full image into memory at once - the same
/// requirement whole-slide images already impose on the main pipeline) and
/// only fetching tiles whose bounds actually overlap a labeled object.
///
/// Unlike `JobExecutor` (which processes each tile independently and writes
/// results incrementally), this is a map-then-reduce shape: every tile's
/// features get folded into one accumulated `(rows, labels)` set, and the
/// actual model fit happens once, after every image has been scanned.
///
/// `settings.classifier` must be `AiLearningClassifierSettings::Pixel` -
/// `run` returns an error otherwise.
pub struct PixelTrainingJob {
    pub settings: AiLearningSettings,
    pub images: Vec<TrainingImage>,
    /// Which image channel this classifier trains on when the recipe names
    /// none (`AiLearningPixelFeatureSettings::image_channels` empty: a model
    /// for the image a pipeline step gets). A colour image is read as one
    /// RGB channel (channel 0) and split into R, G and B by
    /// `compute_pixel_features` itself.
    pub channel: i32,
    /// How the analyses using the model handle z-stacks, which decides the
    /// image each annotation is trained on - the one an analysis uses it on
    /// (see `ObjectMetricSettingsExt::belongs_to`): plane by plane
    /// (`SingleStack`, `AllStacks`) its own plane of its frame - annotations
    /// drawn on a z-projection are left out; with a z-projection (Max, …)
    /// the projection of its frame, over every plane.
    pub z_stack_handling: ZStackHandling,
    /// The drawn objects held back to check the model (whole objects).
    pub held_back: training_job::HeldBack,
}

/// The labeled annotations by the image they are trained on, `(z, t)`:
/// plane by plane (`per_z_plane`) each on its own plane `Some(z)` of its
/// frame - those drawn on a z-projection left out -, else on the
/// z-projection (`None`) of its frame. As an analysis uses them (see
/// `ObjectMetricSettingsExt::belongs_to`). Annotations without a class label
/// are left out.
fn annotations_by_plane(
    annotations: &[ObjectMetricSettings],
    per_z_plane: bool,
    class_labels: &[PixelClassLabel],
) -> BTreeMap<(Option<i32>, i32), Vec<(Object, usize)>> {
    let mut groups: BTreeMap<(Option<i32>, i32), Vec<(Object, usize)>> = BTreeMap::new();
    for settings in annotations {
        let Some(label) = resolve_label(class_labels, settings.segmentation_class) else {
            continue;
        };
        let z = per_z_plane.then_some(settings.z_stack);
        if !settings.belongs_to(z, settings.t_stack) {
            continue;
        }
        groups
            .entry((z, settings.t_stack))
            .or_default()
            .push((Object::from_object_settings(settings.clone()), label));
    }
    groups
}

impl PixelTrainingJob {
    /// Runs synchronously on the calling thread - use `run_async` to run in
    /// the background the way pipeline execution does.
    pub fn run(
        &self,
        progress: Sender<TrainingProgressEvent>,
        cancel: Arc<AtomicBool>,
    ) -> Result<SavedClassifier, InternalErrors> {
        let AiLearningClassifierSettings::Pixel {
            feature_spec,
            class_labels,
            ..
        } = &self.settings.classifier
        else {
            return Err(InternalErrors::Internal(
                "PixelTrainingJob requires a Pixel classifier configuration".to_string(),
            ));
        };

        let trained_input_color = self.training_input_color(class_labels)?;
        // The image channels the features are computed on: the recipe's,
        // else `channel` (a model for the image a pipeline step gets).
        let wanted_channels: Vec<i32> = if feature_spec.image_channels.is_empty() {
            vec![self.channel]
        } else {
            feature_spec.image_channels.clone()
        };

        let _ = progress.send(TrainingProgressEvent::Started {
            total: self.images.len(),
        });

        // The samples, row-major (`n_features` values each).
        let mut rows: Vec<f32> = Vec::new();
        let mut labels: Vec<u32> = Vec::new();
        // The drawn object each sample comes from (what is held back).
        let mut groups: Vec<u32> = Vec::new();
        let mut next_group: u32 = 0;
        let mut n_features = 0;
        // Channels the recipe wants that an annotated image doesn't have
        // (its tiles are skipped), and whether one of those images is a
        // colour image - for an error naming the problem instead of "zero
        // samples" when nothing else could be trained on.
        let mut missing_channels: BTreeSet<i32> = BTreeSet::new();
        let mut missing_on_rgb = false;

        for (image_index, training_image) in self.images.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(InternalErrors::Cancelled);
            }

            if self.z_stack_handling == ZStackHandling::Volume3d {
                return Err(InternalErrors::InvalidArgument(
                    "Training on z-stacks as volumes (3D) isn't supported yet".into(),
                ));
            }
            let z_projection = self.z_stack_handling.z_projection();
            let plane_groups = annotations_by_plane(
                &training_image.labeled_objects,
                z_projection == ZProjection::None,
                class_labels,
            );

            // Each drawn object's group, in `plane_groups`' order.
            let object_groups: BTreeMap<(Option<i32>, i32), Vec<u32>> = plane_groups
                .iter()
                .map(|(key, objects)| {
                    let ids = (next_group..next_group + objects.len() as u32).collect();
                    next_group += objects.len() as u32;
                    (*key, ids)
                })
                .collect();

            if plane_groups.is_empty() {
                let _ = progress.send(TrainingProgressEvent::ItemCompleted {
                    index: image_index,
                    total: self.images.len(),
                });
                continue;
            }

            let Ok(reader) = ImageReader::new(&training_image.path, ReadMode::Default) else {
                let _ = progress.send(TrainingProgressEvent::ImageFailed {
                    path: training_image.path.clone(),
                });
                continue;
            };

            let image_meta = reader.get_image_meta();
            let Some(series_info) = image_meta.series.get(&training_image.series) else {
                let _ = progress.send(TrainingProgressEvent::ImageFailed {
                    path: training_image.path.clone(),
                });
                continue;
            };
            let Some(pyramid) = series_info.resolutions.get(&0) else {
                let _ = progress.send(TrainingProgressEvent::ImageFailed {
                    path: training_image.path.clone(),
                });
                continue;
            };

            let full_width = pyramid.width as usize;
            let full_height = pyramid.height as usize;
            let is_rgb = pyramid.is_rgb;
            let nr_of_bits = pyramid.nr_bits;
            let pixel_sizes = series_info.pixel_sizes.clone();
            let full_image_size = ImageSize {
                width: full_width,
                height: full_height,
            };

            let tiles = tile_grid(full_width, full_height, MAX_TILE_SIZE);
            let relevant_tiles: Vec<&ImageTile> = tiles
                .iter()
                .filter(|t| {
                    plane_groups
                        .values()
                        .flatten()
                        .any(|(o, _)| bbox_overlaps_tile(o.bbox, t))
                })
                .collect();

            let _ = progress.send(TrainingProgressEvent::ImageTilesScheduled {
                image_index,
                total_tiles: relevant_tiles.len(),
            });

            for (tile_index, tile) in relevant_tiles.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(InternalErrors::Cancelled);
                }

                // Only the planes (or projections) with annotations here.
                for (&(z, t), labeled_objects) in &plane_groups {
                    if !labeled_objects
                        .iter()
                        .any(|(o, _)| bbox_overlaps_tile(o.bbox, tile))
                    {
                        continue;
                    }
                    // Plane `z`, or the projection over every plane as the
                    // pipeline reads it.
                    let loaded_channels = reader.read_image_tile_combined(
                        training_image.series,
                        0, // base resolution - pyramid levels beyond 0 not handled yet
                        z_projection,
                        &z.map(|z| z..=z),
                        t,
                        Some(&wanted_channels),
                        tile,
                    )?;

                    // In the recipe's order; an image missing one is skipped.
                    let Some(images) = wanted_channels
                        .iter()
                        .map(|c| {
                            loaded_channels
                                .iter()
                                .find(|loaded| loaded.c_stack == *c)
                                .map(|loaded| loaded.image.clone())
                        })
                        .collect::<Option<Vec<_>>>()
                    else {
                        missing_channels.extend(wanted_channels.iter().filter(|c| {
                            !loaded_channels.iter().any(|loaded| loaded.c_stack == **c)
                        }));
                        missing_on_rgb |= is_rgb;
                        continue;
                    };

                    let loaded_size = images[0].size();
                    let tile_image_meta = PipelineImageMeta {
                        image_tile_info: ImageTile {
                            width: loaded_size.width,
                            height: loaded_size.height,
                            offset_x: tile.offset_x,
                            offset_y: tile.offset_y,
                        },
                        full_image_width: full_image_size,
                        is_rgb,
                        nr_of_bits,
                        pixel_sizes: pixel_sizes.clone(),
                    };

                    let ctx = PipelineContext::new_from_image(
                        PathBuf::new(),
                        tile_image_meta,
                        images[0].clone(),
                    )?;

                    let bank = compute_pixel_features_on(&ctx, feature_spec, &images)?;
                    // The same for every image (`training_input_color`).
                    n_features = bank.n_features();

                    let ids = &object_groups[&(z, t)];
                    for ((object, label), &group) in labeled_objects.iter().zip(ids) {
                        for (x, y) in masked_pixels_in_tile(object, tile) {
                            let local_x = x - tile.offset_x;
                            let local_y = y - tile.offset_y;
                            bank.push_features_at(local_x, local_y, &mut rows);
                            labels.push(*label as u32);
                            groups.push(group);
                        }
                    }
                }

                let _ = progress.send(TrainingProgressEvent::TileProcessed {
                    image_index,
                    tile_index,
                    total_tiles: relevant_tiles.len(),
                });
            }

            let _ = progress.send(TrainingProgressEvent::ItemCompleted {
                index: image_index,
                total: self.images.len(),
            });
        }

        if rows.is_empty() && !missing_channels.is_empty() {
            return Err(missing_channels_error(&missing_channels, missing_on_rgb));
        }

        let _ = progress.send(TrainingProgressEvent::Training);
        let n_classes = class_labels.len();
        let (classifier, stats, check) = training_job::fit_and_check(
            &self.settings.backend,
            &mut rows,
            n_features,
            &mut labels,
            &mut groups,
            n_classes,
            self.held_back,
            &progress,
            &cancel,
        )?;
        let _ = progress.send(TrainingProgressEvent::Finished { stats, check });

        let mut settings = self.settings.clone();
        if let AiLearningClassifierSettings::Pixel { input_color, .. } = &mut settings.classifier {
            *input_color = trained_input_color;
        }
        Ok(training_job::finish(settings, classifier))
    }

    /// The image kind every training image that contributes samples has in
    /// common - what the model gets stamped with and is restricted to. A
    /// mixed set is refused up front: colour and greyscale images produce
    /// feature vectors of different lengths, which can't be trained into one
    /// model. Images that can't be opened are left to the training loop,
    /// which reports them as failed.
    fn training_input_color(
        &self,
        class_labels: &[PixelClassLabel],
    ) -> Result<PixelInputColor, InternalErrors> {
        let mut first: Option<(&TrainingImage, bool)> = None;
        for training_image in &self.images {
            let has_samples = training_image
                .labeled_objects
                .iter()
                .any(|o| resolve_label(class_labels, o.segmentation_class).is_some());
            if !has_samples {
                continue;
            }
            let Ok(reader) = ImageReader::new(&training_image.path, ReadMode::Default) else {
                continue;
            };
            let Some(is_rgb) = reader
                .get_image_meta()
                .series
                .get(&training_image.series)
                .and_then(|series| series.resolutions.get(&0))
                .map(|pyramid| pyramid.is_rgb)
            else {
                continue;
            };
            match first {
                None => first = Some((training_image, is_rgb)),
                Some((first_image, first_is_rgb)) if first_is_rgb != is_rgb => {
                    let kind = |rgb: bool| if rgb { "a colour" } else { "a greyscale" };
                    return Err(InternalErrors::InvalidArgument(format!(
                        "The training images mix colour and greyscale images: '{}' is {} \
                         image, '{}' is {} image. A pixel classifier is trained for one kind \
                         only - annotate either only colour or only greyscale images.",
                        first_image.path.display(),
                        kind(first_is_rgb),
                        training_image.path.display(),
                        kind(is_rgb),
                    )));
                }
                Some(_) => {}
            }
        }
        Ok(match first {
            Some((_, true)) => PixelInputColor::Rgb,
            _ => PixelInputColor::Gray,
        })
    }

    /// Runs in a background thread, mirroring `JobExecutor::run_async`'s
    /// exact shape (progress channel + shared cancel flag) so the GUI can
    /// wire this up the same way it already wires up pipeline execution.
    pub fn run_async(
        self,
    ) -> (
        JoinHandle<Result<SavedClassifier, InternalErrors>>,
        Receiver<TrainingProgressEvent>,
        Arc<AtomicBool>,
    ) {
        training_job::spawn_training_job(self, Self::run)
    }
}

/// Training found no samples because the annotated images lack the image
/// channels the features are computed on - `on_rgb`: one of them is a colour
/// image, which an analysis reads as a single channel (0).
fn missing_channels_error(missing: &BTreeSet<i32>, on_rgb: bool) -> InternalErrors {
    let list = missing
        .iter()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let plural = if missing.len() == 1 { "" } else { "s" };
    InternalErrors::InvalidArgument(if on_rgb {
        format!(
            "The annotated images have no image channel {list}: a colour (RGB) image is one \
             channel (0) whose red, green and blue are all used - choose \"Image (RGB)\""
        )
    } else {
        format!(
            "The annotated images have no image channel{plural} {list} - choose channels the \
             images have"
        )
    })
}

fn resolve_label(class_labels: &[PixelClassLabel], class: SegmentationClass) -> Option<usize> {
    class_labels.iter().position(|l| l.class == class)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, ImageSize};
    use evanalyzer_cfg::settings::ai_learning_settings::AiLearningBackendSettings;
    use evanalyzer_cfg::settings::ai_learning_settings::RandomForestSettings;
    use evanalyzer_cfg::settings::meta_data::MetaData;

    fn gray_context(width: usize, height: usize, values: Vec<f32>) -> PipelineContext {
        let img = Image::<f32, 1>::new(ImageSize { width, height }, values).unwrap();
        PipelineContext::new_from_image_test(img).unwrap()
    }

    /// `values` interleaved as R, G, B per pixel.
    fn rgb_context(width: usize, height: usize, values: Vec<f32>) -> PipelineContext {
        let img = Image::<f32, 3>::new(ImageSize { width, height }, values).unwrap();
        PipelineContext::new_from_image_test_rgb(img).unwrap()
    }

    // -- resolve_label ---------------------------------------------------------

    /// A one-pixel annotation of class 1 on plane `z` of frame `t`.
    fn annotation(z: i32, t: i32, on_z_projection: bool) -> ObjectMetricSettings {
        let z_projection = match on_z_projection {
            true => ZProjection::MaxIntensity,
            false => ZProjection::None,
        };
        ObjectMetricSettings {
            segmentation_class: SegmentationClass(1),
            bbox: [0, 0, 0, 0],
            mask_data: bitvec::bitvec![u64, bitvec::order::Lsb0; 1],
            z_stack: z,
            t_stack: t,
            z_projection,
            ..Default::default()
        }
    }

    fn cell_label() -> Vec<PixelClassLabel> {
        vec![PixelClassLabel {
            class: SegmentationClass(1),
            name: "Cell".into(),
        }]
    }

    fn group_sizes(
        groups: &BTreeMap<(Option<i32>, i32), Vec<(Object, usize)>>,
    ) -> Vec<((Option<i32>, i32), usize)> {
        groups.iter().map(|(k, v)| (*k, v.len())).collect()
    }

    #[test]
    fn plane_by_plane_each_annotation_trains_on_its_own_plane_and_frame() {
        let annotations = [
            annotation(2, 0, false),
            annotation(2, 0, false),
            annotation(5, 1, false),
            annotation(0, 1, true),
        ];

        let groups = annotations_by_plane(&annotations, true, &cell_label());

        assert_eq!(
            group_sizes(&groups),
            vec![((Some(2), 0), 2), ((Some(5), 1), 1)],
            "the one drawn on a projection is left out"
        );
    }

    #[test]
    fn with_a_projection_every_annotation_trains_on_its_frame_s_projection() {
        let annotations = [
            annotation(2, 0, false),
            annotation(5, 0, false),
            annotation(0, 0, true),
            annotation(3, 1, false),
        ];

        let groups = annotations_by_plane(&annotations, false, &cell_label());

        assert_eq!(group_sizes(&groups), vec![((None, 0), 3), ((None, 1), 1)]);
    }

    #[test]
    fn annotations_without_a_label_train_nothing() {
        let mut unlabeled = annotation(0, 0, false);
        unlabeled.segmentation_class = SegmentationClass(9);
        assert!(annotations_by_plane(&[unlabeled], true, &cell_label()).is_empty());
    }

    #[test]
    fn resolve_label_finds_the_matching_class() {
        let labels = vec![
            PixelClassLabel {
                class: SegmentationClass(5),
                name: "Cell".into(),
            },
            PixelClassLabel {
                class: SegmentationClass(6),
                name: "Background".into(),
            },
        ];
        assert_eq!(resolve_label(&labels, SegmentationClass(6)), Some(1));
    }

    #[test]
    fn resolve_label_is_none_for_an_unconfigured_class() {
        let labels = vec![PixelClassLabel {
            class: SegmentationClass(5),
            name: "Cell".into(),
        }];
        assert_eq!(resolve_label(&labels, SegmentationClass(99)), None);
    }

    // -- compute_pixel_features / FeatureBank -----------------------------------

    #[test]
    fn compute_pixel_features_an_empty_step_chain_is_the_raw_pixel_value() {
        let ctx = gray_context(2, 2, vec![1.0, 2.0, 3.0, 4.0]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![]], // one raw channel, no preprocessing,
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();

        assert_eq!(bank.n_features(), 1);
        assert_eq!(bank.feature_vector_at(0, 0), vec![1.0]);
        assert_eq!(bank.feature_vector_at(1, 0), vec![2.0]);
        assert_eq!(bank.feature_vector_at(0, 1), vec![3.0]);
        assert_eq!(bank.feature_vector_at(1, 1), vec![4.0]);
    }

    /// Several image channels: every recipe entry on the first image, then
    /// every entry on the second; an image of another size is refused.
    #[test]
    fn compute_pixel_features_on_several_images_is_image_major() {
        use evanalyzer_cfg::settings::pipeline_command_settings::GaussianBlurSettings;
        let ctx = gray_context(2, 1, vec![1.0, 2.0]);
        let second = gray_context(2, 1, vec![7.0, 8.0]).image.clone();
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![
                vec![],
                vec![PreprocessingSteps::GaussianBlur(GaussianBlurSettings {
                    kernel_size: 3,
                    sigma: 1.0,
                })],
            ],
            image_channels: vec![0, 1],
            image_channel_names: Vec::new(),
        };
        let bank = compute_pixel_features_on(&ctx, &spec, &[ctx.image.clone(), second]).unwrap();
        assert_eq!(bank.n_features(), 4);
        let v = bank.feature_vector_at(0, 0);
        assert_eq!(
            (v[0], v[2]),
            (1.0, 7.0),
            "raw value of each image first in its block"
        );

        let other_size = gray_context(3, 1, vec![0.0; 3]).image.clone();
        assert!(compute_pixel_features_on(&ctx, &spec, &[ctx.image.clone(), other_size]).is_err());
    }

    #[test]
    fn compute_pixel_features_produces_one_channel_per_spec_entry() {
        let ctx = gray_context(2, 2, vec![1.0, 2.0, 3.0, 4.0]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![], vec![]], // two raw channels,
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();

        assert_eq!(bank.n_features(), 2);
        assert_eq!(bank.feature_vector_at(0, 0), vec![1.0, 1.0]);
    }

    #[test]
    fn compute_pixel_features_runs_a_single_preprocessing_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::EdgeDetectionSobelSettings;

        // A flat image has zero gradient everywhere - Sobel output should be
        // all zeros, which is enough to prove the step actually ran (as
        // opposed to `compute_channel`'s empty-chain shortcut being hit by
        // mistake) without needing to hand-verify a specific kernel result.
        let ctx = gray_context(3, 3, vec![5.0; 9]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::EdgeDetectionSobel(
                EdgeDetectionSobelSettings { kernel_size: 3 },
            )]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();

        assert_eq!(bank.n_features(), 1);
        assert_eq!(bank.feature_vector_at(1, 1), vec![0.0]);
    }

    #[test]
    fn compute_pixel_features_chains_multiple_steps_in_one_channel() {
        use evanalyzer_cfg::settings::pipeline_command_settings::GaussianBlurSettings;

        // Two GaussianBlur steps back to back on a non-flat image -
        // exercises `compute_channel`'s multi-step loop (every other test
        // here only ever runs zero or one step). The exact output value is
        // `GaussianBlur`'s own implementation detail (covered by its own
        // algorithm tests); this test's job is only to prove both steps
        // actually ran, checked by comparing against running the identical
        // step just once.
        #[rustfmt::skip]
        let values = vec![
            0.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 10.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ];
        let step = || {
            PreprocessingSteps::GaussianBlur(GaussianBlurSettings {
                kernel_size: 3,
                sigma: 1.0,
            })
        };

        let once = AiLearningPixelFeatureSettings {
            channels: vec![vec![step()]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };
        let twice = AiLearningPixelFeatureSettings {
            channels: vec![vec![step(), step()]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank_once = compute_pixel_features(&gray_context(4, 4, values.clone()), &once).unwrap();
        let bank_twice = compute_pixel_features(&gray_context(4, 4, values), &twice).unwrap();

        assert_eq!(bank_twice.n_features(), 1);
        assert_ne!(
            bank_once.feature_vector_at(2, 1),
            bank_twice.feature_vector_at(2, 1),
            "a second blur pass must further smooth the impulse, proving the chain didn't stop after the first step"
        );
    }

    #[test]
    fn compute_pixel_features_runs_a_laplacian_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::LaplacianSettings;

        // Must run without erroring - proves the Laplacian match arm in
        // `compute_channel` actually executes. The exact output value is
        // `Laplacian`'s own implementation detail (covered by its own
        // algorithm tests, see the earlier multi-step-chain test's comment
        // for why this test doesn't assert on it).
        let ctx = gray_context(3, 3, vec![5.0; 9]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::Laplacian(LaplacianSettings {
                kernel_size: 3,
            })]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();
        assert_eq!(bank.n_features(), 1);
    }

    #[test]
    fn compute_pixel_features_runs_a_structure_tensor_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            FiltersStructureTensorTensorModeSettings, StructureTensorSettings,
        };

        let ctx = gray_context(3, 3, vec![5.0; 9]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::StructureTensor(
                StructureTensorSettings {
                    mode: FiltersStructureTensorTensorModeSettings::EigenvaluesX,
                    kernel_size: 3,
                    sigma: 1.0,
                },
            )]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        // Must run without erroring - proves the StructureTensor match arm
        // in `compute_channel` actually executes.
        let bank = compute_pixel_features(&ctx, &spec).unwrap();
        assert_eq!(bank.n_features(), 1);
    }

    #[test]
    fn compute_pixel_features_runs_a_hessian_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            FiltersHessianHessianModeSettings, HessianSettings,
        };

        let ctx = gray_context(3, 3, vec![5.0; 9]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::Hessian(HessianSettings {
                mode: FiltersHessianHessianModeSettings::Determinant,
            })]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();
        assert_eq!(bank.n_features(), 1);
    }

    #[test]
    fn compute_pixel_features_runs_a_rank_filter_step() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            FiltersRankFilterRankFilterTypeSettings, RankFilterSettings,
        };

        let ctx = gray_context(3, 3, vec![5.0; 9]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::RankFilter(RankFilterSettings {
                radius: 1.0,
                filter_type: FiltersRankFilterRankFilterTypeSettings::Median,
            })]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();
        assert_eq!(bank.n_features(), 1);
        // A flat image's median is the flat value itself.
        assert_eq!(bank.feature_vector_at(1, 1), vec![5.0]);
    }

    // -- compute_pixel_features on colour images --------------------------------

    #[test]
    fn compute_pixel_features_computes_every_entry_per_colour_in_entry_major_order() {
        use evanalyzer_cfg::settings::pipeline_command_settings::EdgeDetectionSobelSettings;

        // Flat colour planes (R=1, G=2, B=3), so entry 1's Sobel is zero on
        // every plane - the values alone pin which feature came from where.
        let ctx = rgb_context(3, 3, [1.0, 2.0, 3.0].repeat(9));
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![
                vec![],
                vec![PreprocessingSteps::EdgeDetectionSobel(
                    EdgeDetectionSobelSettings { kernel_size: 3 },
                )],
            ],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();

        assert_eq!(bank.n_features(), 6);
        assert_eq!(
            bank.feature_vector_at(1, 1),
            vec![1.0, 2.0, 3.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn compute_pixel_features_reads_each_pixel_of_an_rgb_image_not_interleaved_data() {
        // The original bug: indexing the interleaved RGB buffer as if it
        // were greyscale gave pixel 1 the value of pixel 0's green.
        let ctx = rgb_context(2, 1, vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let bank = compute_pixel_features(&ctx, &spec).unwrap();

        assert_eq!(bank.feature_vector_at(0, 0), vec![0.1, 0.2, 0.3]);
        assert_eq!(bank.feature_vector_at(1, 0), vec![0.4, 0.5, 0.6]);
    }

    #[test]
    fn compute_pixel_features_runs_a_hessian_step_on_each_colour_of_an_rgb_image() {
        use evanalyzer_cfg::settings::pipeline_command_settings::{
            FiltersHessianHessianModeSettings, HessianSettings,
        };

        // Hessian only supports greyscale input - on an RGB image it used
        // to fail with a format mismatch. Each colour plane gets a
        // different pattern; the RGB result must equal running the step on
        // each plane as its own greyscale image.
        let (w, h) = (5, 5);
        let plane = |f: fn(usize, usize) -> f32| -> Vec<f32> {
            (0..w * h).map(|i| f(i % w, i / w)).collect()
        };
        let r = plane(|x, y| (x * x + y) as f32);
        let g = plane(|x, y| (x * y) as f32);
        let b = plane(|x, y| (y * y) as f32 - x as f32);
        let interleaved: Vec<f32> = (0..w * h).flat_map(|i| [r[i], g[i], b[i]]).collect();
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![PreprocessingSteps::Hessian(HessianSettings {
                mode: FiltersHessianHessianModeSettings::Determinant,
            })]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let rgb_bank = compute_pixel_features(&rgb_context(w, h, interleaved), &spec).unwrap();
        let per_plane: Vec<FeatureBank> = [r, g, b]
            .into_iter()
            .map(|p| compute_pixel_features(&gray_context(w, h, p), &spec).unwrap())
            .collect();

        assert_eq!(rgb_bank.n_features(), 3);
        for y in 0..h {
            for x in 0..w {
                let expected: Vec<f32> = per_plane
                    .iter()
                    .map(|bank| bank.feature_vector_at(x, y)[0])
                    .collect();
                assert_eq!(
                    rgb_bank.feature_vector_at(x, y),
                    expected,
                    "pixel ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn feature_bank_refuses_a_non_greyscale_channel() {
        let rgb = rgb_context(1, 1, vec![1.0, 2.0, 3.0]).image;

        let err = FeatureBank::new(1, 1, vec![rgb]).err().unwrap();

        assert!(matches!(err, InternalErrors::FormatMismatch { .. }));
    }

    #[test]
    fn feature_bank_refuses_a_channel_of_the_wrong_size() {
        let small = gray_context(1, 1, vec![1.0]).image;

        let err = FeatureBank::new(2, 2, vec![small]).err().unwrap();

        assert!(matches!(err, InternalErrors::FormatMismatch { .. }));
    }

    // -- PixelTrainingJob::run (paths that need no image I/O) ------------------

    fn empty_pixel_job() -> PixelTrainingJob {
        PixelTrainingJob {
            settings: AiLearningSettings {
                schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
                meta: MetaData::default(),
                backend: AiLearningBackendSettings::RandomForest(RandomForestSettings::default()),
                classifier: AiLearningClassifierSettings::Pixel {
                    feature_spec: AiLearningPixelFeatureSettings {
                        channels: vec![],
                        image_channels: Vec::new(),
                        image_channel_names: Vec::new(),
                    },
                    input_color: Default::default(),
                    class_labels: vec![PixelClassLabel {
                        class: SegmentationClass(1),
                        name: "Cell".into(),
                    }],
                },
            },
            images: vec![],
            channel: 0,
            z_stack_handling: ZStackHandling::SingleStack,
            held_back: Default::default(),
        }
    }

    #[test]
    fn run_errors_for_an_object_classifier_configuration() {
        let mut job = empty_pixel_job();
        job.settings.classifier = AiLearningClassifierSettings::Object {
            feature_spec: evanalyzer_cfg::settings::ai_learning_object_settings::AiLearningObjectFeatureSettings {
                metrics: vec![],
                ..Default::default()
            },
            class_labels: vec![],
        };
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let err = job.run(tx, cancel).unwrap_err();
        assert!(matches!(err, InternalErrors::Internal(_)));
    }

    #[test]
    fn run_with_no_images_fails_to_train_on_zero_samples() {
        let job = empty_pixel_job();
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let err = job.run(tx, cancel).unwrap_err();
        let InternalErrors::Internal(msg) = err else {
            panic!("expected Internal, got a different variant");
        };
        assert!(msg.contains("zero samples"));
    }

    #[test]
    fn run_returns_cancelled_when_the_flag_is_already_set_and_images_are_pending() {
        let mut job = empty_pixel_job();
        job.images.push(TrainingImage {
            path: PathBuf::from("does-not-exist.tif"),
            series: 0,
            labeled_objects: vec![],
        });
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(true));

        let err = job.run(tx, cancel).unwrap_err();
        assert!(matches!(err, InternalErrors::Cancelled));
    }

    #[test]
    fn run_skips_an_image_with_no_labeled_objects_without_touching_the_filesystem() {
        // `labeled_objects: vec![]` must be treated as "nothing to train from
        // in this image" and skipped *before* `ImageReader::new` is ever
        // called - proven here by pointing `path` at a file that doesn't
        // exist and getting the same "zero samples" error `run` gives for no
        // images at all, not an `ImageFailed`-driven one.
        let mut job = empty_pixel_job();
        job.images.push(TrainingImage {
            path: PathBuf::from("does-not-exist.tif"),
            series: 0,
            labeled_objects: vec![],
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let err = job.run(tx, cancel).unwrap_err();
        let InternalErrors::Internal(msg) = err else {
            panic!("expected Internal, got a different variant");
        };
        assert!(msg.contains("zero samples"));

        let events: Vec<_> = rx.iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::ItemCompleted { index: 0, .. })),
            "an image with no labeled objects still counts as processed"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::ImageFailed { .. })),
            "must be skipped before any file I/O is attempted, not reported as a failed read"
        );
    }

    #[test]
    fn run_skips_an_image_whose_objects_match_no_configured_class_label() {
        // Every object's `segmentation_class` fails to `resolve_label` -
        // `labeled_objects` collapses to empty the same way `vec![]` does
        // above, so this must also skip without any file I/O.
        use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;

        let mut job = empty_pixel_job(); // class_labels only configures SegmentationClass(1)
        job.images.push(TrainingImage {
            path: PathBuf::from("does-not-exist.tif"),
            series: 0,
            labeled_objects: vec![ObjectMetricSettings {
                segmentation_class: SegmentationClass(99), // not in class_labels
                ..Default::default()
            }],
        });
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let err = job.run(tx, cancel).unwrap_err();
        let InternalErrors::Internal(msg) = err else {
            panic!("expected Internal, got a different variant");
        };
        assert!(msg.contains("zero samples"));
    }

    // -- PixelTrainingJob::run (real image I/O) ---------------------------
    //
    // Everything above deliberately avoids touching the filesystem (see
    // this section's sibling above). This one real end-to-end run - reading
    // an actual fixture through scopeio, tiling it, computing features,
    // and fitting a classifier - is what exercises the rest of `run`'s body
    // (the tile grid / z-stack / `ImageReader` machinery around line
    // 197 onward) that no amount of synthetic-data unit testing reaches.

    use bitvec::prelude::*;
    use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;

    /// A `[x_min, y_min, x_max, y_max]` inclusive bbox, fully-filled mask -
    /// same construction as `ai_learning::utils::tests::square_object`, but
    /// building the settings type directly since `PixelTrainingJob::run`
    /// reconstructs an `Object` from `ObjectMetricSettings` itself.
    fn full_square_object_settings(
        id: u128,
        x_min: u32,
        y_min: u32,
        side: u32,
        segmentation_class: SegmentationClass,
    ) -> ObjectMetricSettings {
        let area = (side * side) as usize;
        ObjectMetricSettings {
            id: evanalyzer_cfg::core_types::ObjectId(id),
            segmentation_class,
            bbox: [x_min, y_min, x_min + side - 1, y_min + side - 1],
            mask_data: bitvec![u64, Lsb0; 1; area],
            area,
            ..Default::default()
        }
    }

    #[test]
    fn run_trains_end_to_end_against_a_real_image_fixture() {
        let fixture = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/multi-channel-4D-series.ome.tif"
        ));

        // Two small, non-overlapping, differently-classed regions in the
        // fixture's top-left corner - real pixel values, but the exact
        // values don't matter here (unlike `random_forest.rs`'s own fit
        // tests): this test's job is to prove the tile-reading/feature/fit
        // pipeline runs end to end, not that the model classifies well.
        let cell = full_square_object_settings(1, 0, 0, 2, SegmentationClass(1));
        let background = full_square_object_settings(2, 10, 10, 2, SegmentationClass(2));

        let mut job = empty_pixel_job();
        job.settings.classifier = AiLearningClassifierSettings::Pixel {
            feature_spec: AiLearningPixelFeatureSettings {
                channels: vec![vec![]], // raw pixel value,
                image_channels: Vec::new(),
                image_channel_names: Vec::new(),
            },
            input_color: Default::default(),
            class_labels: vec![
                PixelClassLabel {
                    class: SegmentationClass(1),
                    name: "Cell".into(),
                },
                PixelClassLabel {
                    class: SegmentationClass(2),
                    name: "Background".into(),
                },
            ],
        };
        job.images.push(TrainingImage {
            path: fixture,
            series: 0,
            labeled_objects: vec![cell, background],
        });

        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let saved = job.run(tx, cancel).unwrap();

        let AiLearningClassifierSettings::Pixel { class_labels, .. } = &saved.settings.classifier
        else {
            panic!("expected a Pixel classifier configuration to round-trip through `finish`");
        };
        assert_eq!(class_labels.len(), 2);
        assert_eq!(trained_input_color(&saved), PixelInputColor::Gray);

        let events: Vec<_> = rx.iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::Training))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::Finished { .. }))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::ImageTilesScheduled { total_tiles, .. } if *total_tiles > 0)),
            "the fixture image must actually get tiled and read, not silently skipped"
        );
    }

    fn trained_input_color(saved: &SavedClassifier) -> PixelInputColor {
        let AiLearningClassifierSettings::Pixel { input_color, .. } = &saved.settings.classifier
        else {
            panic!("expected a Pixel classifier");
        };
        *input_color
    }

    /// A 16x16 8-bit TIFF: the left half one colour, the right half another,
    /// so the two classes of `two_class_job` are separable.
    fn write_rgb_tiff(path: &std::path::Path) {
        let img = image::RgbImage::from_fn(16, 16, |x, _| {
            if x < 8 {
                image::Rgb([200, 20, 20])
            } else {
                image::Rgb([20, 200, 20])
            }
        });
        img.save(path).unwrap();
    }

    fn write_gray_tiff(path: &std::path::Path) {
        let img =
            image::GrayImage::from_fn(16, 16, |x, _| image::Luma([if x < 8 { 30 } else { 220 }]));
        img.save(path).unwrap();
    }

    /// Two classes, one 2x2 annotation per class (left half / right half)
    /// on every image in `paths`.
    fn two_class_job(paths: &[PathBuf]) -> PixelTrainingJob {
        let mut job = empty_pixel_job();
        job.settings.classifier = AiLearningClassifierSettings::Pixel {
            feature_spec: AiLearningPixelFeatureSettings {
                channels: vec![vec![]],
                image_channels: Vec::new(),
                image_channel_names: Vec::new(),
            },
            input_color: Default::default(),
            class_labels: vec![
                PixelClassLabel {
                    class: SegmentationClass(1),
                    name: "Left".into(),
                },
                PixelClassLabel {
                    class: SegmentationClass(2),
                    name: "Right".into(),
                },
            ],
        };
        for path in paths {
            job.images.push(TrainingImage {
                path: path.clone(),
                series: 0,
                labeled_objects: vec![
                    full_square_object_settings(1, 2, 2, 2, SegmentationClass(1)),
                    full_square_object_settings(2, 12, 12, 2, SegmentationClass(2)),
                ],
            });
        }
        job
    }

    #[test]
    fn run_trains_on_colour_images_and_marks_the_model_as_rgb() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("colour.tif");
        write_rgb_tiff(&path);

        let (tx, _rx) = std::sync::mpsc::channel();
        let saved = two_class_job(&[path])
            .run(tx, Arc::new(AtomicBool::new(false)))
            .unwrap();

        assert_eq!(trained_input_color(&saved), PixelInputColor::Rgb);
    }

    /// The image channels a training job is restricted to.
    fn with_image_channels(mut job: PixelTrainingJob, channels: Vec<i32>) -> PixelTrainingJob {
        if let AiLearningClassifierSettings::Pixel { feature_spec, .. } =
            &mut job.settings.classifier
        {
            feature_spec.image_channels = channels;
        }
        job
    }

    /// A colour image is channel 0 alone in an analysis: training on its
    /// "green" or "blue" channel (as a dialog listing R, G, B offered)
    /// names that, instead of failing with "zero samples" (bug 2026-11-11,
    /// tests/rgb/butterfly).
    #[test]
    fn run_on_a_colour_image_names_the_missing_colour_channel() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("colour.tif");
        write_rgb_tiff(&path);

        for channels in [vec![1], vec![0, 1, 2]] {
            let job = with_image_channels(two_class_job(std::slice::from_ref(&path)), channels);
            let (tx, _rx) = std::sync::mpsc::channel();
            let err = job.run(tx, Arc::new(AtomicBool::new(false))).err().unwrap();

            let InternalErrors::InvalidArgument(message) = err else {
                panic!("expected InvalidArgument, got {err:?}");
            };
            assert!(message.contains("Image (RGB)"), "{message}");
        }

        // Channel 0 - the whole colour image - trains.
        let job = with_image_channels(two_class_job(&[path]), vec![0]);
        let (tx, _rx) = std::sync::mpsc::channel();
        assert!(job.run(tx, Arc::new(AtomicBool::new(false))).is_ok());
    }

    #[test]
    fn run_on_a_gray_image_names_the_missing_channels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gray.tif");
        write_gray_tiff(&path);
        let job = with_image_channels(two_class_job(&[path]), vec![2, 3]);
        let (tx, _rx) = std::sync::mpsc::channel();

        let err = job.run(tx, Arc::new(AtomicBool::new(false))).err().unwrap();

        let InternalErrors::InvalidArgument(message) = err else {
            panic!("expected InvalidArgument, got {err:?}");
        };
        assert!(message.contains("no image channels 2, 3"), "{message}");
        assert!(!message.contains("RGB"), "{message}");
    }

    #[test]
    fn run_refuses_a_mix_of_colour_and_greyscale_training_images() {
        let dir = tempfile::tempdir().unwrap();
        let colour = dir.path().join("colour.tif");
        let gray = dir.path().join("gray.tif");
        write_rgb_tiff(&colour);
        write_gray_tiff(&gray);

        let (tx, _rx) = std::sync::mpsc::channel();
        let err = two_class_job(&[colour, gray])
            .run(tx, Arc::new(AtomicBool::new(false)))
            .err()
            .unwrap();

        let InternalErrors::InvalidArgument(message) = err else {
            panic!("expected InvalidArgument, got {err:?}");
        };
        assert!(
            message.contains("mix colour and greyscale images")
                && message.contains("colour.tif")
                && message.contains("gray.tif"),
            "{message}"
        );
    }

    /// The training samples the job reports in its `Finished` event.
    fn finished_samples(events: &[TrainingProgressEvent]) -> usize {
        events
            .iter()
            .find_map(|e| match e {
                TrainingProgressEvent::Finished {
                    stats: evanalyzer_cfg::core_types::TrainingStats::RandomForest { n_samples, .. },
                    ..
                } => Some(*n_samples),
                _ => None,
            })
            .expect("a Finished event with random forest stats")
    }

    /// A label image (`U32`) has no pixel features: it is refused, not read
    /// as intensities.
    #[test]
    fn compute_pixel_features_refuses_a_label_image() {
        use crate::ImageDimensionality;
        use crate::image::Point2d;
        let ctx = gray_context(1, 1, vec![0.0]);
        let labels = Arc::new(ImageContainer::U32(ManagedImage {
            data: Image::<u32, 1>::new(
                ImageSize {
                    width: 1,
                    height: 1,
                },
                vec![3],
            )
            .unwrap(),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        }));
        let spec = AiLearningPixelFeatureSettings {
            channels: vec![vec![]],
            image_channels: Vec::new(),
            image_channel_names: Vec::new(),
        };

        let err = compute_pixel_features_on(&ctx, &spec, &[labels])
            .err()
            .unwrap();

        assert!(
            matches!(&err, InternalErrors::FormatMismatch { expected, .. }
                if expected == "F32Gray or F32Rgb image for pixel features"),
            "{err:?}"
        );
    }

    /// Training on z-stacks as volumes is refused with a clear message -
    /// before any image is read (the path does not exist).
    #[test]
    fn run_refuses_training_on_z_stacks_as_volumes() {
        let mut job = two_class_job(&[PathBuf::from("does-not-exist.tif")]);
        job.z_stack_handling = ZStackHandling::Volume3d;
        let (tx, _rx) = std::sync::mpsc::channel();

        let err = job.run(tx, Arc::new(AtomicBool::new(false))).err().unwrap();

        let InternalErrors::InvalidArgument(message) = err else {
            panic!("expected InvalidArgument, got {err:?}");
        };
        assert!(
            message.contains("volumes (3D) isn't supported"),
            "{message}"
        );
    }

    /// An annotated image that can't be opened is reported as failed and
    /// contributes no samples - with no other image, nothing is trained.
    #[test]
    fn run_reports_an_unreadable_image_as_failed() {
        let path = PathBuf::from("does-not-exist.tif");
        let (tx, rx) = std::sync::mpsc::channel();

        let err = two_class_job(std::slice::from_ref(&path))
            .run(tx, Arc::new(AtomicBool::new(false)))
            .err()
            .unwrap();

        assert!(err.to_string().contains("zero samples"), "{err}");
        let events: Vec<_> = rx.iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::ImageFailed { path: p } if *p == path)),
            "{events:?}"
        );
    }

    /// An image without the series the annotations name is reported as
    /// failed, not read from another series.
    #[test]
    fn run_reports_an_image_without_the_annotated_series_as_failed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gray.tif");
        write_gray_tiff(&path);
        let mut job = two_class_job(std::slice::from_ref(&path));
        job.images[0].series = 5; // a plain TIFF has series 0 only
        let (tx, rx) = std::sync::mpsc::channel();

        let err = job.run(tx, Arc::new(AtomicBool::new(false))).err().unwrap();

        assert!(err.to_string().contains("zero samples"), "{err}");
        let events: Vec<_> = rx.iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, TrainingProgressEvent::ImageFailed { path: p } if *p == path)),
            "{events:?}"
        );
    }

    /// Two greyscale images train one greyscale model on the samples of
    /// both: 2 annotations of 2x2 pixels each per image = 8, so 16.
    #[test]
    fn run_trains_on_several_greyscale_images_together() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.tif");
        let second = dir.path().join("second.tif");
        write_gray_tiff(&first);
        write_gray_tiff(&second);
        let (tx, rx) = std::sync::mpsc::channel();

        let saved = two_class_job(&[first, second])
            .run(tx, Arc::new(AtomicBool::new(false)))
            .unwrap();

        assert_eq!(trained_input_color(&saved), PixelInputColor::Gray);
        assert_eq!(finished_samples(&rx.iter().collect::<Vec<_>>()), 16);
    }

    /// A recipe naming its image channel reads that channel: channel 0 of
    /// a greyscale TIFF gives the same 8 samples as the step's own image.
    #[test]
    fn run_reads_the_image_channels_the_recipe_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gray.tif");
        write_gray_tiff(&path);
        let mut job = two_class_job(&[path]);
        job.channel = 7; // ignored: the recipe names its channels
        if let AiLearningClassifierSettings::Pixel { feature_spec, .. } =
            &mut job.settings.classifier
        {
            feature_spec.image_channels = vec![0];
        }
        let (tx, rx) = std::sync::mpsc::channel();

        job.run(tx, Arc::new(AtomicBool::new(false))).unwrap();

        assert_eq!(finished_samples(&rx.iter().collect::<Vec<_>>()), 8);
    }

    /// `run_async` runs the job on its own thread, streams its progress and
    /// hands back its result through the join handle.
    #[test]
    fn run_async_trains_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gray.tif");
        write_gray_tiff(&path);

        let (handle, rx, cancel) = two_class_job(&[path]).run_async();
        let saved = handle.join().unwrap().unwrap();

        assert!(!cancel.load(Ordering::Relaxed));
        assert_eq!(trained_input_color(&saved), PixelInputColor::Gray);
        let events: Vec<_> = rx.iter().collect();
        assert!(matches!(
            events.first(),
            Some(TrainingProgressEvent::Started { total: 1 })
        ));
        assert_eq!(finished_samples(&events), 8);
    }
}
