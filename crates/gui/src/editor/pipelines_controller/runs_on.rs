//! # runs_on
//!
//! The images a pipeline runs on (`PipelineSettings::runs_on`) in the
//! editor: the headings over the pipelines list, the "Runs on" part of the
//! edit dialog, the run dialog's "What runs where", and what a preview of
//! the open image runs.
//!
//! The groups are always those of all the project's images: the automatic
//! grouping finds the name pattern from the names it sees.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::PipelinesController;
use crate::{PipelineEditState, RunPartRow, RunsOnRow};
use evanalyzer_app::project::{
    ImageGroups, ImageSettingsExt, folder_label, group_label, runs_on_labels,
};
use evanalyzer_cfg::settings::pipeline_settings::RunsOn;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A pipeline's place under the headings of the pipelines list. All empty
/// when every pipeline runs on every image: no headings then.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Band {
    /// "Only control, sample", "Every image".
    pub(super) title: String,
    /// The first pipeline of its band: the heading is above it.
    pub(super) starts: bool,
    /// "12 images".
    pub(super) images: String,
    /// It doesn't run on the open image.
    pub(super) not_this_image: bool,
    /// The headings up to this pipeline, its own included.
    pub(super) headings: usize,
}

fn images_text(count: usize) -> String {
    match count {
        1 => "1 image".to_string(),
        n => format!("{n} images"),
    }
}

/// The bands of `project`'s pipelines, one entry per pipeline: pipelines in
/// a row that run on the same images are one band. `open`: the open image.
pub(super) fn bands(project: &ProjectSettings, open: Option<&Path>) -> Vec<Band> {
    let pipelines = &project.pipelines;
    if pipelines.iter().all(|p| p.runs_on.is_every_image()) {
        return vec![Band::default(); pipelines.len()];
    }
    let groups = ImageGroups::of_project(project);
    let open = open.and_then(|path| project.images.list.0.get_index_of(path));
    let mut bands: Vec<Band> = Vec::with_capacity(pipelines.len());
    for (i, pipeline) in pipelines.iter().enumerate() {
        let band = match bands.last() {
            Some(last) if pipelines[i - 1].runs_on == pipeline.runs_on => Band {
                starts: false,
                ..last.clone()
            },
            last => Band {
                title: match pipeline.runs_on.is_every_image() {
                    true => "Every image".to_string(),
                    false => format!("Only {}", runs_on_labels(&pipeline.runs_on).join(", ")),
                },
                starts: true,
                images: images_text(groups.count(&pipeline.runs_on)),
                not_this_image: open.is_some_and(|i| !groups.takes(&pipeline.runs_on)[i]),
                headings: last.map_or(0, |b| b.headings) + 1,
            },
        };
        bands.push(band);
    }
    bands
}

/// How many rows a row dragged by `dy` moves in a list with headings
/// (`headings`: up to each row, its own included): to the row whose middle
/// is nearest.
pub(super) fn rows_dragged(
    headings: &[i32],
    index: usize,
    dy: f32,
    row_h: f32,
    heading_h: f32,
) -> i32 {
    let top = |i: usize| i as f32 * row_h + headings[i] as f32 * heading_h;
    let Some(from) = (index < headings.len()).then(|| top(index)) else {
        return 0;
    };
    (0..headings.len())
        .min_by(|&a, &b| {
            let distance = |i: usize| (top(i) - from - dy).abs();
            distance(a).total_cmp(&distance(b))
        })
        .map_or(0, |to| to as i32 - index as i32)
}

/// Sets `project`'s pipelines up for a preview of the image `open`: those
/// that don't run on it are off, the others run on what there is. The
/// preview's project has only that image, so its groups can't be found
/// there; `whole` is the project with all of them.
pub(super) fn resolve_for_image(
    project: &mut ProjectSettings,
    whole: &ProjectSettings,
    open: &Path,
) {
    if project.pipelines.iter().all(|p| p.runs_on.is_every_image()) {
        return;
    }
    let groups = ImageGroups::of_project(whole);
    let open = whole.images.list.0.get_index_of(open);
    for pipeline in &mut project.pipelines {
        let runs_on = std::mem::take(&mut pipeline.runs_on);
        if !runs_on.is_every_image() && !open.is_some_and(|i| groups.takes(&runs_on)[i]) {
            pipeline.enabled = false;
        }
    }
}

/// The run dialog's rows: the images of `run` (the settings the run gets)
/// that the same pipelines run on. Empty when every pipeline runs on every
/// image.
pub(super) fn run_part_rows(project: &ProjectSettings, run: &ProjectSettings) -> Vec<RunPartRow> {
    let in_run = |path: &Path| run.images.list.0.contains_key(path) && !run.images.is_skipped(path);
    evanalyzer_app::project::run_parts(project, in_run)
        .into_iter()
        .map(|part| {
            const LISTED: usize = 3;
            let mut name = match part.names.is_empty() {
                true => "Other images".to_string(),
                false => part.names[..part.names.len().min(LISTED)].join(", "),
            };
            if part.names.len() > LISTED {
                name.push_str(&format!(" and {} more", part.names.len() - LISTED));
            }
            RunPartRow {
                name: name.into(),
                images: images_text(part.images).into(),
                pipelines: match part.pipelines {
                    0 => "not analysed".into(),
                    1 => "1 pipeline".into(),
                    n => format!("{n} pipelines").into(),
                },
                none: part.pipelines == 0,
            }
        })
        .collect()
}

/// The "Runs on" part of the open edit dialog.
pub(super) struct RunsOnDraft {
    groups: Arc<ImageGroups>,
    /// 0 every image, 1 folders, 2 groups - as the dialog's switch.
    kind: i32,
    /// Ticked; both kept while the switch goes back and forth.
    ticked_folders: BTreeSet<PathBuf>,
    ticked_groups: BTreeSet<String>,
    query: String,
}

impl RunsOnDraft {
    pub(super) fn new(project: &ProjectSettings, runs_on: &RunsOn) -> Self {
        let mut draft = Self {
            groups: ImageGroups::of_project(project),
            kind: 0,
            ticked_folders: BTreeSet::new(),
            ticked_groups: BTreeSet::new(),
            query: String::new(),
        };
        match runs_on {
            RunsOn::EveryImage => {}
            RunsOn::Folders(folders) => {
                draft.kind = 1;
                draft.ticked_folders.clone_from(folders);
            }
            RunsOn::Groups(groups) => {
                draft.kind = 2;
                draft.ticked_groups.clone_from(groups);
            }
        }
        draft
    }

    pub(super) fn runs_on(&self) -> RunsOn {
        match self.kind {
            1 => RunsOn::Folders(self.ticked_folders.clone()),
            2 => RunsOn::Groups(self.ticked_groups.clone()),
            _ => RunsOn::EveryImage,
        }
    }

    /// The groups or folders to tick, the ticked ones the project doesn't
    /// have first. Without the search.
    fn rows(&self) -> Vec<RunsOnRow> {
        let row = |key: String, label: String, count: Option<usize>, on: bool| RunsOnRow {
            key: key.into(),
            label: label.into(),
            count: count.unwrap_or(0) as i32,
            missing: count.is_none(),
            on,
        };
        match self.kind {
            1 => {
                let has = |path: &Path| self.groups.folders().any(|(p, _)| p == path);
                let gone = self.ticked_folders.iter().filter(|p| !has(p));
                gone.map(|p| row(key_of(p), folder_label(p), None, true))
                    .chain(self.groups.folders().map(|(p, count)| {
                        let on = self.ticked_folders.contains(p);
                        row(key_of(p), folder_label(p), Some(count), on)
                    }))
                    .collect()
            }
            2 => {
                let has = |name: &str| self.groups.groups().any(|(n, _)| n == name);
                let gone = self.ticked_groups.iter().filter(|n| !has(n));
                gone.map(|n| row(n.clone(), group_label(n), None, true))
                    .chain(self.groups.groups().map(|(n, count)| {
                        let on = self.ticked_groups.contains(n);
                        row(n.to_string(), group_label(n), Some(count), on)
                    }))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn tick(&mut self, key: &str, on: bool) {
        match (self.kind, on) {
            (1, true) => drop(self.ticked_folders.insert(PathBuf::from(key))),
            (1, false) => drop(self.ticked_folders.remove(Path::new(key))),
            (2, true) => drop(self.ticked_groups.insert(key.to_string())),
            (2, false) => drop(self.ticked_groups.remove(key)),
            _ => {}
        }
    }

    fn show(&self, edit: &PipelineEditState) {
        let runs_on = self.runs_on();
        let mut rows = self.rows();
        edit.set_runs_on_searchable(rows.len() > 8);
        let query = self.query.trim().to_lowercase();
        rows.retain(|r| query.is_empty() || r.label.to_lowercase().contains(&query));
        edit.set_runs_on(self.kind);
        edit.set_runs_on_query(self.query.as_str().into());
        edit.set_runs_on_rows(ModelRc::new(VecModel::from(rows)));
        edit.set_runs_on_valid(runs_on.is_every_image() || !runs_on_labels(&runs_on).is_empty());
        edit.set_runs_on_summary(
            format!(
                "Runs on {} of {}",
                self.groups.count(&runs_on),
                images_text(self.groups.count(&RunsOn::EveryImage))
            )
            .into(),
        );
    }
}

fn key_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl PipelinesController {
    /// Connects the edit dialog's "Runs on" and the headings' updates.
    pub(super) fn register_runs_on(self: &Arc<Self>, ui: &crate::AppWindow) {
        let edit = ui.global::<PipelineEditState>();
        let manager = self.clone();
        edit.on_runs_on_picked(move |kind| {
            manager.edit_runs_on(|draft| {
                draft.kind = kind;
                draft.query.clear();
            });
        });
        let manager = self.clone();
        edit.on_runs_on_ticked(move |key, on| manager.edit_runs_on(|draft| draft.tick(&key, on)));
        let manager = self.clone();
        edit.on_runs_on_searched(move |query| {
            manager.edit_runs_on(|draft| draft.query = query.to_string());
        });

        let state = ui.global::<crate::PipelinesPanelState>();
        let weak = Arc::downgrade(self);
        state.on_images_regrouped(move |image_only| {
            let Some(manager) = weak.upgrade() else {
                return;
            };
            let restricted = |p: &evanalyzer_cfg::settings::pipeline_settings::PipelineSettings| {
                !p.runs_on.is_every_image()
            };
            if manager
                .app_state
                .get_project()
                .pipelines
                .iter()
                .any(restricted)
            {
                if !image_only {
                    manager.refresh_problems();
                }
                manager.sync_pipelines_to_slint();
            }
        });
        let ui_weak = self.ui.clone();
        state.on_rows_dragged(move |index, dy, row_h, heading_h| {
            use slint::Model;
            let Some(ui) = ui_weak.upgrade() else {
                return 0;
            };
            let pipelines = ui.global::<crate::PipelinesPanelState>().get_pipelines();
            let headings: Vec<i32> = pipelines.iter().map(|p| p.headings).collect();
            rows_dragged(&headings, index.max(0) as usize, dy, row_h, heading_h)
        });
    }

    /// Fills "Runs on" of the edit dialog with `runs_on`.
    pub(super) fn open_runs_on(&self, edit: &PipelineEditState, runs_on: &RunsOn) {
        let draft = RunsOnDraft::new(&self.app_state.get_project(), runs_on);
        draft.show(edit);
        *self.runs_on_draft.lock().expect("Poisoned") = Some(draft);
    }

    fn edit_runs_on(&self, change: impl FnOnce(&mut RunsOnDraft)) {
        let mut draft = self.runs_on_draft.lock().expect("Poisoned");
        let (Some(draft), Some(ui)) = (draft.as_mut(), self.ui.upgrade()) else {
            return;
        };
        change(draft);
        draft.show(&ui.global::<PipelineEditState>());
    }

    /// The dialog closed: what "Runs on" was set to.
    pub(super) fn take_runs_on(&self) -> Option<RunsOn> {
        let draft = self.runs_on_draft.lock().expect("Poisoned").take();
        draft.map(|draft| draft.runs_on())
    }

    /// What a new pipeline at `at` runs on at first: as the pipelines around
    /// it when it goes into the middle of their band, else every image.
    pub(super) fn runs_on_at(project: &ProjectSettings, at: usize) -> RunsOn {
        let on = |i: usize| project.pipelines.get(i).map(|p| &p.runs_on);
        match (at.checked_sub(1).and_then(on), on(at)) {
            (Some(above), Some(below)) if above == below => above.clone(),
            _ => RunsOn::EveryImage,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::settings::images_settings::{ImageEntry, ImageList};
    use evanalyzer_cfg::settings::pipeline_settings::PipelineSettings;

    fn on(names: &[&str]) -> RunsOn {
        RunsOn::Groups(names.iter().map(|n| n.to_string()).collect())
    }

    /// Two control and three sample images, one in no group; a pipeline per
    /// entry of `runs_on`.
    fn project(runs_on: &[RunsOn]) -> ProjectSettings {
        let mut project = ProjectSettings::default();
        let names = [
            "control_01.tif",
            "control_02.tif",
            "sample_01.tif",
            "sample_02.tif",
            "sample_03.tif",
            "x.tif",
        ];
        project.images.list = ImageList(Arc::new(
            names
                .iter()
                .map(|n| (PathBuf::from(n), Arc::new(ImageEntry::default())))
                .collect(),
        ));
        for (i, runs_on) in runs_on.iter().enumerate() {
            let mut p: PipelineSettings = serde_json::from_value(serde_json::json!({
                "id": i + 1, "name": "P", "description": null, "imageSource": {"CHANNEL": 0},
                "enabled": true, "steps": []
            }))
            .unwrap();
            p.runs_on = runs_on.clone();
            project.pipelines.push(p);
        }
        project
    }

    #[test]
    fn pipelines_in_a_row_on_the_same_images_share_a_heading() {
        let project = project(&[
            on(&["control"]),
            on(&["control"]),
            on(&["sample"]),
            RunsOn::EveryImage,
        ]);
        let bands = bands(&project, Some(Path::new("sample_01.tif")));
        let seen: Vec<_> = bands
            .iter()
            .map(|b| {
                (
                    b.title.as_str(),
                    b.starts,
                    b.images.as_str(),
                    b.not_this_image,
                    b.headings,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("Only control", true, "2 images", true, 1),
                ("Only control", false, "2 images", true, 1),
                ("Only sample", true, "3 images", false, 2),
                ("Every image", true, "6 images", false, 3),
            ]
        );
    }

    #[test]
    fn no_headings_while_every_pipeline_runs_on_every_image() {
        let project = project(&[RunsOn::EveryImage, RunsOn::EveryImage]);
        assert_eq!(bands(&project, None), [Band::default(), Band::default()]);
    }

    #[test]
    fn a_dragged_row_passes_the_headings() {
        // Rows 30 high, headings 24: tops at 24, 54, 108, 162.
        let headings = [1, 1, 2, 3];
        let dragged = |index, dy| rows_dragged(&headings, index, dy, 30.0, 24.0);
        assert_eq!(dragged(0, 10.0), 0);
        assert_eq!(dragged(0, 30.0), 1);
        assert_eq!(dragged(1, 30.0), 1, "over the heading between them");
        assert_eq!(dragged(3, -500.0), -3);
        assert_eq!(dragged(0, 500.0), 3);
    }

    #[test]
    fn a_preview_runs_the_pipelines_of_the_open_images_group_only() {
        let whole = project(&[on(&["control"]), on(&["sample"]), RunsOn::EveryImage]);
        let mut preview = whole.clone();
        resolve_for_image(&mut preview, &whole, Path::new("control_01.tif"));
        let enabled: Vec<bool> = preview.pipelines.iter().map(|p| p.enabled).collect();
        assert_eq!(enabled, [true, false, true]);
        assert!(preview.pipelines.iter().all(|p| p.runs_on.is_every_image()));
    }

    #[test]
    fn the_run_dialog_lists_which_images_get_which_pipelines() {
        let project = project(&[on(&["control"]), on(&["sample"]), on(&["sample"])]);
        let rows = run_part_rows(&project, &project);
        let seen: Vec<_> = rows
            .iter()
            .map(|r| format!("{} · {} · {}", r.name, r.images, r.pipelines))
            .collect();
        assert_eq!(
            seen,
            [
                "control · 2 images · 1 pipeline",
                "sample · 3 images · 2 pipelines",
                "Other images · 1 image · not analysed",
            ]
        );
    }

    #[test]
    fn a_ticked_group_the_project_lost_is_listed_to_untick() {
        let project = project(&[]);
        let mut draft = RunsOnDraft::new(&project, &on(&["control", "old"]));
        let rows = draft.rows();
        assert!(rows[0].missing && rows[0].label == "old");
        assert_eq!(rows.last().unwrap().label, "No group");
        draft.tick("old", false);
        draft.tick("", true);
        assert_eq!(draft.runs_on(), on(&["", "control"]));
        draft.kind = 0;
        assert_eq!(draft.runs_on(), RunsOn::EveryImage);
    }
}
