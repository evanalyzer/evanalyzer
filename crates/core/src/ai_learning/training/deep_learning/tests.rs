//! # tests
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::*;
use bitvec::prelude::*;
use evanalyzer_nn::augment::AugmentParams;
use evanalyzer_nn::model::spotnet::{PercentileNormalization, SpotNetConfig};
use evanalyzer_nn::train::{NetworkTrainParams, Validation};

const SPOT: ObjectClass = ObjectClass::Global(1);
const AREA: ObjectClass = ObjectClass::Global(2);
const VALIDATION: ObjectClass = ObjectClass::Global(3);

/// A 16-bit grey TIFF of `width x height`: background 200, a bright blob
/// (sigma 2 px) at every spot.
fn write_spot_tiff(path: &Path, width: u32, height: u32, spots: &[(u32, u32)]) {
    let img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(width, height, |x, y| {
        let mut v = 200.0f32;
        for &(sx, sy) in spots {
            let (dx, dy) = (x as f32 - sx as f32, y as f32 - sy as f32);
            v += 3000.0 * (-(dx * dx + dy * dy) / 8.0).exp();
        }
        image::Luma([v as u16])
    });
    img.save(path).unwrap();
}

/// An annotation of `class`: the rectangle `[x0, y0, x1, y1]` (inclusive)
/// filled - one pixel when the corners are equal.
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

fn params(epochs: usize) -> SpotNetTrainParams {
    SpotNetTrainParams {
        common: NetworkTrainParams {
            epochs,
            patches_per_epoch: 2,
            batch_size: 2,
            patch_size: 32,
            learning_rate: 1e-2,
            augment: AugmentParams::none(),
            validation: Validation::Off,
            patience: None,
        },
        network: SpotNetConfig {
            in_channels: 1,
            channels: 4,
            ..SpotNetConfig::default()
        },
        sigma: 1.5,
        normalization: PercentileNormalization::default(),
    }
}

fn set(objects: ObjectClass, channels: &[i32]) -> DeepLearningSet {
    DeepLearningSet {
        objects,
        channels: channels.to_vec(),
    }
}

fn job(images: Vec<TrainingImage>, epochs: usize) -> DeepLearningTrainingJob {
    DeepLearningTrainingJob {
        model: DeepLearningModel::SpotNet(params(epochs)),
        start: None,
        images,
        validation_images: Vec::new(),
        sets: vec![set(SPOT, &[0])],
        classes: DeepLearningClasses {
            area: Some(AREA),
            validation: Some(VALIDATION),
        },
        z_stack_handling: ZStackHandling::SingleStack,
        seed: 1,
        device: TrainDevice::Cpu,
    }
}

/// One 64 x 48 image with three spots and the given annotations.
fn one_image(dir: &tempfile::TempDir, annotations: Vec<ObjectMetricSettings>) -> TrainingImage {
    let path = dir.path().join("spots.tif");
    write_spot_tiff(&path, 64, 48, &[(10, 10), (20, 12), (50, 30)]);
    TrainingImage {
        path,
        series: 0,
        labeled_objects: annotations,
    }
}

#[test]
fn a_region_is_its_area_plus_the_halo_within_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(&dir, vec![annotation(AREA, [5, 5, 24, 16]), spot(10, 10)]);
    let regions = job(vec![image], 1).regions(17).unwrap();
    assert_eq!(regions.len(), 1);
    let tile = regions[0].tile;
    // 5 - 17 clamped to 0; 24 + 17 = 41; 16 + 17 = 33.
    assert_eq!(
        (tile.offset_x, tile.offset_y, tile.width, tile.height),
        (0, 0, 42, 34)
    );
    assert_eq!(regions[0].annotations.len(), 2);
}

#[test]
fn overlapping_areas_are_one_region_far_ones_two() {
    let dir = tempfile::tempdir().unwrap();
    let near = vec![
        annotation(AREA, [5, 5, 10, 10]),
        annotation(AREA, [12, 5, 18, 10]),
    ];
    let regions = job(vec![one_image(&dir, near)], 1).regions(2).unwrap();
    assert_eq!(regions.len(), 1);

    let far = vec![
        annotation(AREA, [2, 2, 6, 6]),
        annotation(AREA, [50, 30, 60, 40]),
    ];
    let regions = job(vec![one_image(&dir, far)], 1).regions(2).unwrap();
    assert_eq!(regions.len(), 2);
}

#[test]
fn an_image_without_a_training_area_is_one_fully_marked_region() {
    let dir = tempfile::tempdir().unwrap();
    let job = job(vec![one_image(&dir, vec![spot(10, 10)])], 1);
    let regions = job.regions(17).unwrap();
    assert_eq!(regions.len(), 1);
    let tile = regions[0].tile;
    assert_eq!(
        (tile.offset_x, tile.offset_y, tile.width, tile.height),
        (0, 0, 64, 48)
    );
    let labels = spot_labels(&regions[0], &job.sets[0], &job.classes);
    assert!(
        labels.area.iter().all(|&a| a),
        "every pixel counts as annotated"
    );
    assert_eq!(labels.spots.len(), 1);
}

#[test]
fn an_image_marked_without_annotations_is_learned_as_having_no_spots() {
    let dir = tempfile::tempdir().unwrap();
    let job = job(vec![one_image(&dir, Vec::new())], 1);
    let regions = job.regions(17).unwrap();
    assert_eq!(regions.len(), 1);
    assert_eq!(
        (regions[0].z, regions[0].t),
        (Some(0), 0),
        "its first plane"
    );
    let labels = spot_labels(&regions[0], &job.sets[0], &job.classes);
    assert!(labels.spots.is_empty());
    assert!(labels.area.iter().all(|&a| a), "fully marked");
    assert!(labels.validation.iter().all(|&v| !v));
}

#[test]
fn a_validation_image_is_held_back_whole_with_its_spots() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(vec![one_image(&dir, vec![spot(10, 10)])], 1);
    let other = tempfile::tempdir().unwrap();
    // Its training area doesn't count: the whole image is checked on.
    job.validation_images = vec![one_image(
        &other,
        vec![annotation(AREA, [2, 2, 6, 6]), spot(20, 12)],
    )];
    let regions = job.regions(17).unwrap();
    assert_eq!(regions.len(), 2);
    let held = &regions[1];
    assert!(held.held_back && !regions[0].held_back);
    assert_eq!((held.tile.width, held.tile.height), (64, 48));
    let labels = spot_labels(held, &job.sets[0], &job.classes);
    assert!(labels.validation.iter().all(|&v| v));
    assert_eq!(labels.spots.len(), 1);
    // Read from the validation image's own file.
    let read = read_region(&job, held, &[0]).unwrap();
    assert_eq!((read.width, read.height), (64, 48));
}

#[test]
fn without_an_area_class_every_image_is_fully_marked() {
    let dir = tempfile::tempdir().unwrap();
    let mut job = job(
        vec![one_image(
            &dir,
            vec![annotation(AREA, [2, 2, 6, 6]), spot(10, 10)],
        )],
        1,
    );
    job.classes.area = None;
    let regions = job.regions(17).unwrap();
    assert_eq!(regions.len(), 1);
    assert_eq!(
        regions[0].tile.width, 64,
        "the area annotation is not an area now"
    );
}

#[test]
fn spots_outside_every_training_area_stay_out() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(&dir, vec![annotation(AREA, [2, 2, 6, 6]), spot(50, 30)]);
    let regions = job(vec![image], 1).regions(2).unwrap();
    assert_eq!(
        regions[0].annotations.len(),
        1,
        "the far spot is not in the region"
    );
}

#[test]
fn a_regions_labels_are_its_spots_areas_and_validation_areas() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(
        &dir,
        vec![
            annotation(AREA, [4, 4, 11, 11]),
            annotation(VALIDATION, [12, 4, 15, 11]),
            spot(6, 7),
            // A drawn shape: a spot at its centre.
            annotation(SPOT, [8, 8, 9, 9]),
        ],
    );
    let job = job(vec![image], 1);
    let region = &job.regions(2).unwrap()[0];
    let labels = spot_labels(region, &job.sets[0], &job.classes);
    let (x0, y0) = (region.tile.offset_x, region.tile.offset_y);
    assert_eq!((x0, y0), (2, 2));
    assert_eq!(
        labels.spots,
        vec![
            Spot {
                x: (6 - x0) as f32 + 0.5,
                y: (7 - y0) as f32 + 0.5
            },
            Spot {
                x: (9 - x0) as f32,
                y: (9 - y0) as f32
            },
        ]
    );
    let at = |mask: &[bool], x: usize, y: usize| mask[(y - y0) * labels.width + (x - x0)];
    assert!(at(&labels.area, 4, 4) && at(&labels.area, 11, 11) && !at(&labels.area, 12, 4));
    assert!(at(&labels.validation, 12, 4) && !at(&labels.validation, 11, 4));
}

#[test]
fn a_region_is_read_in_the_jobs_channels() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(&dir, vec![annotation(AREA, [8, 8, 12, 12])]);
    let job = job(vec![image], 1);
    let region = &job.regions(0).unwrap()[0];
    let read = read_region(&job, region, &job.sets[0].channels).unwrap();
    assert_eq!((read.width, read.height, read.channels), (5, 5, 1));
    // The blob at (10, 10) is the region's brightest pixel, in its middle.
    let brightest = (0..25)
        .max_by(|&a, &b| read.data[a].total_cmp(&read.data[b]))
        .unwrap();
    assert_eq!(brightest, 2 * 5 + 2);

    let error = read_region(&job, region, &[3]).unwrap_err().to_string();
    assert!(error.contains("channel 3"), "{error}");
}

#[test]
fn a_job_trains_a_spotnet_and_saves_it() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(
        &dir,
        vec![
            annotation(AREA, [0, 0, 63, 47]),
            spot(10, 10),
            spot(20, 12),
            spot(50, 30),
        ],
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let trained = job(vec![image], 3)
        .run(
            tx,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
    let TrainingStats::Network {
        epochs_run, check, ..
    } = trained.stats
    else {
        panic!("{:?}", trained.stats)
    };
    assert_eq!((epochs_run, check), (3, NetworkCheck::Off));
    let events: Vec<TrainingProgressEvent> = rx.try_iter().collect();
    assert_eq!(events[0], TrainingProgressEvent::Started { total: 1 });
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, TrainingProgressEvent::Epoch { .. }))
            .count(),
        3
    );
    assert!(matches!(
        events.last(),
        Some(TrainingProgressEvent::Finished { .. })
    ));

    let path = dir.path().join("models").join("spots.safetensors");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    trained.model.save(&path).unwrap();
    let loaded = SpotNetModel::read(&path, &evanalyzer_nn::Device::flex()).unwrap();
    assert_eq!(loaded.info["seed"], "1");
}

#[test]
fn a_job_without_annotations_of_its_classes_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, _rx) = std::sync::mpsc::channel();
    let other = annotation(ObjectClass::Global(9), [1, 1, 2, 2]);
    let error = job(vec![one_image(&dir, vec![other])], 1)
        .run(
            tx,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("No annotations of the class to learn"),
        "{error}"
    );
}

const OTHER: ObjectClass = ObjectClass::Global(4);

#[test]
fn every_region_is_one_sample_per_set_with_that_set_s_spots() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(
        &dir,
        vec![
            annotation(AREA, [0, 0, 63, 47]),
            spot(10, 10),
            annotation(OTHER, [50, 30, 50, 30]),
            annotation(OTHER, [20, 12, 20, 12]),
        ],
    );
    let mut job = job(vec![image], 1);
    job.sets = vec![set(SPOT, &[0]), set(OTHER, &[0])];
    let regions = job.regions(0).unwrap();
    assert_eq!(regions.len(), 1);
    let samples = Samples {
        job: &job,
        regions: &regions,
        labels: spot_labels,
    };
    assert_eq!((samples.len(), samples.sets()), (2, 2));
    assert_eq!((samples.set(1), samples.place(1)), (1, 0));
    let (_, spots) = samples.get(0).unwrap();
    assert_eq!(spots.spots.len(), 1, "set 1: SPOT");
    let (_, other) = samples.get(1).unwrap();
    assert_eq!(other.spots.len(), 2, "set 2: OTHER");
}

#[test]
fn a_job_of_two_sets_reports_each_set_s_check() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(
        &dir,
        vec![
            annotation(AREA, [0, 0, 63, 47]),
            annotation(VALIDATION, [32, 0, 63, 47]),
            spot(10, 10),
            spot(50, 30),
            annotation(OTHER, [20, 12, 20, 12]),
            annotation(OTHER, [50, 30, 50, 30]),
        ],
    );
    let mut job = job(vec![image], 2);
    job.sets = vec![set(SPOT, &[0]), set(OTHER, &[0])];
    let DeepLearningModel::SpotNet(params) = &mut job.model;
    params.common.validation = Validation::Areas;
    let (tx, rx) = std::sync::mpsc::channel();
    let trained = job
        .run(
            tx,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
    let per_epoch: Vec<usize> = rx
        .try_iter()
        .filter_map(|e| match e {
            TrainingProgressEvent::Epoch { held_back_sets, .. } => Some(held_back_sets.len()),
            _ => None,
        })
        .collect();
    assert_eq!(per_epoch, vec![2, 2]);
    let TrainingStats::Network {
        check: NetworkCheck::Scored { sets, .. },
        ..
    } = trained.stats
    else {
        panic!("not checked: {:?}", trained.stats)
    };
    // Each set's one spot in the validation half.
    assert_eq!(sets.iter().map(|s| s.annotated).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_set_without_annotations_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, _rx) = std::sync::mpsc::channel();
    let mut job = job(vec![one_image(&dir, vec![spot(10, 10)])], 1);
    job.sets.push(set(OTHER, &[0]));
    let error = job
        .run(
            tx,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("of set 2"), "{error}");
}

#[test]
fn a_cancelled_job_stops() {
    let dir = tempfile::tempdir().unwrap();
    let image = one_image(&dir, vec![annotation(AREA, [0, 0, 63, 47]), spot(10, 10)]);
    let (tx, _rx) = std::sync::mpsc::channel();
    let result = job(vec![image], 5).run(
        tx,
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(false)),
    );
    assert!(matches!(result, Err(InternalErrors::Cancelled)));
}

/// nn's errors keep their meaning: a cancel stays a cancel, bad input an
/// invalid argument, the rest a generic error with nn's message.
#[test]
fn nn_errors_become_the_matching_internal_errors() {
    assert!(matches!(
        nn_error(NnError::Cancelled),
        InternalErrors::Cancelled
    ));
    assert!(matches!(
        nn_error(NnError::InvalidInput("2 channels".into())),
        InternalErrors::InvalidArgument(m) if m == "2 channels"
    ));
    match nn_error(NnError::UnsupportedArchitecture("resnet".into())) {
        InternalErrors::Generic(m) => assert_eq!(m, "Unsupported model: resnet"),
        other => panic!("expected a generic error, got {other}"),
    }
}

/// Stats without epochs count none; every held-back outcome is the
/// panel's.
#[test]
fn network_stats_carry_every_held_back_outcome() {
    let no_epochs = network_stats(
        TrainStats::Knn {
            k: 3,
            n_samples: 10,
        },
        HeldBack::Off,
    );
    match no_epochs {
        TrainingStats::Network {
            epochs_run,
            total_epochs,
            final_train_loss,
            final_val_loss,
            check,
        } => {
            assert_eq!((epochs_run, total_epochs), (0, 0));
            assert!(final_train_loss.is_nan());
            assert_eq!(final_val_loss, None);
            assert_eq!(check, NetworkCheck::Off);
        }
        other => panic!("{other:?}"),
    }
    let epochs = || TrainStats::Epochs {
        epochs_run: 4,
        total_epochs: 10,
        final_train_loss: 0.5,
        final_val_loss: Some(0.75),
        best_val_loss: Some(0.6),
        best_val_epoch: Some(2),
    };
    let check_of = |held_back| match network_stats(epochs(), held_back) {
        TrainingStats::Network {
            epochs_run: 4,
            total_epochs: 10,
            final_train_loss,
            final_val_loss: Some(v),
            check,
        } if final_train_loss == 0.5 && v == 0.75 => check,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        check_of(HeldBack::TooFewImages { images: 2 }),
        NetworkCheck::TooFewImages { images: 2 }
    );
    assert_eq!(
        check_of(HeldBack::NoAnnotations { images: 5 }),
        NetworkCheck::NoAnnotations { images: 5 }
    );
    let score = |annotated, found, matched| HeldBackScore {
        loss: 0.1,
        annotated,
        found,
        matched,
    };
    assert_eq!(
        check_of(HeldBack::Scored {
            epoch: 3,
            score: score(10, 9, 8),
            sets: vec![score(6, 5, 5), score(4, 4, 3)],
        }),
        NetworkCheck::Scored {
            epoch: 3,
            annotated: 10,
            found: 9,
            matched: 8,
            sets: vec![
                HeldBackCount {
                    annotated: 6,
                    found: 5,
                    matched: 5
                },
                HeldBackCount {
                    annotated: 4,
                    found: 4,
                    matched: 3
                },
            ],
        }
    );
}

/// A missing training image is refused, naming its path.
#[test]
fn an_unreadable_training_image_is_refused_with_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let mut image = one_image(&dir, vec![spot(4, 4)]);
    image.path = dir.path().join("missing.tif");
    let err = image_size(&image).unwrap_err();
    assert!(matches!(err, InternalErrors::InvalidArgument(_)), "{err}");
    assert!(err.to_string().contains("missing.tif"), "{err}");
}

mod from_settings {
    use super::*;
    use evanalyzer_cfg::settings::deep_learning_settings::{
        DeepLearningClassSettings, DeepLearningSettings, TrainingSetSettings,
    };

    fn set_of(objects: ObjectClass, channels: &[i32]) -> TrainingSetSettings {
        TrainingSetSettings {
            objects,
            channels: channels.to_vec(),
        }
    }

    fn settings() -> DeepLearningSettings {
        DeepLearningSettings {
            sets: vec![set_of(SPOT, &[0, 4])],
            classes: DeepLearningClassSettings {
                area: Some(AREA),
                validation: Some(VALIDATION),
            },
            ..Default::default()
        }
    }

    fn job_of(settings: &DeepLearningSettings) -> Result<DeepLearningTrainingJob, InternalErrors> {
        DeepLearningTrainingJob::from_settings(settings, Vec::new(), ZStackHandling::SingleStack)
    }

    #[test]
    fn the_tabs_settings_become_the_job() {
        let job = job_of(&settings()).unwrap();
        let DeepLearningModel::SpotNet(params) = &job.model;
        assert_eq!(params.network.in_channels, 2, "spot + reference channel");
        assert_eq!(params.network.dilations, vec![1, 1, 2, 4, 8, 1]);
        assert_eq!(params.common.epochs, 200);
        assert_eq!(params.common.validation, Validation::Auto { fraction: 0.2 });
        assert_eq!(params.common.augment.max_channel_shift, 3);
        assert_eq!(job.sets, vec![set(SPOT, &[0, 4])]);
        assert_eq!(job.classes.validation, Some(VALIDATION));
    }

    #[test]
    fn unset_or_repeated_classes_are_refused() {
        let mut unset = settings();
        unset.sets[0].objects = ObjectClass::Unset;
        assert!(
            job_of(&unset)
                .unwrap_err()
                .to_string()
                .contains("Choose the class")
        );
        let mut same = settings();
        same.classes.validation = Some(AREA);
        assert!(
            job_of(&same)
                .unwrap_err()
                .to_string()
                .contains("different classes")
        );
        let mut area_learned = settings();
        area_learned.sets.push(set_of(AREA, &[1, 4]));
        assert!(
            job_of(&area_learned)
                .unwrap_err()
                .to_string()
                .contains("different classes")
        );
    }

    #[test]
    fn several_sets_become_the_job_s_sets() {
        let mut two = settings();
        two.sets.push(set_of(OTHER, &[1, 4]));
        let job = job_of(&two).unwrap();
        assert_eq!(job.sets, vec![set(SPOT, &[0, 4]), set(OTHER, &[1, 4])]);
        // The same class on other channels is another set.
        let mut again = settings();
        again.sets.push(set_of(SPOT, &[1, 4]));
        assert!(job_of(&again).is_ok());
    }

    #[test]
    fn no_set_a_set_twice_or_sets_of_other_channel_counts_are_refused() {
        let mut none = settings();
        none.sets.clear();
        assert!(
            job_of(&none)
                .unwrap_err()
                .to_string()
                .contains("Add a class")
        );
        let mut twice = settings();
        twice.sets.push(set_of(SPOT, &[0, 4]));
        assert!(job_of(&twice).unwrap_err().to_string().contains("twice"));
        let mut mixed = settings();
        mixed.sets.push(set_of(OTHER, &[1]));
        assert!(
            job_of(&mixed)
                .unwrap_err()
                .to_string()
                .contains("same number of channels")
        );
    }

    #[test]
    fn spotnet_takes_one_or_two_channels() {
        let mut three = settings();
        three.sets[0].channels = vec![0, 1, 2];
        assert!(
            job_of(&three)
                .unwrap_err()
                .to_string()
                .contains("3 channels")
        );
        let mut none = settings();
        none.sets[0].channels.clear();
        assert!(job_of(&none).is_err());
    }
}
