//! # test_support
//!
//! Shared test-only fixtures for `results_generator`/`results_exporter`/
//! `results_charts` tests — a schema kept in sync with evanalyzer_core's
//! `duckdb.rs` `CREATE_TABLES`, plus a small builder for objects carrying
//! just the fields a given test actually varies, defaulting everything else
//! to an inert value. Centralized here (rather than each test module
//! hand-rolling its own INSERT, as `crates/cli/src/commands/test_support.rs`
//! and `results_exporter.rs`'s own earlier fixture both did) so the three
//! sibling `results_*` test suites can't quietly drift onto different
//! schemas.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-07-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
#![cfg(test)]

use duckdb::Connection;
use std::path::Path;

/// A test's results database and the temp folder it lives in: used as the
/// `ResultsGenerator` (it derefs to it); dropped, the database closes
/// first, then the folder goes - tests clean up after themselves.
pub(crate) struct TestResults {
    // In this order: the connection closes before the folder is removed.
    results: super::results_generator::ResultsGenerator,
    _dir: tempfile::TempDir,
}

impl TestResults {
    /// Opens the database at `path`, which lies in `dir`.
    pub(crate) fn open(dir: tempfile::TempDir, path: &Path) -> Self {
        Self {
            results: super::results_generator::ResultsGenerator::open_database(path.into())
                .expect("open database"),
            _dir: dir,
        }
    }
}

impl std::ops::Deref for TestResults {
    type Target = super::results_generator::ResultsGenerator;
    fn deref(&self) -> &Self::Target {
        &self.results
    }
}

/// A row's worth of single-channel (channel 0) intensity data, as the JSON
/// [`ObjectSpec::with_intensities`] takes (see [`json_columns_sql`]).
pub(crate) const CH0_INTENSITIES_JSON: &str = r#"{"0":{"sum_normalized":1.0,"sum_gray":255.0,"mean_normalized":0.5,"mean_gray":127.0,"min_normalized":0.0,"min_gray":0.0,"max_normalized":1.0,"max_gray":255.0}}"#;

/// The `objects` columns written from an [`ObjectSpec`]'s intensity and
/// colocalization JSON, in [`json_columns_sql`]'s order.
const JSON_DERIVED_COLUMNS: &str = "intensity_sum_gray, intensity_mean_gray, \
     intensity_min_gray, intensity_max_gray, coloc_partner_ids";

/// SQL for [`JSON_DERIVED_COLUMNS`] from the intensity JSON
/// (`{"<channel>": {"mean_gray": ..., ...}}` - `_normalized` keys are ignored) and the
/// colocalization JSON (`{"<class id>": ["<partner uuid>", ...]}`) that
/// `ObjectSpec`s are written with - keeps the fixtures short to write while
/// the table has the real per-channel lists and partner map: the JSON's
/// `<stat>_<kind>` fills `intensity_<stat>_<kind>`. Each list runs from
/// channel 0 to the highest channel in the JSON, a missing channel or
/// stat is NULL. `intensities` and `coloc` are the JSON texts; the result
/// is SQL literals, parsed here in Rust so the tests need no DuckDB JSON
/// extension (it would compile DuckDB a second time for this crate's
/// tests only).
fn json_columns_sql(intensities: &str, coloc: &str) -> String {
    let intensities: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(intensities).expect("intensities JSON is an object");
    let coloc: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(coloc).expect("coloc JSON is an object");
    let channel_count = intensities
        .keys()
        .map(|k| {
            k.parse::<usize>()
                .expect("intensities key is a channel number")
                + 1
        })
        .max()
        .unwrap_or(0);
    let mut columns = Vec::new();
    for stat in ["sum", "mean", "min", "max"] {
        {
            let kind = "gray";
            let values: Vec<String> = (0..channel_count)
                .map(|c| {
                    match intensities
                        .get(&c.to_string())
                        .and_then(|ch| ch.get(format!("{stat}_{kind}")))
                    {
                        None | Some(serde_json::Value::Null) => "NULL".to_string(),
                        Some(v) => format!("{:?}", v.as_f64().expect("intensity is a number")),
                    }
                })
                .collect();
            columns.push(format!("CAST([{}] AS DOUBLE[])", values.join(", ")));
        }
    }
    let entries: Vec<String> = coloc
        .iter()
        .map(|(class, partners)| {
            let class: i32 = class.parse().expect("coloc key is a class id");
            let partners: Vec<String> = partners
                .as_array()
                .expect("coloc value is a list of partner ids")
                .iter()
                .map(|p| {
                    format!(
                        "'{}'",
                        p.as_str()
                            .expect("partner id is a string")
                            .replace('\'', "''")
                    )
                })
                .collect();
            format!("{class}: [{}]", partners.join(", "))
        })
        .collect();
    columns.push(format!(
        "CAST(MAP {{{}}} AS MAP(INTEGER, UUID[]))",
        entries.join(", ")
    ));
    columns.join(", ")
}

fn create_schema(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE objects (
            image_name           VARCHAR NOT NULL, image_rel_path VARCHAR NOT NULL,
            c_stack               INTEGER, z_stack INTEGER, t_stack INTEGER,
            ndim UTINYINT NOT NULL DEFAULT 2,
            object_id             UUID NOT NULL,
            seg_class_name        VARCHAR, seg_class_id INTEGER,
            object_class_name     VARCHAR, object_class_id INTEGER[],
            parent_ids             MAP(INTEGER, UUID), track_id UBIGINT,
            centroid_x_px DOUBLE, centroid_y_px DOUBLE, centroid_z_px DOUBLE,
            centroid_x_nm DOUBLE, centroid_y_nm DOUBLE, centroid_z_nm DOUBLE,
            bbox_center_x_px DOUBLE, bbox_center_y_px DOUBLE, bbox_center_z_px DOUBLE,
            bbox_center_x_nm DOUBLE, bbox_center_y_nm DOUBLE, bbox_center_z_nm DOUBLE,
            bbox_xmin_px UINTEGER, bbox_ymin_px UINTEGER, bbox_zmin_px UINTEGER,
            bbox_xmax_px UINTEGER, bbox_ymax_px UINTEGER, bbox_zmax_px UINTEGER,
            bbox_xmin_nm DOUBLE, bbox_ymin_nm DOUBLE, bbox_zmin_nm DOUBLE,
            bbox_xmax_nm DOUBLE, bbox_ymax_nm DOUBLE, bbox_zmax_nm DOUBLE,
            area_px UBIGINT, area_nm2 DOUBLE, volume_px UBIGINT, volume_nm3 DOUBLE,
            perimeter_px DOUBLE, perimeter_nm DOUBLE, surface_area_nm2 DOUBLE,
            circularity DOUBLE, solidity DOUBLE, aspect_ratio DOUBLE, roundness DOUBLE, compactness DOUBLE,
            major_axis_px DOUBLE, minor_axis_px DOUBLE, major_axis_nm DOUBLE, minor_axis_nm DOUBLE,
            major_axis_angle DOUBLE, eccentricity DOUBLE,
            feret_diameter_px DOUBLE, min_feret_px DOUBLE, feret_diameter_nm DOUBLE, min_feret_nm DOUBLE,
            touches_edge BOOLEAN, touches_z_edge BOOLEAN,
            pixel_size_x_nm DOUBLE, pixel_size_y_nm DOUBLE, pixel_size_z_nm DOUBLE,
            image_bit_depth UTINYINT,
            intensity_sum_gray DOUBLE[],
            intensity_mean_gray DOUBLE[],
            intensity_min_gray DOUBLE[],
            intensity_max_gray DOUBLE[],
            intensity_std_gray DOUBLE[], intensity_median_gray DOUBLE[],
            intensity_lower_quartile_gray DOUBLE[], intensity_upper_quartile_gray DOUBLE[],
            intensity_mad_gray DOUBLE[],
            coloc_partner_ids MAP(INTEGER, UUID[]),
            measurement_values DOUBLE[]
        );
        CREATE TABLE images (
            image_name VARCHAR NOT NULL, image_rel_path VARCHAR NOT NULL PRIMARY KEY,
            successful BOOLEAN NOT NULL DEFAULT true, error_message VARCHAR,
            disabled BOOLEAN NOT NULL DEFAULT false, disabled_reason VARCHAR,
            width UINTEGER NOT NULL, height UINTEGER NOT NULL,
            c_stacks UINTEGER NOT NULL, z_stacks UINTEGER NOT NULL, t_stacks UINTEGER NOT NULL
        );
        CREATE TABLE classes (
            class_id INTEGER NOT NULL PRIMARY KEY, name VARCHAR NOT NULL, color UINTEGER
        );",
    )
    .expect("create test schema");
}

/// One object to seed via [`seed_db`]. Every field defaults to an inert
/// value (see [`ObjectSpec::new`]), so a test only ever sets what it's
/// actually varying — `area_px` (mapped to `Column::AreaSizePx`, plain
/// UBIGINT SQL column `area_px`) is the deliberate go-to numeric measurement
/// for chart/aggregate tests, since it needs no JSON parsing to control or
/// verify.
#[derive(Clone)]
pub(crate) struct ObjectSpec {
    pub(crate) image: &'static str,
    pub(crate) class_name: &'static str,
    pub(crate) class_id: i32,
    pub(crate) area_px: u64,
    pub(crate) z_stack: i32,
    pub(crate) t_stack: i32,
    pub(crate) intensities_json: String,
    pub(crate) coloc_json: String,
    pub(crate) centroid_x_px: f64,
    pub(crate) centroid_y_px: f64,
    /// Real pixel size of `image` in the `images` table — every object
    /// belonging to the same `image` must agree (the fixture uses whichever
    /// spec for that image it seeds last), so only set this on a test whose
    /// image heatmap needs a specific grid size.
    pub(crate) image_width: u32,
    pub(crate) image_height: u32,
    /// 0 = not tracked, as the analysis writes it.
    pub(crate) track_id: u64,
    /// A volume's object from z-plane `.0` to `.1` (then no `z_stack`);
    /// `None`: a plane's, on `z_stack`.
    pub(crate) volume: Option<(u32, u32)>,
}

impl ObjectSpec {
    pub(crate) fn new(
        image: &'static str,
        class_name: &'static str,
        class_id: i32,
        area_px: u64,
    ) -> Self {
        Self {
            image,
            class_name,
            class_id,
            area_px,
            z_stack: 0,
            t_stack: 0,
            intensities_json: "{}".to_string(),
            coloc_json: "{}".to_string(),
            centroid_x_px: 0.0,
            centroid_y_px: 0.0,
            image_width: 100,
            image_height: 100,
            track_id: 0,
            volume: None,
        }
    }

    /// A volume's object over z-planes `z_min` to `z_max`.
    pub(crate) fn in_volume(mut self, z_min: u32, z_max: u32) -> Self {
        self.volume = Some((z_min, z_max));
        self
    }

    pub(crate) fn in_track(mut self, track_id: u64) -> Self {
        self.track_id = track_id;
        self
    }

    pub(crate) fn at_plane(mut self, z_stack: i32, t_stack: i32) -> Self {
        self.z_stack = z_stack;
        self.t_stack = t_stack;
        self
    }

    pub(crate) fn with_intensities(mut self, json: &str) -> Self {
        self.intensities_json = json.to_string();
        self
    }

    pub(crate) fn with_coloc(mut self, json: &str) -> Self {
        self.coloc_json = json.to_string();
        self
    }

    pub(crate) fn at_centroid(mut self, x_px: f64, y_px: f64) -> Self {
        self.centroid_x_px = x_px;
        self.centroid_y_px = y_px;
        self
    }

    pub(crate) fn with_image_size(mut self, width: u32, height: u32) -> Self {
        self.image_width = width;
        self.image_height = height;
        self
    }
}

/// Creates `path`'s schema and seeds one row per `objects` entry (object id
/// deterministically derived from its index), one `images` row per distinct
/// image name seen (real per-image `c_stacks`/`z_stacks`/`t_stacks`,
/// computed from the seeded objects themselves - the highest channel key
/// across every seeded `intensities_json` for that image, `+1`, and the
/// highest `z_stack`/`t_stack` used by any seeded object overall, matching
/// what a real `DuckDbExporter::finalize_image` call would have written),
/// and one `classes` row per distinct `(class_id, class_name)` pair seen.
pub(crate) fn seed_db(path: &Path, objects: &[ObjectSpec]) {
    let conn = Connection::open(path).expect("open test db");
    create_schema(&conn);

    let mut images_seen: Vec<&str> = Vec::new();
    let mut classes_seen: Vec<(i32, &str)> = Vec::new();
    let mut max_channel_by_image: std::collections::HashMap<&str, i64> =
        std::collections::HashMap::new();
    let mut max_z_by_image: std::collections::HashMap<&str, i32> = std::collections::HashMap::new();
    let mut max_t_by_image: std::collections::HashMap<&str, i32> = std::collections::HashMap::new();
    let mut image_size: std::collections::HashMap<&str, (u32, u32)> =
        std::collections::HashMap::new();

    for (idx, spec) in objects.iter().enumerate() {
        let object_id = format!("00000000-0000-0000-0000-{idx:012}");
        conn.execute(
            "INSERT INTO objects (
                image_name, image_rel_path, t_stack, z_stack, object_id, seg_class_name, seg_class_id,
                object_class_name, object_class_id, track_id,
                centroid_x_px, centroid_y_px, centroid_x_nm, centroid_y_nm,
                bbox_xmin_px, bbox_ymin_px, bbox_xmax_px, bbox_ymax_px,
                bbox_xmin_nm, bbox_ymin_nm, bbox_xmax_nm, bbox_ymax_nm,
                area_px, area_nm2, perimeter_px, perimeter_nm,
                circularity, solidity, aspect_ratio, roundness, compactness,
                major_axis_px, minor_axis_px, eccentricity, touches_edge,
                pixel_size_x_nm, pixel_size_y_nm, pixel_size_z_nm,
                ndim, bbox_zmin_px, bbox_zmax_px
            ) VALUES (
                ?, ?, ?, ?, ?, ?, ?,
                ?, ?, ?,
                ?, ?, 0, 0,
                0, 0, 10, 10,
                0, 0, 0, 0,
                ?, ?, 40, 40,
                1.0, 1.0, 1.0, 1.0, 1.0,
                10, 10, 1.0, false,
                1.0, 1.0, 1.0,
                ?, ?, ?
            )",
            duckdb::params![
                spec.image,
                spec.image,
                spec.t_stack,
                spec.volume.is_none().then_some(spec.z_stack),
                object_id,
                spec.class_name,
                spec.class_id,
                format!("[\"{}\"]", spec.class_name),
                format!("[{}]", spec.class_id),
                spec.track_id,
                spec.centroid_x_px,
                spec.centroid_y_px,
                spec.area_px,
                spec.area_px as f64,
                if spec.volume.is_some() { 3u8 } else { 2 },
                spec.volume.map_or(spec.z_stack as u32, |(min, _)| min),
                spec.volume.map_or(spec.z_stack as u32, |(_, max)| max),
            ],
        )
        .unwrap_or_else(|e| panic!("insert object {idx}: {e}"));
        conn.execute(
            &format!(
                "UPDATE objects SET ({JSON_DERIVED_COLUMNS}) = ({}) \
                 WHERE object_id = CAST(? AS UUID)",
                json_columns_sql(&spec.intensities_json, &spec.coloc_json)
            ),
            duckdb::params![object_id],
        )
        .unwrap_or_else(|e| panic!("intensities/coloc of object {idx}: {e}"));

        if !images_seen.contains(&spec.image) {
            images_seen.push(spec.image);
        }
        image_size.insert(spec.image, (spec.image_width, spec.image_height));
        if !classes_seen
            .iter()
            .any(|(id, name)| *id == spec.class_id && *name == spec.class_name)
        {
            classes_seen.push((spec.class_id, spec.class_name));
        }

        let channel_max: i64 = parse_json_object_keys(&spec.intensities_json)
            .into_iter()
            .filter_map(|k| k.parse::<i64>().ok())
            .max()
            .unwrap_or(-1);
        let entry = max_channel_by_image.entry(spec.image).or_insert(-1);
        *entry = (*entry).max(channel_max);
        let z_entry = max_z_by_image.entry(spec.image).or_insert(0);
        *z_entry = (*z_entry).max(spec.volume.map_or(spec.z_stack, |(_, max)| max as i32));
        let t_entry = max_t_by_image.entry(spec.image).or_insert(0);
        *t_entry = (*t_entry).max(spec.t_stack);
    }

    for image in &images_seen {
        let c_stacks = (max_channel_by_image.get(image).copied().unwrap_or(-1) + 1).max(1);
        let z_stacks = max_z_by_image.get(image).copied().unwrap_or(0) + 1;
        let t_stacks = max_t_by_image.get(image).copied().unwrap_or(0) + 1;
        let (width, height) = image_size.get(image).copied().unwrap_or((100, 100));
        conn.execute(
            "INSERT INTO images (image_name, image_rel_path, width, height, c_stacks, z_stacks, t_stacks) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            duckdb::params![image, image, width, height, c_stacks, z_stacks, t_stacks],
        )
        .unwrap_or_else(|e| panic!("insert image {image}: {e}"));
    }

    for (id, name) in &classes_seen {
        conn.execute(
            "INSERT INTO classes (class_id, name, color) VALUES (?, ?, 0)",
            duckdb::params![id, name],
        )
        .unwrap_or_else(|e| panic!("insert class {name}: {e}"));
    }
}

/// Seeds a large synthetic database for benchmarks: `images` images x
/// `classes` classes x `per_class` objects each, with random measurements
/// and random (v4) object ids like real data. Bulk `INSERT ... SELECT`, so
/// millions of rows take seconds instead of the per-row inserts of
/// [`seed_db`].
pub(crate) fn seed_synthetic_db(path: &Path, images: u32, classes: u32, per_class: u32) {
    let conn = Connection::open(path).expect("open bench db");
    create_schema(&conn);
    let json_derived = json_columns_sql(CH0_INTENSITIES_JSON, "{}");
    conn.execute_batch(&format!(
        "INSERT INTO objects (
            image_name, image_rel_path, c_stack, z_stack, t_stack, object_id,
            seg_class_name, seg_class_id, object_class_name, object_class_id, track_id,
            centroid_x_px, centroid_y_px, centroid_x_nm, centroid_y_nm,
            bbox_xmin_px, bbox_ymin_px, bbox_xmax_px, bbox_ymax_px,
            bbox_xmin_nm, bbox_ymin_nm, bbox_xmax_nm, bbox_ymax_nm,
            area_px, area_nm2, perimeter_px, perimeter_nm,
            circularity, solidity, aspect_ratio, roundness, compactness,
            major_axis_px, minor_axis_px, eccentricity, touches_edge,
            pixel_size_x_nm, pixel_size_y_nm, pixel_size_z_nm,
            bbox_zmin_px, bbox_zmax_px,
            {JSON_DERIVED_COLUMNS})
         SELECT
            'img_' || lpad(i::VARCHAR, 5, '0') || '.tif', 'img_' || lpad(i::VARCHAR, 5, '0') || '.tif',
            0, 0, 0, uuid(),
            'class_' || c, c, '[\"class_' || c || '\"]', '[' || c || ']', 0,
            random() * 1000, random() * 1000, 0, 0,
            0, 0, 10, 10, 0, 0, 0, 0,
            (random() * 1000)::UBIGINT, random() * 1000, random() * 100, random() * 100,
            random(), random(), 1, 1, 1,
            10, 10, random(), false,
            1, 1, 1,
            0, 0,
            {json_derived}
         FROM range({images}) t1(i), range(1, {classes} + 1) t2(c), range({per_class}) t3(k);
         INSERT INTO images (image_name, image_rel_path, width, height, c_stacks, z_stacks, t_stacks)
         SELECT 'img_' || lpad(i::VARCHAR, 5, '0') || '.tif', 'img_' || lpad(i::VARCHAR, 5, '0') || '.tif',
                1000, 1000, 1, 1, 1
         FROM range({images}) t(i);
         INSERT INTO classes (class_id, name, color)
         SELECT c, 'class_' || c, 0 FROM range(1, {classes} + 1) t(c);"
    ))
    .expect("seed synthetic db");
}

/// Extracts a flat JSON object's top-level keys without pulling in a JSON
/// crate — good enough for the simple `{"0":{...},"1":{...}}` shape of
/// [`ObjectSpec::with_intensities`]'s JSON (used only to compute a fixture's real
/// `c_stacks` above, not to parse arbitrary JSON): tracks brace depth and
/// only treats a quoted string at depth 1 (directly inside the outer
/// object, not one of its nested values) immediately followed by `:` as a
/// key.
fn parse_json_object_keys(json: &str) -> Vec<String> {
    let chars: Vec<char> = json.chars().collect();
    let mut keys = Vec::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' => {
                depth += 1;
                i += 1;
            }
            '}' => {
                depth -= 1;
                i += 1;
            }
            '"' if depth == 1 => {
                let start = i + 1;
                let mut j = start;
                while j < chars.len() && chars[j] != '"' {
                    j += 1;
                }
                let key: String = chars[start..j].iter().collect();
                let mut k = j + 1;
                while k < chars.len() && chars[k].is_whitespace() {
                    k += 1;
                }
                if k < chars.len() && chars[k] == ':' {
                    keys.push(key);
                }
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    keys
}

/// Three neurons: two of class A in image A01 (one reaching radius 20,
/// one radius 30), one of class B in B01 (radius 10), with their
/// intersections per radius - and an ordinary measurement.
pub(crate) fn profile_database() -> TestResults {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_profile_db(&path);
    TestResults::open(dir, &path)
}

/// [`profile_database`]'s results, written to `path`.
pub(crate) fn seed_profile_db(path: &Path) {
    seed_db(
        path,
        &[
            ObjectSpec::new("A01_1.tif", "A", 1, 10),
            ObjectSpec::new("A01_1.tif", "A", 1, 10),
            ObjectSpec::new("B01_1.tif", "B", 2, 10),
        ],
    );
    let db = super::results_generator::ResultsGenerator::open_database(path.to_path_buf()).unwrap();
    let id = |i: usize| format!("00000000-0000-0000-0000-{i:012}");
    let row = |object: usize, image: &str, class: u32, position: f64, value: f64| {
        format!(
            "('{image}', '{image}', 0, 0, 'object', '{}', NULL, NULL, [{class}], 'sholl_01', \
             'Intersections', 'Count', 'sholl_01/intersections', {value}, {position})",
            id(object)
        )
    };
    db.connection()
        .execute_batch(&format!(
            "CREATE TABLE measurement_info (key VARCHAR PRIMARY KEY, measurement VARCHAR, \
             step VARCHAR, unit VARCHAR, target VARCHAR, range_min DOUBLE, range_max DOUBLE, \
             aggregatable BOOLEAN, object_index INTEGER, related_objects BOOLEAN, \
             profile BOOLEAN);
             CREATE TABLE measurements (image_name VARCHAR, image_rel_path VARCHAR, \
             z_stack INTEGER, t_stack INTEGER, region VARCHAR, object_id UUID, \
             related_object_id UUID, object_class_name VARCHAR, object_class_id INTEGER[], \
             step VARCHAR, measurement VARCHAR, unit VARCHAR, key VARCHAR, value DOUBLE, \
             position DOUBLE);
             INSERT INTO measurement_info VALUES
                 ('sholl_01/intersections', 'Intersections', 'sholl_01', 'Count', 'Object', NULL, NULL, true, NULL, false, true),
                 ('sholl_01/max_intersections', 'Max intersections', 'sholl_01', 'Count', 'Object', NULL, NULL, true, 1, false, false);
             INSERT INTO measurements VALUES {}, {}, {}, {}, {}, {};",
            row(0, "A01_1.tif", 1, 10.0, 2.0),
            row(0, "A01_1.tif", 1, 20.0, 4.0),
            row(1, "A01_1.tif", 1, 10.0, 4.0),
            row(1, "A01_1.tif", 1, 20.0, 6.0),
            row(1, "A01_1.tif", 1, 30.0, 2.0),
            row(2, "B01_1.tif", 2, 10.0, 1.0),
        ))
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_json_object_keys_finds_only_top_level_keys() {
        let keys = parse_json_object_keys(CH0_INTENSITIES_JSON);
        assert_eq!(keys, vec!["0"]);
    }

    #[test]
    fn parse_json_object_keys_handles_multiple_channels() {
        let json = r#"{"0":{"a":1},"1":{"a":2},"2":{"a":3}}"#;
        assert_eq!(parse_json_object_keys(json), vec!["0", "1", "2"]);
    }

    #[test]
    fn parse_json_object_keys_empty_object_has_no_keys() {
        assert!(parse_json_object_keys("{}").is_empty());
    }

    #[test]
    fn the_synthetic_database_holds_every_image_class_and_object() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic.evadb");

        seed_synthetic_db(&path, 2, 3, 4);

        let generator = super::super::results_generator::ResultsGenerator::open_database(path)
            .expect("a valid results database");
        let images: Vec<String> = generator
            .get_images()
            .unwrap()
            .into_iter()
            .map(|image| image.rel_path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(images, ["img_00000.tif", "img_00001.tif"]);
        let classes: Vec<String> = generator
            .get_object_classes()
            .unwrap()
            .into_iter()
            .map(|class| class.name)
            .collect();
        assert_eq!(classes, ["class_1", "class_2", "class_3"]);
        let objects: (i64, i64) = generator
            .connection()
            .query_row(
                "SELECT count(*), count(DISTINCT object_id) FROM objects",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(objects, (2 * 3 * 4, 2 * 3 * 4), "unique object ids");
    }
}
