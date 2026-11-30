//! # events
//!
//! Progress events streamed by `evanalyzer_core`'s classifier training jobs.
//!
//! Lives here rather than in core so front ends (GUI/CLI, and later a remote
//! client) can consume them through `evanalyzer_app` without depending on the
//! engine crate, and so they can be serialized across a transport.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Progress reported by both `evanalyzer_core::PixelTrainingJob::run` and
/// `evanalyzer_core::ObjectTrainingJob::run`. The pixel job is the only one
/// that reads images tile-by-tile, hence the `ImageTilesScheduled`/`Tile*`
/// variants; the object job (reading only the regions under its objects)
/// reports `Started`, `ImageFailed`, `ItemCompleted`, `ObjectSkipped`,
/// `Training` and `Finished`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrainingProgressEvent {
    Started {
        total: usize,
    },
    ImageTilesScheduled {
        image_index: usize,
        total_tiles: usize,
    },
    TileProcessed {
        image_index: usize,
        tile_index: usize,
        total_tiles: usize,
    },
    ItemCompleted {
        index: usize,
        total: usize,
    },
    ImageFailed {
        path: PathBuf,
    },
    /// An object's `object_class` set matched zero or more than one of the
    /// model's configured `class_labels` - ambiguous, so it's excluded from
    /// training rather than guessed at.
    ObjectSkipped {
        index: usize,
        reason: String,
    },
    Training,
    /// A classifier is trained and classifies the examples it held back
    /// (its check) - sent only when it holds some back.
    Checking,
    /// One MLP training epoch finished. Only ever sent by the `Mlp` backend
    /// (core's `fit_mlp`) — `RandomForest`/`Knn` fit in one blocking
    /// smartcore call with no per-iteration hook to report from, so they
    /// only ever emit the surrounding `Training`/`Finished` events.
    ///
    /// Sending is throttled (see `fit_mlp`'s `report_every`) rather than sent
    /// for every epoch of a large `epochs` count, but the final epoch is
    /// always sent so the GUI's last-seen value matches `Finished`'s stats.
    Epoch {
        epoch: usize,
        total_epochs: usize,
        train_loss: f32,
        /// `None` when the dataset was too small for a held-out split (see
        /// core's `train_val_split`) - there's then no generalization
        /// signal, only the training-loss curve.
        val_loss: Option<f32>,
        /// A network's check on its held-back areas this epoch - `None` for
        /// the classifiers and a network without validation.
        #[serde(default)]
        held_back: Option<HeldBackCount>,
        /// The same check per set (`DeepLearningSettings::sets`), in set
        /// order - empty without a check.
        #[serde(default)]
        held_back_sets: Vec<HeldBackCount>,
    },
    Finished {
        stats: TrainingStats,
        /// A classifier's check on the examples it held back - `None`
        /// without held-back examples (nothing held back, a class with a
        /// single example only) and for the networks (`stats` has theirs).
        #[serde(default)]
        check: Option<ClassifierCheck>,
    },
}

/// A classifier's check on the examples it held back (never trained on):
/// per class, in the model's class order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClassifierCheck {
    pub classes: Vec<ClassCheck>,
}

/// One class of a [`ClassifierCheck`]: its held-back samples (pixels or
/// objects), how many it got right, and the class (index) it took the
/// others for most often.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClassCheck {
    pub held_back: usize,
    pub right: usize,
    pub mistaken_for: Option<usize>,
}

impl ClassCheck {
    /// The share it got right; `None` without held-back samples.
    pub fn accuracy(&self) -> Option<f32> {
        (self.held_back > 0).then(|| self.right as f32 / self.held_back as f32)
    }
}

impl ClassifierCheck {
    /// Held-back samples of every class.
    pub fn held_back(&self) -> usize {
        self.classes.iter().map(|c| c.held_back).sum()
    }

    /// The share of all held-back samples it got right; `None` without any.
    pub fn accuracy(&self) -> Option<f32> {
        let held_back = self.held_back();
        (held_back > 0)
            .then(|| self.classes.iter().map(|c| c.right).sum::<usize>() as f32 / held_back as f32)
    }
}

/// Backend-specific summary reported once, alongside `TrainingProgressEvent::Finished`,
/// for the GUI's post-training results banner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrainingStats {
    RandomForest {
        n_trees: usize,
        n_samples: usize,
    },
    Knn {
        k: usize,
        n_samples: usize,
    },
    Mlp {
        /// Equal to `total_epochs` unless training was cancelled mid-run -
        /// cancellation surfaces as `InternalErrors::Cancelled` from `run()`
        /// though, so in practice this only ever reaches the GUI as
        /// `total_epochs`; kept distinct from it for when partial-result
        /// reporting on cancel is added.
        epochs_run: usize,
        total_epochs: usize,
        final_train_loss: f32,
        /// `None` when the dataset was too small for a held-out split.
        final_val_loss: Option<f32>,
        /// The lowest validation loss seen at any epoch, and which epoch it
        /// was at - lets the GUI point out overfitting concretely ("best
        /// epoch was 210 of 300; final validation loss is N% worse") instead
        /// of guessing at a threshold itself. `None` alongside `final_val_loss`.
        best_val_loss: Option<f32>,
        best_val_epoch: Option<usize>,
    },
    /// A deep-learning network (SpotNet; U-Net, StarDist, Cellpose later):
    /// trained in epochs, the kept model checked on held-back areas.
    Network {
        epochs_run: usize,
        total_epochs: usize,
        final_train_loss: f32,
        /// `None` without held-back areas.
        final_val_loss: Option<f32>,
        check: NetworkCheck,
    },
}

/// What a network found on its held-back areas: `matched` of the
/// `annotated` objects, and `found - matched` wrongly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldBackCount {
    pub annotated: usize,
    pub found: usize,
    pub matched: usize,
}

impl HeldBackCount {
    /// Found and wrongly found in one number, 1 = perfect: the harmonic
    /// mean of precision (1 when nothing was found) and recall (1 when
    /// nothing is annotated) - as nn scores the check.
    pub fn f1(&self) -> f32 {
        let precision = if self.found == 0 {
            1.0
        } else {
            self.matched as f32 / self.found as f32
        };
        let recall = if self.annotated == 0 {
            1.0
        } else {
            self.matched as f32 / self.annotated as f32
        };
        if precision + recall == 0.0 {
            0.0
        } else {
            2.0 * precision * recall / (precision + recall)
        }
    }

    /// The sets' mean F1, the number that picks the best epoch: sets
    /// without an annotated object held back left out unless all are. 0
    /// without sets.
    pub fn mean_f1(sets: &[HeldBackCount]) -> f32 {
        let annotated: Vec<&HeldBackCount> = sets.iter().filter(|s| s.annotated > 0).collect();
        let counted: Vec<&HeldBackCount> = if annotated.is_empty() {
            sets.iter().collect()
        } else {
            annotated
        };
        if counted.is_empty() {
            return 0.0;
        }
        counted.iter().map(|s| s.f1()).sum::<f32>() / counted.len() as f32
    }
}

/// How a network's training was checked on held-back areas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NetworkCheck {
    /// The kept model (of `epoch`) found `matched` of the `annotated`
    /// objects there, and `found - matched` wrongly - all sets together,
    /// and per set in `sets` (in set order).
    Scored {
        epoch: usize,
        annotated: usize,
        found: usize,
        matched: usize,
        #[serde(default)]
        sets: Vec<HeldBackCount>,
    },
    /// Switched off.
    Off,
    /// Too few images to hold one back and no validation area drawn.
    TooFewImages { images: usize },
    /// Not checked: the `images` held back (validation images or areas, or
    /// the ones chosen automatically) have no annotated object - "find
    /// nothing" would have scored best there. The last model is kept.
    NoAnnotations { images: usize },
}

#[cfg(test)]
mod tests {
    use super::HeldBackCount;

    fn count(annotated: usize, found: usize, matched: usize) -> HeldBackCount {
        HeldBackCount {
            annotated,
            found,
            matched,
        }
    }

    #[test]
    fn f1_is_one_for_a_perfect_check_and_zero_for_nothing_right() {
        assert_eq!(count(10, 10, 10).f1(), 1.0);
        assert_eq!(count(10, 5, 0).f1(), 0.0);
        assert_eq!(count(0, 0, 0).f1(), 1.0);
    }

    #[test]
    fn the_mean_f1_weighs_every_set_the_same_and_skips_sets_without_spots() {
        assert_eq!(
            HeldBackCount::mean_f1(&[count(100, 100, 100), count(2, 0, 0)]),
            0.5
        );
        assert_eq!(
            HeldBackCount::mean_f1(&[count(4, 4, 4), count(0, 0, 0)]),
            1.0
        );
        assert_eq!(HeldBackCount::mean_f1(&[]), 0.0);
    }
}
