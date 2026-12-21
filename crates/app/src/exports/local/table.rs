//! # table
//!
//! A `TABLE` entry in table format 1 (`docs/dev/exports.md` §3): the rows the
//! results' queries give, with column names made for scripts (the column
//! key, the unit in it), lengths in the export's unit, the leading columns
//! first, in CSV or XLSX - split into a file (or sheet) per image, folder
//! or class.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-24
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::Output;
use crate::exports::jobs::{TableExport, TableRows};
use crate::exports::naming;
use crate::exports::types::EntryReport;
use crate::results::local::{class_display_label, coloc_detail_parts};
use crate::results::present::{channel_ending, class_part, label_with_channel};
use crate::results::view_settings::resolve_columns;
use crate::results::{
    Aggregation, Cell, CellValue, Column, GroupedByImageFilter, Grouping, ImageSet, ListFilter,
    ObjectColumnsFilter, ObjectValues, Pagination, PlaneFilter, ResultsSource,
};
use evanalyzer_cfg::core_types::{InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::classification_settings::Class;
use evanalyzer_cfg::settings::export_settings::TimeCourseTableLayout;
use evanalyzer_cfg::settings::export_settings::{
    ExportAggregation, ExportSettings, ImageScope, LengthUnit, SplitInto, TableFileFormat,
    TableSplit,
};
use rust_xlsxwriter::{Workbook, Worksheet};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Rows per query page.
const PAGE_SIZE: i32 = 20_000;

/// Objects per piece read column by column (`ObjectColumns`): few pieces,
/// as each looks for its range among all objects, but none too large - the
/// database sorts it in memory.
const PIECE_SIZE: i32 = 500_000;

/// The value columns a table has without `columns`.
pub(crate) const DEFAULT_OBJECT_COLUMNS: [Column; 3] =
    [Column::AreaSizePx, Column::AreaSizeNm, Column::Circularity];
pub(crate) const DEFAULT_GROUPED_COLUMNS: [Column; 3] =
    [Column::Count, Column::AreaSizeNm, Column::Circularity];

/// Writes `table`, its files into `report`.
pub(super) fn write(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    if table.rows == TableRows::TimePoint {
        let rows = super::series::TimeCourseRows::new(
            results,
            export,
            table,
            grouping,
            &mut report.notes,
        )?;
        let layout = rows.layout();
        if layout != TimeCourseTableLayout::Long {
            let name = naming::with_prefix(export, &naming::table_name(table));
            rows.write_wide(results, &name, table.format, output, report, cancel)?;
        }
        if layout == TimeCourseTableLayout::Wide {
            return Ok(());
        }
        return write_files(
            results, export, table, grouping, &rows, output, report, cancel,
        );
    }
    let rows = rows_of(results, export, table, grouping, &mut report.notes)?;
    write_files(
        results,
        export,
        table,
        grouping,
        rows.as_ref(),
        output,
        report,
        cancel,
    )
}

/// The rows of `table` (of a time course: the long layout).
pub(super) fn rows_of(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    notes: &mut Vec<String>,
) -> Result<Box<dyn Rows>, InternalErrors> {
    let rows: Box<dyn Rows> = match table.rows {
        TableRows::Track => Box::new(super::tracks::TrackRows::new(
            results, export, table, grouping, notes,
        )?),
        TableRows::Measurement => Box::new(super::measurements::MeasurementTable::new(
            results, table, notes,
        )?),
        TableRows::ProfilePosition => {
            Box::new(super::series::ProfileRows::new(results, table, grouping)?)
        }
        TableRows::TimePoint => Box::new(super::series::TimeCourseRows::new(
            results, export, table, grouping, notes,
        )?),
        _ => Box::new(Plan::new(results, export, table, grouping, notes)?),
    };
    Ok(rows)
}

/// `rows` as the files `table` asks for, into `report`.
#[allow(clippy::too_many_arguments)]
fn write_files(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    table: &TableExport,
    grouping: &Grouping,
    rows: &dyn Rows,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let name = naming::with_prefix(export, &naming::table_name(table));
    let parts = parts(results, table, grouping, rows.images(), rows.classes())?;

    match (table.format, table.split_into) {
        (TableFileFormat::Csv, _) => {
            for part in &parts {
                let file = output.file(&format!("{}.csv", part.file_name(&name)));
                let path = output.path(&file);
                let mut sink = CsvSink::create(&path)?;
                rows.write_part(results, part, &mut sink, cancel)?;
                sink.finish()?;
                report.files.push(file);
            }
        }
        (TableFileFormat::Xlsx, SplitInto::Files) => {
            for part in &parts {
                let file = output.file(&format!("{}.xlsx", part.file_name(&name)));
                write_workbook(
                    &output.path(&file),
                    rows,
                    results,
                    std::slice::from_ref(part),
                    cancel,
                )?;
                report.files.push(file);
            }
        }
        (TableFileFormat::Xlsx, SplitInto::Sheets) => {
            let file = output.file(&format!("{name}.xlsx"));
            write_workbook(&output.path(&file), rows, results, &parts, cancel)?;
            report.files.push(file);
        }
    }
    Ok(())
}

/// The rows of a table: what a part of it holds, written into a sink.
pub(super) trait Rows {
    /// The images the table covers (relative paths, `/` separated).
    fn images(&self) -> &[String];
    /// The classes the table covers; `None`: all.
    fn classes(&self) -> Option<Vec<ObjectClass>>;
    /// The header, then the rows of `part`.
    fn write_part(
        &self,
        results: &dyn ResultsSource,
        part: &Part,
        sink: &mut dyn Sink,
        cancel: &AtomicBool,
    ) -> Result<(), InternalErrors>;
    /// The `About` sheet's rows: each column's name, label and unit.
    fn about(&self) -> Vec<[String; 3]>;
}

/// One file (or sheet) of a table: its name part and what it covers.
pub(super) struct Part {
    /// `None`: the table isn't split.
    pub(super) suffix: Option<String>,
    pub(super) images: Vec<String>,
    pub(super) classes: Option<Vec<ObjectClass>>,
}

impl Part {
    fn file_name(&self, name: &str) -> String {
        match &self.suffix {
            Some(suffix) => format!("{name}_{suffix}"),
            None => name.to_string(),
        }
    }

    fn sheet_name(&self) -> String {
        self.suffix.clone().unwrap_or_else(|| "Table".to_string())
    }
}

/// The parts `table` is split into.
fn parts(
    results: &dyn ResultsSource,
    table: &TableExport,
    grouping: &Grouping,
    images: &[String],
    classes: Option<Vec<ObjectClass>>,
) -> Result<Vec<Part>, InternalErrors> {
    let all = |images: Vec<String>, suffix| Part {
        suffix,
        images,
        classes: classes.clone(),
    };
    Ok(match table.split {
        TableSplit::None => vec![all(images.to_vec(), None)],
        TableSplit::Image => {
            let names = naming::unique_image_parts(images);
            images
                .iter()
                .map(|image| all(vec![image.clone()], Some(names[image].clone())))
                .collect()
        }
        TableSplit::Folder => {
            let mut folders: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for image in images {
                let folder = image
                    .rsplit_once('/')
                    .map(|(folder, _)| folder.to_string())
                    .unwrap_or_default();
                folders.entry(folder).or_default().push(image.clone());
            }
            folders
                .into_iter()
                .map(|(folder, images)| {
                    let suffix = if folder.is_empty() {
                        naming::sanitize(crate::results::present::ROOT_FOLDER)
                    } else {
                        naming::sanitize(&folder)
                    };
                    all(images, Some(suffix))
                })
                .collect()
        }
        TableSplit::Class => {
            let wanted: Vec<(u32, String)> = results
                .get_object_classes()?
                .into_iter()
                .filter(|class| class.id != 0)
                .filter(|class| {
                    classes
                        .as_ref()
                        .is_none_or(|classes| classes.contains(&ObjectClass::Global(class.id)))
                })
                .map(|class| (class.id, class.name))
                .collect();
            let names = naming::unique_parts(&wanted);
            wanted
                .iter()
                .map(|(id, _)| Part {
                    suffix: Some(names[id].clone()),
                    images: images.to_vec(),
                    classes: Some(vec![ObjectClass::Global(*id)]),
                })
                .collect()
        }
        TableSplit::Group => {
            // The well as the results group their images: the grouping's
            // pattern on the image's name (its first capture group).
            let pattern = results.grouping_regex(&super::wells(&table.group_regex, grouping))?;
            let regex = regex::Regex::new(&pattern).map_err(|e| {
                InternalErrors::Internal(format!("the well pattern “{pattern}” doesn't work: {e}"))
            })?;
            let mut wells: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for image in images {
                let name = image.rsplit('/').next().unwrap_or(image);
                let well = regex
                    .captures(name)
                    .and_then(|captures| captures.get(1))
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
                wells.entry(well).or_default().push(image.clone());
            }
            wells
                .into_iter()
                .map(|(well, images)| {
                    let suffix = if well.is_empty() {
                        "_".to_string()
                    } else {
                        naming::sanitize(&well)
                    };
                    all(images, Some(suffix))
                })
                .collect()
        }
    })
}

/// What a table's files are made of, worked out once.
struct Plan {
    rows: TableRows,
    unit: LengthUnit,
    /// The value columns, in the format's order (`Column`'s order).
    values: Vec<Column>,
    aggregations: Vec<Aggregation>,
    classes: Option<Vec<ObjectClass>>,
    db_classes: Vec<Class>,
    /// The channels' names (`get_channel_names`).
    channels: BTreeMap<u32, String>,
    /// The headers end with them (`ExportSettings::channel_names`).
    channel_names: bool,
    images: Vec<String>,
    /// Which images `images` are: all of a scope are asked for by a
    /// condition, never by a list of every path with each page.
    scope: ImageScope,
    /// How a row per well finds its images' well.
    wells: Grouping,
    /// Only some images of the scope (`only_images`): read by their list.
    listed: bool,
    planes: Vec<PlaneFilter>,
    several_z: bool,
    several_t: bool,
    empty_classes: bool,
    /// The classes side by side (`TableExport::transposed`; object and
    /// image rows).
    transposed: bool,
    /// Object rows with their track (`track_id` ticked): a `track_id`
    /// column after `object_id`.
    track_id: bool,
    /// Rows per image end with the image's marker and note (by relative
    /// path, `/` separated) - only images that have one; `None`: not rows
    /// per image.
    reviews: Option<HashMap<String, (String, String)>>,
    /// Per class id its name part for the transposed column names.
    class_parts: BTreeMap<u32, String>,
}

/// A written column of a transposed table: what it is, where its cell is
/// in a query's row.
struct Placed {
    column: ValueColumn,
    at: usize,
}

impl Plan {
    fn new(
        results: &dyn ResultsSource,
        export: &ExportSettings,
        table: &TableExport,
        grouping: &Grouping,
        notes: &mut Vec<String>,
    ) -> Result<Self, InternalErrors> {
        let db_classes = results.get_object_classes()?;
        let grouped = matches!(
            table.rows,
            TableRows::Image | TableRows::Group | TableRows::Folder
        );
        let mut values: Vec<Column> = match &table.columns {
            None if grouped => DEFAULT_GROUPED_COLUMNS.to_vec(),
            None => DEFAULT_OBJECT_COLUMNS.to_vec(),
            Some(keys) => {
                let available = results.get_available_columns()?;
                let (columns, missing) = resolve_columns(keys, &db_classes, &available);
                if !missing.is_empty() {
                    notes.push(format!(
                        "these results have no column {}",
                        missing.join(", ")
                    ));
                }
                columns
            }
        };
        // The children and linked objects, as the Results List adds them:
        // per link its count and each value of each column, per parent class
        // its id and each column.
        if !table.children.is_empty() || !table.parents.is_empty() {
            let children: Vec<(ObjectClass, ObjectClass)> = table
                .children
                .iter()
                .map(|(p, c)| (ObjectClass::Global(*p), ObjectClass::Global(*c)))
                .collect();
            let child_aggregations: Vec<Aggregation> = table
                .child_aggregations
                .iter()
                .filter_map(|a| aggregation(*a))
                .collect();
            let parents: Vec<ObjectClass> = table
                .parents
                .iter()
                .map(|p| ObjectClass::Global(*p))
                .collect();
            values = crate::results::view_settings::with_related_columns(
                &values,
                &children,
                &child_aggregations,
                &parents,
            );
        }
        let track_id = !grouped && values.contains(&Column::TrackId);
        // The leading columns are always there, in their place.
        values.retain(|column| !is_leading(column));
        if !grouped {
            values.retain(|column| *column != Column::Count);
        }
        values.sort();
        values.dedup();

        let images = scope_images(results, table.images, table.only_images.as_deref())?;
        let mut planes = results.get_planes()?;
        planes.retain(|p| super::in_planes(&table.planes, p.z_stack, p.t_stack));
        if planes.is_empty() && table.planes == Default::default() {
            planes.push(PlaneFilter {
                z_stack: 0,
                t_stack: 0,
            });
        }
        Ok(Self {
            rows: table.rows,
            unit: export.length_unit,
            values,
            aggregations: table
                .aggregations
                .iter()
                .filter_map(|a| aggregation(*a))
                .collect(),
            classes: table
                .classes
                .as_ref()
                .map(|ids| ids.iter().map(|id| ObjectClass::Global(*id)).collect()),
            images,
            scope: table.images,
            listed: table.only_images.is_some(),
            wells: super::wells(&table.group_regex, grouping),
            planes,
            several_z: results.get_nr_of_z_stacks() > 1,
            several_t: results.get_nr_of_t_stacks() > 1,
            empty_classes: table.empty_classes,
            transposed: table.transposed
                && matches!(
                    table.rows,
                    TableRows::Object | TableRows::Image | TableRows::Group | TableRows::Folder
                ),
            track_id,
            reviews: match table.rows {
                TableRows::Image => Some(
                    results
                        .get_images()?
                        .into_iter()
                        .filter(|image| image.marker.is_some() || !image.note.is_empty())
                        .map(|image| {
                            (
                                image.rel_path.to_string_lossy().replace('\\', "/"),
                                (
                                    image.marker.map_or("", |m| m.name()).to_string(),
                                    image.note,
                                ),
                            )
                        })
                        .collect(),
                ),
                _ => None,
            },
            class_parts: naming::unique_parts(
                &db_classes
                    .iter()
                    // Column names are lower case (§3.3).
                    .map(|class| (class.id, class.name.to_lowercase()))
                    .collect::<Vec<_>>(),
            ),
            db_classes,
            channels: results.get_channel_names()?,
            channel_names: export.channel_names,
        })
    }

    /// What the header of `column` ends with: its channel's name, if the
    /// export writes them.
    fn ending(&self, column: &Column) -> String {
        match self.channel_names {
            true => channel_ending(column, &self.channels),
            false => String::new(),
        }
    }

    /// The classes a transposed table puts side by side, in id order: those
    /// asked for (and known), else every class but Background (which no
    /// object ever gets). The query is asked for exactly these, so its
    /// blocks are these - every file of the export has the same columns,
    /// a class without objects included.
    fn blocks(&self, classes: Option<&[ObjectClass]>) -> Vec<u32> {
        let known = |id: &u32| self.db_classes.iter().any(|class| class.id == *id);
        let mut ids: Vec<u32> = match classes {
            Some(classes) => classes
                .iter()
                .filter_map(|class| match class {
                    ObjectClass::Global(id) => Some(*id),
                    _ => None,
                })
                .filter(known)
                .collect(),
            None => self
                .db_classes
                .iter()
                .map(|class| class.id)
                .filter(|id| ObjectClass::Global(*id) != ObjectClass::BACKGROUND)
                .collect(),
        };
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// A transposed query's cells per class: for image rows a cell per
    /// value and aggregation, for object rows the id and the values (in
    /// `Column`'s order) - and the written columns among them.
    fn transposed_columns(&self, blocks: &[u32]) -> (usize, Vec<Placed>) {
        let block: Vec<ValueColumn> = if self.grouped() {
            self.value_columns()
        } else {
            let mut columns = self.list_columns();
            columns.retain(|column| *column != Column::ObjectClass);
            columns.sort();
            columns
                .iter()
                .map(|column| {
                    if *column == Column::ObjectId {
                        return ValueColumn {
                            name: "object_id".into(),
                            ending: String::new(),
                            label: "Object".into(),
                            unit: String::new(),
                            factor: 1.0,
                            keep: true,
                        };
                    }
                    if *column == Column::TrackId {
                        return ValueColumn {
                            name: "track_id".into(),
                            ending: String::new(),
                            label: "Track".into(),
                            unit: String::new(),
                            factor: 1.0,
                            keep: true,
                        };
                    }
                    let (name, factor) = column_name(column, self.unit, &self.db_classes);
                    ValueColumn {
                        name,
                        ending: self.ending(column),
                        label: label_with_channel(
                            column.display_label(&self.db_classes),
                            column,
                            &self.channels,
                        ),
                        unit: unit_label(column, self.unit),
                        factor,
                        keep: true,
                    }
                })
                .collect()
        };
        let per_block = block.len();
        let mut placed = Vec::new();
        for (b, id) in blocks.iter().enumerate() {
            let part = self
                .class_parts
                .get(id)
                .cloned()
                .unwrap_or_else(|| id.to_string());
            let class = self
                .db_classes
                .iter()
                .find(|class| class.id == *id)
                .map_or_else(|| id.to_string(), |class| class.name.clone());
            for (j, column) in block.iter().enumerate() {
                if !column.keep {
                    continue;
                }
                placed.push(Placed {
                    column: ValueColumn {
                        name: format!("{}_{part}", column.name),
                        ending: column.ending.clone(),
                        label: format!("{} · {class}", column.label),
                        unit: column.unit.clone(),
                        factor: column.factor,
                        keep: true,
                    },
                    at: 1 + b * per_block + j,
                });
            }
        }
        (per_block, placed)
    }

    /// The leading columns of a transposed table: the image (well,
    /// folder), the plane.
    fn transposed_leading_header(&self) -> Vec<String> {
        let mut header = vec![
            match self.rows {
                TableRows::Group => "group",
                TableRows::Folder => "folder",
                _ => "image",
            }
            .to_string(),
        ];
        if self.several_t {
            header.push("t".into());
        }
        if self.several_z {
            header.push("z".into());
        }
        header
    }

    /// What `part` is read in: (the images, the rows per page), one after
    /// the other.
    ///
    /// The whole part with pages of `PAGE_SIZE` - all images of a scope by
    /// a condition (`ImageSet::All` / `Enabled`), not by a list of every
    /// path parsed with each page. A row per image instead goes block of
    /// images by block, each read whole: a cursor over the rows would
    /// aggregate every object after it again with each page.
    fn units(&self, part: &Part) -> Vec<(ImageSet, i32)> {
        let whole = !self.listed && part.images.len() == self.images.len();
        if self.rows != TableRows::Image {
            let images = match (whole, self.scope) {
                (true, ImageScope::All) => ImageSet::All,
                (true, ImageScope::Included) => ImageSet::Enabled,
                _ => ImageSet::Listed(part.images.clone()),
            };
            return vec![(images, PAGE_SIZE)];
        }
        // About `PAGE_SIZE` rows per block: a row per image and class.
        let classes = part
            .classes
            .as_ref()
            .map_or(self.db_classes.len(), Vec::len)
            .max(1);
        let mut sorted = part.images.clone();
        sorted.sort_unstable();
        sorted
            .chunks((PAGE_SIZE as usize / classes).max(1))
            .map(|block| {
                let images = match (whole, self.scope) {
                    (true, ImageScope::Included) => ImageSet::EnabledRange {
                        first: block[0].clone(),
                        last: block[block.len() - 1].clone(),
                    },
                    _ => ImageSet::Listed(block.to_vec()),
                };
                (images, i32::MAX)
            })
            .collect()
    }

    /// The columns a row per image ends with: its marker and note.
    fn review_header(&self) -> Vec<String> {
        match self.reviews {
            Some(_) => vec!["marker".into(), "note".into()],
            None => Vec::new(),
        }
    }

    /// The marker and note of the image at `rel_path` at the end of `line`
    /// (empty without) - rows per image only.
    fn push_review(&self, rel_path: &str, line: &mut Vec<Out>) {
        let Some(reviews) = &self.reviews else {
            return;
        };
        let text = |text: &str| match text {
            "" => Out::Empty,
            text => Out::Text(text.to_string()),
        };
        match reviews.get(rel_path) {
            Some((marker, note)) => {
                line.push(text(marker));
                line.push(text(note));
            }
            None => line.extend([Out::Empty, Out::Empty]),
        }
    }

    /// [`Plan::write_part`] with the classes side by side.
    fn write_part_transposed(
        &self,
        results: &dyn ResultsSource,
        part: &Part,
        sink: &mut dyn Sink,
        cancel: &AtomicBool,
    ) -> Result<(), InternalErrors> {
        let blocks = self.blocks(part.classes.as_deref());
        let (per_block, placed) = self.transposed_columns(&blocks);
        let header: Vec<Out> = self
            .transposed_leading_header()
            .into_iter()
            .chain(placed.iter().map(|p| p.column.header()))
            .chain(self.review_header())
            .map(Out::Text)
            .collect();
        sink.row(&header)?;
        if part.images.is_empty() || blocks.is_empty() {
            return Ok(());
        }
        let classes: Option<Vec<ObjectClass>> =
            Some(blocks.iter().map(|id| ObjectClass::Global(*id)).collect());
        let mut line = Vec::new();
        let units = self.units(part);
        for (plane, (images, limit)) in self
            .planes
            .iter()
            .flat_map(|plane| units.iter().map(move |unit| (plane, unit)))
        {
            let limit = *limit;
            let mut cursor: Option<String> = None;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(InternalErrors::Cancelled);
                }
                let after = cursor.take();
                let page = if self.grouped() {
                    results.get_grouped_by_image(&GroupedByImageFilter {
                        plane: *plane,
                        images: images.clone(),
                        object_classes: classes.clone(),
                        columns: self.values.clone(),
                        aggregation: self.aggregations.clone(),
                        page: Pagination { limit, after },
                        transpond_table: true,
                        grouping: self.grouping(),
                        empty_classes: true,
                        sort: None,
                    })?
                } else {
                    results.get_object_list(&ListFilter {
                        plane: *plane,
                        images: images.clone(),
                        object_classes: classes.clone(),
                        columns: self.list_columns(),
                        with_coloc_details: false,
                        related_to: None,
                        page: Pagination { limit, after },
                        transpond_table: true,
                        sort: None,
                    })?
                };
                // The classes side by side as worked out here - else the
                // values would land under another class's names.
                if page.column_names.len() != 1 + blocks.len() * per_block {
                    return Err(InternalErrors::Internal(format!(
                        "the transposed table has {} columns, {} expected",
                        page.column_names.len(),
                        1 + blocks.len() * per_block
                    )));
                }
                for (i, row) in page.rows.iter().enumerate() {
                    line.clear();
                    // Wells and folders: the row's name (several images).
                    line.push(match self.grouping() {
                        Some(_) => row.first().map_or(Out::Empty, |cell| value(cell, 1.0)),
                        None => page
                            .row_locations
                            .get(i)
                            .map_or(Out::Empty, |(path, _)| Out::Text(path.replace('\\', "/"))),
                    });
                    if self.several_t {
                        line.push(Out::Number(f64::from(plane.t_stack)));
                    }
                    if self.several_z {
                        line.push(Out::Number(f64::from(plane.z_stack)));
                    }
                    for p in &placed {
                        line.push(
                            row.get(p.at)
                                .map_or(Out::Empty, |cell| value(cell, p.column.factor)),
                        );
                    }
                    if let Some((path, _)) = page.row_locations.get(i) {
                        self.push_review(&path.replace('\\', "/"), &mut line);
                    }
                    sink.row(&line)?;
                }
                if page.source_object_count < limit as usize {
                    break;
                }
                cursor = page.row_names.last().cloned();
                if cursor.is_none() {
                    break;
                }
            }
        }
        Ok(())
    }

    /// How well and folder rows are grouped (none for the others).
    fn grouping(&self) -> Option<Grouping> {
        match self.rows {
            TableRows::Group => Some(self.wells.clone()),
            TableRows::Folder => Some(Grouping::Folder),
            _ => None,
        }
    }

    fn grouped(&self) -> bool {
        matches!(
            self.rows,
            TableRows::Image | TableRows::Group | TableRows::Folder
        )
    }

    /// The leading columns' names: where the row belongs, then the plane.
    fn leading_header(&self) -> Vec<String> {
        let mut header: Vec<String> = match self.rows {
            TableRows::Image => vec!["image".into(), "class".into()],
            TableRows::Group => vec!["group".into(), "class".into()],
            TableRows::Folder => vec!["folder".into(), "class".into()],
            _ if self.track_id => vec![
                "image".into(),
                "class".into(),
                "object_id".into(),
                "track_id".into(),
            ],
            _ => vec!["image".into(), "class".into(), "object_id".into()],
        };
        if self.several_t {
            header.push("t".into());
        }
        if self.several_z {
            header.push("z".into());
        }
        header
    }

    /// The value columns as written: for grouped rows a column per value
    /// and aggregation - where the count is the same for every aggregation
    /// (images), only the first is kept.
    fn value_columns(&self) -> Vec<ValueColumn> {
        let mut out = Vec::new();
        for column in &self.values {
            let (name, factor) = column_name(column, self.unit, &self.db_classes);
            let ending = self.ending(column);
            let label = label_with_channel(
                column.display_label(&self.db_classes),
                column,
                &self.channels,
            );
            let unit = unit_label(column, self.unit);
            if !self.grouped() {
                out.push(ValueColumn {
                    name,
                    ending: ending.clone(),
                    label,
                    unit,
                    factor,
                    keep: true,
                });
                continue;
            }
            for (i, aggregation) in self.aggregations.iter().enumerate() {
                let suffix = aggregation_suffix(aggregation);
                let name = grouped_name(&name, column, self.rows, suffix);
                let label = match (column, self.rows) {
                    (Column::Count, TableRows::Image) => label.clone(),
                    (Column::Count, _) => format!("{label} per image ({suffix})"),
                    _ => format!("{label} ({suffix})"),
                };
                let keep = !(*column == Column::Count && self.rows == TableRows::Image && i > 0);
                out.push(ValueColumn {
                    name,
                    ending: ending.clone(),
                    label,
                    unit: unit.clone(),
                    factor,
                    keep,
                });
            }
        }
        out
    }

    /// The rows of `part`, plane by plane, page by page, into `sink`.
    fn write_part(
        &self,
        results: &dyn ResultsSource,
        part: &Part,
        sink: &mut dyn Sink,
        cancel: &AtomicBool,
    ) -> Result<(), InternalErrors> {
        if self.transposed {
            return self.write_part_transposed(results, part, sink, cancel);
        }
        let values = self.value_columns();
        let partners = self.partner_columns();
        let header: Vec<Out> = self
            .leading_header()
            .into_iter()
            .chain(values.iter().filter(|v| v.keep).map(ValueColumn::header))
            .chain(partners.iter().map(ValueColumn::header))
            .chain(self.review_header())
            .map(Out::Text)
            .collect();
        sink.row(&header)?;
        if part.images.is_empty() {
            return Ok(());
        }
        let units = self.units(part);
        if self.rows == TableRows::Object
            && self.write_objects(results, part, &units, &values, sink, cancel)?
        {
            return Ok(());
        }
        let layout = self.layout();
        let mut line = Vec::new();
        for (plane, (images, limit)) in self
            .planes
            .iter()
            .flat_map(|plane| units.iter().map(move |unit| (plane, unit)))
        {
            let limit = *limit;
            let mut cursor: Option<String> = None;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(InternalErrors::Cancelled);
                }
                let after = cursor.take();
                let page = if self.grouped() {
                    results.get_grouped_by_image(&GroupedByImageFilter {
                        plane: *plane,
                        images: images.clone(),
                        object_classes: part.classes.clone(),
                        columns: self.values.clone(),
                        aggregation: self.aggregations.clone(),
                        page: Pagination { limit, after },
                        transpond_table: false,
                        grouping: self.grouping(),
                        empty_classes: self.empty_classes,
                        sort: None,
                    })?
                } else {
                    results.get_object_list(&ListFilter {
                        plane: *plane,
                        images: images.clone(),
                        object_classes: part.classes.clone(),
                        columns: self.list_columns(),
                        with_coloc_details: self.rows == TableRows::ColocPair,
                        related_to: None,
                        page: Pagination { limit, after },
                        transpond_table: false,
                        sort: None,
                    })?
                };
                for (i, row) in page.rows.iter().enumerate() {
                    line.clear();
                    self.leading_cells(&layout, &page.row_locations, i, row, *plane, &mut line);
                    for (v, at) in values.iter().zip(&layout.values) {
                        if v.keep {
                            line.push(
                                row.get(*at)
                                    .map_or(Out::Empty, |cell| value(cell, v.factor)),
                            );
                        }
                    }
                    // Coloc details: the partners' values after the columns,
                    // in their units like the object's own.
                    for (i, partner) in partners.iter().enumerate() {
                        line.push(
                            row.get(layout.extras_from + i)
                                .map_or(Out::Empty, |cell| value(cell, partner.factor)),
                        );
                    }
                    if self.reviews.is_some()
                        && let Some(Out::Text(path)) = line.first()
                    {
                        let path = path.clone();
                        self.push_review(&path, &mut line);
                    }
                    sink.row(&line)?;
                }
                if page.source_object_count < limit as usize {
                    break;
                }
                cursor = page.row_names.last().cloned();
                if cursor.is_none() {
                    break;
                }
            }
        }
        Ok(())
    }

    /// The rows of `part`, an object each, read column by column into `sink`.
    /// `false`, nothing written: the results can't give a column this way.
    fn write_objects(
        &self,
        results: &dyn ResultsSource,
        part: &Part,
        units: &[(ImageSet, i32)],
        values: &[ValueColumn],
        sink: &mut dyn Sink,
        cancel: &AtomicBool,
    ) -> Result<bool, InternalErrors> {
        let ids = sink.object_ids();
        let mut columns = vec![Column::ObjectClass];
        // Per column, its cell in the line and its factor.
        let mut cells = vec![(1, 1.0)];
        if ids {
            columns.push(Column::ObjectId);
            cells.push((2, 1.0));
        }
        if self.track_id {
            columns.push(Column::TrackId);
            cells.push((3, 1.0));
        }
        let leading = self.leading_header().len();
        for (i, (column, v)) in self.values.iter().zip(values).enumerate() {
            columns.push(column.clone());
            cells.push((leading + i, v.factor));
        }
        let mut line = vec![Out::Empty; leading + values.len()];
        for (plane, (images, _)) in self
            .planes
            .iter()
            .flat_map(|plane| units.iter().map(move |unit| (plane, unit)))
        {
            let mut place = leading;
            if self.several_z {
                place -= 1;
                line[place] = Out::Number(f64::from(plane.z_stack));
            }
            if self.several_t {
                place -= 1;
                line[place] = Out::Number(f64::from(plane.t_stack));
            }
            let mut after = None;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(InternalErrors::Cancelled);
                }
                let Some(mut piece) = results.get_object_columns(&ObjectColumnsFilter {
                    plane: *plane,
                    images: images.clone(),
                    object_classes: part.classes.clone(),
                    columns: columns.clone(),
                    page: Pagination {
                        limit: PIECE_SIZE,
                        after,
                    },
                })?
                else {
                    return Ok(false);
                };
                if let ObjectValues::Texts { texts, .. } = &mut piece.images {
                    for path in texts {
                        *path = path.replace('\\', "/");
                    }
                }
                let rows = piece.images.len();
                if piece.columns.len() != columns.len()
                    || piece.columns.iter().any(|c| c.len() != rows)
                {
                    return Err(InternalErrors::Internal(
                        "the objects' columns don't have a value per object".into(),
                    ));
                }
                for row in 0..rows {
                    set_cell(&mut line[0], &piece.images, row, 1.0);
                    for (column, (cell, factor)) in piece.columns.iter().zip(&cells) {
                        set_cell(&mut line[*cell], column, row, *factor);
                    }
                    sink.row(&line)?;
                }
                after = piece.next;
                if after.is_none() {
                    break;
                }
            }
        }
        Ok(true)
    }

    /// Where in a query's row the leading cells and each value column are:
    /// the queries return their columns in `Column`'s order.
    fn layout(&self) -> Layout {
        if self.grouped() {
            // Place and class first, then a cell per value and aggregation.
            let count = self.values.len() * self.aggregations.len();
            return Layout {
                class: 1,
                id: None,
                track: None,
                values: (2..2 + count).collect(),
                extras_from: 2 + count,
            };
        }
        let mut sorted = self.list_columns();
        sorted.sort();
        let at = |wanted: &Column| sorted.iter().position(|c| c == wanted).unwrap_or(0);
        Layout {
            class: at(&Column::ObjectClass),
            id: Some(at(&Column::ObjectId)),
            track: self.track_id.then(|| at(&Column::TrackId)),
            values: self.values.iter().map(at).collect(),
            extras_from: sorted.len(),
        }
    }

    /// The cells a coloc-pairs table has after the value columns: per
    /// class of a coloc column and measurement, the partner's value (see
    /// [`coloc_detail_parts`], which the object list follows).
    fn partner_columns(&self) -> Vec<ValueColumn> {
        if self.rows != TableRows::ColocPair {
            return Vec::new();
        }
        let mut sorted = self.list_columns();
        sorted.sort();
        let (classes, metrics) = coloc_detail_parts(&sorted);
        if metrics.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for class in &classes {
            let part = class_part(class, &self.db_classes);
            let class_label = class_display_label(*class, &self.db_classes);
            for metric in &metrics {
                let (name, factor) = column_name(metric, self.unit, &self.db_classes);
                let label = label_with_channel(
                    metric.display_label(&self.db_classes),
                    metric,
                    &self.channels,
                );
                out.push(ValueColumn {
                    name: format!("{part}_partner_{name}"),
                    ending: self.ending(metric),
                    label: format!("{class_label} partner: {label}"),
                    unit: unit_label(metric, self.unit),
                    factor,
                    keep: true,
                });
            }
        }
        out
    }

    /// The object list's columns: the class and the id first (the image is
    /// the row's location), then the values - the query returns them in
    /// `Column`'s order, which is why the class and id are asked for in a
    /// fixed place (see `leading_cells`).
    fn list_columns(&self) -> Vec<Column> {
        let mut columns = vec![Column::ObjectClass, Column::ObjectId];
        if self.track_id {
            columns.push(Column::TrackId);
        }
        columns.extend(self.values.iter().cloned());
        columns
    }

    fn leading_cells(
        &self,
        layout: &Layout,
        locations: &[(String, Option<[u32; 4]>)],
        i: usize,
        row: &[Cell],
        plane: PlaneFilter,
        line: &mut Vec<Out>,
    ) {
        let cell = |at: usize| row.get(at).map_or(Out::Empty, |cell| value(cell, 1.0));
        if self.grouped() {
            let place = match (row.first(), self.rows) {
                (Some(first), TableRows::Image) => first
                    .search_key
                    .as_ref()
                    .map(|(_, path)| Out::Text(path.replace('\\', "/")))
                    .unwrap_or_else(|| value(first, 1.0)),
                (Some(first), _) => value(first, 1.0),
                (None, _) => Out::Empty,
            };
            line.push(place);
            line.push(cell(layout.class));
        } else {
            line.push(
                locations
                    .get(i)
                    .map_or(Out::Empty, |(path, _)| Out::Text(path.replace('\\', "/"))),
            );
            line.push(cell(layout.class));
            line.push(layout.id.map_or(Out::Empty, cell));
            if let Some(track) = layout.track {
                line.push(cell(track));
            }
        }
        if self.several_t {
            line.push(Out::Number(f64::from(plane.t_stack)));
        }
        if self.several_z {
            line.push(Out::Number(f64::from(plane.z_stack)));
        }
    }

    /// The `About` sheet's rows: each column's name, label and unit.
    fn about(&self) -> Vec<[String; 3]> {
        let mut rows = vec![[
            "column".to_string(),
            "label".to_string(),
            "unit".to_string(),
        ]];
        let leading = if self.transposed {
            self.transposed_leading_header()
        } else {
            self.leading_header()
        };
        for name in leading {
            let label = match name.as_str() {
                "image" => "Image (relative path)",
                "class" => "Class",
                "object_id" => "Object",
                "track_id" => "Track",
                "group" => "Group",
                "folder" => "Folder",
                "t" => "Time point (from 0)",
                "z" => "Z-plane (from 0)",
                _ => "",
            };
            rows.push([name, label.to_string(), String::new()]);
        }
        if self.transposed {
            let blocks = self.blocks(self.classes.as_deref());
            for placed in self.transposed_columns(&blocks).1 {
                let column = placed.column;
                rows.push([column.header(), column.label, column.unit]);
            }
        } else {
            for column in self.value_columns().into_iter().filter(|v| v.keep) {
                rows.push([column.header(), column.label, column.unit]);
            }
            for column in self.partner_columns() {
                rows.push([column.header(), column.label, column.unit]);
            }
        }
        for name in self.review_header() {
            let label = match name.as_str() {
                "marker" => "The image's marker (colour)",
                _ => "The image's note",
            };
            rows.push([name, label.to_string(), String::new()]);
        }
        rows
    }
}

/// A value column as written.
struct ValueColumn {
    name: String,
    /// Its channel's name, at the very end of the header (see
    /// [`channel_ending`]).
    ending: String,
    label: String,
    unit: String,
    factor: f64,
    keep: bool,
}

/// See [`Plan::layout`].
struct Layout {
    class: usize,
    id: Option<usize>,
    /// The track's cell (`Plan::track_id`).
    track: Option<usize>,
    /// Per value column (and aggregation), its cell.
    values: Vec<usize>,
    /// The first cell after the asked-for columns (coloc details).
    extras_from: usize,
}

/// Columns that are always there, first - never a value column.
pub(crate) fn is_leading(column: &Column) -> bool {
    matches!(
        column,
        Column::ImageName | Column::ObjectClass | Column::ObjectId | Column::TrackId
    )
}

/// How grouped rows (per image, well, folder; heatmap cells) sum up with
/// `aggregation` - none for the quartiles (time courses and tracks only).
pub(super) fn aggregation(aggregation: ExportAggregation) -> Option<Aggregation> {
    Some(match aggregation {
        ExportAggregation::Avg => Aggregation::Avg,
        ExportAggregation::Median => Aggregation::Median,
        ExportAggregation::Stddev => Aggregation::Stddev,
        ExportAggregation::Sum => Aggregation::Sum,
        ExportAggregation::Min => Aggregation::Min,
        ExportAggregation::Max => Aggregation::Max,
        ExportAggregation::Skewness => Aggregation::Skewness,
        ExportAggregation::Q1 | ExportAggregation::Q3 => return None,
    })
}

fn aggregation_suffix(aggregation: &Aggregation) -> &'static str {
    match aggregation {
        Aggregation::Avg => "avg",
        Aggregation::Median => "median",
        Aggregation::Stddev => "stddev",
        Aggregation::Sum => "sum",
        Aggregation::Min => "min",
        Aggregation::Max => "max",
        Aggregation::Skewness => "skewness",
    }
}

/// A column's format 1 name and the factor its values are multiplied by
/// (see [`crate::results::present`]).
pub(super) fn column_name(column: &Column, unit: LengthUnit, classes: &[Class]) -> (String, f64) {
    let presented = crate::results::present::present(column, unit, classes);
    (presented.name, presented.factor)
}

/// What the column `name` is called in grouped rows.
fn grouped_name(name: &str, column: &Column, rows: TableRows, suffix: &str) -> String {
    match (column, rows) {
        (Column::Count, TableRows::Image) => "count".to_string(),
        (Column::Count, _) => format!("count_per_image_{suffix}"),
        _ => format!("{name}_{suffix}"),
    }
}

/// The header of the value `column` in a table of `rows` with the
/// defaults: lengths in µm, grouped rows with the mean.
pub(crate) fn table_column_name(column: &Column, rows: TableRows, classes: &[Class]) -> String {
    let (name, _) = column_name(column, LengthUnit::default(), classes);
    match rows {
        TableRows::Object => name,
        _ => grouped_name(&name, column, rows, aggregation_suffix(&Aggregation::Avg)),
    }
}

impl ValueColumn {
    fn header(&self) -> String {
        format!("{}{}", self.name, self.ending)
    }
}

/// The unit of a column's values for the About sheet (see
/// [`crate::results::present`]).
pub(super) fn unit_label(column: &Column, unit: LengthUnit) -> String {
    crate::results::present::present(column, unit, &[]).unit
}

/// One written value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Out {
    Empty,
    Text(String),
    /// A number as it is: counts, planes, and values the results hold in
    /// double precision (a time course's statistics, measurements,
    /// tracks) - written in full.
    Number(f64),
    /// A value the results hold in single precision (the tables' cells):
    /// written at that precision, not with the tail a double shows of it.
    Single(f64),
}

pub(super) fn value(cell: &Cell, factor: f64) -> Out {
    match &cell.value {
        CellValue::Empty => Out::Empty,
        CellValue::String(text) => Out::Text(text.clone()),
        CellValue::Class((name, _)) => Out::Text(name.clone()),
        CellValue::Float(v) if v.is_finite() => Out::Single(f64::from(*v) * factor),
        CellValue::Float(_) => Out::Empty,
        CellValue::Integer(v) => Out::Number(*v as f64 * factor),
    }
}

/// `cell` as the value `column` has in `row` ([`value`] of the list's cell).
/// `cell` holds the value of the row before (none in row 0 of a piece), so
/// a repeated text isn't copied again.
fn set_cell(cell: &mut Out, column: &ObjectValues, row: usize, factor: f64) {
    *cell = match column {
        ObjectValues::Texts { texts, rows } => {
            if row > 0 && rows[row] == rows[row - 1] {
                return;
            }
            match rows[row] {
                Some(at) => Out::Text(texts[at as usize].clone()),
                None => Out::Empty,
            }
        }
        ObjectValues::Ids(ids) => {
            let at = row * ObjectValues::ID_LEN;
            let id = ids.get(at..at + ObjectValues::ID_LEN).unwrap_or_default();
            if let Out::Text(text) = cell {
                text.clear();
                text.push_str(id);
                return;
            }
            Out::Text(id.to_string())
        }
        ObjectValues::Numbers(values) if values[row].is_nan() => Out::Empty,
        ObjectValues::Numbers(values) => Out::Number(values[row] * factor),
        ObjectValues::Singles(values) if values[row].is_finite() => {
            Out::Single(f64::from(values[row]) * factor)
        }
        ObjectValues::Singles(_) => Out::Empty,
    };
}

/// Where a table's rows go.
pub(super) trait Sink {
    fn row(&mut self, cells: &[Out]) -> Result<(), InternalErrors>;
    /// Whether it uses the objects' ids - else their cells may be empty.
    fn object_ids(&self) -> bool {
        true
    }
}

/// A CSV file: UTF-8, `,`, `.` decimals, `"` quoting where needed, `\n`.
pub(super) struct CsvSink {
    out: std::io::BufWriter<std::fs::File>,
    path: PathBuf,
    line: Vec<u8>,
}

impl CsvSink {
    pub(super) fn create(path: &Path) -> Result<Self, InternalErrors> {
        let file = std::fs::File::create(path)
            .map_err(|e| InternalErrors::Io(format!("Could not create {}: {e}", path.display())))?;
        Ok(Self {
            out: std::io::BufWriter::new(file),
            path: path.to_path_buf(),
            line: Vec::new(),
        })
    }

    pub(super) fn finish(mut self) -> Result<(), InternalErrors> {
        self.out.flush().map_err(|e| {
            InternalErrors::Io(format!("Could not write {}: {e}", self.path.display()))
        })
    }
}

impl Sink for CsvSink {
    fn row(&mut self, cells: &[Out]) -> Result<(), InternalErrors> {
        self.line.clear();
        push_csv_line(&mut self.line, cells);
        self.out.write_all(&self.line).map_err(|e| {
            InternalErrors::Io(format!("Could not write {}: {e}", self.path.display()))
        })
    }
}

/// Appends `cells` as a line of a CSV file.
pub(super) fn push_csv_line<'a>(line: &mut Vec<u8>, cells: impl IntoIterator<Item = &'a Out>) {
    for (i, cell) in cells.into_iter().enumerate() {
        if i > 0 {
            line.push(b',');
        }
        match cell {
            Out::Empty => {}
            Out::Number(v) => line.extend_from_slice(number_text(*v).as_bytes()),
            Out::Single(v) => line.extend_from_slice(single_text(*v).as_bytes()),
            Out::Text(text) => {
                if text.contains([',', '"', '\n', '\r']) {
                    line.push(b'"');
                    line.extend_from_slice(text.replace('"', "\"\"").as_bytes());
                    line.push(b'"');
                } else {
                    line.extend_from_slice(text.as_bytes());
                }
            }
        }
    }
    line.push(b'\n');
}

/// A number as written: whole numbers without a decimal point, others as
/// short as they read back the same, never with thousands separators.
fn number_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// [`number_text`] of a value held in single precision: printed at that
/// precision, not as a long tail (0.1f32 is 0.10000000149011612 as f64).
fn single_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v as f32)
    }
}

/// The number [`single_text`] prints: 0.1 for 0.1f32, not the
/// 0.10000000149011612 it is as f64 - so a workbook holds the numbers the
/// CSV does.
pub(super) fn as_printed(v: f64) -> f64 {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        v
    } else {
        single_text(v).parse().unwrap_or(v)
    }
}

/// A sheet of a workbook, written top to bottom.
struct SheetSink<'a> {
    sheet: &'a mut Worksheet,
    row: u32,
}

impl Sink for SheetSink<'_> {
    fn row(&mut self, cells: &[Out]) -> Result<(), InternalErrors> {
        for (col, cell) in cells.iter().enumerate() {
            let col = col as u16;
            match cell {
                Out::Empty => {}
                Out::Number(v) => {
                    self.sheet
                        .write_number(self.row, col, *v)
                        .map_err(xlsx_error)?;
                }
                Out::Single(v) => {
                    self.sheet
                        .write_number(self.row, col, as_printed(*v))
                        .map_err(xlsx_error)?;
                }
                Out::Text(text) => {
                    self.sheet
                        .write_string(self.row, col, text)
                        .map_err(xlsx_error)?;
                }
            }
        }
        self.row += 1;
        Ok(())
    }
}

fn xlsx_error(e: rust_xlsxwriter::XlsxError) -> InternalErrors {
    InternalErrors::Io(format!("Could not write the workbook: {e}"))
}

/// A workbook of `tables`: a sheet each, named by it.
pub(super) fn write_sheets(
    path: &Path,
    tables: &[(String, Vec<Vec<Out>>)],
) -> Result<(), InternalErrors> {
    let mut workbook = Workbook::new();
    let mut used: Vec<String> = Vec::new();
    for (name, rows) in tables {
        let sheet = workbook.add_worksheet();
        sheet
            .set_name(sheet_name(name, &mut used))
            .map_err(xlsx_error)?;
        let mut sink = SheetSink { sheet, row: 0 };
        for row in rows {
            sink.row(row)?;
        }
    }
    workbook
        .save(path)
        .map_err(|e| InternalErrors::Io(format!("Could not write {}: {e}", path.display())))
}

/// A workbook with a sheet per part and the `About` sheet.
fn write_workbook(
    path: &Path,
    rows: &dyn Rows,
    results: &dyn ResultsSource,
    parts: &[Part],
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let mut workbook = Workbook::new();
    let mut used: Vec<String> = Vec::new();
    for part in parts {
        let sheet = workbook
            .add_worksheet_with_constant_memory()
            .map_err(xlsx_error)?;
        sheet
            .set_name(sheet_name(&part.sheet_name(), &mut used))
            .map_err(xlsx_error)?;
        rows.write_part(results, part, &mut SheetSink { sheet, row: 0 }, cancel)?;
    }
    let about = workbook.add_worksheet();
    about.set_name("About").map_err(xlsx_error)?;
    for (row, cells) in rows.about().iter().enumerate() {
        for (col, text) in cells.iter().enumerate() {
            about
                .write_string(row as u32, col as u16, text)
                .map_err(xlsx_error)?;
        }
    }
    workbook
        .save(path)
        .map_err(|e| InternalErrors::Io(format!("Could not write {}: {e}", path.display())))
}

/// A sheet name Excel takes (at most 31 characters, none of `[]:*?/\`),
/// unique in its workbook and never `About`.
fn sheet_name(wanted: &str, used: &mut Vec<String>) -> String {
    let clean: String = wanted
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '_' } else { c })
        .collect();
    let base: String = clean.chars().take(31).collect();
    let mut name = base.clone();
    let mut n = 2;
    while used.iter().any(|u| u.eq_ignore_ascii_case(&name)) || name.eq_ignore_ascii_case("About") {
        let suffix = format!("_{n}");
        name = format!(
            "{}{suffix}",
            base.chars().take(31 - suffix.len()).collect::<String>()
        );
        n += 1;
    }
    used.push(name.clone());
    name
}

/// The images of a run in `scope` (relative paths, `/` separated) - of
/// them only those in `only`, where given.
pub(super) fn scope_images(
    results: &dyn ResultsSource,
    scope: ImageScope,
    only: Option<&[String]>,
) -> Result<Vec<String>, InternalErrors> {
    let only: Option<std::collections::HashSet<String>> =
        only.map(|paths| paths.iter().map(|p| p.replace('\\', "/")).collect());
    Ok(results
        .get_images()?
        .into_iter()
        .filter(|image| match scope {
            ImageScope::All => true,
            ImageScope::Included => !image.disabled,
            ImageScope::LeftOut => image.disabled,
        })
        .map(|image| image.rel_path.to_string_lossy().replace('\\', "/"))
        .filter(|path| only.as_ref().is_none_or(|only| only.contains(path)))
        .collect())
}

impl Rows for Plan {
    fn images(&self) -> &[String] {
        &self.images
    }

    fn classes(&self) -> Option<Vec<ObjectClass>> {
        self.classes.clone()
    }

    fn write_part(
        &self,
        results: &dyn ResultsSource,
        part: &Part,
        sink: &mut dyn Sink,
        cancel: &AtomicBool,
    ) -> Result<(), InternalErrors> {
        Plan::write_part(self, results, part, sink, cancel)
    }

    fn about(&self) -> Vec<[String; 3]> {
        Plan::about(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_named_and_converted_in_the_export_unit() {
        let (name, factor) = column_name(&Column::AreaSizeNm, LengthUnit::Um, &[]);
        assert_eq!((name.as_str(), factor), ("area_um2", 1e-6));
        let (name, factor) = column_name(&Column::AreaSizeNm, LengthUnit::Nm, &[]);
        assert_eq!((name.as_str(), factor), ("area_nm2", 1.0));
        assert_eq!(
            column_name(&Column::PerimeterNm, LengthUnit::Um, &[]).0,
            "perimeter_um"
        );
        assert_eq!(
            column_name(&Column::VolumeNm, LengthUnit::Um, &[]).0,
            "volume_um3"
        );
        assert_eq!(
            column_name(&Column::SurfaceAreaNm, LengthUnit::Um, &[]).0,
            "surface_area_um2"
        );
        assert_eq!(
            column_name(&Column::AreaSizePx, LengthUnit::Um, &[]),
            ("area_px".into(), 1.0)
        );
        assert_eq!(
            column_name(&Column::IntensityAvg(1), LengthUnit::Um, &[]).0,
            "intensity_mean_gray_ch1"
        );
    }

    #[test]
    fn numbers_are_written_plainly() {
        assert_eq!(number_text(3.0), "3");
        assert_eq!(single_text(0.1f32 as f64), "0.1");
        assert_eq!(number_text(70.71067811865476), "70.71067811865476");
        assert_eq!(number_text(-2.5), "-2.5");
        // A workbook holds the number the CSV prints.
        assert_eq!(as_printed(0.1f32 as f64), 0.1);
        assert_eq!(as_printed(-3.0), -3.0);
        assert!(as_printed(f64::NAN).is_nan());
        assert_eq!(number_text(1234567.0), "1234567");
    }

    #[test]
    fn sheet_names_fit_excel_and_stay_unique() {
        let mut used = Vec::new();
        assert_eq!(sheet_name("a/b", &mut used), "a_b");
        assert_eq!(sheet_name("a:b", &mut used), "a_b_2");
        assert_eq!(sheet_name("About", &mut used), "About_2");
        assert_eq!(sheet_name(&"x".repeat(40), &mut used).len(), 31);
    }
}
