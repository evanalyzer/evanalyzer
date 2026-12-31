//! # migration_v7_to_v8
//!
//! Migrates a [`ProjectSettings`](crate::settings::project_settings::ProjectSettings)
//! document from schema version 7 to version 8.
//!
//! Version 8 adds the images a pipeline runs on (`runsOn`). Nothing in a
//! version 7 file changes: its pipelines run on every image. The step exists
//! so that an app that doesn't know the setting refuses a version 8 file
//! instead of running every pipeline on every image.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-31
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use serde_json::Value;

pub fn migrate_from_v7_to_v8(_raw: &mut Value) {}

#[cfg(test)]
mod tests {
    use crate::load_config::load_project_settings;
    use crate::settings::pipeline_settings::RunsOn;
    use crate::settings::project_settings::ProjectSettings;
    use serde_json::json;

    fn project(version: u32, pipeline: serde_json::Value) -> ProjectSettings {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = json!(version);
        raw["pipelines"] = json!([pipeline]);
        load_project_settings(raw).expect("a project")
    }

    fn pipeline() -> serde_json::Value {
        json!({
            "id": 1, "name": "P", "description": null, "imageSource": {"CHANNEL": 0},
            "enabled": true, "steps": []
        })
    }

    /// Every image is the default, and not written.
    #[test]
    fn a_version_7_pipeline_runs_on_every_image() {
        let settings = project(7, pipeline());
        assert_eq!(settings.pipelines[0].runs_on, RunsOn::EveryImage);
        let written = serde_json::to_value(&settings.pipelines[0]).unwrap();
        assert!(written.get("runsOn").is_none());
    }

    #[test]
    fn groups_and_folders_round_trip() {
        for on in [
            json!({"groups": ["", "control"]}),
            json!({"folders": ["control/day1"]}),
        ] {
            let mut raw = pipeline();
            raw["runsOn"] = on.clone();
            let settings = project(8, raw);
            let written = serde_json::to_value(&settings.pipelines[0]).unwrap();
            assert_eq!(written["runsOn"], on);
        }
    }
}
