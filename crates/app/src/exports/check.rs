//! # check
//!
//! What is wrong with a project's exports (`docs/dev/exports.md` §1.4):
//! errors a run refuses, warnings about what probably isn't meant. Needs
//! only the project - what a run's results hold is checked when it runs.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-24
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::naming;
use crate::exports::jobs::{TableExport, TableRows};
use crate::modules::Severity;
use crate::results::Column;
use evanalyzer_cfg::core_types::{is_contained_rel_path, is_file_name_part};
use evanalyzer_cfg::settings::export_settings::{
    CURRENT_TABLE_FORMAT, ExportAggregation, ExportEntry, ExportSettings, OutputLocation,
    ScriptExport, ScriptRunner, SplitInto, TableFileFormat, TableSplit, TimeCourseLineKind,
    TimeCourseTableLayout,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::collections::{BTreeMap, BTreeSet};

/// One problem of a project's exports.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportProblem {
    pub severity: Severity,
    /// The export's id (`None`: about the exports as a whole).
    pub export: Option<u32>,
    /// The entry's place in the export (0 the first), if it is about one.
    pub entry: Option<usize>,
    pub message: String,
}

/// The problems of `project`'s exports, export by export, entry by entry.
pub fn check_exports(project: &ProjectSettings) -> Vec<ExportProblem> {
    let mut problems = Vec::new();
    let exports = &project.exports;

    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for export in exports {
        let mut at = |severity, entry, message: String| {
            problems.push(ExportProblem {
                severity,
                export: Some(export.id),
                entry,
                message,
            })
        };
        if !ids.insert(export.id) {
            at(
                Severity::Error,
                None,
                format!("another export has the id {}", export.id),
            );
        }
        let name = export.name.trim();
        if !name.is_empty() && !names.insert(name.to_lowercase()) {
            at(
                Severity::Error,
                None,
                format!("another export is called “{name}”"),
            );
        }
        check_one(export, Some(project), &mut at);
    }
    check_names_across(exports, &mut problems);
    problems
}

/// The problems of one export on its own - what a run checks (it has no
/// project to compare names with others or to know its classes).
pub fn check_export(export: &ExportSettings) -> Vec<ExportProblem> {
    let mut problems = Vec::new();
    check_one(export, None, &mut |severity, entry, message| {
        problems.push(ExportProblem {
            severity,
            export: Some(export.id),
            entry,
            message,
        })
    });
    problems
}

/// What is wrong with `export` itself; with `project` also classes and
/// columns the project doesn't have.
fn check_one(
    export: &ExportSettings,
    project: Option<&ProjectSettings>,
    at: &mut impl FnMut(Severity, Option<usize>, String),
) {
    if export.name.trim().is_empty() {
        at(Severity::Error, None, "has no name".into());
    }
    if !is_file_name_part(export.prefix.trim()) {
        at(
            Severity::Error,
            None,
            format!("the prefix “{}” isn't usable in a file name", export.prefix),
        );
    }
    check_output(export, at);
    if export.table_format != CURRENT_TABLE_FORMAT {
        at(
            Severity::Error,
            None,
            format!(
                "table format {} is unknown - this app writes table format {CURRENT_TABLE_FORMAT}",
                export.table_format
            ),
        );
    }
    for (i, entry) in export.entries.iter().enumerate() {
        check_entry(project, entry, &mut |severity, message| {
            at(severity, Some(i), message)
        });
    }
    check_names_within(export, at);
}

fn check_output(export: &ExportSettings, at: &mut impl FnMut(Severity, Option<usize>, String)) {
    let folder = export.output.folder.trim();
    let has_up = folder.split(['/', '\\']).any(|part| part == "..");
    match export.output.location {
        OutputLocation::ResultsFolder => {
            if !folder.is_empty() && !is_contained_rel_path(folder) {
                at(
                    Severity::Error,
                    None,
                    format!("the folder “{folder}” isn't a folder inside the results folder"),
                );
            }
        }
        OutputLocation::FixedFolder => {
            if folder.is_empty() {
                at(
                    Severity::Error,
                    None,
                    "a fixed folder needs its path".into(),
                );
            } else if has_up || folder.contains('\0') {
                at(
                    Severity::Error,
                    None,
                    format!("the folder “{folder}” can't contain “..”"),
                );
            } else if !is_contained_rel_path(folder) {
                at(
                    Severity::Warning,
                    None,
                    format!(
                        "the folder “{folder}” is an absolute path - it won't be found when the \
                         project is used on another computer"
                    ),
                );
            }
        }
    }
}

fn check_entry(
    project: Option<&ProjectSettings>,
    entry: &ExportEntry,
    at: &mut impl FnMut(Severity, String),
) {
    let own_name = match entry {
        ExportEntry::Data(data) => {
            if data.outputs.is_empty() {
                at(Severity::Error, "tick at least one output".into());
            }
            // Each output as the runner writes it - a problem several
            // outputs share is said once, naming them.
            let mut said: Vec<(Severity, String, Vec<String>)> = Vec::new();
            for (_, job) in crate::exports::jobs::jobs_of(data) {
                if let crate::exports::jobs::Job::Table(table) = &job {
                    let name = naming::job_name(&job);
                    check_table(table, &mut |severity, message| match said
                        .iter_mut()
                        .find(|(s, m, _)| *s == severity && *m == message)
                    {
                        Some((.., names)) => names.push(name.clone()),
                        None => said.push((severity, message, vec![name.clone()])),
                    });
                }
            }
            for (severity, message, names) in said {
                at(severity, format!("{}: {message}", names.join(", ")));
            }
            check_classes(project, data.classes.as_deref(), at);
            let linked: Vec<u32> = data
                .children
                .iter()
                .flat_map(|link| [link.parent, link.child])
                .chain(data.parents.iter().copied())
                .collect();
            if !linked.is_empty() {
                check_classes(project, Some(&linked), at);
            }
            check_columns(project, data.columns.as_deref(), at);
            Some(&data.name)
        }
        ExportEntry::DrawnImages(drawn) => {
            check_classes(project, drawn.classes.as_deref(), at);
            if drawn.max_side < 16 {
                at(
                    Severity::Error,
                    format!(
                        "the images can't be smaller than 16 px (max side {})",
                        drawn.max_side
                    ),
                );
            }
            Some(&drawn.name)
        }
        ExportEntry::LabelImages(labels) => {
            check_classes(project, labels.classes.as_deref(), at);
            if project.is_some_and(|p| !p.results_storage.store_object_masks) {
                at(
                    Severity::Warning,
                    "label images need the objects' masks - the project doesn't store them \
                     (Project settings), so new analyses have none"
                        .into(),
                );
            }
            Some(&labels.name)
        }
        // A newer version's entry: the export can't run here - never
        // half of it, a script after it may need its files.
        ExportEntry::Unknown(_) => {
            let kind = crate::exports::unknown_kind(entry).unwrap_or_default();
            at(
                Severity::Error,
                match kind {
                    "" => format!("this entry {}", crate::exports::NEEDS_NEWER),
                    kind => format!("this “{kind}” entry {}", crate::exports::NEEDS_NEWER),
                },
            );
            None
        }
        ExportEntry::Script(script) if script.runner == ScriptRunner::Internal => {
            if script.code.trim().is_empty() {
                at(Severity::Error, "the script has no code yet".into());
            }
            // The first few: one mistake often makes several.
            let problems = crate::exports::internal_script::problems(&script.code);
            for p in problems.iter().take(3) {
                at(Severity::Error, format!("script {p}"));
            }
            if problems.len() > 3 {
                at(
                    Severity::Error,
                    format!("script: {} more problems", problems.len() - 3),
                );
            }
            check_script_output(script, at);
            None
        }
        ExportEntry::Script(script) => {
            let file = script.file.trim().replace('\\', "/");
            if file.is_empty() {
                at(Severity::Error, "no script picked yet".into());
            } else if !is_contained_rel_path(&file) || !file.starts_with("scripts/") {
                at(
                    Severity::Error,
                    format!(
                        "the script “{}” has to be in the project's scripts folder",
                        script.file
                    ),
                );
            }
            check_script_output(script, at);
            None
        }
    };
    if let Some(name) = own_name
        && !is_file_name_part(name.trim())
    {
        at(
            Severity::Error,
            format!("the name “{name}” isn't usable in a file name"),
        );
    }
}

fn check_script_output(script: &ScriptExport, at: &mut impl FnMut(Severity, String)) {
    if !is_file_name_part(script.output.trim()) {
        at(
            Severity::Error,
            format!(
                "the output folder “{}” has to be a single folder name",
                script.output
            ),
        );
    }
}

fn check_table(table: &TableExport, at: &mut impl FnMut(Severity, String)) {
    let grouped = matches!(
        table.rows,
        TableRows::Image
            | TableRows::Group
            | TableRows::Folder
            | TableRows::Track
            | TableRows::TimePoint
    );
    if grouped && table.aggregations.is_empty() {
        at(
            Severity::Error,
            "grouped rows need at least one aggregation".into(),
        );
    }
    if table.split_into == SplitInto::Sheets && table.format == TableFileFormat::Csv {
        at(
            Severity::Error,
            "sheets need XLSX - a CSV file has none".into(),
        );
    }
    if table.transposed
        && !matches!(
            table.rows,
            TableRows::Object | TableRows::Image | TableRows::Group | TableRows::Folder
        )
    {
        at(
            Severity::Error,
            "transposed (classes side by side) is for object, image, well or folder rows only"
                .into(),
        );
    }
    if table.transposed && table.split == TableSplit::Class {
        at(
            Severity::Warning,
            "transposed and one file per class: each file has a single class".into(),
        );
    }
    if (!table.children.is_empty() || !table.parents.is_empty())
        && matches!(
            table.rows,
            TableRows::Track
                | TableRows::Measurement
                | TableRows::TimePoint
                | TableRows::ProfilePosition
        )
    {
        at(
            Severity::Warning,
            "children and linked objects are for tables of objects, images, wells and folders - left out".into(),
        );
    }
    if table.planes != Default::default()
        && matches!(table.rows, TableRows::Track | TableRows::ProfilePosition)
    {
        at(
            Severity::Warning,
            "z-planes and time points are for tables of objects, images, wells, folders, measurements and time points - tracks and profiles span them".into(),
        );
    }
    for range in [table.planes.z, table.planes.t].into_iter().flatten() {
        if range.from > range.to {
            at(
                Severity::Error,
                format!("a plane range from {} to {} is empty", range.from, range.to),
            );
        }
    }
    if table.time_course.is_some() && table.rows != TableRows::TimePoint {
        at(
            Severity::Error,
            "time course options are for a table of time points only".into(),
        );
    }
    if table.profile.is_some() && table.rows != TableRows::ProfilePosition {
        at(
            Severity::Error,
            "profile options are for a table of profile positions only".into(),
        );
    }
    if table.rows == TableRows::ProfilePosition
        && table
            .profile
            .as_ref()
            .is_none_or(|p| p.key.trim().is_empty())
    {
        at(
            Severity::Error,
            "pick the profile measurement (e.g. a Sholl analysis)".into(),
        );
    }
    if let (TableRows::TimePoint, Some(course)) = (table.rows, &table.time_course)
        && course.layout != TimeCourseTableLayout::Long
    {
        if course.lines == TimeCourseLineKind::Track {
            at(
                Severity::Error,
                "a wide time course per track would have a column per track - lay it out long"
                    .into(),
            );
        }
        if table.split != TableSplit::None {
            at(
                Severity::Error,
                "a wide time course is one file - no split".into(),
            );
        }
    }
    if table
        .aggregations
        .iter()
        .any(|a| matches!(a, ExportAggregation::Q1 | ExportAggregation::Q3))
        && matches!(
            table.rows,
            TableRows::Image | TableRows::Group | TableRows::Folder
        )
    {
        at(
            Severity::Warning,
            "q1/q3 are for time courses and tracks - left out of these rows".into(),
        );
    }
    if let Some(regex) = &table.group_regex
        && let Err(e) = regex::Regex::new(regex)
    {
        at(
            Severity::Error,
            format!("the group regex “{regex}” doesn't work: {e}"),
        );
    }
    if table.tracks.is_some() && table.rows != TableRows::Track {
        at(
            Severity::Error,
            "track options are for a table of tracks only".into(),
        );
    }
    let fits = match table.split {
        TableSplit::None => true,
        TableSplit::Image => !matches!(table.rows, TableRows::Group | TableRows::Folder),
        TableSplit::Group => table.rows != TableRows::Folder,
        TableSplit::Folder => table.rows != TableRows::Group,
        TableSplit::Class => table.rows != TableRows::Measurement,
    };
    if !fits {
        at(
            Severity::Error,
            format!(
                "a table of {:?} rows can't be split by {:?}",
                table.rows, table.split
            )
            .to_lowercase(),
        );
    }
}

/// Class ids the project doesn't have - a class can be added later, so a
/// warning.
fn check_classes(
    project: Option<&ProjectSettings>,
    classes: Option<&[u32]>,
    at: &mut impl FnMut(Severity, String),
) {
    if classes.is_some_and(<[u32]>::is_empty) {
        at(
            Severity::Error,
            "no class picked - it would write nothing (leave classes out for all)".into(),
        );
        return;
    }
    let (Some(classes), Some(project)) = (classes, project) else {
        return;
    };
    let known: BTreeSet<u32> = project
        .classification
        .classes()
        .iter()
        .map(|c| c.id)
        .collect();
    let unknown: Vec<String> = classes
        .iter()
        .filter(|id| !known.contains(id))
        .map(|id| id.to_string())
        .collect();
    if !unknown.is_empty() {
        at(
            Severity::Warning,
            format!("the project has no class {}", unknown.join(", ")),
        );
    }
}

/// Column keys that aren't any - measurements depend on the run, only their
/// key's form is checked here.
fn check_columns(
    project: Option<&ProjectSettings>,
    columns: Option<&[String]>,
    at: &mut impl FnMut(Severity, String),
) {
    let (Some(columns), Some(project)) = (columns, project) else {
        return;
    };
    let classes = project.classification.classes();
    let unknown: Vec<&str> = columns
        .iter()
        .filter(|key| {
            Column::from_key(key, classes).is_none() && Column::measurement_key(key).is_none()
        })
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        at(
            Severity::Warning,
            format!("unknown columns: {}", unknown.join(", ")),
        );
    }
}

/// Two entries of one export writing the same name.
fn check_names_within(
    export: &ExportSettings,
    at: &mut impl FnMut(Severity, Option<usize>, String),
) {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (i, entry) in export.entries.iter().enumerate() {
        let names = match entry {
            ExportEntry::Script(_) => vec![naming::script_output_at(export, i)],
            other => naming::entry_names(other),
        };
        for name in names {
            match seen.insert(name.clone(), i) {
                Some(first) if first == i => at(
                    Severity::Error,
                    Some(i),
                    format!("writes “{name}” twice - tick each output once"),
                ),
                Some(first) => at(
                    Severity::Error,
                    Some(i),
                    format!(
                        "writes “{name}” like entry {} - give one of them a name",
                        first + 1
                    ),
                ),
                None => {}
            }
        }
    }
}

/// Two exports writing the same name into the same folder.
fn check_names_across(exports: &[ExportSettings], problems: &mut Vec<ExportProblem>) {
    let mut seen: BTreeMap<(String, String), u32> = BTreeMap::new();
    for export in exports {
        let folder = (
            matches!(export.output.location, OutputLocation::FixedFolder),
            export
                .output
                .folder
                .trim()
                .trim_end_matches(['/', '\\'])
                .replace('\\', "/"),
        );
        let folder = format!("{}:{}", folder.0, folder.1);
        let mut own = BTreeSet::new();
        let names = export
            .entries
            .iter()
            .enumerate()
            .flat_map(|(i, entry)| match entry {
                ExportEntry::Script(_) => vec![naming::script_output_at(export, i)],
                other => naming::entry_names(other),
            });
        for name in names {
            let name = naming::with_prefix(export, &name);
            if !own.insert(name.clone()) {
                continue;
            }
            match seen.get(&(folder.clone(), name.clone())) {
                Some(&other) if other != export.id => problems.push(ExportProblem {
                    severity: Severity::Error,
                    export: Some(export.id),
                    entry: None,
                    message: format!(
                        "writes “{name}” into the same folder as export {other} - give one of \
                         them a prefix or another folder"
                    ),
                }),
                _ => {
                    seen.insert((folder.clone(), name), export.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project(exports: serde_json::Value) -> ProjectSettings {
        ProjectSettings {
            exports: serde_json::from_value(exports).unwrap(),
            ..Default::default()
        }
    }

    fn messages(project: &ProjectSettings) -> Vec<(Severity, String)> {
        check_exports(project)
            .into_iter()
            .map(|p| (p.severity, p.message))
            .collect()
    }

    fn errors(project: &ProjectSettings) -> Vec<String> {
        messages(project)
            .into_iter()
            .filter(|(s, _)| *s == Severity::Error)
            .map(|(_, m)| m)
            .collect()
    }

    #[test]
    fn a_sound_export_has_no_problems() {
        let project = project(json!([{
            "id": 1, "name": "Per image", "prefix": "exp1",
            "entries": [
                { "kind": "DATA", "outputs": ["OBJECTS"], "split": "IMAGE" },
                { "kind": "DATA", "outputs": ["IMAGES"], "name": "per_image" },
                { "kind": "DRAWN_IMAGES" },
                { "kind": "SCRIPT", "runner": "R", "file": "scripts/a.R" }
            ]
        }]));
        assert_eq!(messages(&project), vec![]);
    }

    #[test]
    fn names_and_ids_are_unique_and_names_not_empty() {
        let project = project(json!([
            { "id": 1, "name": "Tables" },
            { "id": 1, "name": "tables " },
            { "id": 2, "name": " " }
        ]));
        let errors = errors(&project);
        assert!(errors.contains(&"another export has the id 1".to_string()));
        assert!(errors.contains(&"another export is called “tables”".to_string()));
        assert!(errors.contains(&"has no name".to_string()));
    }

    #[test]
    fn folders_stay_where_they_belong() {
        let up = project(json!([{ "id": 1, "name": "a",
            "output": { "location": "FIXED_FOLDER", "folder": "../outside" } }]));
        assert_eq!(errors(&up), ["the folder “../outside” can't contain “..”"]);

        let absolute = project(json!([{ "id": 1, "name": "a",
            "output": { "location": "FIXED_FOLDER", "folder": "/data/exports" } }]));
        assert_eq!(messages(&absolute)[0].0, Severity::Warning);

        let none = project(json!([{ "id": 1, "name": "a",
            "output": { "location": "FIXED_FOLDER", "folder": "" } }]));
        assert_eq!(errors(&none), ["a fixed folder needs its path"]);

        let results_up = project(json!([{ "id": 1, "name": "a",
            "output": { "location": "RESULTS_FOLDER", "folder": "../x" } }]));
        assert_eq!(errors(&results_up).len(), 1);
    }

    #[test]
    fn a_prefix_or_name_with_a_separator_is_refused() {
        let project = project(json!([{ "id": 1, "name": "a", "prefix": "a/b",
            "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"], "name": "x/y" }] }]));
        assert_eq!(errors(&project).len(), 2);
    }

    #[test]
    fn tables_are_checked_for_what_fits_together() {
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "aggregations": [], "name": "a" },
            { "kind": "DATA", "outputs": ["OBJECTS"], "splitInto": "SHEETS", "name": "b" },
            { "kind": "DATA", "outputs": ["GROUPS"], "split": "IMAGE", "name": "d" },
            { "kind": "DATA", "outputs": ["MEASUREMENTS"], "split": "CLASS", "name": "e" }
        ]}]));
        let problems = check_exports(&project);
        let entries: Vec<Option<usize>> = problems.iter().map(|p| p.entry).collect();
        assert_eq!(entries, [Some(0), Some(1), Some(2), Some(3)]);
    }

    /// Object rows ignore the (defaulted) aggregations - no error.
    #[test]
    fn object_rows_keep_their_default_aggregation_without_error() {
        let project = project(json!([{ "id": 1, "name": "a",
            "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] }]));
        assert_eq!(messages(&project), vec![]);
    }

    #[test]
    fn a_script_has_to_be_in_the_scripts_folder() {
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "SCRIPT", "runner": "R", "file": "a.R" },
            { "kind": "SCRIPT", "runner": "PYTHON", "file": "scripts/../../x.py", "output": "o" },
            { "kind": "SCRIPT", "runner": "R", "file": "scripts/b.R", "output": "x/y" }
        ]}]));
        assert_eq!(errors(&project).len(), 3);

        let none = self::project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "SCRIPT", "runner": "PYTHON" }
        ]}]));
        assert_eq!(errors(&none), ["no script picked yet"]);
    }

    /// Its code is checked like in the editor; what another runner would use
    /// (kept for switching back) isn't looked at; two internal ones write into script, script_2.
    #[test]
    fn an_internal_script_is_checked_before_it_runs() {
        let fine = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": "import pandas as pd\nx = pd.read_csv('a.csv')\n" },
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": "print(1)\n", "file": "../a.py" },
            { "kind": "SCRIPT", "runner": "R", "file": "scripts/a.R", "code": "import numpy\n" }
        ]}]));
        assert_eq!(errors(&fine), Vec::<String>::new());

        let wrong = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": "import numpy\n" },
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": "" }
        ]}]));
        let found = errors(&wrong);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0] == "script line 1, column 8: module 'numpy' is not supported internally",
            "{found:?}"
        );
        assert_eq!(found[1], "the script has no code yet");
    }

    #[test]
    fn two_entries_writing_the_same_name_are_refused() {
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"] },
            { "kind": "DATA", "outputs": ["OBJECTS"], "classes": [2] }
        ]}]));
        assert_eq!(
            errors(&project),
            ["writes “objects” like entry 1 - give one of them a name"]
        );
    }

    #[test]
    fn two_exports_writing_the_same_name_into_one_folder_are_refused() {
        let clash = project(json!([
            { "id": 1, "name": "a", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] },
            { "id": 2, "name": "b", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] }
        ]));
        assert_eq!(errors(&clash).len(), 1);

        let prefixed = project(json!([
            { "id": 1, "name": "a", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] },
            { "id": 2, "name": "b", "prefix": "b", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] }
        ]));
        assert_eq!(errors(&prefixed), Vec::<String>::new());
    }

    /// Each combination that can't work, or not as meant, with its own
    /// message - and nothing else about it.
    #[test]
    fn every_wrong_table_setting_has_its_message() {
        use Severity::{Error, Warning};
        for (entry, severity, expected) in [
            (json!({ "outputs": [] }), Error, "tick at least one output"),
            (
                json!({ "outputs": ["OBJECTS"], "classes": [] }),
                Error,
                "no class picked",
            ),
            (
                json!({ "outputs": ["OBJECTS"], "transposed": true, "split": "CLASS" }),
                Warning,
                "each file has a single class",
            ),
            (
                json!({ "outputs": ["OBJECTS"], "planes": { "z": { "from": 4, "to": 2 } } }),
                Error,
                "a plane range from 4 to 2 is empty",
            ),
            (
                json!({ "outputs": ["PROFILE"] }),
                Error,
                "pick the profile measurement",
            ),
            (
                json!({ "outputs": ["TIME_COURSE"],
                    "timeCourse": { "layout": "WIDE", "lines": "TRACK" } }),
                Error,
                "a column per track",
            ),
            (
                json!({ "outputs": ["TIME_COURSE"], "split": "IMAGE",
                    "timeCourse": { "layout": "WIDE" } }),
                Error,
                "a wide time course is one file",
            ),
            (
                json!({ "outputs": ["IMAGES"], "aggregations": ["Q1"] }),
                Warning,
                "q1/q3 are for time courses and tracks",
            ),
            (
                json!({ "outputs": ["GROUPS"], "groupRegex": "(" }),
                Error,
                "the group regex “(” doesn't work",
            ),
            (
                json!({ "outputs": ["FOLDERS"], "split": "GROUP" }),
                Error,
                "can't be split by group",
            ),
        ] {
            let mut entry = entry;
            entry["kind"] = json!("DATA");
            let shown = entry.to_string();
            let project = project(json!([{ "id": 1, "name": "a", "entries": [entry] }]));
            let found = messages(&project);
            assert_eq!(found.len(), 1, "{shown}: {found:?}");
            assert_eq!(found[0].0, severity, "{shown}");
            assert!(found[0].1.contains(expected), "{shown}: {found:?}");
        }
    }

    /// Linked classes the project doesn't have, and links where rows have
    /// none; images too small to draw.
    #[test]
    fn links_and_drawn_images_are_checked() {
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "DATA", "outputs": ["TRACKS"],
              "children": [{ "parent": 41, "child": 42 }], "parents": [43] },
            { "kind": "DRAWN_IMAGES", "maxSide": 8 }
        ]}]));
        let found = messages(&project);
        assert!(
            found.iter().any(|(s, m)| *s == Severity::Warning
                && m.contains("children and linked objects are for tables")),
            "{found:?}"
        );
        assert!(
            found.contains(&(
                Severity::Warning,
                "the project has no class 41, 42, 43".into()
            )),
            "{found:?}"
        );
        assert_eq!(
            errors(&project),
            ["the images can't be smaller than 16 px (max side 8)"]
        );
    }

    /// Label images need stored masks: warned about where the project has
    /// them off.
    #[test]
    fn label_images_without_stored_masks_are_warned_about() {
        let mut project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "LABEL_IMAGES" }
        ]}]));
        assert!(messages(&project).is_empty(), "{:?}", messages(&project));
        project.results_storage.store_object_masks = false;
        let found = messages(&project);
        assert!(
            matches!(found.as_slice(), [(Severity::Warning, m)] if m.contains("masks")),
            "{found:?}"
        );
    }

    /// A script with many mistakes says the first three and how many more.
    #[test]
    fn a_script_with_many_mistakes_says_the_first() {
        let code = "import numpy\nimport os2\nimport tkinter\nimport socket\nimport flask\n";
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": code }
        ]}]));
        let errors = errors(&project);
        assert_eq!(errors.len(), 4, "{errors:?}");
        assert_eq!(errors[3], "script: 2 more problems");
    }

    #[test]
    fn unknown_classes_and_columns_are_warnings() {
        let project = project(json!([{ "id": 1, "name": "a", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "classes": [42],
              "columns": ["count", "area_nm2", "measurement:threshold_x", "no_such_column"] }
        ]}]));
        let messages = messages(&project);
        assert_eq!(messages.len(), 2);
        assert!(messages.iter().all(|(s, _)| *s == Severity::Warning));
        assert!(messages[1].1.contains("no_such_column"));
        assert!(!messages[1].1.contains("count"));
    }

    /// An entry a newer version wrote: its export can't run here (an
    /// error at that entry, naming its kind) - the other exports are fine.
    #[test]
    fn an_entry_of_a_newer_version_keeps_its_export_from_running() {
        let exports: Vec<ExportSettings> = serde_json::from_value(serde_json::json!([
            { "id": 1, "name": "New", "entries": [
                { "kind": "DATA", "outputs": ["IMAGES"] },
                { "kind": "CHART", "file": "plot.svg" }
            ]},
            { "id": 2, "name": "Old", "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"] }] }
        ]))
        .unwrap();
        let problems = check_export(&exports[0]);
        assert!(
            problems.iter().any(|p| p.severity == Severity::Error
                && p.message.contains("“CHART” entry needs a newer version")),
            "{problems:?}"
        );
        assert!(check_export(&exports[1]).is_empty());
    }

    #[test]
    fn an_unknown_table_format_is_refused() {
        let project = project(json!([{ "id": 1, "name": "a", "tableFormat": 3 }]));
        assert_eq!(errors(&project).len(), 1);
    }

    /// The problems `check_table` finds in a table given as its JSON.
    fn table_problems(table: serde_json::Value) -> Vec<(Severity, String)> {
        let table: crate::exports::jobs::TableExport = serde_json::from_value(table).unwrap();
        let mut found = Vec::new();
        check_table(&table, &mut |severity, message| {
            found.push((severity, message))
        });
        found
    }

    /// Options of one kind of table on another are errors; planes on
    /// tracks and profiles a warning (they span them).
    #[test]
    fn a_tables_options_are_for_its_kind_of_rows_only() {
        let found = table_problems(json!({ "rows": "TRACK", "transposed": true,
            "timeCourse": {}, "profile": { "key": "k" },
            "planes": { "t": { "from": 0, "to": 1 } } }));
        let messages: Vec<&str> = found.iter().map(|(_, m)| m.as_str()).collect();
        assert!(
            messages.contains(
                &"transposed (classes side by side) is for object, image, well or folder rows only"
            ),
            "{messages:?}"
        );
        assert!(messages.contains(&"time course options are for a table of time points only"));
        assert!(messages.contains(&"profile options are for a table of profile positions only"));
        assert!(found.iter().any(|(s, m)| *s == Severity::Warning
            && m.starts_with("z-planes and time points are for tables")));

        let found = table_problems(json!({ "rows": "OBJECT", "tracks": {} }));
        assert_eq!(
            found,
            [(
                Severity::Error,
                "track options are for a table of tracks only".to_string()
            )]
        );
        // Of their own kind: fine.
        assert!(table_problems(json!({ "rows": "TRACK", "tracks": {} })).is_empty());
        assert!(table_problems(json!({ "rows": "TIME_POINT", "timeCourse": {} })).is_empty());
    }

    /// A problem several outputs of one entry share is said once, naming
    /// them all.
    #[test]
    fn a_problem_of_several_outputs_is_said_once() {
        let project = project(json!([{ "id": 1, "name": "Both", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES", "GROUPS"], "aggregations": [] }
        ]}]));
        let errors = errors(&project);
        let shared: Vec<&String> = errors
            .iter()
            .filter(|m| m.contains("grouped rows need at least one aggregation"))
            .collect();
        assert_eq!(shared.len(), 1, "{errors:?}");
        assert!(
            shared[0].contains("images") && shared[0].contains(", "),
            "both outputs named: {}",
            shared[0]
        );
    }

    /// One entry writing a name twice.
    #[test]
    fn an_entry_writing_a_name_twice_is_an_error() {
        let project = project(json!([{ "id": 1, "name": "Twice", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES", "IMAGES"] }
        ]}]));
        assert!(
            errors(&project)
                .iter()
                .any(|m| m.contains("twice - tick each output once")),
            "{:?}",
            errors(&project)
        );
    }
}
