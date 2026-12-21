//! # summary
//!
//! A finished training in words - the same line in the app's training
//! panel and on the command line.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// A training's result in one line - per backend, since each carries
/// different numbers: what the training panel's banner and the command
/// line show after a training.
pub fn describe_training_stats(stats: &evanalyzer_cfg::core_types::TrainingStats) -> String {
    use super::scores::HeldBackCountExt;
    use evanalyzer_cfg::core_types::TrainingStats;
    match stats {
        TrainingStats::RandomForest { n_trees, n_samples } => {
            format!("{n_trees} tree(s), trained on {n_samples} sample(s).")
        }
        TrainingStats::Knn { k, n_samples } => {
            format!("k={k}, trained on {n_samples} sample(s).")
        }
        TrainingStats::Mlp {
            epochs_run,
            total_epochs,
            final_train_loss,
            final_val_loss,
            best_val_loss,
            best_val_epoch,
        } => {
            let mut line = format!(
                "{epochs_run}/{total_epochs} epoch(s), final train loss {final_train_loss:.4}"
            );
            let (Some(final_val), Some(best_val), Some(best_epoch)) =
                (final_val_loss, best_val_loss, best_val_epoch)
            else {
                line.push('.');
                return line;
            };
            line.push_str(&format!(", validation loss {final_val:.4}"));
            // A validation loss that ended up meaningfully worse than the
            // best epoch seen, well before the end of training, is the
            // classic overfitting signature - flag it rather than making
            // the user compare the numbers themselves. 5%/20% are rough
            // thresholds, not derived from anything - just "clearly worse"
            // and "stopped improving with training to spare".
            let epochs_since_best = epochs_run.saturating_sub(*best_epoch);
            let regressed = *final_val > *best_val * 1.05;
            let early = *epochs_run > 0 && epochs_since_best as f64 > *total_epochs as f64 * 0.2;
            if regressed && early {
                line.push_str(&format!(
                    " - possible overfitting: best validation loss {best_val:.4} was at epoch {}, {epochs_since_best} epoch(s) before the end.",
                    *best_epoch + 1
                ));
            } else {
                line.push('.');
            }
            line
        }
        TrainingStats::Network {
            epochs_run,
            total_epochs,
            final_train_loss,
            check,
            ..
        } => {
            use evanalyzer_cfg::core_types::NetworkCheck;
            let line = format!(
                "{epochs_run}/{total_epochs} epoch(s), final train loss {final_train_loss:.4}"
            );
            match check {
                NetworkCheck::Scored {
                    epoch,
                    annotated,
                    found,
                    matched,
                    sets,
                } => {
                    let per_set = if sets.len() > 1 {
                        let scores: Vec<String> = sets
                            .iter()
                            .enumerate()
                            .map(|(i, s)| format!("set {} {:.2}", i + 1, s.f1()))
                            .collect();
                        format!(
                            " F1 per set: {} (mean {:.2}).",
                            scores.join(", "),
                            evanalyzer_cfg::core_types::HeldBackCount::mean_f1(sets)
                        )
                    } else {
                        String::new()
                    };
                    format!(
                        "{line}; kept epoch {}: found {matched} of {annotated} held-back object(s), {} wrongly.{per_set}",
                        epoch + 1,
                        found - matched
                    )
                }
                NetworkCheck::Off => format!("{line}; not checked on held-back areas."),
                NetworkCheck::TooFewImages { images } => format!(
                    "{line}; not checked: {images} image(s) - draw a validation area to check it."
                ),
                NetworkCheck::NoAnnotations { images } => format!(
                    "{line}; not checked: the {images} held-back image(s) have no annotated \
                     object - mark an annotated image as Validation or draw validation areas \
                     around annotated objects."
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_training_stats_per_backend_and_flags_overfitting() {
        use evanalyzer_cfg::core_types::TrainingStats;
        assert_eq!(
            describe_training_stats(&TrainingStats::RandomForest {
                n_trees: 10,
                n_samples: 50
            }),
            "10 tree(s), trained on 50 sample(s)."
        );
        assert_eq!(
            describe_training_stats(&TrainingStats::Knn {
                k: 5,
                n_samples: 20
            }),
            "k=5, trained on 20 sample(s)."
        );
        let mlp = |final_val: Option<f32>, best_val: Option<f32>, best_epoch: Option<usize>| {
            describe_training_stats(&TrainingStats::Mlp {
                epochs_run: 100,
                total_epochs: 100,
                final_train_loss: 0.1,
                final_val_loss: final_val,
                best_val_loss: best_val,
                best_val_epoch: best_epoch,
            })
        };
        assert_eq!(
            mlp(None, None, None),
            "100/100 epoch(s), final train loss 0.1000."
        );
        assert_eq!(
            mlp(Some(0.2), Some(0.2), Some(99)),
            "100/100 epoch(s), final train loss 0.1000, validation loss 0.2000."
        );
        let overfit = mlp(Some(0.5), Some(0.2), Some(10));
        assert!(overfit.contains("possible overfitting"), "{overfit}");
        assert!(overfit.contains("epoch 11"), "{overfit}");
    }

    #[test]
    fn a_network_held_back_without_annotations_says_how_to_check_it() {
        use evanalyzer_cfg::core_types::{NetworkCheck, TrainingStats};
        let line = describe_training_stats(&TrainingStats::Network {
            epochs_run: 200,
            total_epochs: 200,
            final_train_loss: 0.02,
            final_val_loss: None,
            check: NetworkCheck::NoAnnotations { images: 3 },
        });
        assert!(line.starts_with("200/200 epoch(s)"), "{line}");
        assert!(
            line.contains("the 3 held-back image(s) have no annotated object"),
            "{line}"
        );
        assert!(line.contains("Validation"), "{line}");
    }

    fn network(check: evanalyzer_cfg::core_types::NetworkCheck) -> String {
        describe_training_stats(&evanalyzer_cfg::core_types::TrainingStats::Network {
            epochs_run: 10,
            total_epochs: 20,
            final_train_loss: 0.5,
            final_val_loss: Some(0.6),
            check,
        })
    }

    /// Scored on held-back areas: the kept epoch, what it found and how
    /// often wrongly; with several sets the F1 of each and their mean.
    #[test]
    fn a_scored_network_names_its_kept_epoch_and_the_sets() {
        use evanalyzer_cfg::core_types::{HeldBackCount, NetworkCheck};
        let one = network(NetworkCheck::Scored {
            epoch: 4,
            annotated: 10,
            found: 9,
            matched: 8,
            sets: vec![],
        });
        assert_eq!(
            one,
            "10/20 epoch(s), final train loss 0.5000; kept epoch 5: found 8 of 10 \
             held-back object(s), 1 wrongly."
        );
        let sets = vec![
            HeldBackCount {
                annotated: 4,
                found: 4,
                matched: 4,
            },
            HeldBackCount {
                annotated: 2,
                found: 0,
                matched: 0,
            },
        ];
        let several = network(NetworkCheck::Scored {
            epoch: 0,
            annotated: 6,
            found: 4,
            matched: 4,
            sets,
        });
        assert!(
            several.ends_with(" F1 per set: set 1 1.00, set 2 0.00 (mean 0.50)."),
            "{several}"
        );
    }

    #[test]
    fn an_unchecked_network_says_why() {
        use evanalyzer_cfg::core_types::NetworkCheck;
        assert_eq!(
            network(NetworkCheck::Off),
            "10/20 epoch(s), final train loss 0.5000; not checked on held-back areas."
        );
        let few = network(NetworkCheck::TooFewImages { images: 1 });
        assert!(
            few.ends_with("not checked: 1 image(s) - draw a validation area to check it."),
            "{few}"
        );
    }
}
