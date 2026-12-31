//! # load_config
//!
//! Shared machinery for loading versioned, on-disk JSON documents (project
//! files, AI training settings, ...) and migrating older schema versions
//! forward before the final typed deserialize.
//!
//! Migrating the raw [`serde_json::Value`] first - rather than deserializing
//! straight into the target struct and patching it up afterwards - is what
//! lets a migration step handle a real breaking change (a renamed field, a
//! restructured shape), not just additive `#[serde(default)]` fields: the old
//! JSON never has to successfully deserialize into the *current* struct shape
//! on its own.
//!
//! Deliberately not `include!()`-d by `build.rs` (unlike `settings::*`) - it
//! only needs to exist in the real library build, not the build-script's
//! schema-generation copy.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-08-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::core_types::InternalErrors;
use crate::load_problems::project_problems;
use crate::migration::migration_v1_to_v2::migrate_from_v1_to_v2;
use crate::migration::migration_v2_to_v3::migrate_from_v2_to_v3;
use crate::migration::migration_v3_to_v4::migrate_from_v3_to_v4;
use crate::migration::migration_v4_to_v5::migrate_from_v4_to_v5;
use crate::migration::migration_v5_to_v6::migrate_from_v5_to_v6;
use crate::migration::migration_v6_to_v7::migrate_from_v6_to_v7;
use crate::migration::migration_v7_to_v8::migrate_from_v7_to_v8;
use crate::settings::ai_learning_settings::AiLearningSettings;
use crate::settings::deep_learning_settings::{
    CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION, DeepLearningSettings,
};
use crate::settings::project_settings::ProjectSettings;
use crate::{CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION, CURRENT_PROJECT_SCHEMA_VERSION};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Migration steps for [`ProjectSettings`], keyed on the version they migrate
/// *from*: index 0 migrates version 0 (pre-versioning legacy files) to 1, etc.
/// Each step's actual logic lives in its own `crate::migration::migration_vN_to_vM`
/// module - this list only wires them in, so a legacy step can be dropped later
/// by deleting its module and this one line, without touching anything else here.
const PROJECT_MIGRATIONS: &[MigrationStep] = &[
    |_raw| {}, // 0 -> 1: nothing to do yet
    migrate_from_v1_to_v2,
    migrate_from_v2_to_v3,
    migrate_from_v3_to_v4,
    migrate_from_v4_to_v5,
    migrate_from_v5_to_v6,
    migrate_from_v6_to_v7,
    migrate_from_v7_to_v8,
];

/// Loads a [`ProjectSettings`] from its raw on-disk JSON, migrating it
/// forward from whatever `schemaVersion` it was written with.
///
/// Its error is serde's first, without its place - a caller with the
/// file's text uses [`load_project_settings_from_str`], which lists every
/// problem at its place.
pub fn load_project_settings(raw: Value) -> Result<ProjectSettings, InternalErrors> {
    let version = schema_version_of(&raw, "schemaVersion");
    reject_if_too_new(version, CURRENT_PROJECT_SCHEMA_VERSION, "project")?;
    migrate_and_deserialize(raw, version, PROJECT_MIGRATIONS)
}

/// Loads a [`ProjectSettings`] from the text of a project file, like
/// [`load_project_settings`]. If it doesn't load, the error lists every
/// problem with its place ("pipeline “Nuclei”, step 2 (WATERSHED):
/// smoothingSigma: ...") - found by parsing the text again, so a file
/// that loads costs nothing more.
pub fn load_project_settings_from_str(data: &str) -> Result<ProjectSettings, InternalErrors> {
    match load_project_settings(parse_json(data)?) {
        Err(InternalErrors::ParseError(first)) => Err(InternalErrors::ParseError(
            describe_project_error(data, first),
        )),
        other => other,
    }
}

/// The message for a project file that didn't load with error `first`:
/// every problem [`project_problems`] finds, or `first` if it finds none.
fn describe_project_error(data: &str, first: String) -> String {
    let Ok(mut raw) = parse_json(data) else {
        return first;
    };
    let version = schema_version_of(&raw, "schemaVersion");
    if reject_if_too_new(version, CURRENT_PROJECT_SCHEMA_VERSION, "project").is_err() {
        return first;
    }
    migrate(&mut raw, version, PROJECT_MIGRATIONS);
    let problems = project_problems(&raw);
    match problems.len() {
        0 => first,
        1 => format!("the project file could not be loaded: {}", problems[0]),
        n => {
            let mut listed = problems[..n.min(LISTED_PROBLEMS)].join("\n  - ");
            if n > LISTED_PROBLEMS {
                listed.push_str(&format!("\n  - and {} more", n - LISTED_PROBLEMS));
            }
            format!("the project file could not be loaded, {n} problems:\n  - {listed}")
        }
    }
}

/// Up to this many problems a load error lists (it ends up in a dialog).
const LISTED_PROBLEMS: usize = 20;

fn parse_json(data: &str) -> Result<Value, InternalErrors> {
    serde_json::from_str(data).map_err(|e| InternalErrors::ParseError(e.to_string()))
}

/// Migration steps for [`AiLearningSettings`] - see [`PROJECT_MIGRATIONS`].
/// Nothing to migrate yet; both steps are no-ops, but the list's length must
/// still track `CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION` (currently 2) -
/// `migrate_and_deserialize` slices `steps[from_version..]`, which panics for
/// a file already at the current version if this list is shorter than that.
const AI_LEARNING_SETTINGS_MIGRATIONS: &[MigrationStep] = &[
    |_raw| {}, // 0 -> 1: nothing to do yet
    |_raw| {}, // 1 -> 2: nothing to do yet
    |_raw| {}, // 2 -> 3: nothing to do yet
    |_raw| {}, // 3 -> 4: nothing to do yet
];

/// Loads an [`AiLearningSettings`] from its raw on-disk JSON (a standalone
/// `--settings` file, or embedded in a saved classifier), migrating it
/// forward from whatever `schemaVersion` it was written with.
pub fn load_ai_learning_settings(raw: Value) -> Result<AiLearningSettings, InternalErrors> {
    let version = schema_version_of(&raw, "schemaVersion");
    reject_if_too_new(
        version,
        CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
        "AI training settings",
    )?;
    migrate_and_deserialize(raw, version, AI_LEARNING_SETTINGS_MIGRATIONS)
}

/// Migration steps for [`DeepLearningSettings`] - see [`PROJECT_MIGRATIONS`]
/// (one per version, `CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION` long).
const DEEP_LEARNING_SETTINGS_MIGRATIONS: &[MigrationStep] = &[
    |_raw| {}, // 0 -> 1: nothing to do (a file without a version)
    deep_learning_settings_1_to_2,
];

/// 1 -> 2: `classes.objects` and `channels` become the one set of
/// `sets` (a training of several sets: one model from several channels).
/// What a file left out takes the set's default - the same as the old one
/// (no class, channel 0).
fn deep_learning_settings_1_to_2(raw: &mut Value) {
    let Some(doc) = raw.as_object_mut() else {
        return;
    };
    let objects = doc
        .get_mut("classes")
        .and_then(Value::as_object_mut)
        .and_then(|classes| classes.remove("objects"));
    let channels = doc.remove("channels");
    if objects.is_none() && channels.is_none() {
        return;
    }
    let mut set = serde_json::Map::new();
    if let Some(objects) = objects {
        set.insert("objects".into(), objects);
    }
    if let Some(channels) = channels {
        set.insert("channels".into(), channels);
    }
    doc.insert("sets".into(), Value::Array(vec![Value::Object(set)]));
}

/// Loads a [`DeepLearningSettings`] from its raw JSON (a `train network
/// --settings` file), migrating it forward from its `schemaVersion`.
pub fn load_deep_learning_settings(raw: Value) -> Result<DeepLearningSettings, InternalErrors> {
    let version = schema_version_of(&raw, "schemaVersion");
    reject_if_too_new(
        version,
        CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION,
        "deep-learning training settings",
    )?;
    migrate_and_deserialize(raw, version, DEEP_LEARNING_SETTINGS_MIGRATIONS)
}

/// A single migration step: mutates a document currently at version `N`
/// (its position in the step list) into version `N + 1`'s shape.
pub type MigrationStep = fn(&mut Value);

/// Reads `field` off `raw` as the document's on-disk schema version,
/// defaulting to 0 for documents written before the field existed.
pub fn schema_version_of(raw: &Value, field: &str) -> u32 {
    raw.get(field).and_then(Value::as_u64).unwrap_or(0) as u32
}

/// Runs every migration step from `from_version` onward over `raw`, then
/// deserializes the result into `T`.
///
/// Callers must reject `from_version > steps.len()` (a file written by a
/// newer build) before calling this - there's no step to run for a version
/// this build has never heard of, so `steps[from_version..]` would panic.
pub fn migrate_and_deserialize<T: DeserializeOwned>(
    mut raw: Value,
    from_version: u32,
    steps: &[MigrationStep],
) -> Result<T, InternalErrors> {
    migrate(&mut raw, from_version, steps);
    serde_json::from_value(raw).map_err(|e| InternalErrors::ParseError(e.to_string()))
}

/// Runs every migration step from `from_version` onward over `raw` - see
/// [`migrate_and_deserialize`] for what callers must check first.
fn migrate(raw: &mut Value, from_version: u32, steps: &[MigrationStep]) {
    for step in &steps[from_version as usize..] {
        step(raw);
    }
}

/// Rejects a document whose `schema_version` is newer than this build
/// supports - proceeding would silently drop fields/variants this build
/// doesn't know about on the next save, so refuse instead of guessing.
pub fn reject_if_too_new(version: u32, current: u32, kind: &str) -> Result<(), InternalErrors> {
    if version > current {
        return Err(InternalErrors::ParseError(format!(
            "this {kind} was saved by a newer version of EVAnalyzer (format version {version}, this build supports up to version {current}) - update EVAnalyzer to open it"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ai_learning_object_settings::AiLearningObjectFeatureSettings;
    use crate::settings::ai_learning_settings::{
        AiLearningBackendSettings, AiLearningClassifierSettings, RandomForestSettings,
    };
    use crate::settings::meta_data::MetaData;

    #[test]
    fn schema_version_of_defaults_to_zero_when_absent() {
        let raw = serde_json::json!({});
        assert_eq!(schema_version_of(&raw, "schemaVersion"), 0);
    }

    #[test]
    fn load_project_settings_rejects_a_newer_schema_version() {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(CURRENT_PROJECT_SCHEMA_VERSION + 1);

        let err = load_project_settings(raw).expect_err("newer version must be rejected");
        assert!(err.to_string().contains("newer version"));
    }

    #[test]
    fn load_project_settings_accepts_the_current_version() {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(CURRENT_PROJECT_SCHEMA_VERSION);

        let settings = load_project_settings(raw).expect("current version must load");
        assert_eq!(settings.schema_version, CURRENT_PROJECT_SCHEMA_VERSION);
    }

    #[test]
    fn a_v3_project_gets_plain_class_ids() {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(3);
        raw["classification"]["classes"][0]["id"] = serde_json::json!({ "GLOBAL": 0 });
        raw["classification"]["classes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({ "id": { "VALID": 2 }, "color": "#FF0000", "name": "Cell", "notes": "" }));

        let settings = load_project_settings(raw).expect("a v3 project must load");
        let ids: Vec<u32> = settings
            .classification
            .classes()
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, [0, 2]);
    }

    #[test]
    fn a_v3_projects_object_class_id_becomes_segmentation_class() {
        use crate::core_types::{ImageAddress, PipelineId, SegmentationClass, StepId};
        use crate::settings::pipeline_command::PipelineCommand;
        use crate::settings::pipeline_command_settings::CellposeSettings;
        use crate::settings::pipeline_settings::{
            PipelineSettings, PipelineStepSettings, StepContent,
        };
        let mut project = ProjectSettings::default();
        project.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "P".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: vec![PipelineStepSettings {
                id: StepId(1),
                enabled: true,
                content: StepContent::Command(PipelineCommand::Cellpose(CellposeSettings {
                    segmentation_class: SegmentationClass(4),
                    ..Default::default()
                })),
                note: String::new(),
            }],
            sections: Vec::new(),
            runs_on: Default::default(),
        });
        let mut raw = serde_json::to_value(&project).unwrap();
        raw["schemaVersion"] = serde_json::json!(3);
        // As version 3 wrote it.
        let command = raw["pipelines"][0]["steps"][0]["command"]
            .as_object_mut()
            .unwrap();
        let class = command.remove("segmentationClass").unwrap();
        command.insert("objectClassId".into(), class);

        let settings = load_project_settings(raw).expect("a v3 project must load");
        let Some(PipelineCommand::Cellpose(cellpose)) = settings.pipelines[0].steps[0].command()
        else {
            panic!("cellpose");
        };
        assert_eq!(cellpose.segmentation_class, SegmentationClass(4));
    }

    // Version-1-to-2 migration logic (camelCase "type" tags, bare-string
    // ThresholdMethod) and its own tests live in
    // `crate::migration::migration_v1_to_v2` - see that module's doc comment.

    fn sample_ai_learning_settings() -> AiLearningSettings {
        AiLearningSettings {
            schema_version: CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
            meta: MetaData::default(),
            backend: AiLearningBackendSettings::RandomForest(RandomForestSettings::default()),
            classifier: AiLearningClassifierSettings::Object {
                feature_spec: AiLearningObjectFeatureSettings::default(),
                class_labels: vec![],
            },
        }
    }

    #[test]
    fn deep_learning_settings_migrations_track_the_current_version() {
        assert_eq!(
            DEEP_LEARNING_SETTINGS_MIGRATIONS.len(),
            CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION as usize
        );
    }

    #[test]
    fn a_minimal_deep_learning_settings_file_gets_the_defaults() {
        let raw = serde_json::json!({
            "schemaVersion": 2,
            "sets": [{ "objects": { "GLOBAL": 6 } }]
        });
        let settings = load_deep_learning_settings(raw).unwrap();
        assert_eq!(settings.sets.len(), 1);
        assert_eq!(settings.sets[0].channels, vec![0]);
        assert_eq!(
            settings.sets[0].objects,
            crate::core_types::ObjectClass::Global(6)
        );
        assert_eq!(settings.training.epochs, 200);
        assert_eq!(settings.seed, 1);
    }

    #[test]
    fn a_version_1_file_s_class_and_channels_become_its_one_set() {
        let raw = serde_json::json!({
            "schemaVersion": 1,
            "classes": { "objects": { "GLOBAL": 6 }, "area": { "GLOBAL": 2 } },
            "channels": [0, 3]
        });
        let settings = load_deep_learning_settings(raw).unwrap();
        assert_eq!(settings.sets.len(), 1);
        assert_eq!(settings.sets[0].channels, vec![0, 3]);
        assert_eq!(
            settings.sets[0].objects,
            crate::core_types::ObjectClass::Global(6)
        );
        assert_eq!(
            settings.classes.area,
            Some(crate::core_types::ObjectClass::Global(2))
        );
        // Only the class: channel 0, the old default.
        let raw = serde_json::json!({ "classes": { "objects": { "GLOBAL": 6 } } });
        let settings = load_deep_learning_settings(raw).unwrap();
        assert_eq!(settings.sets[0].channels, vec![0]);
        // Neither: the default set.
        let settings = load_deep_learning_settings(serde_json::json!({})).unwrap();
        assert_eq!(
            settings.sets,
            vec![crate::settings::deep_learning_settings::TrainingSetSettings::default()]
        );
    }

    #[test]
    fn load_deep_learning_settings_rejects_a_newer_schema_version() {
        let raw = serde_json::json!({
            "schemaVersion": CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION + 1
        });
        let err = load_deep_learning_settings(raw).expect_err("newer version");
        assert!(err.to_string().contains("newer version"));
    }

    #[test]
    fn load_ai_learning_settings_rejects_a_newer_schema_version() {
        let mut raw = serde_json::to_value(sample_ai_learning_settings()).unwrap();
        raw["schemaVersion"] = serde_json::json!(CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION + 1);

        let err = load_ai_learning_settings(raw).expect_err("newer version must be rejected");
        assert!(err.to_string().contains("newer version"));
    }

    /// Regression test: `AI_LEARNING_SETTINGS_MIGRATIONS` must have one entry
    /// per version bump (matching `CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION`),
    /// same as `PROJECT_MIGRATIONS` - a file already at the current version
    /// (the common case: anything freshly saved) must load without running
    /// any migration step, not panic on an out-of-range slice.
    #[test]
    fn load_ai_learning_settings_accepts_the_current_version() {
        let mut raw = serde_json::to_value(sample_ai_learning_settings()).unwrap();
        raw["schemaVersion"] = serde_json::json!(CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION);

        let settings = load_ai_learning_settings(raw).expect("current version must load");
        assert_eq!(
            settings.schema_version,
            CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION
        );
    }

    #[test]
    fn load_ai_learning_settings_defaults_missing_version_to_zero_and_still_loads() {
        let mut raw = serde_json::to_value(sample_ai_learning_settings()).unwrap();
        raw.as_object_mut().unwrap().remove("schemaVersion");

        let settings = load_ai_learning_settings(raw)
            .expect("a pre-versioning file (implicit version 0) must still load");
        assert_eq!(settings.schema_version, 0);
    }
}
