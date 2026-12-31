//! # plate_layout
//!
//! The project's images on a plate - which well each image belongs to, by
//! the project's plate settings, before anything is analysed (the images
//! panel's plate view). The same grouping the results queries use.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-17
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::image_groups::plate_grouping::{
    AUTO_FALLBACK_PATTERN, AUTO_GROUPING_PATTERNS, FOLDER_GROUPING_REGEX, best_matching_dimensions,
    col_number_to_index, row_index_to_letter, row_letter_to_index,
};
use evanalyzer_cfg::settings::grouping_settings::{GroupingMode, GroupingSettings};
use evanalyzer_cfg::settings::plate_settings::{PlateSettings, WellLayout};
use regex::Regex;
use std::collections::BTreeMap;
use std::path::Path;

/// The plate: its size and the wells that have images.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlateLayout {
    pub rows: usize,
    pub cols: usize,
    /// Row by row; only wells with images.
    pub wells: Vec<WellImages>,
    /// Images no well was found for (or outside the plate size).
    pub unplaced: usize,
    /// Of the `unplaced`, those the regex found a group for without a well
    /// position (no row and column: `sample_01.tif` grouped as `sample`),
    /// by name; each group's images by image number.
    pub named: Vec<NamedGroup>,
}

/// A group without a place on the plate: the regex's group 1 found, its
/// row and column not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedGroup {
    /// The regex's group 1 ("sample").
    pub name: String,
    /// Indices into the image list given, by image number in the group.
    pub images: Vec<usize>,
}

/// A well and its images.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WellImages {
    /// 0-based.
    pub row: usize,
    pub col: usize,
    /// "C3".
    pub name: String,
    /// Indices into the image list given, by image number in the well.
    pub images: Vec<usize>,
}

/// Groups `images` (paths relative to the image folder, `/` or `\`
/// separated) as `grouping` says, onto the plate `plate` says.
pub fn plate_layout(
    images: &[&Path],
    grouping: &GroupingSettings,
    plate: &PlateSettings,
) -> PlateLayout {
    let folder = grouping.mode == GroupingMode::Folder;
    let texts: Vec<String> = images
        .iter()
        .map(|path| {
            if folder {
                path.to_string_lossy().into_owned()
            } else {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
        })
        .collect();
    let Some(regex) = grouping_regex(grouping, &texts) else {
        return PlateLayout {
            unplaced: images.len(),
            ..Default::default()
        };
    };

    // (row, col) -> [(image number, index)]
    let mut wells: BTreeMap<(usize, usize), Vec<(u64, usize)>> = BTreeMap::new();
    // name -> [(image number, index)]
    let mut named: BTreeMap<String, Vec<(u64, usize)>> = BTreeMap::new();
    let mut unplaced = 0;
    for (index, text) in texts.iter().enumerate() {
        let Some(caps) = regex.captures(text) else {
            unplaced += 1;
            continue;
        };
        let number = caps
            .get(4)
            .and_then(|m| m.as_str().parse::<u64>().ok())
            .unwrap_or(0);
        let well = caps
            .get(2)
            .and_then(|m| row_letter_to_index(m.as_str()))
            .zip(caps.get(3).and_then(|m| col_number_to_index(m.as_str())));
        match well {
            Some(well) => wells.entry(well).or_default().push((number, index)),
            None => {
                unplaced += 1;
                if let Some(name) = caps.get(1).map(|m| m.as_str()).filter(|n| !n.is_empty()) {
                    named
                        .entry(name.to_string())
                        .or_default()
                        .push((number, index));
                }
            }
        }
    }
    let named = named
        .into_iter()
        .map(|(name, mut members)| {
            members.sort();
            NamedGroup {
                name,
                images: members.into_iter().map(|(_, index)| index).collect(),
            }
        })
        .collect();

    let (rows, cols) = plate.plate_size.dimensions().unwrap_or_else(|| {
        best_matching_dimensions(
            wells.keys().map(|(row, _)| *row).max(),
            wells.keys().map(|(_, col)| *col).max(),
        )
    });
    let mut placed = Vec::with_capacity(wells.len());
    for ((row, col), mut members) in wells {
        if row >= rows || col >= cols {
            unplaced += members.len();
            continue;
        }
        members.sort();
        placed.push(WellImages {
            row,
            col,
            name: format!("{}{}", row_index_to_letter(row), col + 1),
            images: members.into_iter().map(|(_, index)| index).collect(),
        });
    }
    PlateLayout {
        rows,
        cols,
        wells: placed,
        unplaced,
        named,
    }
}

/// The indices of `texts` (image names, or relative paths for the folder
/// grouping) whose regex `part` (1 the well, 2 its row, 3 its column - see
/// `GroupingSettings::regex`) is `label`. Nothing for a regex that
/// doesn't compile.
pub fn texts_in_group(texts: &[&str], regex: &str, part: usize, label: &str) -> Vec<usize> {
    let Ok(regex) = Regex::new(regex) else {
        return Vec::new();
    };
    texts
        .iter()
        .enumerate()
        .filter(|(_, text)| {
            regex
                .captures(text)
                .and_then(|caps| caps.get(part))
                .is_some_and(|m| m.as_str() == label)
        })
        .map(|(i, _)| i)
        .collect()
}

/// Why `regex` (a custom grouping regex) doesn't compile - the last line
/// of the parser's message ("unclosed group"); `None` when it does.
pub fn grouping_regex_error(regex: &str) -> Option<String> {
    Regex::new(regex).err().map(|error| {
        let text = error.to_string();
        let last = text.lines().last().unwrap_or_default().trim();
        last.strip_prefix("error: ").unwrap_or(last).to_string()
    })
}

/// The regex for `grouping`: the custom one, the folder one, or for Auto
/// [`auto_pattern`] on `texts`. `None` for a custom regex that doesn't
/// compile.
fn grouping_regex(grouping: &GroupingSettings, texts: &[String]) -> Option<Regex> {
    match grouping.mode {
        GroupingMode::Custom if !grouping.regex.trim().is_empty() => {
            Regex::new(&grouping.regex).ok()
        }
        GroupingMode::Folder => Regex::new(FOLDER_GROUPING_REGEX).ok(),
        GroupingMode::Custom | GroupingMode::Auto => Regex::new(auto_pattern(texts)).ok(),
    }
}

/// The pattern Auto groups `texts` (image names) by: the first of the
/// common patterns that matches the most of them, the
/// [`AUTO_FALLBACK_PATTERN`] if none matches any but it does, else the
/// first.
fn auto_pattern<S: AsRef<str>>(texts: &[S]) -> &'static str {
    let mut best = 0;
    let mut best_count = 0;
    for (i, pattern) in AUTO_GROUPING_PATTERNS.iter().enumerate() {
        let Ok(regex) = Regex::new(pattern) else {
            continue;
        };
        let count = texts
            .iter()
            .filter(|text| regex.is_match(text.as_ref()))
            .count();
        if count > best_count {
            best = i;
            best_count = count;
        }
    }
    if best_count == 0
        && let Ok(fallback) = Regex::new(AUTO_FALLBACK_PATTERN)
        && texts.iter().any(|text| fallback.is_match(text.as_ref()))
    {
        return AUTO_FALLBACK_PATTERN;
    }
    AUTO_GROUPING_PATTERNS[best]
}

/// The pattern Auto groups `images` (paths relative to the image folder)
/// by, over all of them - where a custom regex starts from.
pub fn auto_grouping_pattern(images: &[&Path]) -> &'static str {
    let names: Vec<String> = images
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    auto_pattern(&names)
}

/// A pattern a custom grouping regex can start from: Auto's patterns, with
/// what they are for and how many of the images they group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupingStart {
    /// What the names look like ("Well after a name").
    pub label: &'static str,
    /// A name it groups ("Exp1_B03_01.tif").
    pub example: &'static str,
    pub regex: &'static str,
    /// Of the images, how many it groups.
    pub matches: usize,
}

/// The patterns a custom regex can start from - Auto's well patterns and
/// its fallback, in Auto's order - each with how many of `images` (paths
/// relative to the image folder; matched on the file names) it groups.
pub fn grouping_starts(images: &[&Path]) -> Vec<GroupingStart> {
    const STARTS: [(&str, &str, &str); 5] = [
        ("Well first", "A01_01.tif", AUTO_GROUPING_PATTERNS[0]),
        (
            "Well after a name",
            "Exp1_B03_01.tif",
            AUTO_GROUPING_PATTERNS[1],
        ),
        ("Well only", "A01.tif", AUTO_GROUPING_PATTERNS[2]),
        (
            "Well only, after a name",
            "Exp1_B03.tif",
            AUTO_GROUPING_PATTERNS[3],
        ),
        (
            "Name before the last _",
            "sample_01.tif",
            AUTO_FALLBACK_PATTERN,
        ),
    ];
    let names: Vec<String> = images
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    STARTS
        .iter()
        .map(|&(label, example, regex)| GroupingStart {
            label,
            example,
            regex,
            matches: Regex::new(regex)
                .map(|re| names.iter().filter(|name| re.is_match(name)).count())
                .unwrap_or(0),
        })
        .collect()
}

/// The plate settings' well layout: an image order for a fresh grid, and
/// changing the layout so the order keeps one entry per grid position.
pub trait PlateSettingsExt {
    /// `well_image_order` for a fresh `rows` x `cols` grid: in number order.
    fn default_image_order(rows: u32, cols: u32) -> Vec<u32>;
    /// Sets the well layout, keeping `well_image_order` one entry per grid
    /// position: the existing entries stay, a bigger grid gets the next
    /// numbers appended, a smaller one is cut.
    fn set_well_layout(&mut self, layout: WellLayout);
}

impl PlateSettingsExt for PlateSettings {
    fn default_image_order(rows: u32, cols: u32) -> Vec<u32> {
        (1..=rows * cols).collect()
    }

    fn set_well_layout(&mut self, layout: WellLayout) {
        self.well_layout = layout;
        if let WellLayout::Fixed { rows, cols } = layout {
            let n = (rows * cols) as usize;
            self.well_image_order.truncate(n);
            let next = self.well_image_order.len() as u32 + 1;
            self.well_image_order.extend(next..=n as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    /// The starting points are Auto's patterns, each counting the file
    /// names it groups - folders don't count.
    #[test]
    fn grouping_starts_count_the_names_each_pattern_groups() {
        let paths = [
            std::path::Path::new("run/20221215_A10_001.vsi"),
            std::path::Path::new("run/20221215_B2_002.vsi"),
            std::path::Path::new("A01_x/notes.txt"),
        ];
        let starts = super::grouping_starts(&paths);
        assert_eq!(starts.len(), 5);
        let count = |label: &str| starts.iter().find(|s| s.label == label).unwrap().matches;
        assert_eq!(count("Well first"), 0);
        assert_eq!(count("Well after a name"), 2);
        assert_eq!(count("Name before the last _"), 2);
        for start in &starts {
            assert!(
                regex::Regex::new(start.regex)
                    .unwrap()
                    .is_match(start.example),
                "{}",
                start.label
            );
        }
    }

    #[test]
    fn a_grouping_regex_error_names_only_the_reason() {
        assert_eq!(super::grouping_regex_error("^(.*)_([0-9]+)$"), None);
        assert_eq!(
            super::grouping_regex_error("^(.*"),
            Some("unclosed group".to_string())
        );
    }

    use super::*;
    use evanalyzer_cfg::settings::plate_settings::PlateSize;
    use std::path::PathBuf;

    fn layout(names: &[&str], plate: &PlateSettings) -> PlateLayout {
        layout_by(names, &GroupingSettings::default(), plate)
    }

    fn grouped(names: &[&str], mode: GroupingMode, regex: &str) -> PlateLayout {
        let grouping = GroupingSettings {
            mode,
            regex: regex.into(),
        };
        layout_by(names, &grouping, &PlateSettings::default())
    }

    fn layout_by(
        names: &[&str],
        grouping: &GroupingSettings,
        plate: &PlateSettings,
    ) -> PlateLayout {
        let paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
        let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        plate_layout(&refs, grouping, plate)
    }

    #[test]
    fn auto_groups_by_the_well_in_the_name_and_sorts_by_image_number() {
        let plate = PlateSettings::default();
        let got = layout(
            &["B03_02.tif", "A01_01.tif", "B03_01.tif", "notes.tif"],
            &plate,
        );
        assert_eq!(
            (got.rows, got.cols),
            (2, 3),
            "smallest standard plate holding B3"
        );
        assert_eq!(got.unplaced, 1);
        assert_eq!(got.wells.len(), 2);
        assert_eq!(got.wells[0].name, "A1");
        assert_eq!(got.wells[0].images, vec![1]);
        assert_eq!(got.wells[1].name, "B3");
        assert_eq!((got.wells[1].row, got.wells[1].col), (1, 2));
        assert_eq!(got.wells[1].images, vec![2, 0], "image 01 before 02");
    }

    #[test]
    fn auto_uses_only_the_file_name() {
        let got = layout(&["plate1/C12_01.tif"], &PlateSettings::default());
        assert_eq!(got.wells[0].name, "C12");
    }

    #[test]
    fn a_fixed_plate_size_wins_and_wells_outside_it_are_unplaced() {
        let plate = PlateSettings {
            plate_size: PlateSize::Plate2x3,
            ..Default::default()
        };
        let got = layout(&["A01_01.tif", "H12_01.tif"], &plate);
        assert_eq!((got.rows, got.cols), (2, 3));
        assert_eq!(got.wells.len(), 1);
        assert_eq!(got.unplaced, 1);
    }

    #[test]
    fn folder_mode_takes_the_folder_as_the_well() {
        let got = grouped(
            &["B02/img_3.tif", "B02/img_1.tif", "misc/x.tif"],
            GroupingMode::Folder,
            "",
        );
        assert_eq!(got.wells.len(), 1);
        assert_eq!(got.wells[0].name, "B2");
        assert_eq!(got.wells[0].images, vec![1, 0]);
        assert_eq!(
            got.unplaced, 1,
            "a folder not named like a well isn't on the plate"
        );
        assert_eq!(
            got.named,
            [NamedGroup {
                name: "misc".into(),
                images: vec![2]
            }],
            "but it is a group"
        );
    }

    /// A custom regex without a row and column: the images are grouped by
    /// its group 1 (the text before the last `_`), by image number.
    #[test]
    fn a_regex_without_a_well_position_groups_by_name() {
        let got = grouped(
            &[
                "other_othr_sadsla_sdsad_02.tif",
                "aythig_somemor_01.tif",
                "other_othr_sadsla_sdsad_01.tif",
                "aythig_somemor_02.tif",
                "notes.tif",
            ],
            GroupingMode::Custom,
            r"^(.*)_()()([0-9]+)\.[A-Za-z0-9.]+$",
        );
        assert!(got.wells.is_empty());
        assert_eq!(got.unplaced, 5, "none of them is on the plate");
        assert_eq!(
            got.named,
            [
                NamedGroup {
                    name: "aythig_somemor".into(),
                    images: vec![1, 3]
                },
                NamedGroup {
                    name: "other_othr_sadsla_sdsad".into(),
                    images: vec![2, 0]
                },
            ]
        );
    }

    /// Auto: no image named like a well - the text before the last `_` is
    /// the group.
    #[test]
    fn auto_falls_back_to_the_name_before_the_last_underscore() {
        let got = layout(
            &["sample_a_02.tif", "sample_a_01.tif", "ctrl_01.tif"],
            &PlateSettings::default(),
        );
        assert!(got.wells.is_empty());
        assert_eq!(
            got.named,
            [
                NamedGroup {
                    name: "ctrl".into(),
                    images: vec![2]
                },
                NamedGroup {
                    name: "sample_a".into(),
                    images: vec![1, 0]
                },
            ]
        );
    }

    /// Auto: a plate whose folder also holds another file keeps its plate -
    /// the fallback only counts when no image is named like a well.
    #[test]
    fn auto_keeps_the_wells_next_to_an_odd_file() {
        let got = layout(
            &["Exp1_B03_01.tif", "Exp1_B03_02.tif", "calibration_01.tif"],
            &PlateSettings::default(),
        );
        assert_eq!(got.wells.len(), 1);
        assert_eq!(got.wells[0].name, "B3");
        assert_eq!(got.unplaced, 1);
        assert!(got.named.is_empty(), "{:?}", got.named);
    }

    #[test]
    fn a_custom_regex_that_does_not_compile_places_nothing() {
        let got = grouped(&["A01_01.tif"], GroupingMode::Custom, "((");
        assert_eq!(got.wells.len(), 0);
        assert_eq!(got.unplaced, 1);
    }

    #[test]
    fn texts_in_group_picks_the_images_of_a_row_column_or_well() {
        let regex = AUTO_GROUPING_PATTERNS[0];
        let names = ["A01_01.tif", "A02_01.tif", "B01_01.tif"];
        assert_eq!(texts_in_group(&names, regex, 2, "A"), vec![0, 1]);
        assert_eq!(texts_in_group(&names, regex, 3, "01"), vec![0, 2]);
        assert_eq!(texts_in_group(&names, regex, 1, "B01"), vec![2]);
        assert!(texts_in_group(&names, "((", 1, "A01").is_empty());
    }

    #[test]
    fn auto_grouping_pattern_is_the_one_auto_groups_by() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        let plate = paths(&["run/Exp1_B03_01.tif", "Exp1_C11_02.tif", "notes.tif"]);
        let refs: Vec<&Path> = plate.iter().map(PathBuf::as_path).collect();
        assert_eq!(auto_grouping_pattern(&refs), AUTO_GROUPING_PATTERNS[1]);
        let named = paths(&["aythig_somemor_01.tif", "other_02.tif"]);
        let refs: Vec<&Path> = named.iter().map(PathBuf::as_path).collect();
        assert_eq!(auto_grouping_pattern(&refs), AUTO_FALLBACK_PATTERN);
        assert_eq!(auto_grouping_pattern(&[]), AUTO_GROUPING_PATTERNS[0]);
    }

    #[test]
    fn no_images_is_an_empty_smallest_plate() {
        let got = layout(&[], &PlateSettings::default());
        assert_eq!((got.rows, got.cols), (2, 3));
        assert!(got.wells.is_empty());
    }

    #[test]
    fn set_well_layout_keeps_one_image_order_entry_per_position() {
        let mut settings = PlateSettings::default();
        settings.set_well_layout(WellLayout::Fixed { rows: 2, cols: 2 });
        assert_eq!(settings.well_image_order, vec![1, 2, 3, 4]);
        settings.well_image_order = vec![4, 3, 2, 1];
        settings.set_well_layout(WellLayout::Fixed { rows: 2, cols: 3 });
        assert_eq!(settings.well_image_order, vec![4, 3, 2, 1, 5, 6]);
        settings.set_well_layout(WellLayout::Fixed { rows: 1, cols: 2 });
        assert_eq!(settings.well_image_order, vec![4, 3]);
        // Auto keeps the order for when a fixed grid is chosen again.
        settings.set_well_layout(WellLayout::Auto);
        assert_eq!(settings.well_image_order, vec![4, 3]);
    }
}
