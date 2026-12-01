//! # deep_learning
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Training a deep-learning network (SpotNet; U-Net, StarDist, Cellpose
//! later) on the project's annotations - one job for every network, the
//! model a setting.
//!
//! Shared by every network:
//!
//! - the annotations grouped by the image plane they belong to (as an
//!   analysis uses them, `ObjectMetricSettingsExt::belongs_to`);
//! - the **samples**: the region around each training or validation area
//!   plus a halo of half the network's receptive field (overlapping ones
//!   joined) - not the whole image, so a whole slide with a few areas is
//!   read only there;
//! - each sample read when the network asks for it (`nn`'s `Dataset`: one
//!   at a time, never all in RAM), its areas rasterised into masks;
//! - progress, cancel, the stats and the trained model.
//!
//! Per network only the step from a sample's annotations to the network's
//! labels (SpotNet: its annotations as spots, a shape at its centre).

use crate::ZProjection;
use crate::ai_learning::training_job::{self, TrainingImage};
use crate::ai_learning::utils::mask_pixels_in_tile;
use crate::image::{ImageReader, ImageTile, ReadMode};
use crate::object::annotation_plane::ObjectMetricSettingsExt;
use evanalyzer_cfg::core_types::{
    HeldBackCount, InternalErrors, NetworkCheck, ObjectClass, TrainingProgressEvent, TrainingStats,
};
use evanalyzer_cfg::settings::deep_learning_settings::{
    DeepLearningDevice, DeepLearningModelKind, DeepLearningSettings, NetworkTrainingSettings,
    ValidationSettings,
};
use evanalyzer_cfg::settings::images_settings::ZStackHandling;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_nn::NnError;
use evanalyzer_nn::augment::AugmentParams;
use evanalyzer_nn::model::spotnet::{Spot, SpotLabels, SpotNetModel, SpotNetTrainParams};
use evanalyzer_nn::model::{Dataset, Model, OwnedImage, Trainable};
use evanalyzer_nn::train::{
    HeldBack, HeldBackScore, NetworkTrainParams, TrainControl, TrainDevice, TrainProgress,
    TrainStats, Trained, Validation,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

/// Which network a job trains, with its settings.
#[derive(Debug, Clone, PartialEq)]
pub enum DeepLearningModel {
    SpotNet(SpotNetTrainParams),
}

/// One set: a class marked on the channels the network reads it from.
/// All sets of a job train one model together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepLearningSet {
    /// What the network learns to find (SpotNet: every annotation is a
    /// spot, a drawn shape one at its centre).
    pub objects: ObjectClass,
    /// The image channels the network gets, in its input order (SpotNet:
    /// the spot channel, then the reference channel if the model has one) -
    /// the same count in every set.
    pub channels: Vec<i32>,
}

/// The area classes a training reads - shared by every set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeepLearningClasses {
    /// The training areas: inside every object must be annotated; outside
    /// nothing is learned. An image plane without one counts as fully
    /// annotated; `None`: every plane does.
    pub area: Option<ObjectClass>,
    /// The validation areas the user drew - never trained on; `None`
    /// without a class for them.
    pub validation: Option<ObjectClass>,
}

/// Trains a deep-learning network on annotated images.
#[derive(Debug, Clone)]
pub struct DeepLearningTrainingJob {
    pub model: DeepLearningModel,
    /// A model file to fine-tune; `None`: new weights.
    pub start: Option<PathBuf>,
    /// The images learned from (with their annotations of the classes; an
    /// image without any is learned as having no objects).
    pub images: Vec<TrainingImage>,
    /// The images only checked on, never learned from: each whole as a
    /// validation area (its annotations of the objects class the truth).
    pub validation_images: Vec<TrainingImage>,
    /// What it learns from: every set the same share of the training, each
    /// checked on its own.
    pub sets: Vec<DeepLearningSet>,
    pub classes: DeepLearningClasses,
    /// How the analyses handle z-stacks: which plane each annotation is
    /// trained on (as the pixel classifier).
    pub z_stack_handling: ZStackHandling,
    /// The same images, annotations, settings and seed give the same model.
    pub seed: u64,
    /// The CPU or a GPU (the CPU when it doesn't exist).
    pub device: TrainDevice,
}

/// A trained model, ready to be saved.
pub trait TrainedModel: Send {
    /// Writes its model file (`.safetensors`).
    fn save(&self, path: &Path) -> Result<(), InternalErrors>;
    /// Its model file's bytes.
    fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors>;
}

impl<M: Trainable> TrainedModel for M {
    fn save(&self, path: &Path) -> Result<(), InternalErrors> {
        Trainable::save(self, path).map_err(nn_error)
    }

    fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors> {
        Trainable::to_bytes(self).map_err(nn_error)
    }
}

/// A finished training: the model to save and what the panel shows.
pub struct TrainedNetwork {
    pub model: Box<dyn TrainedModel>,
    pub stats: TrainingStats,
}

impl std::fmt::Debug for TrainedNetwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrainedNetwork")
            .field("stats", &self.stats)
            .finish_non_exhaustive()
    }
}

/// One sample: a rectangle of one image plane and the annotations on it.
#[derive(Debug, Clone)]
struct Region {
    /// The job's images, then its validation images.
    image: usize,
    /// The plane (`None`: the z-projection) and frame.
    z: Option<i32>,
    t: i32,
    tile: ImageTile,
    /// The whole plane, no training area on it: every pixel counts as
    /// annotated (its spots all marked).
    fully_marked: bool,
    /// The whole plane of a validation image: only checked on.
    held_back: bool,
    /// The annotations of the job's classes reaching into the rectangle.
    annotations: Vec<ObjectMetricSettings>,
}

impl DeepLearningTrainingJob {
    /// The job of the Deep-Learning tab's `settings` on `images` - or why
    /// they can't train: no set, classes unset or the same twice, a set
    /// twice, channels the network can't take.
    pub fn from_settings(
        settings: &DeepLearningSettings,
        images: Vec<TrainingImage>,
        z_stack_handling: ZStackHandling,
    ) -> Result<Self, InternalErrors> {
        let bad = |what: String| Err(InternalErrors::InvalidArgument(what));
        let classes = settings.classes;
        let Some(first) = settings.sets.first() else {
            return bad("Add a class to learn".into());
        };
        if settings
            .sets
            .iter()
            .any(|s| s.objects == ObjectClass::Unset)
        {
            return bad("Choose the class to learn".into());
        }
        let areas: Vec<ObjectClass> = classes.area.into_iter().chain(classes.validation).collect();
        if areas.len() == 2 && areas[0] == areas[1]
            || settings.sets.iter().any(|s| areas.contains(&s.objects))
        {
            return bad(
                "The classes to learn, the training areas and the validation areas need \
                 different classes"
                    .into(),
            );
        }
        for (i, set) in settings.sets.iter().enumerate() {
            if settings.sets[..i].contains(set) {
                return bad("The same class on the same channels is learned twice".into());
            }
        }
        let inputs = first.channels.len();
        if settings.sets.iter().any(|s| s.channels.len() != inputs) {
            return bad("Every class to learn needs the same number of channels".into());
        }
        let model = match settings.model {
            DeepLearningModelKind::SpotNet => {
                if !(1..=2).contains(&inputs) {
                    return bad(format!(
                        "SpotNet takes the spot channel and at most one reference channel, not \
                         {inputs} channels"
                    ));
                }
                DeepLearningModel::SpotNet(SpotNetTrainParams::new(
                    network_params(&settings.training),
                    inputs,
                ))
            }
        };
        Ok(Self {
            model,
            start: settings.start_from.clone(),
            images,
            validation_images: Vec::new(),
            sets: settings
                .sets
                .iter()
                .map(|s| DeepLearningSet {
                    objects: s.objects,
                    channels: s.channels.clone(),
                })
                .collect(),
            classes: DeepLearningClasses {
                area: classes.area,
                validation: classes.validation,
            },
            z_stack_handling,
            seed: settings.seed,
            device: match settings.device {
                DeepLearningDevice::Gpu => TrainDevice::Gpu(0),
                DeepLearningDevice::Cpu => TrainDevice::Cpu,
            },
        })
    }

    /// Runs synchronously on the calling thread - use [`Self::run_async`]
    /// to run in the background. `cancel`: end without a model; `stop`: end
    /// after the current epoch with the best model so far.
    pub fn run(
        &self,
        progress: Sender<TrainingProgressEvent>,
        cancel: Arc<AtomicBool>,
        stop: Arc<AtomicBool>,
    ) -> Result<TrainedNetwork, InternalErrors> {
        if self.z_stack_handling == ZStackHandling::Volume3d {
            return Err(InternalErrors::InvalidArgument(
                "Training on z-stacks as volumes (3D) isn't supported yet".into(),
            ));
        }
        match &self.model {
            DeepLearningModel::SpotNet(params) => {
                let halo = self.spotnet_halo(params)?;
                self.train::<SpotNetModel>(params, halo, spot_labels, progress, &cancel, &stop)
            }
        }
    }

    /// Runs in a background thread (progress channel + shared cancel flag,
    /// as the classifier trainings) - plus the stop flag ("Stop and keep
    /// best").
    pub fn run_async(
        self,
    ) -> (
        JoinHandle<Result<TrainedNetwork, InternalErrors>>,
        Receiver<TrainingProgressEvent>,
        Arc<AtomicBool>,
        Arc<AtomicBool>,
    ) {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_job = Arc::clone(&stop);
        let (handle, events, cancel) =
            training_job::spawn_training_job(self, move |job, progress, cancel| {
                job.run(progress, cancel, stop_job)
            });
        (handle, events, cancel, stop)
    }

    /// Half the receptive field of the network that will be trained: the
    /// file's when fine-tuning (its architecture stays), else the settings'.
    fn spotnet_halo(&self, params: &SpotNetTrainParams) -> Result<usize, InternalErrors> {
        let network = match &self.start {
            Some(file) => {
                <SpotNetModel as Model>::header(file)
                    .map_err(nn_error)?
                    .settings
                    .network
            }
            None => params.network.clone(),
        };
        Ok(network.receptive_field() / 2)
    }

    /// The shared part: the samples, nn's training of `M`, the result.
    /// `labels` makes a sample's labels for `M` from its annotations.
    fn train<M: Trainable>(
        &self,
        params: &M::TrainParams,
        halo: usize,
        labels: Labels<M::Target>,
        progress: Sender<TrainingProgressEvent>,
        cancel: &AtomicBool,
        stop: &AtomicBool,
    ) -> Result<TrainedNetwork, InternalErrors> {
        // Images without objects teach "none here" - but only with some
        // objects to learn from, in every set.
        for (i, set) in self.sets.iter().enumerate() {
            let objects = self
                .images
                .iter()
                .flat_map(|image| &image.labeled_objects)
                .any(|a| !a.exclude_from_training && a.object_class.contains(&set.objects));
            if !objects {
                let which = if self.sets.len() > 1 {
                    format!(" of set {}", i + 1)
                } else {
                    String::new()
                };
                return Err(InternalErrors::InvalidArgument(format!(
                    "No annotations of the class to learn{which} on the training images"
                )));
            }
        }
        let regions = self.regions(halo)?;
        let _ = progress.send(TrainingProgressEvent::Started {
            total: regions.len() * self.sets.len(),
        });
        let samples = Samples {
            job: self,
            regions: &regions,
            labels,
        };
        let _ = progress.send(TrainingProgressEvent::Training);
        let report = |p: TrainProgress| {
            if let TrainProgress::Epoch {
                epoch,
                total_epochs,
                train_loss,
                val_loss,
                held_back,
                held_back_sets,
            } = p
            {
                let _ = progress.send(TrainingProgressEvent::Epoch {
                    epoch,
                    total_epochs,
                    train_loss,
                    val_loss,
                    held_back: held_back.as_ref().map(count_of),
                    held_back_sets: held_back_sets.iter().map(count_of).collect(),
                });
            }
        };
        let control = TrainControl {
            progress: &report,
            cancel,
            stop: Some(stop),
            seed: self.seed,
            device: self.device,
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
        };
        let trained = M::train(self.start.as_deref(), &samples, params, &control);
        if cancel.load(Ordering::Relaxed) {
            return Err(InternalErrors::Cancelled);
        }
        let Trained {
            model,
            stats,
            held_back,
        } = trained.map_err(nn_error)?;
        let stats = network_stats(stats, held_back);
        let _ = progress.send(TrainingProgressEvent::Finished {
            stats: stats.clone(),
            check: None,
        });
        Ok(TrainedNetwork {
            model: Box::new(model),
            stats,
        })
    }

    /// The samples: per image and plane, the rectangles around its
    /// training and validation areas plus `halo` (within the image),
    /// overlapping ones joined - or, on a plane without a training area,
    /// the whole plane, fully marked.
    fn regions(&self, halo: usize) -> Result<Vec<Region>, InternalErrors> {
        let per_z_plane = self.z_stack_handling.z_projection() == ZProjection::None;
        let mut regions = Vec::new();
        let all = self
            .images
            .iter()
            .map(|image| (image, false))
            .chain(self.validation_images.iter().map(|image| (image, true)));
        for (image, (training_image, held_back)) in all.enumerate() {
            let mut planes =
                self.annotations_by_plane(&training_image.labeled_objects, per_z_plane);
            if planes.is_empty() {
                // Marked without annotations: no objects on it (its first
                // plane, or the projection).
                planes.insert((per_z_plane.then_some(0), 0), Vec::new());
            }
            let (width, height) = image_size(training_image)?;
            for ((z, t), annotations) in planes {
                let has_training_area = !held_back
                    && self.classes.area.is_some_and(|area| {
                        annotations.iter().any(|a| a.object_class.contains(&area))
                    });
                let rects = if has_training_area {
                    join_overlapping(
                        annotations
                            .iter()
                            .filter(|a| self.is_area(a))
                            .map(|a| around(a.bbox, halo, width, height))
                            .collect(),
                    )
                } else {
                    vec![[0, 0, width - 1, height - 1]]
                };
                for [x0, y0, x1, y1] in rects {
                    let tile = ImageTile {
                        offset_x: x0,
                        offset_y: y0,
                        width: x1 - x0 + 1,
                        height: y1 - y0 + 1,
                    };
                    let annotations = annotations
                        .iter()
                        .filter(|a| overlaps(a.bbox, &tile))
                        .cloned()
                        .collect();
                    regions.push(Region {
                        image,
                        z,
                        t,
                        tile,
                        fully_marked: !has_training_area,
                        held_back,
                        annotations,
                    });
                }
            }
        }
        Ok(regions)
    }

    /// The annotations of the job's classes by the plane they are trained
    /// on: `(Some(z), t)` plane by plane, `(None, t)` on the z-projection.
    fn annotations_by_plane(
        &self,
        annotations: &[ObjectMetricSettings],
        per_z_plane: bool,
    ) -> BTreeMap<(Option<i32>, i32), Vec<ObjectMetricSettings>> {
        let classes = self.classes;
        let mut planes: BTreeMap<(Option<i32>, i32), Vec<ObjectMetricSettings>> = BTreeMap::new();
        for a in annotations.iter().filter(|a| !a.exclude_from_training) {
            let ours = self
                .sets
                .iter()
                .any(|s| a.object_class.contains(&s.objects))
                || classes.area.is_some_and(|c| a.object_class.contains(&c))
                || classes
                    .validation
                    .is_some_and(|v| a.object_class.contains(&v));
            let z = per_z_plane.then_some(a.z_stack);
            if ours && a.belongs_to(z, a.t_stack) {
                planes.entry((z, a.t_stack)).or_default().push(a.clone());
            }
        }
        planes
    }

    /// A training or validation area.
    fn is_area(&self, a: &ObjectMetricSettings) -> bool {
        self.classes
            .area
            .is_some_and(|c| a.object_class.contains(&c))
            || self
                .classes
                .validation
                .is_some_and(|v| a.object_class.contains(&v))
    }
}

/// The tab's training settings as nn's.
fn network_params(training: &NetworkTrainingSettings) -> NetworkTrainParams {
    let a = &training.augmentation;
    NetworkTrainParams {
        epochs: training.epochs,
        patches_per_epoch: training.patches_per_epoch,
        batch_size: training.batch_size,
        patch_size: training.patch_size,
        learning_rate: training.learning_rate,
        augment: AugmentParams {
            rotate: a.rotate,
            flip: a.flip,
            brightness: (a.brightness_low, a.brightness_high),
            max_channel_shift: a.max_channel_shift,
            zoom: a.zoom,
            contrast: a.contrast,
            noise: a.noise,
        },
        validation: match training.validation {
            ValidationSettings::Auto { fraction } => Validation::Auto { fraction },
            ValidationSettings::Areas => Validation::Areas,
            ValidationSettings::Off => Validation::Off,
        },
        patience: training.patience,
    }
}

/// The full-resolution size of a training image's series.
fn image_size(training_image: &TrainingImage) -> Result<(usize, usize), InternalErrors> {
    let cannot = || {
        InternalErrors::InvalidArgument(format!(
            "The training image '{}' can't be read",
            training_image.path.display()
        ))
    };
    let reader = ImageReader::new(&training_image.path, ReadMode::Default).map_err(|_| cannot())?;
    let meta = reader.get_image_meta();
    let pyramid = meta
        .series
        .get(&training_image.series)
        .and_then(|s| s.resolutions.get(&0))
        .ok_or_else(cannot)?;
    Ok((pyramid.width as usize, pyramid.height as usize))
}

/// `bbox` (`[x_min, y_min, x_max, y_max]`, inclusive) grown by `halo` on
/// every side, within a `width x height` image.
fn around(bbox: [u32; 4], halo: usize, width: usize, height: usize) -> [usize; 4] {
    let [x0, y0, x1, y1] = bbox.map(|v| v as usize);
    [
        x0.saturating_sub(halo),
        y0.saturating_sub(halo),
        (x1 + halo).min(width.saturating_sub(1)),
        (y1 + halo).min(height.saturating_sub(1)),
    ]
}

/// Rectangles (inclusive) with every overlapping pair joined into their
/// bounding box, until none overlap.
fn join_overlapping(mut rects: Vec<[usize; 4]>) -> Vec<[usize; 4]> {
    let touch = |a: &[usize; 4], b: &[usize; 4]| {
        a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
    };
    let mut joined = true;
    while joined {
        joined = false;
        'outer: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if touch(&rects[i], &rects[j]) {
                    let b = rects.swap_remove(j);
                    let a = &mut rects[i];
                    *a = [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ];
                    joined = true;
                    break 'outer;
                }
            }
        }
    }
    rects.sort_unstable();
    rects
}

fn overlaps(bbox: [u32; 4], tile: &ImageTile) -> bool {
    crate::ai_learning::utils::bbox_overlaps_tile(bbox, tile)
}

/// A model's labels of a region for one set.
type Labels<T> = fn(&Region, &DeepLearningSet, &DeepLearningClasses) -> T;

/// The job's regions as nn's training samples - each read when asked for,
/// once per set: sample `i` is region `i / sets` read for set `i % sets`
/// (one set: sample `i` is region `i`).
struct Samples<'a, T> {
    job: &'a DeepLearningTrainingJob,
    regions: &'a [Region],
    labels: Labels<T>,
}

impl<T> Dataset<T> for Samples<'_, T> {
    fn len(&self) -> usize {
        self.regions.len() * self.job.sets.len()
    }

    /// The region's channels of the sample's set (in its order) and its
    /// labels.
    fn get(&self, index: usize) -> Result<(OwnedImage, T), NnError> {
        let region = &self.regions[self.place(index)];
        let set = &self.job.sets[self.set(index)];
        let image = read_region(self.job, region, &set.channels)
            .map_err(|e| NnError::InvalidInput(e.to_string()))?;
        Ok((image, (self.labels)(region, set, &self.job.classes)))
    }

    fn sets(&self) -> usize {
        self.job.sets.len()
    }

    fn set(&self, index: usize) -> usize {
        index % self.job.sets.len()
    }

    fn place(&self, index: usize) -> usize {
        index / self.job.sets.len()
    }
}

/// `channels` of `region`, one plane after the other.
fn read_region(
    job: &DeepLearningTrainingJob,
    region: &Region,
    channels: &[i32],
) -> Result<OwnedImage, InternalErrors> {
    let training_image = job
        .images
        .iter()
        .chain(&job.validation_images)
        .nth(region.image)
        .expect("a region's image is the job's");
    read_plane(
        job,
        &training_image.path,
        training_image.series,
        region.z,
        region.t,
        &region.tile,
        channels,
    )
}

/// `channels` of `tile` of an image plane (`z` `None`: the z-projection),
/// one plane after the other.
fn read_plane(
    job: &DeepLearningTrainingJob,
    image: &Path,
    series: i32,
    z: Option<i32>,
    t: i32,
    tile: &ImageTile,
    channels: &[i32],
) -> Result<OwnedImage, InternalErrors> {
    let path = image.display();
    let reader = ImageReader::new(image, ReadMode::Default).map_err(|_| {
        InternalErrors::InvalidArgument(format!("The training image '{path}' can't be read"))
    })?;
    let loaded = reader.read_image_tile_combined(
        series,
        0,
        job.z_stack_handling.z_projection(),
        &z.map(|z| z..=z),
        t,
        Some(&channels.to_vec()),
        tile,
    )?;
    let (width, height) = (tile.width, tile.height);
    let mut data = Vec::with_capacity(channels.len() * width * height);
    for &channel in channels {
        let Some(found) = loaded.iter().find(|l| l.c_stack == channel) else {
            return Err(InternalErrors::InvalidArgument(format!(
                "The training image '{path}' has no channel {channel}"
            )));
        };
        let pixels = match found.image.as_ref() {
            crate::image::ImageContainer::F32Gray(img) => img.as_slice(),
            _ => {
                return Err(InternalErrors::InvalidArgument(format!(
                    "Channel {channel} of '{path}' is no grey image - a network is trained on \
                     grey channels"
                )));
            }
        };
        if pixels.len() != width * height {
            return Err(InternalErrors::Internal(format!(
                "Channel {channel} of '{path}': {} pixels read for a {width} x {height} region",
                pixels.len()
            )));
        }
        data.extend_from_slice(pixels);
    }
    Ok(OwnedImage {
        width,
        height,
        channels: channels.len(),
        data,
    })
}

/// `true` on the pixels of `region` covered by an annotation of `class`.
fn area_mask(region: &Region, class: ObjectClass) -> Vec<bool> {
    let tile = &region.tile;
    let mut mask = vec![false; tile.width * tile.height];
    for a in region
        .annotations
        .iter()
        .filter(|a| a.object_class.contains(&class))
    {
        for (x, y) in mask_pixels_in_tile(&a.mask_data, a.bbox, tile) {
            mask[(y - tile.offset_y) * tile.width + (x - tile.offset_x)] = true;
        }
    }
    mask
}

/// SpotNet's labels of a region for `set`: every annotation of its objects
/// class as a spot at its centre (a one-pixel one at its pixel's centre, a
/// drawn shape at the centre of its pixels), the training and validation
/// areas as masks.
fn spot_labels(
    region: &Region,
    set: &DeepLearningSet,
    classes: &DeepLearningClasses,
) -> SpotLabels {
    let tile = &region.tile;
    let spots = region
        .annotations
        .iter()
        .filter(|a| a.object_class.contains(&set.objects))
        .filter_map(|a| {
            let [x, y] = a.centre();
            let (x, y) = (x - tile.offset_x as f32, y - tile.offset_y as f32);
            let inside =
                (0.0..tile.width as f32).contains(&x) && (0.0..tile.height as f32).contains(&y);
            inside.then_some(Spot { x, y })
        })
        .collect();
    SpotLabels {
        width: tile.width,
        height: tile.height,
        spots,
        area: match classes.area {
            Some(area) if !region.fully_marked => area_mask(region, area),
            _ => vec![true; tile.width * tile.height],
        },
        validation: match classes.validation {
            _ if region.held_back => vec![true; tile.width * tile.height],
            Some(v) => area_mask(region, v),
            None => vec![false; tile.width * tile.height],
        },
    }
}

/// nn's stats and check as the panel's.
fn network_stats(stats: TrainStats, held_back: HeldBack) -> TrainingStats {
    let (epochs_run, total_epochs, final_train_loss, final_val_loss) = match stats {
        TrainStats::Epochs {
            epochs_run,
            total_epochs,
            final_train_loss,
            final_val_loss,
            ..
        } => (epochs_run, total_epochs, final_train_loss, final_val_loss),
        _ => (0, 0, f32::NAN, None),
    };
    let check = match held_back {
        HeldBack::Scored { epoch, score, sets } => NetworkCheck::Scored {
            epoch,
            annotated: score.annotated,
            found: score.found,
            matched: score.matched,
            sets: sets.iter().map(count_of).collect(),
        },
        HeldBack::Off => NetworkCheck::Off,
        HeldBack::TooFewImages { images } => NetworkCheck::TooFewImages { images },
        HeldBack::NoAnnotations { images } => NetworkCheck::NoAnnotations { images },
    };
    TrainingStats::Network {
        epochs_run,
        total_epochs,
        final_train_loss,
        final_val_loss,
        check,
    }
}

/// nn's check as the panel's counts.
fn count_of(score: &HeldBackScore) -> HeldBackCount {
    HeldBackCount {
        annotated: score.annotated,
        found: score.found,
        matched: score.matched,
    }
}

fn nn_error(e: NnError) -> InternalErrors {
    match e {
        NnError::Cancelled => InternalErrors::Cancelled,
        NnError::InvalidInput(m) => InternalErrors::InvalidArgument(m),
        other => InternalErrors::Generic(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
