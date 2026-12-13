//! # run
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The training panel while a training runs and after it (design canvas
//! "AI Training Dialog", boards D1-D9): a classifier's steps, what the
//! top-bar pill says, the result card (one number, a bar per class or set,
//! the weak one), a failed training's card with its fixes. Plain data here;
//! the controller shows it (`show_run`).

use super::AiLearningController;
use crate::{AiLearningState, ResultBarSlint, RunStepSlint};
use evanalyzer_app::training::{ClassCheckExt, ClassifierCheckExt, HeldBackCountExt};
use evanalyzer_cfg::core_types::{
    ClassifierCheck, HeldBackCount, NetworkCheck, TrainingProgressEvent, TrainingStats,
};
use log::warn;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// "3 s", "14 min", "1 h 5 min".
pub(super) fn duration_text(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{} s", s.max(1)),
        60..=3599 => format!("{} min", (s + 30) / 60),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// "~4 s left": the rest of `done` of `total` at the pace so far.
fn eta(start: Instant, done: usize, total: usize) -> String {
    if done == 0 || done >= total {
        return String::new();
    }
    let per = start.elapsed().as_secs_f64() / done as f64;
    let left = Duration::from_secs_f64(per * (total - done) as f64);
    format!("~{} left", duration_text(left))
}

/// A bar of the result card, as plain data.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bar {
    pub name: String,
    pub color: slint::Color,
    pub value: f32,
    pub weak: bool,
}

/// What the panel shows of a run: the phase and every text of it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct RunView {
    pub phase: i32,
    pub title: String,
    pub subtitle: String,
    /// (label, detail, 0 to come / 1 running / 2 done)
    pub steps: Vec<(String, String, i32)>,
    pub fraction: f32,
    pub eta: String,
    pub pill: String,
    pub result_title: String,
    pub result_subtitle: String,
    pub score: String,
    pub score_text: String,
    pub bars: Vec<Bar>,
    pub hint: String,
    pub note: String,
    pub file: String,
    pub setup: String,
    pub fail_title: String,
    pub fail_text: String,
    pub fail_details: String,
    pub out_of_memory: bool,
    pub smaller_crops: i32,
}

/// A classifier's training while it runs (board D1): reading features
/// (per image), fitting (no count, but an MLP's epochs), checking on the
/// held back, saving.
pub(super) struct ClassifierRun {
    pub start: Instant,
    /// "Fitting 50 trees", "Storing the examples", "Training the MLP".
    pub fit_label: String,
    /// "Checking on the 20 % held back"; "" nothing held back.
    pub check_label: String,
    /// "Saving nuclei.evamodel".
    pub save_label: String,
    /// 0 reading, 1 fitting, 2 checking, 3 saving.
    pub step: usize,
    pub images: (usize, usize),
    pub epochs: (usize, usize),
}

impl ClassifierRun {
    /// Follows a progress event; whether anything shown changed.
    pub fn apply(&mut self, event: &TrainingProgressEvent) -> bool {
        match event {
            TrainingProgressEvent::Started { total } => self.images = (0, *total),
            TrainingProgressEvent::ItemCompleted { index, total } if self.step == 0 => {
                self.images = (index + 1, *total)
            }
            TrainingProgressEvent::Training => self.step = 1,
            TrainingProgressEvent::Epoch {
                epoch,
                total_epochs,
                ..
            } => {
                self.step = 1;
                self.epochs = (epoch + 1, *total_epochs);
            }
            TrainingProgressEvent::Checking => self.step = 2,
            _ => return false,
        }
        true
    }

    /// The panel's view of it now.
    pub fn view(&self, title: &str, subtitle: &str) -> RunView {
        let mut steps = vec![
            (
                "Reading features".to_string(),
                format!("{} / {} images", self.images.0, self.images.1),
                0,
            ),
            (
                self.fit_label.clone(),
                if self.epochs.1 > 0 {
                    format!("epoch {} / {}", self.epochs.0, self.epochs.1)
                } else {
                    String::new()
                },
                0,
            ),
        ];
        if !self.check_label.is_empty() {
            steps.push((self.check_label.clone(), String::new(), 0));
        }
        steps.push((self.save_label.clone(), String::new(), 0));
        // The checking step is missing without held back: step 3 is then
        // the third entry.
        let current = if self.check_label.is_empty() && self.step >= 2 {
            self.step - 1
        } else {
            self.step
        };
        for (i, step) in steps.iter_mut().enumerate() {
            step.2 = match i.cmp(&current) {
                std::cmp::Ordering::Less => 2,
                std::cmp::Ordering::Equal => 1,
                std::cmp::Ordering::Greater => 0,
            };
        }
        let (fraction, eta_text, pill) = match self.step {
            0 => (
                self.images.0 as f32 / self.images.1.max(1) as f32 * 0.5,
                eta(self.start, self.images.0, self.images.1),
                format!("features · image {} / {}", self.images.0, self.images.1),
            ),
            1 if self.epochs.1 > 0 => (
                0.5 + 0.4 * self.epochs.0 as f32 / self.epochs.1 as f32,
                String::new(),
                format!("epoch {} / {}", self.epochs.0, self.epochs.1),
            ),
            1 => (-1.0, String::new(), self.fit_label.to_lowercase()),
            2 => (0.9, String::new(), "checking".to_string()),
            _ => (0.95, String::new(), "saving".to_string()),
        };
        RunView {
            phase: 1,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            steps,
            fraction,
            eta: eta_text,
            pill,
            ..Default::default()
        }
    }
}

/// The classifier's result card (boards D2, D3): `names`/`colors` the
/// model's classes, `examples` each one's examples (pixels or objects),
/// `pixels`: a pixel classifier, `held_back` the share held back.
#[allow(clippy::too_many_arguments)]
pub(super) fn classifier_result(
    name: &str,
    model: &str,
    stats: Option<&TrainingStats>,
    check: Option<&ClassifierCheck>,
    names: &[String],
    colors: &[slint::Color],
    examples: &[i32],
    pixels: bool,
    held_back: f32,
    elapsed: Duration,
) -> RunView {
    let total: i32 = examples.iter().sum();
    let unit = if pixels { "pixels" } else { "objects" };
    let mut view = RunView {
        phase: 2,
        result_title: format!("{name} is trained"),
        result_subtitle: format!(
            "{} · {total} {unit} · {}",
            model.to_lowercase(),
            duration_text(elapsed)
        ),
        ..Default::default()
    };
    let _ = stats;
    let Some(check) = check.filter(|c| c.accuracy().is_some()) else {
        view.score_text = if held_back <= 0.0 {
            "Not checked – nothing was held back (Held back 0 %), so there is no accuracy.".into()
        } else {
            "Not checked – every class has a single example, none could be held back.".into()
        };
        return view;
    };
    let all = check.accuracy().unwrap_or(0.0);
    view.score = format!("{all:.2}");
    let percent = (held_back * 100.0).round() as i32;
    view.score_text = if pixels {
        format!("right on the {percent} % of marked pixels held back")
    } else {
        format!(
            "right on the {percent} % of objects held back ({} objects)",
            check.held_back()
        )
    };
    let scored: Vec<(usize, f32)> = check
        .classes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.accuracy().map(|a| (i, a)))
        .collect();
    // The weak one: the lowest, clearly below the rest.
    let weak = scored
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, a)| scored.len() > 1 && *a < 0.85 && *a < all - 0.05)
        .map(|(i, _)| *i);
    view.bars = scored
        .iter()
        .map(|&(i, value)| Bar {
            name: names
                .get(i)
                .cloned()
                .unwrap_or_else(|| format!("Class {}", i + 1)),
            color: colors.get(i).copied().unwrap_or_default(),
            value,
            weak: weak == Some(i),
        })
        .collect();
    if let Some(i) = weak {
        let weak_name = names.get(i).cloned().unwrap_or_default();
        let taken_for = check.classes[i]
            .mistaken_for
            .and_then(|o| names.get(o))
            .map(|o| format!(" is often taken for {o}"))
            .unwrap_or_else(|| " is often wrong".into());
        view.hint = if pixels {
            format!("{weak_name}{taken_for}. Draw more {weak_name} and train again.")
        } else {
            let n = examples.get(i).copied().unwrap_or(0);
            format!(
                "{weak_name}{taken_for} – only {n} examples. Give more objects the class {weak_name} and train again."
            )
        };
    }
    view
}

/// A network's result card (boards D5, D6): `labels` each set's name and
/// colour; `stopped`: stopped by the user, the best epoch kept.
pub(super) fn network_result(
    name: &str,
    stats: Option<&TrainingStats>,
    labels: &[(String, slint::Color)],
    stopped: bool,
    elapsed: Duration,
) -> RunView {
    let mut view = RunView {
        phase: if stopped { 3 } else { 2 },
        result_title: format!("{name} is {}", if stopped { "saved" } else { "trained" }),
        ..Default::default()
    };
    let Some(TrainingStats::Network {
        epochs_run,
        total_epochs,
        check,
        ..
    }) = stats
    else {
        view.result_subtitle = duration_text(elapsed);
        return view;
    };
    let time = duration_text(elapsed);
    match check {
        NetworkCheck::Scored {
            epoch,
            annotated,
            found,
            matched,
            sets,
        } => {
            let kept = epoch + 1;
            view.result_subtitle = if stopped {
                format!(
                    "stopped by you at epoch {epochs_run} of {total_epochs} · kept epoch {kept} · {time}"
                )
            } else if epochs_run < total_epochs {
                format!("kept epoch {kept} of {epochs_run} · stopped early · {time}")
            } else {
                format!("kept epoch {kept} of {epochs_run} · {time}")
            };
            let per_set: Vec<HeldBackCount> = if sets.is_empty() {
                vec![HeldBackCount {
                    annotated: *annotated,
                    found: *found,
                    matched: *matched,
                }]
            } else {
                sets.clone()
            };
            let mean = HeldBackCount::mean_f1(&per_set);
            view.score = format!("{mean:.2}");
            view.score_text = format!(
                "{}F1 on held-back spots · {matched} of {annotated} found, {} wrongly",
                if per_set.len() > 1 { "mean " } else { "" },
                found - matched
            );
            let weak = per_set
                .iter()
                .enumerate()
                .filter(|(_, s)| s.annotated > 0)
                .min_by(|a, b| a.1.f1().total_cmp(&b.1.f1()))
                .filter(|(_, s)| per_set.len() > 1 && s.f1() < 0.85 && s.f1() < mean - 0.05)
                .map(|(i, _)| i);
            view.bars = per_set
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let (label, color) = labels
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| (format!("Set {}", i + 1), slint::Color::default()));
                    Bar {
                        name: label,
                        color,
                        value: s.f1(),
                        weak: weak == Some(i),
                    }
                })
                .collect();
            if stopped {
                view.hint = format!("Fine-tune this file to go on from epoch {kept}.");
            } else if let Some(i) = weak {
                let label = labels.get(i).map(|l| l.0.clone()).unwrap_or_default();
                view.hint = format!(
                    "{label} is weaker – mark more of its spots, or fine-tune this model on it alone."
                );
            }
        }
        unchecked => {
            view.result_subtitle = if stopped {
                format!("stopped by you at epoch {epochs_run} of {total_epochs} · {time}")
            } else {
                format!("{epochs_run} epochs · {time}")
            };
            view.score_text = match unchecked {
                NetworkCheck::TooFewImages { images } => format!(
                    "Not checked – {images} images are too few to hold one back. Draw validation areas for an F1."
                ),
                NetworkCheck::NoAnnotations { .. } => {
                    "Not checked – the held-back images have no marked spots. The last epoch is kept.".into()
                }
                _ => "Not checked – no F1; the last epoch is kept.".into(),
            };
        }
    }
    if labels.len() > 1 {
        view.note = format!(
            "Add to pipeline adds {} pipelines – one per set, all with this model.",
            labels.len()
        );
    }
    view
}

/// A failed training's card (board D7): out of the GPU's memory, with
/// smaller crops (`crop`: the size it had) or the CPU as fixes; else the
/// error as it came.
pub(super) fn failed(error: &str, crop: i32, network: bool) -> RunView {
    let out_of_memory = network && error.to_lowercase().contains("out of memory");
    let smaller = if out_of_memory && crop / 2 >= 32 {
        crop / 2
    } else {
        0
    };
    RunView {
        phase: 4,
        fail_title: "The training stopped".into(),
        fail_text: if out_of_memory {
            format!(
                "The GPU ran out of memory – nothing is saved. Crops of {crop} px need more memory than it has free. Try one of these:"
            )
        } else {
            "Nothing is saved.".into()
        },
        fail_details: error.to_string(),
        out_of_memory,
        smaller_crops: smaller,
        ..Default::default()
    }
}

impl AiLearningController {
    /// Shows `view` in the panel (and the pill) - from any thread.
    pub(super) fn show_run(&self, view: RunView) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            state.set_run_phase(view.phase);
            if view.phase == 1 {
                state.set_run_title(view.title.into());
                state.set_run_subtitle(view.subtitle.into());
                let steps: Vec<RunStepSlint> = view
                    .steps
                    .into_iter()
                    .map(|(label, detail, state)| RunStepSlint {
                        label: label.into(),
                        detail: detail.into(),
                        state,
                    })
                    .collect();
                state.set_run_steps(ModelRc::new(VecModel::from(steps)));
                state.set_run_fraction(view.fraction);
                state.set_run_eta(view.eta.into());
                state.set_pill_text(view.pill.into());
                return;
            }
            state.set_result_title(view.result_title.into());
            state.set_result_subtitle(view.result_subtitle.into());
            state.set_result_score(view.score.into());
            state.set_result_score_text(view.score_text.into());
            let bars: Vec<ResultBarSlint> = view
                .bars
                .into_iter()
                .map(|b| ResultBarSlint {
                    name: b.name.into(),
                    color: b.color,
                    value: b.value,
                    text: format!("{:.2}", b.value).into(),
                    weak: b.weak,
                })
                .collect();
            state.set_result_bars(ModelRc::new(VecModel::from(bars)));
            state.set_result_hint(view.hint.into());
            state.set_result_note(view.note.into());
            state.set_result_file(view.file.into());
            state.set_result_setup(view.setup.into());
            state.set_fail_title(view.fail_title.into());
            state.set_fail_text(view.fail_text.into());
            state.set_fail_details(view.fail_details.into());
            state.set_fail_out_of_memory(view.out_of_memory);
            state.set_fail_smaller_crops(view.smaller_crops);
        }) {
            warn!("Failed to show the training run: {e}");
        }
    }

    /// The training ended while the dialog was closed: a toast in the
    /// window says so (and opens the dialog).
    pub(super) fn toast_if_closed(&self, text: String) {
        let ui_weak = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let open = ui.global::<crate::GlobalAppState>().get_active_dialog()
                    == crate::DialogType::AiLearning;
                if !open {
                    ui.global::<AiLearningState>().set_done_toast(text.into());
                }
            }
        });
    }

    /// The run's callbacks: back to the setup, show the file, the fixes.
    pub(super) fn attach_run_callbacks(self: &Arc<Self>, ui: &crate::AppWindow) {
        let state = ui.global::<AiLearningState>();
        let ui_weak = self.ui.clone();
        state.on_back_to_setup(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AiLearningState>().set_run_phase(0);
            }
        });
        let manager = self.clone();
        state.on_show_result_file(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let file = ui.global::<AiLearningState>().get_result_file().to_string();
            if let Some(dir) = std::path::Path::new(&file).parent() {
                manager.open_folder(dir.to_path_buf());
            }
        });
        let manager = self.clone();
        state.on_fine_tune_result(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let file = state.get_result_file();
            let mut dl = state.get_dl();
            dl.start = 1;
            dl.start_file = file.clone();
            state.set_dl(dl);
            let path = std::path::PathBuf::from(file.as_str());
            state.set_dl_start_name(
                path.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default()
                    .into(),
            );
            state.set_run_phase(0);
            manager.sync_deep_learning_to_slint();
        });
        let manager = self.clone();
        state.on_retry_smaller_crops(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let mut dl = state.get_dl();
            dl.patch_size = state.get_fail_smaller_crops().max(32);
            state.set_dl(dl);
            state.set_run_phase(0);
            state.invoke_trigger_train();
        });
        let manager = self.clone();
        state.on_retry_on_cpu(move || {
            let Some(ui) = manager.ui.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let mut dl = state.get_dl();
            dl.gpu = false;
            state.set_dl(dl);
            state.set_run_phase(0);
            state.invoke_trigger_train();
        });
    }

    /// Shows `dir` in the file manager (on a server: the app's file
    /// browser there).
    fn open_folder(&self, dir: std::path::PathBuf) {
        if self.app_state.backend().is_remote() {
            let request = crate::FileRequest::open_file("Models").start_in(dir);
            self.app_state.file_browser.open(request, |_| {});
            return;
        }
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::core_types::ClassCheck;

    #[test]
    fn durations_read_short() {
        assert_eq!(duration_text(Duration::from_millis(300)), "1 s");
        assert_eq!(duration_text(Duration::from_secs(42)), "42 s");
        assert_eq!(duration_text(Duration::from_secs(14 * 60 + 10)), "14 min");
        assert_eq!(duration_text(Duration::from_secs(3900)), "1 h 5 min");
    }

    #[test]
    fn a_classifier_run_walks_its_steps() {
        let mut run = ClassifierRun {
            start: Instant::now(),
            fit_label: "Fitting 50 trees".into(),
            check_label: "Checking on the 20 % held back".into(),
            save_label: "Saving nuclei.evamodel".into(),
            step: 0,
            images: (0, 0),
            epochs: (0, 0),
        };
        run.apply(&TrainingProgressEvent::Started { total: 4 });
        run.apply(&TrainingProgressEvent::ItemCompleted { index: 3, total: 4 });
        let view = run.view("nuclei", "Random forest");
        assert_eq!(
            view.steps[0],
            ("Reading features".into(), "4 / 4 images".into(), 1)
        );
        assert_eq!(view.pill, "features · image 4 / 4");
        run.apply(&TrainingProgressEvent::Training);
        let view = run.view("nuclei", "Random forest");
        assert_eq!(
            (view.steps[0].2, view.steps[1].2, view.steps[2].2),
            (2, 1, 0)
        );
        assert!(view.fraction < 0.0, "fitting has no count");
        run.apply(&TrainingProgressEvent::Checking);
        assert_eq!(run.view("n", "m").steps[2].2, 1);
        // Without held back: no checking step.
        run.check_label.clear();
        run.step = 3;
        let view = run.view("n", "m");
        assert_eq!(view.steps.len(), 3);
        assert_eq!(view.steps[2].2, 1, "saving");
    }

    #[test]
    fn the_result_names_the_weak_class() {
        let check = ClassifierCheck {
            classes: vec![
                ClassCheck {
                    held_back: 100,
                    right: 93,
                    mistaken_for: Some(1),
                },
                ClassCheck {
                    held_back: 37,
                    right: 26,
                    mistaken_for: Some(0),
                },
            ],
        };
        let names = ["Live cell".to_string(), "Dead cell".to_string()];
        let view = classifier_result(
            "live-dead",
            "Random forest · 50 trees",
            None,
            Some(&check),
            &names,
            &[],
            &[148, 37],
            false,
            0.2,
            Duration::from_secs(1),
        );
        assert_eq!(view.result_title, "live-dead is trained");
        assert_eq!(
            view.result_subtitle,
            "random forest · 50 trees · 185 objects · 1 s"
        );
        assert_eq!(view.score, "0.87", "119 of 137");
        assert!(view.bars[1].weak && !view.bars[0].weak);
        assert!(
            view.hint
                .starts_with("Dead cell is often taken for Live cell – only 37 examples."),
            "{}",
            view.hint
        );
        let unchecked = classifier_result(
            "x",
            "k-NN",
            None,
            None,
            &names,
            &[],
            &[1, 1],
            true,
            0.0,
            Duration::ZERO,
        );
        assert_eq!(unchecked.score, "");
        assert!(unchecked.score_text.contains("Held back 0 %"));
    }

    #[test]
    fn a_stopped_network_keeps_its_best_epoch() {
        let count = |annotated, found, matched| HeldBackCount {
            annotated,
            found,
            matched,
        };
        let stats = TrainingStats::Network {
            epochs_run: 64,
            total_epochs: 200,
            final_train_loss: 0.1,
            final_val_loss: Some(0.2),
            check: NetworkCheck::Scored {
                epoch: 57,
                annotated: 1228,
                found: 1233,
                matched: 1153,
                sets: vec![
                    count(404, 401, 380),
                    count(100, 93, 81),
                    count(724, 739, 692),
                ],
            },
        };
        let labels = vec![
            ("Spots CY5".to_string(), slint::Color::default()),
            ("Spots CY7".to_string(), slint::Color::default()),
            ("Spots FITC".to_string(), slint::Color::default()),
        ];
        let view = network_result(
            "spots-all",
            Some(&stats),
            &labels,
            true,
            Duration::from_secs(360),
        );
        assert_eq!(view.phase, 3);
        assert_eq!(view.result_title, "spots-all is saved");
        assert_eq!(
            view.result_subtitle,
            "stopped by you at epoch 64 of 200 · kept epoch 58 · 6 min"
        );
        assert!(
            view.score_text
                .starts_with("mean F1 on held-back spots · 1153 of 1228 found, 80 wrongly")
        );
        assert_eq!(view.bars.len(), 3);
        assert!(view.hint.contains("epoch 58"));
        assert!(view.note.contains("3 pipelines"));
    }

    #[test]
    fn out_of_gpu_memory_offers_smaller_crops_and_the_cpu() {
        let view = failed("CUDA out of memory: tried to allocate 1.2 GiB", 256, true);
        assert!(view.out_of_memory);
        assert_eq!(view.smaller_crops, 128);
        assert!(view.fail_text.contains("256 px"));
        let other = failed("disk full", 128, true);
        assert!(!other.out_of_memory);
        assert_eq!(other.fail_details, "disk full");
    }

    /// Not checked: the card says why, and how to get an F1.
    #[test]
    fn a_network_without_a_check_says_why() {
        let stats = |epochs_run, check| TrainingStats::Network {
            epochs_run,
            total_epochs: 10,
            final_train_loss: 0.1,
            final_val_loss: None,
            check,
        };
        let minute = Duration::from_secs(60);
        for (check, expected) in [
            (NetworkCheck::Off, "the last epoch is kept"),
            (
                NetworkCheck::TooFewImages { images: 2 },
                "2 images are too few",
            ),
            (
                NetworkCheck::NoAnnotations { images: 1 },
                "have no marked spots",
            ),
        ] {
            let view = network_result("m", Some(&stats(10, check)), &[], false, minute);
            assert!(view.score.is_empty() && view.bars.is_empty());
            assert!(view.score_text.contains(expected), "{}", view.score_text);
            assert!(view.result_subtitle.starts_with("10 epochs"));
        }
        let stopped = network_result("m", Some(&stats(3, NetworkCheck::Off)), &[], true, minute);
        assert!(
            stopped
                .result_subtitle
                .starts_with("stopped by you at epoch 3 of 10")
        );
        let unknown = network_result("m", None, &[], false, minute);
        assert_eq!(unknown.result_subtitle, duration_text(minute));
    }

    /// Two sets, one found worse: its bar is marked, the hint names it.
    #[test]
    fn the_weaker_set_is_named() {
        let count = |matched| HeldBackCount {
            annotated: 10,
            found: 10,
            matched,
        };
        let stats = TrainingStats::Network {
            epochs_run: 6,
            total_epochs: 10,
            final_train_loss: 0.1,
            final_val_loss: None,
            check: NetworkCheck::Scored {
                epoch: 4,
                annotated: 20,
                found: 20,
                matched: 15,
                sets: vec![count(10), count(5)],
            },
        };
        let labels = [
            ("CY5".to_string(), slint::Color::default()),
            ("CY7".to_string(), slint::Color::default()),
        ];
        let view = network_result("m", Some(&stats), &labels, false, Duration::from_secs(5));
        assert!(
            view.result_subtitle
                .starts_with("kept epoch 5 of 6 · stopped early")
        );
        assert_eq!(view.score, "0.75");
        assert!(view.score_text.starts_with("mean F1"));
        let weak: Vec<bool> = view.bars.iter().map(|b| b.weak).collect();
        assert_eq!(weak, [false, true]);
        assert!(view.hint.starts_with("CY7 is weaker"), "{}", view.hint);
        assert!(view.note.contains("adds 2 pipelines"));
    }
}
