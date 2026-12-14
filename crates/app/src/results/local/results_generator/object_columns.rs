//! # object_columns
//!
//! The object list column by column, for a table of all its rows (an
//! export, a script): only the columns asked for are read, millions of
//! objects in pieces - the list's cells would be read and built for the
//! app's table, page by page.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::*;
use crate::results::{ObjectColumns, ObjectColumnsFilter, ObjectValues};
use duckdb::arrow::array::{Array, Float32Array, Float64Array, StringArray};
use duckdb::arrow::record_batch::RecordBatch;

impl ResultsGenerator {
    /// See `ResultsSource::get_object_columns`.
    pub fn get_object_columns(
        &self,
        filter: &ObjectColumnsFilter,
    ) -> Result<Option<ObjectColumns>, InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        let mut values = vec![Reading::texts()];
        // The columns of each query: first the objects' own; a column of
        // other objects (children, a parent) alone, one after the other -
        // each is a join over them all, in one query all were in memory at
        // once (12 columns, 5.5M objects: 3.8 GB, and slower).
        let mut queries = vec![vec![(0, "image_rel_path".to_string())]];
        for (i, column) in filter.columns.iter().enumerate() {
            let Some((sql, reading)) = self.object_column_sql(column)? else {
                return Ok(None);
            };
            values.push(reading);
            match column {
                Column::Children(_)
                | Column::Parent(ParentColumn {
                    value: ParentValue::Of(_),
                    ..
                })
                | Column::MeasurementObject(_) => queries.push(vec![(i + 1, sql)]),
                _ => queries[0].push((i + 1, sql)),
            }
        }

        let classes = self.get_object_classes()?;
        let list = ListFilter {
            plane: filter.plane,
            images: crate::results::ImageSet::All,
            object_classes: filter.object_classes.clone(),
            columns: Vec::new(),
            with_coloc_details: false,
            related_to: None,
            page: filter.page.clone(),
            transpond_table: false,
            sort: None,
        };
        let limit = filter.page.limit.max(0);
        let mut next = None;
        if let Some((mut conditions, class_ids)) =
            self.object_list_base_conditions(&list, ImageSelection::of(&filter.images), &classes)?
        {
            push_object_list_conditions(&mut conditions, class_ids.as_deref(), &None);
            if let Some(after) = &filter.page.after {
                conditions.push(format!("object_id > '{}'::UUID", after.replace('\'', "''")));
            }
            let conditions = conditions.join(" AND ");
            // First the piece's first and last id, then its rows: as the
            // list's pages (`get_object_list_of`).
            let (first, last, count): (Option<String>, Option<String>, i64) = self
                .database
                .query_row(
                    &format!(
                        "SELECT MIN(object_id)::VARCHAR, MAX(object_id)::VARCHAR, COUNT(*) FROM \
                         (SELECT object_id FROM objects WHERE {conditions} \
                          ORDER BY object_id LIMIT {limit})"
                    ),
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(err)?;
            if let (Some(first), Some(last)) = (first, last) {
                for query in &queries {
                    let select: Vec<&str> = query.iter().map(|(_, sql)| sql.as_str()).collect();
                    let sql = format!(
                        "SELECT {} FROM objects WHERE {conditions} \
                         AND object_id BETWEEN '{first}'::UUID AND '{last}'::UUID \
                         ORDER BY object_id",
                        select.join(", ")
                    );
                    let mut statement = self.database.prepare(&sql).map_err(err)?;
                    // `step` (unlike the iterator) returns its errors.
                    drop(statement.stream_arrow([]).map_err(err)?);
                    while let Some(chunk) = statement.step().map_err(err)? {
                        let batch = RecordBatch::from(&chunk);
                        for (i, (at, _)) in query.iter().enumerate() {
                            values[*at].read(&batch, i)?;
                        }
                    }
                }
                if count >= i64::from(limit) {
                    next = Some(last);
                }
            }
        }
        let mut values = values.into_iter().map(|v| v.values);
        Ok(Some(ObjectColumns {
            images: values.next().unwrap_or_default(),
            columns: values.collect(),
            next,
        }))
    }

    /// See `ResultsSource::count_objects`.
    pub fn count_objects(&self, classes: Option<&[ObjectClass]>) -> Result<u64, InternalErrors> {
        let condition = match classes {
            None => "TRUE".to_string(),
            Some(classes) => {
                let ids: Vec<u32> = classes.iter().filter_map(|c| c.to_u32()).collect();
                if ids.is_empty() {
                    return Ok(0);
                }
                class_filter_sql("object_class_id", &ids)
            }
        };
        self.database
            .query_row(
                &format!("SELECT COUNT(*) FROM objects WHERE {condition}"),
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count.max(0) as u64)
            .map_err(|e| InternalErrors::Io(e.to_string()))
    }

    /// The SQL of `column`'s value of an object - the value the object
    /// list's cell holds (`cell_for_column`) - and how it is read. `None`:
    /// these results don't have it in this form.
    fn object_column_sql(
        &self,
        column: &Column,
    ) -> Result<Option<(String, Reading)>, InternalErrors> {
        let single = |sql: String| Some((format!("CAST({sql} AS FLOAT)"), Reading::singles()));
        let whole = |sql: String| Some((format!("CAST({sql} AS DOUBLE)"), Reading::numbers()));
        Ok(match column {
            Column::ObjectId => Some(("object_id::VARCHAR".into(), Reading::ids())),
            // 0 is "not tracked".
            Column::TrackId => Some((
                "CAST(NULLIF(track_id, 0) AS VARCHAR)".into(),
                Reading::texts(),
            )),
            Column::ImageName => Some(("image_name".into(), Reading::texts())),
            Column::ObjectClass => Some((
                // Without a class the list is empty or holds a NULL only.
                "COALESCE(NULLIF(array_to_string(CAST(object_class_name AS VARCHAR[]), ', '), ''), \
                 CAST(seg_class_name AS VARCHAR), '')"
                    .into(),
                Reading::texts(),
            )),
            Column::Count => whole("1".into()),
            Column::AreaSizePx | Column::ColocCount(_) | Column::Coloc(_) => {
                whole(column_aggregate_expr(column)?)
            }
            // A channel that wasn't measured: 0, as in the list.
            Column::IntensitySum(_)
            | Column::IntensityAvg(_)
            | Column::IntensityMin(_)
            | Column::IntensityMax(_) => {
                single(format!("COALESCE({}, 0)", column_aggregate_expr(column)?))
            }
            Column::AreaSizeNm
            | Column::PerimeterPx
            | Column::PerimeterNm
            | Column::Circularity
            | Column::Solidity
            | Column::Eccentricity => single(column_aggregate_expr(column)?),
            Column::Measurement(m)
                if m.per_object && self.has_object_column("measurement_values")? =>
            {
                single(column_aggregate_expr(column)?)
            }
            // `objects`: the row's own columns, the subquery has some of
            // the same name.
            Column::Measurement(m) if !m.per_object => single(format!(
                "(SELECT any_value(m.value) FROM measurements m WHERE m.region = 'image' \
                 AND m.key = '{}' AND m.image_rel_path = objects.image_rel_path \
                 AND m.z_stack IS NOT DISTINCT FROM objects.z_stack \
                 AND m.t_stack = objects.t_stack)",
                m.key.replace('\'', "''")
            )),
            Column::MeasurementObject(m) => Some((
                format!(
                    "(SELECT CAST(any_value(m.related_object_id) AS VARCHAR) FROM measurements m \
                     WHERE m.region = 'object' AND m.key = '{}' \
                     AND m.object_id = objects.object_id)",
                    m.key.replace('\'', "''")
                ),
                Reading::texts(),
            )),
            Column::Children(c) if matches!(c.value, ChildValue::Count) => {
                whole(format!("COALESCE({}, 0)", related_value_expr(column)?))
            }
            Column::Parent(p) if matches!(p.value, ParentValue::Id) => {
                Some((related_value_expr(column)?, Reading::texts()))
            }
            Column::Children(_) | Column::Parent(_) => single(related_value_expr(column)?),
            column if is_value_column(column) => single(column_aggregate_expr(column)?),
            // Older results: an object's values only in `measurements`.
            _ => None,
        })
    }
}

/// A column being read, batch by batch.
struct Reading {
    values: ObjectValues,
    /// Of `ObjectValues::Texts`: where each text is.
    places: HashMap<String, u32>,
}

impl Reading {
    fn new(values: ObjectValues) -> Self {
        Reading {
            values,
            places: HashMap::new(),
        }
    }

    fn texts() -> Self {
        Self::new(ObjectValues::default())
    }

    fn ids() -> Self {
        Self::new(ObjectValues::Ids(String::new()))
    }

    fn numbers() -> Self {
        Self::new(ObjectValues::Numbers(Vec::new()))
    }

    fn singles() -> Self {
        Self::new(ObjectValues::Singles(Vec::new()))
    }

    fn read(&mut self, batch: &RecordBatch, i: usize) -> Result<(), InternalErrors> {
        fn of<T: 'static>(batch: &RecordBatch, i: usize) -> Result<&T, InternalErrors> {
            batch
                .column(i)
                .as_any()
                .downcast_ref::<T>()
                .ok_or_else(|| InternalErrors::Internal(format!("object column {i}: its type")))
        }
        match &mut self.values {
            ObjectValues::Numbers(values) => {
                let array = of::<Float64Array>(batch, i)?;
                values.extend(array.iter().map(|v| v.unwrap_or(f64::NAN)));
            }
            ObjectValues::Singles(values) => {
                let array = of::<Float32Array>(batch, i)?;
                values.extend(array.iter().map(|v| v.unwrap_or(f32::NAN)));
            }
            ObjectValues::Ids(ids) => {
                let array = of::<StringArray>(batch, i)?;
                array.iter().flatten().for_each(|id| ids.push_str(id));
            }
            ObjectValues::Texts { texts, rows } => {
                for text in of::<StringArray>(batch, i)? {
                    let Some(text) = text else {
                        rows.push(None);
                        continue;
                    };
                    // Mostly the text of the row before.
                    if let Some(Some(last)) = rows.last()
                        && texts[*last as usize] == text
                    {
                        rows.push(Some(*last));
                        continue;
                    }
                    let place = match self.places.get(text) {
                        Some(place) => *place,
                        None => {
                            let place = texts.len() as u32;
                            texts.push(text.to_string());
                            self.places.insert(text.to_string(), place);
                            place
                        }
                    };
                    rows.push(Some(place));
                }
            }
        }
        Ok(())
    }
}
