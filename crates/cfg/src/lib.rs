//! # evanalyzer_cfg
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod file_extensions;
mod load_config;
mod load_problems;
mod migration;
pub mod settings;
mod types;
mod utils;

pub use load_config::{
    load_ai_learning_settings, load_deep_learning_settings, load_project_settings,
    load_project_settings_from_str,
};
pub use load_problems::closest as closest_name;

pub use file_extensions::*;

/// Current on-disk format version for [`settings::project_settings::ProjectSettings`].
/// Bump this, add a new `crate::migration::migration_vN_to_vM` module, and
/// wire it into `load_config::PROJECT_MIGRATIONS` whenever a change to
/// `ProjectSettings` (or something it contains) would break deserialization
/// of `.evaproj` files written by an older version of the app - e.g. a
/// renamed field/enum variant that isn't just an additive
/// `#[serde(default)]` field.
pub const CURRENT_PROJECT_SCHEMA_VERSION: u32 = 7;

/// Current on-disk format version for
/// [`settings::ai_learning_settings::AiLearningSettings`] - both the
/// standalone `--settings` file `train classifier` reads and the copy
/// embedded in every saved `.evamodel` classifier. Bump alongside a new
/// migration step in `load_config::AI_LEARNING_SETTINGS_MIGRATIONS` whenever a
/// change to `AiLearningSettings` would break deserialization of a file
/// written by an older version of the app.
pub const CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION: u32 = 4;

/// Current on-disk format version for
/// [`settings::templates::ProjectTemplate`] (`.evatemplate` files). Unlike
/// `ProjectSettings`/`AiLearningSettings`, nothing loads templates through a
/// version-checked/migrated path: breaking changes to templates are allowed,
/// old templates are updated by hand. The number only marks the format.
pub const CURRENT_PROJECT_TEMPLATE_SCHEMA_VERSION: u32 = 5;

/// Current on-disk format version for
/// [`settings::templates::ModuleTemplate`] (`.evamodule` files). See
/// `CURRENT_PROJECT_TEMPLATE_SCHEMA_VERSION`.
pub const CURRENT_MODULE_TEMPLATE_SCHEMA_VERSION: u32 = 4;

// Shared types
pub mod core_types {
    pub use crate::types::breakpoint::BreakKind;
    pub use crate::types::breakpoint::BreakPlace;
    pub use crate::types::breakpoint::Breakpoint;
    pub use crate::types::cite::CitationMetadata;
    pub use crate::types::classes::MAX_CLASS_ID;
    pub use crate::types::classes::ModelClass;
    pub use crate::types::classes::ModelSegmentationClass;
    pub use crate::types::classes::ObjectClass;
    pub use crate::types::classes::SegmentationClass;
    pub use crate::types::errors::*;
    pub use crate::types::events::TrainingProgressEvent;
    pub use crate::types::events::{
        ClassCheck, ClassifierCheck, HeldBackCount, NetworkCheck, TrainingStats,
    };
    pub use crate::types::ids::ImageAddress;
    pub use crate::types::ids::ImageChannelIdx;
    pub use crate::types::ids::MemoryId;
    pub use crate::types::ids::MemorySlot;
    pub use crate::types::ids::ModuleId;
    pub use crate::types::ids::ModuleParamKey;
    pub use crate::types::ids::ObjectId;
    pub use crate::types::ids::PipelineId;
    pub use crate::types::ids::StepId;
    pub use crate::types::ids::TrackId;
    pub use crate::types::image::ImageDimensionality;
    pub use crate::types::image::ImagePlane;
    pub use crate::types::image::ImageTile;
    pub use crate::types::image::ZProjection;
    pub use crate::types::measurement::Measurement;
    pub use crate::types::measurement::MeasurementInfo;
    pub use crate::types::measurement::MeasurementRegion;
    pub use crate::types::measurement::MeasurementTarget;
    pub use crate::types::measurement::MeasurementUnit;
    pub use crate::types::measurement::MeasurementValues;
    pub use crate::types::measurement::ObjectValue;
    pub use crate::types::measurement::PipelineMeasurements;
    pub use crate::types::measurement::is_valid_measurement_id;
    pub use crate::types::paths::{is_contained_rel_path, is_file_name_part};
    pub use crate::types::units::PixelUnits;
    pub use crate::types::units::SizeUnits;
    pub use crate::types::units::SizeUnitsRel;
    pub use crate::types::units::max_gray_value;
}

#[cfg(test)]
mod tests {
    use crate::load_project_settings;
    use std::path::PathBuf;

    /// `example.improj` is a real version-1 fixture (no `schemaVersion`
    /// field, camelCase command tags, bare-string `ThresholdMethod`
    /// including a plain `"OTSU"`) - loading it through
    /// [`load_project_settings`] rather than a raw `serde_json::from_str`
    /// exercises the actual migration path real saved projects go through,
    /// not just the current struct shape.
    #[test]
    fn example_project_deserializes() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/example.improj");
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let raw: serde_json::Value = serde_json::from_str(&json)
            .unwrap_or_else(|e| panic!("{} is not valid JSON: {e}", path.display()));
        let project =
            load_project_settings(raw).expect("example.improj failed to deserialize/migrate");
        assert_eq!(project.pipelines.len(), 2);
        assert_eq!(project.pipelines[0].steps.len(), 7);
        assert_eq!(project.pipelines[1].steps.len(), 5);
        assert_eq!(project.classification.classes().len(), 3);
    }

    /// `PipelineSettings.name` went from `Option<String>` to `String` with no
    /// migration step added. This is an accepted, deliberate break: real
    /// project files (schema versions 1 and 2) that have a pipeline with
    /// `"name": null` - as `example.improj` itself did, before this test's
    /// sibling fixed that up to keep exercising the rest of the v1-to-v2
    /// migration - no longer load. If this starts passing, either a migration
    /// was added (this test can be deleted) or the null case was
    /// reintroduced silently (worth double-checking that was intentional).
    #[test]
    fn null_pipeline_name_is_rejected_not_migrated() {
        let raw = serde_json::json!({
            "pipelines": [{
                "id": 1,
                "name": null,
                "imageSource": "SCRATCHPAD",
                "enabled": true,
                "steps": []
            }]
        });
        let err = load_project_settings(raw).expect_err("null pipeline name should fail to load");
        assert!(
            err.to_string()
                .contains("invalid type: null, expected a string"),
            "unexpected error: {err}"
        );
    }

    /// Regression test for the generator's "rich enum" support: a `TransformFunction`-like
    /// field whose variants each carry their own sub-fields must change *which* parameters
    /// `to_parameters()` returns when the discriminant is switched via `apply_param_change`,
    /// not just relabel a fixed slot. This is what `pipelines_controller.rs` relies on to
    /// detect a structural change and trigger a full resync instead of patching one row.
    mod rich_enum_settings {
        use crate::core_types::ObjectClass;
        use crate::settings::parameter_def::ParamType;
        use crate::settings::pipeline_command::PipelineCommand;
        use crate::settings::pipeline_command_settings::TransformObjectsSettings;

        fn names(cmd: &PipelineCommand) -> Vec<String> {
            cmd.to_parameters().into_iter().map(|p| p.name).collect()
        }

        #[test]
        fn switching_variant_changes_the_field_set() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            assert_eq!(
                names(&cmd),
                vec!["function", "function.factor", "input_class", "output_class"],
                "Scale (the default variant) only exposes its own factor field"
            );

            cmd.apply_param_change("function", "Snap Area");
            assert_eq!(
                names(&cmd),
                vec![
                    "function",
                    "function.extra_size",
                    "function.unit",
                    "input_class",
                    "output_class"
                ],
                "switching to SnapArea must swap in its own fields, not keep Scale's factor"
            );
        }

        #[test]
        fn setting_a_variant_field_does_not_change_the_active_variant() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            cmd.apply_param_change("function", "Draw Circle");
            cmd.apply_param_change("function.diameter", "12.5");

            let params = cmd.to_parameters();
            let diameter = params
                .iter()
                .find(|p| p.name == "function.diameter")
                .expect("diameter field must still be present after editing it");
            assert_eq!(diameter.value, "12.5");
            assert!(
                params.iter().any(|p| p.name == "function.unit"),
                "DrawCircle's other field must survive editing a sibling field"
            );
        }

        #[test]
        fn to_summary_reflects_the_active_variant() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            assert_eq!(cmd.to_summary(), "Function: Scale");
            cmd.apply_param_change("function", "Fitting Ellipse");
            assert_eq!(cmd.to_summary(), "Function: Fitting Ellipse");
        }

        /// The on-disk project-file format: serde's internal tagging (`#[serde(tag = "type")]`)
        /// must round-trip through JSON exactly as schemars advertises it (a `type` discriminant
        /// alongside the variant's own fields), not the externally-tagged shape plain enums use.
        #[test]
        fn json_round_trips_through_the_internally_tagged_shape() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            cmd.apply_param_change("function", "Snap Area");
            cmd.apply_param_change("function.extra_size", "7.5");

            let json = serde_json::to_value(&cmd).unwrap();
            assert_eq!(
                json["function"],
                serde_json::json!({"type": "SNAP_AREA", "extraSize": 7.5, "unit": "NANO_METER"})
            );

            let round_tripped: PipelineCommand = serde_json::from_value(json).unwrap();
            assert_eq!(round_tripped.to_summary(), cmd.to_summary());
        }

        /// Split nests a rich enum (the count) in a variant: its fields are
        /// set by their full names and saved as a tagged object in the
        /// variant.
        #[test]
        fn split_sets_its_nested_count_by_name() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            cmd.apply_param_change("function", "Split");
            assert_eq!(
                names(&cmd),
                vec![
                    "function",
                    "function.direction",
                    "function.shape",
                    "function.count",
                    "function.count.parts",
                    "function.placement",
                    "input_class",
                    "output_class"
                ],
                "Split starts with 2 Manual parts"
            );
            cmd.apply_param_change("function.direction", "Rows");
            cmd.apply_param_change("function.shape", "Four Corners");
            cmd.apply_param_change("function.count", "Auto");
            cmd.apply_param_change("function.count.channel", "3");
            cmd.apply_param_change("function.count.max_parts", "12");
            cmd.apply_param_change("function.placement", "Fit To Channel");
            cmd.apply_param_change("function.placement.channel", "1");

            let json = serde_json::to_value(&cmd).unwrap();
            assert_eq!(
                json["function"],
                serde_json::json!({"type": "SPLIT", "direction": "ROWS", "shape": "FOUR_CORNERS",
                    "count": {"type": "AUTO", "channel": 3, "minParts": 2, "maxParts": 12},
                    "placement": {"type": "FIT_TO_CHANNEL", "channel": 1}})
            );
            let round_tripped: PipelineCommand = serde_json::from_value(json).unwrap();
            assert_eq!(
                round_tripped.to_parameters().len(),
                cmd.to_parameters().len()
            );
        }

        #[test]
        fn span_sets_its_class_side_and_lengths_by_name() {
            let mut cmd = PipelineCommand::TransformObjects(TransformObjectsSettings::default());
            cmd.apply_param_change("function", "Span");
            assert_eq!(
                names(&cmd),
                vec![
                    "function",
                    "function.direction",
                    "function.reach_class",
                    "function.missing_side",
                    "function.gap",
                    "function.margin",
                    "function.unit",
                    "input_class",
                    "output_class"
                ]
            );
            let class = cmd
                .to_parameters()
                .into_iter()
                .find(|p| p.name == "function.reach_class")
                .unwrap();
            assert_eq!(class.param_type, ParamType::ObjClass, "a class picker");
            cmd.apply_param_change("function.reach_class", &ObjectClass::Global(6).to_text());
            cmd.apply_param_change("function.missing_side", "Remove");
            cmd.apply_param_change("function.gap", "3");
            cmd.apply_param_change("function.margin", "5");
            cmd.apply_param_change("function.unit", "px");

            let json = serde_json::to_value(&cmd).unwrap();
            assert_eq!(
                json["function"],
                serde_json::json!({"type": "SPAN", "direction": "COLUMNS",
                    "reachClass": {"GLOBAL": 6}, "missingSide": "REMOVE",
                    "gap": 3.0, "margin": 5.0, "unit": "PIXELS"})
            );
            assert_eq!(
                cmd.object_classes(),
                vec![ObjectClass::Global(6)],
                "the reached class counts as read (input and output unset)"
            );
        }
    }
}
