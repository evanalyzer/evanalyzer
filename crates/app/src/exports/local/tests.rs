//! Export runs on a seeded results database, the files read back.

use super::*;
use crate::exports::types::ScriptPermission;
use crate::files::LocalFileSystem;
use crate::results::local::LocalResults;
use crate::results::local::test_support::{ObjectSpec, seed_db};
use evanalyzer_cfg::settings::export_settings::ExportSettings;
use serde_json::json;

/// Two wells with an image of the same name each, and one more image; two
/// classes.
fn results(dir: &Path) -> LocalResults {
    let path = dir.join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A1/img.tif", "Nucleus", 1, 100),
            ObjectSpec::new("A1/img.tif", "Nucleus", 1, 300),
            ObjectSpec::new("A1/img.tif", "Spot", 2, 5),
            ObjectSpec::new("B1/img.tif", "Nucleus", 1, 200),
            ObjectSpec::new("other.tif", "Spot", 2, 7),
        ],
    );
    LocalResults::open(path, LocalFileSystem::default()).expect("the seeded results")
}

fn run_of(dir: &Path, export: serde_json::Value) -> ExportRun {
    ExportRun {
        export: serde_json::from_value::<ExportSettings>(export).unwrap(),
        project_dir: dir.join("project"),
        results_dir: dir.to_path_buf(),
        output: None,
        scripts: ScriptPermission::Skip,
        interpreters: Default::default(),
        drawing: None,
        grouping: Default::default(),
    }
}

fn run(results: &LocalResults, run: &ExportRun) -> ExportReport {
    let cancel = AtomicBool::new(false);
    results
        .run_export(run, &cancel, &mut |_, _, _| {})
        .expect("the export runs")
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn an_object_table_has_the_leading_columns_and_lengths_in_um() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Objects", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px", "area_nm2"] }
        ]}),
    );
    let report = run(&results, &run_);

    assert_eq!(report.folder, dir.path());
    assert!(report.all_written(), "{report:?}");
    assert_eq!(report.entries[0].files, [PathBuf::from("objects.csv")]);
    let lines = lines(&dir.path().join("objects.csv"));
    assert_eq!(lines[0], "image,class,object_id,area_px,area_um2");
    assert_eq!(lines.len(), 6, "{lines:?}");
    let first: Vec<&str> = lines[1].split(',').collect();
    assert_eq!(first[0], "A1/img.tif");
    assert_eq!(first[1], "Nucleus");
    assert_eq!(first[3], "100");
    assert_eq!(first[4], "0.0001", "100 nm² in µm²");
}

#[test]
fn image_rows_aggregate_and_count_once() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Images", "lengthUnit": "NM", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["count", "area_px"],
              "aggregations": ["AVG", "MAX"], "classes": [1] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("images.csv"));
    assert_eq!(
        lines[0],
        "image,class,count,area_px_avg,area_px_max,marker,note"
    );
    assert!(
        lines.contains(&"A1/img.tif,Nucleus,2,200,300,,".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"B1/img.tif,Nucleus,1,200,200,,".to_string()),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 3, "only the asked-for class: {lines:?}");
}

/// Transposed image rows: a row per image, the classes side by side - the
/// count once per class, empty where an image has none of a class.
#[test]
fn transposed_image_rows_have_a_column_per_value_and_class() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Images", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["count", "area_px"],
              "aggregations": ["AVG", "MAX"], "classes": [1, 2], "transposed": true,
              "format": "XLSX" },
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["count", "area_px"],
              "aggregations": ["AVG", "MAX"], "classes": [1, 2], "transposed": true,
              "name": "wide" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("wide_images.csv"));
    assert_eq!(
        lines[0],
        "image,count_nucleus,area_px_avg_nucleus,area_px_max_nucleus,\
         count_spot,area_px_avg_spot,area_px_max_spot,marker,note"
    );
    assert_eq!(lines.len(), 4, "a row per image: {lines:?}");
    assert!(
        lines.contains(&"A1/img.tif,2,200,300,1,5,5,,".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"B1/img.tif,1,200,200,0,,,,".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"other.tif,0,,,1,7,7,,".to_string()),
        "{lines:?}"
    );
}

/// Track ID ticked: object rows get a `track_id` column after `object_id`
/// (also per class side by side); per image rows have none.
#[test]
fn track_id_ticked_writes_a_track_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A1/img.tif", "Nucleus", 1, 100).in_track(7),
            ObjectSpec::new("A1/img.tif", "Spot", 2, 5).in_track(9),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Tracks", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS", "IMAGES"],
              "columns": ["track_id", "count", "area_px"] },
            { "kind": "DATA", "name": "wide", "outputs": ["OBJECTS"],
              "columns": ["track_id", "area_px"], "transposed": true }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let objects = lines(&dir.path().join("objects.csv"));
    assert_eq!(objects[0], "image,class,object_id,track_id,area_px");
    let nucleus: Vec<&str> = objects
        .iter()
        .find(|l| l.contains(",Nucleus,"))
        .unwrap()
        .split(',')
        .collect();
    assert_eq!(nucleus[3], "7", "{objects:?}");
    let images = lines(&dir.path().join("images.csv"));
    assert!(!images[0].contains("track"), "{images:?}");
    let wide = lines(&dir.path().join("wide_objects.csv"));
    assert!(wide[0].contains("track_id_nucleus"), "{wide:?}");
    assert!(wide[1].split(',').any(|cell| cell == "9"), "{wide:?}");
}

/// Classes side by side without classes picked, with a Background and a
/// class without objects in the results, and empty classes off (as the
/// tab starts): the query gets the export's classes, so its columns match -
/// every class but Background, the empty one included.
#[test]
fn transposed_without_classes_picked_matches_the_query() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A1/img.tif", "Nucleus", 1, 100),
            ObjectSpec::new("A1/img.tif", "Spot", 2, 5),
        ],
    );
    {
        let conn = duckdb::Connection::open(&path).unwrap();
        conn.execute_batch("INSERT INTO classes VALUES (0, 'Background', 0), (3, 'Cell', 0);")
            .unwrap();
    }
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wide", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS", "IMAGES"], "columns": ["count", "area_px"],
              "transposed": true, "emptyClasses": false }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let images = lines(&dir.path().join("images.csv"));
    assert_eq!(
        images[0],
        "image,count_nucleus,area_px_avg_nucleus,count_spot,area_px_avg_spot,\
         count_cell,area_px_avg_cell,marker,note"
    );
    assert_eq!(images[1], "A1/img.tif,1,100,1,5,0,,,");
    let objects = lines(&dir.path().join("objects.csv"));
    assert_eq!(
        objects[0],
        "image,object_id_nucleus,area_px_nucleus,object_id_spot,area_px_spot,\
         object_id_cell,area_px_cell"
    );
}

/// Transposed object rows: per image the n-th object of each class side by
/// side.
#[test]
fn transposed_object_rows_put_the_classes_side_by_side() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Objects", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px"],
              "classes": [1, 2], "transposed": true }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("objects.csv"));
    assert_eq!(
        lines[0],
        "image,object_id_nucleus,area_px_nucleus,object_id_spot,area_px_spot"
    );
    // A1: two nuclei and a spot - two rows; B1 and other one each.
    assert_eq!(lines.len(), 5, "{lines:?}");
    let a1: Vec<Vec<&str>> = lines
        .iter()
        .filter(|l| l.starts_with("A1/"))
        .map(|l| l.split(',').collect())
        .collect();
    assert_eq!(a1.len(), 2);
    assert_eq!(a1[0][4], "5");
    assert_eq!(a1[1][3], "", "no second spot");
}

/// Transposed is for objects, images, wells and folders: kept on the data
/// export, the other outputs (coloc pairs, plate layouts …) are written as
/// they are - no error.
#[test]
fn transposed_is_for_the_row_per_tables() {
    let data: evanalyzer_cfg::settings::export_settings::DataExport = serde_json::from_value(
        json!({ "outputs": ["OBJECTS", "GROUPS", "FOLDERS", "COLOC_PAIRS"], "transposed": true }),
    )
    .unwrap();
    let transposed: Vec<bool> = crate::exports::jobs::jobs_of(&data)
        .into_iter()
        .map(|(_, job)| match job {
            crate::exports::jobs::Job::Table(table) => table.transposed,
            _ => false,
        })
        .collect();
    assert_eq!(transposed, [true, true, true, false]);
    let problems = crate::exports::check::check_export(
        &serde_json::from_value(json!({ "id": 1, "name": "W", "entries": [
            { "kind": "DATA", "outputs": ["GROUPS", "PLATE"], "transposed": true }
        ]}))
        .unwrap(),
    );
    assert!(problems.is_empty(), "{problems:?}");
}

/// Wells and folders with the classes side by side: a row per well
/// (folder), per class its values - as many rows as wells, also over
/// several pages.
#[test]
fn transposed_wells_and_folders_have_a_row_per_group() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wide", "entries": [
            { "kind": "DATA", "outputs": ["GROUPS", "FOLDERS"], "columns": ["count", "area_px"],
              "classes": [1, 2], "transposed": true }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let wells = lines(&dir.path().join("groups.csv"));
    assert_eq!(
        wells[0],
        "group,count_per_image_avg_nucleus,area_px_avg_nucleus,\
         count_per_image_avg_spot,area_px_avg_spot"
    );
    // The image names have no well: one group.
    assert_eq!(wells.len(), 2, "{wells:?}");
    // A1 and B1 as folders, and the images right in the image folder.
    let folders = lines(&dir.path().join("folders.csv"));
    assert_eq!(
        folders,
        [
            "folder,count_per_image_avg_nucleus,area_px_avg_nucleus,\
             count_per_image_avg_spot,area_px_avg_spot",
            "(root),0,,1,7",
            "A1,2,200,1,5",
            "B1,1,200,0,",
        ]
    );
}

/// Rows per well group as the project does (`ExportRun::grouping`), not
/// by Auto - here by folder; an export's own `group_regex` still wins.
#[test]
fn wells_follow_the_projects_grouping_unless_the_export_has_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let mut run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wells", "entries": [
            { "kind": "DATA", "outputs": ["GROUPS"], "columns": ["count"], "classes": [1] }
        ]}),
    );
    run_.grouping = crate::results::Grouping::Folder;
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let wells = lines(&dir.path().join("groups.csv"));
    // Auto would find no well in these names: one group.
    assert_eq!(
        wells,
        [
            "group,class,count_per_image_avg",
            "A1,Nucleus,2",
            "B1,Nucleus,1"
        ]
    );

    let mut run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wells", "output": { "ifExists": "OVERWRITE" }, "entries": [
            { "kind": "DATA", "outputs": ["GROUPS"], "columns": ["count"], "classes": [1],
              "groupRegex": "^(.+)\\." }
        ]}),
    );
    run_.grouping = crate::results::Grouping::Folder;
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let wells = lines(&dir.path().join("groups.csv"));
    // By the export's regex on the image name, not by folder.
    assert_eq!(
        wells,
        [
            "group,class,count_per_image_avg",
            "A1/img,Nucleus,2",
            "B1/img,Nucleus,1"
        ]
    );
}

#[test]
fn a_file_per_image_has_the_shortest_unique_names_and_the_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Split", "prefix": "exp1",
            "output": { "location": "RESULTS_FOLDER", "folder": "tables" },
            "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"], "split": "IMAGE" }] }),
    );
    let report = run(&results, &run_);
    assert_eq!(report.folder, dir.path().join("tables"));
    let mut files = report.entries[0].files.clone();
    files.sort();
    assert_eq!(
        files,
        [
            PathBuf::from("exp1_objects_A1_img.csv"),
            PathBuf::from("exp1_objects_B1_img.csv"),
            PathBuf::from("exp1_objects_other.csv"),
        ]
    );
    let a1 = lines(&dir.path().join("tables/exp1_objects_A1_img.csv"));
    assert_eq!(a1.len(), 4, "three objects of A1: {a1:?}");
    assert!(a1[1..].iter().all(|line| line.starts_with("A1/img.tif,")));
}

#[test]
fn a_file_per_class_and_left_out_images() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    results.enable_image("other.tif", true).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Classes",
            "entries": [{ "kind": "DATA", "outputs": ["OBJECTS"], "split": "CLASS" }] }),
    );
    let report = run(&results, &run_);
    let mut files = report.entries[0].files.clone();
    files.sort();
    assert_eq!(
        files,
        [
            PathBuf::from("objects_Nucleus.csv"),
            PathBuf::from("objects_Spot.csv")
        ]
    );
    let spots = lines(&dir.path().join("objects_Spot.csv"));
    assert_eq!(
        spots.len(),
        2,
        "the left-out image's spot is not included: {spots:?}"
    );
}

#[test]
fn rename_keeps_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Again",
            "output": { "location": "RESULTS_FOLDER", "folder": "", "ifExists": "RENAME" },
            "entries": [{ "kind": "DATA", "outputs": ["IMAGES"] }] }),
    );
    run(&results, &run_);
    let second = run(&results, &run_);
    assert_eq!(second.entries[0].files, [PathBuf::from("images_2.csv")]);
    assert!(dir.path().join("images.csv").exists());
}

#[test]
fn an_xlsx_workbook_has_a_sheet_per_part_and_the_about_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Workbook", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "format": "XLSX", "split": "CLASS", "splitInto": "SHEETS" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(report.entries[0].files, [PathBuf::from("objects.xlsx")]);
    let bytes = std::fs::read(dir.path().join("objects.xlsx")).unwrap();
    assert!(bytes.starts_with(b"PK"), "a zip, as every xlsx");
}

#[test]
fn a_fixed_folder_is_below_the_project_and_output_overrides_it() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let mut run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Fixed",
            "output": { "location": "FIXED_FOLDER", "folder": "exports" },
            "entries": [{ "kind": "DATA", "outputs": ["IMAGES"] }] }),
    );
    assert_eq!(
        run(&results, &run_).folder,
        dir.path().join("project/exports")
    );
    run_.output = Some(dir.path().join("elsewhere"));
    let report = run(&results, &run_);
    assert_eq!(report.folder, dir.path().join("elsewhere"));
    assert!(dir.path().join("elsewhere/images.csv").exists());
}

#[test]
fn missing_columns_are_noted_and_a_failing_entry_doesnt_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    // A folder where the objects' file should go: that entry can't write.
    std::fs::create_dir_all(dir.path().join("objects.csv")).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Mixed", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"] },
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["count", "measurement:gone"] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(
        matches!(report.entries[0].status, EntryStatus::Failed(_)),
        "{report:?}"
    );
    assert_eq!(report.entries[1].status, EntryStatus::Written);
    assert!(report.entries[1].notes[0].contains("measurement:gone"));
}

/// The wells as the results group the images (the well pattern on the
/// image names); images it doesn't fit go into `_`.
#[test]
fn a_file_per_well() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A01_1.tif", "Cell", 1, 1),
            ObjectSpec::new("A01_2.tif", "Cell", 1, 2),
            ObjectSpec::new("B03_1.tif", "Cell", 1, 3),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wells", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "split": "GROUP" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let mut files = report.entries[0].files.clone();
    files.sort();
    assert_eq!(
        files,
        [
            PathBuf::from("objects_A01.csv"),
            PathBuf::from("objects_B03.csv")
        ]
    );
    assert_eq!(lines(&dir.path().join("objects_A01.csv")).len(), 3);
}

#[test]
fn an_export_with_errors_doesnt_run() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "", "entries": [{ "kind": "DATA", "outputs": ["IMAGES"] }] }),
    );
    let cancel = AtomicBool::new(false);
    let refused = results.run_export(&run_, &cancel, &mut |_, _, _| {});
    assert!(matches!(refused, Err(InternalErrors::InvalidArgument(_))));
}

/// A track over three time points: where, when, its leading columns.
#[test]
fn a_track_table_has_a_row_per_track() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A1/img.tif", "Cell", 1, 100)
                .in_track(7)
                .at_plane(0, 0),
            ObjectSpec::new("A1/img.tif", "Cell", 1, 120)
                .in_track(7)
                .at_plane(0, 1),
            ObjectSpec::new("A1/img.tif", "Cell", 1, 140)
                .in_track(7)
                .at_plane(0, 2),
            ObjectSpec::new("B1/img.tif", "Cell", 1, 50)
                .in_track(3)
                .at_plane(0, 1),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Tracks", "entries": [
            { "kind": "DATA", "outputs": ["TRACKS"], "columns": ["area_px"], "aggregations": ["AVG", "MAX"] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("tracks.csv"));
    let header: Vec<&str> = lines[0].split(',').collect();
    assert_eq!(&header[..4], ["image", "group", "class", "track_id"]);
    for column in [
        "first_t",
        "last_t",
        "time_points",
        "touches_edge",
        "from_start",
        "area_px_avg",
        "area_px_max",
    ] {
        assert!(header.contains(&column), "{column} in {header:?}");
    }
    let at = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let track = lines
        .iter()
        .map(|line| line.split(',').collect::<Vec<_>>())
        .find(|cells| cells[at("track_id")] == "7")
        .expect("track 7");
    assert_eq!(track[at("image")], "A1/img.tif");
    assert_eq!(track[at("first_t")], "0");
    assert_eq!(track[at("last_t")], "2");
    assert_eq!(track[at("time_points")], "3");
    assert_eq!(track[at("area_px_avg")], "120");
    assert_eq!(track[at("area_px_max")], "140");
    assert_eq!(lines.len(), 3, "two tracks: {lines:?}");
}

/// Track 1 over three time points, divided into 2 and 3; 1 has its motion
/// measured. `sql` runs on the database last.
fn moving_tracks(dir: &Path, sql: &str) -> LocalResults {
    let path = dir.join("results.evadb");
    let at = |track: u64, t: i32, area: u64| {
        ObjectSpec::new("img.tif", "Cell", 1, area)
            .in_track(track)
            .at_plane(0, t)
    };
    seed_db(
        &path,
        &[
            at(1, 0, 10),
            at(1, 1, 20),
            at(1, 2, 60),
            at(2, 3, 5),
            at(3, 3, 7),
        ],
    );
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE images ADD COLUMN frame_interval_s DOUBLE;
         ALTER TABLE objects ADD COLUMN parent_track_ids UBIGINT[];
         UPDATE objects SET parent_track_ids = [1] WHERE track_id IN (2, 3);
         CREATE TABLE measurements (image_name VARCHAR, image_rel_path VARCHAR, \
             z_stack INTEGER, t_stack INTEGER, region VARCHAR, object_id UUID, \
             related_object_id UUID, object_class_name VARCHAR, object_class_id INTEGER[], \
             step VARCHAR, measurement VARCHAR, unit VARCHAR, key VARCHAR, value DOUBLE, \
             position DOUBLE, track_id UBIGINT);",
    )
    .unwrap();
    for (key, value) in [
        ("path_length", 12.0),
        ("vcl", 6.0),
        ("lin", 0.25),
        ("turning", 90.0),
        ("angular_speed", 45.0),
        ("bcf", 0.5),
        ("msd_d", 8.0),
    ] {
        conn.execute(
            "INSERT INTO measurements VALUES ('img.tif', 'img.tif', 0, 0, 'track', NULL, NULL, \
             NULL, [1], 'motion_01', '', '', ?, ?, NULL, 1)",
            duckdb::params![format!("motion_01/{key}"), value],
        )
        .unwrap();
    }
    conn.execute_batch(sql).unwrap();
    drop(conn);
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

/// The cells of track `id` in a written track table, by column name.
fn track_cells(path: &Path, id: &str) -> std::collections::BTreeMap<String, String> {
    let lines = lines(path);
    let header: Vec<&str> = lines[0].split(',').collect();
    let at = header.iter().position(|h| *h == "track_id").unwrap();
    let row = lines[1..]
        .iter()
        .map(|line| line.split(',').collect::<Vec<_>>())
        .find(|cells| cells[at] == id)
        .unwrap_or_else(|| panic!("track {id} in {lines:?}"));
    assert_eq!(row.len(), header.len(), "a cell per column");
    header
        .into_iter()
        .map(String::from)
        .zip(row.into_iter().map(String::from))
        .collect()
}

/// 0.5 µm per pixel and 30 s per time point: lengths and speeds in the
/// units asked for - the values worked out by hand.
#[test]
fn a_tracks_motion_is_written_in_the_units_asked_for() {
    const CALIBRATED: &str = "UPDATE objects SET pixel_size_x_nm = 500; \
                              UPDATE images SET frame_interval_s = 30;";
    for (sql, length, speed, expected) in [
        (
            CALIBRATED,
            "UM",
            "UM_MIN",
            vec![
                ("path_length_um", "6"),
                ("vcl_um_per_min", "6"),
                ("lin", "0.25"),
                ("turning_deg", "90"),
                ("angular_speed_deg_per_min", "90"),
                ("bcf_per_min", "1"),
                ("msd_d_um2_per_min", "4"),
                ("duration_min", "1"),
            ],
        ),
        (
            CALIBRATED,
            "NM",
            "UM_S",
            vec![
                ("path_length_nm", "6000"),
                ("vcl_um_per_s", "0.1"),
                ("angular_speed_deg_per_s", "1.5"),
            ],
        ),
        (
            CALIBRATED,
            "UM",
            "PX_FRAME",
            vec![
                ("path_length_um", "6"),
                ("vcl_px_per_time_point", "6"),
                ("msd_d_px2_per_time_point", "8"),
            ],
        ),
        // No pixel size and no interval: pixels and time points, whatever
        // is asked for.
        (
            "UPDATE objects SET pixel_size_x_nm = NULL;",
            "UM",
            "UM_MIN",
            vec![
                ("path_length_px", "12"),
                ("vcl_px_per_time_point", "6"),
                ("bcf_per_time_point", "0.5"),
                ("duration_time_points", "2"),
            ],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let results = moving_tracks(dir.path(), sql);
        let run_ = run_of(
            dir.path(),
            json!({ "id": 1, "name": "Tracks", "lengthUnit": length, "entries": [
                { "kind": "DATA", "outputs": ["TRACKS"], "columns": [],
                  "tracks": { "speedUnit": speed } }
            ]}),
        );
        let report = run(&results, &run_);
        assert!(report.all_written(), "{report:?}");
        let cells = track_cells(&dir.path().join("tracks.csv"), "1");
        for (column, value) in expected {
            assert_eq!(
                cells.get(column).map(String::as_str),
                Some(value),
                "{column} ({length}, {speed}) in {cells:?}"
            );
        }
        // Not measured: an empty cell, not a 0.
        let second = track_cells(&dir.path().join("tracks.csv"), "2");
        let path = second
            .keys()
            .find(|k| k.starts_with("path_length"))
            .unwrap();
        assert_eq!(second[path], "");
    }
}

/// Divisions: parents, children, generation and how a track starts and
/// ends.
#[test]
fn a_track_table_has_the_tracks_family() {
    let dir = tempfile::tempdir().unwrap();
    let results = moving_tracks(dir.path(), "");
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Tracks", "entries": [
            { "kind": "DATA", "outputs": ["TRACKS"] }
        ]}),
    );
    assert!(run(&results, &run_).all_written());
    let file = dir.path().join("tracks.csv");
    let parent = track_cells(&file, "1");
    assert_eq!(parent["child_track_ids"], "2;3");
    assert_eq!(parent["parent_track_ids"], "");
    assert_eq!(parent["generation"], "0");
    assert_eq!(parent["ends_with"].to_lowercase(), "division");
    let child = track_cells(&file, "3");
    assert_eq!(child["parent_track_ids"], "1");
    assert_eq!(child["lineage"], "1");
    assert_eq!(child["generation"], "1");
    assert_eq!(child["starts_with"].to_lowercase(), "division");
    assert_eq!(child["from_start"], "FALSE");
}

/// Every statistic over a track's areas 10, 20, 60; what tracks don't have
/// is noted, short tracks are left out, and the workbook says what each
/// column is.
#[test]
fn a_track_table_has_every_statistic_and_notes_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let results = moving_tracks(dir.path(), "");
    let entry = |format: &str| {
        json!({ "kind": "DATA", "outputs": ["TRACKS"], "format": format,
            "name": format.to_lowercase(),
            "columns": ["area_px", "track_id", "measurement:gone"],
            "aggregations": ["AVG", "MEDIAN", "STDDEV", "SUM", "MIN", "MAX", "Q1", "Q3", "SKEWNESS"],
            "tracks": { "minPoints": 2 } })
    };
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Tracks", "entries": [entry("CSV"), entry("XLSX")] }),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let notes = report.entries[0].notes.join("\n");
    assert!(notes.contains("no skewness"), "{notes}");
    assert!(notes.contains("measurement:gone"), "{notes}");
    let file = dir.path().join("csv_tracks.csv");
    assert_eq!(lines(&file).len(), 2, "only the track of three points");
    let cells = track_cells(&file, "1");
    for (suffix, value) in [
        ("avg", 30.0),
        ("median", 20.0),
        ("stddev", 700f64.sqrt()),
        ("sum", 90.0),
        ("min", 10.0),
        ("max", 60.0),
        ("q1", 15.0),
        ("q3", 40.0),
    ] {
        let got: f64 = cells[&format!("area_px_{suffix}")].parse().unwrap();
        assert!((got - value).abs() < 1e-9, "{suffix}: {got}, not {value}");
    }
    assert!(!cells.contains_key("area_px_skewness"));

    let about = sheet(&dir.path().join("xlsx_tracks.xlsx"), "About");
    assert!(
        about
            .iter()
            .any(|row| row[0] == "time_points" && row[1] == "Time points with an object"),
        "{about:?}"
    );
}

/// The texts of sheet `name` of a workbook.
fn sheet(path: &Path, name: &str) -> Vec<Vec<String>> {
    use calamine::Reader;
    let mut book: calamine::Xlsx<_> = calamine::open_workbook(path).expect("a workbook");
    let names = book.sheet_names();
    let range = book
        .worksheet_range(name)
        .unwrap_or_else(|e| panic!("sheet {name} of {names:?}: {e}"));
    range
        .rows()
        .map(|row| row.iter().map(ToString::to_string).collect())
        .collect()
}

/// Image rows with every statistic an image table has; q1 and q3 are for
/// tracks and time courses.
#[test]
fn image_rows_have_every_statistic() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Images", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["area_px"], "classes": [1],
              "aggregations": ["MEDIAN", "STDDEV", "SUM", "MIN", "SKEWNESS", "Q1"] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("images.csv"));
    assert_eq!(
        lines[0],
        "image,class,area_px_median,area_px_stddev,area_px_sum,area_px_min,area_px_skewness,marker,note"
    );
    let row: Vec<&str> = lines
        .iter()
        .find(|l| l.starts_with("A1/img.tif"))
        .unwrap()
        .split(',')
        .collect();
    // Areas 100 and 300.
    assert_eq!((row[2], row[4], row[5]), ("200", "400", "100"));
    let sd: f64 = row[3].parse().unwrap();
    assert!((sd - 20_000f64.sqrt()).abs() < 1e-4, "sample sd: {sd}");
}

/// A file per folder, images outside any in a file of their own; a row per
/// folder.
#[test]
fn a_file_and_a_row_per_folder() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Folders", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "split": "FOLDER", "columns": ["area_px"] },
            { "kind": "DATA", "outputs": ["FOLDERS"], "columns": ["area_px"], "classes": [1] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(report.entries[0].files.len(), 3, "{report:?}");
    assert_eq!(lines(&dir.path().join("objects_A1.csv")).len(), 4);
    assert_eq!(lines(&dir.path().join("objects_B1.csv")).len(), 2);
    let folders = lines(&dir.path().join("folders.csv"));
    assert_eq!(folders[0], "folder,class,area_px_avg");
    assert!(
        folders.contains(&"A1,Nucleus,200".to_string()),
        "{folders:?}"
    );
    assert!(
        folders.contains(&"B1,Nucleus,200".to_string()),
        "{folders:?}"
    );
}

/// Results with several z-planes and time points say which one a row is of
/// - also with the classes side by side.
#[test]
fn rows_of_several_planes_say_which() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("img.tif", "Cell", 1, 10).at_plane(0, 0),
            ObjectSpec::new("img.tif", "Cell", 1, 20).at_plane(1, 0),
            ObjectSpec::new("img.tif", "Cell", 1, 40).at_plane(1, 1),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Planes", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["area_px"] },
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["area_px"], "name": "wide",
              "transposed": true }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    for file in ["images.csv", "wide_images.csv"] {
        let lines = lines(&dir.path().join(file));
        let header: Vec<&str> = lines[0].split(',').collect();
        let at = |name: &str| {
            header
                .iter()
                .position(|h| *h == name)
                .unwrap_or_else(|| panic!("{name} in {header:?}"))
        };
        let area = header
            .iter()
            .position(|h| h.starts_with("area_px"))
            .unwrap();
        let mut rows: Vec<(String, String, String)> = lines[1..]
            .iter()
            .map(|line| line.split(',').map(String::from).collect::<Vec<_>>())
            .map(|c| (c[at("t")].clone(), c[at("z")].clone(), c[area].clone()))
            .filter(|(.., area)| !area.is_empty())
            .collect();
        rows.sort();
        let text = |t: &str, z: &str, a: &str| (t.to_string(), z.to_string(), a.to_string());
        assert_eq!(
            rows,
            [
                text("0", "0", "10"),
                text("0", "1", "20"),
                text("1", "1", "40")
            ],
            "{file}"
        );
    }
}

/// Cancelled before the first row: no table is left behind.
#[test]
fn a_cancelled_export_leaves_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    for output in ["OBJECTS", "IMAGES", "TRACKS", "PLATE", "WELL_LIST"] {
        let run_ = run_of(
            dir.path(),
            json!({ "id": 1, "name": "Stopped", "output": { "folder": output },
                "entries": [{ "kind": "DATA", "outputs": [output] }] }),
        );
        let cancel = AtomicBool::new(true);
        let stopped = results.run_export(&run_, &cancel, &mut |_, _, _| {});
        assert!(
            matches!(stopped, Err(InternalErrors::Cancelled)),
            "{output}: {stopped:?}"
        );
        let left = std::fs::read_dir(dir.path().join(output)).map_or(0, |d| {
            d.flatten()
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .count()
        });
        assert_eq!(left, 0, "{output}");
    }
}

/// The measurement values one by one, only the asked-for keys, the unit as
/// a column.
#[test]
fn a_measurement_table_has_a_row_per_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(&path, &[ObjectSpec::new("A1/img.tif", "Cell", 1, 100)]);
    {
        let conn = duckdb::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE measurements (image_name VARCHAR, image_rel_path VARCHAR, \
             z_stack INTEGER, t_stack INTEGER, region VARCHAR, object_id UUID, \
             related_object_id UUID, object_class_name VARCHAR, object_class_id INTEGER[], \
             step VARCHAR, measurement VARCHAR, unit VARCHAR, key VARCHAR, value DOUBLE);
             INSERT INTO measurements VALUES
               ('img.tif', 'A1/img.tif', 0, 0, 'image', NULL, NULL, NULL, NULL, 'threshold_01', 'Threshold', 'gray value', 'threshold_01/threshold', 42.0),
               ('img.tif', 'A1/img.tif', 0, 0, 'image', NULL, NULL, NULL, NULL, 'noise_01', 'Noise', '', 'noise_01/noise', 3.5);",
        )
        .unwrap();
    }
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Measurements", "entries": [
            { "kind": "DATA", "outputs": ["MEASUREMENTS"], "columns": ["measurement:threshold_01/threshold", "count"] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert!(
        report.entries[0].notes[0].contains("count"),
        "{:?}",
        report.entries[0].notes
    );
    let lines = lines(&dir.path().join("measurements.csv"));
    assert_eq!(
        lines[0],
        "image,region,object_id,related_object_id,class,step,measurement,key,value,unit"
    );
    assert_eq!(
        lines[1..],
        ["A1/img.tif,image,,,,threshold_01,Threshold,threshold_01/threshold,42,gray value"]
    );
}

/// The plate grid of the results' export, under the entry's name.
#[test]
fn a_plate_layout_is_a_workbook_under_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A01_1.tif", "Cell", 1, 1),
            ObjectSpec::new("B03_1.tif", "Cell", 1, 3),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Plate", "prefix": "p",
            "entries": [{ "kind": "DATA", "outputs": ["PLATE"] }] }),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(report.entries[0].files, [PathBuf::from("p_plate.xlsx")]);
    assert!(dir.path().join("p_plate.xlsx").exists());
    let left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".evanalyzer-export"))
        .collect();
    assert!(left.is_empty(), "the scratch folder is gone: {left:?}");
}

/// Without the project's image settings (no project) drawing is skipped;
/// with them a PNG per image, flat, by its shortest unique name.
#[test]
fn drawn_images_are_flat_pngs_by_image_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    let image = "multi-channel-4D-series.ome.tif";
    seed_db(&path, &[ObjectSpec::new(image, "Cell", 1, 50)]);
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let mut run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Drawn", "entries": [{ "kind": "DRAWN_IMAGES", "maxSide": 64 }] }),
    );
    let report = run(&results, &run_);
    assert!(matches!(report.entries[0].status, EntryStatus::Skipped(_)));

    run_.drawing = Some(crate::results::DrawnImages {
        image_root: Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests"),
        max_side: 2048,
        ..Default::default()
    });
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(
        report.entries[0].files,
        [PathBuf::from(
            "drawn_images_multi-channel-4D-series_ome.png"
        )]
    );
    let png = std::fs::read(
        dir.path()
            .join("drawn_images_multi-channel-4D-series_ome.png"),
    )
    .unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

/// Python as the tests' interpreter - `None` (the test is skipped) where
/// there is none.
fn python() -> Option<&'static str> {
    let name = if cfg!(windows) { "python" } else { "python3" };
    std::process::Command::new(name)
        .arg("--version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|_| name)
}

/// A project folder with `scripts/<name>`, and a run of an image table
/// then that script.
fn script_run(dir: &Path, name: &str, source: &str, scripts: ScriptPermission) -> ExportRun {
    let project = dir.join("project");
    std::fs::create_dir_all(project.join("scripts")).unwrap();
    std::fs::write(project.join("scripts").join(name), source).unwrap();
    let mut run_ = run_of(
        dir,
        json!({ "id": 1, "name": "With script", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"] },
            { "kind": "SCRIPT", "runner": "PYTHON", "file": format!("scripts/{name}") }
        ]}),
    );
    run_.scripts = scripts;
    run_
}

const COUNT_LINES: &str = r#"
import sys, os
args = dict(zip(sys.argv[1::2], sys.argv[2::2]))
with open(os.path.join(args["--input"], "images.csv")) as f:
    n = len(f.read().splitlines()) - 1
os.makedirs(args["--output"], exist_ok=True)
with open(os.path.join(args["--output"], "n.txt"), "w") as f:
    f.write(str(n))
print("rows:", n, "cwd:", os.path.basename(os.getcwd()))
"#;

/// Allowed, the script runs after the table, on its folder: its files and
/// its output come back; it runs in the project's folder.
#[test]
fn an_allowed_script_runs_on_the_tables_before_it() {
    if python().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = script_run(dir.path(), "count.py", COUNT_LINES, ScriptPermission::All);
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(report.entries[1].files, [PathBuf::from("count/n.txt")]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("count/n.txt")).unwrap(),
        "4"
    );
    assert!(
        report.entries[1].log.contains("rows: 4 cwd: project"),
        "{}",
        report.entries[1].log
    );
}

/// The OK is per script and content: its path with that hash allows it, a
/// changed script asks again, the hash alone allows no other script; not
/// allowed or scripts off, it is skipped - the table is still written.
#[test]
fn a_script_runs_only_with_the_ok_for_its_content() {
    if python().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let hash = crate::exports::script_hash(COUNT_LINES.as_bytes());
    let allowing = |name: &str| {
        let mut trust = crate::user::ScriptTrust::default();
        let path = dir.path().join("project/scripts").join(name);
        trust.allow_script(&path, &hash, "2026-11-25");
        ScriptPermission::Trusted(trust)
    };

    let trusted = script_run(dir.path(), "count.py", COUNT_LINES, allowing("count.py"));
    assert!(run(&results, &trusted).all_written());

    let changed = script_run(
        dir.path(),
        "count.py",
        &format!("{COUNT_LINES}\n# changed"),
        allowing("count.py"),
    );
    let report = run(&results, &changed);
    assert_eq!(report.entries[0].status, EntryStatus::Written);
    assert!(matches!(report.entries[1].status, EntryStatus::Skipped(_)));
    assert!(report.entries[1].notes[0].starts_with("script hash "));

    let other = script_run(dir.path(), "copy.py", COUNT_LINES, allowing("count.py"));
    assert!(matches!(
        run(&results, &other).entries[1].status,
        EntryStatus::Skipped(_)
    ));

    let off = script_run(dir.path(), "count.py", COUNT_LINES, ScriptPermission::Skip);
    assert!(matches!(
        run(&results, &off).entries[1].status,
        EntryStatus::Skipped(_)
    ));
}

/// A trusted folder runs every script in it, also after it changed - and
/// none outside it.
#[test]
fn a_trusted_folder_runs_its_scripts_whatever_their_content() {
    if python().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let mut trust = crate::user::ScriptTrust::default();
    trust.trust_folder(&dir.path().join("project"), "2026-11-25");
    let changed = script_run(
        dir.path(),
        "count.py",
        &format!("{COUNT_LINES}\n# changed"),
        ScriptPermission::Trusted(trust),
    );
    assert!(run(&results, &changed).all_written());

    let mut elsewhere = crate::user::ScriptTrust::default();
    elsewhere.trust_folder(&dir.path().join("other"), "2026-11-25");
    let outside = script_run(
        dir.path(),
        "count.py",
        COUNT_LINES,
        ScriptPermission::Trusted(elsewhere),
    );
    assert!(matches!(
        run(&results, &outside).entries[1].status,
        EntryStatus::Skipped(_)
    ));
}

/// A script that fails says its exit code and keeps its output; an
/// interpreter that isn't there says so.
#[test]
fn a_failing_script_or_a_missing_interpreter_fail_the_entry() {
    if python().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let failing = script_run(
        dir.path(),
        "fail.py",
        "import sys\nprint('oops', file=sys.stderr)\nsys.exit(3)\n",
        ScriptPermission::All,
    );
    let report = run(&results, &failing);
    assert_eq!(
        report.entries[1].status,
        EntryStatus::Failed("scripts/fail.py stopped with exit code 3".into())
    );
    assert!(report.entries[1].log.contains("oops"));

    let mut missing = script_run(dir.path(), "count.py", COUNT_LINES, ScriptPermission::All);
    missing.interpreters.python = Some(dir.path().join("no-such-python"));
    let report = run(&results, &missing);
    let EntryStatus::Failed(why) = &report.entries[1].status else {
        panic!("{report:?}");
    };
    assert!(why.contains("Could not start"), "{why}");
}

/// Children and linked objects as the Results List adds them: per link the
/// count and each value of each column; per parent class its id and each
/// column.
#[test]
fn children_and_linked_objects_add_their_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("img.tif", "Cell", 1, 100),
            ObjectSpec::new("img.tif", "Cell", 1, 200),
            ObjectSpec::new("img.tif", "Spot", 2, 10),
            ObjectSpec::new("img.tif", "Spot", 2, 30),
            ObjectSpec::new("img.tif", "Spot", 2, 50),
        ],
    );
    {
        let id = |i: usize| format!("00000000-0000-0000-0000-{i:012}");
        let conn = duckdb::Connection::open(&path).unwrap();
        for (spot, cell) in [(2, 0), (3, 0), (4, 1)] {
            conn.execute(
                &format!(
                    "UPDATE objects SET parent_ids = MAP {{1: '{}'::UUID}} WHERE object_id = '{}'",
                    id(cell),
                    id(spot)
                ),
                [],
            )
            .unwrap();
        }
    }
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Linked", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px"], "images": "ALL",
              "children": [{ "parent": 1, "child": 2 }], "childAggregations": ["MAX"], "parents": [1] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("objects.csv"));
    let header: Vec<&str> = lines[0].split(',').collect();
    for name in [
        "area_px",
        "children_1_2_count",
        "children_1_2_max_area_px",
        "parent_1_id",
        "parent_1_area_px",
    ] {
        assert!(header.contains(&name), "{name} in {header:?}");
    }
    let at = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let first_cell: Vec<&str> = lines[1].split(',').collect();
    assert_eq!(first_cell[at("area_px")], "100");
    assert_eq!(first_cell[at("children_1_2_count")], "2");
    assert_eq!(first_cell[at("children_1_2_max_area_px")], "30");
    // A spot: its cell's area.
    let spot: Vec<&str> = lines
        .iter()
        .find(|l| l.contains(",Spot,"))
        .unwrap()
        .split(',')
        .collect();
    assert_eq!(spot[at("parent_1_area_px")], "100");
}

/// Three analysed time points: two images at 0, one object at 1, none at 2.
fn timed_results(dir: &Path) -> LocalResults {
    let path = dir.join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("img1.tif", "ClassA", 1, 100),
            ObjectSpec::new("img2.tif", "ClassA", 1, 200),
            ObjectSpec::new("img1.tif", "ClassA", 1, 300).at_plane(0, 1),
        ],
    );
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE images ADD COLUMN t_stacks_analyzed INTEGER[];
         ALTER TABLE images ADD COLUMN z_stacks_analyzed INTEGER[];
         UPDATE images SET t_stacks = 3, t_stacks_analyzed = [0, 1, 2], z_stacks_analyzed = [0];",
    )
    .unwrap();
    drop(conn);
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

/// A time course: long (a row per time point and line, stable columns for
/// scripts) and wide (a table per value, a column per line).
#[test]
fn a_time_course_is_long_and_wide() {
    let dir = tempfile::tempdir().unwrap();
    let results = timed_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Course", "entries": [
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "columns": ["area_px", "count"],
              "aggregations": ["AVG", "STDDEV"], "images": "ALL",
              "timeCourse": { "layout": "BOTH" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert!(
        report.entries[0]
            .notes
            .iter()
            .any(|n| n.contains("left out: count")),
        "{report:?}"
    );
    let long = lines(&dir.path().join("time_course.csv"));
    assert_eq!(
        long[0],
        "class,t,time_s,n_images,n_objects,n_tracks,area_px_avg,area_px_stddev"
    );
    assert_eq!(long.len(), 4, "{long:?}");
    assert!(long[1].starts_with("ClassA,0,,2,2,0,150,70.71"), "{long:?}");
    assert_eq!(long[2], "ClassA,1,,2,1,0,300,");
    let wide = lines(&dir.path().join("time_course_wide_area_px_avg.csv"));
    assert_eq!(wide, ["t,time_s,classa", "0,,150", "1,,300", "2,,"]);
    assert!(
        dir.path()
            .join("time_course_wide_area_px_stddev.csv")
            .is_file()
    );
}

/// Per image lines, relative to the start; wide alone: no long file. A
/// wide course per track is refused.
#[test]
fn a_time_course_per_image_relative() {
    let dir = tempfile::tempdir().unwrap();
    let results = timed_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Course", "entries": [
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "columns": ["area_px"], "images": "ALL",
              "timeCourse": { "lines": "IMAGE", "relative": true } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let long = lines(&dir.path().join("time_course.csv"));
    assert_eq!(
        long[0],
        "image,class,t,time_s,n_images,n_objects,n_tracks,area_px_avg_pct"
    );
    assert!(
        long.iter()
            .any(|l| l.starts_with("img1.tif,ClassA,1,") && l.ends_with(",300")),
        "{long:?}"
    );

    let problems = crate::exports::check::check_export(
        &serde_json::from_value(json!({ "id": 1, "name": "W", "entries": [
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "timeCourse": { "lines": "TRACK", "layout": "WIDE" } }
        ]}))
        .unwrap(),
    );
    assert!(
        problems.iter().any(|p| p.message.contains("per track")),
        "{problems:?}"
    );
}

/// A profile: its lines (statistics per position) or each object's values;
/// without a measurement it can't run.
#[test]
fn a_profile_has_lines_or_objects() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    crate::results::local::test_support::seed_profile_db(&path);
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Sholl", "entries": [
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL",
              "profile": { "key": "sholl_01/intersections" } },
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL", "name": "each",
              "profile": { "key": "sholl_01/intersections", "content": "OBJECTS" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines_ = lines(&dir.path().join("profile.csv"));
    assert_eq!(lines_[0], "class,position,n_objects,mean,sd,median,q1,q3");
    // Class A at radius 10: values 2 and 4.
    assert!(
        lines_.iter().any(|l| l.starts_with("A,10,2,3,")),
        "{lines_:?}"
    );
    let each = lines(&dir.path().join("each_profile.csv"));
    assert_eq!(each[0], "image,class,object_id,position,value");
    assert_eq!(each.len(), 7, "a row per object and position: {each:?}");

    let problems = crate::exports::check::check_export(
        &serde_json::from_value(json!({ "id": 1, "name": "P", "entries": [
            { "kind": "DATA", "outputs": ["PROFILE"] }
        ]}))
        .unwrap(),
    );
    assert!(
        problems
            .iter()
            .any(|p| p.message.contains("profile measurement")),
        "{problems:?}"
    );
}

/// The image heatmap: a workbook per image, by its unique name.
#[test]
fn an_image_heatmap_is_a_workbook_per_image() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Heat", "entries": [
            { "kind": "DATA", "outputs": ["IMAGE_HEATMAP"], "heatmap": { "squareSize": 32 }, "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let mut files = report.entries[0].files.clone();
    files.sort();
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(
        files
            .iter()
            .all(|f| f.to_string_lossy().starts_with("heatmap_"))
    );
    assert!(
        files
            .iter()
            .any(|f| f.to_string_lossy() == "heatmap_other.xlsx"),
        "{files:?}"
    );
}

/// Planes: only the time points asked for - in a table and a time course.
#[test]
fn a_time_point_range_writes_only_those() {
    let dir = tempfile::tempdir().unwrap();
    let results = timed_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Range", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px"], "images": "ALL",
              "planes": { "t": { "from": 1, "to": 1 } } },
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "columns": ["area_px"], "images": "ALL",
              "planes": { "t": { "from": 0, "to": 1 } } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let objects = lines(&dir.path().join("objects.csv"));
    assert_eq!(objects.len(), 2, "time point 1's object only: {objects:?}");
    assert!(objects[1].ends_with(",300"), "{objects:?}");
    let course = lines(&dir.path().join("time_course.csv"));
    assert_eq!(course.len(), 3, "time points 0 and 1: {course:?}");
}

/// A plate layout with several aggregations and its colours.
#[test]
fn a_plate_layout_with_several_values() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Plate", "entries": [
            { "kind": "DATA", "outputs": ["PLATE"], "heatmap": { "colors": "VIRIDIS" }, "columns": ["area_px"], "aggregations": ["AVG", "MAX"],
              "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert!(dir.path().join("plate.xlsx").is_file());
}

/// One data export, several outputs, one filter: every file written with
/// the same columns and classes; the wells as a list too.
#[test]
fn a_data_export_writes_each_output_with_one_filter() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "All", "entries": [
            { "kind": "DATA", "name": "ctrl",
              "outputs": ["OBJECTS", "IMAGES", "PLATE", "WELL_LIST"],
              "columns": ["area_px"], "classes": [1], "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let mut files: Vec<String> = report.entries[0]
        .files
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "ctrl_images.csv",
            "ctrl_objects.csv",
            "ctrl_plate.xlsx",
            "ctrl_well_list.xlsx"
        ]
    );
    let objects = lines(&dir.path().join("ctrl_objects.csv"));
    assert_eq!(objects[0], "image,class,object_id,area_px");
    assert!(
        objects[1..].iter().all(|l| l.contains(",Nucleus,")),
        "class 1 only: {objects:?}"
    );
    let images = lines(&dir.path().join("ctrl_images.csv"));
    assert_eq!(images[0], "image,class,area_px_avg,marker,note");
}

/// An output that fails fails alone: the others are written, the entry
/// says which failed; notes name their output.
#[test]
fn a_failing_output_leaves_the_others_written() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    // Where the objects table should go: a folder.
    std::fs::create_dir_all(dir.path().join("objects.csv")).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "All", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS", "IMAGES"],
              "columns": ["area_px", "no_such_column"], "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    let entry = &report.entries[0];
    assert!(
        matches!(&entry.status, EntryStatus::Failed(why) if why.starts_with("objects:")),
        "{entry:?}"
    );
    assert!(dir.path().join("images.csv").is_file());
    assert!(
        entry
            .notes
            .iter()
            .any(|n| n.starts_with("images: ") && n.contains("no_such_column")),
        "{entry:?}"
    );
}

/// Rows per image end with the image's marker and note - empty where an
/// image has none; objects and wells have neither.
#[test]
fn image_rows_have_the_marker_and_note() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    use crate::results::ResultsSource;
    results
        .change_image_review(
            "A1/img.tif",
            crate::results::ImageReviewChange::Note("check focus, row 2".into()),
        )
        .unwrap();
    results
        .change_image_review(
            "A1/img.tif",
            crate::results::ImageReviewChange::Marker(Some(
                evanalyzer_cfg::settings::images_settings::ImageMarker::Red,
            )),
        )
        .unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Reviewed", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES", "OBJECTS", "GROUPS"], "columns": ["count"],
              "classes": [1], "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let images = lines(&dir.path().join("images.csv"));
    assert_eq!(images[0], "image,class,count,marker,note");
    assert!(
        images.contains(&"A1/img.tif,Nucleus,2,red,\"check focus, row 2\"".to_string()),
        "{images:?}"
    );
    assert!(
        images.contains(&"B1/img.tif,Nucleus,1,,".to_string()),
        "{images:?}"
    );
    assert!(!lines(&dir.path().join("objects.csv"))[0].contains("marker"));
    assert!(!lines(&dir.path().join("groups.csv"))[0].contains("marker"));
}

/// The export's folder gets a `.evaignore` file: a folder inside the image
/// folder (e.g. `exports/chart`) is never scanned for images.
#[test]
fn the_export_folder_is_marked_ignored_for_the_image_scan() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Objects",
            "output": { "location": "FIXED_FOLDER", "folder": "exports/chart" },
            "entries": [ { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px"] } ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let folder = dir.path().join("project").join("exports").join("chart");
    assert!(folder.join(evanalyzer_cfg::IGNORE_FILE_NAME).is_file());
}

/// An internal script (`runner: INTERNAL`) with `code`, after an images
/// table.
fn internal_run(dir: &Path, code: &str, scripts: ScriptPermission) -> ExportRun {
    std::fs::create_dir_all(dir.join("project")).unwrap();
    let mut run_ = run_of(
        dir,
        json!({ "id": 1, "name": "With script", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"] },
            { "kind": "SCRIPT", "runner": "INTERNAL", "code": code }
        ]}),
    );
    run_.scripts = scripts;
    run_
}

const INTERNAL_PLOT: &str = r#"
import argparse
from pathlib import Path
import pandas as pd
import matplotlib.pyplot as plt

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

images = pd.read_csv(Path(args.input) / "images.csv")
print("rows:", len(images))
out = Path(args.output)
images[["image"]].to_csv(out / "names.csv", index=False)
fig, ax = plt.subplots()
ax.bar(range(len(images)), [1] * len(images))
fig.savefig(out / "plot.png")
fig.savefig(out / "plot.svg")
"#;

/// The app runs it itself, sandboxed: no interpreter, no OK needed (also
/// where file scripts are refused); `--input` and `--output` as for a file.
#[test]
fn an_internal_script_runs_in_the_app_on_the_tables_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    for scripts in [
        ScriptPermission::All,
        ScriptPermission::Refused("not on this server".into()),
    ] {
        let run_ = internal_run(dir.path(), INTERNAL_PLOT, scripts);
        let report = run(&results, &run_);
        assert!(report.all_written(), "{report:?}");
        assert_eq!(
            report.entries[1].files,
            [
                PathBuf::from("script/names.csv"),
                PathBuf::from("script/plot.png"),
                PathBuf::from("script/plot.svg")
            ]
        );
        assert!(
            report.entries[1].log.contains("rows: 4"),
            "{}",
            report.entries[1].log
        );
        let names = lines(&dir.path().join("script/names.csv"));
        assert_eq!(names.len(), 5, "{names:?}");
        let png = std::fs::read(dir.path().join("script/plot.png")).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
    // `--no-scripts` skips it like every script.
    let run_ = internal_run(dir.path(), INTERNAL_PLOT, ScriptPermission::Skip);
    let report = run(&results, &run_);
    assert!(
        matches!(report.entries[1].status, EntryStatus::Skipped(_)),
        "{report:?}"
    );
}

/// Reading outside `--input` or writing outside `--output` is refused;
/// an error names its line, the other entries are written.
#[test]
fn an_internal_script_fails_instead_of_the_app() {
    use crate::exports::internal_script::{Outcome, execute};
    let dir = tempfile::tempdir().unwrap();
    let run = |code: &str| {
        let out = dir.path().join("script");
        let cancel = AtomicBool::new(false);
        execute(dir.path(), code, "script", dir.path(), &out, &cancel, true).unwrap()
    };
    // Prints without end: the last part is kept.
    let done = run("for i in range(60000):\n    print(str(i) + 'é' * 100)");
    assert_eq!(done.outcome, Outcome::Done);
    assert!(done.log.len() <= 4 << 20, "{}", done.log.len());
    assert!(done.log.starts_with("...\n"));
    assert!(
        done.log
            .trim_end()
            .ends_with(&format!("59999{}", "é".repeat(100)))
    );
    // Lists in lists, also as a variable shown after the run.
    let nest = "a = []\nfor i in range(100000):\n    a = [a]";
    let done = run(nest);
    assert_eq!(done.outcome, Outcome::Done);
    assert!(done.variables.iter().any(|v| v.name == "a"));
    let done = run(&format!("{nest}\nprint(a)"));
    let Outcome::Failed(why) = done.outcome else {
        panic!("{:?}", done.outcome)
    };
    assert!(
        why.starts_with("line 4: ") && why.contains("nested too deeply"),
        "{why}"
    );
    // More than one step of memory is fine while the computer has it.
    let done = run("for i in range(30):\n    x = [0] * 1000000");
    assert_eq!(done.outcome, Outcome::Done);
}

#[test]
fn an_internal_script_stays_in_its_folders() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    std::fs::write(dir.path().join("secret.txt"), "x").unwrap();
    let cases = [
        // `--input` is the export folder: the results folder here, so go
        // above it.
        (
            "import sys\nfrom pathlib import Path\nPath(sys.argv[2], '..', 'secret.txt').read_text()\n",
            "PermissionError",
        ),
        (
            "import sys\nfrom pathlib import Path\nPath(sys.argv[2], 'x.txt').write_text('no')\n",
            "PermissionError",
        ),
        (
            "x = 1\nimport pandas as pd\npd.read_csv('missing.csv')\n",
            "line 3: FileNotFoundError",
        ),
        (
            "import sys\nprint('bye')\nsys.exit(0)\nprint('never')\n",
            "",
        ),
    ];
    for (code, want) in cases {
        let run_ = internal_run(dir.path(), code, ScriptPermission::All);
        let report = run(&results, &run_);
        assert_eq!(report.entries[0].status, EntryStatus::Written);
        match (&report.entries[1].status, want) {
            (EntryStatus::Written, "") => {}
            (EntryStatus::Failed(why), want) if !want.is_empty() => {
                assert!(why.contains(want), "{code}: {why}");
            }
            (other, _) => panic!("{code}: {other:?}"),
        }
    }
}

/// A test run hands back what it printed and its variables.
#[test]
fn a_test_run_keeps_the_top_level_variables() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("t.csv"), "a,b\n1,x\n2,y\n").unwrap();
    let cancel = AtomicBool::new(false);
    let done = crate::exports::internal_script::execute(
        dir.path(),
        "import pandas as pd\nn = 3\ndf = pd.read_csv('t.csv')\nprint(n)\nz = 1 / 0\n",
        "script",
        dir.path(),
        &dir.path().join("script"),
        &cancel,
        true,
    )
    .unwrap();
    assert_eq!(done.log, "3\nline 5: ZeroDivisionError: division by zero\n");
    assert_eq!(
        done.outcome,
        crate::exports::internal_script::Outcome::Failed(
            "line 5: ZeroDivisionError: division by zero".into()
        )
    );
    let n = done.variables.iter().find(|v| v.name == "n").unwrap();
    assert_eq!((n.type_name.as_str(), n.value.as_str()), ("int", "3"));
    let df = done.variables.iter().find(|v| v.name == "df").unwrap();
    assert_eq!(
        (df.type_name.as_str(), df.value.as_str()),
        ("DataFrame", "2 rows")
    );
    assert_eq!(df.detail, "   a  b\n0  1  x\n1  2  y");
    assert!(
        done.variables.iter().all(|v| v.name != "pd"),
        "modules are left out"
    );
}

/// An export script run in the app prints and writes what
/// CPython with pandas 2.2 does (`tests/conformance_exports`: the `.out`
/// and `lanes.csv` come from `python3 -I lanes.py --input lanes_input
/// --output <folder>`).
#[test]
fn the_lane_script_writes_what_cpython_writes() {
    use crate::exports::internal_script::{Outcome, execute};
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance_exports");
    let out = tempfile::tempdir().unwrap();
    let code = std::fs::read_to_string(here.join("lanes.py")).unwrap();
    let cancel = AtomicBool::new(false);
    let ran = execute(
        &here,
        &code,
        "lanes",
        &here.join("lanes_input"),
        out.path(),
        &cancel,
        false,
    )
    .unwrap();
    assert_eq!(ran.outcome, Outcome::Done, "{}", ran.log);
    assert_eq!(
        ran.log,
        std::fs::read_to_string(here.join("lanes.out")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(out.path().join("lanes.csv")).unwrap(),
        std::fs::read_to_string(here.join("lanes.csv")).unwrap()
    );
}

/// Two images with the intensities of two channels, tracked over two time
/// points; `names`: the channels' names the run recorded.
fn results_with_channels(dir: &Path, names: &[(u32, &str)]) -> LocalResults {
    let path = dir.join("results.evadb");
    let object = |image, class, id, area, t, value: f64| {
        let channel = |gray: f64| {
            format!(
                r#"{{"sum_normalized":1.0,"sum_gray":{},"mean_normalized":0.5,"mean_gray":{gray},"min_normalized":0.0,"min_gray":0.1,"max_normalized":1.0,"max_gray":{}}}"#,
                gray * 7.0,
                gray * 1.3
            )
        };
        ObjectSpec::new(image, class, id, area)
            .at_plane(0, t)
            .in_track(1)
            .with_intensities(&format!(
                r#"{{"0":{},"1":{}}}"#,
                channel(value),
                channel(value / 3.0)
            ))
    };
    seed_db(
        &path,
        &[
            object("A1/img.tif", "Nucleus", 1, 100, 0, 127.1),
            object("A1/img.tif", "Nucleus", 1, 130, 1, 12.7),
            object("A1/img.tif", "Spot", 2, 7, 0, 0.3),
            object("B1/img.tif", "Nucleus", 1, 33, 0, 1000.0),
        ],
    );
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS image_channels (image_rel_path VARCHAR, channel UINTEGER, \
             name VARCHAR, emission_wavelength_nm DOUBLE);",
    )
    .unwrap();
    for (channel, name) in names {
        conn.execute(
            "INSERT INTO image_channels VALUES ('A1/img.tif', ?, ?, NULL)",
            duckdb::params![channel, name],
        )
        .unwrap();
    }
    drop(conn);
    LocalResults::open(path, LocalFileSystem::default()).expect("the seeded results")
}

/// A script loads a table the same way from CSV and XLSX: the same columns
/// and the same values. The columns end with the channels' names only where
/// the export says so; the About sheet always has them.
#[test]
fn a_table_is_the_same_in_csv_and_xlsx() {
    for channel_names in [false, true] {
        same_in_csv_and_xlsx(channel_names);
    }
}

fn same_in_csv_and_xlsx(channel_names: bool) {
    let dir = tempfile::tempdir().unwrap();
    let results = results_with_channels(dir.path(), &[(0, "DAPI"), (1, "488")]);
    let entry = |format: &str, wide: bool| {
        let outputs = match wide {
            false => json!([
                "OBJECTS",
                "IMAGES",
                "GROUPS",
                "FOLDERS",
                "TRACKS",
                "TIME_COURSE"
            ]),
            true => json!(["OBJECTS", "IMAGES"]),
        };
        json!({ "kind": "DATA", "outputs": outputs, "format": format, "transposed": wide,
            "name": format!("{}{}", format.to_lowercase(), if wide { "_wide" } else { "" }),
            "columns": ["area_px", "area_nm2", "intensity_mean_gray_ch0", "intensity_max_gray_ch1"],
            "aggregations": ["AVG", "STDDEV"] })
    };
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Both", "channelNames": channel_names, "entries": [
            entry("CSV", false), entry("XLSX", false), entry("CSV", true), entry("XLSX", true)
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    for (table, mean) in [
        ("objects", "intensity_mean_gray_ch0.dapi"),
        ("images", "intensity_mean_gray_ch0_avg.dapi"),
        ("groups", "intensity_mean_gray_ch0_avg.dapi"),
        ("folders", "intensity_mean_gray_ch0_avg.dapi"),
        ("tracks", "intensity_mean_gray_ch0_avg.dapi"),
        ("time_course", "intensity_mean_gray_ch0_avg.dapi"),
        ("wide_objects", "intensity_mean_gray_ch0_nucleus.dapi"),
        ("wide_images", "intensity_mean_gray_ch0_avg_nucleus.dapi"),
    ] {
        let mean = match channel_names {
            true => mean,
            false => mean.trim_end_matches(".dapi"),
        };
        let csv: Vec<Vec<String>> = lines(&dir.path().join(format!("csv_{table}.csv")))
            .iter()
            .map(|line| line.split(',').map(String::from).collect())
            .collect();
        let workbook = dir.path().join(format!("xlsx_{table}.xlsx"));
        use calamine::Reader;
        let first = calamine::open_workbook::<calamine::Xlsx<_>, _>(&workbook)
            .unwrap()
            .sheet_names()[0]
            .clone();
        assert!(csv.len() > 1, "{table} has rows");
        assert_eq!(csv, sheet(&workbook, &first), "{table}");
        assert!(csv[0].iter().any(|name| name == mean), "{:?}", csv[0]);
        assert_eq!(
            csv[0].iter().any(|name| name.ends_with(".488")),
            channel_names,
            "{:?}",
            csv[0]
        );
        assert_eq!(
            csv[0].iter().any(|name| name.contains('.')),
            channel_names,
            "{:?}",
            csv[0]
        );
        let about = sheet(&workbook, "About");
        let names: Vec<&String> = about[1..].iter().map(|row| &row[0]).collect();
        assert_eq!(names, csv[0].iter().collect::<Vec<_>>(), "{table}");
        assert!(
            about
                .iter()
                .any(|row| row[0] == mean && row[1].contains("Avg Intensity (Ch 0 · DAPI)")),
            "{about:?}"
        );
    }
}

/// The documented line that cuts the names at the dot: the same script runs
/// on results whose channels are called differently, or not at all.
#[test]
fn a_script_cuts_the_channel_names_off() {
    const CODE: &str = r#"
import argparse
from pathlib import Path
import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

objects = pd.read_csv(Path(args.input) / "objects.csv")
objects.columns = [c.split(".")[0] for c in objects.columns]
print("mean:", objects["intensity_mean_gray_ch0"].max())
"#;
    for names in [&[(0, "DAPI")][..], &[(0, "dapi_3")], &[]] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("project")).unwrap();
        let results = results_with_channels(dir.path(), names);
        let mut run_ = run_of(
            dir.path(),
            json!({ "id": 1, "name": "Script", "channelNames": true, "entries": [
                { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["intensity_mean_gray_ch0"] },
                { "kind": "SCRIPT", "runner": "INTERNAL", "code": CODE }
            ]}),
        );
        run_.scripts = ScriptPermission::All;
        let report = run(&results, &run_);
        assert!(report.all_written(), "{names:?}: {report:?}");
        assert!(report.entries[1].log.contains("mean: 1000"), "{report:?}");
    }
}

/// A host giving a script the table `0` directly, or the CSV text `1`.
struct TableHost(Option<evanalyzer_script::Table>, Vec<u8>, String);

impl evanalyzer_script::Host for TableHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.2.push_str(text);
    }
    fn read_file(&mut self, _: &str) -> Result<Vec<u8>, evanalyzer_script::NativeError> {
        Ok(self.1.clone())
    }
    fn table(
        &mut self,
        _: &str,
    ) -> Option<Result<evanalyzer_script::Table, evanalyzer_script::NativeError>> {
        self.0.take().map(Ok)
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// What a script sees of a table: its types, every value in full.
fn seen(table: Option<evanalyzer_script::Table>, csv: Vec<u8>) -> String {
    let modules = crate::exports::internal_script::modules(Vec::new());
    let program = evanalyzer_script::compile(
        "import pandas as pd\nt = pd.read_csv('chart.csv')\nprint(t.dtypes)\nprint(t.to_csv())\n",
        &modules,
    )
    .unwrap();
    let mut host = TableHost(table, csv, String::new());
    program
        .run(&mut host, &modules, &Default::default())
        .unwrap_or_else(|e| panic!("{e}"));
    host.2
}

/// The table a script gets without a file is the one it reads from the
/// exported CSV: names, types, values, order - for every kind of row.
#[test]
fn a_scripts_table_is_the_exported_csv() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    let values = |v: f64| {
        format!(
            r#"{{"0":{{"sum":{v},"avg":{},"min":0.1,"max":1e9}}}}"#,
            v / 3.0
        )
    };
    let object = |image, class, id, area, t| {
        ObjectSpec::new(image, class, id, area)
            .at_plane(0, t)
            .with_intensities(&values(area as f64 + 0.25))
    };
    seed_db(
        &path,
        &[
            object("A1/img, \"1\".tif", "NA", 1, 100, 0),
            object("A1/img, \"1\".tif", "NA", 1, 300, 1),
            object("A1/img, \"1\".tif", "7", 2, 5, 0),
            object("B1/img.tif", "Nucleus, large", 3, 16_777_217, 0),
            ObjectSpec::new("other.tif", "7", 2, 7),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let mut images = results.get_images().unwrap().into_iter();
    results
        .change_image_review(
            &images.next().unwrap().rel_path.to_string_lossy(),
            crate::results::ImageReviewChange::Note("two\nlines".into()),
        )
        .unwrap();

    for unit in ["UM", "NM"] {
        for (output, transposed) in [
            ("OBJECTS", false),
            ("IMAGES", false),
            ("GROUPS", false),
            ("FOLDERS", false),
            ("OBJECTS", true),
            ("IMAGES", true),
        ] {
            for classes in [json!(null), json!([2])] {
                let what = format!("{unit} {output} {transposed} {classes}");
                let run_ = run_of(
                    dir.path(),
                    json!({ "id": 1, "name": "Table", "lengthUnit": unit, "entries": [
                        { "kind": "DATA", "outputs": [output], "transposed": transposed,
                          "classes": classes, "emptyClasses": true,
                          "columns": ["count", "area_px", "area_nm2", "circularity",
                                      "intensity_mean_gray_ch0", "intensity_sum_gray_ch0",
                                      "intensity_max_gray_ch0", "intensity_mean_gray_ch5"],
                          "aggregations": ["AVG", "STDDEV"] }
                    ]}),
                );
                let report = run(&results, &run_);
                assert!(report.all_written(), "{what}: {report:?}");
                let csv = std::fs::read(report.folder.join(&report.entries[0].files[0])).unwrap();
                let ExportEntry::Data(data) = &run_.export.entries[0] else {
                    unreachable!()
                };
                let Some((_, crate::exports::jobs::Job::Table(table))) =
                    crate::exports::jobs::jobs_of(data).into_iter().next()
                else {
                    unreachable!()
                };
                let cancel = AtomicBool::new(false);
                let direct = |object_id| {
                    crate::exports::script_table(
                        &results,
                        &run_.export,
                        &table,
                        &run_.grouping,
                        object_id,
                        &cancel,
                    )
                    .unwrap()
                };
                let from_file = seen(None, csv);
                assert_eq!(seen(Some(direct(true)), Vec::new()), from_file, "{what}");
                assert!(from_file.lines().count() > 8, "{what}: {from_file}");
                assert!(!direct(false).names().contains(&"object_id".to_string()));
                // Saved as a file: the same table, with and without the ids.
                for object_id in [true, false] {
                    let saved = crate::exports::script_table_csv(
                        &results,
                        &run_.export,
                        &table,
                        &run_.grouping,
                        object_id,
                        &cancel,
                    )
                    .unwrap();
                    assert_eq!(
                        seen(None, saved),
                        seen(Some(direct(object_id)), Vec::new()),
                        "{what}, object_id {object_id}"
                    );
                }

                cancel.store(true, Ordering::Relaxed);
                let stopped = crate::exports::script_table(
                    &results,
                    &run_.export,
                    &table,
                    &run_.grouping,
                    false,
                    &cancel,
                );
                assert!(matches!(stopped, Err(InternalErrors::Cancelled)), "{what}");
            }
        }
    }
}

const CHART_CODE: &str = r#"import pandas as pd
import matplotlib.pyplot as plt

df = pd.read_csv("chart.csv")
print("rows:", len(df), list(df.columns))
fig, ax = plt.subplots()
ax.hist(df["area_px"])
plt.show()
fig, ax = plt.subplots()
ax.plot([1, 2], [3, 4])
plt.show()
"#;

/// A Script chart saved as export: its table as a data export, its code
/// as an internal script reading it - each figure it showed a picture in
/// the script's folder.
#[test]
fn a_script_chart_saved_as_export_writes_its_table_and_its_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    std::fs::create_dir_all(dir.path().join("project")).unwrap();
    let view: evanalyzer_cfg::settings::project_settings::ResultsView =
        serde_json::from_value(json!({ "id": 1, "name": "Areas", "kind": "charts",
            "settings": { "chart": { "kind": "script", "script": {
                "columns": ["area_px"], "rows": "object", "code": CHART_CODE } } } }))
        .unwrap();
    let entries = crate::exports::entries_from_view(&view);
    assert_eq!(entries.len(), 2);
    let mut run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Areas", "entries": entries }),
    );
    run_.scripts = ScriptPermission::All;
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    assert_eq!(
        report.entries[0].files,
        [PathBuf::from("chart_objects.csv")]
    );
    assert_eq!(
        report.entries[1].files,
        [
            PathBuf::from("chart/chart.png"),
            PathBuf::from("chart/chart_2.png")
        ]
    );
    assert!(
        report.entries[1]
            .log
            .contains("rows: 5 ['image', 'class', 'object_id', 'area_px']"),
        "{}",
        report.entries[1].log
    );
    let png = std::fs::read(dir.path().join("chart/chart.png")).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    // 6.4 inches at 300 dpi.
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 1920);
}

/// The sheet names of a workbook.
fn sheet_names(path: &Path) -> Vec<String> {
    use calamine::Reader;
    let book: calamine::Xlsx<_> = calamine::open_workbook(path).expect("a workbook");
    book.sheet_names()
}

fn profile_results(dir: &Path) -> LocalResults {
    let path = dir.join("results.evadb");
    crate::results::local::test_support::seed_profile_db(&path);
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

/// [`profile_results`] with the measurements' class names (A, B) set - as
/// an analysis writes them.
fn named_profile_results(dir: &Path) -> LocalResults {
    let path = dir.join("results.evadb");
    crate::results::local::test_support::seed_profile_db(&path);
    {
        let conn = duckdb::Connection::open(&path).unwrap();
        conn.execute_batch(
            "UPDATE measurements SET object_class_name = \
             CASE WHEN image_rel_path = 'B01_1.tif' THEN 'B' ELSE 'A' END;",
        )
        .unwrap();
    }
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

/// A wide time course as a workbook: a sheet per value, a column per
/// line; a statistic a time course has no (skewness) and a missing column
/// are noted.
#[test]
fn a_wide_time_course_workbook_has_a_sheet_per_value() {
    let dir = tempfile::tempdir().unwrap();
    let results = timed_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Course", "entries": [
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "columns": ["area_px", "measurement:gone"],
              "aggregations": ["AVG", "SKEWNESS"], "images": "ALL", "format": "XLSX",
              "timeCourse": { "layout": "WIDE" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let notes = &report.entries[0].notes;
    assert!(notes.iter().any(|n| n.contains("no skewness")), "{notes:?}");
    assert!(
        notes.iter().any(|n| n.contains("measurement:gone")),
        "{notes:?}"
    );
    assert_eq!(
        report.entries[0].files,
        [PathBuf::from("time_course_wide.xlsx")]
    );
    let path = dir.path().join("time_course_wide.xlsx");
    assert_eq!(sheet_names(&path), ["area_px_avg"]);
    let rows = sheet(&path, "area_px_avg");
    assert_eq!(rows[0], ["t", "time_s", "classa"]);
    assert_eq!(rows[1][0], "0");
    assert_eq!(rows[1][2], "150");
    assert_eq!(rows[2][2], "300");
    assert_eq!(rows[3][2], "", "nothing found at time point 2");
}

/// Lines per group: the long table has the group before the class, the
/// wide one a column per group and class.
#[test]
fn a_time_course_per_group_names_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A01_1.tif", "ClassA", 1, 100),
            ObjectSpec::new("B02_1.tif", "ClassA", 1, 200),
            ObjectSpec::new("A01_1.tif", "ClassA", 1, 300).at_plane(0, 1),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Course", "entries": [
            { "kind": "DATA", "outputs": ["TIME_COURSE"], "columns": ["area_px"], "images": "ALL",
              "timeCourse": { "lines": "GROUP", "layout": "BOTH" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let long = lines(&dir.path().join("time_course.csv"));
    assert!(
        long[0].starts_with("group,class,t,time_s,n_images"),
        "{long:?}"
    );
    assert_eq!(
        long[1..],
        [
            "A01,ClassA,0,,1,1,0,100",
            "B02,ClassA,0,,1,1,0,200",
            "A01,ClassA,1,,1,1,0,300"
        ]
    );
    let wide = lines(&dir.path().join("time_course_wide_area_px_avg.csv"));
    assert_eq!(
        wide,
        ["t,time_s,a01_classa,b02_classa", "0,,100,200", "1,,300,"]
    );
}

/// A profile per image, and as a workbook with the About sheet naming the
/// measurement.
#[test]
fn a_profile_per_image_and_as_a_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let results = profile_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Sholl", "entries": [
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL",
              "profile": { "key": "sholl_01/intersections", "lines": "IMAGE" } },
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL", "name": "book",
              "format": "XLSX", "profile": { "key": "sholl_01/intersections", "lines": "ALL" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let per_image = lines(&dir.path().join("profile.csv"));
    assert_eq!(
        per_image[0],
        "image,position,n_objects,mean,sd,median,q1,q3"
    );
    // A01_1 at radius 10: values 2 and 4; B01_1 at radius 10: 1.
    assert!(
        per_image.iter().any(|l| l.starts_with("A01_1.tif,10,2,3,")),
        "{per_image:?}"
    );
    assert!(
        per_image.iter().any(|l| l.starts_with("B01_1.tif,10,1,1,")),
        "{per_image:?}"
    );

    let book = dir.path().join("book_profile.xlsx");
    let names = sheet_names(&book);
    assert_eq!(names.last().map(String::as_str), Some("About"), "{names:?}");
    let about = sheet(&book, "About");
    assert_eq!(about[0], ["column", "label", "unit"]);
    assert!(
        about
            .iter()
            .any(|row| row[0] == "profile" && row[1].contains("sholl_01/intersections")),
        "{about:?}"
    );
    let data = sheet(&book, &names[0]);
    assert_eq!(
        data[0],
        ["position", "n_objects", "mean", "sd", "median", "q1", "q3"]
    );
    // All objects one line: radius 10 has three objects (2, 4 and 1).
    assert!(
        data.iter().any(|row| row[0] == "10" && row[1] == "3"),
        "{data:?}"
    );
}

/// A profile per group has the group as its first column.
#[test]
fn a_profile_per_group_names_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let results = profile_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Sholl", "entries": [
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL",
              "profile": { "key": "sholl_01/intersections", "lines": "GROUP" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines_ = lines(&dir.path().join("profile.csv"));
    assert_eq!(lines_[0], "group,position,n_objects,mean,sd,median,q1,q3");
    assert!(lines_.len() > 1, "{lines_:?}");
}

/// Each object's profile values only of the classes picked.
#[test]
fn a_profiles_objects_are_only_of_the_classes_picked() {
    let dir = tempfile::tempdir().unwrap();
    let results = named_profile_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Sholl", "entries": [
            { "kind": "DATA", "outputs": ["PROFILE"], "images": "ALL", "classes": [2],
              "profile": { "key": "sholl_01/intersections", "content": "OBJECTS" } }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let each = lines(&dir.path().join("profile.csv"));
    assert_eq!(each[0], "image,class,object_id,position,value");
    assert_eq!(each.len(), 2, "class B's one value only: {each:?}");
    assert!(each[1].starts_with("B01_1.tif,B,"), "{each:?}");
    assert!(each[1].ends_with(",10,1"), "{each:?}");
}

/// The measurements of profiles get a position column; the classes
/// picked filter the object rows; a workbook gets the About sheet.
#[test]
fn a_measurement_workbook_of_profiles_has_positions_and_the_classes_picked() {
    let dir = tempfile::tempdir().unwrap();
    let results = named_profile_results(dir.path());
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "M", "entries": [
            { "kind": "DATA", "outputs": ["MEASUREMENTS"], "images": "ALL", "classes": [1],
              "format": "XLSX" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let book = dir.path().join("measurements.xlsx");
    let names = sheet_names(&book);
    assert_eq!(names.last().map(String::as_str), Some("About"), "{names:?}");
    let data = sheet(&book, &names[0]);
    assert_eq!(data[0].last().map(String::as_str), Some("position"));
    let class_col = data[0].iter().position(|h| h == "class").unwrap();
    assert_eq!(data.len(), 1 + 5, "class A's five values: {data:?}");
    assert!(
        data[1..].iter().all(|row| row[class_col] == "A"),
        "{data:?}"
    );
    let about = sheet(&book, "About");
    assert!(about.iter().any(|row| row[0] == "position"), "{about:?}");
}

/// Results of a nucleus with two spot partners, one without, and the
/// two spots.
fn coloc_results(dir: &Path) -> LocalResults {
    let path = dir.join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("img.tif", "Nucleus", 1, 10).with_coloc(
                r#"{"2":["00000000-0000-0000-0000-000000000001","00000000-0000-0000-0000-000000000002"]}"#,
            ),
            ObjectSpec::new("img.tif", "Spot", 2, 3),
            ObjectSpec::new("img.tif", "Spot", 2, 4),
            ObjectSpec::new("img.tif", "Nucleus", 1, 20),
        ],
    );
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

fn coloc_pairs_lines(dir: &Path) -> Vec<String> {
    let results = coloc_results(dir);
    let run_ = run_of(
        dir,
        json!({ "id": 1, "name": "Pairs", "entries": [
            { "kind": "DATA", "outputs": ["COLOC_PAIRS"],
              "columns": ["area_px", "n_colocalized_class_Spot"], "classes": [1] }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    lines(&dir.join(&report.entries[0].files[0]))
}

/// Colocalization pairs: a row per object and partner, the partner's id
/// and values after the object's own; an object without partners once,
/// with "-" for the partner.
#[test]
fn coloc_pairs_have_a_row_per_partner() {
    let dir = tempfile::tempdir().unwrap();
    let lines = coloc_pairs_lines(dir.path());
    assert!(
        lines[0].starts_with("image,class,object_id,area_px,coloc_with_spot"),
        "{lines:?}"
    );
    assert_eq!(
        lines[1..],
        [
            "img.tif,Nucleus,00000000-0000-0000-0000-000000000000,10,2,00000000-0000-0000-0000-000000000001,3",
            "img.tif,Nucleus,00000000-0000-0000-0000-000000000000,10,2,00000000-0000-0000-0000-000000000002,4",
            "img.tif,Nucleus,00000000-0000-0000-0000-000000000003,20,0,-,-",
        ]
    );
}

/// The partner's cells (its id and values) need a header of their own,
/// else a CSV reader misplaces them.
#[test]
fn coloc_pairs_header_names_every_cell() {
    let dir = tempfile::tempdir().unwrap();
    let lines = coloc_pairs_lines(dir.path());
    assert_eq!(
        lines[0],
        "image,class,object_id,area_px,coloc_with_spot,spot_partner_object_id,spot_partner_area_px",
        "{lines:?}"
    );
    let width = lines[0].split(',').count();
    for line in &lines[1..] {
        assert_eq!(line.split(',').count(), width, "{lines:?}");
    }
}

/// Results without any object (no plane has one): the image table is still
/// written - on the first plane, its header alone.
#[test]
fn images_without_any_objects_are_still_listed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("a.tif", "Cell", 1, 10),
            ObjectSpec::new("b.tif", "Cell", 1, 20),
        ],
    );
    {
        let conn = duckdb::Connection::open(&path).unwrap();
        conn.execute_batch("DELETE FROM objects;").unwrap();
    }
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Empty", "entries": [
            { "kind": "DATA", "outputs": ["IMAGES"], "columns": ["count"], "emptyClasses": true }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let lines = lines(&dir.path().join("images.csv"));
    assert_eq!(lines, ["image,class,count,marker,note"], "nothing to list");
}

/// A file per well: images the well pattern doesn't fit go into `_`.
#[test]
fn images_outside_every_well_go_into_their_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A01_1.tif", "Cell", 1, 1),
            ObjectSpec::new("overview.tif", "Cell", 1, 2),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wells", "entries": [
            { "kind": "DATA", "outputs": ["OBJECTS"], "split": "GROUP" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let mut files = report.entries[0].files.clone();
    files.sort();
    assert_eq!(
        files,
        [
            PathBuf::from("objects_A01.csv"),
            PathBuf::from("objects__.csv")
        ]
    );
    let outside = lines(&dir.path().join("objects__.csv"));
    assert_eq!(outside.len(), 2, "{outside:?}");
    assert!(outside[1].starts_with("overview.tif,"), "{outside:?}");
}

/// The well grid of a plate layout, its colours and a column the results
/// haven't noted; the well list under its own name.
#[test]
fn a_well_grid_and_list_are_workbooks_and_missing_columns_noted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("results.evadb");
    seed_db(
        &path,
        &[
            ObjectSpec::new("A01_1.tif", "Cell", 1, 1),
            ObjectSpec::new("A01_2.tif", "Cell", 1, 3),
        ],
    );
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let run_ = run_of(
        dir.path(),
        json!({ "id": 1, "name": "Wells", "entries": [
            { "kind": "DATA", "outputs": ["WELL_GRID", "WELL_LIST"], "heatmap": { "colors": "PLASMA" },
              "columns": ["area_px", "measurement:gone"], "images": "ALL" }
        ]}),
    );
    let report = run(&results, &run_);
    assert!(report.all_written(), "{report:?}");
    let entry = &report.entries[0];
    assert!(
        entry.notes.iter().any(|n| n.contains("measurement:gone")),
        "{entry:?}"
    );
    assert_eq!(entry.files.len(), 2, "{entry:?}");
    for file in &entry.files {
        assert_eq!(file.extension().unwrap(), "xlsx");
        assert!(sheet_names(&dir.path().join(file)).len() >= 1);
    }
    let list = entry
        .files
        .iter()
        .find(|f| f.to_string_lossy().contains("list"))
        .unwrap_or_else(|| panic!("a well list in {:?}", entry.files));
    let rows = sheet(&dir.path().join(list), "Well");
    assert_eq!(rows[0][..3], ["Well", "Field", "Image"]);
    assert_eq!(rows.len(), 3, "a row per field: {rows:?}");
}

/// Filled objects, boxes and automatic brightness all draw a PNG per image.
#[test]
fn drawn_images_in_each_style() {
    let image = "multi-channel-4D-series.ome.tif";
    for (style, brightness) in [("FILLED", "AUTO"), ("BOX", "VIEWER"), ("OUTLINE", "AUTO")] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.evadb");
        seed_db(&path, &[ObjectSpec::new(image, "Cell", 1, 50)]);
        let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
        let mut run_ = run_of(
            dir.path(),
            json!({ "id": 1, "name": "Drawn", "entries": [
                { "kind": "DRAWN_IMAGES", "maxSide": 64, "style": style, "brightness": brightness,
                  "classes": [1] }
            ] }),
        );
        run_.drawing = Some(crate::results::DrawnImages {
            image_root: Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests"),
            max_side: 2048,
            ..Default::default()
        });
        let report = run(&results, &run_);
        assert!(report.all_written(), "{style}: {report:?}");
        let [file] = report.entries[0].files.as_slice() else {
            panic!("{style}: {report:?}");
        };
        let png = std::fs::read(dir.path().join(file)).unwrap();
        assert!(png.starts_with(b"\x89PNG"), "{style}");
    }
}

/// Seeds `objects` with a box and a mask each (its runs, see `mask_codec`).
fn results_with_masks(dir: &Path, objects: &[(ObjectSpec, [u32; 4], &[u8])]) -> LocalResults {
    let path = dir.join("results.evadb");
    let specs: Vec<ObjectSpec> = objects.iter().map(|(spec, ..)| spec.clone()).collect();
    seed_db(&path, &specs);
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch("ALTER TABLE objects ADD COLUMN mask BLOB")
        .unwrap();
    for (i, (_, [x0, y0, x1, y1], mask)) in objects.iter().enumerate() {
        conn.execute(
            "UPDATE objects SET bbox_xmin_px = ?, bbox_ymin_px = ?, bbox_xmax_px = ?, \
             bbox_ymax_px = ?, mask = ? WHERE object_id = CAST(? AS UUID)",
            duckdb::params![
                x0,
                y0,
                x1,
                y1,
                mask,
                format!("00000000-0000-0000-0000-{i:012}")
            ],
        )
        .unwrap();
    }
    drop(conn);
    LocalResults::open(path, LocalFileSystem::default()).unwrap()
}

/// A label image's width and labels.
fn labels_of(path: &Path) -> (usize, Vec<u32>) {
    use tiff::decoder::{Decoder, DecodingResult, Limits};
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut decoder = Decoder::new(file).unwrap().with_limits(Limits::unlimited());
    let width = decoder.dimensions().unwrap().0 as usize;
    match decoder.read_image().unwrap() {
        DecodingResult::U16(labels) => (width, labels.into_iter().map(u32::from).collect()),
        DecodingResult::U32(labels) => (width, labels),
        _ => panic!("another pixel type"),
    }
}

/// A file per class, numbered from the top, and the table that names each
/// label's object; a nucleus takes nothing from its cell. All in one file:
/// the smaller one is on top.
#[test]
fn label_images_have_a_label_per_object_and_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let results = results_with_masks(
        dir.path(),
        &[
            // The lower cell first: the labels count from the top.
            (
                ObjectSpec::new("a.tif", "Cell", 1, 4),
                [50, 60, 51, 61],
                &[0, 4],
            ),
            (
                ObjectSpec::new("a.tif", "Cell", 1, 100),
                [10, 10, 19, 19],
                &[0, 100],
            ),
            (
                ObjectSpec::new("a.tif", "Nucleus", 2, 3),
                [12, 12, 13, 13],
                &[1, 3],
            ),
        ],
    );
    let report = run(
        &results,
        &run_of(
            dir.path(),
            json!({ "id": 1, "name": "L", "entries": [
                { "kind": "LABEL_IMAGES" },
                { "kind": "LABEL_IMAGES", "name": "all", "files": "TOGETHER", "colorPicture": true }
            ] }),
        ),
    );
    assert!(report.all_written(), "{report:?}");
    let files = |i: usize| -> Vec<String> {
        let files = report.entries[i].files.iter();
        files.map(|f| f.to_string_lossy().into_owned()).collect()
    };
    assert_eq!(
        files(0),
        [
            "label_images.csv",
            "label_images_a_Cell.tif",
            "label_images_a_Nucleus.tif"
        ]
    );
    assert_eq!(files(1), ["all.csv", "all_a.png", "all_a.tif"]);

    let (width, cells) = labels_of(&dir.path().join("label_images_a_Cell.tif"));
    assert_eq!((width, cells.len()), (100, 100 * 100));
    let count = |labels: &[u32], label: u32| labels.iter().filter(|l| **l == label).count();
    assert_eq!((count(&cells, 1), count(&cells, 2)), (100, 4));
    assert_eq!((cells[12 * 100 + 13], cells[61 * 100 + 51]), (1, 2));
    let (_, nuclei) = labels_of(&dir.path().join("label_images_a_Nucleus.tif"));
    assert_eq!((count(&nuclei, 1), nuclei[12 * 100 + 12]), (3, 0));
    let (_, all) = labels_of(&dir.path().join("all_a.tif"));
    assert_eq!((count(&all, 1), count(&all, 2), count(&all, 3)), (97, 3, 4));

    assert_eq!(
        lines(&dir.path().join("label_images.csv")),
        [
            "image,class,object_id,label,file",
            "a.tif,Cell,00000000-0000-0000-0000-000000000001,1,label_images_a_Cell.tif",
            "a.tif,Cell,00000000-0000-0000-0000-000000000000,2,label_images_a_Cell.tif",
            "a.tif,Nucleus,00000000-0000-0000-0000-000000000002,1,label_images_a_Nucleus.tif",
        ]
    );
}

/// An object over several bands and tiles of a large image is whole; one a
/// smaller object covers completely is said in the report.
#[test]
fn label_images_of_a_large_image_are_whole() {
    let dir = tempfile::tempdir().unwrap();
    let large = |class_id| {
        let mut spec = ObjectSpec::new("slide.tif", "Tissue", class_id, 1);
        (spec.image_width, spec.image_height) = (9000, 5000);
        spec
    };
    // 1500 x 4600 = 6 900 000 pixels: the varint of its only run.
    let whole = [0, 0xa0, 0x92, 0xa5, 0x03];
    let results = results_with_masks(
        dir.path(),
        &[
            (large(1), [400, 100, 1899, 4699], &whole),
            (large(1), [8999, 4999, 8999, 4999], &[0, 1]),
            (large(1), [8998, 4999, 8999, 4999], &[1, 1]),
            // Below the image: no pixel in it either.
            (large(1), [0, 5000, 0, 5000], &[0, 1]),
        ],
    );
    let report = run(
        &results,
        &run_of(
            dir.path(),
            json!({ "id": 1, "name": "L", "entries": [{ "kind": "LABEL_IMAGES" }] }),
        ),
    );
    assert!(report.all_written(), "{report:?}");
    assert!(
        matches!(report.entries[0].notes.as_slice(), [note] if note.starts_with("2 objects")),
        "{report:?}"
    );
    let (width, labels) = labels_of(&dir.path().join("label_images_slide_Tissue.tif"));
    assert_eq!((width, labels.len()), (9000, 9000 * 5000));
    for (i, label) in labels.iter().enumerate() {
        let (x, y) = (i % 9000, i / 9000);
        let inside = (400..=1899).contains(&x) && (100..=4699).contains(&y);
        let corner = (x, y) == (8999, 4999);
        assert_eq!(*label > 0, inside || corner, "at {x}, {y}");
        assert!(!inside || *label == 1);
    }
}

/// A volume's object has the same label on each of its planes.
#[test]
fn a_volumes_object_keeps_its_label_over_the_planes() {
    let dir = tempfile::tempdir().unwrap();
    let results = results_with_masks(
        dir.path(),
        &[
            (
                ObjectSpec::new("v.tif", "Cell", 1, 1).in_volume(1, 1),
                [0, 0, 0, 0],
                &[0, 1],
            ),
            (
                ObjectSpec::new("v.tif", "Cell", 1, 1).in_volume(0, 1),
                [5, 5, 5, 5],
                &[0, 2],
            ),
        ],
    );
    drop(results);
    // As a run on a volume records its planes.
    let path = dir.path().join("results.evadb");
    let conn = duckdb::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE images ADD COLUMN t_stacks_analyzed INTEGER[];
         ALTER TABLE images ADD COLUMN z_stacks_analyzed INTEGER[];
         UPDATE images SET t_stacks_analyzed = [0], z_stacks_analyzed = [0, 1]",
    )
    .unwrap();
    drop(conn);
    let results = LocalResults::open(path, LocalFileSystem::default()).unwrap();
    let report = run(
        &results,
        &run_of(
            dir.path(),
            json!({ "id": 1, "name": "L", "entries": [{ "kind": "LABEL_IMAGES" }] }),
        ),
    );
    assert!(report.all_written(), "{report:?}");
    let plane = |z: u32| labels_of(&dir.path().join(format!("label_images_v_Cell_z000{z}.tif"))).1;
    assert_eq!((plane(0)[0], plane(0)[505]), (0, 1));
    assert_eq!((plane(1)[0], plane(1)[505]), (2, 1));
    let table = lines(&dir.path().join("label_images.csv"));
    assert_eq!(table[0], "image,class,object_id,z,label,file");
    assert_eq!(table.len(), 4, "a row per object and plane: {table:?}");
}

/// Results without the objects' masks can't make label images: said so.
#[test]
fn label_images_need_the_masks() {
    let dir = tempfile::tempdir().unwrap();
    let results = results(dir.path());
    let report = run(
        &results,
        &run_of(
            dir.path(),
            json!({ "id": 1, "name": "L", "entries": [{ "kind": "LABEL_IMAGES" }] }),
        ),
    );
    assert!(
        matches!(&report.entries[0].status, EntryStatus::Failed(why) if why.contains("masks")),
        "{report:?}"
    );
    assert!(report.entries[0].files.is_empty());
}

/// The raw tables as Parquet: the objects, and the measurements where
/// the results have some; cancelled before: nothing written.
#[test]
fn parquet_has_the_objects_and_the_measurements() {
    let dir = tempfile::tempdir().unwrap();
    let results = profile_results(dir.path());
    let out = dir.path().join("parquet");
    std::fs::create_dir_all(&out).unwrap();
    let mut steps = Vec::new();
    results
        .export_parquet(&out, &AtomicBool::new(false), &mut |m, current, total| {
            steps.push((m.to_string(), current, total))
        })
        .unwrap();
    for file in ["objects.parquet", "measurements.parquet"] {
        let bytes = std::fs::read(out.join(file)).unwrap();
        assert!(bytes.starts_with(b"PAR1"), "{file} is Parquet");
    }
    assert_eq!(steps.last().map(|s| (s.1, s.2)), Some((1, 1)));

    let again = dir.path().join("cancelled");
    std::fs::create_dir_all(&again).unwrap();
    let result = results.export_parquet(&again, &AtomicBool::new(true), &mut |_, _, _| {});
    assert!(
        matches!(result, Err(InternalErrors::Cancelled)),
        "{result:?}"
    );
    assert_eq!(std::fs::read_dir(&again).unwrap().count(), 0);
}
