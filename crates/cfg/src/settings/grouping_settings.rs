// # grouping_settings
//
// How the project's images are grouped (wells of a plate, or any groups
// by name): one setting for the images list, every results view and every
// export.
//
// **Author:** Joachim Danmayr
// **Date:** 2026-12-10
//
// ## License
// Copyright 2026 Joachim Danmayr.
// Licensed under the **PolyForm Noncommercial License 1.0.0**.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How images are grouped.
#[derive(Serialize, Deserialize, Default, JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GroupingMode {
    /// The name pattern is detected from the image names (e.g.
    /// `A01_01.tif`, `Exp_B3_s2.tif`, else `sample_01.tif`).
    #[default]
    Auto,
    /// `GroupingSettings::regex` on the image name.
    Custom,
    /// One group per image folder - placed on the plate when the folder is
    /// named like a well (`B03/`).
    Folder,
}

/// The project's grouping of its images.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupingSettings {
    pub mode: GroupingMode,
    /// The regex for `GroupingMode::Custom`, kept while another mode is
    /// selected. Its groups: 1 the group (`B03`, `sample`), 2 the plate row
    /// (`B`), 3 the plate column (`03`) - both empty for a group that isn't
    /// a well - and 4 the image number in the group (`01`).
    pub regex: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping_settings_serialize_readably() {
        let settings = GroupingSettings {
            mode: GroupingMode::Custom,
            regex: "x".into(),
        };
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json, serde_json::json!({ "mode": "CUSTOM", "regex": "x" }));
        let back: GroupingSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back, settings);
        assert_eq!(
            serde_json::to_value(GroupingSettings::default()).unwrap()["mode"],
            "AUTO"
        );
    }
}
