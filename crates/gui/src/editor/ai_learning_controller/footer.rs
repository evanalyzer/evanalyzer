//! # footer
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The training panel's footer and MODEL section, the same in every tab:
//! whether the name in "Save as" would replace a model file, and what the
//! file a classifier was loaded from is (its card).

use super::AiLearningController;
use crate::AiLearningState;
use evanalyzer_app::ai::learning::{model_output_path, network_output_path};
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningBackendSettings, AiLearningClassifierSettings, AiLearningSettings,
};
use log::warn;
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The newest name check asked for: an older one's answer (the file system
/// can be a remote one, slower than typing) is dropped.
static NAME_CHECK: AtomicU64 = AtomicU64::new(0);

/// The file a training with `name` writes: a network's `.safetensors`
/// (Deep-Learning tab), else a classifier's model file. `None` without a
/// name.
fn output_path(project_dir: &Path, network: bool, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(if network {
        network_output_path(project_dir, name)
    } else {
        model_output_path(project_dir, name)
    })
}

/// The footer's warning when `path` exists: training would replace it.
fn replace_warning(path: &Path) -> String {
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("Replaces {file} – rename to keep both.")
}

/// What a saved classifier is, in one line: "50 trees · 2 classes · 10
/// features on DAPI".
pub(super) fn model_file_summary(settings: &AiLearningSettings) -> String {
    let model = match &settings.backend {
        AiLearningBackendSettings::RandomForest(rf) => format!("{} trees", rf.n_trees),
        AiLearningBackendSettings::Knn(knn) => format!("k-NN · k {}", knn.k),
        AiLearningBackendSettings::Mlp(mlp) => {
            let layers: Vec<String> = mlp.hidden_layers.iter().map(|n| n.to_string()).collect();
            format!("MLP · {}", layers.join(", "))
        }
    };
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let (classes, features) = match &settings.classifier {
        AiLearningClassifierSettings::Pixel {
            feature_spec,
            class_labels,
            ..
        } => {
            let per_channel = feature_spec.channels.len().max(1);
            let channels = feature_spec.image_channels.len().max(1);
            let mut features = plural(per_channel * channels, "feature", "features");
            if !feature_spec.image_channel_names.is_empty() {
                features += &format!(" on {}", feature_spec.image_channel_names.join(", "));
            }
            (class_labels.len(), features)
        }
        AiLearningClassifierSettings::Object {
            feature_spec,
            class_labels,
        } => (
            class_labels.len(),
            plural(feature_spec.metrics.len(), "feature", "features"),
        ),
    };
    format!(
        "{model} · {} · {features}",
        plural(classes, "class", "classes")
    )
}

impl AiLearningController {
    pub(super) fn attach_footer_callbacks(self: &Arc<Self>, ui: &crate::AppWindow) {
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_model_name_edited(move |_| {
                manager.refresh_name_warning();
            });
    }

    /// Checks whether the name in "Save as" is an existing model file of
    /// the tab's kind, off the UI thread (the backend's file system can be
    /// a remote one), and says so in the footer.
    pub(super) fn refresh_name_warning(self: &Arc<Self>) {
        // Also called when a training ends, off the UI thread: the window
        // is only reachable on it.
        let manager = self.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            manager.check_name_now();
        }) {
            warn!("Failed to check the model name: {e}");
        }
    }

    /// [`Self::refresh_name_warning`] on the UI thread.
    fn check_name_now(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiLearningState>();
        let settings = state.get_settings();
        let project_dir = self
            .app_state
            .get_project()
            .tmp_settings
            .current_project
            .as_ref()
            .and_then(|p| p.parent().map(PathBuf::from));
        let path = project_dir
            .and_then(|dir| output_path(&dir, settings.mode == 2, settings.model_name.as_str()));
        let Some(path) = path else {
            // No project saved yet, or no name: nothing to replace.
            NAME_CHECK.fetch_add(1, Ordering::Relaxed);
            state.set_name_warning("".into());
            return;
        };
        let check = NAME_CHECK.fetch_add(1, Ordering::Relaxed) + 1;
        let backend = self.app_state.backend();
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::spawn(move || {
            let warning = match backend.files().stat(&path) {
                Ok(Some(entry)) if !entry.is_dir => replace_warning(&path),
                Ok(_) => String::new(),
                Err(e) => {
                    warn!("Could not check '{}': {e}", path.display());
                    String::new()
                }
            };
            if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
                if NAME_CHECK.load(Ordering::Relaxed) != check {
                    return;
                }
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<AiLearningState>()
                        .set_name_warning(warning.into());
                }
            }) {
                warn!("Failed to show the name check: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::ai_learning_object_settings::AiLearningObjectFeatureSettings;
    use evanalyzer_cfg::settings::ai_learning_pixel_settings::AiLearningPixelFeatureSettings;
    use evanalyzer_cfg::settings::ai_learning_settings::{
        ObjectClassLabel, PixelClassLabel, RandomForestSettings,
    };

    #[test]
    fn the_output_path_follows_the_tab_and_needs_a_name() {
        let dir = Path::new("/proj");
        assert_eq!(output_path(dir, false, "  "), None);
        assert_eq!(
            output_path(dir, true, " spots "),
            Some(PathBuf::from("/proj/models/spots.safetensors"))
        );
        assert_eq!(
            output_path(dir, false, "nuclei"),
            Some(model_output_path(dir, "nuclei"))
        );
    }

    #[test]
    fn the_replace_warning_names_the_file() {
        assert_eq!(
            replace_warning(Path::new("/proj/models/nuclei.evamodel")),
            "Replaces nuclei.evamodel – rename to keep both."
        );
    }

    #[test]
    fn a_pixel_model_file_is_summed_up_in_one_line() {
        let settings = AiLearningSettings {
            backend: AiLearningBackendSettings::RandomForest(RandomForestSettings {
                n_trees: 50,
                ..Default::default()
            }),
            classifier: AiLearningClassifierSettings::Pixel {
                feature_spec: AiLearningPixelFeatureSettings {
                    channels: vec![vec![]; 5],
                    image_channels: vec![0, 2],
                    image_channel_names: vec!["DAPI".into(), "CY5".into()],
                },
                input_color: Default::default(),
                class_labels: vec![
                    PixelClassLabel {
                        class: Default::default(),
                        name: "Background".into(),
                    },
                    PixelClassLabel {
                        class: Default::default(),
                        name: "Nucleus".into(),
                    },
                ],
            },
            schema_version: 0,
            meta: Default::default(),
        };
        assert_eq!(
            model_file_summary(&settings),
            "50 trees · 2 classes · 10 features on DAPI, CY5"
        );
    }

    #[test]
    fn an_object_model_file_counts_its_metrics() {
        let settings = AiLearningSettings {
            schema_version: 0,
            meta: Default::default(),
            backend: AiLearningBackendSettings::RandomForest(Default::default()),
            classifier: AiLearningClassifierSettings::Object {
                feature_spec: AiLearningObjectFeatureSettings {
                    metrics: Vec::new(),
                    ring_width: 5,
                },
                class_labels: vec![ObjectClassLabel {
                    class: Default::default(),
                    name: "Live".into(),
                }],
            },
        };
        assert!(model_file_summary(&settings).ends_with(" · 1 class · 0 features"));
    }
}
