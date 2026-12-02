//! # training_images
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The training panel's IMAGES section, the same in every tab: which images
//! a training uses - the ones marked in the images list (an image's
//! training role, `ImageReview::training`) or only the image looked at -
//! and what they are.

use super::AiLearningController;
use crate::AiLearningState;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::training::TrainingImages;
use evanalyzer_cfg::settings::images_settings::TrainingRole;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use log::warn;
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The images a training uses: the marked ones, or only `current` (the
/// image looked at; `None` without one - nothing to train on).
pub(super) fn chosen_images(
    only_this_image: bool,
    current: Option<PathBuf>,
) -> Option<TrainingImages> {
    if only_this_image {
        current.map(TrainingImages::Only)
    } else {
        Some(TrainingImages::Marked)
    }
}

/// How many images `chosen` learns from and checks on.
pub(super) fn role_counts(
    project: &ProjectSettings,
    chosen: Option<&TrainingImages>,
) -> (usize, usize) {
    let Some(chosen) = chosen else {
        return (0, 0);
    };
    let (mut training, mut validation) = (0, 0);
    for (path, entry) in project.images.list.iter() {
        match chosen.role(path, entry) {
            Some(TrainingRole::Training) => training += 1,
            Some(TrainingRole::Validation) => validation += 1,
            None => {}
        }
    }
    (training, validation)
}

fn images(n: usize) -> String {
    format!("{n} image{}", if n == 1 { "" } else { "s" })
}

/// The "Marked" choice's label: how many images are marked - learned
/// from, and (the Deep-Learning tab, `classifier` false) checked on.
pub(super) fn marked_label(training: usize, validation: usize, classifier: bool) -> String {
    match (training, validation) {
        (0, 0) => "Marked".into(),
        (t, v) if v > 0 && !classifier => format!("Marked · {t} + {v} validation"),
        (t, _) => format!("Marked · {}", images(t)),
    }
}

/// The section's line for `chosen` with `training` / `validation` images;
/// `classifier`: the tab trains a classifier (it leaves validation images
/// out).
pub(super) fn section_texts(
    chosen: Option<&TrainingImages>,
    training: usize,
    validation: usize,
    classifier: bool,
) -> String {
    match chosen {
        None => "Open an image to train on it.".into(),
        Some(TrainingImages::Only(path)) => format!(
            "Only {} – whatever is marked.",
            Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        ),
        Some(TrainingImages::Marked) if training == 0 && validation == 0 => {
            "No image is marked for training. Mark images in the images list (image card › Use \
             for training, or a folder’s menu), or train on this image only."
                .into()
        }
        Some(TrainingImages::Marked) => {
            let mut text = format!("{} learned from", images(training));
            if validation > 0 {
                text.push_str(&format!(", {} checked on", images(validation)));
            }
            text.push_str(" – marked in the images list.");
            if classifier && validation > 0 {
                text.push_str(
                    " A classifier doesn’t check itself: the validation images stay out.",
                );
            }
            text
        }
    }
}

impl AiLearningController {
    /// The images the panel's choice uses now (on the UI thread).
    pub(super) fn chosen_images(&self) -> Option<TrainingImages> {
        let only = self
            .ui
            .upgrade()
            .is_some_and(|ui| ui.global::<AiLearningState>().get_only_this_image());
        let current = self
            .app_state
            .get_project()
            .get_current_rel_image_path_cloned();
        chosen_images(only, current)
    }

    pub(super) fn attach_training_images_callbacks(self: &Arc<Self>, ui: &crate::AppWindow) {
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_images_choice_changed(move || {
                manager.sync_all_to_slint(true);
            });
    }

    /// The IMAGES section from the project and the choice.
    pub(super) fn sync_training_images_section(self: &Arc<Self>) {
        let ui_weak = self.ui.clone();
        let manager = self.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let chosen = manager.chosen_images();
            let project = &manager.app_state.get_project().settings;
            let (training, validation) = role_counts(project, chosen.as_ref());
            let (marked, marked_validation) = role_counts(project, Some(&TrainingImages::Marked));
            let classifier = state.get_settings().mode != 2;
            let text = section_texts(chosen.as_ref(), training, validation, classifier);
            state.set_images_summary(marked_label(marked, marked_validation, classifier).into());
            state.set_images_text(text.into());
            if classifier {
                // The Deep-Learning tab says its own warning.
                state.set_images_warning("".into());
            }
        }) {
            warn!("Failed to sync the training images to Slint: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::images_settings::ImageEntry;

    fn project(roles: &[(&str, Option<TrainingRole>)]) -> ProjectSettings {
        let mut project = ProjectSettings::default();
        for (name, role) in roles {
            let mut entry = ImageEntry {
                rel_path: PathBuf::from(name),
                ..Default::default()
            };
            entry.review.training = *role;
            project.images.list.insert(PathBuf::from(name), entry);
        }
        project
    }

    #[test]
    fn only_this_image_needs_an_image_open() {
        assert_eq!(chosen_images(false, None), Some(TrainingImages::Marked));
        assert_eq!(chosen_images(true, None), None);
        assert_eq!(
            chosen_images(true, Some("a.tif".into())),
            Some(TrainingImages::Only("a.tif".into()))
        );
    }

    #[test]
    fn the_marked_images_are_counted_by_role() {
        let project = project(&[
            ("a.tif", Some(TrainingRole::Training)),
            ("b.tif", Some(TrainingRole::Training)),
            ("c.tif", Some(TrainingRole::Validation)),
            ("d.tif", None),
        ]);
        assert_eq!(role_counts(&project, Some(&TrainingImages::Marked)), (2, 1));
        assert_eq!(
            role_counts(&project, Some(&TrainingImages::Only("d.tif".into()))),
            (1, 0),
            "only this one, whatever is marked"
        );
        assert_eq!(role_counts(&project, None), (0, 0));
    }

    #[test]
    fn the_section_says_where_the_images_come_from() {
        let marked = Some(TrainingImages::Marked);
        assert_eq!(
            section_texts(marked.as_ref(), 6, 2, false),
            "6 images learned from, 2 images checked on – marked in the images list."
        );
        let text = section_texts(marked.as_ref(), 1, 1, true);
        assert!(text.contains("validation images stay out"), "{text}");
        let text = section_texts(marked.as_ref(), 0, 0, true);
        assert!(text.starts_with("No image is marked for training."));
        let only = TrainingImages::Only("A/well_1.tif".into());
        assert_eq!(
            section_texts(Some(&only), 1, 0, true),
            "Only well_1.tif – whatever is marked."
        );
        assert_eq!(
            section_texts(None, 0, 0, true),
            "Open an image to train on it."
        );
    }

    #[test]
    fn the_marked_choice_counts_the_marked_images() {
        assert_eq!(marked_label(0, 0, true), "Marked");
        assert_eq!(marked_label(4, 0, true), "Marked · 4 images");
        assert_eq!(
            marked_label(1, 2, true),
            "Marked · 1 image",
            "a classifier leaves them out"
        );
        assert_eq!(marked_label(6, 1, false), "Marked · 6 + 1 validation");
    }
}
