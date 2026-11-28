//! # deep_learning
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The training panel's Deep-Learning tab (mode 2): what the project's
//! annotations give for the chosen classes (counts, readiness), the model
//! file to fine-tune, and the training itself - a network trained by the
//! backend and saved into the project's models folder as `.evanet`.

use super::AiLearningController;
use crate::{AiLearningState, DeepLearningSlint, DlImageRowSlint, MarkerData, ViewportObjectState};
use evanalyzer_app::project::ImageEntryExt;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::training::{
    ModelDestination, NetworkPreview, NetworkTrainingRequest, TrainedArtifact,
};
use evanalyzer_cfg::core_types::{
    InternalErrors, ObjectClass, TrainingProgressEvent, TrainingStats,
};
use evanalyzer_cfg::settings::deep_learning_settings::{
    AugmentationSettings, CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION, DeepLearningClassSettings,
    DeepLearningDevice, DeepLearningModelKind, DeepLearningSettings, NetworkTrainingSettings,
    ValidationSettings,
};
use evanalyzer_cfg::settings::meta_data::MetaData;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use log::{info, warn};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Below this many spots a network learns little (the panel warns).
const FEW_SPOTS: usize = 20;

/// A network trained and saved: its file, what it finds, what it reads -
/// for "Add to pipeline".
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TrainedSpotNet {
    pub(super) model: PathBuf,
    pub(super) spot_class: ObjectClass,
    pub(super) spot_channel: i32,
    pub(super) reference_channel: Option<i32>,
}

/// One epoch's losses for the curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct EpochPoint {
    pub(super) train: f32,
    pub(super) held_back: Option<f32>,
}

/// The curve of `values` (one per epoch) as path commands in a 100 x 100
/// view: epoch 0 at the left, `total` epochs across, 0 at the bottom and
/// `max` at the top. Empty for no values.
pub(super) fn curve(values: impl Iterator<Item = f32>, total: usize, max: f32) -> String {
    let across = total.saturating_sub(1).max(1) as f32;
    let top = if max > 0.0 { max } else { 1.0 };
    values
        .enumerate()
        .map(|(i, v)| {
            let (x, y) = (
                i as f32 / across * 100.0,
                100.0 - (v / top).clamp(0.0, 1.0) * 100.0,
            );
            format!("{} {x:.2} {y:.2}", if i == 0 { "M" } else { "L" })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the project's annotations give for the tab's classes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct DlCounts {
    /// Annotations of the class to learn: its spots.
    pub(super) spots: usize,
    /// Those of them drawn as a shape (not with the Spot tool): a spot at
    /// their centre.
    pub(super) shapes: usize,
    /// Images with at least one of them.
    pub(super) spot_images: usize,
    /// Training areas, and the images with one.
    pub(super) areas: usize,
    pub(super) area_images: usize,
    /// Spots on an image with training areas but in none of them.
    pub(super) spots_outside: usize,
    pub(super) validation_areas: usize,
    /// Images with annotations of the classes, unticked in the list.
    pub(super) left_out: usize,
}

/// Whether `spot`'s centre lies in the annotation `area` (its mask).
fn inside(spot: &ObjectMetricSettings, area: &ObjectMetricSettings) -> bool {
    let [x, y] = spot.centre().map(|c| c as u32);
    let [x0, y0, x1, y1] = area.bbox;
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let index = ((y - y0) * (x1 - x0 + 1) + (x - x0)) as usize;
    area.mask_data.get(index).is_some_and(|bit| *bit)
}

/// One image of the tab's list: one with annotations of the classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DlImage {
    /// As the project's image list has it.
    pub(super) path: PathBuf,
    /// Trained on (not unticked).
    pub(super) included: bool,
    pub(super) spots: usize,
    pub(super) areas: usize,
    pub(super) validation_areas: usize,
}

/// The counts the tab shows for `objects` / `area` / `validation` - over the
/// images not `excluded`, each in the series it is trained in (annotations
/// excluded from training left out) - and its list of images.
pub(super) fn count(
    project: &ProjectSettings,
    objects: Option<ObjectClass>,
    area: Option<ObjectClass>,
    validation: Option<ObjectClass>,
    excluded: &BTreeSet<PathBuf>,
) -> (DlCounts, Vec<DlImage>) {
    let mut counts = DlCounts::default();
    let mut images = Vec::new();
    for (path, entry) in project.images.list.iter() {
        let Some(series) = entry
            .series
            .get(&entry.active_series(&project.images.settings))
        else {
            continue;
        };
        let used: Vec<&ObjectMetricSettings> = series
            .objects
            .iter()
            .filter(|o| !o.exclude_from_training)
            .collect();
        let of = |class: Option<ObjectClass>| {
            used.iter()
                .copied()
                .filter(move |o| class.is_some_and(|c| o.object_class.contains(&c)))
        };
        let spots: Vec<&ObjectMetricSettings> = of(objects).collect();
        let areas: Vec<&ObjectMetricSettings> = of(area).collect();
        let validation_areas = of(validation).count();
        if spots.is_empty() && areas.is_empty() && validation_areas == 0 {
            continue;
        }
        let included = !excluded.contains(path);
        images.push(DlImage {
            path: path.clone(),
            included,
            spots: spots.len(),
            areas: areas.len(),
            validation_areas,
        });
        if !included {
            counts.left_out += 1;
            continue;
        }
        counts.spots += spots.len();
        counts.shapes += spots.iter().filter(|s| !s.is_point()).count();
        counts.areas += areas.len();
        counts.validation_areas += validation_areas;
        if !areas.is_empty() {
            counts.spots_outside += spots
                .iter()
                .filter(|s| {
                    !areas
                        .iter()
                        .any(|a| a.z_stack == s.z_stack && a.t_stack == s.t_stack && inside(s, a))
                })
                .count();
        }
        counts.spot_images += usize::from(!spots.is_empty());
        counts.area_images += usize::from(!areas.is_empty());
    }
    (counts, images)
}

/// The list's rows; `area_chosen`: an image without an area is marked as
/// fully marked.
fn image_rows(images: &[DlImage], area_chosen: bool) -> Vec<DlImageRowSlint> {
    images
        .iter()
        .map(|image| DlImageRowSlint {
            name: image
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
                .into(),
            path: image.path.to_string_lossy().into_owned().into(),
            included: image.included,
            spots: image.spots as i32,
            areas: image.areas as i32,
            validation_areas: image.validation_areas as i32,
            fully_marked: area_chosen && image.areas == 0 && image.spots > 0,
        })
        .collect()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The tab's texts: under the spot class, under the area class, under the
/// validation choice.
pub(super) fn texts(counts: &DlCounts, dl: &DeepLearningSlint) -> (String, String, String) {
    let objects = if dl.objects_class < 0 {
        "Choose the class whose spots it learns.".to_string()
    } else if counts.spots == 0 {
        "No spots of this class yet – mark them with the Spot tool (X).".to_string()
    } else {
        let shapes = match counts.shapes {
            0 => String::new(),
            n => format!(
                " ({} as a spot at {} centre)",
                plural(n, "drawn shape", "drawn shapes"),
                if n == 1 { "its" } else { "their" }
            ),
        };
        format!(
            "{} on {}{shapes} – mark more with the Spot tool (X).",
            plural(counts.spots, "spot", "spots"),
            plural(counts.spot_images, "image", "images")
        )
    };
    let area = if dl.area_class < 0 {
        "No area class – every image counts as fully marked.".to_string()
    } else if counts.areas == 0 {
        "No areas of this class yet – every image counts as fully marked.".to_string()
    } else {
        let mut text = format!(
            "{} on {}.",
            plural(counts.areas, "area", "areas"),
            plural(counts.area_images, "image", "images")
        );
        if counts.spots_outside > 0 {
            text.push_str(&format!(
                " {} outside an area and left out.",
                plural(counts.spots_outside, "spot lies", "spots lie")
            ));
        }
        text
    };
    let images = counts.spot_images.max(counts.area_images);
    let validation = match dl.validation {
        1 if dl.validation_class < 0 => "Choose the class of the validation areas.".to_string(),
        1 if counts.validation_areas == 0 => "No validation areas of this class yet.".to_string(),
        _ if dl.validation_class >= 0 && counts.validation_areas > 0 => format!(
            "Checked on {} – never trained on.",
            plural(
                counts.validation_areas,
                "validation area",
                "validation areas"
            )
        ),
        0 if images < 5 => format!(
            "{} – too few to hold one back: draw validation areas to check the training.",
            plural(images, "image", "images")
        ),
        0 => format!(
            "No validation areas drawn – {} % of the {images} images held back.",
            dl.held_back_percent
        ),
        _ => String::new(),
    };
    (objects, area, validation)
}

/// The footer's hint: the text and 0 can't train, 1 trains but weak, 2
/// ready.
pub(super) fn readiness(counts: &DlCounts, dl: &DeepLearningSlint) -> (String, i32) {
    if dl.objects_class < 0 {
        return ("Choose the spot class to learn.".into(), 0);
    }
    if counts.spots == 0 && counts.left_out > 0 {
        return ("Every image with spots is left out.".into(), 0);
    }
    if counts.spots == 0 {
        return ("No spots to learn from yet.".into(), 0);
    }
    if dl.start == 1 && dl.start_file.is_empty() {
        return ("Choose the model file to fine-tune.".into(), 0);
    }
    if dl.reference_channel >= 0 && dl.reference_channel == dl.spot_channel {
        return ("The reference channel must be another channel.".into(), 0);
    }
    if dl.validation == 1 && counts.validation_areas == 0 {
        return ("No validation areas to check on.".into(), 0);
    }
    let classes = [dl.objects_class, dl.area_class, dl.validation_class];
    let set: Vec<i32> = classes.into_iter().filter(|&c| c >= 0).collect();
    let mut distinct = set.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() != set.len() {
        return (
            "Spots, training areas and validation areas need different classes.".into(),
            0,
        );
    }
    let used = counts.spots - counts.spots_outside;
    if used < FEW_SPOTS {
        return (
            format!("Few spots ({used}) – the network may learn little; 100 or more are better."),
            1,
        );
    }
    let where_ = if dl.area_class >= 0 && counts.areas > 0 {
        format!("in {}", plural(counts.areas, "area", "areas"))
    } else {
        format!("on {}", plural(counts.spot_images, "image", "images"))
    };
    (format!("Ready – {used} spots {where_}."), 2)
}

/// The tab's choices as the training's settings; `classes`: the project's
/// classes (indexes of `dl`'s choices), `excluded`: the unticked images.
pub(super) fn settings_of(
    dl: &DeepLearningSlint,
    model_name: &str,
    classes: &[ObjectClass],
    excluded: &BTreeSet<PathBuf>,
) -> DeepLearningSettings {
    let class = |index: i32| {
        usize::try_from(index)
            .ok()
            .and_then(|i| classes.get(i))
            .copied()
    };
    let mut channels = vec![dl.spot_channel.max(0)];
    if dl.reference_channel >= 0 {
        channels.push(dl.reference_channel);
    }
    DeepLearningSettings {
        schema_version: CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION,
        meta: MetaData {
            name: model_name.to_string(),
            ..Default::default()
        },
        model: DeepLearningModelKind::SpotNet,
        start_from: (dl.start == 1 && !dl.start_file.is_empty())
            .then(|| PathBuf::from(dl.start_file.as_str())),
        classes: DeepLearningClassSettings {
            objects: class(dl.objects_class).unwrap_or(ObjectClass::Unset),
            area: class(dl.area_class),
            validation: if dl.validation == 2 {
                None
            } else {
                class(dl.validation_class)
            },
        },
        excluded_images: excluded.iter().cloned().collect(),
        channels,
        training: NetworkTrainingSettings {
            epochs: dl.epochs.max(1) as usize,
            patch_size: dl.patch_size.max(32) as usize,
            augmentation: if dl.augment {
                AugmentationSettings {
                    max_channel_shift: dl.max_shift.max(0) as usize,
                    ..AugmentationSettings::default()
                }
            } else {
                AugmentationSettings {
                    rotate: false,
                    flip: false,
                    brightness_low: 1.0,
                    brightness_high: 1.0,
                    max_channel_shift: dl.max_shift.max(0) as usize,
                }
            },
            validation: match dl.validation {
                1 => ValidationSettings::Areas,
                2 => ValidationSettings::Off,
                _ => ValidationSettings::Auto {
                    fraction: dl.held_back_percent.clamp(1, 99) as f32 / 100.0,
                },
            },
            patience: (dl.patience > 0 && dl.validation != 2).then_some(dl.patience as usize),
            ..NetworkTrainingSettings::default()
        },
        seed: dl.seed.max(0) as u64,
        device: if dl.gpu {
            DeepLearningDevice::Gpu
        } else {
            DeepLearningDevice::Cpu
        },
    }
}

/// The result line of a network's training.
pub(super) fn result_line(stats: Option<&TrainingStats>) -> String {
    stats.map(super::format_training_stats).unwrap_or_default()
}

impl AiLearningController {
    /// Adds a pipeline running the network last trained (see
    /// `pipeline_for_network`) - one undo step; the pipelines panel shows
    /// and selects it.
    pub(super) fn add_network_to_pipeline(self: &Arc<Self>) {
        let Some(trained) = self.last_network.lock().unwrap().clone() else {
            return;
        };
        self.app_state.begin_undo_step();
        let (id, name) = {
            let mut project = self.app_state.get_project_write();
            let id = project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
            let pipeline = evanalyzer_app::ai::learning::pipeline_for_network(
                &trained.model,
                trained.spot_class,
                trained.spot_channel,
                trained.reference_channel,
                evanalyzer_cfg::core_types::PipelineId(id),
            );
            let name = pipeline.name.clone();
            project.add_pipeline(pipeline);
            (id, name)
        };
        self.app_state.mark_dirty();
        self.app_state.pipeline_added(id);
        self.set_can_add_to_pipeline(false);
        self.set_training_status(
            &format!(
                "Added the pipeline '{name}' - the preview shows its spots with auto preview on."
            ),
            false,
        );
    }

    /// Board B emptied for a new training; `can_stop`: "Stop and keep best"
    /// offered.
    fn reset_progress(self: &Arc<Self>, can_stop: bool) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_dl_epoch(0);
                state.set_dl_total_epochs(0);
                state.set_dl_train_curve("".into());
                state.set_dl_held_curve("".into());
                state.set_dl_found("".into());
                state.set_dl_wrong("".into());
                state.set_dl_can_stop(can_stop);
                state.set_dl_stopping(false);
                ui.global::<ViewportObjectState>()
                    .set_training_spots(ModelRc::new(VecModel::default()));
            }
        }) {
            warn!("Failed to reset the training progress: {e}");
        }
    }

    /// Board B after an epoch: its number, the curves, the held-back check.
    fn push_progress(
        self: &Arc<Self>,
        epoch: usize,
        total: usize,
        points: &[EpochPoint],
        held_back: Option<evanalyzer_cfg::core_types::HeldBackCount>,
    ) {
        let max = points
            .iter()
            .flat_map(|p| [Some(p.train), p.held_back])
            .flatten()
            .fold(0.0f32, f32::max)
            * 1.05;
        let train = curve(points.iter().map(|p| p.train), total, max);
        let held = curve(points.iter().filter_map(|p| p.held_back), total, max);
        let (found, wrong) = match held_back {
            Some(h) => (
                format!("{} of {}", h.matched, h.annotated),
                (h.found - h.matched).to_string(),
            ),
            None => (String::new(), String::new()),
        };
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_dl_epoch(epoch as i32 + 1);
                state.set_dl_total_epochs(total as i32);
                state.set_dl_train_curve(train.into());
                state.set_dl_held_curve(held.into());
                state.set_dl_found(found.into());
                state.set_dl_wrong(wrong.into());
            }
        }) {
            warn!("Failed to show the training progress: {e}");
        }
    }

    /// The best model's spots on the image - if it is still the one shown.
    fn show_spots(self: &Arc<Self>, image: Option<PathBuf>, spots: &[[u32; 2]]) {
        let still_shown = image.is_some()
            && self
                .app_state
                .get_project()
                .get_current_rel_image_path_cloned()
                == image;
        if !still_shown {
            return;
        }
        let markers: Vec<MarkerData> = spots
            .iter()
            .map(|&[x, y]| MarkerData {
                image_x: x as f32,
                image_y: y as f32,
                label: "".into(),
            })
            .collect();
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<ViewportObjectState>()
                    .set_training_spots(ModelRc::new(VecModel::from(markers)));
            }
        }) {
            warn!("Failed to show the training's spots: {e}");
        }
    }

    /// "Stop and keep best": the training ends after this epoch.
    fn stop_training(self: &Arc<Self>) {
        if let Some(stop) = self.training_stop.lock().unwrap().as_ref() {
            stop.cancel();
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<AiLearningState>().set_dl_stopping(true);
        }
    }

    /// The Deep-Learning callbacks.
    pub(super) fn attach_deep_learning_callbacks(self: &Arc<Self>, ui: &crate::AppWindow) {
        let manager = self.clone();
        ui.global::<AiLearningState>().on_dl_changed(move || {
            manager.sync_deep_learning_to_slint();
        });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_browse_start_clicked(move || manager.browse_start_model());
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_stop_clicked(move || manager.stop_training());
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_image_toggled(move |index| {
                manager.toggle_image(index);
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_all_images_toggled(move |tick| manager.tick_all_images(tick));
    }

    /// The list's image `index` ticked or unticked.
    fn toggle_image(self: &Arc<Self>, index: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let rows = ui.global::<AiLearningState>().get_dl_images();
        let Some(row) = usize::try_from(index).ok().and_then(|i| rows.row_data(i)) else {
            return;
        };
        let path = PathBuf::from(row.path.as_str());
        {
            let mut excluded = self.dl_excluded.lock().unwrap();
            if !excluded.remove(&path) {
                excluded.insert(path);
            }
        }
        self.sync_deep_learning_to_slint();
    }

    /// Every image of the list ticked (`tick`) or unticked.
    fn tick_all_images(self: &Arc<Self>, tick: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let rows = ui.global::<AiLearningState>().get_dl_images();
        {
            let mut excluded = self.dl_excluded.lock().unwrap();
            if tick {
                excluded.clear();
            } else {
                excluded.extend(rows.iter().map(|r| PathBuf::from(r.path.as_str())));
            }
        }
        self.sync_deep_learning_to_slint();
    }

    /// The backend's GPU for the DEVICE row - asked once, when the tab is
    /// first shown (looking opens the GPU driver: not at start-up).
    fn look_for_gpu(self: &Arc<Self>) {
        if self
            .gpu_looked_up
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let backend = self.app_state.backend();
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::spawn(move || {
            let name = backend
                .system_info()
                .ok()
                .and_then(|info| info.gpus.into_iter().find(|g| g.used))
                .map(|g| g.name)
                .unwrap_or_default();
            let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<AiLearningState>().set_dl_gpu_name(name.into());
                }
            });
        });
    }

    /// The model file a fine-tuning starts from.
    fn browse_start_model(self: &Arc<Self>) {
        let request = crate::FileRequest::open_file("Fine-tune a model file")
            .filter("EVAnalyzer network", &["evanet"]);
        let this = Arc::clone(self);
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            let Some(ui) = this.ui.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let mut dl = state.get_dl();
            dl.start_file = path.display().to_string().into();
            state.set_dl(dl);
            this.sync_deep_learning_to_slint();
        });
    }

    /// The tab's choice lists, counts, texts and the footer's readiness -
    /// only while the tab is shown (the classifiers' readiness otherwise).
    pub(super) fn sync_deep_learning_to_slint(self: &Arc<Self>) {
        let manager = self.clone();
        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let none = std::iter::once(slint::SharedString::from("None"));
            let classes: Vec<_> = none.clone().chain(state.get_class_names().iter()).collect();
            let channels: Vec<_> = none.chain(state.get_channel_names().iter()).collect();
            state.set_dl_class_choices(ModelRc::new(VecModel::from(classes)));
            state.set_dl_reference_choices(ModelRc::new(VecModel::from(channels)));
            if state.get_settings().mode != 2 {
                return;
            }
            manager.look_for_gpu();
            let dl = state.get_dl();
            let project = app_state.get_project();
            let project_classes: Vec<ObjectClass> = project
                .classification
                .classes()
                .iter()
                .map(|c| c.global())
                .collect();
            let class = |index: i32| {
                usize::try_from(index)
                    .ok()
                    .and_then(|i| project_classes.get(i))
                    .copied()
            };
            let excluded = manager.dl_excluded.lock().unwrap().clone();
            let (counts, images) = count(
                &project.settings,
                class(dl.objects_class),
                class(dl.area_class),
                class(dl.validation_class),
                &excluded,
            );
            drop(project);
            let rows = image_rows(&images, dl.area_class >= 0);
            state.set_dl_images_summary(
                if counts.left_out == 0 {
                    plural(rows.len(), "image", "images")
                } else {
                    format!("{} of {}", rows.len() - counts.left_out, rows.len())
                }
                .into(),
            );
            state.set_dl_images_ticked((rows.len() - counts.left_out) as i32);
            state.set_dl_images(ModelRc::new(VecModel::from(rows)));
            let (objects, area, validation) = texts(&counts, &dl);
            let (ready, tone) = readiness(&counts, &dl);
            state.set_dl_objects_text(objects.into());
            state.set_dl_area_text(area.into());
            state.set_dl_validation_text(validation.into());
            state.set_readiness_text(ready.into());
            state.set_readiness_tone(tone);
        }) {
            warn!("Failed to sync the Deep-Learning tab: {e}");
        }
    }

    /// Trains the tab's network on the project's annotations (on the
    /// backend) and saves it as `<project>/models/<model_name>.evanet`.
    pub(super) fn train_network(self: &Arc<Self>, model_name: String) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let dl = ui.global::<AiLearningState>().get_dl();
        if model_name.is_empty() {
            self.set_training_status("Enter a model name before training.", true);
            return;
        }
        let project = self.app_state.get_project();
        let Some(project_path) = project.tmp_settings.current_project.clone() else {
            drop(project);
            self.set_training_status("Save the project before training a network.", true);
            return;
        };
        let project_dir = project_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let classes: Vec<ObjectClass> = project
            .classification
            .classes()
            .iter()
            .map(|c| c.global())
            .collect();
        let project_settings = project.settings.clone();
        drop(project);
        let z_stack_handling = project_settings
            .images
            .settings
            .z_stack
            .as_ref()
            .map(|z| z.z_projection.clone())
            .unwrap_or_default();
        // The image the user looks at: the best spots so far are shown on it.
        let preview = {
            let project = self.app_state.get_project();
            project
                .get_current_rel_image_path_cloned()
                .and_then(|image| {
                    let entry = project.images.list.get(&image)?;
                    let series = entry.active_series(&project.images.settings);
                    let shown = project.get_shown_plane();
                    Some(NetworkPreview {
                        image,
                        series,
                        z: shown.z,
                        t: shown.t,
                    })
                })
        };
        let shown_image = preview.as_ref().map(|p| p.image.clone());
        let request = NetworkTrainingRequest {
            project: project_settings,
            preview,
            settings: settings_of(
                &dl,
                &model_name,
                &classes,
                &self.dl_excluded.lock().unwrap(),
            ),
            z_stack_handling,
            save_to: Some(ModelDestination {
                project_dir: project_dir.clone(),
                model_name: model_name.clone(),
            }),
        };
        let training = match self.app_state.backend().start_network_training(request) {
            Ok(training) => training,
            Err(e) => {
                self.set_training_status(&e.to_string(), true);
                return;
            }
        };
        info!("Starting network training ('{model_name}')");
        self.set_can_add_to_pipeline(false);
        self.set_training_status("Training started...", false);
        self.set_training_in_progress(true);
        *self.training_cancel_flag.lock().unwrap() = Some(training.cancel_handle());
        *self.training_stop.lock().unwrap() = training.stop_handle();
        *self.last_network.lock().unwrap() = None;
        self.reset_progress(training.stop_handle().is_some());
        let trained = TrainedSpotNet {
            model: PathBuf::new(),
            spot_class: classes
                .get(dl.objects_class.max(0) as usize)
                .copied()
                .unwrap_or(ObjectClass::Unset),
            spot_channel: dl.spot_channel.max(0),
            reference_channel: (dl.reference_channel >= 0).then_some(dl.reference_channel),
        };
        let manager = self.clone();
        crate::helper::ui_thread::spawn(move || {
            let mut stats = None;
            let mut points: Vec<EpochPoint> = Vec::new();
            for event in training.events() {
                if let TrainingProgressEvent::Finished { stats: s } = event {
                    stats = Some(s);
                    continue;
                }
                if let TrainingProgressEvent::BestSpots { spots } = &event {
                    manager.show_spots(shown_image.clone(), spots);
                    continue;
                }
                if let TrainingProgressEvent::Epoch {
                    epoch,
                    total_epochs,
                    train_loss,
                    val_loss,
                    held_back,
                } = &event
                {
                    points.push(EpochPoint {
                        train: *train_loss,
                        held_back: *val_loss,
                    });
                    manager.push_progress(*epoch, *total_epochs, &points, *held_back);
                }
                if let Some(line) = super::describe_training_progress(&event) {
                    manager.set_training_status(&line, false);
                }
            }
            *manager.training_stop.lock().unwrap() = None;
            let (message, is_error) = match training.wait() {
                Ok(network) => {
                    let line = result_line(stats.as_ref());
                    match network.save(
                        manager.app_state.backend().files(),
                        &project_dir,
                        &model_name,
                    ) {
                        Ok(path) => {
                            info!("Network training completed: {}", path.display());
                            manager.app_state.model_saved();
                            let used = evanalyzer_app::ai::learning::model_is_used(
                                &manager.app_state.get_project().settings,
                                &path,
                            );
                            *manager.last_network.lock().unwrap() = Some(TrainedSpotNet {
                                model: path.clone(),
                                ..trained
                            });
                            manager.set_can_add_to_pipeline(!used);
                            (
                                format!(
                                    "Training complete. {line} Model saved to {}.{}",
                                    path.display(),
                                    if used {
                                        " The preview shows it with auto preview on."
                                    } else {
                                        " No pipeline uses it yet - \"Add to pipeline\" adds one \
                                         with the step \"AI SpotNet Spot Detection\"."
                                    }
                                ),
                                false,
                            )
                        }
                        Err(e) => {
                            warn!("Failed to save the trained network: {e}");
                            (
                                format!("Training completed ({line}), but saving failed: {e}"),
                                true,
                            )
                        }
                    }
                }
                Err(InternalErrors::Cancelled) => ("Training cancelled.".to_string(), false),
                Err(e) => {
                    warn!("Network training failed: {e}");
                    (format!("Training failed: {e}"), true)
                }
            };
            manager.set_training_status(&message, is_error);
            manager.set_training_in_progress(false);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitvec::prelude::*;
    use evanalyzer_app::project::ImageListExt;
    use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings};

    const SPOT: ObjectClass = ObjectClass::Global(1);
    const AREA: ObjectClass = ObjectClass::Global(2);
    const VALIDATION: ObjectClass = ObjectClass::Global(3);
    const OTHER: ObjectClass = ObjectClass::Global(4);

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

    fn project(images: Vec<Vec<ObjectMetricSettings>>) -> ProjectSettings {
        let mut project = ProjectSettings::default();
        for (i, objects) in images.into_iter().enumerate() {
            let mut entry = ImageEntry::default();
            entry.series.insert(
                0,
                SeriesSettings {
                    objects,
                    ..Default::default()
                },
            );
            project
                .images
                .list
                .insert(PathBuf::from(format!("{i}.tif")), entry);
        }
        project
    }

    fn dl() -> DeepLearningSlint {
        DeepLearningSlint {
            model: 0,
            start: 0,
            start_file: "".into(),
            spot_channel: 0,
            reference_channel: -1,
            objects_class: 0,
            area_class: 1,
            validation_class: -1,
            epochs: 200,
            patch_size: 128,
            validation: 0,
            held_back_percent: 20,
            patience: 20,
            seed: 1,
            augment: true,
            max_shift: 3,
            gpu: true,
        }
    }

    #[test]
    fn spots_areas_and_spots_outside_are_counted() {
        let project = project(vec![
            vec![
                annotation(AREA, [0, 0, 9, 9]),
                spot(2, 2),
                spot(20, 20),                   // outside the area
                annotation(SPOT, [4, 4, 5, 5]), // a drawn shape: a spot too
            ],
            vec![spot(1, 1)], // no area: fully marked, not "outside"
            vec![annotation(VALIDATION, [0, 0, 3, 3])],
        ]);
        let (counts, _) = count(
            &project,
            Some(SPOT),
            Some(AREA),
            Some(VALIDATION),
            &BTreeSet::new(),
        );
        assert_eq!(
            counts,
            DlCounts {
                spots: 4,
                shapes: 1,
                spot_images: 2,
                areas: 1,
                area_images: 1,
                spots_outside: 1,
                validation_areas: 1,
                left_out: 0,
            }
        );
    }

    #[test]
    fn a_spot_in_an_area_s_bounding_box_but_not_its_mask_is_outside() {
        let mut ring = annotation(AREA, [0, 0, 2, 2]);
        ring.mask_data.set(4, false); // the middle pixel (1, 1)
        let project = project(vec![vec![ring, spot(1, 1)]]);
        assert_eq!(
            count(&project, Some(SPOT), Some(AREA), None, &BTreeSet::new())
                .0
                .spots_outside,
            1
        );
    }

    #[test]
    fn an_unticked_image_is_listed_but_not_counted() {
        let project = project(vec![
            vec![annotation(AREA, [0, 0, 9, 9]), spot(2, 2)],
            vec![spot(1, 1), spot(3, 3)],
            vec![annotation(OTHER, [0, 0, 3, 3])], // nothing of the classes
        ]);
        let excluded: BTreeSet<PathBuf> = [PathBuf::from("1.tif")].into();
        let (counts, images) = count(&project, Some(SPOT), Some(AREA), None, &excluded);
        assert_eq!(
            (counts.spots, counts.spot_images, counts.left_out),
            (1, 1, 1)
        );
        assert_eq!(
            images
                .iter()
                .map(|i| (i.path.to_string_lossy().into_owned(), i.included, i.spots))
                .collect::<Vec<_>>(),
            vec![("0.tif".into(), true, 1), ("1.tif".into(), false, 2)]
        );
        let rows = image_rows(&images, true);
        assert!(!rows[0].fully_marked, "it has an area");
        assert!(rows[1].fully_marked, "spots but no area");
        assert!(!image_rows(&images, false)[1].fully_marked, "no area class");
        assert_eq!(
            readiness(
                &count(
                    &project,
                    Some(SPOT),
                    Some(AREA),
                    None,
                    &["0.tif".into(), "1.tif".into()].into()
                )
                .0,
                &dl()
            )
            .0,
            "Every image with spots is left out."
        );
    }

    #[test]
    fn the_unticked_images_go_into_the_settings() {
        let excluded: BTreeSet<PathBuf> = [PathBuf::from("b.tif")].into();
        let settings = settings_of(&dl(), "m", &[SPOT, AREA], &excluded);
        assert_eq!(settings.excluded_images, vec![PathBuf::from("b.tif")]);
    }

    #[test]
    fn the_texts_say_what_the_annotations_give() {
        let counts = DlCounts {
            spots: 184,
            shapes: 0,
            spot_images: 6,
            areas: 9,
            area_images: 6,
            spots_outside: 12,
            validation_areas: 0,
            left_out: 0,
        };
        let (objects, area, validation) = texts(&counts, &dl());
        assert_eq!(
            objects,
            "184 spots on 6 images – mark more with the Spot tool (X)."
        );
        assert_eq!(
            area,
            "9 areas on 6 images. 12 spots lie outside an area and left out."
        );
        assert!(
            validation.contains("20 % of the 6 images held back"),
            "{validation}"
        );
        let drawn = DlCounts {
            shapes: 3,
            ..counts
        };
        assert_eq!(
            texts(&drawn, &dl()).0,
            "184 spots on 6 images (3 drawn shapes as a spot at their centre) – mark more with the Spot tool (X)."
        );
        let mut none = dl();
        none.area_class = -1;
        assert!(
            texts(&counts, &none)
                .1
                .contains("every image counts as fully marked")
        );
    }

    #[test]
    fn the_footer_says_when_it_can_train() {
        let ready = DlCounts {
            spots: 150,
            spot_images: 3,
            areas: 4,
            area_images: 3,
            ..Default::default()
        };
        assert_eq!(
            readiness(&ready, &dl()),
            ("Ready – 150 spots in 4 areas.".into(), 2)
        );
        let few = DlCounts { spots: 8, ..ready };
        assert_eq!(readiness(&few, &dl()).1, 1);
        let mut unset = dl();
        unset.objects_class = -1;
        assert_eq!(readiness(&ready, &unset).1, 0);
        let mut fine_tune = dl();
        fine_tune.start = 1;
        assert_eq!(readiness(&ready, &fine_tune).1, 0, "no file chosen");
        let mut same = dl();
        same.area_class = 0;
        assert_eq!(
            readiness(&ready, &same).1,
            0,
            "the spot class as area class"
        );
        let mut reference = dl();
        reference.reference_channel = 0;
        assert_eq!(
            readiness(&ready, &reference).1,
            0,
            "the spot channel as reference"
        );
        assert_eq!(readiness(&DlCounts::default(), &dl()).1, 0, "no spots");
    }

    #[test]
    fn a_curve_runs_across_the_epochs_from_the_bottom() {
        assert_eq!(
            curve([1.0, 0.5, 0.0].into_iter(), 3, 1.0),
            "M 0.00 0.00 L 50.00 50.00 L 100.00 100.00"
        );
        assert_eq!(curve(std::iter::empty(), 10, 1.0), "");
        // 2 of 5 epochs so far: they fill a quarter of the width.
        assert!(curve([0.2, 0.2].into_iter(), 5, 0.4).ends_with("L 25.00 50.00"));
    }

    #[test]
    fn the_choices_become_the_trainings_settings() {
        let classes = [SPOT, AREA, VALIDATION];
        let mut choice = dl();
        choice.reference_channel = 2;
        choice.validation_class = 2;
        choice.held_back_percent = 30;
        let settings = settings_of(&choice, "spots", &classes, &BTreeSet::new());
        assert_eq!(settings.meta.name, "spots");
        assert_eq!(settings.channels, vec![0, 2]);
        assert_eq!(settings.classes.objects, SPOT);
        assert_eq!(settings.classes.area, Some(AREA));
        assert_eq!(settings.classes.validation, Some(VALIDATION));
        assert_eq!(
            settings.training.validation,
            ValidationSettings::Auto { fraction: 0.3 }
        );
        assert_eq!(settings.training.patience, Some(20));
        assert!(settings.training.augmentation.rotate);

        let mut plain = dl();
        plain.augment = false;
        plain.validation = 2;
        plain.area_class = -1;
        let settings = settings_of(&plain, "plain", &classes, &BTreeSet::new());
        assert_eq!(settings.classes.area, None);
        assert_eq!(settings.training.validation, ValidationSettings::Off);
        assert_eq!(settings.training.patience, None, "nothing to stop on");
        assert!(!settings.training.augmentation.rotate);
    }
}
