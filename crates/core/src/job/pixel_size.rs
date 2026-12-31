//! # pixel_size
//!
//! A size in a physical unit (nm, µm) can't be converted on an image without a
//! pixel size. This is checked in one place for every command, so no command
//! has to: job generation collects the steps with such a size, and an image
//! without a pixel size fails before its first step runs.
//!
//! What is a size comes from the settings: a size unit names the fields
//! given in it (`#[cmdsmeta(unit_of = "min_size")]`). The build fails for a
//! command whose unit doesn't.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::PixelSizes;
use crate::utils::size_units::{is_physical, is_size_in};
use evanalyzer_cfg::core_types::{InternalErrors, PipelineId, StepId};
use evanalyzer_cfg::settings::parameter_def::ParameterDef;
use evanalyzer_cfg::settings::pipeline_command::{CommandCategory, PipelineCommand};

/// A step that can't run on an image without a pixel size.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NeedsPixelSize {
    pipeline: PipelineId,
    step: StepId,
    /// The script line it comes from; 0: none.
    line: u32,
    /// It runs on the results, after all images.
    pub(crate) dataset: bool,
    command: String,
    /// The first setting given in a physical unit, as the app names it.
    setting: String,
    unit: String,
}

impl NeedsPixelSize {
    /// `None`: `command` has no size in a physical unit.
    pub(crate) fn of(
        command: &PipelineCommand,
        pipeline: PipelineId,
        step: StepId,
        line: u32,
    ) -> Option<Self> {
        let (setting, unit) = physical_size(&command.to_parameters())?;
        Some(Self {
            setting,
            unit,
            pipeline,
            step,
            line,
            dataset: *command.category() == CommandCategory::Dataset,
            command: command.name().to_string(),
        })
    }

    fn error(&self) -> InternalErrors {
        let line = match self.line {
            0 => String::new(),
            line => format!("line {line}: "),
        };
        InternalErrors::InvalidArgument(format!(
            "{line}{}: \"{}\" is in {}, but the image has no pixel size - give it in pixels, or \
             enter the pixel size in the image info",
            self.command, self.setting, self.unit
        ))
        .in_step(self.pipeline, self.step)
    }
}

/// An error if a step of `pipelines` (those that run on the image) needs the
/// pixel size and the image has none (0).
pub(crate) fn check(
    steps: &[NeedsPixelSize],
    pipelines: &[PipelineId],
    sizes: &PixelSizes,
) -> Result<(), InternalErrors> {
    let known = sizes.px_size_x > 0.0 && sizes.px_size_y > 0.0;
    match steps.iter().find(|s| pipelines.contains(&s.pipeline)) {
        Some(step) if !known => Err(step.error()),
        _ => Ok(()),
    }
}

/// The first setting in `parameters` that is a size in a physical unit: its
/// name and the unit.
fn physical_size(parameters: &[ParameterDef]) -> Option<(String, String)> {
    for unit in parameters.iter().filter(|p| is_physical(p)) {
        let size = parameters
            .iter()
            .find(|p| is_size_in(p, unit) && is_a_size(p));
        if let Some(size) = size {
            return Some((size.display_name.clone(), unit.value.clone()));
        }
    }
    // The entries of list settings.
    parameters
        .iter()
        .flat_map(|p| &p.groups)
        .find_map(|entry| physical_size(entry))
}

/// Whether `size` has a value to convert: 0 nm is 0 px whatever the pixel
/// size is (as is a negative "off"), and a default at the end of the range means "no limit".
fn is_a_size(size: &ParameterDef) -> bool {
    let Ok(value) = size.value.parse::<f32>() else {
        return false;
    };
    let no_limit = size.max > size.min && value >= size.max && size.value == size.default_value;
    value > 0.0 && !no_limit
}
