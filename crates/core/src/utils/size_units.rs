//! # size_units
//!
//! The one place where a size setting (nm, µm, px) becomes pixels: commands
//! never look at the unit themselves, so a new unit works in all of them.
//! Its size is stated once, in [`SizeUnitsExt::nanometers`].
//!
//! A length and an area in the same unit need different factors, so each has
//! its own function.
//!
//! Also here: the range a size setting takes in its unit ([`fit_ranges`]).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image::PixelSizes;
use evanalyzer_cfg::core_types::{SizeUnits, SizeUnitsRel};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};

/// Conversions between a size unit and an image's pixels.
///
/// On an image without a pixel size a value counts as pixels. From a job
/// only a 0 or "no limit" gets that far, see `job/pixel_size.rs`.
pub(crate) trait SizeUnitsExt: Copy {
    /// The length of one of this unit in nm; `None`: it is pixels.
    fn nanometers(self) -> Option<f32>;

    /// A length in pixels: of the mean of a pixel's two sides.
    fn length_px(self, value: f32, sizes: &PixelSizes) -> f32 {
        let nm_per_px = mean_side(sizes);
        match self.nanometers() {
            Some(nm) if nm_per_px > 0.0 => value * nm / nm_per_px,
            _ => value,
        }
    }

    /// An area (in this unit squared) in pixels.
    fn area_px(self, value: f32, sizes: &PixelSizes) -> f32 {
        let nm2_per_px = sizes.px_size_x * sizes.px_size_y;
        match self.nanometers() {
            Some(nm) if nm2_per_px > 0.0 => value * (nm * nm) / nm2_per_px,
            _ => value,
        }
    }

    /// A length of `px` pixels in this unit - the reverse of
    /// [`Self::length_px`].
    fn length_from_px(self, px: f32, sizes: &PixelSizes) -> f32 {
        let nm_per_px = mean_side(sizes);
        match self.nanometers() {
            Some(nm) if nm_per_px > 0.0 => px * nm_per_px / nm,
            _ => px,
        }
    }
}

impl SizeUnitsExt for SizeUnits {
    fn nanometers(self) -> Option<f32> {
        match self {
            SizeUnits::NanoMeter => Some(1.0),
            SizeUnits::MicroMeter => Some(1000.0),
            SizeUnits::Pixels => None,
        }
    }
}

/// The size unit of `unit`; `None`: a share in percent, not a size.
pub(crate) fn absolute(unit: SizeUnitsRel) -> Option<SizeUnits> {
    match unit {
        SizeUnitsRel::NanoMeter => Some(SizeUnits::NanoMeter),
        SizeUnitsRel::MicroMeter => Some(SizeUnits::MicroMeter),
        SizeUnitsRel::Pixels => Some(SizeUnits::Pixels),
        SizeUnitsRel::Percent => None,
    }
}

/// Whether `unit` is the setting of a size unit and set to a physical one.
pub(crate) fn is_physical(unit: &ParameterDef) -> bool {
    unit.param_type == ParamType::SizeUnits && unit.value != "px" && unit.value != "%"
}

/// Whether `setting` is one of the sizes given in `unit`: named by its
/// `unit_of` and beside it (`function.margin` for `function.unit`).
pub(crate) fn is_size_in(setting: &ParameterDef, unit: &ParameterDef) -> bool {
    let split = |name: &str| name.rfind('.').map_or(0, |dot| dot + 1);
    let (setting_at, unit_at) = (split(&setting.name), split(&unit.name));
    setting.name[..setting_at] == unit.name[..unit_at]
        && unit.unit_of.contains(&&setting.name[setting_at..])
}

/// The largest value a size setting takes in any unit.
const MAX_SIZE: f32 = 2147483648.0;

/// The range `min`..=`max` of a size, stated in pixels by its command, in
/// `unit`: in nm the largest value is 1000 times as big, in µm sizes go down
/// to 1 nm.
fn size_range(min: f32, max: f32, unit: SizeUnits) -> (f32, f32) {
    match unit {
        SizeUnits::Pixels => (min, max),
        SizeUnits::NanoMeter => (min, (max * 1000.0).min(MAX_SIZE).max(max)),
        SizeUnits::MicroMeter => (min.min(0.001), max),
    }
}

/// `value` within its range in `unit` (see [`size_range`]) - the conversion
/// of the settings to commands (`job/algos_from_config.rs`, generated) uses
/// this.
pub(crate) fn clamp_size(value: f32, min: f32, max: f32, unit: SizeUnits) -> f32 {
    let (min, max) = size_range(min, max, unit);
    value.clamp(min, max)
}

/// Makes the ranges of size settings fit the unit set beside them (see
/// [`size_range`]); in µm they also step finer (a pixel is about 0.1 µm).
pub(crate) fn fit_ranges(parameters: &mut [ParameterDef]) {
    let units: Vec<ParameterDef> = parameters
        .iter()
        .filter(|p| is_physical(p))
        .cloned()
        .collect();
    for unit in &units {
        let sizes = parameters.iter_mut().filter(|p| is_size_in(p, unit));
        let nm = match unit.value.as_str() {
            "nm" => SizeUnits::NanoMeter,
            _ => SizeUnits::MicroMeter,
        };
        // Without a range (min = max) there is nothing to fit.
        for size in sizes.filter(|p| p.max > p.min) {
            (size.min, size.max) = size_range(size.min, size.max, nm);
            if nm == SizeUnits::MicroMeter {
                size.step /= 10.0;
            }
        }
    }
    for entry in parameters.iter_mut().flat_map(|p| &mut p.groups) {
        fit_ranges(entry);
    }
}

fn mean_side(sizes: &PixelSizes) -> f32 {
    (sizes.px_size_x + sizes.px_size_y) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use SizeUnits::{MicroMeter, NanoMeter, Pixels};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

    fn sizes(x: f32, y: f32) -> PixelSizes {
        PixelSizes {
            px_size_x: x,
            px_size_y: y,
            px_size_z: 0.0,
        }
    }

    #[test]
    fn pixels_stay_as_they_are() {
        let sizes = sizes(100.0, 300.0);
        assert_eq!(Pixels.length_px(2.5, &sizes), 2.5);
        assert_eq!(Pixels.area_px(2.5, &sizes), 2.5);
        assert_eq!(Pixels.length_from_px(2.5, &sizes), 2.5);
    }

    #[test]
    fn a_length_uses_the_mean_side_and_an_area_both_sides() {
        let sizes = sizes(100.0, 300.0);
        assert_eq!(NanoMeter.length_px(500.0, &sizes), 2.5);
        assert_eq!(NanoMeter.length_from_px(2.5, &sizes), 500.0);
        assert_eq!(NanoMeter.area_px(75_000.0, &sizes), 2.5);
    }

    #[test]
    fn micrometres_are_a_thousand_nm_and_their_areas_a_million() {
        let sizes = sizes(100.0, 300.0);
        assert_eq!(MicroMeter.length_px(0.5, &sizes), 2.5);
        assert_eq!(MicroMeter.length_from_px(2.5, &sizes), 0.5);
        assert_eq!(MicroMeter.area_px(3.0, &sizes), 100.0);
        assert_eq!(NanoMeter.area_px(3_000_000.0, &sizes), 100.0);
    }

    /// (min, max, step) of `size` of command `key` with its unit set.
    fn range(key: &str, size: &str, unit: &str) -> (f32, f32, f32) {
        let mut command = PipelineCommand::default_for_key(key).unwrap();
        let name = command
            .to_parameters()
            .iter()
            .find(|p| p.param_type == ParamType::SizeUnits)
            .unwrap()
            .name
            .clone();
        command.apply_param_change(&name, unit);
        let mut parameters = command.to_parameters();
        fit_ranges(&mut parameters);
        let size = parameters.iter().find(|p| p.name == size).unwrap();
        (size.min, size.max, size.step)
    }

    #[test]
    fn a_range_fits_the_unit() {
        let width = |unit| range("vesselness", "min_width", unit);
        assert_eq!(width("px"), (0.5, 1000.0, 0.5));
        assert_eq!(width("nm"), (0.5, 1_000_000.0, 0.5));
        assert_eq!(width("µm"), (0.001, 1000.0, 0.05));
        // "No limit" is the same number in every unit; 0 stays the smallest.
        for unit in ["px", "nm", "µm"] {
            let (min, max, _) = range("classify_objects", "max_size", unit);
            assert_eq!((min, max), (0.0, MAX_SIZE), "{unit}");
        }
        // Settings without this unit keep theirs.
        assert_eq!(range("vesselness", "width_steps", "µm"), (1.0, 10.0, 1.0));
    }

    #[test]
    fn without_a_pixel_size_a_value_counts_as_pixels() {
        let unknown = sizes(0.0, 0.0);
        for value in [0.0, 7.0] {
            assert_eq!(NanoMeter.length_px(value, &unknown), value);
            assert_eq!(NanoMeter.area_px(value, &unknown), value);
            assert_eq!(NanoMeter.length_from_px(value, &unknown), value);
        }
    }

    #[test]
    fn a_percentage_is_no_size() {
        assert_eq!(absolute(SizeUnitsRel::Percent), None);
        assert_eq!(absolute(SizeUnitsRel::Pixels), Some(Pixels));
        assert_eq!(absolute(SizeUnitsRel::NanoMeter), Some(NanoMeter));
        assert_eq!(absolute(SizeUnitsRel::MicroMeter), Some(MicroMeter));
    }
}
