//! # image_groups
//!
//! The project's images in groups - by the project's grouping (the wells of
//! a plate, or a name in the file names) and by folder - and which images a
//! pipeline runs on (`PipelineSettings::runs_on`). One rule for the images
//! list, an analysis, a preview and the checks.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

pub mod plate_grouping;
pub mod plate_layout;

use evanalyzer_cfg::core_types::{InternalErrors, PipelineId};
use evanalyzer_cfg::settings::grouping_settings::{GroupingMode, GroupingSettings};
use evanalyzer_cfg::settings::images_settings::ImageEntry;
use evanalyzer_cfg::settings::pipeline_settings::{PipelineSettings, RunsOn};
use evanalyzer_cfg::settings::plate_settings::PlateSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

/// How the group of the images no group was found for is shown.
pub const NO_GROUP: &str = "No group";

/// The folder of `path`, relative to the image folder; empty for an image
/// right in it.
fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// Groups `paths` (relative to the image folder) by the project's
/// "Grouping": each group's name and its images (indices into `paths`) -
/// first the wells ("C3") in plate order, then the groups without a well
/// position (the regex's group 1, "sample") by name, then [`NO_GROUP`] for
/// the images the regex finds no group for. Auto finds the name pattern per
/// folder: folders named differently each get theirs. The same well or
/// group from several folders is one group.
pub fn image_groups(
    paths: &[&Path],
    grouping: &GroupingSettings,
    plate: &PlateSettings,
) -> Vec<(String, Vec<usize>)> {
    let (mut groups, unplaced) = named_groups(paths, grouping, plate);
    if !unplaced.is_empty() {
        groups.push((NO_GROUP.to_string(), unplaced));
    }
    groups
}

/// [`image_groups`] with the images in no group apart.
fn named_groups(
    paths: &[&Path],
    grouping: &GroupingSettings,
    plate: &PlateSettings,
) -> (Vec<(String, Vec<usize>)>, Vec<usize>) {
    let parts: Vec<Vec<usize>> = if grouping.mode == GroupingMode::Auto {
        let mut by_folder: IndexMap<&Path, Vec<usize>> = IndexMap::new();
        for (i, path) in paths.iter().enumerate() {
            by_folder.entry(folder_of(path)).or_default().push(i);
        }
        by_folder.into_values().collect()
    } else {
        vec![(0..paths.len()).collect()]
    };
    // (row, col) -> (name, images)
    let mut wells: BTreeMap<(usize, usize), (String, Vec<usize>)> = BTreeMap::new();
    // name -> images
    let mut named: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut placed = vec![false; paths.len()];
    for part in parts {
        let part_paths: Vec<&Path> = part.iter().map(|&i| paths[i]).collect();
        let layout = plate_layout::plate_layout(&part_paths, grouping, plate);
        for well in layout.wells {
            let entry = wells
                .entry((well.row, well.col))
                .or_insert_with(|| (well.name.clone(), Vec::new()));
            for k in well.images {
                placed[part[k]] = true;
                entry.1.push(part[k]);
            }
        }
        for group in layout.named {
            let entry = named.entry(group.name).or_default();
            for k in group.images {
                placed[part[k]] = true;
                entry.push(part[k]);
            }
        }
    }
    let mut groups: Vec<(String, Vec<usize>)> = wells.into_values().collect();
    groups.extend(named);
    let unplaced = (0..paths.len()).filter(|&i| !placed[i]).collect();
    (groups, unplaced)
}

/// The groups [`ImageGroups::of_project`] found last, and for what.
struct LastGroups {
    list: Weak<IndexMap<PathBuf, Arc<ImageEntry>>>,
    grouping: GroupingSettings,
    plate: PlateSettings,
    groups: Arc<ImageGroups>,
}

static LAST_GROUPS: Mutex<Option<LastGroups>> = Mutex::new(None);

/// The project's images by group and by folder, to look up which of them a
/// pipeline runs on.
pub struct ImageGroups {
    /// Each group's images, by the name `RunsOn::Groups` keeps (empty: the
    /// images in no group), in the images list's order.
    groups: IndexMap<String, Vec<usize>>,
    /// Each folder's images, by path.
    folders: BTreeMap<PathBuf, Vec<usize>>,
    images: usize,
}

impl ImageGroups {
    /// Of `project`'s images - all of them, also those left out of a run.
    ///
    /// The last project's are kept: grouping 100,000 images takes about
    /// 0.15 s, and the editor asks after every edit. Only a project with a
    /// pipeline for some of its images gets here.
    pub fn of_project(project: &ProjectSettings) -> Arc<Self> {
        let mut last = LAST_GROUPS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(last) = &*last
            // The same list, unchanged: `Arc::make_mut` moves a list it
            // changes away from the `Weak`.
            && last.list.upgrade().is_some_and(|list| Arc::ptr_eq(&list, &project.images.list.0))
            && last.grouping == project.grouping
            && last.plate == project.plate
        {
            return Arc::clone(&last.groups);
        }
        let paths: Vec<&Path> = project.images.list.0.keys().map(PathBuf::as_path).collect();
        let groups = Arc::new(Self::new(&paths, &project.grouping, &project.plate));
        *last = Some(LastGroups {
            list: Arc::downgrade(&project.images.list.0),
            grouping: project.grouping.clone(),
            plate: project.plate.clone(),
            groups: Arc::clone(&groups),
        });
        groups
    }

    pub fn new(paths: &[&Path], grouping: &GroupingSettings, plate: &PlateSettings) -> Self {
        let (groups, unplaced) = named_groups(paths, grouping, plate);
        let mut groups: IndexMap<String, Vec<usize>> = groups.into_iter().collect();
        if !unplaced.is_empty() {
            groups.insert(String::new(), unplaced);
        }
        let mut folders: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        for (i, path) in paths.iter().enumerate() {
            match folders.get_mut(folder_of(path)) {
                Some(images) => images.push(i),
                None => {
                    folders.insert(folder_of(path).to_path_buf(), vec![i]);
                }
            }
        }
        Self {
            groups,
            folders,
            images: paths.len(),
        }
    }

    /// The groups with their number of images; the images in no group last,
    /// under an empty name.
    pub fn groups(&self) -> impl Iterator<Item = (&str, usize)> {
        self.groups.iter().map(|(n, i)| (n.as_str(), i.len()))
    }

    /// The folders with images right in them, with their number of images.
    pub fn folders(&self) -> impl Iterator<Item = (&Path, usize)> {
        self.folders.iter().map(|(n, i)| (n.as_path(), i.len()))
    }

    /// Whether `runs_on` takes each image, by its index in the list.
    pub fn takes(&self, runs_on: &RunsOn) -> Vec<bool> {
        let mut takes = vec![*runs_on == RunsOn::EveryImage; self.images];
        for &i in self.each(runs_on).into_iter().flatten() {
            takes[i] = true;
        }
        takes
    }

    /// How many images `runs_on` takes.
    pub fn count(&self, runs_on: &RunsOn) -> usize {
        match runs_on {
            RunsOn::EveryImage => self.images,
            // An image is in one group and one folder.
            _ => self.each(runs_on).into_iter().map(<[usize]>::len).sum(),
        }
    }

    /// The images of each group or folder `runs_on` names, in the order of
    /// [`runs_on_labels`]; none for one the project doesn't have.
    fn each<'a>(&'a self, runs_on: &'a RunsOn) -> Vec<&'a [usize]> {
        let images = |found: Option<&'a Vec<usize>>| found.map_or(&[][..], Vec::as_slice);
        match runs_on {
            RunsOn::EveryImage => Vec::new(),
            RunsOn::Groups(names) => no_group_last(names)
                .map(|n| images(self.groups.get(n)))
                .collect(),
            RunsOn::Folders(paths) => paths.iter().map(|p| images(self.folders.get(p))).collect(),
        }
    }

    /// The groups or folders of `runs_on` that have no image, as shown.
    pub fn missing(&self, runs_on: &RunsOn) -> Vec<String> {
        match runs_on {
            RunsOn::EveryImage => Vec::new(),
            RunsOn::Groups(names) => names
                .iter()
                .filter(|n| !self.groups.contains_key(*n))
                .map(|n| group_label(n))
                .collect(),
            RunsOn::Folders(paths) => paths
                .iter()
                .filter(|p| !self.folders.contains_key(*p))
                .map(|p| folder_label(p))
                .collect(),
        }
    }
}

/// A name of `RunsOn::Groups` as shown: an empty one is [`NO_GROUP`].
pub fn group_label(name: &str) -> String {
    if name.is_empty() { NO_GROUP } else { name }.to_string()
}

/// A folder of `RunsOn::Folders` as shown: `/` separated, the image folder
/// itself `(root)` as in the results.
pub fn folder_label(path: &Path) -> String {
    if path.as_os_str().is_empty() {
        "(root)".to_string()
    } else {
        path.to_string_lossy().replace('\\', "/")
    }
}

/// `names` with the images in no group (the empty name) last, as in the
/// images list.
fn no_group_last(names: &BTreeSet<String>) -> impl Iterator<Item = &str> {
    let no_group = names.get("").into_iter();
    names
        .iter()
        .filter(|n| !n.is_empty())
        .chain(no_group)
        .map(String::as_str)
}

/// What `runs_on` names, as shown; empty for every image.
pub fn runs_on_labels(runs_on: &RunsOn) -> Vec<String> {
    match runs_on {
        RunsOn::EveryImage => Vec::new(),
        RunsOn::Groups(names) => no_group_last(names).map(group_label).collect(),
        RunsOn::Folders(paths) => paths.iter().map(|p| folder_label(p)).collect(),
    }
}

/// For each enabled pipeline that doesn't run on every image: whether it
/// takes each of `project`'s images, by the image's index in the list.
/// Nothing is grouped for a project without such pipelines.
pub fn restricted_pipelines(project: &ProjectSettings) -> HashMap<PipelineId, Vec<bool>> {
    let restricted = |p: &&PipelineSettings| p.enabled && !p.runs_on.is_every_image();
    if !project.pipelines.iter().any(|p| restricted(&p)) {
        return HashMap::new();
    }
    let groups = ImageGroups::of_project(project);
    project
        .pipelines
        .iter()
        .filter(restricted)
        .map(|p| (p.id, groups.takes(&p.runs_on)))
        .collect()
}

/// Images of a run that the same pipelines run on.
#[derive(Debug, Clone, PartialEq)]
pub struct RunPart {
    /// The groups and folders of the pipelines that take them, as shown;
    /// empty for the images only the pipelines for every image run on.
    pub names: Vec<String>,
    pub images: usize,
    /// How many enabled pipelines run on them.
    pub pipelines: usize,
}

/// What runs where: the images of `project` a run analyses (`in_run`) by
/// the enabled pipelines that run on them, in the images list's order.
/// Empty when every pipeline runs on every image.
pub fn run_parts(project: &ProjectSettings, in_run: impl Fn(&Path) -> bool) -> Vec<RunPart> {
    let enabled = || project.pipelines.iter().filter(|p| p.enabled);
    if enabled().all(|p| p.runs_on.is_every_image()) {
        return Vec::new();
    }
    let on_every_image = enabled().filter(|p| p.runs_on.is_every_image()).count();
    let groups = ImageGroups::of_project(project);
    let restricted: Vec<(&RunsOn, Vec<bool>)> = enabled()
        .filter(|p| !p.runs_on.is_every_image())
        .map(|p| (&p.runs_on, groups.takes(&p.runs_on)))
        .collect();
    let mut parts: IndexMap<Vec<bool>, RunPart> = IndexMap::new();
    // Which part each image is in.
    let mut part_of: Vec<Option<usize>> = vec![None; groups.images];
    for (i, path) in project.images.list.0.keys().enumerate() {
        if !in_run(path) {
            continue;
        }
        let taken: Vec<bool> = restricted.iter().map(|(_, takes)| takes[i]).collect();
        let pipelines = on_every_image + taken.iter().filter(|t| **t).count();
        let entry = parts.entry(taken);
        part_of[i] = Some(entry.index());
        entry
            .or_insert(RunPart {
                names: Vec::new(),
                images: 0,
                pipelines,
            })
            .images += 1;
    }
    for (runs_on, _) in &restricted {
        for (label, members) in runs_on_labels(runs_on)
            .into_iter()
            .zip(groups.each(runs_on))
        {
            for &i in members {
                let Some((_, part)) = part_of[i].and_then(|p| parts.get_index_mut(p)) else {
                    continue;
                };
                if !part.names.contains(&label) {
                    part.names.push(label.clone());
                }
            }
        }
    }
    // Those only the pipelines for every image take - or none - last.
    let mut parts: Vec<RunPart> = parts.into_values().collect();
    parts.sort_by_key(|part| part.names.is_empty());
    parts
}

/// Why `pipeline` can't run on what it is set to: nothing chosen, or a group
/// or folder the project's images don't have (any more). A project without
/// images (a template) has nothing to compare with.
pub fn runs_on_problem(pipeline: &PipelineSettings, groups: &ImageGroups) -> Option<String> {
    let (one, many) = match &pipeline.runs_on {
        RunsOn::EveryImage => return None,
        RunsOn::Groups(_) => ("group", "groups"),
        RunsOn::Folders(_) => ("folder", "folders"),
    };
    if runs_on_labels(&pipeline.runs_on).is_empty() {
        return Some(format!(
            "Runs on no image: no {one} is chosen - choose one under “Runs on” or let it run on \
             every image"
        ));
    }
    let missing = groups.missing(&pipeline.runs_on);
    if missing.is_empty() || groups.images == 0 {
        return None;
    }
    const LISTED: usize = 5;
    let mut names: Vec<String> = missing
        .iter()
        .take(LISTED)
        .map(|n| format!("“{n}”"))
        .collect();
    if missing.len() > LISTED {
        names.push(format!("{} more", missing.len() - LISTED));
    }
    Some(format!(
        "Runs on the {} {}, which the project's images don't have - change “Runs on”{}",
        if missing.len() == 1 { one } else { many },
        names.join(", "),
        match pipeline.runs_on {
            RunsOn::Groups(_) => " or the project's grouping",
            _ => "",
        }
    ))
}

/// Refuses a run when an enabled pipeline is set to groups or folders the
/// project doesn't have ([`runs_on_problem`]). For the whole project: a run
/// on some of its images (unticked groups) may well miss some.
pub fn check_runs_on(project: &ProjectSettings) -> Result<(), InternalErrors> {
    let restricted = |p: &&PipelineSettings| p.enabled && !p.runs_on.is_every_image();
    if !project.pipelines.iter().any(|p| restricted(&p)) {
        return Ok(());
    }
    let groups = ImageGroups::of_project(project);
    let problems: Vec<String> = project
        .pipelines
        .iter()
        .filter(restricted)
        .filter_map(|p| {
            Some(format!(
                "pipeline “{}”: {}",
                p.name,
                runs_on_problem(p, &groups)?
            ))
        })
        .collect();
    if problems.is_empty() {
        return Ok(());
    }
    Err(InternalErrors::InvalidArgument(format!(
        "Cannot start: {}",
        problems.join("; ")
    )))
}

/// Refuses a run on `part` of `project`'s images if a pipeline would run on
/// other images of it than in the whole project: Auto finds the name
/// pattern from the images it sees, so leaving many out can change it.
pub fn check_part_groups(
    project: &ProjectSettings,
    part: &ProjectSettings,
) -> Result<(), InternalErrors> {
    if project.grouping.mode != GroupingMode::Auto
        || project.images.list.0.len() == part.images.list.0.len()
    {
        return Ok(());
    }
    let whole = restricted_pipelines(project);
    let of_part = restricted_pipelines(part);
    let same = part.images.list.0.keys().enumerate().all(|(i, path)| {
        let at = project.images.list.0.get_index_of(path);
        at.is_none_or(|at| whole.iter().all(|(id, takes)| takes[at] == of_part[id][i]))
    });
    if same {
        return Ok(());
    }
    Err(InternalErrors::InvalidArgument(
        "Cannot start: with these images left out, the automatic grouping finds other groups, so \
         pipelines would run on other images than shown. Set a custom regex as the project's \
         grouping, or tick all groups."
            .into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups_of(names: &[&str], mode: GroupingMode) -> ImageGroups {
        let paths: Vec<&Path> = names.iter().map(Path::new).collect();
        let grouping = GroupingSettings {
            mode,
            regex: String::new(),
        };
        ImageGroups::new(&paths, &grouping, &PlateSettings::default())
    }

    fn on_groups(names: &[&str]) -> RunsOn {
        RunsOn::Groups(names.iter().map(|n| n.to_string()).collect())
    }

    #[test]
    fn a_pipeline_takes_the_images_of_its_groups_only() {
        let names = ["control_01.tif", "sample_01.tif", "control_02.tif", "x.tif"];
        let groups = groups_of(&names, GroupingMode::Auto);
        let all: Vec<(&str, usize)> = groups.groups().collect();
        assert_eq!(all, [("control", 2), ("sample", 1), ("", 1)]);
        assert_eq!(
            groups.takes(&on_groups(&["control"])),
            [true, false, true, false]
        );
        assert_eq!(
            groups.takes(&on_groups(&["sample", ""])),
            [false, true, false, true],
            "several groups, also the images in none"
        );
        assert_eq!(groups.takes(&RunsOn::EveryImage), [true; 4]);
        assert_eq!(groups.count(&on_groups(&["control", "sample"])), 3);
        assert_eq!(groups.count(&RunsOn::EveryImage), 4);
    }

    #[test]
    fn a_folder_is_its_own_images_not_those_of_folders_in_it() {
        let names = ["a.tif", "control/b.tif", "control/day2/c.tif"];
        let groups = groups_of(&names, GroupingMode::Auto);
        let on = |p: &str| RunsOn::Folders([PathBuf::from(p)].into_iter().collect());
        assert_eq!(groups.takes(&on("control")), [false, true, false]);
        assert_eq!(groups.takes(&on("")), [true, false, false]);
        assert_eq!(groups.missing(&on("sample")), ["sample"]);
        assert_eq!(runs_on_labels(&on("")), ["(root)"]);
    }

    /// Leaving images out may change the names the automatic grouping finds.
    #[test]
    fn a_part_grouped_as_the_whole_may_run() {
        let mut project = ProjectSettings::default();
        let entries = |names: &[&str]| {
            evanalyzer_cfg::settings::images_settings::ImageList(std::sync::Arc::new(
                names
                    .iter()
                    .map(|n| (PathBuf::from(n), Default::default()))
                    .collect(),
            ))
        };
        project.images.list = entries(&["control_01.tif", "sample_01.tif", "sample_02.tif"]);
        project.pipelines.push(
            serde_json::from_value(serde_json::json!({
                "id": 1, "name": "P", "description": null, "imageSource": {"CHANNEL": 0},
                "enabled": true, "steps": [], "runsOn": {"groups": ["sample"]}
            }))
            .unwrap(),
        );
        let mut part = project.clone();
        part.images.list = entries(&["sample_01.tif", "sample_02.tif"]);
        assert!(check_part_groups(&project, &part).is_ok());
        assert!(check_runs_on(&project).is_ok());
        part.images.list = entries(&["control_01.tif"]);
        assert!(
            check_runs_on(&part).is_err(),
            "the whole project is checked"
        );
    }

    #[test]
    fn the_kept_groups_follow_the_images_and_the_grouping() {
        let mut project = ProjectSettings::default();
        let add = |project: &mut ProjectSettings, name: &str| {
            Arc::make_mut(&mut project.images.list.0).insert(name.into(), Default::default());
        };
        add(&mut project, "control_01.tif");
        let first = ImageGroups::of_project(&project);
        // (Other tests group their projects at the same time.)
        assert_eq!(first.count(&RunsOn::EveryImage), 1);
        add(&mut project, "sample_01.tif");
        let second = ImageGroups::of_project(&project);
        assert_eq!(second.count(&RunsOn::EveryImage), 2);
        assert_eq!(second.count(&on_groups(&["sample"])), 1);
        project.grouping.mode = GroupingMode::Folder;
        let by_folder = ImageGroups::of_project(&project);
        assert_eq!(by_folder.count(&on_groups(&["sample"])), 0);
    }

    #[test]
    fn missing_or_unchosen_groups_are_named() {
        let groups = groups_of(&["control_01.tif"], GroupingMode::Auto);
        let mut pipeline: PipelineSettings = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "P", "description": null, "imageSource": {"CHANNEL": 0},
            "enabled": true, "steps": []
        }))
        .unwrap();
        assert_eq!(runs_on_problem(&pipeline, &groups), None, "every image");
        pipeline.runs_on = on_groups(&["control"]);
        assert_eq!(runs_on_problem(&pipeline, &groups), None);
        pipeline.runs_on = on_groups(&["control", "sample"]);
        let problem = runs_on_problem(&pipeline, &groups).unwrap();
        assert!(problem.contains("the group “sample”"), "{problem}");
        assert_eq!(
            runs_on_problem(&pipeline, &groups_of(&[], GroupingMode::Auto)),
            None,
            "a template has no images yet"
        );
        pipeline.runs_on = on_groups(&[]);
        assert!(runs_on_problem(&pipeline, &groups).is_some());
    }

    #[test]
    fn the_images_in_no_group_are_named_last() {
        assert_eq!(
            runs_on_labels(&on_groups(&["", "a", "b"])),
            ["a", "b", NO_GROUP]
        );
    }
}
