//! # from_view
//!
//! A Results view as an export entry: what "Export this view" writes and
//! what "Save as export…" keeps - a List as a table, a Plate as a plate
//! layout, Tracks as a table of tracks, a chart as the table behind it (a
//! time course, a profile, the values it shows), Paths as their tracks,
//! Trees as the measurements of the traced neurons.
//!
//! The entry is a copy of what the view shows now: later changes to the
//! view don't change it.
//!
//! Saved as an export, a Script chart is two entries ([`entries_from_view`]):
//! the data export of its table, then an internal script with its code
//! that reads that table and saves its figures - a script like any other,
//! which runs unchanged in Python.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-24
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::exports::jobs::{PlateGrid, PlateLayoutExport, TableExport, TableRows};
use crate::results::view_settings::{ScriptRows, ScriptView, ViewSettings};
use crate::results::{Aggregation, Column, ProfileLines, TimeCourseLines, TrackHistory};
use evanalyzer_cfg::settings::export_settings::{
    ChildLink, DataExport, DataOutput, ExportAggregation, ExportEntry, HeatmapColors,
    HeatmapOptions, ImageScope, ProfileLineKind, ProfileOptions, ScriptExport, ScriptRunner,
    TimeCourseLineKind, TimeCourseOptions,
};
use evanalyzer_cfg::settings::project_settings::{ResultsView, ResultsViewKind};

/// The name of the data export a Script chart's table is written by, and
/// the script's output folder.
const CHART: &str = "chart";

/// `view` as the entries an export keeps of it (*Save as export…*): its
/// entry, a Script chart its table and its code as a script. Empty for a
/// kind exports don't write.
pub fn entries_from_view(view: &ResultsView) -> Vec<ExportEntry> {
    let settings = ViewSettings::read(&view.settings);
    let chart = &settings.chart;
    if view.kind != ResultsViewKind::Charts || chart.kind != "script" {
        return entry_from_view(view).into_iter().collect();
    }
    let mut data = data_of_table(script_chart_table(&chart.script));
    data.name = CHART.to_string();
    let table_file = crate::exports::jobs::jobs_of(&data)
        .first()
        .map(|(_, job)| crate::exports::naming::job_name(job))
        .unwrap_or_default();
    let script = ScriptExport {
        runner: ScriptRunner::Internal,
        code: chart_script(&chart.script.code, &format!("{table_file}.csv")),
        file: String::new(),
        output: CHART.to_string(),
    };
    vec![ExportEntry::Data(data), ExportEntry::Script(script)]
}

/// A Script chart's `code` as an export script: it reads `table_file`
/// from `--input` where it read `chart.csv`, and saves its figures into
/// `--output` where it showed them.
fn chart_script(code: &str, table_file: &str) -> String {
    let table = format!("Path(args.input) / \"{table_file}\"");
    let body = code
        .replace("\"chart.csv\"", &table)
        .replace("'chart.csv'", &table)
        .replace("plt.show()", "save_figures()");
    format!("{}{body}", include_str!("from_view/chart_header.py"))
}

/// `view` as an export entry - `None` for a kind exports don't write.
pub fn entry_from_view(view: &ResultsView) -> Option<ExportEntry> {
    let settings = ViewSettings::read(&view.settings);
    match view.kind {
        ResultsViewKind::List => {
            let list = &settings.list;
            let rows = if list.coloc_details {
                TableRows::ColocPair
            } else {
                match list.rows_per_group.as_str() {
                    "groups" => TableRows::Group,
                    "folders" => TableRows::Folder,
                    _ if list.rows_per_image => TableRows::Image,
                    _ => TableRows::Object,
                }
            };
            let mut aggregations: Vec<ExportAggregation> =
                list.aggregations.iter().map(export_aggregation).collect();
            aggregations.dedup();
            if aggregations.is_empty() {
                aggregations.push(ExportAggregation::Avg);
            }
            let mut table = table(rows);
            table.classes = list.classes.clone();
            // Its own columns, and the children and linked objects as it
            // shows them - the runner adds their columns the same way.
            table.columns = list.columns.clone();
            table.children = list.children.clone();
            table.child_aggregations = list
                .child_aggregations
                .iter()
                .map(export_aggregation)
                .collect();
            table.parents = list.parents.clone();
            table.aggregations = aggregations;
            table.empty_classes = list.empty_classes;
            table.transposed = list.transposed
                && matches!(
                    rows,
                    TableRows::Object | TableRows::Image | TableRows::Group | TableRows::Folder
                );
            table.images = match list.images.as_str() {
                "all" => ImageScope::All,
                "disabled" => ImageScope::LeftOut,
                _ => ImageScope::Included,
            };
            Some(ExportEntry::Data(data_of_table(table)))
        }
        ResultsViewKind::Plate => {
            let plate = &settings.plate;
            Some(ExportEntry::Data(data_of_plate(PlateLayoutExport {
                name: String::new(),
                grid: PlateGrid::Plate,
                classes: plate.class.map(|class| vec![class]),
                columns: plate.column.clone().map(|column| vec![column]),
                aggregations: vec![export_aggregation(&plate.aggregation)],
                images: ImageScope::Included,
                only_images: None,
                group_regex: None,
                square_size: None,
                colors: colors(&plate.color_schema),
                planes: Default::default(),
            })))
        }
        ResultsViewKind::Tracks => {
            let mut table = table(TableRows::Track);
            table.columns = settings.tracks.columns.clone();
            Some(ExportEntry::Data(data_of_table(table)))
        }
        ResultsViewKind::Charts => {
            let chart = &settings.chart;
            let columns = |keys: Vec<Option<String>>| {
                let keys: Vec<String> = keys.into_iter().flatten().collect();
                (!keys.is_empty()).then_some(keys)
            };
            let classes = chart.class.map(|class| vec![class]);
            let mut table = match chart.kind.as_str() {
                "overTime" => {
                    let mut table = table(TableRows::TimePoint);
                    table.aggregations = if chart.time_median {
                        vec![ExportAggregation::Median]
                    } else {
                        vec![ExportAggregation::Avg, ExportAggregation::Stddev]
                    };
                    table.time_course = Some(TimeCourseOptions {
                        lines: match chart.time_lines {
                            TimeCourseLines::Class => TimeCourseLineKind::Class,
                            TimeCourseLines::Image => TimeCourseLineKind::Image,
                            TimeCourseLines::Group | TimeCourseLines::Folder => {
                                TimeCourseLineKind::Group
                            }
                            TimeCourseLines::Track => TimeCourseLineKind::Track,
                        },
                        layout: Default::default(),
                        relative: chart.time_relative,
                        with_parents: chart.time_history == TrackHistory::WithParents,
                    });
                    table.columns = columns(vec![chart.column.clone()]);
                    table
                }
                "profile" => {
                    let mut table = table(TableRows::ProfilePosition);
                    table.profile = Some(ProfileOptions {
                        key: chart.profile_key.clone().unwrap_or_default(),
                        lines: match chart.profile_lines {
                            ProfileLines::Class => ProfileLineKind::Class,
                            ProfileLines::Image => ProfileLineKind::Image,
                            ProfileLines::Group => ProfileLineKind::Group,
                            ProfileLines::All => ProfileLineKind::All,
                        },
                        content: Default::default(),
                    });
                    table
                }
                // The table its code reads.
                "script" => {
                    return Some(ExportEntry::Data(data_of_table(script_chart_table(
                        &chart.script,
                    ))));
                }
                // A boxplot: its values per image (each image a dot) or per
                // object.
                "boxplot" if chart.per_image => {
                    let mut table = table(TableRows::Image);
                    table.columns = columns(vec![chart.column.clone()]);
                    table
                }
                // A histogram, a scatter, a boxplot of objects: the objects'
                // values.
                _ => {
                    let mut table = table(TableRows::Object);
                    table.columns = columns(vec![chart.column.clone(), chart.y_column.clone()]);
                    table
                }
            };
            table.classes = classes;
            table.images = ImageScope::All;
            Some(ExportEntry::Data(data_of_table(table)))
        }
        // The tracks the paths are of.
        ResultsViewKind::Paths => Some(ExportEntry::Data(data_of_table(table(TableRows::Track)))),
        // The traced neurons' values are measurements (Measure Filament Tree).
        ResultsViewKind::Trees => Some(ExportEntry::Data(data_of_table(table(
            TableRows::Measurement,
        )))),
    }
}

/// The table a Script chart with the settings `script` reads: grouped rows
/// always with their count, every value as its mean.
pub(crate) fn script_chart_table(script: &ScriptView) -> TableExport {
    let mut table = table(script_rows(script.rows));
    let mut columns = script.columns.clone();
    if script.rows != ScriptRows::Object {
        columns.push(Column::Count.as_key(&[]));
    }
    table.columns = Some(columns);
    table.classes = script.classes.clone();
    table.images = ImageScope::All;
    table
}

pub(crate) fn script_rows(rows: ScriptRows) -> TableRows {
    match rows {
        ScriptRows::Object => TableRows::Object,
        ScriptRows::Image => TableRows::Image,
        ScriptRows::Group => TableRows::Group,
        ScriptRows::Folder => TableRows::Folder,
    }
}

/// A data export of `table`'s one output, with its filter.
fn data_of_table(table: TableExport) -> DataExport {
    let output = match table.rows {
        TableRows::Object => DataOutput::Objects,
        TableRows::Image => DataOutput::Images,
        TableRows::Group => DataOutput::Groups,
        TableRows::Folder => DataOutput::Folders,
        TableRows::ColocPair => DataOutput::ColocPairs,
        TableRows::Measurement => DataOutput::Measurements,
        TableRows::Track => DataOutput::Tracks,
        TableRows::TimePoint => DataOutput::TimeCourse,
        TableRows::ProfilePosition => DataOutput::Profile,
    };
    DataExport {
        name: String::new(),
        outputs: vec![output],
        format: table.format,
        classes: table.classes,
        columns: table.columns,
        aggregations: table.aggregations,
        images: table.images,
        only_images: table.only_images,
        group_regex: table.group_regex,
        planes: table.planes,
        empty_classes: table.empty_classes,
        transposed: table.transposed,
        children: table
            .children
            .iter()
            .map(|(parent, child)| ChildLink {
                parent: *parent,
                child: *child,
            })
            .collect(),
        child_aggregations: table.child_aggregations,
        parents: table.parents,
        split: table.split,
        split_into: table.split_into,
        tracks: table.tracks,
        time_course: table.time_course,
        profile: table.profile,
        heatmap: Default::default(),
    }
}

/// A data export of `plate`'s one output, with its filter.
fn data_of_plate(plate: PlateLayoutExport) -> DataExport {
    let mut data = data_of_table(table(TableRows::Image));
    data.outputs = vec![match plate.grid {
        PlateGrid::Plate => DataOutput::Plate,
        PlateGrid::Well => DataOutput::WellGrid,
        PlateGrid::WellList => DataOutput::WellList,
        PlateGrid::Image => DataOutput::ImageHeatmap,
    }];
    data.classes = plate.classes;
    data.columns = plate.columns;
    data.aggregations = plate.aggregations;
    data.images = plate.images;
    data.only_images = plate.only_images;
    data.group_regex = plate.group_regex;
    data.planes = plate.planes;
    data.heatmap = HeatmapOptions {
        colors: plate.colors,
        square_size: plate.square_size,
    };
    data
}

/// A table of `rows` with its defaults.
fn table(rows: TableRows) -> TableExport {
    let rows = serde_json::to_value(rows).expect("rows as JSON");
    serde_json::from_value(serde_json::json!({ "rows": rows })).expect("a table with defaults")
}

fn colors(schema: &crate::results::ColorSchema) -> HeatmapColors {
    use crate::results::ColorSchema;
    match schema {
        ColorSchema::Excel => HeatmapColors::Excel,
        ColorSchema::Viridis => HeatmapColors::Viridis,
        ColorSchema::Plasma => HeatmapColors::Plasma,
        ColorSchema::Inferno => HeatmapColors::Inferno,
        ColorSchema::Cividis => HeatmapColors::Cividis,
        ColorSchema::Coolwarm => HeatmapColors::Coolwarm,
        ColorSchema::RedBlue => HeatmapColors::RedBlue,
        ColorSchema::YlGnBu => HeatmapColors::YlGnBu,
        ColorSchema::Haline => HeatmapColors::Haline,
        ColorSchema::Algae => HeatmapColors::Algae,
        ColorSchema::Thermal => HeatmapColors::Thermal,
    }
}

fn export_aggregation(aggregation: &Aggregation) -> ExportAggregation {
    match aggregation {
        Aggregation::Avg => ExportAggregation::Avg,
        Aggregation::Min => ExportAggregation::Min,
        Aggregation::Max => ExportAggregation::Max,
        Aggregation::Stddev => ExportAggregation::Stddev,
        Aggregation::Sum => ExportAggregation::Sum,
        Aggregation::Median => ExportAggregation::Median,
        Aggregation::Skewness => ExportAggregation::Skewness,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn view(kind: &str, settings: serde_json::Value) -> ResultsView {
        serde_json::from_value(json!({ "id": 1, "name": "V", "kind": kind, "settings": settings }))
            .unwrap()
    }

    fn table_of(entry: Option<ExportEntry>) -> TableExport {
        let Some(ExportEntry::Data(data)) = entry else {
            panic!("a data export");
        };
        match crate::exports::jobs::jobs_of(&data).remove(0).1 {
            crate::exports::jobs::Job::Table(table) => table,
            _ => panic!("a table"),
        }
    }

    /// A List per image: its classes, columns, values, images, side by side.
    #[test]
    fn a_list_per_image_is_a_table_of_images() {
        let list = view(
            "list",
            json!({ "list": {
                "classes": [2], "columns": ["count", "area_px"], "aggregations": ["Max", "Avg"],
                "rowsPerImage": true, "emptyClasses": true, "transposed": true, "images": "all"
            }}),
        );
        let table = table_of(entry_from_view(&list));
        assert_eq!(table.rows, TableRows::Image);
        assert_eq!(table.classes, Some(vec![2]));
        assert_eq!(
            table.columns,
            Some(vec!["count".to_string(), "area_px".to_string()])
        );
        assert_eq!(
            table.aggregations,
            vec![ExportAggregation::Max, ExportAggregation::Avg]
        );
        assert!(table.empty_classes && table.transposed);
        assert_eq!(table.images, ImageScope::All);
    }

    /// A Script chart: the table its code reads.
    #[test]
    fn a_script_chart_is_the_table_its_code_reads() {
        let chart = |script: serde_json::Value| {
            table_of(entry_from_view(&view(
                "charts",
                json!({ "chart": { "kind": "script", "class": 9, "column": "perimeter_px",
                    "script": script } }),
            )))
        };
        let table = chart(json!({ "columns": ["area_px", "circularity"], "classes": [1, 2] }));
        assert_eq!(table.rows, TableRows::Object);
        assert_eq!(table.classes, Some(vec![1, 2]));
        assert_eq!(
            table.columns,
            Some(vec!["area_px".to_string(), "circularity".to_string()])
        );
        let table = chart(json!({ "columns": ["area_px"], "rows": "group" }));
        assert_eq!(table.rows, TableRows::Group);
        assert_eq!(table.classes, None);
        assert_eq!(
            table.columns,
            Some(vec!["area_px".to_string(), "count".to_string()])
        );
        assert_eq!(table.aggregations, vec![ExportAggregation::Avg]);
    }

    /// Saved as export, a Script chart is its table (a data export named
    /// `chart`) and its code as an internal script reading that table and
    /// saving its figures; other views are their one entry.
    #[test]
    fn a_script_chart_saves_as_its_table_and_its_code() {
        let code = "import pandas as pd\nimport matplotlib.pyplot as plt\n\
                    df = pd.read_csv(\"chart.csv\")\nother = pd.read_csv('chart.csv')\n\
                    layout = pd.read_csv(\"layout.csv\")\nplt.show()\n";
        let entries = entries_from_view(&view(
            "charts",
            json!({ "chart": { "kind": "script", "script": {
                "columns": ["area_px"], "rows": "image", "code": code } } }),
        ));
        let [ExportEntry::Data(data), ExportEntry::Script(script)] = entries.as_slice() else {
            panic!("{entries:?}");
        };
        assert_eq!(data.name, "chart");
        assert_eq!(data.outputs, [DataOutput::Images]);
        assert_eq!(script.runner, ScriptRunner::Internal);
        assert_eq!(script.output, "chart");
        let table = "Path(args.input) / \"chart_images.csv\"";
        assert!(
            script.code.contains(&format!("df = pd.read_csv({table})")),
            "{}",
            script.code
        );
        assert!(
            script
                .code
                .contains(&format!("other = pd.read_csv({table})"))
        );
        assert!(script.code.contains("pd.read_csv(\"layout.csv\")"));
        assert!(script.code.ends_with("save_figures()\n"));
        assert!(!script.code.contains("plt.show()\n"));

        let list = entries_from_view(&view("list", json!({})));
        assert!(matches!(list.as_slice(), [ExportEntry::Data(_)]));
    }

    /// The children and linked objects as the List shows them - kept as
    /// such, not spelled out.
    #[test]
    fn a_lists_children_and_linked_objects_are_kept() {
        let list = view(
            "list",
            json!({ "list": {
                "columns": ["area_px"], "children": [[2, 1]], "childAggregations": ["Max"],
                "parents": [3]
            }}),
        );
        let table = table_of(entry_from_view(&list));
        assert_eq!(table.columns, Some(vec!["area_px".to_string()]));
        assert_eq!(table.children, vec![(2, 1)]);
        assert_eq!(table.child_aggregations, vec![ExportAggregation::Max]);
        assert_eq!(table.parents, vec![3]);
    }

    /// Rows per well, per folder, coloc pairs; the default columns stay
    /// the default ones; transposed only where a table can be.
    #[test]
    fn the_rows_follow_the_list() {
        let rows = |settings: serde_json::Value| {
            table_of(entry_from_view(&view("list", json!({ "list": settings }))))
        };
        let well = rows(json!({ "rowsPerGroup": "groups", "transposed": true }));
        assert_eq!(well.rows, TableRows::Group);
        assert!(well.transposed, "wells side by side as in the List");
        assert!(!rows(json!({ "colocDetails": true, "transposed": true })).transposed);
        assert_eq!(well.columns, None);
        assert_eq!(
            rows(json!({ "rowsPerGroup": "folders" })).rows,
            TableRows::Folder
        );
        assert_eq!(
            rows(json!({ "colocDetails": true })).rows,
            TableRows::ColocPair
        );
        assert_eq!(rows(json!({})).rows, TableRows::Object);
        // A List shows every image unless it says otherwise.
        assert_eq!(rows(json!({})).images, ImageScope::All);
        assert_eq!(
            rows(json!({ "images": "enabled" })).images,
            ImageScope::Included
        );
    }

    /// A Plate is a plate layout of its value; Tracks a table of tracks;
    /// a chart is no entry.
    #[test]
    fn plates_tracks_and_charts() {
        let plate = view(
            "plate",
            json!({ "plate": { "class": 3, "column": "area_px", "aggregation": "Median" } }),
        );
        let Some(ExportEntry::Data(data)) = entry_from_view(&plate) else {
            panic!("a data export");
        };
        let crate::exports::jobs::Job::PlateLayout(layout) =
            crate::exports::jobs::jobs_of(&data).remove(0).1
        else {
            panic!("a plate layout");
        };
        assert_eq!(layout.classes, Some(vec![3]));
        assert_eq!(layout.columns, Some(vec!["area_px".to_string()]));
        assert_eq!(layout.aggregations, vec![ExportAggregation::Median]);

        let tracks = view("tracks", json!({ "tracks": { "columns": ["vcl"] } }));
        let table = table_of(entry_from_view(&tracks));
        assert_eq!(table.rows, TableRows::Track);
        assert_eq!(table.columns, Some(vec!["vcl".to_string()]));

        // A chart: the table behind it.
        let over_time = view(
            "charts",
            json!({ "chart": { "kind": "overTime", "column": "area_px", "timeLines": "Track",
                               "timeRelative": true } }),
        );
        let table = table_of(entry_from_view(&over_time));
        assert_eq!(table.rows, TableRows::TimePoint);
        assert_eq!(table.columns, Some(vec!["area_px".to_string()]));
        let course = table.time_course.unwrap();
        assert_eq!(course.lines, TimeCourseLineKind::Track);
        assert!(course.relative);
        let scatter = view(
            "charts",
            json!({ "chart": { "kind": "scatter", "column": "area_px", "yColumn": "circularity" } }),
        );
        let table = table_of(entry_from_view(&scatter));
        assert_eq!(table.rows, TableRows::Object);
        assert_eq!(
            table.columns,
            Some(vec!["area_px".to_string(), "circularity".to_string()])
        );
        assert_eq!(
            table_of(entry_from_view(&view("paths", json!({})))).rows,
            TableRows::Track
        );
    }

    /// An over-time chart: its lines as the export's, the median alone or
    /// the mean with its SD.
    #[test]
    fn an_over_time_chart_keeps_its_lines_and_statistics() {
        let over_time = |lines: TimeCourseLines, median: bool| {
            table_of(entry_from_view(&view(
                "charts",
                json!({ "chart": { "kind": "overTime", "column": "area_px",
                    "timeLines": serde_json::to_value(lines).unwrap(), "timeMedian": median } }),
            )))
        };
        let table = over_time(TimeCourseLines::Image, true);
        assert_eq!(table.aggregations, vec![ExportAggregation::Median]);
        assert_eq!(table.time_course.unwrap().lines, TimeCourseLineKind::Image);
        let table = over_time(TimeCourseLines::Class, false);
        assert_eq!(
            table.aggregations,
            vec![ExportAggregation::Avg, ExportAggregation::Stddev]
        );
        assert_eq!(table.time_course.unwrap().lines, TimeCourseLineKind::Class);
        for lines in [TimeCourseLines::Group, TimeCourseLines::Folder] {
            assert_eq!(
                over_time(lines, false).time_course.unwrap().lines,
                TimeCourseLineKind::Group
            );
        }
    }

    /// A profile chart is the profile of its measurement, its lines kept.
    #[test]
    fn a_profile_chart_is_the_profile_of_its_measurement() {
        for (lines, kind) in [
            (ProfileLines::Class, ProfileLineKind::Class),
            (ProfileLines::Image, ProfileLineKind::Image),
            (ProfileLines::Group, ProfileLineKind::Group),
            (ProfileLines::All, ProfileLineKind::All),
        ] {
            let entry = entry_from_view(&view(
                "charts",
                json!({ "chart": { "kind": "profile", "profileKey": "sholl_01/intersections",
                    "profileLines": serde_json::to_value(lines).unwrap() } }),
            ));
            let Some(ExportEntry::Data(data)) = &entry else {
                panic!("a data export");
            };
            assert_eq!(data.outputs, [DataOutput::Profile]);
            let table = table_of(entry);
            assert_eq!(table.rows, TableRows::ProfilePosition);
            let profile = table.profile.unwrap();
            assert_eq!(profile.key, "sholl_01/intersections");
            assert_eq!(profile.lines, kind);
        }
        // No measurement picked: the key is left empty (the check names it).
        let table = table_of(entry_from_view(&view(
            "charts",
            json!({ "chart": { "kind": "profile" } }),
        )));
        assert_eq!(table.profile.unwrap().key, "");
    }

    /// A boxplot per image is a table of images, of all of them.
    #[test]
    fn a_boxplot_per_image_is_a_table_of_images() {
        let table = table_of(entry_from_view(&view(
            "charts",
            json!({ "chart": { "kind": "boxplot", "perImage": true, "column": "area_px", "class": 2 } }),
        )));
        assert_eq!(table.rows, TableRows::Image);
        assert_eq!(table.columns, Some(vec!["area_px".to_string()]));
        assert_eq!(table.classes, Some(vec![2]));
        assert_eq!(table.images, ImageScope::All);
        // Without a column: the defaults.
        let table = table_of(entry_from_view(&view(
            "charts",
            json!({ "chart": { "kind": "histogram" } }),
        )));
        assert_eq!(table.rows, TableRows::Object);
        assert_eq!(table.columns, None);
    }

    /// The traced trees' values are measurements.
    #[test]
    fn trees_are_a_measurement_table() {
        let entry = entry_from_view(&view("trees", json!({})));
        let Some(ExportEntry::Data(data)) = &entry else {
            panic!("a data export");
        };
        assert_eq!(data.outputs, [DataOutput::Measurements]);
        assert_eq!(table_of(entry).rows, TableRows::Measurement);
    }

    /// Every aggregation of the List carries over; none: the mean.
    #[test]
    fn a_lists_aggregations_carry_over_or_default_to_the_mean() {
        let all = [
            Aggregation::Avg,
            Aggregation::Min,
            Aggregation::Max,
            Aggregation::Stddev,
            Aggregation::Sum,
            Aggregation::Median,
            Aggregation::Skewness,
        ];
        let table = table_of(entry_from_view(&view(
            "list",
            json!({ "list": { "rowsPerImage": true,
                "aggregations": serde_json::to_value(all).unwrap() } }),
        )));
        assert_eq!(
            table.aggregations,
            vec![
                ExportAggregation::Avg,
                ExportAggregation::Min,
                ExportAggregation::Max,
                ExportAggregation::Stddev,
                ExportAggregation::Sum,
                ExportAggregation::Median,
                ExportAggregation::Skewness,
            ]
        );
        let table = table_of(entry_from_view(&view(
            "list",
            json!({ "list": { "rowsPerImage": true, "aggregations": [] } }),
        )));
        assert_eq!(table.aggregations, vec![ExportAggregation::Avg]);
        let table = table_of(entry_from_view(&view(
            "list",
            json!({ "list": { "images": "disabled" } }),
        )));
        assert_eq!(table.images, ImageScope::LeftOut);
    }

    /// The plate's colour scheme is the heatmap's.
    #[test]
    fn a_plates_colours_are_the_heatmaps() {
        use crate::results::ColorSchema;
        for (schema, colors) in [
            (ColorSchema::Excel, HeatmapColors::Excel),
            (ColorSchema::Viridis, HeatmapColors::Viridis),
            (ColorSchema::Plasma, HeatmapColors::Plasma),
            (ColorSchema::Inferno, HeatmapColors::Inferno),
            (ColorSchema::Cividis, HeatmapColors::Cividis),
            (ColorSchema::Coolwarm, HeatmapColors::Coolwarm),
            (ColorSchema::RedBlue, HeatmapColors::RedBlue),
            (ColorSchema::YlGnBu, HeatmapColors::YlGnBu),
            (ColorSchema::Haline, HeatmapColors::Haline),
            (ColorSchema::Algae, HeatmapColors::Algae),
            (ColorSchema::Thermal, HeatmapColors::Thermal),
        ] {
            let entry = entry_from_view(&view(
                "plate",
                json!({ "plate": { "colorSchema": serde_json::to_value(schema).unwrap() } }),
            ));
            let Some(ExportEntry::Data(data)) = entry else {
                panic!("a data export");
            };
            assert_eq!(data.outputs, [DataOutput::Plate]);
            assert_eq!(data.heatmap.colors, colors);
        }
    }
}
