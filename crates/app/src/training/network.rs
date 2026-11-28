//! # network
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Training a deep-learning network in this process: the project's
//! annotations of the Deep-Learning tab's classes gathered per image, the
//! core job ([`DeepLearningTrainingJob`]) built and started.

use crate::images::image_entry::ImageEntryExt;
use crate::images::image_list::ImageListExt;
use crate::jobs::CancelHandle;
use crate::jobs::local::join_job;
use crate::training::{
    NetworkTrainingRequest, RunningTraining, StartTrainingError, TrainedNetworkModel,
    TrainingImages, TrainingItems,
};
use evanalyzer_cfg::settings::images_settings::TrainingRole;
use evanalyzer_cfg::core_types::{InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::deep_learning_settings::DeepLearningClassSettings;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::{DeepLearningTrainingJob, PreviewPlane, TrainingImage};

/// The `chosen` images, each with its annotations of the training's
/// classes (objects, training areas, validation areas; the ones excluded
/// from training left out): those learned from (also without annotations:
/// learned as having no objects), then those only checked on. An image of
/// the project is opened by its path joined to the project's image folder.
fn gather_images(
    project: &ProjectSettings,
    classes: &DeepLearningClassSettings,
    chosen: &TrainingImages,
) -> Result<(Vec<TrainingImage>, Vec<TrainingImage>), InternalErrors> {
    let ours = |object: &ObjectMetricSettings| {
        let has = |class: ObjectClass| object.object_class.contains(&class);
        has(classes.objects) || classes.area.is_some_and(has) || classes.validation.is_some_and(has)
    };
    let (mut training, mut validation) = (Vec::new(), Vec::new());
    for (rel_path, entry) in project.images.list.iter() {
        let Some(role) = chosen.role(rel_path, entry) else {
            continue;
        };
        let active = entry.active_series(&project.images.settings);
        let Some(series) = entry.series.get(&active) else {
            continue;
        };
        let Some(root) = project.images.root.as_ref() else {
            return Err(InternalErrors::InvalidArgument(
                "No image folder is set - set the project's image folder before training a \
                 network"
                    .into(),
            ));
        };
        let image = TrainingImage {
            path: root.join(rel_path),
            series: active,
            labeled_objects: series
                .objects
                .iter()
                .filter(|o| !o.exclude_from_training && ours(o))
                .cloned()
                .collect(),
        };
        match role {
            TrainingRole::Training => training.push(image),
            TrainingRole::Validation => validation.push(image),
        }
    }
    Ok((training, validation))
}

/// Gathers `req`'s images with their annotations and starts the training.
/// Fails up front with [`StartTrainingError::NoTrainingData`] when no image
/// is chosen to learn from.
pub(crate) fn start_network_training(
    req: NetworkTrainingRequest,
) -> Result<RunningTraining<TrainedNetworkModel>, StartTrainingError> {
    let (images, validation_images) =
        gather_images(&req.project, &req.settings.classes, &req.images)
            .map_err(StartTrainingError::Failed)?;
    if images.is_empty() {
        return Err(StartTrainingError::NoTrainingData);
    }
    let items = TrainingItems::Images(images.len() + validation_images.len());
    let mut job =
        DeepLearningTrainingJob::from_settings(&req.settings, images, req.z_stack_handling)
            .map_err(StartTrainingError::Failed)?;
    job.validation_images = validation_images;
    // The plane the user looks at, opened like the training images.
    job.preview = match (&req.preview, &req.project.images.root) {
        (Some(p), Some(root)) => Some(PreviewPlane {
            path: root.join(&p.image),
            series: p.series,
            z: p.z,
            t: p.t,
        }),
        _ => None,
    };
    let (handle, events, cancel, stop) = job.run_async();
    Ok(RunningTraining::from_parts(
        events,
        CancelHandle::new(cancel),
        items,
        Box::new(move || {
            let trained = join_job(handle, "Network training worker")?;
            trained.model.to_bytes().map(TrainedNetworkModel)
        }),
    )
    .with_stop(CancelHandle::new(stop)))
}

#[cfg(test)]
mod tests;
