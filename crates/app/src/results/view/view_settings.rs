//! # view_settings
//!
//! A results view's settings (`ProjectSettings::results_views[].settings`):
//! what the GUI's List, Plate and Charts show - classes by id, columns by
//! key (`Column::as_key`). Kept out of the project schema: the project
//! stores them as plain JSON, so a change here never needs a project
//! migration. Read leniently (`ViewSettings::read`): a part that can't be
//! read takes its defaults. The GUI shows views with them, the CLI exports
//! one (`export --view`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-23
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::results::{
    Aggregation, BoxplotGroup, ChildColumn, ChildValue, ColorSchema, Column, ColumnEntry,
    ParentColumn, ParentValue, ProfileLines, TimeCourseLines, TrackHistory,
};
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_cfg::settings::classification_settings::Class;
use serde::{Deserialize, Serialize};

/// The List's columns when a view names none.
pub const DEFAULT_LIST_COLUMNS: [Column; 6] = [
    Column::ImageName,
    Column::ObjectId,
    Column::ObjectClass,
    Column::AreaSizePx,
    Column::AreaSizeNm,
    Column::Circularity,
];

/// The columns `keys` name among `available` (the results' columns), and
/// the keys these results lack.
pub fn resolve_columns(
    keys: &[String],
    classes: &[Class],
    available: &[ColumnEntry],
) -> (Vec<Column>, Vec<String>) {
    let mut columns = Vec::new();
    let mut missing = Vec::new();
    for key in keys {
        let found = Column::from_key(key, classes).or_else(|| {
            Column::measurement_key(key)?;
            available
                .iter()
                .find(|entry| entry.key.as_key(classes) == *key)
                .map(|entry| entry.key.clone())
        });
        match found {
            Some(column) => columns.push(column),
            None => missing.push(key.clone()),
        }
    }
    (columns, missing)
}

/// The List's columns `base` plus the related ones: per linked child class
/// (`children`: parent class, child class) its count and each aggregation
/// of each aggregable column of `base`; per parent class (`parents`) its id
/// and each aggregable column of `base` - "of the columns ticked above".
pub fn with_related_columns(
    base: &[Column],
    children: &[(ObjectClass, ObjectClass)],
    aggregations: &[Aggregation],
    parents: &[ObjectClass],
) -> Vec<Column> {
    let values: Vec<&Column> = base
        .iter()
        .filter(|c| {
            c.is_aggregable()
                && !matches!(c, Column::Count | Column::Children(_) | Column::Parent(_))
        })
        .collect();
    let mut columns = base.to_vec();
    for (parent_class, child_class) in children {
        let child = |value| {
            Column::Children(ChildColumn {
                parent_class: *parent_class,
                child_class: *child_class,
                value,
            })
        };
        columns.push(child(ChildValue::Count));
        for aggregation in aggregations {
            for column in &values {
                columns.push(child(ChildValue::Of(
                    aggregation.clone(),
                    Box::new((*column).clone()),
                )));
            }
        }
    }
    for parent_class in parents {
        let parent = |value| {
            Column::Parent(ParentColumn {
                parent_class: *parent_class,
                value,
            })
        };
        columns.push(parent(ParentValue::Id));
        for column in &values {
            columns.push(parent(ParentValue::Of(Box::new((*column).clone()))));
        }
    }
    columns
}

/// Histogram bins, as the Charts start.
pub const DEFAULT_HISTOGRAM_BINS: usize = 24;

/// A view's settings, as stored in the project (`ResultsView::settings`).
/// Missing fields (an older project, a view never shown) take the defaults.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ViewSettings {
    pub list: ListView,
    pub plate: PlateView,
    pub chart: ChartView,
    pub tracks: TracksView,
    pub paths: PathsView,
    pub trees: TreesView,
    pub split: SplitView,
}

impl ViewSettings {
    /// A view's stored settings, each section on its own: one the GUI can't
    /// read any more (a setting changed its type) takes its defaults, the
    /// others stay - a view never breaks the project, nor a part of a view
    /// the rest of it.
    pub fn read(value: &serde_json::Value) -> Self {
        fn section<T: serde::de::DeserializeOwned + Default>(
            value: &serde_json::Value,
            name: &str,
        ) -> T {
            value
                .get(name)
                .and_then(|section| serde_json::from_value(section.clone()).ok())
                .unwrap_or_default()
        }
        Self {
            list: section(value, "list"),
            plate: section(value, "plate"),
            chart: section(value, "chart"),
            tracks: section(value, "tracks"),
            paths: section(value, "paths"),
            trees: section(value, "trees"),
            split: section(value, "split"),
        }
    }
}

/// Results › Split with image: what is drawn on the image (no setting
/// changes a value - only what is shown).
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SplitView {
    /// Classes (by id) whose objects aren't drawn - their eye in the
    /// drawer's Classes panel. Kept also when an analysis lacks one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden_classes: Vec<u32>,
}

/// Results › Trees: how its dendrogram is drawn (no setting changes a
/// value - only the colors).
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TreesView {
    /// Branches colored by their Strahler order, else by their branch
    /// level.
    pub by_strahler: bool,
}

/// Results › Tracks, Full: what its table shows.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TracksView {
    /// The motion columns (Measure Track Motion's value ids, e.g. "vcl"),
    /// in order; `None`: the default ones.
    pub columns: Option<Vec<String>>,
}

impl TracksView {
    /// The columns shown without a choice: moved, speed, straightness,
    /// turning, max distance, MSD α.
    pub const DEFAULT_COLUMNS: [&'static str; 6] = [
        "displacement",
        "vcl",
        "lin",
        "turning",
        "max_distance",
        "msd_alpha",
    ];
}

/// Results › Paths: which tracks (as Tracks, Full filters them) and how
/// they are drawn.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PathsView {
    /// `None`: every class.
    pub class: Option<u32>,
    /// An image's relative path; `None`: every image.
    pub image: Option<String>,
    pub min_points: u32,
    pub from_start: bool,
    pub no_edge: bool,
    /// "track", "group" or "class".
    pub color_by: String,
    /// The motion map's y axis: a Measure Track Motion value id ("turning"
    /// or "msd_alpha"); x is always the straightness (LIN).
    pub y_axis: String,
}

impl Default for PathsView {
    fn default() -> Self {
        Self {
            class: None,
            image: None,
            min_points: 10,
            from_start: false,
            no_edge: true,
            color_by: "track".into(),
            y_axis: "turning".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ListView {
    /// Class ids shown; `None`: every class (also ones new in an analysis).
    pub classes: Option<Vec<u32>>,
    /// Column keys; `None`: the default columns.
    pub columns: Option<Vec<String>>,
    pub aggregations: Vec<Aggregation>,
    pub rows_per_image: bool,
    /// A row per group of images: "groups" or "folders" ("": as
    /// `rows_per_image` says).
    pub rows_per_group: String,
    /// Grouped rows: classes without objects get a row too.
    pub empty_classes: bool,
    pub transposed: bool,
    /// A row per pair of overlapping objects (Colocalize Objects' partners).
    pub coloc_details: bool,
    /// "all", "enabled" or "disabled".
    pub images: String,
    /// The Children group: (parent class id, child class id) pairs shown.
    pub children: Vec<(u32, u32)>,
    /// The children's aggregates of each ticked column (besides the count).
    pub child_aggregations: Vec<Aggregation>,
    /// The Linked objects group: the parent classes shown.
    pub parents: Vec<u32>,
}

impl Default for ListView {
    fn default() -> Self {
        Self {
            classes: None,
            columns: None,
            aggregations: vec![Aggregation::Avg],
            rows_per_image: false,
            rows_per_group: String::new(),
            empty_classes: false,
            transposed: false,
            coloc_details: false,
            images: "all".into(),
            children: Vec::new(),
            child_aggregations: vec![Aggregation::Avg],
            parents: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PlateView {
    pub class: Option<u32>,
    /// `None`: the first column a plate can show.
    pub column: Option<String>,
    pub aggregation: Aggregation,
    pub color_schema: ColorSchema,
    /// A fixed color scale (min, max); `None`: Auto.
    pub color_scale: Option<(f32, f32)>,
    pub square_size: Option<usize>,
}

/// How a boxplot is drawn: a log axis, grid lines, every point a dot, the
/// mean, n under the boxes, values in % of the first box's median (the
/// control), min - max whiskers (else 1.5 × IQR), the colours (0 per box,
/// 1 one colour, 2 the control grey).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct BoxLook {
    pub log: bool,
    pub grid: bool,
    pub dots: bool,
    pub mean: bool,
    pub show_n: bool,
    pub relative: bool,
    pub min_max: bool,
    pub colors: u8,
    /// The bars' error bar: 0 ± SD, 1 ± SEM, 2 the 95 % CI.
    pub error: u8,
    /// The scatter's axes on a log scale.
    pub log_x: bool,
    pub log_y: bool,
    /// A colour picked for a box (by its name, `0xRRGGBB`) - over the
    /// colours above.
    pub box_colors: std::collections::BTreeMap<String, u32>,
    /// The boxes / bars left out (by name) - the others shown, new ones
    /// too.
    pub hidden_boxes: std::collections::BTreeSet<String>,
}

impl Default for BoxLook {
    fn default() -> Self {
        Self {
            log: false,
            grid: true,
            dots: true,
            mean: false,
            show_n: true,
            relative: false,
            min_max: false,
            colors: 0,
            error: 0,
            log_x: false,
            log_y: false,
            box_colors: Default::default(),
            hidden_boxes: Default::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ChartView {
    /// "histogram", "scatter", "boxplot", "bar", "overTime", "profile" or
    /// "script".
    pub kind: String,
    pub column: Option<String>,
    pub y_column: Option<String>,
    pub class: Option<u32>,
    pub group_by: BoxplotGroup,
    /// Boxplot: a value per image (each image a dot), else per object.
    pub per_image: bool,
    /// The boxplot's look (design canvas "Results rework", ChartBox).
    pub box_look: BoxLook,
    pub bins: usize,
    pub log_counts: bool,
    /// The histogram over every value (else the 1st to 99th percentile).
    pub full_range: bool,
    /// The scatter's points picker (0..3, see `scatter_points_limit`).
    pub points: i32,
    pub time_lines: TimeCourseLines,
    pub time_median: bool,
    pub time_relative: bool,
    pub time_tracks: bool,
    /// Track lines across divisions and fusions.
    pub time_history: TrackHistory,
    /// Profile: its measurement's key (`None`: the first), a line per what,
    /// the selected object's curve, its highest value marked.
    pub profile_key: Option<String>,
    pub profile_lines: ProfileLines,
    pub profile_curve: bool,
    pub profile_mark: bool,
    /// Left out while untouched: views without a script stay as they are.
    #[serde(skip_serializing_if = "ScriptView::is_untouched")]
    pub script: ScriptView,
}

/// What a row of a Script chart's table is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ScriptRows {
    #[default]
    Object,
    Image,
    Group,
    Folder,
}

impl ScriptRows {
    /// In the order the panel lists them.
    pub const ALL: [ScriptRows; 4] = [
        ScriptRows::Object,
        ScriptRows::Image,
        ScriptRows::Group,
        ScriptRows::Folder,
    ];
}

/// Where a Script chart shows its code.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum CodePlace {
    #[default]
    Beside,
    Below,
    Hidden,
}

impl CodePlace {
    /// In the order the bar lists them.
    pub const ALL: [CodePlace; 3] = [CodePlace::Beside, CodePlace::Below, CodePlace::Hidden];
}

/// A Script chart: the data chosen for its table, its code and where that
/// shows.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ScriptView {
    /// Column keys, in the order ticked; also ones an analysis lacks.
    pub columns: Vec<String>,
    /// Class ids; `None`: every class (also ones new in an analysis).
    pub classes: Option<Vec<u32>>,
    pub rows: ScriptRows,
    pub code: String,
    pub place: CodePlace,
}

impl ScriptView {
    fn is_untouched(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for ChartView {
    fn default() -> Self {
        Self {
            kind: "histogram".into(),
            column: None,
            y_column: None,
            class: None,
            group_by: BoxplotGroup::Class,
            per_image: false,
            box_look: BoxLook::default(),
            bins: DEFAULT_HISTOGRAM_BINS,
            log_counts: false,
            full_range: false,
            points: 1,
            time_lines: TimeCourseLines::Class,
            time_median: false,
            time_relative: false,
            time_tracks: false,
            time_history: TrackHistory::Own,
            profile_key: None,
            profile_lines: ProfileLines::Class,
            profile_curve: true,
            profile_mark: true,
            script: ScriptView::default(),
        }
    }
}

#[cfg(test)]
mod related_tests {
    use super::*;

    /// A view without a script is stored as before; one with a script comes
    /// back whole.
    #[test]
    fn a_script_is_stored_only_where_there_is_one() {
        let mut settings = ViewSettings::default();
        let stored = serde_json::to_value(&settings).unwrap();
        assert!(stored["chart"].get("script").is_none());
        settings.chart.script = ScriptView {
            columns: vec!["area_px".into()],
            classes: Some(vec![2]),
            rows: ScriptRows::Image,
            code: "x = 1\n".into(),
            place: CodePlace::Below,
        };
        let stored = serde_json::to_value(&settings).unwrap();
        assert_eq!(stored["chart"]["script"]["rows"], "image");
        assert!(ViewSettings::read(&stored) == settings);
    }

    #[test]
    fn related_columns_follow_the_ticked_ones() {
        let (cell, spot) = (ObjectClass::Global(1), ObjectClass::Global(2));
        let base = [Column::ObjectId, Column::Count, Column::AreaSizePx];
        let columns = with_related_columns(
            &base,
            &[(cell, spot)],
            &[Aggregation::Avg, Aggregation::Sum],
            &[cell],
        );
        let child = |value| {
            Column::Children(ChildColumn {
                parent_class: cell,
                child_class: spot,
                value,
            })
        };
        let parent = |value| {
            Column::Parent(ParentColumn {
                parent_class: cell,
                value,
            })
        };
        let area = || Box::new(Column::AreaSizePx);
        assert_eq!(
            columns,
            [
                Column::ObjectId,
                Column::Count,
                Column::AreaSizePx,
                child(ChildValue::Count),
                child(ChildValue::Of(Aggregation::Avg, area())),
                child(ChildValue::Of(Aggregation::Sum, area())),
                parent(ParentValue::Id),
                parent(ParentValue::Of(area())),
            ],
            "only aggregable value columns are related, not the id or the count"
        );
        assert_eq!(
            with_related_columns(&base, &[], &[Aggregation::Avg], &[]),
            base
        );
    }
}
