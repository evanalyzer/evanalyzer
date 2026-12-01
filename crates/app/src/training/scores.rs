//! # scores
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-01
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The numbers a training's check gives, for the front ends (the training
//! panel's result card and progress, the command line's summary) - cfg
//! keeps only the counts (its file format): a classifier's share right per
//! class and overall, a network's F1 per set and their mean.

use evanalyzer_cfg::core_types::{ClassCheck, ClassifierCheck, HeldBackCount};

/// The share a class of a classifier's check got right.
pub trait ClassCheckExt {
    /// `None` without held-back samples.
    fn accuracy(&self) -> Option<f32>;
}

impl ClassCheckExt for ClassCheck {
    fn accuracy(&self) -> Option<f32> {
        (self.held_back > 0).then(|| self.right as f32 / self.held_back as f32)
    }
}

/// A classifier's check over every class.
pub trait ClassifierCheckExt {
    /// Held-back samples of every class.
    fn held_back(&self) -> usize;
    /// The share of all held-back samples it got right; `None` without any.
    fn accuracy(&self) -> Option<f32>;
}

impl ClassifierCheckExt for ClassifierCheck {
    fn held_back(&self) -> usize {
        self.classes.iter().map(|c| c.held_back).sum()
    }

    fn accuracy(&self) -> Option<f32> {
        let held_back = self.held_back();
        (held_back > 0)
            .then(|| self.classes.iter().map(|c| c.right).sum::<usize>() as f32 / held_back as f32)
    }
}

/// A network's check of a set in one number.
pub trait HeldBackCountExt: Sized {
    /// Found and wrongly found in one number, 1 = perfect: the harmonic
    /// mean of precision (1 when nothing was found) and recall (1 when
    /// nothing is annotated) - as nn scores the check.
    fn f1(&self) -> f32;

    /// The sets' mean F1, the number that picks the best epoch: sets
    /// without an annotated object held back left out unless all are. 0
    /// without sets.
    fn mean_f1(sets: &[Self]) -> f32;
}

impl HeldBackCountExt for HeldBackCount {
    fn f1(&self) -> f32 {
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

    fn mean_f1(sets: &[HeldBackCount]) -> f32 {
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_classifier_check_is_the_share_right_per_class_and_overall() {
        let check = ClassifierCheck {
            classes: vec![
                ClassCheck {
                    held_back: 100,
                    right: 97,
                    mistaken_for: Some(1),
                },
                ClassCheck {
                    held_back: 0,
                    right: 0,
                    mistaken_for: None,
                },
            ],
        };
        assert_eq!(check.classes[0].accuracy(), Some(0.97));
        assert_eq!(check.classes[1].accuracy(), None);
        assert_eq!(check.held_back(), 100);
        assert_eq!(check.accuracy(), Some(0.97));
        assert_eq!(ClassifierCheck::default().accuracy(), None);
    }
}
