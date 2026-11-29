//! # tests
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::*;
use crate::files::LocalFileSystem;
use crate::training::TrainedArtifact;
use bitvec::prelude::*;
use evanalyzer_cfg::core_types::TrainingProgressEvent;
use evanalyzer_cfg::settings::deep_learning_settings::{
    DeepLearningSettings, NetworkTrainingSettings, ValidationSettings,
};
use evanalyzer_cfg::settings::images_settings::TrainingRole;
use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings, ZStackHandling};
use std::path::{Path, PathBuf};

const SPOT: ObjectClass = ObjectClass::Global(1);
const AREA: ObjectClass = ObjectClass::Global(2);
const OTHER: ObjectClass = ObjectClass::Global(9);

fn annotation(class: ObjectClass, [x0, y0, x1, y1]: [u32; 4]) -> ObjectMetricSettings {
    let n = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
    ObjectMetricSettings {
        object_class: [class].into(),
        bbox: [x0, y0, x1, y1],
        mask_data: bitvec![u64, Lsb0; 1; n],
        area: n,
        ..Default::default()
    }
}

fn spot(x: u32, y: u32) -> ObjectMetricSettings {
    annotation(SPOT, [x, y, x, y])
}

/// A 16-bit grey 48 x 40 TIFF with bright blobs at `spots`.
fn write_spot_tiff(path: &Path, spots: &[(u32, u32)]) {
    let img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(48, 40, |x, y| {
        let mut v = 200.0f32;
        for &(sx, sy) in spots {
            let (dx, dy) = (x as f32 - sx as f32, y as f32 - sy as f32);
            v += 3000.0 * (-(dx * dx + dy * dy) / 8.0).exp();
        }
        image::Luma([v as u16])
    });
    img.save(path).unwrap();
}

/// A project in `dir` whose images (name → annotations) are TIFFs there.
fn project(dir: &Path, images: Vec<(&str, Vec<ObjectMetricSettings>)>) -> ProjectSettings {
    let mut project = ProjectSettings::default();
    project.images.root = Some(dir.to_path_buf());
    for (name, objects) in images {
        write_spot_tiff(&dir.join(name), &[(10, 10), (30, 20)]);
        let mut entry = ImageEntry {
            rel_path: PathBuf::from(name),
            ..Default::default()
        };
        entry.series.insert(
            0,
            SeriesSettings {
                objects,
                ..Default::default()
            },
        );
        entry.review.training = Some(TrainingRole::Training);
        project.images.list.insert(PathBuf::from(name), entry);
    }
    project
}

/// `project` with the image `name` marked `role` (`None`: unmarked).
fn mark(mut project: ProjectSettings, name: &str, role: Option<TrainingRole>) -> ProjectSettings {
    project
        .images
        .list
        .get_mut(Path::new(name))
        .unwrap()
        .review
        .training = role;
    project
}

fn settings(epochs: usize) -> DeepLearningSettings {
    let mut settings = DeepLearningSettings::default();
    settings.classes.objects = SPOT;
    settings.classes.area = Some(AREA);
    // The CPU: fast to start, and every machine has one.
    settings.device = evanalyzer_cfg::settings::deep_learning_settings::DeepLearningDevice::Cpu;
    settings.training = NetworkTrainingSettings {
        epochs,
        patches_per_epoch: 1,
        batch_size: 1,
        patch_size: 32,
        validation: ValidationSettings::Off,
        patience: None,
        ..NetworkTrainingSettings::default()
    };
    settings
}

fn request(project: ProjectSettings, epochs: usize) -> NetworkTrainingRequest {
    NetworkTrainingRequest {
        project,
        settings: settings(epochs),
        images: TrainingImages::Marked,
        z_stack_handling: ZStackHandling::SingleStack,
        save_to: None,
        preview: None,
    }
}

#[test]
fn the_marked_images_are_gathered_with_their_annotations_of_the_classes() {
    let dir = tempfile::tempdir().unwrap();
    let mut excluded = spot(5, 5);
    excluded.exclude_from_training = true;
    let project = project(
        dir.path(),
        vec![
            (
                "a.tif",
                vec![
                    annotation(AREA, [0, 0, 20, 20]),
                    spot(10, 10),
                    annotation(OTHER, [1, 1, 2, 2]),
                ],
            ),
            // Marked without annotations of the classes: no spots on it.
            ("b.tif", vec![annotation(OTHER, [1, 1, 2, 2]), excluded]),
            ("c.tif", vec![spot(3, 3)]),
            ("d.tif", vec![spot(4, 4)]),
        ],
    );
    let project = mark(project, "c.tif", Some(TrainingRole::Validation));
    let project = mark(project, "d.tif", None);
    let (training, validation) =
        gather_images(&project, &settings(1).classes, &TrainingImages::Marked).unwrap();
    let paths = |images: &[TrainingImage]| -> Vec<PathBuf> {
        images.iter().map(|i| i.path.clone()).collect()
    };
    assert_eq!(
        paths(&training),
        vec![dir.path().join("a.tif"), dir.path().join("b.tif")]
    );
    assert_eq!(
        training[0].labeled_objects.len(),
        2,
        "the other class left out"
    );
    assert!(training[1].labeled_objects.is_empty());
    assert_eq!(paths(&validation), vec![dir.path().join("c.tif")]);

    let (only, none) = gather_images(
        &project,
        &settings(1).classes,
        &TrainingImages::Only(PathBuf::from("d.tif")),
    )
    .unwrap();
    assert_eq!(
        paths(&only),
        vec![dir.path().join("d.tif")],
        "whatever is marked"
    );
    assert!(none.is_empty());
}

#[test]
fn annotations_without_an_image_folder_are_an_error() {
    let mut project = ProjectSettings::default();
    let mut entry = ImageEntry::default();
    entry.series.insert(
        0,
        SeriesSettings {
            objects: vec![spot(1, 1)],
            ..Default::default()
        },
    );
    project.images.list.insert(PathBuf::from("a.tif"), entry);
    let error = gather_images(
        &project,
        &settings(1).classes,
        &TrainingImages::Only(PathBuf::from("a.tif")),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("No image folder"), "{error}");
}

#[test]
fn nothing_marked_is_no_training_data() {
    let dir = tempfile::tempdir().unwrap();
    let project = mark(
        project(dir.path(), vec![("a.tif", vec![spot(1, 1)])]),
        "a.tif",
        None,
    );
    assert!(matches!(
        start_network_training(request(project, 1)),
        Err(StartTrainingError::NoTrainingData)
    ));
}

#[test]
fn marked_images_without_a_spot_to_learn_say_so() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(
        dir.path(),
        vec![("a.tif", vec![annotation(OTHER, [1, 1, 2, 2])])],
    );
    let training = start_network_training(request(project, 1)).unwrap();
    for _ in training.events() {}
    let Err(error) = training.wait() else {
        panic!("trained without a spot");
    };
    let error = error.to_string();
    assert!(
        error.contains("No annotations of the class to learn"),
        "{error}"
    );
}

#[test]
fn a_network_is_trained_on_the_project_and_saved_in_its_models_folder() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(
        dir.path(),
        vec![(
            "a.tif",
            vec![annotation(AREA, [0, 0, 47, 39]), spot(10, 10), spot(30, 20)],
        )],
    );
    let training = start_network_training(request(project, 2)).unwrap();
    assert_eq!(training.items(), TrainingItems::Images(1));
    let events: Vec<_> = training.events().iter().collect();
    assert!(matches!(
        events.last(),
        Some(TrainingProgressEvent::Finished { .. })
    ));
    let model = training.wait().unwrap();

    let path = model
        .save(&LocalFileSystem::default(), dir.path(), "spots")
        .unwrap();
    assert_eq!(path, dir.path().join("models").join("spots.safetensors"));
    // The AI step's model card knows it as a SpotNet file.
    use crate::ai::model_file::{ModelFileNote, ModelKind, model_file_note};
    let bytes = std::fs::read(&path).unwrap();
    assert!(
        matches!(
            model_file_note(ModelKind::SpotNet, &path, Ok(&bytes)),
            ModelFileNote::Fits(_)
        ),
        "not a SpotNet file"
    );
    // The bytes as a server would send them come back as the same file.
    let again = TrainedNetworkModel::from_bytes(&model.to_bytes().unwrap()).unwrap();
    assert_eq!(again.0, model.0);
}

#[test]
fn a_stopped_training_still_gives_its_model() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(
        dir.path(),
        vec![(
            "a.tif",
            vec![annotation(AREA, [0, 0, 47, 39]), spot(10, 10)],
        )],
    );
    let training = start_network_training(request(project, 500)).unwrap();
    training
        .stop_handle()
        .expect("a network can be stopped")
        .cancel();
    for _ in training.events() {}
    let model = training
        .wait()
        .expect("stopped, not cancelled: the model comes back");
    assert!(!model.0.is_empty());
}

#[test]
fn the_spots_so_far_arrive_for_the_image_shown() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(
        dir.path(),
        vec![(
            "a.tif",
            vec![annotation(AREA, [0, 0, 47, 39]), spot(10, 10)],
        )],
    );
    let mut req = request(project, 2);
    req.preview = Some(crate::training::NetworkPreview {
        image: PathBuf::from("a.tif"),
        series: 0,
        z: Some(0),
        t: 0,
    });
    let training = start_network_training(req).unwrap();
    let shown = training
        .events()
        .iter()
        .filter(|e| matches!(e, TrainingProgressEvent::BestSpots { .. }))
        .count();
    training.wait().unwrap();
    assert_eq!(shown, 2, "not checked: the model of every epoch");
}

#[test]
fn wrong_settings_are_refused_before_anything_runs() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(
        dir.path(),
        vec![(
            "a.tif",
            vec![spot(10, 10), annotation(AREA, [0, 0, 20, 20])],
        )],
    );
    let mut req = request(project, 1);
    req.settings.classes.area = Some(SPOT);
    let Err(StartTrainingError::Failed(error)) = start_network_training(req) else {
        panic!("not refused")
    };
    assert!(error.to_string().contains("different classes"), "{error}");
}
