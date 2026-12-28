//! # drawing
//!
//! What a picture of an image with its objects drawn needs from the
//! results: the planes its analysis ran on, and each object of a plane -
//! box, classes, mask - one at a time (a whole slide's objects never in
//! RAM at once). The same for a label image, numbered from the top. The
//! drawing itself is the export's (`exports::local`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-25
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::ResultsGenerator;
use super::sql::class_filter_sql;
use crate::results::{DrawnObject, LabelObject, LabelScope};
use evanalyzer_cfg::core_types::InternalErrors;

impl ResultsGenerator {
    /// The planes `(z, t)` of image `rel_path` its analysis ran on, by t
    /// then z. Results that don't record them: the planes its objects are
    /// on. Empty: none (an image without objects in older results).
    pub fn analysed_planes(&self, rel_path: &str) -> Result<Vec<(u32, u32)>, InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        let source = match self.analysed_planes_recorded() {
            true => {
                "SELECT t AS t_stack, UNNEST(z_stacks_analyzed) AS z_stack \
                 FROM (SELECT UNNEST(t_stacks_analyzed) AS t, z_stacks_analyzed FROM images \
                       WHERE image_rel_path = ? AND t_stacks_analyzed IS NOT NULL)"
            }
            false => "SELECT t_stack, z_stack FROM objects WHERE image_rel_path = ?",
        };
        let mut stmt = self
            .database
            .prepare(&format!(
                "SELECT DISTINCT z_stack, t_stack FROM ({source}) \
                 WHERE t_stack >= 0 AND z_stack >= 0 ORDER BY t_stack, z_stack"
            ))
            .map_err(err)?;
        stmt.query_map([rel_path], |row| {
            Ok((row.get::<_, i64>(0)? as u32, row.get::<_, i64>(1)? as u32))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)
    }

    /// Each object of image `rel_path` on plane `(z, t)` - of the classes
    /// `wanted` (`None`: all) - handed to `each` one at a time.
    pub fn for_each_drawn_object(
        &self,
        rel_path: &str,
        (z, t): (u32, u32),
        wanted: Option<&[u32]>,
        each: &mut dyn FnMut(DrawnObject) -> Result<(), InternalErrors>,
    ) -> Result<(), InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        let mask_expr = match self.has_masks()? {
            true => "mask",
            false => "NULL::BLOB",
        };
        let volume_expr = match self.has_volume_columns()? {
            true => {
                "CASE WHEN ndim = 3 THEN bbox_zmin_px END, \
                     CASE WHEN ndim = 3 THEN bbox_zmax_px - bbox_zmin_px + 1 END"
            }
            false => "NULL::UINTEGER, NULL::UINTEGER",
        };
        let class_filter = match wanted {
            Some([]) => return Ok(()),
            Some(ids) => format!(" AND {}", class_filter_sql("object_class_id", ids)),
            None => String::new(),
        };
        let sql = format!(
            "SELECT bbox_xmin_px, bbox_ymin_px, bbox_xmax_px, bbox_ymax_px, \
             CAST(object_class_id AS INTEGER[]), {mask_expr}, {volume_expr} \
             FROM objects WHERE image_rel_path = ? AND {} AND t_stack = ?{class_filter}",
            self.object_on_plane_sql("", z)?
        );
        let mut stmt = self.database.prepare(&sql).map_err(err)?;
        let mut rows = stmt
            .query(duckdb::params![rel_path, t as i64])
            .map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            each(DrawnObject {
                bbox: [
                    row.get(0).map_err(err)?,
                    row.get(1).map_err(err)?,
                    row.get(2).map_err(err)?,
                    row.get(3).map_err(err)?,
                ],
                classes: int_list(row.get(4).map_err(err)?),
                mask: row.get(5).map_err(err)?,
                volume: (row.get(6).map_err(err)?, row.get(7).map_err(err)?),
            })?;
        }
        Ok(())
    }

    /// The classes that have objects, and whether the objects' masks are
    /// stored (also true without any object).
    pub fn label_classes(&self) -> Result<(Vec<u32>, bool), InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        let classes = self
            .database
            .prepare(
                "SELECT DISTINCT id FROM (SELECT UNNEST(object_class_id) AS id FROM objects) \
                 WHERE id > 0 ORDER BY id",
            )
            .map_err(err)?
            .query_map([], |row| row.get::<_, i32>(0).map(|id| id as u32))
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        let masks = match self.has_masks()? {
            true => "count(mask) > 0",
            false => "false",
        };
        let stored = self
            .database
            .query_row(
                &format!("SELECT count(*) = 0 OR {masks} FROM objects"),
                [],
                |row| row.get(0),
            )
            .map_err(err)?;
        Ok((classes, stored))
    }

    /// The width and height image `rel_path` was analysed in.
    pub fn image_size(&self, rel_path: &str) -> Result<Option<(u32, u32)>, InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        let mut stmt = self
            .database
            .prepare("SELECT width, height FROM images WHERE image_rel_path = ?")
            .map_err(err)?;
        let mut rows = stmt.query([rel_path]).map_err(err)?;
        match rows.next().map_err(err)? {
            Some(row) => Ok(Some((row.get(0).map_err(err)?, row.get(1).map_err(err)?))),
            None => Ok(None),
        }
    }

    /// The highest label `scope` needs: its objects on the plane - in
    /// results with volumes on all z-planes, as they are numbered there.
    pub fn count_label_objects(&self, scope: LabelScope) -> Result<u64, InternalErrors> {
        let (z, t) = scope.plane;
        let on_plane = match self.has_volumes()? {
            true => "true".to_string(),
            false => self.object_on_plane_sql("", z)?,
        };
        if scope.classes.is_empty() {
            return Ok(0);
        }
        self.database
            .query_row(
                &format!(
                    "SELECT count(*) FROM objects WHERE image_rel_path = ? AND t_stack = ? \
                     AND {on_plane} AND {}",
                    class_filter_sql("object_class_id", scope.classes)
                ),
                duckdb::params![scope.rel_path, t as i64],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count as u64)
            .map_err(|e| InternalErrors::Io(e.to_string()))
    }

    /// Each object of `scope` whose box starts in the rows `from..to`,
    /// from the top, then from the left (the ids, new in every run, only
    /// decide between objects of the same place and shape). Results with
    /// volumes number the objects over all z-planes, so an object has the
    /// same label on each.
    pub fn for_each_label_object(
        &self,
        scope: LabelScope,
        (from, to): (u32, u32),
        each: &mut dyn FnMut(LabelObject) -> Result<(), InternalErrors>,
    ) -> Result<(), InternalErrors> {
        let err = |e: duckdb::Error| InternalErrors::Io(e.to_string());
        if scope.classes.is_empty() {
            return Ok(());
        }
        let (z, t) = scope.plane;
        let mask = match self.has_masks()? {
            true => "mask",
            false => "NULL::BLOB",
        };
        let order = format!(
            "bbox_ymin_px, bbox_xmin_px, bbox_ymax_px, bbox_xmax_px, {}object_id",
            if self.has_masks()? { "mask, " } else { "" }
        );
        let columns = format!(
            "CAST(object_id AS VARCHAR) AS id, bbox_xmin_px, bbox_ymin_px, bbox_xmax_px, \
             bbox_ymax_px, CAST(object_class_id AS INTEGER[]) AS classes, {mask} AS mask"
        );
        let of_image = format!(
            "FROM objects WHERE image_rel_path = ? AND t_stack = ? AND {}",
            class_filter_sql("object_class_id", scope.classes)
        );
        let on_plane = self.object_on_plane_sql("", z)?;
        let rows = format!("bbox_ymin_px >= {from} AND bbox_ymin_px < {to}");
        let sql = match self.has_volumes()? {
            true => format!(
                "SELECT id, bbox_xmin_px, bbox_ymin_px, bbox_xmax_px, bbox_ymax_px, classes, \
                 mask, zmin, depth, label FROM ( \
                   SELECT {columns}, bbox_zmin_px, bbox_zmax_px, \
                     CASE WHEN ndim = 3 THEN bbox_zmin_px END AS zmin, \
                     CASE WHEN ndim = 3 THEN bbox_zmax_px - bbox_zmin_px + 1 END AS depth, \
                     row_number() OVER (ORDER BY bbox_zmin_px, {order}) AS label {of_image}) \
                 WHERE {on_plane} AND {rows} ORDER BY label"
            ),
            false => format!(
                "SELECT {columns}, NULL::UINTEGER, NULL::UINTEGER, NULL::BIGINT \
                 {of_image} AND {on_plane} AND {rows} ORDER BY {order}"
            ),
        };
        let mut stmt = self.database.prepare(&sql).map_err(err)?;
        let mut rows = stmt
            .query(duckdb::params![scope.rel_path, t as i64])
            .map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            each(LabelObject {
                id: row.get(0).map_err(err)?,
                label: row
                    .get::<_, Option<i64>>(9)
                    .map_err(err)?
                    .map(|label| label as u64),
                object: DrawnObject {
                    bbox: [
                        row.get(1).map_err(err)?,
                        row.get(2).map_err(err)?,
                        row.get(3).map_err(err)?,
                        row.get(4).map_err(err)?,
                    ],
                    classes: int_list(row.get(5).map_err(err)?),
                    mask: row.get(6).map_err(err)?,
                    volume: (row.get(7).map_err(err)?, row.get(8).map_err(err)?),
                },
            })?;
        }
        Ok(())
    }
}

/// A DuckDB `INTEGER[]` as a list - empty for NULL.
fn int_list(value: duckdb::types::Value) -> Vec<i32> {
    match value {
        duckdb::types::Value::List(values) => values
            .into_iter()
            .filter_map(|v| match v {
                duckdb::types::Value::Int(i) => Some(i),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}
