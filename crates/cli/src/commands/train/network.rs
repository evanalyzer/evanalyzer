//! # network
//!
//! `evanalyzer train network`: a deep-learning network (SpotNet) from a
//! project's annotations, as the app's Deep-Learning tab trains it - one
//! line per epoch, the result line of the tab, the model saved as
//! `models/<name>.safetensors`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::args::{TrainDeviceArg, TrainNetworkArgs};
use evanalyzer_app::backend::Backend;
use evanalyzer_app::project::load_project;
use evanalyzer_app::training::HeldBackCountExt;
use evanalyzer_app::training::{
    NetworkTrainingRequest, StartTrainingError, TrainedArtifact, describe_training_stats,
};
use evanalyzer_cfg::core_types::{
    HeldBackCount, InternalErrors, NetworkCheck, TrainingProgressEvent, TrainingStats,
};
use evanalyzer_cfg::settings::deep_learning_settings::{DeepLearningDevice, DeepLearningSettings};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub fn run(args: TrainNetworkArgs, backend: &dyn Backend) -> Result<(), InternalErrors> {
    let common = &args.common;
    let project = load_project(backend.files(), &common.project)?;
    let settings = settings(&args)?;
    let model_name = super::model_name(common.model_name.as_deref(), &settings.meta.name)?;
    let destination = super::destination(common, &model_name);
    let project_dir = destination.project_dir.clone();
    let mut log = args.log.as_deref().map(EpochLog::create).transpose()?;

    println!("Project:   {}", common.project.display());
    println!("Settings:  {}", args.settings.display());
    let channels: Vec<&Vec<i32>> = settings.sets.iter().map(|s| &s.channels).collect();
    println!(
        "Training:  {:?} on {} set(s), channel(s) {:?}, {} epoch(s), {:?}",
        settings.model,
        settings.sets.len(),
        channels,
        settings.training.epochs,
        settings.device
    );

    let training = backend
        .start_network_training(NetworkTrainingRequest {
            project: project.settings.clone(),
            settings,
            images: super::images(common),
            z_stack_handling: super::z_stack_handling(common.z_stack_handling),
            save_to: Some(destination),
        })
        .map_err(|e| match e {
            StartTrainingError::NoTrainingData => InternalErrors::InvalidArgument(e.to_string()),
            StartTrainingError::Failed(e) => e,
        })?;

    // Ctrl+C: the first stops after this epoch with the best model so far,
    // the second cancels.
    let cancel = training.cancel_handle();
    let stop = training.stop_handle();
    let stopping = Arc::new(AtomicBool::new(false));
    if let Err(e) = ctrlc::set_handler(move || match &stop {
        Some(stop) if !stopping.swap(true, Ordering::SeqCst) => {
            eprintln!(
                "\nStopping after this epoch, keeping the best model (Ctrl+C again cancels)..."
            );
            stop.cancel();
        }
        _ => {
            eprintln!("\nCancelling...");
            cancel.cancel();
        }
    }) {
        eprintln!("Warning: could not install Ctrl+C handler: {e}");
    }

    let start = Instant::now();
    let mut stats = None;
    for event in training.events() {
        match event {
            TrainingProgressEvent::Started { total } => {
                println!("Samples:   {total}");
            }
            TrainingProgressEvent::ImageFailed { path } => {
                println!("FAILED to read image: {}", path.display());
            }
            TrainingProgressEvent::ObjectSkipped { index, reason } => {
                println!("Skipped object {index}: {reason}");
            }
            TrainingProgressEvent::Epoch {
                epoch,
                total_epochs,
                train_loss,
                val_loss,
                held_back,
                held_back_sets,
            } => {
                println!(
                    "{}",
                    epoch_line(
                        epoch,
                        total_epochs,
                        train_loss,
                        val_loss,
                        held_back,
                        &held_back_sets
                    )
                );
                if let Some(log) = log.as_mut() {
                    log.write(epoch, train_loss, val_loss, held_back)?;
                }
            }
            TrainingProgressEvent::Finished { stats: s, .. } => stats = Some(s),
            _ => {}
        }
    }
    let model = training.wait()?;
    let path = model.save(backend.files(), &project_dir, &model_name)?;

    if let Some(stats) = &stats {
        let line = describe_training_stats(stats);
        if unchecked(stats) {
            eprintln!("\nWarning: {line}");
        } else {
            println!("\n{line}");
        }
    }
    println!(
        "Done: trained in {:.1?}. Model saved to: {}",
        start.elapsed(),
        path.display()
    );
    Ok(())
}

/// The settings file with the command line's overrides.
fn settings(args: &TrainNetworkArgs) -> Result<DeepLearningSettings, InternalErrors> {
    let raw = super::read_settings(&args.settings, "DeepLearningSettings")?;
    let mut settings = evanalyzer_cfg::load_deep_learning_settings(raw)
        .map_err(|e| InternalErrors::InvalidArgument(e.to_string()))?;
    if let Some(epochs) = args.epochs {
        settings.training.epochs = epochs;
    }
    if let Some(device) = args.device {
        settings.device = match device {
            TrainDeviceArg::Gpu => DeepLearningDevice::Gpu,
            TrainDeviceArg::Cpu => DeepLearningDevice::Cpu,
        };
    }
    if let Some(start) = &args.start_from {
        settings.start_from = Some(start.clone());
    }
    Ok(settings)
}

/// Whether the network ran without a check because what it held back has
/// no annotated object - a result to warn about.
fn unchecked(stats: &TrainingStats) -> bool {
    matches!(
        stats,
        TrainingStats::Network {
            check: NetworkCheck::NoAnnotations { .. },
            ..
        }
    )
}

/// One epoch: `Epoch 12/200  train 0.0213  held back 0.0355  found 1051 of
/// 1228, 370 wrongly`.
fn epoch_line(
    epoch: usize,
    total_epochs: usize,
    train_loss: f32,
    val_loss: Option<f32>,
    held_back: Option<HeldBackCount>,
    sets: &[HeldBackCount],
) -> String {
    let mut line = format!("Epoch {}/{total_epochs}  train {train_loss:.4}", epoch + 1);
    if let Some(v) = val_loss {
        line.push_str(&format!("  held back {v:.4}"));
    }
    if let Some(h) = held_back {
        line.push_str(&format!(
            "  found {} of {}, {} wrongly",
            h.matched,
            h.annotated,
            h.found.saturating_sub(h.matched)
        ));
    }
    if sets.len() > 1 {
        let scores: Vec<String> = sets.iter().map(|s| format!("{:.2}", s.f1())).collect();
        line.push_str(&format!(
            "  F1 per set {} (mean {:.2})",
            scores.join(" "),
            HeldBackCount::mean_f1(sets)
        ));
    }
    line
}

/// `--log`: every epoch's numbers as CSV.
struct EpochLog(std::io::BufWriter<std::fs::File>);

impl EpochLog {
    fn create(path: &std::path::Path) -> Result<Self, InternalErrors> {
        let file = std::fs::File::create(path).map_err(|e| {
            InternalErrors::Io(format!("Could not create '{}': {e}", path.display()))
        })?;
        let mut log = Self(std::io::BufWriter::new(file));
        log.line("epoch,train_loss,held_back_loss,annotated,found,matched")?;
        Ok(log)
    }

    fn write(
        &mut self,
        epoch: usize,
        train_loss: f32,
        val_loss: Option<f32>,
        held_back: Option<HeldBackCount>,
    ) -> Result<(), InternalErrors> {
        let opt = |v: Option<String>| v.unwrap_or_default();
        self.line(&format!(
            "{},{train_loss},{},{},{},{}",
            epoch + 1,
            opt(val_loss.map(|v| v.to_string())),
            opt(held_back.map(|h| h.annotated.to_string())),
            opt(held_back.map(|h| h.found.to_string())),
            opt(held_back.map(|h| h.matched.to_string())),
        ))
    }

    fn line(&mut self, text: &str) -> Result<(), InternalErrors> {
        writeln!(self.0, "{text}")
            .and_then(|()| self.0.flush())
            .map_err(|e| InternalErrors::Io(format!("Could not write the epoch log: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{TrainCommonArgs, ZStackHandlingArg};
    use evanalyzer_app::backend::local::LocalBackend;
    use evanalyzer_cfg::core_types::ObjectClass;
    use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings, TrainingRole};
    use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
    use evanalyzer_cfg::settings::project_settings::ProjectSettings;
    use std::path::{Path, PathBuf};

    fn args(project: &Path, settings: &Path, log: Option<PathBuf>) -> TrainNetworkArgs {
        TrainNetworkArgs {
            common: TrainCommonArgs {
                project: project.to_path_buf(),
                image: None,
                model_name: Some("spots".into()),
                z_stack_handling: ZStackHandlingArg::SingleStack,
            },
            settings: settings.to_path_buf(),
            epochs: Some(2),
            device: Some(TrainDeviceArg::Cpu),
            start_from: None,
            log,
        }
    }

    #[test]
    fn the_command_line_overrides_the_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s.json");
        std::fs::write(
            &file,
            r#"{"classes": {"objects": {"GLOBAL": 6}}, "channels": [0, 3], "training": {"epochs": 50}}"#,
        )
        .unwrap();
        let mut a = args(Path::new("p.evaproj"), &file, None);
        a.start_from = Some(PathBuf::from("old.safetensors"));
        let s = settings(&a).unwrap();
        assert_eq!(s.training.epochs, 2);
        assert_eq!(s.device, DeepLearningDevice::Cpu);
        assert_eq!(s.start_from, Some(PathBuf::from("old.safetensors")));
        // A file of before sets: its class and channels are the one set.
        assert_eq!(s.sets.len(), 1);
        assert_eq!(s.sets[0].channels, vec![0, 3]);
        assert_eq!(s.sets[0].objects, ObjectClass::Global(6));
        // Not overridden: the file's, or the default.
        a.epochs = None;
        assert_eq!(settings(&a).unwrap().training.epochs, 50);
        assert_eq!(settings(&a).unwrap().training.patch_size, 128);
    }

    #[test]
    fn an_epoch_line_names_the_held_back_hits() {
        let held = HeldBackCount {
            annotated: 1228,
            found: 1421,
            matched: 1051,
        };
        assert_eq!(
            epoch_line(11, 200, 0.02134, Some(0.03556), Some(held), &[held]),
            "Epoch 12/200  train 0.0213  held back 0.0356  found 1051 of 1228, 370 wrongly"
        );
        assert_eq!(
            epoch_line(0, 3, 0.5, None, None, &[]),
            "Epoch 1/3  train 0.5000"
        );
        let perfect = HeldBackCount {
            annotated: 4,
            found: 4,
            matched: 4,
        };
        let none = HeldBackCount {
            annotated: 4,
            found: 0,
            matched: 0,
        };
        assert!(
            epoch_line(0, 3, 0.5, None, Some(held), &[perfect, none])
                .ends_with("  F1 per set 1.00 0.00 (mean 0.50)")
        );
    }

    #[test]
    fn an_unchecked_network_is_a_warning() {
        let stats = |check| TrainingStats::Network {
            epochs_run: 2,
            total_epochs: 2,
            final_train_loss: 0.1,
            final_val_loss: None,
            check,
        };
        assert!(unchecked(&stats(NetworkCheck::NoAnnotations { images: 1 })));
        assert!(!unchecked(&stats(NetworkCheck::Off)));
    }

    /// `project` written into `dir` as `p.evaproj`.
    fn project_file(dir: &Path, project: &ProjectSettings) -> PathBuf {
        let path = dir.join("p.evaproj");
        std::fs::write(&path, serde_json::to_string(project).unwrap()).unwrap();
        path
    }

    /// A marked 32 x 32 image (a real TIFF in `dir`) with two spots of
    /// class 6.
    fn project(dir: &Path) -> ProjectSettings {
        let image = dir.join("img.tif");
        let pixels: Vec<u16> = (0..32 * 32)
            .map(|i| {
                if i == 8 * 32 + 8 || i == 20 * 32 + 22 {
                    4000
                } else {
                    100
                }
            })
            .collect();
        image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_raw(32, 32, pixels)
            .unwrap()
            .save(&image)
            .unwrap();
        let spot = |x: u32, y: u32| ObjectMetricSettings {
            object_class: [ObjectClass::Global(6)].into_iter().collect(),
            bbox: [x, y, x, y],
            mask_data: [true].into_iter().collect(),
            area: 1,
            ..Default::default()
        };
        let mut project = ProjectSettings::default();
        project.images.root = Some(dir.to_path_buf());
        let mut entry = ImageEntry {
            rel_path: PathBuf::from("img.tif"),
            ..Default::default()
        };
        entry.series.insert(
            0,
            SeriesSettings {
                image_width: 32,
                image_height: 32,
                objects: vec![spot(8, 8), spot(22, 20)],
                ..Default::default()
            },
        );
        entry.review.training = Some(TrainingRole::Training);
        std::sync::Arc::make_mut(&mut project.images.list.0)
            .insert(PathBuf::from("img.tif"), std::sync::Arc::new(entry));
        project
    }

    #[test]
    fn a_network_trains_and_is_saved_with_its_epoch_log() {
        let dir = tempfile::tempdir().unwrap();
        let file = project_file(dir.path(), &project(dir.path()));
        let settings = dir.path().join("s.json");
        std::fs::write(
            &settings,
            r#"{"classes": {"objects": {"GLOBAL": 6}}, "channels": [0],
                "training": {"patchesPerEpoch": 1, "batchSize": 1, "patchSize": 16,
                             "validation": "OFF", "patience": null}}"#,
        )
        .unwrap();
        let log = dir.path().join("epochs.csv");
        run(
            args(&file, &settings, Some(log.clone())),
            &LocalBackend::default(),
        )
        .unwrap();
        let model = dir.path().join("models/spots.safetensors");
        assert!(model.is_file(), "{model:?}");
        let csv = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "epoch,train_loss,held_back_loss,annotated,found,matched"
        );
        assert_eq!(lines.len(), 3, "{csv}");
        assert!(lines[1].starts_with("1,"), "{csv}");
    }

    #[test]
    fn nothing_marked_trains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = project(dir.path());
        for entry in std::sync::Arc::make_mut(&mut project.images.list.0).values_mut() {
            std::sync::Arc::make_mut(entry).review.training = None;
        }
        let file = project_file(dir.path(), &project);
        let settings = dir.path().join("s.json");
        std::fs::write(&settings, r#"{"classes": {"objects": {"GLOBAL": 6}}}"#).unwrap();
        assert!(run(args(&file, &settings, None), &LocalBackend::default()).is_err());
    }
}
