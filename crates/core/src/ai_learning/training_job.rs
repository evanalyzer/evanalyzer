//! # training_job
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-07-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ai_learning::model::{
    self, CURRENT_SAVED_CLASSIFIER_VERSION, Classifier, SavedClassifier,
};
use evanalyzer_cfg::core_types::{
    ClassCheck, ClassifierCheck, InternalErrors, TrainingProgressEvent, TrainingStats,
};
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningBackendSettings, AiLearningSettings, KNNAlgorithmName, KNNDistanceMetric,
    KNNWeightFunction, MlpActivation, SplitCriterion,
};
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_nn::classifier::knn::{KnnDistance, KnnSearch, KnnWeight};
use evanalyzer_nn::classifier::mlp::MlpActivation as NnMlpActivation;
use evanalyzer_nn::classifier::rtree::SplitCriterion as NnSplitCriterion;
use evanalyzer_nn::classifier::{
    Classifier as _, Knn, KnnParams, Mlp, MlpParams, RandomForest, RandomForestParams, Samples,
};
use evanalyzer_nn::train::{TrainControl, TrainDevice, TrainProgress, TrainStats};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

/// One image contributing labeled training samples to a `training::pixel::PixelTrainingJob`.
///
/// `labeled_objects` pairs each manually-painted, labeled Object (the settings
/// DTO already held by the project/GUI layer - not core's internal `Object`,
/// which stays private to this crate) with its resolved training class. This
/// job converts each one to an `Object` internally (to reuse its bbox/mask)
/// and walks only the pixels inside its mask - passing already-flattened
/// per-pixel coordinates instead would balloon memory for large painted
/// regions (a compact bbox+bitmask is far smaller than one tuple per masked
/// pixel).
#[derive(Debug, Clone)]
pub struct TrainingImage {
    pub path: PathBuf,
    pub series: i32,
    pub labeled_objects: Vec<ObjectMetricSettings>,
}

/// Fits `rows` (row-major, `n_features` values per sample) and `labels`
/// (dense indices into the model's `class_labels`, `n_classes` the total
/// count) with whichever classifier `backend` selects (`evanalyzer_nn`).
/// Shared by `PixelTrainingJob`/`ObjectTrainingJob`.
///
/// `progress`/`cancel` are used by the MLP (an epoch event, a check per
/// epoch); the random forest and KNN fit in one blocking call.
pub fn fit_classifier(
    backend: &AiLearningBackendSettings,
    rows: &[f32],
    n_features: usize,
    labels: &[u32],
    n_classes: usize,
    progress: &Sender<TrainingProgressEvent>,
    cancel: &Arc<AtomicBool>,
) -> Result<(Classifier, TrainingStats), InternalErrors> {
    // As before the move: the message the training panel shows.
    if labels.is_empty() {
        return Err(InternalErrors::Internal(
            "cannot train on zero samples".to_string(),
        ));
    }
    let samples = Samples {
        rows,
        n_features,
        labels,
        n_classes,
    };
    let report = |p: TrainProgress| {
        if let TrainProgress::Epoch {
            epoch,
            total_epochs,
            train_loss,
            val_loss,
            ..
        } = p
        {
            let _ = progress.send(TrainingProgressEvent::Epoch {
                epoch,
                total_epochs,
                train_loss,
                val_loss,
                held_back: None,
                held_back_sets: Vec::new(),
            });
        }
    };
    let control = |seed: u64| TrainControl {
        progress: &report,
        cancel,
        stop: None,
        seed,
        device: TrainDevice::Cpu,
        cores: rayon::current_num_threads(),
    };
    let (classifier, stats) = match backend {
        AiLearningBackendSettings::RandomForest(s) => {
            let params = RandomForestParams {
                criterion: match s.criterion {
                    SplitCriterion::Gini => NnSplitCriterion::Gini,
                    SplitCriterion::Entropy => NnSplitCriterion::Entropy,
                    SplitCriterion::ClassificationError => NnSplitCriterion::ClassificationError,
                },
                max_depth: s.max_depth,
                min_samples_leaf: s.min_samples_leaf,
                min_samples_split: s.min_samples_split,
                n_trees: s.n_trees,
                m: s.m,
            };
            let (model, stats) = RandomForest::train(&samples, &params, &control(s.seed))
                .map_err(model::nn_error)?;
            (Classifier::RandomForest(model), stats)
        }
        AiLearningBackendSettings::Knn(s) => {
            let params = KnnParams {
                search: match s.algorithm {
                    KNNAlgorithmName::LinearSearch => KnnSearch::Linear,
                    KNNAlgorithmName::CoverTree => KnnSearch::CoverTree,
                },
                weight: match s.weight {
                    KNNWeightFunction::Uniform => KnnWeight::Uniform,
                    KNNWeightFunction::Distance => KnnWeight::Distance,
                },
                k: s.k,
                distance: match s.distance {
                    KNNDistanceMetric::Euclidean => KnnDistance::Euclidean,
                    KNNDistanceMetric::Manhattan => KnnDistance::Manhattan,
                    KNNDistanceMetric::Cosine => KnnDistance::Cosine,
                    KNNDistanceMetric::Hamming => KnnDistance::Hamming,
                    KNNDistanceMetric::Minkowski { p } => KnnDistance::Minkowski { p },
                },
            };
            let (model, stats) =
                Knn::train(&samples, &params, &control(0)).map_err(model::nn_error)?;
            (Classifier::Knn(model), stats)
        }
        AiLearningBackendSettings::Mlp(s) => {
            let params = MlpParams {
                hidden_layers: s.hidden_layers.clone(),
                activation: match s.activation {
                    MlpActivation::Relu => NnMlpActivation::Relu,
                    MlpActivation::Sigmoid => NnMlpActivation::Sigmoid,
                    MlpActivation::Tanh => NnMlpActivation::Tanh,
                },
                epochs: s.epochs,
                learning_rate: s.learning_rate,
                batch_size: s.batch_size,
                epsilon: s.epsilon,
            };
            let (model, stats) =
                Mlp::train(&samples, &params, &control(s.seed)).map_err(model::nn_error)?;
            (Classifier::Mlp(model), stats)
        }
    };
    Ok((classifier, training_stats(stats)))
}

/// How a classifier checks itself: `fraction` of each class's examples is
/// held back - never trained on - and classified by the trained model.
/// Whole examples go (a drawn object of a pixel classifier with all its
/// pixels, an object of an object classifier): neighbouring pixels of one
/// stroke are nearly the same, so holding back single pixels would check
/// the model on what it learned. `seed` picks them; the same seed and
/// examples hold back the same.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeldBack {
    pub fraction: f32,
    pub seed: u64,
}

/// The examples (groups) of each class to hold back: `fraction` of a
/// class's groups, at least one - but never its last one, so every class is
/// still learned; a class with one group keeps it. `groups_of_class[c]`:
/// the distinct groups of class `c`.
fn held_back_groups(groups_of_class: &[Vec<u32>], held_back: HeldBack) -> HashSet<u32> {
    let mut held = HashSet::new();
    if held_back.fraction <= 0.0 {
        return held;
    }
    // SplitMix64: a fixed, portable sequence for the seed (results must not
    // depend on the platform's or a crate's random generator).
    let mut state = held_back.seed;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for groups in groups_of_class {
        let n = groups.len();
        if n < 2 {
            continue;
        }
        let count = ((n as f32 * held_back.fraction).round() as usize).clamp(1, n - 1);
        let mut order = groups.clone();
        // Fisher-Yates: the first `count` after shuffling are held back.
        for i in 0..count {
            let j = i + (next() % (n - i) as u64) as usize;
            order.swap(i, j);
        }
        held.extend(&order[..count]);
    }
    held
}

/// Moves every row whose group is in `held` to the end, in place (rows,
/// labels and groups together) - no copy of the samples. Returns how many
/// rows stay in front (the ones to train on).
fn partition_held_back(
    rows: &mut [f32],
    n_features: usize,
    labels: &mut [u32],
    groups: &mut [u32],
    held: &HashSet<u32>,
) -> usize {
    let mut front = 0;
    let mut back = labels.len();
    while front < back {
        if !held.contains(&groups[front]) {
            front += 1;
        } else if held.contains(&groups[back - 1]) {
            back -= 1;
        } else {
            back -= 1;
            let (a, b) = rows.split_at_mut(back * n_features);
            a[front * n_features..(front + 1) * n_features].swap_with_slice(&mut b[..n_features]);
            labels.swap(front, back);
            groups.swap(front, back);
            front += 1;
        }
    }
    front
}

/// At most this many held-back samples of a class are classified for the
/// check, picked evenly: enough for two decimals (the share right is then
/// within about ±0.02), and a k-NN - slow to classify - doesn't take longer
/// to check itself than to train on large pixel sets.
const MAX_SCORED_PER_CLASS: usize = 1000;

/// Fits like [`fit_classifier`] after holding back `held_back` of each
/// class's examples (`groups`: the example each row belongs to), then
/// classifies the held-back rows: the check per class. Without anything to
/// hold back (fraction 0, every class one example) it fits on everything
/// and gives no check. The rows are reordered (held back at the end).
#[allow(clippy::too_many_arguments)]
pub fn fit_and_check(
    backend: &AiLearningBackendSettings,
    rows: &mut [f32],
    n_features: usize,
    labels: &mut [u32],
    groups: &mut [u32],
    n_classes: usize,
    held_back: HeldBack,
    progress: &Sender<TrainingProgressEvent>,
    cancel: &Arc<AtomicBool>,
) -> Result<(Classifier, TrainingStats, Option<ClassifierCheck>), InternalErrors> {
    let mut groups_of_class: Vec<Vec<u32>> = vec![Vec::new(); n_classes];
    for (&label, &group) in labels.iter().zip(groups.iter()) {
        if let Some(of_class) = groups_of_class.get_mut(label as usize) {
            of_class.push(group);
        }
    }
    for of_class in &mut groups_of_class {
        of_class.sort_unstable();
        of_class.dedup();
    }
    let held = held_back_groups(&groups_of_class, held_back);
    if held.is_empty() {
        let (classifier, stats) = fit_classifier(
            backend, rows, n_features, labels, n_classes, progress, cancel,
        )?;
        return Ok((classifier, stats, None));
    }
    let train = partition_held_back(rows, n_features, labels, groups, &held);
    let (classifier, stats) = fit_classifier(
        backend,
        &rows[..train * n_features],
        n_features,
        &labels[..train],
        n_classes,
        progress,
        cancel,
    )?;
    let _ = progress.send(TrainingProgressEvent::Checking);
    // The held-back rows scored: at most `MAX_SCORED_PER_CLASS` of each
    // class, evenly over its rows (a compact copy - only these few).
    let mut of_class: Vec<Vec<usize>> = vec![Vec::new(); n_classes];
    for i in train..labels.len() {
        if let Some(rows_of) = of_class.get_mut(labels[i] as usize) {
            rows_of.push(i);
        }
    }
    let scored: Vec<usize> = of_class
        .iter()
        .flat_map(|rows_of| {
            let step = rows_of.len().div_ceil(MAX_SCORED_PER_CLASS).max(1);
            rows_of.iter().step_by(step).copied()
        })
        .collect();
    let mut scored_rows = Vec::with_capacity(scored.len() * n_features);
    for &i in &scored {
        scored_rows.extend_from_slice(&rows[i * n_features..(i + 1) * n_features]);
    }
    let predicted = classifier
        .predict_classes(&scored_rows, n_features)
        .map_err(model::nn_error)?;
    // Per class: scored, right, and what it was taken for instead.
    let mut classes = vec![ClassCheck::default(); n_classes];
    let mut confused = vec![0usize; n_classes * n_classes];
    for (&truth, &guess) in scored.iter().map(|&i| &labels[i]).zip(&predicted) {
        let (truth, guess) = (truth as usize, guess as usize);
        let Some(class) = classes.get_mut(truth) else {
            continue;
        };
        class.held_back += 1;
        if truth == guess {
            class.right += 1;
        } else if guess < n_classes {
            confused[truth * n_classes + guess] += 1;
        }
    }
    for (c, class) in classes.iter_mut().enumerate() {
        let row = &confused[c * n_classes..(c + 1) * n_classes];
        class.mistaken_for = row
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .max_by_key(|(other, n)| (**n, std::cmp::Reverse(*other)))
            .map(|(other, _)| other);
    }
    Ok((classifier, stats, Some(ClassifierCheck { classes })))
}

/// nn's training statistics as the progress events carry them.
fn training_stats(stats: TrainStats) -> TrainingStats {
    match stats {
        TrainStats::RandomForest { n_trees, n_samples } => {
            TrainingStats::RandomForest { n_trees, n_samples }
        }
        TrainStats::Knn { k, n_samples } => TrainingStats::Knn { k, n_samples },
        TrainStats::Epochs {
            epochs_run,
            total_epochs,
            final_train_loss,
            final_val_loss,
            best_val_loss,
            best_val_epoch,
        } => TrainingStats::Mlp {
            epochs_run,
            total_epochs,
            final_train_loss,
            final_val_loss,
            best_val_loss,
            best_val_epoch,
        },
    }
}

pub(crate) fn finish(settings: AiLearningSettings, classifier: Classifier) -> SavedClassifier {
    SavedClassifier {
        version: CURRENT_SAVED_CLASSIFIER_VERSION,
        classifier,
        settings,
    }
}

/// Runs `run` on a background thread, mirroring `JobExecutor::run_async`'s
/// exact shape (progress channel + shared cancel flag) so the GUI can wire
/// training up the same way it already wires up pipeline execution. Shared by
/// `PixelTrainingJob::run_async`/`ObjectTrainingJob::run_async` to dedupe the
/// channel/flag/thread-spawn boilerplate between them.
pub(crate) fn spawn_training_job<J, R>(
    job: J,
    run: impl FnOnce(&J, Sender<TrainingProgressEvent>, Arc<AtomicBool>) -> Result<R, InternalErrors>
    + Send
    + 'static,
) -> (
    JoinHandle<Result<R, InternalErrors>>,
    Receiver<TrainingProgressEvent>,
    Arc<AtomicBool>,
)
where
    J: Send + 'static,
    R: Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_clone = Arc::clone(&cancel);
    let handle = std::thread::spawn(move || run(&job, tx, cancel_clone));
    (handle, rx, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::ai_learning_object_settings::AiLearningObjectFeatureSettings;
    use evanalyzer_cfg::settings::ai_learning_settings::{
        AiLearningClassifierSettings, KnnSettings, MlpSettings, RandomForestSettings,
    };
    use evanalyzer_cfg::settings::meta_data::MetaData;

    fn two_cluster_dataset() -> (Vec<f32>, Vec<u32>) {
        let mut rows = Vec::new();
        let mut labels = Vec::new();
        for i in 0..15 {
            let jitter = (i % 3) as f32 * 0.1;
            rows.extend([jitter, jitter]);
            labels.push(0);
            rows.extend([10.0 + jitter, 10.0 + jitter]);
            labels.push(1);
        }
        (rows, labels)
    }

    fn no_op_progress() -> (Sender<TrainingProgressEvent>, Arc<AtomicBool>) {
        (
            std::sync::mpsc::channel().0,
            Arc::new(AtomicBool::new(false)),
        )
    }

    #[test]
    fn fit_classifier_dispatches_to_random_forest() {
        let (rows, labels) = two_cluster_dataset();
        let backend = AiLearningBackendSettings::RandomForest(RandomForestSettings::default());
        let (progress, cancel) = no_op_progress();
        let (classifier, stats) =
            fit_classifier(&backend, &rows, 2, &labels, 2, &progress, &cancel).unwrap();
        assert!(matches!(classifier, Classifier::RandomForest(_)));
        assert!(matches!(
            stats,
            TrainingStats::RandomForest { n_samples: 30, .. }
        ));
    }

    #[test]
    fn fit_classifier_dispatches_to_knn() {
        let (rows, labels) = two_cluster_dataset();
        let backend = AiLearningBackendSettings::Knn(KnnSettings {
            k: 3,
            ..Default::default()
        });
        let (progress, cancel) = no_op_progress();
        let (classifier, stats) =
            fit_classifier(&backend, &rows, 2, &labels, 2, &progress, &cancel).unwrap();
        assert!(matches!(classifier, Classifier::Knn(_)));
        assert!(matches!(stats, TrainingStats::Knn { k: 3, .. }));
    }

    #[test]
    fn fit_classifier_dispatches_to_mlp() {
        let (rows, labels) = two_cluster_dataset();
        let backend = AiLearningBackendSettings::Mlp(MlpSettings {
            hidden_layers: vec![4],
            epochs: 5,
            learning_rate: 0.01,
            ..Default::default()
        });
        let (progress, cancel) = no_op_progress();
        let (classifier, stats) =
            fit_classifier(&backend, &rows, 2, &labels, 2, &progress, &cancel).unwrap();
        assert!(matches!(classifier, Classifier::Mlp(_)));
        assert!(matches!(
            stats,
            TrainingStats::Mlp {
                total_epochs: 5,
                ..
            }
        ));
    }

    #[test]
    fn finish_stamps_the_current_version_and_carries_settings_through() {
        let (rows, labels) = two_cluster_dataset();
        let backend = AiLearningBackendSettings::RandomForest(RandomForestSettings::default());
        let (progress, cancel) = no_op_progress();
        let (classifier, _stats) =
            fit_classifier(&backend, &rows, 2, &labels, 2, &progress, &cancel).unwrap();
        let settings = AiLearningSettings {
            schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
            meta: MetaData {
                name: "test".into(),
                ..Default::default()
            },
            backend,
            classifier: AiLearningClassifierSettings::Object {
                feature_spec: AiLearningObjectFeatureSettings::default(),
                class_labels: vec![],
            },
        };

        let saved = finish(settings, classifier);

        assert_eq!(saved.version, CURRENT_SAVED_CLASSIFIER_VERSION);
        assert_eq!(saved.settings.meta.name, "test");
    }

    /// Two classes of 10 examples (groups), 3 rows each: an easy split.
    fn grouped_dataset() -> (Vec<f32>, Vec<u32>, Vec<u32>) {
        let (mut rows, mut labels, mut groups) = (Vec::new(), Vec::new(), Vec::new());
        for g in 0..20u32 {
            let class = g % 2;
            for r in 0..3 {
                let v = class as f32 * 10.0 + (g as f32 * 0.01) + r as f32 * 0.001;
                rows.extend([v, v]);
                labels.push(class);
                groups.push(g);
            }
        }
        (rows, labels, groups)
    }

    #[test]
    fn whole_examples_are_held_back_and_every_class_keeps_one() {
        let classes = vec![vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10], vec![20], vec![30, 31]];
        let held = held_back_groups(
            &classes,
            HeldBack {
                fraction: 0.2,
                seed: 1,
            },
        );
        assert_eq!(held.iter().filter(|g| **g <= 10).count(), 2, "20 % of 10");
        assert!(!held.contains(&20), "a single example stays");
        assert_eq!(
            held.iter().filter(|g| **g >= 30).count(),
            1,
            "at least one, not both"
        );
        let again = held_back_groups(
            &classes,
            HeldBack {
                fraction: 0.2,
                seed: 1,
            },
        );
        assert_eq!(held, again, "the same seed holds back the same");
        let none = held_back_groups(
            &classes,
            HeldBack {
                fraction: 0.0,
                seed: 1,
            },
        );
        assert!(none.is_empty());
    }

    #[test]
    fn partitioning_moves_the_held_back_rows_to_the_end_with_their_labels() {
        let (mut rows, mut labels, mut groups) = grouped_dataset();
        let held: HashSet<u32> = [0, 5].into();
        let train = partition_held_back(&mut rows, 2, &mut labels, &mut groups, &held);
        assert_eq!(train, 54);
        assert!(groups[..train].iter().all(|g| !held.contains(g)));
        assert!(groups[train..].iter().all(|g| held.contains(g)));
        for i in 0..labels.len() {
            assert_eq!(labels[i], groups[i] % 2, "label follows its row");
            assert_eq!(rows[i * 2] >= 10.0, labels[i] == 1, "row follows its label");
        }
    }

    #[test]
    fn the_check_scores_the_held_back_examples_per_class() {
        let (mut rows, mut labels, mut groups) = grouped_dataset();
        let (progress, cancel) = no_op_progress();
        let forest = RandomForestSettings {
            n_trees: 10,
            min_samples_leaf: 1,
            min_samples_split: 2,
            ..Default::default()
        };
        let (_, stats, check) = fit_and_check(
            &AiLearningBackendSettings::RandomForest(forest),
            &mut rows,
            2,
            &mut labels,
            &mut groups,
            2,
            HeldBack {
                fraction: 0.2,
                seed: 3,
            },
            &progress,
            &cancel,
        )
        .unwrap();
        let check = check.expect("held back 2 of 10 per class");
        assert_eq!(check.classes.len(), 2);
        for class in &check.classes {
            assert_eq!(class.held_back, 6, "2 examples of 3 rows, all scored");
            assert_eq!(class.right, 6, "an easy split");
            assert_eq!(class.mistaken_for, None);
        }
        assert!(
            check.classes.iter().all(|c| c.right == c.held_back),
            "every one right"
        );
        assert!(
            matches!(stats, TrainingStats::RandomForest { n_samples: 48, .. }),
            "trained without the held back: {stats:?}"
        );
    }

    #[test]
    fn at_most_a_thousand_held_back_samples_of_a_class_are_scored() {
        // 2 classes of 10 examples, 1000 rows each: 2 examples held back
        // per class = 2000 rows, 1000 of them scored.
        let (mut rows, mut labels, mut groups) = (Vec::new(), Vec::new(), Vec::new());
        for g in 0..20u32 {
            for r in 0..1000 {
                let v = (g % 2) as f32 * 10.0 + r as f32 * 0.0001;
                rows.extend([v, v]);
                labels.push(g % 2);
                groups.push(g);
            }
        }
        let (progress, cancel) = no_op_progress();
        let (_, _, check) = fit_and_check(
            &AiLearningBackendSettings::Knn(KnnSettings {
                k: 3,
                ..Default::default()
            }),
            &mut rows,
            2,
            &mut labels,
            &mut groups,
            2,
            HeldBack {
                fraction: 0.2,
                seed: 1,
            },
            &progress,
            &cancel,
        )
        .unwrap();
        let check = check.unwrap();
        assert!(
            check.classes.iter().all(|c| c.held_back == 1000),
            "{check:?}"
        );
        assert!(
            check.classes.iter().all(|c| c.right == c.held_back),
            "every one right"
        );
    }

    #[test]
    fn nothing_held_back_trains_on_everything_without_a_check() {
        let (mut rows, mut labels, mut groups) = grouped_dataset();
        let (progress, cancel) = no_op_progress();
        let (_, stats, check) = fit_and_check(
            &AiLearningBackendSettings::RandomForest(RandomForestSettings::default()),
            &mut rows,
            2,
            &mut labels,
            &mut groups,
            2,
            HeldBack::default(),
            &progress,
            &cancel,
        )
        .unwrap();
        assert_eq!(check, None);
        assert!(matches!(
            stats,
            TrainingStats::RandomForest { n_samples: 60, .. }
        ));
    }

    #[test]
    fn spawn_training_job_runs_the_closure_and_streams_progress() {
        let (handle, rx, _cancel) = spawn_training_job(42u32, |job, progress, cancel| {
            let _ = progress.send(TrainingProgressEvent::Started {
                total: *job as usize,
            });
            let (rows, labels) = ([0.0, 1.0], [0u32, 1]);
            let (classifier, stats) = fit_classifier(
                &AiLearningBackendSettings::RandomForest(RandomForestSettings::default()),
                &rows,
                1,
                &labels,
                2,
                &progress,
                &cancel,
            )?;
            let _ = progress.send(TrainingProgressEvent::Finished { stats, check: None });
            Ok(finish(
                AiLearningSettings {
                    schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
                    meta: MetaData::default(),
                    backend: AiLearningBackendSettings::RandomForest(
                        RandomForestSettings::default(),
                    ),
                    classifier: AiLearningClassifierSettings::Object {
                        feature_spec: AiLearningObjectFeatureSettings::default(),
                        class_labels: vec![],
                    },
                },
                classifier,
            ))
        });

        let events: Vec<TrainingProgressEvent> = rx.iter().collect();
        assert!(matches!(
            events[0],
            TrainingProgressEvent::Started { total: 42 }
        ));
        assert!(matches!(
            events.last(),
            Some(TrainingProgressEvent::Finished { .. })
        ));

        let result = handle.join().unwrap();
        assert!(result.is_ok());
    }
}
