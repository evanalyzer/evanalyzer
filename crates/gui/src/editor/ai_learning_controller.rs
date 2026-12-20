//! # ai_learning_controller
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-07-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::UiState;
use crate::editor::ai_learning_features::{
    BRIGHTNESS_STATS, ObjectFeatureTable, PIXEL_FEATURES, PixelFeatureTable, Preset, SHAPE_METRICS,
    size_label,
};
use crate::{
    AiLearningState, AiTrainingSettingsSlint, AppWindow, BrightnessRowSlint, ChannelState,
    ClassSelectionRowSlint, DialogType, FeatureChipRowSlint, FeatureChipSlint, FeatureGridRowSlint,
    GlobalAppState, MultiSelectItem, ToggleRowSlint, TrainingObjectRowSlint,
};
use evanalyzer_app::jobs::CancelHandle;
use evanalyzer_app::project::ImageEntryExt;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::training::ClassifierCheckExt;
use evanalyzer_app::training::PixelTrainingParams;
use evanalyzer_app::training::TrainingRequest;
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_cfg::core_types::TrainingProgressEvent;
use evanalyzer_cfg::settings::ai_learning_object_settings::{
    AiLearningObjectFeatureSettings, ObjectMetric,
};
use evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings;
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningBackendSettings, AiLearningClassifierSettings, AiLearningSettings, KNNAlgorithmName,
    KNNDistanceMetric, KNNWeightFunction, KnnSettings, MlpActivation, MlpSettings,
    RandomForestSettings, SplitCriterion,
};
use evanalyzer_cfg::settings::classification_settings::Class;
use evanalyzer_cfg::settings::images_settings::TrainingRole;
use evanalyzer_cfg::settings::meta_data::MetaData;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use log::{debug, info, warn};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

/// How a colour (RGB) image's single channel is listed: an analysis reads it
/// as one image, channel 0.
const RGB_CHANNEL_NAME: &str = "Image (RGB)";
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A class with fewer examples than this gets a hint (it still trains).
mod deep_learning;
mod footer;
mod run;
mod training_images;

const FEW_EXAMPLES: i32 = 5;

/// The feature tables the panel shows, kept here (Slint gets copies).
struct Features {
    pixel: PixelFeatureTable,
    /// The preset the pixel table was started from: its changes count
    /// against it, Reset goes back to it.
    pixel_base: Preset,
    /// (channel name, read by the pixel classifier).
    channels: Vec<(String, bool)>,
    object: ObjectFeatureTable,
    /// The object preset chosen and not edited since: applied again when
    /// the channels change (its brightness columns depend on them), and
    /// what the panel shows as chosen - without channels "Recommended"
    /// and "Shape only" are the same table.
    object_preset: Option<Preset>,
    /// The preset the object table was started from: its changes count
    /// against it, Reset goes back to it.
    object_base: Preset,
}

pub struct AiLearningController {
    pub(crate) ui: slint::Weak<AppWindow>,
    pub(crate) app_state: Arc<UiState>,
    /// The in-flight training job's cancel flag, if any - set right before
    /// spawning the background thread in `train`, read by the Cancel
    /// button's handler. Mirrors `PipelinesController::pipeline_cancel_flag`.
    training_cancel_flag: std::sync::Mutex<Option<CancelHandle>>,
    features: std::sync::Mutex<Features>,
    /// The model last trained and saved, with what it learned - for "Add to
    /// pipeline".
    last_model: std::sync::Mutex<Option<(PathBuf, AiLearningClassifierSettings)>>,
    /// The network last trained and saved, with its spot class and channels
    /// - for "Add to pipeline" on the Deep-Learning tab.
    last_network: std::sync::Mutex<Option<deep_learning::TrainedSpotNet>>,
    /// The running network training's "Stop and keep best".
    training_stop: std::sync::Mutex<Option<CancelHandle>>,
    /// The backend was asked for its GPU (once, for the Deep-Learning tab).
    gpu_looked_up: std::sync::atomic::AtomicBool,
    /// "Stop and keep best" was pressed for the running network training.
    stop_requested: std::sync::atomic::AtomicBool,
    /// The newest check of the name in "Save as": an older one's answer (the
    /// file system can be a remote one, slower than typing) is dropped.
    name_check: std::sync::atomic::AtomicU64,
    /// Opens an image and points at an object ("Show" of an example); set
    /// once the images list exists (`set_images_list`).
    images_list:
        std::sync::OnceLock<Arc<crate::editor::images_list_controller::ImagesListController>>,
}

impl AiLearningController {
    pub fn new(ui: slint::Weak<AppWindow>, app_state: Arc<UiState>) -> Self {
        Self {
            ui,
            app_state,
            training_cancel_flag: std::sync::Mutex::new(None),
            last_model: std::sync::Mutex::new(None),
            last_network: std::sync::Mutex::new(None),
            training_stop: std::sync::Mutex::new(None),
            gpu_looked_up: std::sync::atomic::AtomicBool::new(false),
            stop_requested: std::sync::atomic::AtomicBool::new(false),
            name_check: std::sync::atomic::AtomicU64::new(0),
            images_list: std::sync::OnceLock::new(),
            features: std::sync::Mutex::new(Features {
                pixel: PixelFeatureTable::preset(Preset::Recommended),
                pixel_base: Preset::Recommended,
                channels: Vec::new(),
                object: ObjectFeatureTable::preset(Preset::Recommended, 0),
                object_preset: Some(Preset::Recommended),
                object_base: Preset::Recommended,
            }),
        }
    }

    pub fn attach_callbacks(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };

        // Opened from the toolbar button - refresh everything from the
        // current project before showing the dialog, so it never shows
        // stale data from a previous open.
        let manager = self.clone();
        ui.global::<AiLearningState>().on_open_requested(move || {
            manager.sync_all_to_slint(false);
            if let Some(ui) = manager.ui.upgrade() {
                let state = ui.global::<AiLearningState>();
                // Don't blank a still-live progress banner: the background
                // job keeps running even if the dialog was closed and
                // reopened mid-training (`training_in_progress` only ever
                // flips back to false in `train`'s terminal-outcome handler).
                if !state.get_training_in_progress() {
                    state.set_training_status("".into());
                    state.set_training_status_is_error(false);
                }
                ui.global::<GlobalAppState>()
                    .set_active_dialog(DialogType::AiLearning);
            }
            manager.refresh_name_warning();
        });

        // Objects, classes or channels changed while the dialog is open (an
        // object drawn, a class assigned, the image's channels loaded): its
        // lists follow, the user's ticks stay.
        let manager = self.clone();
        ui.global::<AiLearningState>().on_project_changed(move || {
            let open = manager.ui.upgrade().is_some_and(|ui| {
                ui.global::<GlobalAppState>().get_active_dialog() == DialogType::AiLearning
            });
            if open {
                manager.sync_all_to_slint(true);
            }
        });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_pixel_channel(move |i| {
                manager.edit_features(|f| {
                    if let Some(c) = f.channels.get_mut(i as usize) {
                        c.1 = !c.1;
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_feature_cell(move |row, col| {
                manager.edit_features(|f| {
                    if let Some(r) = f.pixel.rows.get_mut(row as usize) {
                        if col < 0 {
                            r.raw = !r.raw;
                        } else if let Some(cell) = r.cells.get_mut(col as usize) {
                            *cell = !*cell;
                        }
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_set_feature_option(move |row, option| {
                manager.edit_features(|f| {
                    if let Some(r) = f.pixel.rows.get_mut(row as usize) {
                        r.option = option.max(0) as usize;
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_apply_pixel_preset(move |i| {
                if let Some(preset) = preset_of(i) {
                    manager.edit_features(|f| {
                        f.pixel = PixelFeatureTable::preset(preset);
                        f.pixel_base = preset;
                    });
                }
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_remove_feature_size(move |col| {
                manager.edit_features(|f| {
                    f.pixel.remove_size(col.max(0) as usize);
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_add_feature_size(move |text| {
                let size = text.trim().replace(',', ".").parse::<f32>();
                manager.edit_features(|f| {
                    if let Ok(size) = size {
                        f.pixel.add_size(size);
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_shape_metric(move |i| {
                manager.edit_features(|f| {
                    f.object_preset = None;
                    if let Some(on) = f.object.shape.get_mut(i as usize) {
                        *on = !*on;
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_brightness_cell(move |row, col| {
                manager.edit_features(|f| {
                    f.object_preset = None;
                    if let Some(on) = f
                        .object
                        .brightness
                        .get_mut(row as usize)
                        .and_then(|r| r.get_mut(col as usize))
                    {
                        *on = !*on;
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_brightness_row(move |row| {
                manager.edit_features(|f| {
                    f.object_preset = None;
                    if let Some(r) = f.object.brightness.get_mut(row as usize) {
                        let all = r.iter().all(|on| *on);
                        r.fill(!all);
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_brightness_column(move |col| {
                manager.edit_features(|f| {
                    f.object_preset = None;
                    let col = col as usize;
                    let all = f
                        .object
                        .brightness
                        .iter()
                        .all(|r| r.get(col) == Some(&true));
                    for r in &mut f.object.brightness {
                        if let Some(on) = r.get_mut(col) {
                            *on = !all;
                        }
                    }
                });
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_apply_object_preset(move |i| {
                if let Some(preset) = preset_of(i) {
                    manager.edit_features(|f| {
                        let channels = f.channels.len();
                        f.object = ObjectFeatureTable::preset(preset, channels);
                        f.object_preset = Some(preset);
                        f.object_base = preset;
                    });
                }
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_class_selection_changed(move || {
                manager.clear_cancel_note();
                manager.sync_readiness_to_slint();
                // Another tab: the classifiers leave validation images out.
                manager.sync_training_images_section();
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_assign_object_class(move |row_index, class_index| {
                manager.assign_object_class(row_index, class_index);
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_toggle_object_excluded(move |row_index| {
                manager.toggle_object_excluded(row_index);
            });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_show_training_object(move |row_index| {
                manager.show_training_object(row_index);
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_add_to_pipeline_clicked(move || {
                manager.add_to_pipeline();
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_browse_existing_model_clicked(move || {
                manager.browse_existing_model();
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_cancel_training_clicked(move || {
                if let Some(cancel) = manager.training_cancel_flag.lock().unwrap().as_ref() {
                    cancel.cancel();
                }
            });

        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_train_clicked(move |settings, class_selection| {
                if settings.mode == 2 {
                    manager.train_network(settings.model_name.trim().to_string());
                } else {
                    manager.train(settings, class_selection);
                }
            });
        self.attach_deep_learning_callbacks(&ui);
        self.attach_training_images_callbacks(&ui);
        self.attach_footer_callbacks(&ui);
        self.attach_run_callbacks(&ui);
    }

    // -- Features ----------------------------------------------------------

    /// Changes the feature tables and shows them again.
    fn edit_features(self: &Arc<Self>, edit: impl FnOnce(&mut Features)) {
        edit(&mut self.features.lock().expect("Poisoned"));
        self.push_features_to_slint();
    }

    /// The feature tables as Slint models, with the presets they match and
    /// the feature count.
    fn push_features_to_slint(self: &Arc<Self>) {
        // Plain copies over to the UI thread (Slint models aren't `Send`).
        let (pixel, pixel_base, channels, object, object_preset, object_base) = {
            let f = self.features.lock().expect("Poisoned");
            let object_preset = f
                .object_preset
                .or_else(|| f.object.matches(f.channels.len()));
            (
                f.pixel.clone(),
                f.pixel_base,
                f.channels.clone(),
                f.object.clone(),
                object_preset,
                f.object_base,
            )
        };
        let (shape_changed, brightness_changed, object_changes) =
            object.changes_from(&ObjectFeatureTable::preset(object_base, channels.len()));
        let channel_names: Vec<String> = channels.iter().map(|c| c.0.clone()).collect();
        let object_chips = object.chips(&channel_names);
        let (pixel_changed, pixel_changes) =
            pixel.changes_from(&PixelFeatureTable::preset(pixel_base));
        let pixel_chips = pixel.chips();
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            // The chips get the channels' colors - a colour image's one
            // channel none (it is red, green and blue).
            let rgb = ui.global::<crate::ImageMetaData>().get_is_rgb();
            let colors: Vec<slint::Color> = if rgb {
                Vec::new()
            } else {
                ui.global::<ChannelState>()
                    .get_channels()
                    .iter()
                    .map(|c| c.color)
                    .collect()
            };
            let chips: Vec<MultiSelectItem> = channels
                .iter()
                .enumerate()
                .map(|(i, (name, on))| channel_item(i, name, colors.get(i), *on))
                .collect();
            let grid: Vec<FeatureGridRowSlint> = pixel
                .rows
                .iter()
                .zip(PIXEL_FEATURES.iter())
                .zip(&pixel_changed)
                .map(
                    |((row, (label, hint, has_raw, options)), (raw_changed, changed))| {
                        FeatureGridRowSlint {
                            label: (*label).into(),
                            hint: (*hint).into(),
                            has_raw: *has_raw,
                            raw: row.raw,
                            cells: ModelRc::new(VecModel::from(row.cells.clone())),
                            options: ModelRc::new(VecModel::from(
                                options
                                    .iter()
                                    .map(|o| slint::SharedString::from(*o))
                                    .collect::<Vec<_>>(),
                            )),
                            option: row.option as i32,
                            raw_changed: *raw_changed,
                            changed: ModelRc::new(VecModel::from(changed.clone())),
                        }
                    },
                )
                .collect();
            let feature_chips = chip_row_models(&pixel_chips);
            let sizes: Vec<slint::SharedString> =
                pixel.sizes.iter().map(|s| size_label(*s).into()).collect();
            let shape: Vec<ToggleRowSlint> = SHAPE_METRICS
                .iter()
                .zip(&object.shape)
                .zip(&shape_changed)
                .map(|(((label, _), on), changed)| ToggleRowSlint {
                    label: (*label).into(),
                    selected: *on,
                    changed: *changed,
                })
                .collect();
            let brightness: Vec<BrightnessRowSlint> = BRIGHTNESS_STATS
                .iter()
                .zip(&object.brightness)
                .zip(&brightness_changed)
                .map(|(((label, hint, _), cells), changed)| BrightnessRowSlint {
                    label: (*label).into(),
                    hint: (*hint).into(),
                    cells: ModelRc::new(VecModel::from(cells.clone())),
                    changed: ModelRc::new(VecModel::from(changed.clone())),
                })
                .collect();
            // The object classifier's channels: those with a statistic.
            let object_channels: Vec<MultiSelectItem> = channels
                .iter()
                .enumerate()
                .map(|(i, (name, _))| channel_item(i, name, colors.get(i), object.channel_used(i)))
                .collect();
            let selected = channels.iter().filter(|c| c.1).count();
            let per_channel = pixel.count();
            let count = if state.get_settings().mode == 0 {
                // A colour image: each feature on red, green and blue.
                let channels = if rgb && selected == 1 { 3 } else { selected };
                format!("{} per pixel", per_channel * channels)
            } else {
                format!("{} per object", object.count())
            };
            state.set_pixel_channels_text(channels_text(&chips).into());
            state.set_pixel_channels(ModelRc::new(VecModel::from(chips)));
            state.set_feature_sizes(ModelRc::new(VecModel::from(sizes)));
            state.set_feature_grid(ModelRc::new(VecModel::from(grid)));
            state.set_pixel_preset(preset_index(pixel.matches()));
            state.set_pixel_base_preset(preset_index(Some(pixel_base)));
            state.set_pixel_changes(pixel_changes as i32);
            state.set_pixel_chips(ModelRc::new(VecModel::from(feature_chips)));
            state.set_shape_metrics(ModelRc::new(VecModel::from(shape)));
            state.set_brightness_rows(ModelRc::new(VecModel::from(brightness)));
            state.set_object_preset(preset_index(object_preset));
            state.set_object_base_preset(preset_index(Some(object_base)));
            state.set_object_changes(object_changes as i32);
            state.set_object_chips(ModelRc::new(VecModel::from(chip_row_models(&object_chips))));
            state.set_object_channels_text(channels_text(&object_channels).into());
            state.set_object_channels(ModelRc::new(VecModel::from(object_channels)));
            let (shape_on, brightness_on) = object.counts();
            state.set_shape_count(format!("{shape_on} of {}", object.shape.len()).into());
            state.set_brightness_count(
                format!(
                    "{brightness_on} value{}",
                    if brightness_on == 1 { "" } else { "s" }
                )
                .into(),
            );
            state.set_ring_in_use(object.to_metrics().iter().any(ObjectMetric::uses_ring));
            state.set_feature_count(count.into());
            let legend: Vec<String> = channels
                .iter()
                .enumerate()
                .map(|(i, (name, _))| format!("{i} {name}"))
                .collect();
            state.set_channel_legend(legend.join(" · ").into());
        }) {
            warn!("Failed to sync AI classifier features to Slint: {}", e);
        }
    }

    /// The image's channels into the feature tables (a colour image as its
    /// one channel, [`RGB_CHANNEL_NAME`]); `keep`: the channels
    /// the pixel classifier reads stay (by name), else the channel shown.
    fn sync_features_to_slint(self: &Arc<Self>, keep: bool) {
        let ui_weak = self.ui.clone();
        let manager = self.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let channel_state = ui.global::<ChannelState>();
            // A colour image is one channel (0) in an analysis, its red,
            // green and blue all used: training on "Green" found no samples.
            let names: Vec<String> = if ui.global::<crate::ImageMetaData>().get_is_rgb() {
                vec![RGB_CHANNEL_NAME.to_string()]
            } else {
                channel_state
                    .get_channels()
                    .iter()
                    .map(|c| c.name.to_string())
                    .collect()
            };
            let shown = channel_state.get_selected_channel_index().max(0) as usize;
            {
                let mut f = manager.features.lock().expect("Poisoned");
                let before = std::mem::take(&mut f.channels);
                f.channels = names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let on = if keep && !before.is_empty() {
                            before.iter().any(|(n, on)| n == name && *on)
                        } else {
                            i == shown.min(names.len().saturating_sub(1))
                        };
                        (name.clone(), on)
                    })
                    .collect();
                // None of the channels chosen before is there (another
                // image, renamed): the one shown.
                if !f.channels.iter().any(|c| c.1)
                    && let Some(c) = f.channels.get_mut(shown.min(names.len().saturating_sub(1)))
                {
                    c.1 = true;
                }
                f.object = match f.object_preset {
                    Some(preset) => ObjectFeatureTable::preset(preset, names.len()),
                    None => f.object.with_channels(names.len()),
                };
            }
            manager.push_features_to_slint();
        }) {
            warn!("Failed to sync AI classifier channels to Slint: {}", e);
        }
    }

    // -- Training data source / labeling -----------------------------------

    fn assign_object_class(self: &Arc<Self>, row_index: i32, class_index: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiLearningState>();
        let mut rows: Vec<TrainingObjectRowSlint> = state.get_training_objects().iter().collect();
        let Some(row) = rows.get_mut(row_index as usize) else {
            return;
        };

        let mut project = self.app_state.get_project_write();
        let Some(class_id) = project
            .classification
            .classes()
            .get(class_index as usize)
            .map(|c| c.global())
        else {
            return;
        };

        let image_path = PathBuf::from(row.image_path.as_str());
        let object_id = row.object_id;
        let project_series = project.images.settings.selected_series;
        if let Some(entry) = project.images.list.get_mut(&image_path) {
            let series_idx = entry.series_for(project_series);
            if let Some(series) = entry.series.get_mut(&series_idx)
                && let Some(obj) = series
                    .objects
                    .iter_mut()
                    .find(|o| o.id.0 as i32 == object_id)
            {
                // Adds to the object's class set rather than replacing it,
                // matching how the rest of the app treats `object_class`
                // (see the Object List panel's add/remove-class UI) - a
                // wrong label is removed the same way, not overwritten here.
                obj.object_class.insert(class_id);
            }
        }
        drop(project);

        row.assigned_class_index = class_index;
        state.set_training_objects(ModelRc::new(VecModel::from(rows)));
    }

    /// Flips `exclude_from_training` on one training object - the label
    /// itself (`object_class`) is left untouched, only whether it
    /// contributes a training sample the next time `train` runs.
    fn toggle_object_excluded(self: &Arc<Self>, row_index: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiLearningState>();
        let mut rows: Vec<TrainingObjectRowSlint> = state.get_training_objects().iter().collect();
        let Some(row) = rows.get_mut(row_index as usize) else {
            return;
        };

        let image_path = PathBuf::from(row.image_path.as_str());
        let object_id = row.object_id;
        let mut project = self.app_state.get_project_write();
        let mut excluded = row.excluded;
        let project_series = project.images.settings.selected_series;
        if let Some(entry) = project.images.list.get_mut(&image_path) {
            let series_idx = entry.series_for(project_series);
            if let Some(series) = entry.series.get_mut(&series_idx)
                && let Some(obj) = series
                    .objects
                    .iter_mut()
                    .find(|o| o.id.0 as i32 == object_id)
            {
                obj.exclude_from_training = !obj.exclude_from_training;
                excluded = obj.exclude_from_training;
            }
        }
        drop(project);

        row.excluded = excluded;
        state.set_training_objects(ModelRc::new(VecModel::from(rows)));
    }

    /// Loads a previously trained `.evamodel` and repopulates the dialog from
    /// it - algorithm/hyperparameters, feature selection (feature rows for a
    /// pixel classifier, metric/class checkboxes for an object classifier)
    /// and the model name - so retraining with more labeled data doesn't
    /// require re-entering the whole configuration by hand.
    fn browse_existing_model(self: &Arc<Self>) {
        let request = crate::FileRequest::open_file("Load AI classifier model").filter(
            "AI classifier model",
            &[evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS],
        );
        let this = Arc::clone(self);
        self.app_state.file_browser.open(request, move |path| {
            if let Some(path) = path {
                this.load_existing_model(path);
            }
        });
    }

    fn load_existing_model(self: &Arc<Self>, path: PathBuf) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };

        let loaded = match evanalyzer_app::ai::learning::load_classifier_settings(
            self.app_state.backend().files(),
            &path,
        ) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.set_training_status(
                    &format!("Could not load '{}': {e}", path.display()),
                    true,
                );
                return;
            }
        };

        let state = ui.global::<AiLearningState>();
        let mut settings = state.get_settings();
        settings.loaded_model_path = path.to_string_lossy().to_string().into();
        state.set_loaded_model_name(
            path.file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default()
                .into(),
        );
        state.set_loaded_model_summary(footer::model_file_summary(&loaded).into());
        settings.model_name = if loaded.meta.name.trim().is_empty() {
            path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
                .into()
        } else {
            loaded.meta.name.clone().into()
        };
        apply_loaded_backend_settings(&mut settings, &loaded.backend);

        match &loaded.classifier {
            AiLearningClassifierSettings::Pixel {
                feature_spec,
                class_labels,
                ..
            } => {
                settings.mode = 0;
                let table = PixelFeatureTable::from_recipe(&feature_spec.channels);
                let mut f = self.features.lock().expect("Poisoned");
                if let Some(table) = table {
                    // Its changes count against the preset it is closest to.
                    f.pixel_base = table.matches().unwrap_or(Preset::Recommended);
                    f.pixel = table;
                } else {
                    warn!(
                        "'{}': features not from this panel - kept the table",
                        path.display()
                    );
                }
                if !feature_spec.image_channels.is_empty() {
                    for (i, channel) in f.channels.iter_mut().enumerate() {
                        channel.1 = feature_spec.image_channels.contains(&(i as i32));
                    }
                }
                drop(f);
                self.tick_classes(
                    &state,
                    &class_labels
                        .iter()
                        .map(|l| ObjectClass::from_segmentation_class(l.class))
                        .collect::<Vec<_>>(),
                );
            }
            AiLearningClassifierSettings::Object {
                feature_spec,
                class_labels,
            } => {
                settings.mode = 1;

                {
                    let mut f = self.features.lock().expect("Poisoned");
                    let channels = f.channels.len();
                    f.object = ObjectFeatureTable::from_metrics(&feature_spec.metrics, channels);
                    f.object_preset = None;
                    f.object_base = f.object.matches(channels).unwrap_or(Preset::Recommended);
                }
                settings.ring_width = feature_spec.ring_width as i32;
                self.tick_classes(
                    &state,
                    &class_labels.iter().map(|l| l.class).collect::<Vec<_>>(),
                );
            }
        }

        state.set_settings(settings);
        self.push_features_to_slint();
        // The card in MODEL shows the file; the name is the file's - it
        // would replace it.
        self.set_training_status("", false);
        self.refresh_name_warning();
    }

    /// Ticks exactly the project's classes in `classes` (a loaded model's).
    fn tick_classes(&self, state: &AiLearningState<'_>, classes: &[ObjectClass]) {
        let project_classes = self
            .app_state
            .get_project()
            .classification
            .classes()
            .clone();
        let mut class_rows: Vec<ClassSelectionRowSlint> =
            state.get_class_selection().iter().collect();
        for row in &mut class_rows {
            let class_id = project_classes
                .get(row.class_index as usize)
                .map(|c| c.global());
            row.selected = class_id.is_some_and(|id| classes.contains(&id));
        }
        state.set_class_selection(ModelRc::new(VecModel::from(class_rows)));
    }

    /// What "Show" of an example opens: its image, pointing at it.
    pub fn set_images_list(
        &self,
        images_list: Arc<crate::editor::images_list_controller::ImagesListController>,
    ) {
        let _ = self.images_list.set(images_list);
    }

    /// "Show" of example `row_index`: opens its image (if it isn't open)
    /// and points at it - its class is changed there.
    fn show_training_object(&self, row_index: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let Some(row) = ui
            .global::<AiLearningState>()
            .get_training_objects()
            .row_data(row_index.max(0) as usize)
        else {
            return;
        };
        let path = PathBuf::from(row.image_path.as_str());
        let bbox = {
            let project = self.app_state.get_project();
            project.images.list.get(&path).and_then(|entry| {
                let active = entry.active_series(&project.images.settings);
                entry
                    .series
                    .get(&active)?
                    .objects
                    .iter()
                    .find(|o| o.id.0 as i32 == row.object_id)
                    .map(|o| o.bbox)
            })
        };
        if let (Some(bbox), Some(images_list)) = (bbox, self.images_list.get()) {
            images_list.open_image_and_highlight_object(&path, bbox, false);
        }
    }

    // -- Training entry point ------------------------------------------------

    /// Builds an `AiLearningSettings` from the dialog's state, gathers
    /// training data from the project (every object with an assigned class -
    /// see `evanalyzer_app`'s `training::local::start_training`'s doc comment;
    /// `training_images`/`training_objects` aren't needed here since labels
    /// already live on the project's objects via `assign_object_class`, not
    /// in Slint-only state), then runs training on a background thread and
    /// saves the result under `<project>/models/<settings.model_name>`.
    fn train(
        self: &Arc<Self>,
        settings: AiTrainingSettingsSlint,
        class_selection: ModelRc<ClassSelectionRowSlint>,
    ) {
        let model_name = settings.model_name.trim().to_string();
        if model_name.is_empty() {
            self.set_training_status("Enter a model name before training.", true);
            return;
        }

        let project = self.app_state.get_project();
        let Some(project_path) = project.tmp_settings.current_project.clone() else {
            drop(project);
            self.set_training_status("Save the project before training a classifier.", true);
            return;
        };
        let project_dir = project_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));

        let project_settings = project.settings.clone();
        drop(project);

        let selected_classes: std::collections::HashSet<ObjectClass> = class_selection
            .iter()
            .filter(|c| c.selected)
            .filter_map(|c| {
                project_settings
                    .classification
                    .classes()
                    .get(c.class_index as usize)
                    .map(|class| class.global())
            })
            .collect();

        let (recipe, image_channels, image_channel_names, metrics) = {
            let f = self.features.lock().expect("Poisoned");
            let (image_channels, image_channel_names): (Vec<i32>, Vec<String>) = f
                .channels
                .iter()
                .enumerate()
                .filter(|(_, c)| c.1)
                .map(|(i, c)| (i as i32, c.0.clone()))
                .unzip();
            (
                f.pixel.to_recipe(),
                image_channels,
                image_channel_names,
                f.object.to_metrics(),
            )
        };
        if settings.mode == 0 && (recipe.is_empty() || image_channels.is_empty()) {
            self.set_training_status("Tick at least one feature and one channel.", true);
            return;
        }
        if settings.mode == 1 && metrics.is_empty() {
            self.set_training_status("Tick at least one feature.", true);
            return;
        }
        let ai_settings = build_ai_learning_settings(
            &settings,
            AiLearningPixelFeatureSettings {
                channels: recipe,
                image_channels: image_channels.clone(),
                image_channel_names,
            },
            metrics,
            &selected_classes,
            &project_settings,
        );

        // Z-stack handling isn't a dialog setting - it reuses the project's
        // own global z-stack projection (the same one the viewport's channel
        // controls set), not a separate picker.
        let z_stack_handling = project_settings
            .images
            .settings
            .z_stack
            .as_ref()
            .map(|z| z.z_projection.clone())
            .unwrap_or_default();
        let pixel_params = PixelTrainingParams {
            // Not read: the features name their channels.
            channel: image_channels.first().copied().unwrap_or(0),
            z_stack_handling,
            held_back: settings.validation_split.clamp(0.0, 0.9),
            // The model's seed also picks what is held back.
            held_back_seed: match settings.algorithm {
                0 => settings.rf_seed,
                1 => settings.knn_seed,
                _ => settings.mlp_seed,
            }
            .max(0) as u64,
        };

        let Some(images) = self.chosen_images() else {
            self.set_training_status("Open an image to train on it.", true);
            return;
        };
        let classifier_settings = ai_settings.classifier.clone();
        let training = match self.app_state.backend().start_training(TrainingRequest {
            project: project_settings,
            settings: ai_settings,
            pixel_params,
            images,
            save_to: Some(evanalyzer_app::training::ModelDestination {
                project_dir: project_dir.clone(),
                model_name: model_name.clone(),
            }),
        }) {
            Ok(training) => training,
            Err(e) => {
                self.set_training_status(&e.to_string(), true);
                return;
            }
        };

        // Every pre-flight check passed - hand off to the background worker.
        // The dialog is never closed here (or on completion below): it shows
        // the steps, then the result; closed, the pill in the top bar does.
        info!("Starting classifier training ('{model_name}')");
        let model = model_label(&settings);
        let pixels = settings.mode == 0;
        let names = class_names(&classifier_settings);
        // Each class's colour and examples (pixels or objects), in the
        // model's order.
        let rows: Vec<ClassSelectionRowSlint> = class_selection.iter().collect();
        let row_of = |name: &String| rows.iter().find(|r| r.name.as_str() == name);
        let colors: Vec<slint::Color> = names
            .iter()
            .map(|n| row_of(n).map(|r| r.color).unwrap_or_default())
            .collect();
        let examples: Vec<i32> = names
            .iter()
            .map(|n| row_of(n).map_or(0, |r| if pixels { r.pixels } else { r.count }))
            .collect();
        let features = match &classifier_settings {
            AiLearningClassifierSettings::Pixel { feature_spec, .. } => {
                let n = feature_spec.channels.len() * feature_spec.image_channels.len().max(1);
                if feature_spec.image_channel_names.is_empty() {
                    format!("{n} features")
                } else {
                    format!(
                        "{n} features on {}",
                        feature_spec.image_channel_names.join(", ")
                    )
                }
            }
            AiLearningClassifierSettings::Object { feature_spec, .. } => {
                format!("{} features", feature_spec.metrics.len())
            }
        };
        let subtitle = format!("{model} · {} classes · {features}", names.len());
        let setup = format!("{} classes · {features} · {model}", names.len());
        let held_back = settings.validation_split.clamp(0.0, 0.9);
        let file = evanalyzer_app::ai::learning::model_output_path(&project_dir, &model_name);
        let mut run = run::ClassifierRun {
            start: std::time::Instant::now(),
            fit_label: match settings.algorithm {
                0 => format!("Fitting {} trees", settings.rf_n_trees),
                1 => "Storing the examples".into(),
                _ => "Training the MLP".into(),
            },
            check_label: if held_back > 0.0 {
                format!(
                    "Checking on the {} % held back",
                    (held_back * 100.0).round()
                )
            } else {
                String::new()
            },
            save_label: format!(
                "Saving {}",
                file.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default()
            ),
            step: 0,
            images: (0, 0),
            epochs: (0, 0),
        };
        self.set_can_add_to_pipeline(false);
        self.set_training_status("", false);
        self.clear_cancel_note();
        self.show_run(run.view(&model_name, &subtitle));
        self.set_training_in_progress(true);
        *self.training_cancel_flag.lock().unwrap() = Some(training.cancel_handle());
        let manager = self.clone();
        crate::helper::ui_thread::spawn(move || {
            let mut stats: Option<evanalyzer_cfg::core_types::TrainingStats> = None;
            let mut check: Option<evanalyzer_cfg::core_types::ClassifierCheck> = None;
            for event in training.events() {
                if let TrainingProgressEvent::Finished { stats: s, check: c } = &event {
                    stats = Some(s.clone());
                    check = c.clone();
                    continue;
                }
                if run.apply(&event) {
                    manager.show_run(run.view(&model_name, &subtitle));
                }
                if let Some(line) = describe_training_progress(&event) {
                    debug!("{line}");
                }
            }
            run.step = 3;
            manager.show_run(run.view(&model_name, &subtitle));

            match training.wait() {
                Ok(classifier) => {
                    match evanalyzer_app::ai::learning::save_trained_model(
                        manager.app_state.backend().files(),
                        &classifier,
                        &project_dir,
                        &model_name,
                    ) {
                        Ok(path) => {
                            info!("Classifier training completed: {}", path.display());
                            manager.app_state.model_saved();
                            let used = evanalyzer_app::ai::learning::model_is_used(
                                &manager.app_state.get_project().settings,
                                &path,
                            );
                            *manager.last_model.lock().expect("Poisoned") =
                                Some((path.clone(), classifier_settings.clone()));
                            manager.set_can_add_to_pipeline(!used);
                            let mut view = run::classifier_result(
                                &model_name,
                                &model,
                                stats.as_ref(),
                                check.as_ref(),
                                &names,
                                &colors,
                                &examples,
                                pixels,
                                held_back,
                                run.start.elapsed(),
                            );
                            view.file = path.to_string_lossy().to_string();
                            view.setup = setup.clone();
                            if used {
                                view.note =
                                    "A pipeline already uses it – the preview shows it.".into();
                            }
                            let toast = match check.as_ref().and_then(|c| c.accuracy()) {
                                Some(a) => format!("{model_name} trained · accuracy {a:.2}"),
                                None => format!("{model_name} trained"),
                            };
                            manager.show_run(view);
                            manager.toast_if_closed(toast);
                        }
                        Err(e) => {
                            warn!("Failed to save trained classifier: {e}");
                            manager.show_run(run::failed(
                                &format!("It trained, but saving failed: {e}"),
                                0,
                                false,
                            ));
                        }
                    }
                }
                Err(evanalyzer_cfg::core_types::InternalErrors::Cancelled) => {
                    info!("Classifier training cancelled by user");
                    manager.cancelled(
                        "Training cancelled – nothing was saved. The setup is as you left it.",
                    );
                }
                Err(e) => {
                    warn!("Classifier training failed: {e}");
                    manager.show_run(run::failed(&e.to_string(), 0, false));
                }
            }
            manager.set_training_in_progress(false);
            // The model file exists now: training again would replace it.
            manager.refresh_name_warning();
        });
    }

    /// Back in the setup after a cancel, with a line that nothing was saved.
    pub(super) fn cancelled(&self, note: &str) {
        let note = note.to_string();
        let ui_weak = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_run_phase(0);
                state.set_cancel_note(note.into());
            }
        });
    }

    /// The cancel line goes with the next change or training.
    pub(super) fn clear_cancel_note(&self) {
        let ui_weak = self.ui.clone();
        let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AiLearningState>().set_cancel_note("".into());
            }
        });
    }

    // -- Notifications ---------------------------------------------------

    /// Shows a pre-flight validation error, training-started notice, or
    /// training result inline in the dialog itself (`training_status`)
    /// instead of the app-wide warning dialog - swapping to
    /// `DialogType::Warning` would replace this dialog outright (only one
    /// dialog can be active at a time), hiding it and losing the user's
    /// in-progress settings. The dialog is never closed automatically,
    /// including when training finishes, so the user can see the result and
    /// retrain immediately. Callable from any thread (used from both the
    /// synchronous pre-flight checks and the background training thread).
    /// Adds a pipeline applying the model last trained (see
    /// `pipeline_for_model`) - one undo step; the pipelines panel shows and
    /// selects it, the auto preview runs it.
    fn add_to_pipeline(self: &Arc<Self>) {
        let deep_learning = self
            .ui
            .upgrade()
            .is_some_and(|ui| ui.global::<AiLearningState>().get_settings().mode == 2);
        if deep_learning {
            return self.add_network_to_pipeline();
        }
        let Some((model, classifier)) = self.last_model.lock().expect("Poisoned").clone() else {
            return;
        };
        self.app_state.begin_undo_step();
        let (id, name) = {
            let mut project = self.app_state.get_project_write();
            let id = project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
            let pipeline = evanalyzer_app::ai::learning::pipeline_for_model(
                &project,
                &model,
                &classifier,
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
                "Added the pipeline '{name}' - the preview shows its result with auto preview on."
            ),
            false,
        );
    }

    fn set_can_add_to_pipeline(self: &Arc<Self>, can: bool) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AiLearningState>().set_can_add_to_pipeline(can);
            }
        }) {
            warn!("Failed to update can_add_to_pipeline: {e}");
        }
    }

    fn set_training_status(self: &Arc<Self>, message: &str, is_error: bool) {
        self.set_training_status_marked(message, is_error, false);
    }

    /// [`Self::set_training_status`], `is_warning`: in the warning colour.
    fn set_training_status_marked(
        self: &Arc<Self>,
        message: &str,
        is_error: bool,
        is_warning: bool,
    ) {
        let message = message.to_owned();
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_training_status(message.into());
                state.set_training_status_is_error(is_error);
                state.set_training_status_is_warning(is_warning);
            }
        }) {
            warn!("Failed to update training status: {e}");
        }
    }

    /// Toggles the Train/Cancel button pair and the banner's in-progress
    /// color (`AiLearningState.training_in_progress`) - set to `true` right
    /// before spawning the background job in `train`, and back to `false` on
    /// every terminal outcome (success, cancelled, or error) so a failure
    /// never leaves the Train button stuck disabled.
    fn set_training_in_progress(self: &Arc<Self>, in_progress: bool) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AiLearningState>()
                    .set_training_in_progress(in_progress);
            }
        }) {
            warn!("Failed to update training_in_progress: {e}");
        }
    }

    // -- Sync project state -> Slint -----------------------------------------

    /// Every list of the dialog from the current project; `keep`: the rows
    /// the user ticked stay ticked (a refresh while open), else the
    /// defaults (opening it).
    fn sync_all_to_slint(self: &Arc<Self>, keep: bool) {
        self.sync_class_names_to_slint();
        self.sync_channel_names_to_slint();
        self.sync_features_to_slint(keep);
        self.sync_training_images_section();
        self.sync_training_objects_to_slint();
        self.sync_class_selection_to_slint(keep);
        self.sync_deep_learning_to_slint();
    }

    pub fn sync_class_names_to_slint(self: &Arc<Self>) {
        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let project = app_state.get_project();
            let names: Vec<slint::SharedString> = project
                .classification
                .classes()
                .iter()
                .map(|c| c.name.clone().into())
                .collect();
            let colors: Vec<slint::Color> = project
                .classification
                .classes()
                .iter()
                .map(|c| slint::Color::from_argb_encoded(c.color | 0xff00_0000))
                .collect();
            drop(project);
            let state = ui.global::<AiLearningState>();
            state.set_class_names(ModelRc::new(VecModel::from(names)));
            state.set_class_colors(ModelRc::new(VecModel::from(colors)));
        }) {
            warn!("Failed to sync AI classifier class names to Slint: {}", e);
        }
    }

    /// Class checklist for the "Classes to Train" section, shared by both
    /// pixel- and object-classifier training - one row per project class,
    /// pre-checked for classes that already have at least one labeled object
    /// (a convenient starting point, not a restriction: the user can
    /// check/uncheck freely either way).
    pub fn sync_class_selection_to_slint(self: &Arc<Self>, keep: bool) {
        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let project = app_state.get_project();
            let used = evanalyzer_app::ai::learning::used_object_classes(&project.settings);
            // Hand-drawn objects (and their pixels) per class on the images
            // a training learns from - the ones it uses (not left out).
            let mut counts: std::collections::HashMap<_, (i32, i32)> =
                std::collections::HashMap::new();
            // Every object there, with a class or not.
            let mut objects_on_images = 0;
            let current = project.get_current_rel_image_path_cloned();
            let chosen = training_images::chosen_images(
                ui.global::<AiLearningState>().get_only_this_image(),
                current,
            );
            for (path, image) in project.images.list.iter() {
                // Only what a training learns from.
                if chosen.as_ref().and_then(|c| c.role(path, image)) != Some(TrainingRole::Training)
                {
                    continue;
                }
                for series in image.series.values() {
                    objects_on_images += series.objects.len() as i32;
                    for object in series.objects.iter().filter(|o| !o.exclude_from_training) {
                        for class in &object.object_class {
                            let (objects, pixels) = counts.entry(*class).or_default();
                            *objects += 1;
                            *pixels =
                                pixels.saturating_add(object.area.min(i32::MAX as usize) as i32);
                        }
                    }
                }
            }
            // Ticked by the user, by class name (kept on a refresh).
            let ticked: Option<std::collections::HashSet<slint::SharedString>> = keep.then(|| {
                ui.global::<AiLearningState>()
                    .get_class_selection()
                    .iter()
                    .filter(|row| row.selected)
                    .map(|row| row.name)
                    .collect()
            });
            let rows: Vec<ClassSelectionRowSlint> = project
                .classification
                .classes()
                .iter()
                .enumerate()
                .map(|(i, c)| ClassSelectionRowSlint {
                    class_index: i as i32,
                    name: c.name.clone().into(),
                    selected: match &ticked {
                        Some(ticked) => ticked.contains(c.name.as_str()),
                        None => used.contains(&c.global()),
                    },
                    color: slint::Color::from_argb_encoded(c.color | 0xff00_0000),
                    count: counts.get(&c.global()).map_or(0, |c| c.0),
                    pixels: counts.get(&c.global()).map_or(0, |c| c.1),
                })
                .collect();
            drop(project);
            let state = ui.global::<AiLearningState>();
            state.set_class_selection(ModelRc::new(VecModel::from(rows)));
            state.set_objects_on_images(objects_on_images);
            show_readiness(&state);
        }) {
            warn!(
                "Failed to sync AI classifier class selection to Slint: {}",
                e
            );
        }
    }

    /// The footer's hint again (a class ticked or unticked).
    fn sync_readiness_to_slint(self: &Arc<Self>) {
        let ui_weak = self.ui.clone();
        let manager = self.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            show_readiness(&state);
            // Pixel or object classifier: the feature count says which.
            manager.push_features_to_slint();
            // The Deep-Learning tab has its own.
            if state.get_settings().mode == 2 {
                manager.sync_deep_learning_to_slint();
            }
        }) {
            warn!("Failed to sync AI classifier readiness to Slint: {}", e);
        }
    }

    /// Channel names for the pixel-classifier's channel picker - index
    /// matches how `train()` reads back `settings.pixel_channel`, and the
    /// same position-based convention `sync_object_metrics_to_slint` already
    /// uses for its per-channel intensity metric rows.
    pub fn sync_channel_names_to_slint(self: &Arc<Self>) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let channels = ui.global::<ChannelState>().get_channels();
            let names: Vec<slint::SharedString> = channels.iter().map(|c| c.name.clone()).collect();
            let colors: Vec<slint::Color> = channels.iter().map(|c| c.color).collect();
            let state = ui.global::<AiLearningState>();
            state.set_channel_names(ModelRc::new(VecModel::from(names)));
            state.set_channel_colors(ModelRc::new(VecModel::from(colors)));
        }) {
            warn!("Failed to sync AI classifier channel names to Slint: {}", e);
        }
    }

    pub fn sync_training_objects_to_slint(self: &Arc<Self>) {
        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let only_this_image = state.get_only_this_image();
            let project = app_state.get_project();
            let classes = project.classification.classes().clone();
            // Must be the *relative* path - it becomes `TrainingObjectRowSlint::image_path`,
            // which `assign_object_class`/`toggle_object_excluded` look up
            // directly in `images.list` (keyed by relative path). Using the
            // absolute path here (`get_current_image_path_cloned`) made that
            // lookup silently fail for every object on the current image -
            // clicking either control appeared to do nothing.
            let current_path = project.get_current_rel_image_path_cloned();

            // The examples of the images a training learns from (the open
            // one first), each with a class.
            let chosen = training_images::chosen_images(only_this_image, current_path.clone());
            let mut images: Vec<(
                &PathBuf,
                &evanalyzer_cfg::settings::images_settings::ImageEntry,
            )> = project
                .images
                .list
                .iter()
                .filter(|(path, entry)| {
                    chosen.as_ref().and_then(|c| c.role(path, entry))
                        == Some(TrainingRole::Training)
                })
                .collect();
            images.sort_by_key(|(path, _)| Some(*path) != current_path.as_ref());
            let mut rows = Vec::new();
            for (path, entry) in images {
                let active = entry.active_series(&project.images.settings);
                if let Some(series) = entry.series.get(&active) {
                    push_object_rows(&mut rows, path, &series.objects, &classes);
                }
            }
            mark_unusual_areas(&mut rows);
            drop(project);

            state.set_training_objects(ModelRc::new(VecModel::from(rows)));
        }) {
            warn!(
                "Failed to sync AI classifier training objects to Slint: {}",
                e
            );
        }
    }
}

/// The panel's preset index (0 simple, 1 recommended, 2 all) as a preset.
fn preset_of(index: i32) -> Option<Preset> {
    match index {
        0 => Some(Preset::Simple),
        1 => Some(Preset::Recommended),
        2 => Some(Preset::All),
        _ => None,
    }
}

/// A preset as the panel's index; -1: none (edited by hand).
fn preset_index(preset: Option<Preset>) -> i32 {
    match preset {
        Some(Preset::Simple) => 0,
        Some(Preset::Recommended) => 1,
        Some(Preset::All) => 2,
        None => -1,
    }
}

/// The width of a section's content, px (the dialog less its margins).
const SECTION_WIDTH: usize = 420;

/// The row each feature chip goes in, so they wrap like words: the width
/// estimated from the characters (Slint has no wrapping layout).
fn chip_rows(chips: &[(String, String)]) -> Vec<usize> {
    const PADDING: usize = 16;
    const GAP: usize = 6;
    // Letters are wider than digits and spaces.
    let text_w = |text: &str| -> usize {
        text.chars()
            .map(|c| if c.is_ascii_digit() || c == ' ' { 5 } else { 7 })
            .sum()
    };
    let mut row = 0;
    let mut used = 0;
    chips
        .iter()
        .map(|(name, detail)| {
            let detail_w = if detail.is_empty() {
                0
            } else {
                5 + text_w(detail)
            };
            let width = PADDING + text_w(name) + detail_w;
            if used > 0 && used + GAP + width > SECTION_WIDTH {
                row += 1;
                used = 0;
            }
            used += if used == 0 { width } else { GAP + width };
            row
        })
        .collect()
}

/// The chips as rows of Slint chips (see [`chip_rows`]).
/// A channel in a Channels dropdown: its index as the key (the toggle
/// callbacks take it), its name and colour.
fn channel_item(
    index: usize,
    name: &str,
    color: Option<&slint::Color>,
    on: bool,
) -> MultiSelectItem {
    MultiSelectItem {
        key: index.to_string().into(),
        value: name.into(),
        color: color.copied().unwrap_or_default(),
        group: Default::default(),
        selected: on,
    }
}

/// A Channels dropdown's text: the ticked channels by name while two fit,
/// else how many ("3 of 8 channels").
fn channels_text(items: &[MultiSelectItem]) -> String {
    let on: Vec<&str> = items
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.value.as_str())
        .collect();
    match on.len() {
        0 => "No channel".into(),
        1 | 2 => on.join(", "),
        n if n == items.len() => format!("All {n} channels"),
        n => format!("{n} of {} channels", items.len()),
    }
}

pub(super) fn chip_row_models(chips: &[(String, String)]) -> Vec<FeatureChipRowSlint> {
    let rows = chip_rows(chips);
    let mut models: Vec<Vec<FeatureChipSlint>> = vec![Vec::new(); rows.last().map_or(0, |r| r + 1)];
    for ((name, detail), row) in chips.iter().zip(&rows) {
        models[*row].push(FeatureChipSlint {
            name: name.clone().into(),
            detail: detail.clone().into(),
        });
    }
    models
        .into_iter()
        .map(|chips| FeatureChipRowSlint {
            chips: ModelRc::new(VecModel::from(chips)),
        })
        .collect()
}

/// The classifier tabs' readiness, from the class list and the model, into
/// the footer and LEARN FROM.
fn show_readiness(state: &AiLearningState<'_>) {
    let rows: Vec<ClassSelectionRowSlint> = state.get_class_selection().iter().collect();
    let settings = state.get_settings();
    // The Deep-Learning tab says its own (`sync_deep_learning_to_slint`).
    if settings.mode == 2 {
        return;
    }
    let ready = if settings.mode == 1 && state.get_objects_on_images() == 0 {
        // An object classifier learns from objects - there are none.
        Readiness {
            text: "Not ready – no objects on the marked images.".into(),
            count: "no objects yet".into(),
            empty: true,
            ..Default::default()
        }
    } else {
        readiness(&rows, settings.mode == 0, settings.algorithm)
    };
    state.set_readiness_text(ready.text.into());
    state.set_readiness_tone(ready.tone);
    state.set_learn_count(ready.count.into());
    state.set_learn_problem(ready.problem);
    state.set_learn_note(ready.note.into());
    state.set_learn_empty(ready.empty);
}

/// Below this many examples (pixels, objects) an MLP is warned about: it
/// may learn them by heart.
const MLP_FEW_PIXELS: i32 = 5000;
const MLP_FEW_OBJECTS: i32 = 200;
/// A class with this many times fewer examples than another is warned
/// about: the model leans to the bigger one.
const UNEVEN: i32 = 4;

/// Whether the classifier tabs can train, and what to tell where: the
/// footer's status, the LEARN FROM count (red with `problem`) and the note
/// under the class list at the place to fix it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Readiness {
    pub text: String,
    /// 0 can't train yet, 1 trains but weak, 2 ready.
    pub tone: i32,
    pub count: String,
    pub problem: bool,
    pub note: String,
    /// No examples at all: the class list shows how to start instead.
    pub empty: bool,
}

/// [`Readiness`] for the ticked classes: by marked pixels (`pixels`, the
/// pixel classifier) or objects (`count`), `algorithm` 0 random forest,
/// 1 k-NN, 2 MLP.
fn readiness(rows: &[ClassSelectionRowSlint], pixels: bool, algorithm: i32) -> Readiness {
    let amount = |r: &ClassSelectionRowSlint| if pixels { r.pixels } else { r.count };
    let plural = |n: usize| if n == 1 { "class" } else { "classes" };
    let ticked: Vec<&ClassSelectionRowSlint> = rows.iter().filter(|r| r.selected).collect();
    let with: Vec<&&ClassSelectionRowSlint> = ticked.iter().filter(|r| amount(r) > 0).collect();
    let total: i32 = with.iter().map(|r| amount(r)).sum();
    if rows.iter().all(|r| amount(r) == 0) {
        // The class list shows how to start.
        return Readiness {
            text: if pixels {
                "Not ready – draw examples of at least 2 classes.".into()
            } else {
                "Not ready – give objects of at least 2 classes a class.".into()
            },
            tone: 0,
            count: if pixels {
                "nothing drawn yet"
            } else {
                "none given yet"
            }
            .into(),
            problem: false,
            note: String::new(),
            empty: true,
        };
    }
    let empty = ticked.iter().find(|r| amount(r) == 0);
    let empty_note = |name: &str| {
        if pixels {
            format!(
                "{name} is ticked but has no marked pixels. Draw some with the {name} brush, or untick it."
            )
        } else {
            format!(
                "{name} is ticked but no object has it. Give some objects the class, or untick it."
            )
        }
    };
    if with.len() < 2 {
        return Readiness {
            text: "Not ready – a classifier needs 2 classes with examples.".into(),
            tone: 0,
            count: format!("{} {} with examples", with.len(), plural(with.len())),
            problem: true,
            note: match empty {
                Some(empty) => empty_note(&empty.name),
                None if pixels => {
                    "Draw examples of a second class – a classifier needs at least 2.".into()
                }
                None => {
                    "Give objects of a second class a class – a classifier needs at least 2.".into()
                }
            },
            empty: false,
        };
    }
    if let Some(empty) = empty {
        return Readiness {
            text: format!("Not ready – {} is ticked but has no examples.", empty.name),
            tone: 0,
            count: format!("{} of {} classes with examples", with.len(), ticked.len()),
            problem: true,
            note: empty_note(&empty.name),
            empty: false,
        };
    }
    let unit = if pixels { "px" } else { "objects" };
    let mut ready = Readiness {
        text: if pixels {
            format!("Ready – {} classes, {total} marked pixels.", with.len())
        } else {
            format!("Ready – {} classes, {total} objects.", with.len())
        },
        tone: 2,
        count: format!("{} classes · {total} {unit}", with.len()),
        problem: false,
        note: String::new(),
        empty: false,
    };
    let few = if pixels {
        MLP_FEW_PIXELS
    } else {
        MLP_FEW_OBJECTS
    };
    let smallest = with.iter().min_by_key(|r| amount(r));
    let largest = with.iter().max_by_key(|r| amount(r));
    if algorithm == 2 && total < few {
        ready.tone = 1;
        ready.text = format!(
            "Ready – an MLP on {total} {} may learn them by heart. Mark more, or use a random forest.",
            if pixels { "pixels" } else { "objects" }
        );
    } else if let (Some(small), Some(large)) = (smallest, largest)
        && amount(small) * UNEVEN <= amount(large)
    {
        ready.tone = 1;
        ready.text = format!(
            "Ready – {} has {}× fewer examples than {}. Mark more of it for a steadier model.",
            small.name,
            amount(large) / amount(small).max(1),
            large.name
        );
    } else if !pixels && let Some(few) = with.iter().find(|r| r.count < FEW_EXAMPLES) {
        ready.tone = 1;
        ready.text = format!(
            "Ready – {} has {} example{}: it trains, but give ~{FEW_EXAMPLES} or more a class for a steadier model.",
            few.name,
            few.count,
            if few.count == 1 { "" } else { "s" }
        );
    }
    ready
}

/// The examples among `objects` (those with a class) as rows of the
/// examples list: "well_1.tif · object 3", its class and area.
fn push_object_rows(
    rows: &mut Vec<TrainingObjectRowSlint>,
    path: &Path,
    objects: &[ObjectMetricSettings],
    classes: &[Class],
) {
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    for (k, obj) in objects.iter().enumerate() {
        let Some(assigned_class_index) = obj
            .object_class
            .iter()
            .find_map(|oc| classes.iter().position(|c| &c.global() == oc))
        else {
            continue;
        };
        rows.push(TrainingObjectRowSlint {
            object_id: obj.id.0 as i32,
            label: format!("{file} · object {}", k + 1).into(),
            assigned_class_index: assigned_class_index as i32,
            image_path: path.to_string_lossy().to_string().into(),
            excluded: obj.exclude_from_training,
            area: obj.area.min(i32::MAX as usize) as i32,
            unusual: false,
        });
    }
}

/// Marks the areas far from the others of their class (more than 3.5
/// robust deviations - median absolute deviation - from the median), for
/// classes with at least 5 examples: likely a slip of the brush or a
/// wrong class.
fn mark_unusual_areas(rows: &mut [TrainingObjectRowSlint]) {
    let mut by_class: std::collections::HashMap<i32, Vec<f64>> = std::collections::HashMap::new();
    for row in rows.iter() {
        by_class
            .entry(row.assigned_class_index)
            .or_default()
            .push(row.area as f64);
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let n = v.len();
        if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        }
    };
    let limits: std::collections::HashMap<i32, (f64, f64)> = by_class
        .into_iter()
        .filter(|(_, areas)| areas.len() >= 5)
        .map(|(class, mut areas)| {
            let med = median(&mut areas);
            let mut deviations: Vec<f64> = areas.iter().map(|a| (a - med).abs()).collect();
            let mad = median(&mut deviations) * 1.4826;
            (class, (med, mad))
        })
        .collect();
    for row in rows.iter_mut() {
        if let Some((med, mad)) = limits.get(&row.assigned_class_index) {
            row.unusual = *mad > 0.0 && (row.area as f64 - med).abs() > 3.5 * mad;
        }
    }
}

// -- Slint state -> AiLearningSettings ---------------------------------------

/// `object_metrics`' `metric_id` encoding mirrors `OBJECT_METRICS`/
/// `INTENSITY_METRIC_BASE`/`INTENSITY_STATS` above (`sync_object_metrics_to_slint`
/// is what originally assigned these ids).
fn build_ai_learning_settings(
    settings: &AiTrainingSettingsSlint,
    pixel_features: AiLearningPixelFeatureSettings,
    object_metrics: Vec<ObjectMetric>,
    selected_classes: &std::collections::HashSet<ObjectClass>,
    project: &ProjectSettings,
) -> AiLearningSettings {
    let backend = match settings.algorithm {
        0 => AiLearningBackendSettings::RandomForest(RandomForestSettings {
            criterion: match settings.rf_criterion {
                1 => SplitCriterion::Entropy,
                _ => SplitCriterion::Gini,
            },
            max_depth: (settings.rf_max_depth > 0).then_some(settings.rf_max_depth as u16),
            min_samples_leaf: settings.rf_min_samples_leaf.max(1) as usize,
            min_samples_split: settings.rf_min_samples_split.max(2) as usize,
            n_trees: settings.rf_n_trees.max(1) as u16,
            m: (settings.rf_max_features > 0).then_some(settings.rf_max_features as usize),
            keep_samples: settings.rf_out_of_bag_eval,
            seed: settings.rf_seed.max(0) as u64,
        }),
        1 => AiLearningBackendSettings::Knn(KnnSettings {
            algorithm: match settings.knn_search_algorithm {
                0 => KNNAlgorithmName::LinearSearch,
                _ => KNNAlgorithmName::CoverTree,
            },
            weight: match settings.knn_weight {
                1 => KNNWeightFunction::Distance,
                _ => KNNWeightFunction::Uniform,
            },
            k: settings.knn_k.max(1) as usize,
            distance: match settings.knn_distance {
                1 => KNNDistanceMetric::Manhattan,
                2 => KNNDistanceMetric::Minkowski {
                    p: settings.knn_minkowski_p.max(1) as u16,
                },
                3 => KNNDistanceMetric::Cosine,
                4 => KNNDistanceMetric::Hamming,
                _ => KNNDistanceMetric::Euclidean,
            },
        }),
        _ => AiLearningBackendSettings::Mlp(MlpSettings {
            hidden_layers: parse_hidden_layers(&settings.mlp_hidden_layers),
            activation: match settings.mlp_activation {
                1 => MlpActivation::Sigmoid,
                2 => MlpActivation::Tanh,
                _ => MlpActivation::Relu,
            },
            epochs: settings.mlp_max_iterations.max(1) as usize,
            learning_rate: settings.mlp_learning_rate as f64,
            batch_size: settings.mlp_batch_size.max(1) as usize,
            seed: settings.mlp_seed.max(0) as u64,
            // A cleared/invalid (<= 0) field falls back to burn's own
            // AdamConfig default rather than reintroducing the division by
            // zero `MlpSettings::default()`'s own doc comment warns about.
            epsilon: if settings.mlp_epsilon > 0.0 {
                settings.mlp_epsilon as f64
            } else {
                1e-5
            },
        }),
    };

    let classifier = if settings.mode == 0 {
        AiLearningClassifierSettings::Pixel {
            feature_spec: pixel_features,
            input_color: Default::default(),
            class_labels: evanalyzer_app::ai::learning::pixel_class_labels_from_project(
                project,
                selected_classes,
            ),
        }
    } else {
        AiLearningClassifierSettings::Object {
            feature_spec: AiLearningObjectFeatureSettings {
                metrics: object_metrics,
                ring_width: settings.ring_width.max(1) as u32,
            },
            class_labels: evanalyzer_app::ai::learning::object_class_labels_from_project(
                project,
                selected_classes,
            ),
        }
    };

    AiLearningSettings {
        schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
        meta: MetaData {
            name: settings.model_name.to_string(),
            ..Default::default()
        },
        backend,
        classifier,
    }
}

fn parse_hidden_layers(csv: &str) -> Vec<usize> {
    csv.split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .collect()
}

/// Copies a loaded model's backend hyperparameters onto the dialog's
/// settings, including which algorithm/mode is selected. See
/// `browse_existing_model`.
fn apply_loaded_backend_settings(
    settings: &mut AiTrainingSettingsSlint,
    backend: &AiLearningBackendSettings,
) {
    match backend {
        AiLearningBackendSettings::RandomForest(s) => {
            settings.algorithm = 0;
            settings.rf_n_trees = s.n_trees as i32;
            settings.rf_max_depth = s.max_depth.map(|d| d as i32).unwrap_or(0);
            settings.rf_min_samples_split = s.min_samples_split as i32;
            settings.rf_min_samples_leaf = s.min_samples_leaf as i32;
            settings.rf_criterion = match s.criterion {
                SplitCriterion::Entropy => 1,
                SplitCriterion::Gini | SplitCriterion::ClassificationError => 0,
            };
            settings.rf_max_features = s.m.map(|m| m as i32).unwrap_or(0);
            settings.rf_seed = s.seed as i32;
            settings.rf_out_of_bag_eval = s.keep_samples;
        }
        AiLearningBackendSettings::Knn(s) => {
            settings.algorithm = 1;
            settings.knn_k = s.k as i32;
            settings.knn_search_algorithm = match s.algorithm {
                KNNAlgorithmName::CoverTree => 1,
                KNNAlgorithmName::LinearSearch => 0,
            };
            settings.knn_weight = match s.weight {
                KNNWeightFunction::Distance => 1,
                KNNWeightFunction::Uniform => 0,
            };
            settings.knn_distance = match s.distance {
                KNNDistanceMetric::Manhattan => 1,
                KNNDistanceMetric::Minkowski { .. } => 2,
                KNNDistanceMetric::Cosine => 3,
                KNNDistanceMetric::Hamming => 4,
                KNNDistanceMetric::Euclidean => 0,
            };
            // Only meaningful for Minkowski, but always set (rather than left
            // stale from a previous load) so a Euclidean/Manhattan/etc. model
            // doesn't inherit whatever `p` a previously loaded Minkowski model
            // left behind.
            settings.knn_minkowski_p = match s.distance {
                KNNDistanceMetric::Minkowski { p } => p as i32,
                _ => 3,
            };
        }
        AiLearningBackendSettings::Mlp(s) => {
            settings.algorithm = 2;
            settings.mlp_hidden_layers = s
                .hidden_layers
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", ")
                .into();
            settings.mlp_activation = match s.activation {
                MlpActivation::Sigmoid => 1,
                MlpActivation::Tanh => 2,
                MlpActivation::Relu => 0,
            };
            settings.mlp_max_iterations = s.epochs as i32;
            settings.mlp_learning_rate = s.learning_rate as f32;
            settings.mlp_batch_size = s.batch_size as i32;
            settings.mlp_seed = s.seed as i32;
            settings.mlp_epsilon = s.epsilon as f32;
        }
    }
}

/// Logs `event` (same as the old `log_training_progress`) and, for every
/// variant except `Finished` (see `train`'s doc comment on why that one's
/// banner text is built separately, once the save outcome is also known),
/// returns the line to live-update the dialog's `training_status` banner
/// with.
fn describe_training_progress(event: &TrainingProgressEvent) -> Option<String> {
    match event {
        TrainingProgressEvent::Started { total } => {
            info!("Training started: {total} item(s)");
            Some(format!("Training started - {total} item(s) to process..."))
        }
        TrainingProgressEvent::ImageTilesScheduled {
            image_index,
            total_tiles,
        } => {
            log::debug!("Image {image_index}: {total_tiles} tile(s) scheduled");
            Some(format!(
                "Image {}: scanning {total_tiles} tile(s)...",
                image_index + 1
            ))
        }
        TrainingProgressEvent::TileProcessed {
            image_index,
            tile_index,
            total_tiles,
        } => {
            log::debug!("Image {image_index}: tile {tile_index}/{total_tiles} processed");
            Some(format!(
                "Image {}: tile {}/{total_tiles}",
                image_index + 1,
                tile_index + 1
            ))
        }
        TrainingProgressEvent::ItemCompleted { index, total } => {
            log::debug!("Training progress: {index}/{total}");
            Some(format!("Processed {index}/{total} item(s)..."))
        }
        TrainingProgressEvent::ImageFailed { path } => {
            warn!("Training image failed to load: {}", path.display());
            Some(format!("Warning: failed to read {}", path.display()))
        }
        TrainingProgressEvent::ObjectSkipped { index, reason } => {
            warn!("Object {index} skipped: {reason}");
            Some(format!("Warning: object {index} skipped ({reason})"))
        }
        TrainingProgressEvent::Training => {
            info!("Fitting model...");
            Some("Fitting model...".to_string())
        }
        TrainingProgressEvent::Checking => {
            Some("Checking on the held-back examples...".to_string())
        }
        TrainingProgressEvent::Epoch {
            epoch,
            total_epochs,
            train_loss,
            val_loss,
            held_back,
            ..
        } => {
            let mut line = match val_loss {
                Some(v) => format!(
                    "Epoch {}/{total_epochs} - train loss {train_loss:.4}, validation loss {v:.4}",
                    epoch + 1
                ),
                None => format!(
                    "Epoch {}/{total_epochs} - train loss {train_loss:.4}",
                    epoch + 1
                ),
            };
            // A network's check: what a user can judge, unlike a loss.
            if let Some(h) = held_back {
                line.push_str(&format!(
                    " - held back: found {} of {}, {} wrongly",
                    h.matched,
                    h.annotated,
                    h.found - h.matched
                ));
            }
            info!("{line}");
            Some(line)
        }
        TrainingProgressEvent::Finished { stats, check } => {
            info!("Training finished: {stats:?}, check {check:?}");
            None
        }
    }
}

/// The model in short: "Random forest · 50 trees", "k-NN · k 5",
/// "MLP · 64, 32".
fn model_label(settings: &AiTrainingSettingsSlint) -> String {
    match settings.algorithm {
        0 => format!("Random forest · {} trees", settings.rf_n_trees),
        1 => format!("k-NN · k {}", settings.knn_k),
        _ => format!("MLP · {}", settings.mlp_hidden_layers),
    }
}

/// The classes of a classifier, in its order (the check's).
fn class_names(classifier: &AiLearningClassifierSettings) -> Vec<String> {
    match classifier {
        AiLearningClassifierSettings::Pixel { class_labels, .. } => {
            class_labels.iter().map(|l| l.name.clone()).collect()
        }
        AiLearningClassifierSettings::Object { class_labels, .. } => {
            class_labels.iter().map(|l| l.name.clone()).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_app::project::ImageListExt;

    // -- parse_hidden_layers -----------------------------------------------

    #[test]
    fn parse_hidden_layers_parses_a_comma_separated_list() {
        assert_eq!(parse_hidden_layers("64, 32, 16"), vec![64, 32, 16]);
    }

    #[test]
    fn parse_hidden_layers_drops_zero_and_unparsable_entries() {
        assert_eq!(parse_hidden_layers("64, 0, x, 32"), vec![64, 32]);
    }

    #[test]
    fn parse_hidden_layers_returns_empty_for_blank_input() {
        assert_eq!(parse_hidden_layers(""), Vec::<usize>::new());
    }

    // -- feature_row_to_preprocessing_steps / preprocessing_steps_to_feature_row --

    fn default_settings() -> AiTrainingSettingsSlint {
        AiTrainingSettingsSlint::default()
    }

    #[test]
    fn apply_loaded_backend_settings_populates_random_forest_fields() {
        let mut settings = default_settings();
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::RandomForest(RandomForestSettings {
                criterion: SplitCriterion::Entropy,
                max_depth: Some(12),
                min_samples_leaf: 3,
                min_samples_split: 4,
                n_trees: 80,
                m: Some(5),
                keep_samples: false,
                seed: 7,
            }),
        );

        assert_eq!(settings.algorithm, 0);
        assert_eq!(settings.rf_n_trees, 80);
        assert_eq!(settings.rf_max_depth, 12);
        assert_eq!(settings.rf_min_samples_leaf, 3);
        assert_eq!(settings.rf_min_samples_split, 4);
        assert_eq!(settings.rf_criterion, 1);
        assert_eq!(settings.rf_max_features, 5);
        assert_eq!(settings.rf_seed, 7);
        assert!(!settings.rf_out_of_bag_eval);
    }

    #[test]
    fn apply_loaded_backend_settings_maps_an_unlimited_depth_to_zero() {
        let mut settings = default_settings();
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::RandomForest(RandomForestSettings {
                max_depth: None,
                ..RandomForestSettings::default()
            }),
        );
        assert_eq!(
            settings.rf_max_depth, 0,
            "None (unlimited) must round-trip to the dialog's 0-means-unlimited sentinel"
        );
    }

    #[test]
    fn apply_loaded_backend_settings_populates_knn_fields() {
        let mut settings = default_settings();
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::Knn(KnnSettings {
                algorithm: KNNAlgorithmName::CoverTree,
                weight: KNNWeightFunction::Distance,
                k: 9,
                distance: KNNDistanceMetric::Manhattan,
            }),
        );

        assert_eq!(settings.algorithm, 1);
        assert_eq!(settings.knn_k, 9);
        assert_eq!(settings.knn_search_algorithm, 1);
        assert_eq!(settings.knn_weight, 1);
        assert_eq!(settings.knn_distance, 1);
    }

    #[test]
    fn apply_loaded_backend_settings_maps_every_knn_distance_metric_to_its_dropdown_index() {
        let cases = [
            (KNNDistanceMetric::Euclidean, 0),
            (KNNDistanceMetric::Manhattan, 1),
            (KNNDistanceMetric::Minkowski { p: 7 }, 2),
            (KNNDistanceMetric::Cosine, 3),
            (KNNDistanceMetric::Hamming, 4),
        ];
        for (distance, expected_index) in cases {
            let mut settings = default_settings();
            apply_loaded_backend_settings(
                &mut settings,
                &AiLearningBackendSettings::Knn(KnnSettings {
                    distance: distance.clone(),
                    ..Default::default()
                }),
            );
            assert_eq!(
                settings.knn_distance, expected_index,
                "{distance:?} should map to dropdown index {expected_index}"
            );
        }
    }

    #[test]
    fn apply_loaded_backend_settings_populates_the_minkowski_order_only_for_minkowski() {
        let mut settings = default_settings();
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::Knn(KnnSettings {
                distance: KNNDistanceMetric::Minkowski { p: 7 },
                ..Default::default()
            }),
        );
        assert_eq!(settings.knn_minkowski_p, 7);

        // Loading a non-Minkowski model afterwards must reset it (not leave
        // the previous model's `p` behind for the now-hidden control).
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::Knn(KnnSettings {
                distance: KNNDistanceMetric::Euclidean,
                ..Default::default()
            }),
        );
        assert_eq!(settings.knn_minkowski_p, 3);
    }

    #[test]
    fn build_ai_learning_settings_maps_every_knn_dropdown_index_to_its_distance_metric() {
        let cases = [
            (0, KNNDistanceMetric::Euclidean),
            (1, KNNDistanceMetric::Manhattan),
            (2, KNNDistanceMetric::Minkowski { p: 7 }),
            (3, KNNDistanceMetric::Cosine),
            (4, KNNDistanceMetric::Hamming),
        ];
        for (dropdown_index, expected_distance) in cases {
            let settings = AiTrainingSettingsSlint {
                algorithm: 1,
                knn_distance: dropdown_index,
                knn_minkowski_p: 7,
                ..default_settings()
            };
            let ai_settings = build_ai_learning_settings(
                &settings,
                Default::default(),
                Vec::new(),
                &std::collections::HashSet::new(),
                &ProjectSettings::default(),
            );
            let AiLearningBackendSettings::Knn(knn) = &ai_settings.backend else {
                panic!("expected a Knn backend for dropdown index {dropdown_index}");
            };
            assert_eq!(
                knn.distance, expected_distance,
                "dropdown index {dropdown_index} should map to {expected_distance:?}"
            );
        }
    }

    #[test]
    fn apply_loaded_backend_settings_populates_mlp_fields() {
        let mut settings = default_settings();
        apply_loaded_backend_settings(
            &mut settings,
            &AiLearningBackendSettings::Mlp(MlpSettings {
                hidden_layers: vec![64, 32],
                activation: MlpActivation::Tanh,
                epochs: 150,
                learning_rate: 0.01,
                batch_size: 16,
                seed: 3,
                epsilon: 0.0002,
            }),
        );

        assert_eq!(settings.algorithm, 2);
        assert_eq!(settings.mlp_hidden_layers, "64, 32");
        assert_eq!(settings.mlp_activation, 2);
        assert_eq!(settings.mlp_max_iterations, 150);
        assert_eq!(settings.mlp_learning_rate, 0.01);
        assert_eq!(settings.mlp_batch_size, 16);
        assert_eq!(settings.mlp_seed, 3);
        assert_eq!(settings.mlp_epsilon, 0.0002f32);
    }

    // -- Callback-driven Slint state mutations ------------------------------
    //
    // These handlers mutate `AiLearningState` directly (no
    // `invoke_from_event_loop`, unlike the `sync_*_to_slint` methods above),
    // so their effect is observable synchronously right after invoking the
    // wired callback - see `crate::editor::test_support::test_ui_window`'s
    // doc comment for why this headless harness doesn't need a real display.

    use crate::editor::test_support::{
        project_with_one_image, test_ui_state_with_project, test_ui_window,
    };
    use evanalyzer_cfg::core_types::ObjectId;
    use evanalyzer_cfg::settings::classification_settings::Class;

    fn make_controller_with_ui(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
    ) -> Arc<AiLearningController> {
        Arc::new(AiLearningController::new(ui, app_state))
    }

    #[test]
    fn attach_callbacks_assign_object_class_labels_the_project_object_and_updates_the_row() {
        let ui = test_ui_window();
        let mut project = project_with_one_image();
        project.classification.classes_mut().push(Class {
            id: 1,
            name: "Cell".into(),
            ..Default::default()
        });
        let object_id = ObjectId(1);
        project.add_object(&ObjectMetricSettings {
            id: object_id.clone(),
            ..Default::default()
        });
        let ui_state = test_ui_state_with_project(project);
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        let state = ui.global::<AiLearningState>();
        state.set_training_objects(ModelRc::new(VecModel::from(vec![TrainingObjectRowSlint {
            object_id: object_id.0 as i32,
            label: "Object #1".into(),
            assigned_class_index: -1,
            image_path: "img.tif".into(),
            excluded: false,
            ..Default::default()
        }])));

        // classes()[0] is the auto-prepended Background class - "Cell" is at index 1.
        state.invoke_assign_object_class(0, 1);

        let project = ui_state.get_project();
        let obj = &project
            .images
            .list
            .get(std::path::Path::new("img.tif"))
            .unwrap()
            .series[&0]
            .objects[0];
        assert!(
            obj.object_class
                .contains(&evanalyzer_cfg::core_types::ObjectClass::Global(1))
        );
        drop(project);

        let rows: Vec<TrainingObjectRowSlint> = state.get_training_objects().iter().collect();
        assert_eq!(rows[0].assigned_class_index, 1);
    }

    #[test]
    fn attach_callbacks_toggle_object_excluded_flips_the_flag_on_the_project_object() {
        let ui = test_ui_window();
        let mut project = project_with_one_image();
        let object_id = ObjectId(1);
        project.add_object(&ObjectMetricSettings {
            id: object_id.clone(),
            ..Default::default()
        });
        let ui_state = test_ui_state_with_project(project);
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        let state = ui.global::<AiLearningState>();
        state.set_training_objects(ModelRc::new(VecModel::from(vec![TrainingObjectRowSlint {
            object_id: object_id.0 as i32,
            label: "Object #1".into(),
            assigned_class_index: -1,
            image_path: "img.tif".into(),
            excluded: false,
            ..Default::default()
        }])));

        state.invoke_toggle_object_excluded(0);

        let project = ui_state.get_project();
        let obj = &project
            .images
            .list
            .get(std::path::Path::new("img.tif"))
            .unwrap()
            .series[&0]
            .objects[0];
        assert!(obj.exclude_from_training);
        drop(project);

        let rows: Vec<TrainingObjectRowSlint> = state.get_training_objects().iter().collect();
        assert!(rows[0].excluded);

        // Toggling again flips it back.
        state.invoke_toggle_object_excluded(0);
        let project = ui_state.get_project();
        assert!(
            !project
                .images
                .list
                .get(std::path::Path::new("img.tif"))
                .unwrap()
                .series[&0]
                .objects[0]
                .exclude_from_training
        );
    }

    #[test]
    fn attach_callbacks_assign_object_class_with_an_unknown_row_index_is_a_no_op() {
        let ui = test_ui_window();
        let ui_state = crate::editor::test_support::test_ui_state();
        let controller = make_controller_with_ui(ui.as_weak(), ui_state);
        controller.attach_callbacks();

        // No panic with an empty training_objects list.
        ui.global::<AiLearningState>()
            .invoke_assign_object_class(0, 0);
        ui.global::<AiLearningState>()
            .invoke_toggle_object_excluded(0);
    }

    // -- progress / stats texts ----------------------------------------------

    #[test]
    fn describe_training_progress_has_a_line_for_every_event_but_finished() {
        use evanalyzer_cfg::core_types::TrainingStats;
        let line = |e: TrainingProgressEvent| describe_training_progress(&e);
        assert_eq!(
            line(TrainingProgressEvent::Started { total: 3 }).unwrap(),
            "Training started - 3 item(s) to process..."
        );
        assert_eq!(
            line(TrainingProgressEvent::ImageTilesScheduled {
                image_index: 0,
                total_tiles: 4
            })
            .unwrap(),
            "Image 1: scanning 4 tile(s)..."
        );
        assert_eq!(
            line(TrainingProgressEvent::TileProcessed {
                image_index: 1,
                tile_index: 2,
                total_tiles: 4
            })
            .unwrap(),
            "Image 2: tile 3/4"
        );
        assert_eq!(
            line(TrainingProgressEvent::ItemCompleted { index: 2, total: 5 }).unwrap(),
            "Processed 2/5 item(s)..."
        );
        assert!(
            line(TrainingProgressEvent::ImageFailed {
                path: "/x/a.tif".into()
            })
            .unwrap()
            .contains("failed to read /x/a.tif")
        );
        assert_eq!(
            line(TrainingProgressEvent::ObjectSkipped {
                index: 7,
                reason: "ambiguous".into()
            })
            .unwrap(),
            "Warning: object 7 skipped (ambiguous)"
        );
        assert_eq!(
            line(TrainingProgressEvent::Training).unwrap(),
            "Fitting model..."
        );
        assert_eq!(
            line(TrainingProgressEvent::Epoch {
                epoch: 0,
                total_epochs: 10,
                train_loss: 0.5,
                val_loss: Some(0.25),
                held_back: None,
                held_back_sets: Vec::new(),
            })
            .unwrap(),
            "Epoch 1/10 - train loss 0.5000, validation loss 0.2500"
        );
        assert_eq!(
            line(TrainingProgressEvent::Epoch {
                epoch: 9,
                total_epochs: 10,
                train_loss: 0.125,
                val_loss: None,
                held_back: None,
                held_back_sets: Vec::new(),
            })
            .unwrap(),
            "Epoch 10/10 - train loss 0.1250"
        );
        assert!(
            line(TrainingProgressEvent::Finished {
                stats: TrainingStats::Knn { k: 3, n_samples: 9 },
                check: None,
            })
            .is_none()
        );
    }

    // -- dialog sync and training, with a window -----------------------------

    use crate::editor::test_support::{choose_file, ui_state_with_window};
    use crate::helper::ui_thread::drain_ui_queue;

    const CELL: ObjectClass = ObjectClass::Global(1);
    const NUCLEUS: ObjectClass = ObjectClass::Global(2);

    /// One image with labeled objects of two classes (areas well apart),
    /// plus a second, unselected image with one labeled object.
    fn labeled_project() -> evanalyzer_app::project::ProjectWithRuntime {
        let mut project = project_with_one_image();
        for (id, name) in [(CELL, "Cell"), (NUCLEUS, "Nucleus")] {
            project.classification.classes_mut().push(Class {
                id: id.to_u32().unwrap(),
                name: name.into(),
                ..Default::default()
            });
        }
        for i in 0..6u32 {
            let class = if i % 2 == 0 { CELL } else { NUCLEUS };
            project.add_object(&ObjectMetricSettings {
                id: ObjectId((i + 1).into()),
                area: if class == CELL {
                    10 + i as usize
                } else {
                    1000 + i as usize
                },
                object_class: [class].into(),
                ..Default::default()
            });
        }
        // The open image is marked for training, the other one not.
        project
            .images
            .list
            .get_mut(std::path::Path::new("img.tif"))
            .unwrap()
            .review
            .training = Some(TrainingRole::Training);
        let mut other = project
            .images
            .list
            .get(std::path::Path::new("img.tif"))
            .unwrap()
            .clone();
        other.rel_path = PathBuf::from("other.tif");
        other.review.training = None;
        for series in other.series.values_mut() {
            series.objects.truncate(1);
        }
        project
            .images
            .list
            .insert(PathBuf::from("other.tif"), other);
        project
    }

    struct Dialog {
        ui: AppWindow,
        ui_state: Arc<UiState>,
        controller: Arc<AiLearningController>,
    }

    fn opened(project: evanalyzer_app::project::ProjectWithRuntime) -> Dialog {
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, project);
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        ui.global::<ChannelState>()
            .set_channels(ModelRc::new(VecModel::from(vec![crate::ChannelInfo {
                name: "DAPI".into(),
                active: true,
                idx: 0,
                color: slint::Color::from_rgb_u8(0, 0, 255),
                emission_wave_length: 461.0,
                wavelength_overridden: false,
            }])));
        ui.global::<AiLearningState>().invoke_open_requested();
        drain_ui_queue();
        Dialog {
            ui,
            ui_state,
            controller,
        }
    }

    impl Dialog {
        fn state(&self) -> AiLearningState<'_> {
            self.ui.global::<AiLearningState>()
        }

        fn train(&self) {
            let s = self.state();
            s.invoke_train_clicked(s.get_settings(), s.get_class_selection());
            drain_ui_queue();
        }
    }

    #[test]
    fn opening_the_dialog_fills_it_from_the_project() {
        let d = opened(labeled_project());
        let s = d.state();
        assert_eq!(
            d.ui.global::<GlobalAppState>().get_active_dialog(),
            DialogType::AiLearning
        );
        let names: Vec<String> = s.get_class_names().iter().map(|n| n.to_string()).collect();
        assert!(names.contains(&"Cell".to_string()) && names.contains(&"Nucleus".to_string()));
        assert_eq!(s.get_channel_names().row_count(), 1);
        // The feature tables: the one channel, read by the pixel classifier;
        // the brightness table has a column for it.
        let chips: Vec<MultiSelectItem> = s.get_pixel_channels().iter().collect();
        assert_eq!(chips.len(), 1);
        assert!(chips[0].selected);
        assert_eq!(s.get_feature_grid().row_count(), PIXEL_FEATURES.len());
        assert_eq!(s.get_pixel_preset(), 1, "recommended");
        assert_eq!(s.get_feature_count(), "10 per pixel");
        assert_eq!(s.get_shape_metrics().row_count(), SHAPE_METRICS.len());
        assert!(
            s.get_brightness_rows()
                .iter()
                .all(|r| r.cells.row_count() == 1)
        );
        // The open image is marked for training, the other one not.
        assert_eq!(s.get_images_summary(), "Marked · 1 image");
        assert_eq!(s.get_training_objects().row_count(), 6);
        // Classes with labeled objects start checked.
        let selected: Vec<String> = s
            .get_class_selection()
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.name.to_string())
            .collect();
        assert_eq!(selected, ["Cell", "Nucleus"]);
        assert_eq!(s.get_training_status(), "");
    }

    /// "Only this image" names the image looked at - after switching to
    /// another one too (the list signals a project change).
    #[test]
    fn only_this_image_follows_the_image_looked_at() {
        let d = opened(labeled_project());
        let s = d.state();
        s.set_only_this_image(true);
        s.invoke_images_choice_changed();
        drain_ui_queue();
        assert_eq!(s.get_images_text(), "Only img.tif – whatever is marked.");
        let other = {
            let project = d.ui_state.get_project();
            project
                .images
                .root
                .clone()
                .unwrap_or_default()
                .join("other.tif")
        };
        d.ui_state
            .get_project_runtime_write()
            .set_current_image_path(&other);
        s.invoke_project_changed();
        drain_ui_queue();
        assert_eq!(s.get_images_text(), "Only other.tif – whatever is marked.");
    }

    /// Marking another image for training adds its objects; "Only this
    /// image" takes them out again.
    #[test]
    fn marking_another_image_adds_its_objects() {
        let d = opened(labeled_project());
        let mark = |role| {
            d.ui_state
                .get_project_write()
                .images
                .list
                .get_mut(std::path::Path::new("other.tif"))
                .unwrap()
                .review
                .training = role;
        };
        mark(Some(TrainingRole::Training));
        d.state().invoke_images_choice_changed();
        drain_ui_queue();
        assert_eq!(d.state().get_training_objects().row_count(), 7);
        assert_eq!(d.state().get_images_summary(), "Marked · 2 images");
        d.state().set_only_this_image(true);
        d.state().invoke_images_choice_changed();
        drain_ui_queue();
        assert_eq!(d.state().get_training_objects().row_count(), 6);
        assert_eq!(
            d.state().get_images_summary(),
            "Marked · 2 images",
            "the marked ones, whatever is picked"
        );
        d.state().set_only_this_image(false);
        mark(None);
        d.state().invoke_images_choice_changed();
        drain_ui_queue();
        assert_eq!(d.state().get_training_objects().row_count(), 6);
    }

    /// An object drawn while the dialog is open: the training objects and
    /// the class counts follow at once (the user's class ticks stay).
    #[test]
    fn an_object_drawn_while_open_shows_up_in_the_dialog() {
        let d = opened(labeled_project());
        let s = d.state();
        assert_eq!(s.get_training_objects().row_count(), 6);
        // The user unticks "Nucleus" (only "Cell" left).
        let rows: Vec<ClassSelectionRowSlint> = s
            .get_class_selection()
            .iter()
            .map(|mut r| {
                r.selected = r.name == "Cell";
                r
            })
            .collect();
        s.set_class_selection(ModelRc::new(VecModel::from(rows)));
        let count = |s: &AiLearningState<'_>, name: &str| {
            s.get_class_selection()
                .iter()
                .find(|r| r.name == name)
                .unwrap()
                .count
        };
        let cells = count(&s, "Cell");

        d.ui_state
            .get_project_write()
            .add_object(&ObjectMetricSettings {
                id: ObjectId(100),
                area: 12,
                object_class: [CELL].into(),
                ..Default::default()
            });
        // What every object edit does: the class counts are refreshed.
        s.invoke_project_changed();
        drain_ui_queue();

        assert_eq!(s.get_training_objects().row_count(), 7);
        assert_eq!(count(&s, "Cell"), cells + 1);
        let selected: Vec<String> = s
            .get_class_selection()
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.name.to_string())
            .collect();
        assert_eq!(selected, ["Cell"], "the user's ticks stay");
    }

    /// Opened before the image's channels were known: the channels and the
    /// brightness columns appear once they are - and what the user ticked
    /// stays.
    #[test]
    fn channels_arriving_while_open_fill_the_feature_tables() {
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, labeled_project());
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        let s = ui.global::<AiLearningState>();
        s.invoke_open_requested();
        drain_ui_queue();
        assert_eq!(s.get_pixel_channels().row_count(), 0);
        assert!(
            s.get_brightness_rows()
                .iter()
                .all(|r| r.cells.row_count() == 0)
        );

        let channel = |name: &str, idx: i32| crate::ChannelInfo {
            name: name.into(),
            active: true,
            idx,
            color: slint::Color::from_rgb_u8(0, 0, 255),
            emission_wave_length: 461.0,
            wavelength_overridden: false,
        };
        ui.global::<ChannelState>()
            .set_channels(ModelRc::new(VecModel::from(vec![channel("DAPI", 0)])));
        s.invoke_project_changed();
        drain_ui_queue();
        assert_eq!(s.get_pixel_channels().row_count(), 1);
        // The user ticks Sum for DAPI.
        s.invoke_toggle_brightness_cell(6, 0);
        drain_ui_queue();
        assert!(
            s.get_brightness_rows()
                .row_data(6)
                .unwrap()
                .cells
                .row_data(0)
                .unwrap()
        );

        ui.global::<ChannelState>()
            .set_channels(ModelRc::new(VecModel::from(vec![
                channel("DAPI", 0),
                channel("FITC", 1),
            ])));
        s.invoke_project_changed();
        drain_ui_queue();
        let chips: Vec<MultiSelectItem> = s.get_pixel_channels().iter().collect();
        assert_eq!(chips.len(), 2);
        assert!(
            chips[0].selected && !chips[1].selected,
            "the user's channel stays"
        );
        let sum: Vec<bool> = s
            .get_brightness_rows()
            .row_data(6)
            .unwrap()
            .cells
            .iter()
            .collect();
        assert_eq!(
            sum,
            [true, true],
            "a new channel gets the first channel's ticks"
        );
    }

    /// Clicks in the pixel table change the features; a preset puts them
    /// back; the count follows the channels.
    #[test]
    fn the_pixel_table_follows_clicks_presets_and_channels() {
        let d = opened(labeled_project());
        let s = d.state();
        s.invoke_toggle_feature_cell(2, 0); // Gaussian gradient · 1 px off
        drain_ui_queue();
        assert_eq!(s.get_feature_count(), "9 per pixel");
        assert_eq!(s.get_pixel_preset(), -1, "edited: no preset");
        // Custom: one change from Recommended, the cell in blue.
        assert_eq!(s.get_pixel_base_preset(), 1);
        assert_eq!(s.get_pixel_changes(), 1);
        let edges = s.get_feature_grid().row_data(2).unwrap();
        assert!(edges.changed.row_data(0).unwrap(), "1 px edges unticked");
        assert!(!edges.changed.row_data(2).unwrap());
        let chips: Vec<String> = s
            .get_pixel_chips()
            .iter()
            .flat_map(|row| row.chips.iter().collect::<Vec<_>>())
            .map(|c| format!("{} {}", c.name, c.detail).trim().to_string())
            .collect();
        assert!(chips.contains(&"Edges 4".to_string()), "{chips:?}");
        s.invoke_set_feature_option(6, 2); // Rank filter: min
        s.invoke_add_feature_size("3".into());
        drain_ui_queue();
        assert_eq!(s.get_feature_sizes().row_count(), 6);
        assert_eq!(s.get_feature_grid().row_data(6).unwrap().option, 2);
        assert_eq!(
            s.get_pixel_changes(),
            2,
            "the option too, not the empty size"
        );
        s.invoke_apply_pixel_preset(2);
        drain_ui_queue();
        assert_eq!(s.get_pixel_preset(), 2);
        assert_eq!(
            (s.get_pixel_base_preset(), s.get_pixel_changes()),
            (2, 0),
            "reset to All"
        );
        assert_eq!(s.get_feature_count(), "31 per pixel");
        s.invoke_toggle_pixel_channel(0);
        drain_ui_queue();
        assert_eq!(s.get_feature_count(), "0 per pixel");
    }

    /// The object presets: "Recommended" ticks mean, median and std dev for
    /// every channel and is shown as chosen.
    #[test]
    fn the_object_presets_tick_their_features() {
        let d = opened(labeled_project());
        let s = d.state();
        let mut settings = s.get_settings();
        settings.mode = 1;
        s.set_settings(settings);
        s.invoke_class_selection_changed();
        drain_ui_queue();
        // Opening: Recommended, with the channel that arrived after it.
        assert_eq!(s.get_object_preset(), 1);
        assert_eq!(s.get_feature_count(), "10 per object");
        s.invoke_apply_object_preset(0);
        drain_ui_queue();
        assert_eq!(s.get_object_preset(), 0);
        s.invoke_apply_object_preset(1);
        drain_ui_queue();
        assert_eq!(s.get_object_preset(), 1);
        let mean: Vec<bool> = s
            .get_brightness_rows()
            .row_data(0)
            .unwrap()
            .cells
            .iter()
            .collect();
        assert_eq!(mean, [true]);
        assert_eq!(s.get_feature_count(), "10 per object");
        // The Custom tables' heads: 7 shape metrics, 3 statistics × 1 channel.
        assert_eq!(s.get_shape_count(), "7 of 14");
        assert_eq!(s.get_brightness_count(), "3 values");
        s.invoke_apply_object_preset(0);
        drain_ui_queue();
        assert_eq!(s.get_brightness_count(), "0 values");
    }

    /// The channels get other names (another image): none of the chosen
    /// ones is there any more - the channel shown is read, never none.
    #[test]
    fn renamed_channels_still_leave_one_to_read() {
        let d = opened(labeled_project());
        let s = d.state();
        let channel = |name: &str, idx: i32| crate::ChannelInfo {
            name: name.into(),
            active: true,
            idx,
            color: slint::Color::from_rgb_u8(0, 0, 255),
            emission_wave_length: 461.0,
            wavelength_overridden: false,
        };
        d.ui.global::<ChannelState>()
            .set_channels(ModelRc::new(VecModel::from(vec![
                channel("Channel 0", 0),
                channel("Channel 1", 1),
            ])));
        s.invoke_project_changed();
        drain_ui_queue();
        let chips: Vec<MultiSelectItem> = s.get_pixel_channels().iter().collect();
        assert_eq!(chips.iter().filter(|c| c.selected).count(), 1, "{chips:?}");
        assert_eq!(s.get_feature_count(), "10 per pixel");
    }

    #[test]
    fn the_channels_dropdown_names_few_channels_and_counts_many() {
        let items = |on: &[bool]| -> Vec<MultiSelectItem> {
            on.iter()
                .enumerate()
                .map(|(i, on)| channel_item(i, &format!("C{i}"), None, *on))
                .collect()
        };
        assert_eq!(channels_text(&items(&[false, false])), "No channel");
        assert_eq!(channels_text(&items(&[true, false, true])), "C0, C2");
        assert_eq!(
            channels_text(&items(&[true, true, true, false])),
            "3 of 4 channels"
        );
        assert_eq!(channels_text(&items(&[true, true, true])), "All 3 channels");
        assert_eq!(
            items(&[false, true])[1].key,
            "1",
            "the index for the toggle"
        );
    }

    #[test]
    fn areas_far_from_their_class_are_unusual() {
        let row = |class: i32, area: i32| TrainingObjectRowSlint {
            assigned_class_index: class,
            area,
            ..Default::default()
        };
        let mut rows: Vec<TrainingObjectRowSlint> = [400, 410, 390, 420, 405, 1904]
            .iter()
            .map(|a| row(1, *a))
            .collect();
        // Too few of class 2 to judge.
        rows.extend([row(2, 10), row(2, 5000)]);
        mark_unusual_areas(&mut rows);
        let unusual: Vec<i32> = rows.iter().filter(|r| r.unusual).map(|r| r.area).collect();
        assert_eq!(unusual, [1904]);
    }

    #[test]
    fn the_chips_wrap_into_rows_that_fit_the_section() {
        let chip = |name: &str, detail: &str| (name.to_string(), detail.to_string());
        assert_eq!(chip_rows(&[]), Vec::<usize>::new());
        assert_eq!(
            chip_rows(&[chip("Raw", ""), chip("Blur", "1 4 16")]),
            [0, 0]
        );
        let long: Vec<_> = (0..8).map(|_| chip("Texture", "1 2 4 8 16")).collect();
        let rows = chip_rows(&long);
        assert!(rows.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1));
        assert!(
            *rows.last().unwrap() > 0,
            "eight wide chips need more than one row"
        );
    }

    #[test]
    fn the_footer_and_the_class_list_say_whether_it_can_train() {
        let row = |name: &str, count: i32, selected: bool| ClassSelectionRowSlint {
            class_index: 0,
            name: name.into(),
            selected,
            color: Default::default(),
            count,
            pixels: count * 100,
        };
        // Nothing drawn: the list shows how to start.
        let ready = readiness(&[row("Bg", 0, true), row("Nucleus", 0, true)], true, 0);
        assert_eq!(ready.tone, 0);
        assert_eq!(ready.count, "nothing drawn yet");
        assert_eq!(
            ready.text,
            "Not ready – draw examples of at least 2 classes."
        );
        assert!(!ready.problem);
        assert!(ready.empty);
        // A ticked class without examples (HPx7): red count, a note.
        let ready = readiness(&[row("Bg", 4, true), row("Nucleus", 0, true)], true, 0);
        assert_eq!(ready.tone, 0);
        assert!(ready.problem);
        assert_eq!(ready.count, "1 class with examples");
        assert_eq!(
            ready.text,
            "Not ready – a classifier needs 2 classes with examples."
        );
        assert!(
            ready
                .note
                .starts_with("Nucleus is ticked but has no marked pixels.")
        );
        // Two with examples and one ticked without: still not ready.
        let ready = readiness(
            &[
                row("Bg", 4, true),
                row("Nucleus", 4, true),
                row("Cyto", 0, true),
            ],
            true,
            0,
        );
        assert_eq!(ready.tone, 0);
        assert_eq!(ready.count, "2 of 3 classes with examples");
        // Only one class at all.
        let ready = readiness(&[row("Bg", 4, true), row("Nucleus", 4, false)], false, 0);
        assert!(ready.note.starts_with("Give objects of a second class"));
        // Ready, in pixels or objects.
        let ready = readiness(&[row("Bg", 9, true), row("Nucleus", 6, true)], true, 0);
        assert_eq!((ready.tone, ready.problem), (2, false));
        assert_eq!(ready.count, "2 classes · 1500 px");
        assert_eq!(ready.text, "Ready – 2 classes, 1500 marked pixels.");
        let ready = readiness(&[row("Live", 9, true), row("Dead", 6, true)], false, 0);
        assert_eq!(ready.text, "Ready – 2 classes, 15 objects.");
        // Warnings: an MLP on few, uneven classes, few objects of a class.
        let ready = readiness(&[row("Bg", 9, true), row("Nucleus", 6, true)], true, 2);
        assert_eq!(ready.tone, 1);
        assert!(
            ready.text.contains("an MLP on 1500 pixels"),
            "{}",
            ready.text
        );
        let ready = readiness(&[row("Live", 40, true), row("Dead", 10, true)], false, 0);
        assert_eq!(ready.tone, 1);
        assert!(
            ready
                .text
                .starts_with("Ready – Dead has 4× fewer examples than Live"),
            "{}",
            ready.text
        );
        let ready = readiness(&[row("Live", 9, true), row("Dead", 3, true)], false, 0);
        assert_eq!(ready.tone, 1);
        assert!(
            ready.text.starts_with("Ready – Dead has 3 examples"),
            "{}",
            ready.text
        );
    }

    /// While the dialog is closed, changes don't touch its lists.
    #[test]
    fn a_closed_dialog_is_not_refreshed() {
        let d = opened(labeled_project());
        d.ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);
        d.ui_state
            .get_project_write()
            .add_object(&ObjectMetricSettings {
                id: ObjectId(100),
                object_class: [CELL].into(),
                ..Default::default()
            });
        d.state().invoke_project_changed();
        drain_ui_queue();
        assert_eq!(d.state().get_training_objects().row_count(), 6);
    }

    #[test]
    fn reopening_during_training_keeps_the_progress_banner() {
        let d = opened(labeled_project());
        d.state().set_training_in_progress(true);
        d.state().set_training_status("Fitting model...".into());
        d.state().invoke_open_requested();
        drain_ui_queue();
        assert_eq!(d.state().get_training_status(), "Fitting model...");
    }

    #[test]
    fn training_needs_a_model_name_and_a_saved_project() {
        let d = opened(labeled_project());
        let mut settings = d.state().get_settings();
        settings.model_name = "  ".into();
        d.state().set_settings(settings);
        d.train();
        assert!(d.state().get_training_status().contains("model name"));
        assert!(d.state().get_training_status_is_error());

        let mut settings = d.state().get_settings();
        settings.model_name = "m".into();
        d.state().set_settings(settings);
        d.train();
        assert!(d.state().get_training_status().contains("Save the project"));
    }

    fn set_up_object_training(d: &Dialog, dir: &std::path::Path) {
        d.ui_state.get_project_write().tmp_settings.current_project =
            Some(dir.join("study.evaproj"));
        let s = d.state();
        let mut settings = s.get_settings();
        settings.model_name = "cells".into();
        settings.mode = 1;
        settings.algorithm = 0;
        settings.rf_n_trees = 5;
        s.set_settings(settings);
        // Area only.
        let mut f = d.controller.features.lock().unwrap();
        f.object.shape = SHAPE_METRICS
            .iter()
            .map(|(name, _)| *name == "Area")
            .collect();
        for row in &mut f.object.brightness {
            row.fill(false);
        }
    }

    #[test]
    fn training_an_object_classifier_saves_it_and_it_can_be_loaded_back() {
        let d = opened(labeled_project());
        let dir = tempfile::tempdir().unwrap();
        set_up_object_training(&d, dir.path());
        d.train();
        let s = d.state();
        drain_ui_queue();
        // The result card (D2): trained, saved, Add to pipeline offered.
        assert_eq!(s.get_run_phase(), 2, "{}", s.get_fail_details());
        assert_eq!(s.get_result_title(), "cells is trained");
        assert!(
            s.get_result_subtitle()
                .starts_with("random forest · 5 trees"),
            "{}",
            s.get_result_subtitle()
        );
        assert!(s.get_result_file().ends_with(&format!(
            "cells.{}",
            evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS
        )));
        assert!(s.get_can_add_to_pipeline(), "no step uses it yet");
        assert!(!s.get_training_in_progress());
        let model = dir.path().join("models").join(format!(
            "cells.{}",
            evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS
        ));
        assert!(model.exists(), "{model:?}");

        // Load it back: settings repopulate from the file.
        let mut settings = s.get_settings();
        settings.mode = 0;
        settings.model_name = "".into();
        s.set_settings(settings);
        s.invoke_apply_object_preset(2); // everything ticked
        drain_ui_queue();
        s.invoke_browse_existing_model_clicked();
        choose_file(&d.ui, &model);
        let settings = s.get_settings();
        assert_eq!(settings.mode, 1);
        assert_eq!(settings.model_name, "cells", "falls back to the file name");
        assert_eq!(settings.loaded_model_path, model.to_string_lossy().as_ref());
        assert_eq!(
            s.get_loaded_model_name(),
            format!("cells.{}", evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS).as_str()
        );
        assert!(
            s.get_loaded_model_summary().starts_with("5 trees · "),
            "{}",
            s.get_loaded_model_summary()
        );
        assert_eq!(s.get_training_status(), "", "the card shows the file");
        // The name is the file's: training would replace it (checked off
        // the UI thread).
        drain_ui_queue();
        assert!(
            s.get_name_warning().starts_with("Replaces cells."),
            "{}",
            s.get_name_warning()
        );
        drain_ui_queue();
        // Back to what the model has: Area only.
        let shape: Vec<ToggleRowSlint> = s.get_shape_metrics().iter().collect();
        assert!(shape[0].selected, "Area");
        assert!(shape[1..].iter().all(|m| !m.selected));
        assert!(
            s.get_brightness_rows()
                .iter()
                .all(|r| r.cells.iter().all(|on| !on))
        );
    }

    /// After training, a model no step applies yet: "Add to pipeline" adds
    /// a pipeline with an AI object classifier step on that model - one
    /// undo step - and the offer goes away.
    #[test]
    fn add_to_pipeline_adds_a_pipeline_applying_the_trained_model() {
        let d = opened(labeled_project());
        let dir = tempfile::tempdir().unwrap();
        set_up_object_training(&d, dir.path());
        d.train();
        let s = d.state();
        drain_ui_queue();
        assert!(s.get_can_add_to_pipeline(), "{}", s.get_training_status());
        let before = d.ui_state.get_project().settings.pipelines.len();

        s.invoke_add_to_pipeline_clicked();
        drain_ui_queue();
        let project = d.ui_state.get_project();
        let pipelines = &project.settings.pipelines;
        assert_eq!(pipelines.len(), before + 1);
        let added = pipelines.last().unwrap();
        assert_eq!(added.name, "AI · cells");
        use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
        let Some(PipelineCommand::AiObjectClassifier(step)) = added.steps[0].command() else {
            panic!("an object classifier step")
        };
        assert!(step.model_path.ends_with(format!(
            "cells.{}",
            evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS
        )));
        assert!(evanalyzer_app::ai::learning::model_is_used(
            &project.settings,
            &step.model_path
        ));
        drop(project);
        assert!(!s.get_can_add_to_pipeline());
        assert!(
            s.get_training_status()
                .starts_with("Added the pipeline 'AI · cells'")
        );
    }

    /// On the Deep-Learning tab "Add to pipeline" adds the network last
    /// trained as an AI SpotNet step, with its class and reference channel.
    #[test]
    fn add_to_pipeline_on_the_deep_learning_tab_adds_a_spotnet_pipeline() {
        let d = opened(labeled_project());
        let s = d.state();
        let mut settings = s.get_settings();
        settings.mode = 2;
        s.set_settings(settings);
        *d.controller.last_network.lock().unwrap() = Some(deep_learning::TrainedSpotNet {
            model: PathBuf::from("/study/models/spots.safetensors"),
            sets: vec![deep_learning::TrainedSet {
                spot_class: ObjectClass::Global(2),
                spot_channel: 1,
                reference_channel: Some(0),
                label: "Spots · CY5".into(),
            }],
        });
        let before = d.ui_state.get_project().settings.pipelines.len();

        s.invoke_add_to_pipeline_clicked();
        drain_ui_queue();
        let project = d.ui_state.get_project();
        let pipelines = &project.settings.pipelines;
        assert_eq!(pipelines.len(), before + 1);
        let added = pipelines.last().unwrap();
        assert_eq!(added.name, "AI · spots");
        use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
        let Some(PipelineCommand::Spotnet(step)) = added.steps[0].command() else {
            panic!("a SpotNet step")
        };
        assert_eq!(
            step.model_path,
            PathBuf::from("/study/models/spots.safetensors")
        );
        drop(project);
        assert!(
            s.get_training_status()
                .starts_with("Added the pipeline 'AI · spots'")
        );
    }

    /// A network of two sets: one pipeline per set (a pipeline reads one
    /// channel), each named after its set.
    #[test]
    fn add_to_pipeline_adds_one_pipeline_per_set() {
        let d = opened(labeled_project());
        let s = d.state();
        let mut settings = s.get_settings();
        settings.mode = 2;
        s.set_settings(settings);
        let set = |class, channel, label: &str| deep_learning::TrainedSet {
            spot_class: ObjectClass::Global(class),
            spot_channel: channel,
            reference_channel: None,
            label: label.into(),
        };
        *d.controller.last_network.lock().unwrap() = Some(deep_learning::TrainedSpotNet {
            model: PathBuf::from("/study/models/spots.safetensors"),
            sets: vec![set(2, 0, "Spots CY5 · CY5"), set(3, 1, "Spots FITC · FITC")],
        });
        let before = d.ui_state.get_project().settings.pipelines.len();

        s.invoke_add_to_pipeline_clicked();
        drain_ui_queue();
        let project = d.ui_state.get_project();
        let pipelines = &project.settings.pipelines;
        assert_eq!(pipelines.len(), before + 2);
        let added: Vec<(&str, evanalyzer_cfg::core_types::ImageAddress)> = pipelines[before..]
            .iter()
            .map(|p| (p.name.as_str(), p.image_source))
            .collect();
        use evanalyzer_cfg::core_types::ImageAddress;
        assert_eq!(
            added,
            [
                ("AI · spots · Spots CY5 · CY5", ImageAddress::Channel(0)),
                ("AI · spots · Spots FITC · FITC", ImageAddress::Channel(1)),
            ]
        );
    }

    /// "Add set" adds a row on the next channel, the remove button takes
    /// one away but never the last; each row counts its own class.
    #[test]
    fn sets_are_added_counted_and_removed() {
        let d = opened(labeled_project());
        let s = d.state();
        let mut settings = s.get_settings();
        settings.mode = 2;
        s.set_settings(settings);
        assert_eq!(s.get_dl_sets().row_count(), 1);
        s.invoke_dl_add_set();
        drain_ui_queue();
        let sets = s.get_dl_sets();
        assert_eq!(sets.row_count(), 2);
        let mut nucleus = sets.row_data(0).unwrap();
        nucleus.class = 2; // Nucleus: 3 spots
        sets.set_row_data(0, nucleus);
        let mut cell = sets.row_data(1).unwrap();
        cell.class = 1; // Cell
        sets.set_row_data(1, cell);
        s.invoke_dl_changed();
        drain_ui_queue();
        let sets = s.get_dl_sets();
        assert_eq!(sets.row_data(0).unwrap().count, "3");
        assert!(
            s.get_learn_count().starts_with("2 sets"),
            "{}",
            s.get_learn_count()
        );
        assert!(
            s.get_dl_objects_text()
                .contains("All sets train one model together"),
            "{}",
            s.get_dl_objects_text()
        );
        s.invoke_dl_remove_set(0);
        drain_ui_queue();
        assert_eq!(s.get_dl_sets().row_count(), 1);
        assert_eq!(
            s.get_dl_sets().row_data(0).unwrap().class,
            1,
            "the second stays"
        );
        s.invoke_dl_remove_set(0);
        drain_ui_queue();
        assert_eq!(s.get_dl_sets().row_count(), 1, "never the last");
    }

    /// The Deep-Learning tab counts only the images marked for training,
    /// and warns about one without spots.
    #[test]
    fn the_deep_learning_tab_counts_the_marked_images() {
        let d = opened(labeled_project());
        let s = d.state();
        let mut settings = s.get_settings();
        settings.mode = 2;
        s.set_settings(settings);
        let mut dl = s.get_dl();
        dl.area_class = -1;
        s.set_dl(dl);
        let sets = s.get_dl_sets();
        let mut row = sets.row_data(0).unwrap();
        row.class = 2; // Nucleus (after Background, Cell)
        sets.set_row_data(0, row);
        s.invoke_dl_changed();
        drain_ui_queue();
        assert!(
            s.get_dl_objects_text().starts_with("3 spots on 1 image"),
            "{}",
            s.get_dl_objects_text()
        );
        assert_eq!(s.get_dl_sets().row_data(0).unwrap().count, "3");
        assert_eq!(s.get_learn_count(), "1 set · 3 spots");
        assert_eq!(s.get_images_warning(), "");

        // The other image (one Cell, no Nucleus) marked too: no spots on it.
        d.ui_state
            .get_project_write()
            .images
            .list
            .get_mut(std::path::Path::new("other.tif"))
            .unwrap()
            .review
            .training = Some(TrainingRole::Training);
        s.invoke_images_choice_changed();
        drain_ui_queue();
        assert!(
            s.get_images_warning()
                .starts_with("1 training image without spots"),
            "{}",
            s.get_images_warning()
        );

        // Nothing marked: nothing to learn from.
        for image in d.ui_state.get_project_write().images.list.values_mut() {
            image.review.training = None;
        }
        s.invoke_images_choice_changed();
        drain_ui_queue();
        assert_eq!(
            s.get_readiness_text(),
            "Not ready – no image to learn from: mark images for training."
        );
        assert_eq!(s.get_images_summary(), "Marked");
    }

    // -- training a network, on a backend that plays a script ---------------

    use evanalyzer_app::backend::{Backend, SystemInfo};
    use evanalyzer_app::training::{
        NetworkTrainingRequest, RunningTraining, StartTrainingError, TrainedArtifact,
        TrainedNetworkModel, TrainingItems,
    };
    use evanalyzer_cfg::core_types::{HeldBackCount, InternalErrors, NetworkCheck, TrainingStats};
    use std::sync::Mutex;

    /// How a scripted training goes: its events, then its end.
    struct Script {
        events: Vec<TrainingProgressEvent>,
        /// The events' channel stays open until this handle is used.
        until: Until,
        result: Result<Vec<u8>, InternalErrors>,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Until {
        Done,
        Stopped,
        Cancelled,
    }

    /// A server whose network trainings play [`Script`]s and which records
    /// what was asked for; the rest is a local backend.
    struct TrainingServer {
        local: evanalyzer_app::backend::local::LocalBackend,
        scripts: Mutex<std::collections::VecDeque<Script>>,
        requests: Mutex<Vec<NetworkTrainingRequest>>,
    }

    impl Backend for TrainingServer {
        fn start_network_training(
            &self,
            request: NetworkTrainingRequest,
        ) -> Result<RunningTraining<TrainedNetworkModel>, StartTrainingError> {
            self.requests.lock().unwrap().push(request);
            let script = self
                .scripts
                .lock()
                .unwrap()
                .pop_front()
                .ok_or(StartTrainingError::NoTrainingData)?;
            let (tx, rx) = std::sync::mpsc::channel();
            for event in script.events {
                tx.send(event).unwrap();
            }
            let open = Arc::new(Mutex::new(Some(tx)));
            let ends_on = |handle: Until| {
                let open = Arc::clone(&open);
                let ends = script.until == handle;
                CancelHandle::with_callback(move || {
                    if ends {
                        open.lock().unwrap().take();
                    }
                })
            };
            let (cancel, stop) = (ends_on(Until::Cancelled), ends_on(Until::Stopped));
            if script.until == Until::Done {
                open.lock().unwrap().take();
            }
            Ok(RunningTraining::from_parts(
                rx,
                cancel,
                TrainingItems::Images(1),
                Box::new(move || {
                    script
                        .result
                        .and_then(|bytes: Vec<u8>| TrainedNetworkModel::from_bytes(&bytes))
                }),
            )
            .with_stop(stop))
        }
        fn is_remote(&self) -> bool {
            true
        }
        fn start_analysis(
            &self,
            req: evanalyzer_app::jobs::AnalysisRequest,
        ) -> Result<evanalyzer_app::jobs::RunningJob, InternalErrors> {
            self.local.start_analysis(req)
        }
        fn start_preview(
            &self,
            req: evanalyzer_app::jobs::PreviewRequest,
        ) -> Result<evanalyzer_app::jobs::RunningJob, evanalyzer_app::jobs::StartPreviewError>
        {
            self.local.start_preview(req)
        }
        fn start_training(
            &self,
            req: TrainingRequest,
        ) -> Result<RunningTraining, StartTrainingError> {
            self.local.start_training(req)
        }
        fn open_image(
            &self,
            path: &std::path::Path,
        ) -> Result<Arc<dyn evanalyzer_app::images::ImageSource>, InternalErrors> {
            self.local.open_image(path)
        }
        fn open_results(
            &self,
            path: &std::path::Path,
        ) -> Result<Arc<dyn evanalyzer_app::results::ResultsSource>, InternalErrors> {
            self.local.open_results(path)
        }
        fn read_image_meta(
            &self,
            path: &std::path::Path,
        ) -> Result<evanalyzer_app::images::ImageMeta, InternalErrors> {
            self.local.read_image_meta(path)
        }
        fn template_folders(
            &self,
        ) -> Result<evanalyzer_app::templates::TemplateFolders, InternalErrors> {
            self.local.template_folders()
        }
        fn files(&self) -> &dyn evanalyzer_app::files::FileSystem {
            self.local.files()
        }
        fn description(&self) -> String {
            "scripted server".into()
        }
        fn system_info(&self) -> Result<SystemInfo, InternalErrors> {
            Err(InternalErrors::Internal("not asked".into()))
        }
        fn image_formats(&self) -> Vec<String> {
            self.local.image_formats()
        }
        fn load_app_settings(&self) -> Result<evanalyzer_app::user::AppSettings, InternalErrors> {
            Ok(Default::default())
        }
        fn save_app_settings(
            &self,
            _: &evanalyzer_app::user::AppSettings,
        ) -> Result<(), InternalErrors> {
            Ok(())
        }
        fn load_script_trust(&self) -> Result<evanalyzer_app::user::ScriptTrust, InternalErrors> {
            Ok(Default::default())
        }
        fn save_script_trust(
            &self,
            _: &evanalyzer_app::user::ScriptTrust,
        ) -> Result<(), InternalErrors> {
            Ok(())
        }
    }

    /// The Deep-Learning tab of a saved project in `dir`, finding the
    /// nuclei on the marked image; its trainings play `scripts`.
    fn network_dialog(
        dir: &std::path::Path,
        scripts: Vec<Script>,
    ) -> (Dialog, Arc<TrainingServer>) {
        let ui = test_ui_window();
        let server = Arc::new(TrainingServer {
            local: evanalyzer_app::backend::local::LocalBackend::default(),
            scripts: Mutex::new(scripts.into()),
            requests: Mutex::default(),
        });
        let owner = evanalyzer_app::project::ProjectOwner::with_backend(server.clone());
        let ui_state =
            crate::editor::test_support::ui_state_with_window_on(&ui, labeled_project(), owner);
        ui_state.get_project_write().tmp_settings.current_project = Some(dir.join("study.evaproj"));
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        ui.global::<AiLearningState>().invoke_open_requested();
        drain_ui_queue();
        let s = ui.global::<AiLearningState>();
        let mut settings = s.get_settings();
        settings.mode = 2;
        settings.model_name = "spots".into();
        s.set_settings(settings);
        let sets = s.get_dl_sets();
        let mut row = sets.row_data(0).unwrap();
        row.class = 2; // Nucleus (after Background, Cell)
        sets.set_row_data(0, row);
        s.invoke_dl_changed();
        drain_ui_queue();
        let dialog = Dialog {
            ui: ui.clone_strong(),
            ui_state,
            controller,
        };
        (dialog, server)
    }

    fn count(annotated: usize, found: usize, matched: usize) -> HeldBackCount {
        HeldBackCount {
            annotated,
            found,
            matched,
        }
    }

    /// Epoch `n` (from 1) of 4, its check finding `matched` of 10 spots.
    fn epoch(n: usize, matched: usize) -> TrainingProgressEvent {
        let check = count(10, 10, matched);
        TrainingProgressEvent::Epoch {
            epoch: n - 1,
            total_epochs: 4,
            train_loss: 1.0 / n as f32,
            val_loss: Some(1.5 / n as f32),
            held_back: Some(check),
            held_back_sets: vec![check],
        }
    }

    /// Ended after `epochs`, the model of epoch `best` kept.
    fn finished(epochs: usize, best: usize, matched: usize) -> TrainingProgressEvent {
        TrainingProgressEvent::Finished {
            stats: TrainingStats::Network {
                epochs_run: epochs,
                total_epochs: 4,
                final_train_loss: 0.25,
                final_val_loss: Some(0.4),
                check: NetworkCheck::Scored {
                    epoch: best - 1,
                    annotated: 10,
                    found: 10,
                    matched,
                    sets: vec![count(10, 10, matched)],
                },
            },
            check: None,
        }
    }

    /// Trained to the end: the request holds the tab's choices, the model
    /// is saved in the project, the result card shows the best epoch's F1,
    /// and the network can become a pipeline or be trained on.
    #[test]
    fn a_network_is_trained_saved_and_scored() {
        let dir = tempfile::tempdir().unwrap();
        let (d, server) = network_dialog(
            dir.path(),
            vec![Script {
                events: vec![
                    TrainingProgressEvent::Started { total: 1 },
                    epoch(1, 4),
                    epoch(2, 8),
                    epoch(3, 9),
                    epoch(4, 7),
                    finished(4, 3, 9),
                ],
                until: Until::Done,
                result: Ok(b"weights".to_vec()),
            }],
        );
        d.train();
        let s = d.state();
        assert_eq!(s.get_training_status(), "");
        assert_eq!(s.get_run_phase(), 2, "{}", s.get_fail_details());

        let request = server.requests.lock().unwrap()[0].clone();
        assert_eq!(request.settings.sets[0].objects, NUCLEUS);
        let to = request.save_to.expect("where it goes");
        assert_eq!(
            (to.project_dir.as_path(), to.model_name.as_str()),
            (dir.path(), "spots")
        );

        let file = dir.path().join("models/spots.safetensors");
        assert_eq!(std::fs::read(&file).unwrap(), b"weights");
        assert_eq!(s.get_result_file(), file.to_string_lossy().as_ref());
        assert_eq!(s.get_result_title(), "spots is trained");
        assert!(s.get_result_subtitle().starts_with("kept epoch 3 of 4"));
        assert_eq!(s.get_result_score(), "0.90");
        assert_eq!(
            s.get_result_score_text(),
            "F1 on held-back spots · 9 of 10 found, 1 wrongly"
        );
        // The progress as the last epoch left it.
        assert_eq!((s.get_dl_epoch(), s.get_dl_total_epochs()), (4, 4));
        assert_eq!(
            (s.get_dl_found().as_str(), s.get_dl_wrong().as_str()),
            ("7 of 10", "3")
        );
        assert!(!s.get_dl_train_curve().is_empty() && !s.get_dl_held_curve().is_empty());
        assert!(
            s.get_run_eta().contains("best: epoch 3"),
            "{}",
            s.get_run_eta()
        );
        assert!(!s.get_training_in_progress());
        assert!(s.get_name_warning().starts_with("Replaces spots."));
        assert!(s.get_can_add_to_pipeline());
        assert_eq!(s.get_done_toast(), "", "the dialog is open");

        // "Fine-tune" goes on from this file.
        s.invoke_fine_tune_result();
        drain_ui_queue();
        assert_eq!(s.get_run_phase(), 0);
        assert_eq!(s.get_dl().start, 1);
        assert_eq!(s.get_dl().start_file, s.get_result_file());
        assert_eq!(s.get_dl_start_name(), "spots.safetensors");
        // On a server its folder opens in the app's own file browser.
        s.invoke_show_result_file();
        drain_ui_queue();
        assert!(d.ui.global::<crate::FileBrowserState>().get_visible());
    }

    /// "Stop and keep best": offered, the model saved, the card says where
    /// it stopped. The dialog closed meanwhile: a toast.
    #[test]
    fn a_stopped_network_training_keeps_the_best_epoch() {
        let dir = tempfile::tempdir().unwrap();
        let (d, _) = network_dialog(
            dir.path(),
            vec![Script {
                events: vec![epoch(1, 8), epoch(2, 5), finished(2, 1, 8)],
                until: Until::Stopped,
                result: Ok(b"best".to_vec()),
            }],
        );
        let s = d.state();
        s.invoke_train_clicked(s.get_settings(), s.get_class_selection());
        s.invoke_dl_stop_clicked();
        assert!(s.get_dl_stopping());
        d.ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::None);
        drain_ui_queue();
        assert_eq!(s.get_run_phase(), 3);
        assert_eq!(s.get_result_title(), "spots is saved");
        assert!(
            s.get_result_subtitle()
                .starts_with("stopped by you at epoch 2 of 4 · kept epoch 1"),
            "{}",
            s.get_result_subtitle()
        );
        assert_eq!(s.get_done_toast(), "spots trained · F1 0.80");
        assert!(dir.path().join("models/spots.safetensors").is_file());
    }

    /// Cancelled: nothing saved, the setup as it was, and how far it got.
    #[test]
    fn a_cancelled_network_training_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let cancelled = |events| Script {
            events,
            until: Until::Cancelled,
            result: Err(InternalErrors::Cancelled),
        };
        let (d, _) = network_dialog(
            dir.path(),
            vec![cancelled(vec![epoch(1, 8)]), cancelled(vec![])],
        );
        let s = d.state();
        for expected in ["Training cancelled at epoch 1 –", "Training cancelled –"] {
            s.invoke_train_clicked(s.get_settings(), s.get_class_selection());
            s.invoke_cancel_training_clicked();
            drain_ui_queue();
            assert_eq!(s.get_run_phase(), 0);
            assert!(
                s.get_cancel_note().starts_with(expected),
                "{}",
                s.get_cancel_note()
            );
            assert!(!s.get_training_in_progress());
            assert!(!dir.path().join("models").exists());
        }
    }

    /// Out of the GPU's memory: the card offers smaller crops and the CPU -
    /// both start the training again with that changed.
    #[test]
    fn out_of_memory_is_tried_again_with_the_offered_fixes() {
        let dir = tempfile::tempdir().unwrap();
        let out_of_memory = || Script {
            events: vec![],
            until: Until::Done,
            result: Err(InternalErrors::Internal("Out of memory".into())),
        };
        let (d, server) = network_dialog(
            dir.path(),
            vec![out_of_memory(), out_of_memory(), out_of_memory()],
        );
        let s = d.state();
        let mut dl = s.get_dl();
        dl.gpu = true;
        dl.patch_size = 256;
        s.set_dl(dl);
        d.train();
        assert_eq!(s.get_run_phase(), 4);
        assert!(s.get_fail_out_of_memory(), "{}", s.get_fail_details());
        assert!(
            s.get_fail_text().contains("in epoch 1"),
            "{}",
            s.get_fail_text()
        );
        let smaller = s.get_fail_smaller_crops();
        assert!(smaller < 256);

        s.invoke_retry_smaller_crops();
        drain_ui_queue();
        s.invoke_retry_on_cpu();
        drain_ui_queue();
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0].settings.training.patch_size, 256);
        assert_eq!(requests[1].settings.training.patch_size, smaller as usize);
        use evanalyzer_cfg::settings::deep_learning_settings::DeepLearningDevice;
        assert_ne!(requests[1].settings.device, DeepLearningDevice::Cpu);
        assert_eq!(requests[2].settings.device, DeepLearningDevice::Cpu);
        drop(requests);
        s.invoke_back_to_setup();
        assert_eq!(s.get_run_phase(), 0);
    }

    /// Trained, but the model can't be written: the card says both. And a
    /// training that doesn't start says why.
    #[test]
    fn a_network_that_cant_be_saved_or_started_says_why() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the models folder should go.
        std::fs::write(dir.path().join("models"), "x").unwrap();
        let (d, _) = network_dialog(
            dir.path(),
            vec![Script {
                events: vec![finished(4, 3, 9)],
                until: Until::Done,
                result: Ok(b"weights".to_vec()),
            }],
        );
        let s = d.state();
        d.train();
        assert_eq!(s.get_run_phase(), 4);
        let said = format!("{} {}", s.get_fail_text(), s.get_fail_details());
        assert!(said.contains("It trained, but saving failed"), "{said}");
        assert!(!s.get_can_add_to_pipeline());

        d.train();
        assert!(s.get_training_status_is_error());
        assert!(s.get_training_status().starts_with("No training data"));
    }

    /// A network without a name or a saved project isn't trained.
    #[test]
    fn a_network_needs_a_name_and_a_saved_project() {
        let dir = tempfile::tempdir().unwrap();
        let (d, server) = network_dialog(dir.path(), vec![]);
        let s = d.state();
        let mut settings = s.get_settings();
        settings.model_name = " ".into();
        s.set_settings(settings.clone());
        d.train();
        assert!(s.get_training_status().contains("model name"));
        settings.model_name = "spots".into();
        s.set_settings(settings);
        d.ui_state.get_project_write().tmp_settings.current_project = None;
        d.train();
        assert!(s.get_training_status().contains("Save the project"));
        assert!(server.requests.lock().unwrap().is_empty());
    }

    /// A file picked to fine-tune: named and described on the card, the
    /// result under a name of its own.
    #[test]
    fn the_model_to_fine_tune_is_picked_from_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (d, _) = network_dialog(dir.path(), vec![]);
        let path = dir.path().join("old.safetensors");
        std::fs::write(&path, "not a network").unwrap();
        let s = d.state();
        let mut settings = s.get_settings();
        settings.model_name = "".into();
        s.set_settings(settings);
        s.invoke_dl_browse_start_clicked();
        choose_file(&d.ui, &path);
        assert_eq!(s.get_dl().start, 1);
        assert_eq!(s.get_dl().start_file, path.to_string_lossy().as_ref());
        assert_eq!(s.get_dl_start_name(), "old.safetensors");
        assert!(!s.get_dl_start_summary().is_empty(), "why it can't be used");
        assert_eq!(s.get_settings().model_name, "old-v2");
    }

    #[test]
    fn loading_a_broken_model_reports_it() {
        let d = opened(labeled_project());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!(
            "bad.{}",
            evanalyzer_cfg::EVANALYZER_TRAINED_AI_MODELS
        ));
        std::fs::write(&path, "nope").unwrap();
        d.state().invoke_browse_existing_model_clicked();
        choose_file(&d.ui, &path);
        assert!(
            d.state()
                .get_training_status()
                .starts_with("Could not load")
        );
        assert!(d.state().get_training_status_is_error());
    }

    #[test]
    fn training_without_labels_for_the_chosen_classes_fails_with_a_message() {
        let d = opened(labeled_project());
        let dir = tempfile::tempdir().unwrap();
        set_up_object_training(&d, dir.path());
        let none: Vec<ClassSelectionRowSlint> = d
            .state()
            .get_class_selection()
            .iter()
            .map(|mut r| {
                r.selected = false;
                r
            })
            .collect();
        d.state()
            .set_class_selection(ModelRc::new(VecModel::from(none)));
        d.train();
        drain_ui_queue();
        let s = d.state();
        // Refused before it starts, or failed: either way it says why.
        assert!(
            s.get_training_status_is_error()
                || (s.get_run_phase() == 4 && !s.get_fail_details().is_empty()),
            "phase {}",
            s.get_run_phase()
        );
        assert!(!s.get_training_in_progress());
    }

    #[test]
    fn cancel_training_cancels_the_running_job() {
        let d = opened(labeled_project());
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        *d.controller.training_cancel_flag.lock().unwrap() =
            Some(CancelHandle::with_callback(move || {
                flag.store(true, std::sync::atomic::Ordering::SeqCst)
            }));
        d.state().invoke_cancel_training_clicked();
        assert!(cancelled.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn build_ai_learning_settings_maps_the_forest_and_mlp_fields() {
        let project = ProjectSettings::default();
        let mut s = default_settings();
        s.algorithm = 0;
        s.rf_criterion = 1;
        s.rf_max_depth = 0;
        s.rf_max_features = 3;
        let built = build_ai_learning_settings(
            &s,
            Default::default(),
            Vec::new(),
            &Default::default(),
            &project,
        );
        let AiLearningBackendSettings::RandomForest(rf) = built.backend else {
            panic!("forest");
        };
        assert!(matches!(rf.criterion, SplitCriterion::Entropy));
        assert_eq!(rf.max_depth, None, "0 means unlimited");
        assert_eq!(rf.m, Some(3));

        s.algorithm = 2;
        s.mlp_hidden_layers = "8, 4".into();
        for (index, activation) in [
            (1, MlpActivation::Sigmoid),
            (2, MlpActivation::Tanh),
            (0, MlpActivation::Relu),
        ] {
            s.mlp_activation = index;
            s.mlp_epsilon = 0.0;
            let built = build_ai_learning_settings(
                &s,
                Default::default(),
                Vec::new(),
                &Default::default(),
                &project,
            );
            let AiLearningBackendSettings::Mlp(mlp) = built.backend else {
                panic!("mlp");
            };
            assert_eq!(mlp.activation, activation);
            assert_eq!(mlp.hidden_layers, [8, 4]);
            assert_eq!(mlp.epsilon, 1e-5, "invalid epsilon falls back");
            assert!(matches!(
                built.classifier,
                AiLearningClassifierSettings::Pixel { .. }
            ));
        }
    }

    /// The object table's shape switches, a brightness row and a column
    /// toggle all at once; a pixel size column goes (not the last one).
    #[test]
    fn shape_switches_brightness_rows_and_columns_and_sizes_toggle_together() {
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, labeled_project());
        let controller = make_controller_with_ui(ui.as_weak(), ui_state.clone());
        controller.attach_callbacks();
        let s = ui.global::<AiLearningState>();
        let channel = |name: &str, idx: i32| crate::ChannelInfo {
            name: name.into(),
            active: true,
            idx,
            color: slint::Color::from_rgb_u8(0, 0, 255),
            emission_wave_length: 461.0,
            wavelength_overridden: false,
        };
        ui.global::<ChannelState>()
            .set_channels(ModelRc::new(VecModel::from(vec![
                channel("DAPI", 0),
                channel("FITC", 1),
            ])));
        s.invoke_open_requested();
        drain_ui_queue();
        let features = || {
            let f = controller.features.lock().unwrap();
            (f.object.clone(), f.object_preset, f.pixel.sizes.clone())
        };

        let (object, _, _) = features();
        s.invoke_toggle_shape_metric(0);
        drain_ui_queue();
        let (after, preset, _) = features();
        assert_eq!(after.shape[0], !object.shape[0]);
        assert_eq!(preset, None, "edited: no preset chosen");
        // Out of the table: nothing.
        s.invoke_toggle_shape_metric(10_000);
        assert_eq!(features().0.shape, after.shape);

        // A row: all on, then all off.
        s.invoke_toggle_brightness_row(6);
        drain_ui_queue();
        let row = features().0.brightness[6].clone();
        assert!(!row.is_empty());
        let first = row[0];
        assert!(row.iter().all(|on| *on == first));
        s.invoke_toggle_brightness_row(6);
        drain_ui_queue();
        assert!(features().0.brightness[6].iter().all(|on| *on != first));
        s.invoke_toggle_brightness_row(10_000);

        // A column: every row's cell of the channel.
        let dapi: Vec<bool> = features().0.brightness.iter().map(|r| r[0]).collect();
        s.invoke_toggle_brightness_column(1);
        drain_ui_queue();
        let column: Vec<bool> = features().0.brightness.iter().map(|r| r[1]).collect();
        let on = column[0];
        assert!(column.iter().all(|c| *c == on), "{column:?}");
        s.invoke_toggle_brightness_column(1);
        drain_ui_queue();
        assert!(features().0.brightness.iter().all(|r| r[1] != on));
        // The other channel's column is left alone by both clicks.
        assert_eq!(
            features()
                .0
                .brightness
                .iter()
                .map(|r| r[0])
                .collect::<Vec<_>>(),
            dapi
        );

        // Sizes: one goes, the last one stays.
        let sizes = features().2;
        assert!(sizes.len() > 1, "{sizes:?}");
        s.invoke_remove_feature_size(0);
        drain_ui_queue();
        assert_eq!(features().2, sizes[1..]);
        for _ in 0..sizes.len() {
            s.invoke_remove_feature_size(0);
        }
        drain_ui_queue();
        assert_eq!(features().2.len(), 1);
    }
}
