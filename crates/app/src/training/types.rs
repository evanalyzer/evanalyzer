//! # training
//!
//! Classifier training as front ends see it: the request parameters and the
//! handle to a running training (events, cancel, trained model).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::jobs::CancelHandle;
use evanalyzer_cfg::core_types::{InternalErrors, TrainingProgressEvent};
use evanalyzer_cfg::settings::ai_learning_settings::AiLearningSettings;
use evanalyzer_cfg::settings::images_settings::{ImageEntry, TrainingRole, ZStackHandling};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::SavedClassifier;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// Which of the project's images a training uses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainingImages {
    /// The images marked in the images list (`ImageReview::training`):
    /// learned from or checked on. None marked: none - never an implicit
    /// "every annotated image".
    #[default]
    Marked,
    /// Only this image (as the project's image list has it), learned from
    /// whatever is marked - its own validation areas check it.
    Only(PathBuf),
}

impl TrainingImages {
    /// What the training uses the image at `rel` for; `None`: not used.
    pub fn role(&self, rel: &Path, entry: &ImageEntry) -> Option<TrainingRole> {
        match self {
            Self::Marked => entry.review.training,
            Self::Only(only) => (only == rel).then_some(TrainingRole::Training),
        }
    }
}

/// Extra parameters training needs that aren't part of the portable
/// `AiLearningSettings` model descriptor. `channel` is pixel training's
/// only; `z_stack_handling` (how the analyses handle z-stacks) decides for
/// both which image each annotation is trained on - its own plane, or the
/// z-projection of its frame (see `ObjectMetricSettingsExt::belongs_to`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelTrainingParams {
    pub channel: i32,
    pub z_stack_handling: ZStackHandling,
}

impl Default for PixelTrainingParams {
    fn default() -> Self {
        Self {
            channel: 0,
            z_stack_handling: ZStackHandling::SingleStack,
        }
    }
}

/// What a training run learns from: labeled images (pixel classifier) or
/// labeled objects (object classifier), with how many of them were found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainingItems {
    Images(usize),
    Objects(usize),
}

impl TrainingItems {
    pub fn count(&self) -> usize {
        match self {
            TrainingItems::Images(n) | TrainingItems::Objects(n) => *n,
        }
    }
}

#[derive(Debug)]
pub enum StartTrainingError {
    NoTrainingData,
    Failed(InternalErrors),
}

impl std::fmt::Display for StartTrainingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartTrainingError::NoTrainingData => write!(
                f,
                "No training data - mark images for training in the images list (or train on \
                 only this image), with objects of a class on them."
            ),
            StartTrainingError::Failed(internal_errors) => write!(f, "{internal_errors}"),
        }
    }
}

impl std::error::Error for StartTrainingError {}

/// A trained classifier, ready for [`save_trained_model`]. Opaque so front
/// ends never depend on `evanalyzer_core`'s model representation.
pub struct TrainedClassifier(pub(crate) SavedClassifier);

impl TrainedClassifier {
    /// Serialized form for sending a model trained elsewhere (e.g. on a
    /// server) - the same JSON the model file stores.
    pub fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors> {
        serde_json::to_vec(&self.0)
            .map_err(|e| InternalErrors::Internal(format!("failed to serialize classifier: {e}")))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InternalErrors> {
        serde_json::from_slice(bytes)
            .map(TrainedClassifier)
            .map_err(|e| InternalErrors::Internal(format!("failed to read classifier: {e}")))
    }
}

/// A trained deep-learning network: its model file (`.evanet`), ready for
/// [`save_trained_network`](crate::ai::learning::save_trained_network).
/// Opaque so front ends never depend on `evanalyzer_core`.
pub struct TrainedNetworkModel(pub(crate) Vec<u8>);

/// What a training yields, as it travels from a server and is saved.
pub trait TrainedArtifact: Sized + Send + 'static {
    /// To send it (e.g. from a server).
    fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors>;
    fn from_bytes(bytes: &[u8]) -> Result<Self, InternalErrors>;
    /// Writes it into `<project_dir>/models/` as `model_name` - the path.
    fn save(
        &self,
        files: &dyn crate::files::FileSystem,
        project_dir: &std::path::Path,
        model_name: &str,
    ) -> Result<PathBuf, InternalErrors>;
}

impl TrainedArtifact for TrainedClassifier {
    fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors> {
        TrainedClassifier::to_bytes(self)
    }
    fn from_bytes(bytes: &[u8]) -> Result<Self, InternalErrors> {
        TrainedClassifier::from_bytes(bytes)
    }
    fn save(
        &self,
        files: &dyn crate::files::FileSystem,
        project_dir: &std::path::Path,
        model_name: &str,
    ) -> Result<PathBuf, InternalErrors> {
        crate::ai::learning::save_trained_model(files, self, project_dir, model_name)
    }
}

impl TrainedArtifact for TrainedNetworkModel {
    fn to_bytes(&self) -> Result<Vec<u8>, InternalErrors> {
        Ok(self.0.clone())
    }
    fn from_bytes(bytes: &[u8]) -> Result<Self, InternalErrors> {
        Ok(Self(bytes.to_vec()))
    }
    fn save(
        &self,
        files: &dyn crate::files::FileSystem,
        project_dir: &std::path::Path,
        model_name: &str,
    ) -> Result<PathBuf, InternalErrors> {
        crate::ai::learning::save_trained_network(files, self, project_dir, model_name)
    }
}

/// Blocks until a training run is over and yields the model - a local run
/// joins its thread, a remote one waits for the server's final message.
pub type TrainingCompletion<T = TrainedClassifier> =
    Box<dyn FnOnce() -> Result<T, InternalErrors> + Send>;

/// A training run, wherever it runs - of a classifier ([`TrainedClassifier`])
/// or a deep-learning network ([`TrainedNetworkModel`]). Drain
/// [`events`](Self::events) until it closes, then call [`wait`](Self::wait)
/// for the trained model - saving it is up to the caller
/// ([`TrainedArtifact::save`]).
pub struct RunningTraining<T = TrainedClassifier> {
    events: Receiver<TrainingProgressEvent>,
    cancel: CancelHandle,
    /// "Stop and keep best": ends a network's training after the current
    /// epoch with its best model so far; `None` where not offered (the
    /// classifiers, a training on a server).
    stop: Option<CancelHandle>,
    items: TrainingItems,
    completion: TrainingCompletion<T>,
}

impl<T> RunningTraining<T> {
    /// Assembles a training run executed by some other backend (e.g. on a
    /// server). The `events` channel must close once training is over.
    pub fn from_parts(
        events: Receiver<TrainingProgressEvent>,
        cancel: CancelHandle,
        items: TrainingItems,
        completion: TrainingCompletion<T>,
    ) -> Self {
        Self {
            events,
            cancel,
            stop: None,
            items,
            completion,
        }
    }

    /// With a stop handle (see [`Self::stop_handle`]).
    pub fn with_stop(mut self, stop: CancelHandle) -> Self {
        self.stop = Some(stop);
        self
    }

    /// Ends the training after the current epoch, keeping the best model
    /// so far (setting it is "cancel" of the handle); `None`: not offered.
    pub fn stop_handle(&self) -> Option<CancelHandle> {
        self.stop.clone()
    }

    /// Progress events, in order. The channel closes once the training
    /// thread exits, so `for event in training.events()` ends by itself.
    pub fn events(&self) -> &Receiver<TrainingProgressEvent> {
        &self.events
    }

    pub fn cancel_handle(&self) -> CancelHandle {
        self.cancel.clone()
    }

    pub fn items(&self) -> TrainingItems {
        self.items
    }

    /// Blocks until training finishes. A panic in a local training thread
    /// is returned as `InternalErrors::Internal`, a cancel as
    /// `InternalErrors::Cancelled`.
    pub fn wait(self) -> Result<T, InternalErrors> {
        (self.completion)()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TrainingRequest {
    /// The project whose labeled objects/images are the training data.
    pub project: ProjectSettings,
    pub settings: AiLearningSettings,
    pub pixel_params: PixelTrainingParams,
    /// The images learned from (the classifiers leave validation images
    /// out: they don't check themselves).
    #[serde(default)]
    pub images: TrainingImages,
    /// Where the front end will save the model (with
    /// [`save_trained_model`](crate::ai::learning::save_trained_model)).
    /// On a server, a training with a destination keeps running when the
    /// client disconnects, and the worker saves the model there itself.
    pub save_to: Option<ModelDestination>,
}

/// Where a trained model goes: `<project_dir>/models/<model_name>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelDestination {
    pub project_dir: PathBuf,
    pub model_name: String,
}

/// Training a deep-learning network on the project's annotations: the
/// Deep-Learning tab's settings, how the analyses handle z-stacks, and where
/// the model goes (see [`TrainingRequest::save_to`]).
#[derive(Clone, Serialize, Deserialize)]
pub struct NetworkTrainingRequest {
    pub project: ProjectSettings,
    pub settings: evanalyzer_cfg::settings::deep_learning_settings::DeepLearningSettings,
    /// The images learned from and checked on.
    #[serde(default)]
    pub images: TrainingImages,
    pub z_stack_handling: ZStackHandling,
    pub save_to: Option<ModelDestination>,
    /// The image plane the user looks at: whenever a better epoch is
    /// found, its spots there arrive as `TrainingProgressEvent::BestSpots`.
    #[serde(default)]
    pub preview: Option<NetworkPreview>,
}

/// An image plane of the project for [`NetworkTrainingRequest::preview`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkPreview {
    /// As the project's image list has it (relative to its image folder).
    pub image: PathBuf,
    pub series: i32,
    /// `None`: the z-projection.
    pub z: Option<i32>,
    pub t: i32,
}
