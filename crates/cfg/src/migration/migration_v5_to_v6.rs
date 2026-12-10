//! # migration_v5_to_v6
//!
//! Migrates a [`ProjectSettings`](crate::settings::project_settings::ProjectSettings)
//! document from schema version 5 to version 6.
//!
//! Version 6 moves the grouping of the images out of the plate settings:
//! `plate.groupingMode` / `plate.groupingRegex` become
//! `grouping.mode` / `grouping.regex` - it groups the images list, every
//! results view and every export, not only the plate.
//!
//! What it groups the images into are groups (wells are one kind), so the
//! names that said "well" for them say "group":
//! - data exports: output `WELLS` -> `GROUPS`, `split` `WELL` -> `GROUP`,
//!   `timeCourse.lines` / `profile.lines` `WELL` -> `GROUP`; table format
//!   1 -> 2 (the files: `groups.csv`, the column `group`);
//! - results views: `list.rowsPerGroup` `wells` -> `groups`,
//!   `chart.groupBy` / `chart.profileLines` `Well` -> `Group`,
//!   `chart.timeLines` `Group` (a folder) -> `Folder` and `Well` -> `Group`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use serde_json::{Map, Value};

pub fn migrate_from_v5_to_v6(raw: &mut Value) {
    move_grouping(raw);
    rename_export_wells(raw);
    rename_view_wells(raw);
}

/// Sets `value[key]` to `to` where it is the string `from`.
fn rename(value: Option<&mut Value>, key: &str, from: &str, to: &str) {
    if let Some(slot) = value.and_then(|v| v.get_mut(key))
        && slot.as_str() == Some(from)
    {
        *slot = Value::String(to.into());
    }
}

/// The data exports' well names -> group names, table format 1 -> 2.
fn rename_export_wells(raw: &mut Value) {
    let Some(exports) = raw.get_mut("exports").and_then(Value::as_array_mut) else {
        return;
    };
    for export in exports {
        if export.get("tableFormat").and_then(Value::as_u64) == Some(1) {
            export["tableFormat"] = Value::from(2);
        }
        let Some(entries) = export.get_mut("entries").and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in entries {
            if let Some(outputs) = entry.get_mut("outputs").and_then(Value::as_array_mut) {
                for output in outputs {
                    if output.as_str() == Some("WELLS") {
                        *output = Value::String("GROUPS".into());
                    }
                }
            }
            rename(Some(entry), "split", "WELL", "GROUP");
            rename(entry.get_mut("timeCourse"), "lines", "WELL", "GROUP");
            rename(entry.get_mut("profile"), "lines", "WELL", "GROUP");
        }
    }
}

/// The results views' well names -> group names.
fn rename_view_wells(raw: &mut Value) {
    let Some(views) = raw
        .get_mut("resultsViews")
        .and_then(|v| v.get_mut("views"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for view in views {
        let Some(settings) = view.get_mut("settings") else {
            continue;
        };
        rename(settings.get_mut("list"), "rowsPerGroup", "wells", "groups");
        let chart = settings.get_mut("chart");
        if let Some(chart) = chart {
            rename(Some(chart), "groupBy", "Well", "Group");
            rename(Some(chart), "profileLines", "Well", "Group");
            // In this order: the old `Group` (a folder) first.
            rename(Some(chart), "timeLines", "Group", "Folder");
            rename(Some(chart), "timeLines", "Well", "Group");
        }
    }
}

/// `plate.groupingMode` / `plate.groupingRegex` -> `grouping.mode` /
/// `grouping.regex`; a project without them gets no `grouping` (the
/// default).
pub(crate) fn move_grouping(raw: &mut Value) {
    let Some(root) = raw.as_object_mut() else {
        return;
    };
    let Some(plate) = root.get_mut("plate").and_then(Value::as_object_mut) else {
        return;
    };
    let mut grouping = Map::new();
    if let Some(mode) = plate.remove("groupingMode") {
        grouping.insert("mode".into(), mode);
    }
    if let Some(regex) = plate.remove("groupingRegex") {
        grouping.insert("regex".into(), regex);
    }
    if !grouping.is_empty() {
        root.insert("grouping".into(), Value::Object(grouping));
    }
}

#[cfg(test)]
mod tests {
    use crate::load_config::load_project_settings;
    use crate::settings::grouping_settings::GroupingMode;
    use crate::settings::project_settings::ProjectSettings;

    /// A version 5 project's plate grouping is the project's grouping;
    /// the plate keeps its other values.
    #[test]
    fn the_plate_grouping_becomes_the_projects_grouping() {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(5);
        raw.as_object_mut().unwrap().remove("grouping");
        raw["plate"]["groupingMode"] = serde_json::json!("CUSTOM");
        raw["plate"]["groupingRegex"] = serde_json::json!("^(.*)_()()([0-9]+)");
        raw["plate"]["plateSize"] = serde_json::json!("PLATE8X12");

        let settings = load_project_settings(raw).expect("a version 5 project");
        assert_eq!(settings.grouping.mode, GroupingMode::Custom);
        assert_eq!(settings.grouping.regex, "^(.*)_()()([0-9]+)");
        assert_eq!(
            settings.plate.plate_size,
            crate::settings::plate_settings::PlateSize::Plate8x12
        );
        let saved = serde_json::to_value(&settings).unwrap();
        assert!(saved["plate"].get("groupingMode").is_none());
    }

    /// The exports' and views' well names become group names; other values
    /// stay.
    #[test]
    fn wells_become_groups_in_exports_and_views() {
        let mut raw = serde_json::json!({
            "exports": [{ "tableFormat": 1, "entries": [
                { "kind": "DATA", "outputs": ["OBJECTS", "WELLS", "PLATE"], "split": "WELL",
                  "timeCourse": { "lines": "WELL" }, "profile": { "lines": "WELL" } },
                { "kind": "DATA", "outputs": ["WELL_GRID"], "split": "IMAGE",
                  "timeCourse": { "lines": "FOLDER" } }
            ]}],
            "resultsViews": { "views": [
                { "settings": { "list": { "rowsPerGroup": "wells" },
                  "chart": { "groupBy": "Well", "timeLines": "Well", "profileLines": "Well" } } },
                { "settings": { "list": { "rowsPerGroup": "folders" },
                  "chart": { "groupBy": "WellRow", "timeLines": "Group" } } },
                { "settings": null }
            ]}
        });
        super::migrate_from_v5_to_v6(&mut raw);
        let export = &raw["exports"][0];
        assert_eq!(export["tableFormat"], 2);
        let data = &export["entries"][0];
        assert_eq!(
            data["outputs"],
            serde_json::json!(["OBJECTS", "GROUPS", "PLATE"])
        );
        assert_eq!(data["split"], "GROUP");
        assert_eq!(data["timeCourse"]["lines"], "GROUP");
        assert_eq!(data["profile"]["lines"], "GROUP");
        let other = &export["entries"][1];
        assert_eq!(other["outputs"], serde_json::json!(["WELL_GRID"]));
        assert_eq!(other["split"], "IMAGE");
        assert_eq!(other["timeCourse"]["lines"], "FOLDER");

        let views = &raw["resultsViews"]["views"];
        assert_eq!(views[0]["settings"]["list"]["rowsPerGroup"], "groups");
        assert_eq!(views[0]["settings"]["chart"]["groupBy"], "Group");
        assert_eq!(views[0]["settings"]["chart"]["timeLines"], "Group");
        assert_eq!(views[0]["settings"]["chart"]["profileLines"], "Group");
        assert_eq!(views[1]["settings"]["list"]["rowsPerGroup"], "folders");
        assert_eq!(views[1]["settings"]["chart"]["groupBy"], "WellRow");
        assert_eq!(views[1]["settings"]["chart"]["timeLines"], "Folder");
    }
}
