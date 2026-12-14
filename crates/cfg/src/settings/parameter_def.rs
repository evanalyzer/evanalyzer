// # parameter_def
//
// **Author:** Joachim Danmayr
// **Date:** 2026-06-05
//
// ## License
// Copyright 2026 Joachim Danmayr.
// Licensed under the **PolyForm Noncommercial License 1.0.0**.

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum ParamType {
    Number,
    Text,
    Dropdown,
    Toggle,
    Slider,
    /// Integer with +/- step buttons; min/max/step are populated from cmdsmeta.
    Spinner,
    Group,
    /// u32 displayed as a class-aware dropdown (Background / Manual / named classes)
    ObjClass,
    /// u32 displayed as a segmentation-class dropdown (same layout, "Seg." prefix)
    SegClass,
    /// comma-separated u32 list; displayed as a multi-select class picker
    MultiObjClass,
    /// comma-separated u32 list; displayed as a multi-select segmentation-class picker
    MultiSegClass,
    /// PixelUnits enum - options populated from serde names (bit / % / rel)
    PixelUnits,
    /// SizeUnits enum - options populated from serde names (nm / µm / px / …)
    SizeUnits,
    /// Read-only text label - value is displayed but the field is not editable.
    Label,
    /// PathBuf displayed as a text field with a "Browse…" button that opens a
    /// native file picker. `options` holds the allowed file extensions (empty
    /// means any file); the dialog's initial directory is derived from the
    /// field's current value.
    FilePath,
    /// `ImageAddress` displayed as a source picker (channel / memory slot /
    /// scratchpad). `value` is `ImageAddress::to_param_value`'s string
    /// (e.g. "channel:2"); `options` holds the same pre-split as
    /// `[kind, number]`, since Slint can't split strings.
    ImageAddress,
    /// `ImageChannelIdx` displayed as the channel picker (channel name +
    /// color of the open image). `value` is the channel index.
    ImageChannel,
    /// `String` holding a Python script (`#[cmdsmeta(script)]`), edited in the
    /// script editor dialog instead of a single-line text field.
    Script,
    /// `String` holding a measurement's key (`#[cmdsmeta(measurement)]`),
    /// picked from the measurements the project's steps make (the editor
    /// shows them by label, see `measurement_outputs::label`).
    Measurement,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ParameterDef {
    pub name: String,
    pub display_name: String,
    /// First doc-comment line of the original Rust field; empty when undocumented.
    pub description: String,
    pub value: String,
    pub param_type: ParamType,
    pub options: Vec<String>,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    /// Non-empty only when param_type == Group.
    /// Each inner Vec is one item in the list (e.g. one ThresholdEntry).
    pub groups: Vec<Vec<ParameterDef>>,
    /// The setting's default, formatted like `value`; empty when unknown. The UI
    /// counts advanced settings whose value differs from it as "changed".
    pub default_value: String,
    /// `visibility = Advanced`: shown only while the step's advanced settings
    /// are expanded.
    pub advanced: bool,
    /// Per entry of `options` (dropdowns): whether that option is advanced.
    /// Empty when no option is.
    pub option_advanced: Vec<bool>,
    /// Per entry of `options` of a dropdown over an enum: the variant's
    /// name in snake_case (the project file's spelling, lower case) - what
    /// scripts write (`op="white_top_hat"`); of a size unit "um" for "µm".
    /// Empty for other dropdowns.
    pub option_keys: &'static [&'static str],
    /// Of a size unit (nm, µm, px): the settings beside it that are given in this
    /// unit, by their last name (`margin` for `function.margin`).
    pub unit_of: &'static [&'static str],
    /// Section the setting is shown in (`#[cmdsmeta(section = "...")]`, or a
    /// module parameter's section); empty: the unnamed first section.
    pub section: String,
}

impl ParameterDef {
    /// Dropdown option `label` as a script writes it: the option's key
    /// (`"white_top_hat"`, the enum's name), else the label itself.
    #[allow(dead_code)]
    pub fn script_choice<'a>(&'a self, label: &'a str) -> &'a str {
        self.options
            .iter()
            .position(|o| o == label)
            .and_then(|i| self.option_keys.get(i).copied())
            .unwrap_or(label)
    }

    /// The options as a script writes them (see [`Self::script_choice`]).
    #[allow(dead_code)]
    pub fn script_choices(&self) -> Vec<&str> {
        self.options.iter().map(|o| self.script_choice(o)).collect()
    }

    /// `defs`, all put in section `section`.
    #[allow(dead_code)]
    pub fn in_section(mut defs: Vec<ParameterDef>, section: &str) -> Vec<ParameterDef> {
        for def in &mut defs {
            def.section = section.to_string();
        }
        defs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_section_puts_every_setting_in_the_section() {
        let def = |name: &str| ParameterDef {
            name: name.into(),
            display_name: name.into(),
            description: String::new(),
            value: String::new(),
            param_type: ParamType::Number,
            options: vec![],
            min: 0.0,
            max: 0.0,
            step: 1.0,
            groups: vec![],
            default_value: String::new(),
            advanced: false,
            option_advanced: vec![],
            option_keys: &[],
            unit_of: &[],
            section: "Old".into(),
        };
        let defs = ParameterDef::in_section(vec![def("a"), def("b")], "Detection");
        assert!(defs.iter().all(|d| d.section == "Detection"));
    }
}
