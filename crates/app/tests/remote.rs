//! # remote
//!
//! End-to-end: a real server on a local port running `LocalBackend`, and a
//! `RemoteBackend` client talking to it over WebSocket. Remote results must
//! match what the local backend produces for the same request.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_app::ai::learning::save_trained_model;
use evanalyzer_app::backend::Backend;
use evanalyzer_app::backend::ConnectionSecurity;
use evanalyzer_app::backend::local::LocalBackend;
use evanalyzer_app::images::ImageSource;
use evanalyzer_app::images::TileRequest;
use evanalyzer_app::jobs::AnalysisRequest;
use evanalyzer_app::jobs::PreviewRequest;
use evanalyzer_app::jobs::PreviewViewport;
use evanalyzer_app::jobs::ProgressEvent;
use evanalyzer_app::jobs::RunningJob;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::project::ProjectWithRuntime;
use evanalyzer_app::remote::RemoteBackend;
use evanalyzer_app::remote::TlsTrust;
use evanalyzer_app::remote::Worker;
use evanalyzer_app::training::PixelTrainingParams;
use evanalyzer_app::training::StartTrainingError;
use evanalyzer_app::training::TrainingItems;
use evanalyzer_app::training::TrainingRequest;
use evanalyzer_app::training::{NetworkTrainingRequest, TrainedArtifact};
use evanalyzer_cfg::core_types::{
    ImageTile, InternalErrors, ObjectClass, TrainingProgressEvent, ZProjection,
};
use evanalyzer_cfg::settings::ai_learning_object_settings::{
    AiLearningObjectFeatureSettings, ObjectMetric,
};
use evanalyzer_cfg::settings::ai_learning_settings::{
    AiLearningBackendSettings, AiLearningClassifierSettings, AiLearningSettings, ObjectClassLabel,
};
use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings};
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use std::path::PathBuf;
use std::sync::Arc;

const TOKEN: &str = "test-token";

fn start_server() -> String {
    let server = Worker::bind("127.0.0.1:0", TOKEN.into()).unwrap();
    let addr = server.local_addr().unwrap();
    std::thread::spawn(move || server.run(Arc::new(LocalBackend::default())));
    format!("ws://{addr}")
}

fn connect() -> RemoteBackend {
    RemoteBackend::connect(&start_server(), TOKEN).unwrap()
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/multi-channel-4D-series.ome.tif")
}

/// A project in its own temp dir whose image root holds one copy of the
/// fixture image, so jobs run end to end.
fn project_with_fixture_image() -> (tempfile::TempDir, ProjectSettings) {
    let dir = tempfile::tempdir().unwrap();
    let images_dir = dir.path().join("images");
    std::fs::create_dir_all(&images_dir).unwrap();
    std::fs::copy(fixture(), images_dir.join("fixture.ome.tif")).unwrap();
    let mut project = ProjectWithRuntime::default();
    project.images.root = Some(images_dir);
    project.scan_image_folder_and_add(&LocalBackend::default());
    assert_eq!(project.images.list.len(), 1);
    (dir, project.settings)
}

fn drain(job: &RunningJob) -> Vec<ProgressEvent> {
    job.events().iter().collect()
}

fn tile_request(source: &dyn ImageSource, offset: usize) -> TileRequest {
    let level = &source.meta().series[&0].resolutions[&0];
    let size = 32usize;
    TileRequest {
        series: 0,
        resolution_idx: 0,
        z_projection: ZProjection::None,
        z_range: None,
        t_stack: 0,
        tile: ImageTile {
            offset_x: offset.min(level.width as usize - size),
            offset_y: 0,
            width: size,
            height: size,
        },
    }
}

#[test]
fn the_worker_reports_its_own_system_and_image_formats() {
    // The worker runs in this process here, so its answers must equal the
    // local backend's - what matters is that they come over the connection.
    let remote = connect();
    let local = LocalBackend::default();

    let system = remote.system_info().unwrap();

    assert_eq!(system, local.system_info().unwrap());
    assert!(system.cpu_cores > 0 && system.ram_total_bytes > 0);
    assert_eq!(system.os, std::env::consts::OS);
    // Sent in the handshake - no request needed.
    assert_eq!(remote.image_formats(), local.image_formats());
    assert!(remote.image_formats().iter().any(|format| format == "tif"));
}

#[test]
fn app_settings_are_kept_in_the_worker_s_user_home() {
    let home = tempfile::tempdir().unwrap();
    let worker = Worker::bind("127.0.0.1:0", TOKEN.into()).unwrap();
    let addr = worker.local_addr().unwrap();
    let backend = LocalBackend::default().with_home(home.path()).unwrap();
    std::thread::spawn(move || worker.run(Arc::new(backend)));
    let remote = RemoteBackend::connect(&format!("ws://{addr}"), TOKEN).unwrap();

    let mut settings = remote.load_app_settings().unwrap();
    settings.pipeline_focus_mode = true;
    remote.save_app_settings(&settings).unwrap();

    assert!(remote.load_app_settings().unwrap().pipeline_focus_mode);
    // Written on the worker's side, in the user's home - not on the client.
    let saved: Vec<_> = walk(home.path())
        .into_iter()
        .filter(|path| path.ends_with("settings.json"))
        .collect();
    let expected = home
        .path()
        .join(evanalyzer_app::user::USER_FOLDER_NAME)
        .join("settings.json");
    assert_eq!(saved, [expected]);
}

/// Every file below `dir`.
fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn a_wrong_token_is_rejected_with_a_readable_message() {
    let url = start_server();
    let error = match RemoteBackend::connect(&url, "wrong") {
        Ok(_) => panic!("connection with a wrong token must fail"),
        Err(e) => e.to_string(),
    };
    assert!(error.contains("invalid token"), "{error}");
    // The server survives a rejected client.
    RemoteBackend::connect(&url, TOKEN).unwrap();
}

#[test]
fn connecting_to_a_closed_port_fails_instead_of_hanging() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    assert!(RemoteBackend::connect(&format!("ws://127.0.0.1:{port}"), TOKEN).is_err());
}

#[test]
fn non_ws_urls_are_rejected_up_front() {
    for url in ["http://host:7400", "not a url"] {
        assert!(RemoteBackend::connect(url, TOKEN).is_err(), "{url}");
    }
}

#[test]
fn remote_image_metadata_and_pixels_match_local_reads() {
    let remote = connect();
    let remote_image = remote.open_image(&fixture()).unwrap();
    let local_image = LocalBackend::default().open_image(&fixture()).unwrap();

    let (remote_meta, local_meta) = (remote_image.meta(), local_image.meta());
    assert_eq!(remote_meta.name, local_meta.name);
    assert_eq!(remote_meta.series.len(), local_meta.series.len());
    let (r0, l0) = (&remote_meta.series[&0], &local_meta.series[&0]);
    assert_eq!(r0.nr_c_stacks, l0.nr_c_stacks);
    assert_eq!(r0.resolutions[&0].width, l0.resolutions[&0].width);

    let req = tile_request(local_image.as_ref(), 0);
    let remote_tile = remote_image.read_tile(&req).unwrap();
    let local_tile = local_image.read_tile(&req).unwrap();
    assert_eq!(remote_tile.len(), local_tile.len());
    for (r, l) in remote_tile.iter().zip(&local_tile) {
        assert_eq!(r.name, l.name);
        assert_eq!(r.c_stack, l.c_stack);
        assert_eq!(r.color, l.color);
        assert_eq!(r.image.tile_offset(), l.image.tile_offset());
        assert_eq!(r.image.as_f32_slice(), l.image.as_f32_slice());
    }
}

#[test]
fn concurrent_tile_reads_share_one_connection() {
    let remote = Arc::new(connect());
    let image = remote.open_image(&fixture()).unwrap();
    let local = LocalBackend::default().open_image(&fixture()).unwrap();
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let image = Arc::clone(&image);
            let local = Arc::clone(&local);
            std::thread::spawn(move || {
                let req = tile_request(local.as_ref(), i * 8);
                let remote_tile = image.read_tile(&req).unwrap();
                let local_tile = local.read_tile(&req).unwrap();
                assert_eq!(
                    remote_tile[0].image.as_f32_slice(),
                    local_tile[0].image.as_f32_slice()
                );
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}

#[test]
fn opening_a_missing_image_reports_the_servers_error() {
    let remote = connect();
    let error = match remote.open_image(&PathBuf::from("/no/such/image.tif")) {
        Ok(_) => panic!("opening a missing file must fail"),
        Err(e) => e.to_string(),
    };
    assert!(error.contains("Server"), "{error}");
}

#[test]
fn remote_analysis_runs_to_completion_like_a_local_one() {
    let remote = connect();
    let (dir, settings) = project_with_fixture_image();
    let job = remote
        .start_analysis(AnalysisRequest {
            settings,
            project_path: dir.path().to_path_buf(),
            job_name: Some("remote_test".into()),
            threads: Some(1),
            base_results: None,
        })
        .unwrap();
    assert_eq!(job.parallelism(), 1);
    assert!(job.output_path().starts_with(dir.path().join("results")));

    let events = drain(&job);
    assert!(matches!(
        events.first(),
        Some(ProgressEvent::Started { total: 1 })
    ));
    assert!(matches!(events.last(), Some(ProgressEvent::Finished)));
    assert!(job.wait().unwrap().preview_objects.is_none());
    assert!(dir.path().join("results").exists());
}

#[test]
fn remote_preview_returns_its_final_objects_from_wait() {
    let remote = connect();
    let (dir, settings) = project_with_fixture_image();
    let job = remote
        .start_preview(PreviewRequest {
            settings,
            project_path: dir.path().to_path_buf(),
            viewport: PreviewViewport {
                offset_x: 0.0,
                offset_y: 0.0,
                viewport_width: 256.0,
                viewport_height: 256.0,
                zoom: 1.0,
            },
            breakpoints: Vec::new(),
            max_visible_tiles: None,
            breakpoint_tiles: 1,
            whole_image: false,
            script_debugger: None,
        })
        .unwrap();
    drain(&job);
    let output = job.wait().unwrap();
    assert!(matches!(output.preview_objects, Some(objects) if objects.is_empty()));
}

/// A preview's measurements come back over the connection like its objects.
#[test]
fn remote_preview_returns_its_measurements_too() {
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId, StepId};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_settings::{
        PipelineSettings, PipelineStepSettings, StepContent,
    };
    let remote = connect();
    let (dir, mut settings) = project_with_fixture_image();
    let mut pearson = PipelineCommand::default_for_key("measure_image_colocalization").unwrap();
    *pearson.measurement_id_mut().unwrap() = "pearson_01".into();
    settings.pipelines.push(PipelineSettings {
        id: PipelineId(1),
        name: "Coloc".into(),
        description: None,
        image_source: ImageAddress::Channel(0),
        enabled: true,
        steps: vec![PipelineStepSettings {
            id: StepId(1),
            enabled: true,
            content: StepContent::Command(pearson),
            note: String::new(),
        }],
        sections: Vec::new(),
        runs_on: Default::default(),
    });
    let job = remote
        .start_preview(PreviewRequest {
            settings,
            project_path: dir.path().to_path_buf(),
            viewport: PreviewViewport {
                offset_x: 0.0,
                offset_y: 0.0,
                viewport_width: 256.0,
                viewport_height: 256.0,
                zoom: 1.0,
            },
            breakpoints: Vec::new(),
            max_visible_tiles: None,
            breakpoint_tiles: 1,
            whole_image: false,
            script_debugger: None,
        })
        .unwrap();
    drain(&job);
    let planes = job
        .wait()
        .unwrap()
        .preview_measurements
        .expect("measurements");
    assert_eq!(planes.len(), 1);
    assert_eq!(planes[0].measurements[0].info.key, "pearson_01/pearson");
}

#[test]
fn a_remote_cancel_never_surfaces_as_a_different_error() {
    let remote = connect();
    let (dir, settings) = project_with_fixture_image();
    let job = remote
        .start_analysis(AnalysisRequest {
            settings,
            project_path: dir.path().to_path_buf(),
            job_name: None,
            threads: Some(1),
            base_results: None,
        })
        .unwrap();
    job.cancel_handle().cancel();
    assert!(job.cancel_handle().is_cancelled());
    drain(&job);
    match job.wait() {
        Ok(_) | Err(InternalErrors::Cancelled) => {}
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

fn two_class_object_settings() -> AiLearningSettings {
    AiLearningSettings {
        schema_version: evanalyzer_cfg::CURRENT_AI_LEARNING_SETTINGS_SCHEMA_VERSION,
        meta: Default::default(),
        backend: AiLearningBackendSettings::RandomForest(Default::default()),
        classifier: AiLearningClassifierSettings::Object {
            feature_spec: AiLearningObjectFeatureSettings {
                metrics: vec![ObjectMetric::Area],
                ..Default::default()
            },
            class_labels: vec![
                ObjectClassLabel {
                    class: ObjectClass::Global(1),
                    name: "A".into(),
                },
                ObjectClassLabel {
                    class: ObjectClass::Global(2),
                    name: "B".into(),
                },
            ],
        },
    }
}

/// Object training with shape features alone reads no image, so no image
/// files are needed.
fn project_with_labeled_objects(classes: &[u32]) -> ProjectSettings {
    let mut series = SeriesSettings::default();
    for (i, class) in classes.iter().enumerate() {
        series.objects.push(ObjectMetricSettings {
            area: 10 + 1000 * i,
            object_class: [ObjectClass::Global(*class)].into(),
            ..Default::default()
        });
    }
    let mut entry = ImageEntry::default();
    entry.series.insert(0, series);
    entry.review.training = Some(evanalyzer_cfg::settings::images_settings::TrainingRole::Training);
    let mut project = ProjectSettings::default();
    project.images.list.insert(PathBuf::from("img.tif"), entry);
    project
}

#[test]
fn training_without_labeled_data_maps_to_no_training_data() {
    let remote = connect();
    let result = remote.start_training(TrainingRequest {
        project: ProjectSettings::default(),
        settings: two_class_object_settings(),
        pixel_params: PixelTrainingParams::default(),
        images: Default::default(),
        save_to: None,
    });
    assert!(matches!(result, Err(StartTrainingError::NoTrainingData)));
}

#[test]
fn a_remotely_trained_model_comes_back_and_saves_like_a_local_one() {
    let remote = connect();
    let training = remote
        .start_training(TrainingRequest {
            project: project_with_labeled_objects(&[1, 2]),
            settings: two_class_object_settings(),
            pixel_params: PixelTrainingParams::default(),
            images: Default::default(),
            save_to: None,
        })
        .unwrap();
    assert_eq!(training.items(), TrainingItems::Objects(2));
    let events: Vec<_> = training.events().iter().collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, TrainingProgressEvent::Finished { .. }))
    );
    let model = training.wait().unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = save_trained_model(remote.files(), &model, dir.path(), "remote").unwrap();
    let settings =
        evanalyzer_app::ai::learning::load_classifier_settings(remote.files(), &path).unwrap();
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        serde_json::to_value(two_class_object_settings()).unwrap()
    );
}

/// The Deep-Learning tab's settings for a SpotNet: one-pixel annotations of
/// class 1 are spots, class 2 marks the training areas; a quick 2 epochs.
fn spotnet_request(project: ProjectSettings) -> NetworkTrainingRequest {
    use evanalyzer_cfg::settings::deep_learning_settings::{
        DeepLearningSettings, NetworkTrainingSettings, ValidationSettings,
    };
    let mut settings = DeepLearningSettings::default();
    settings.sets[0].objects = ObjectClass::Global(1);
    settings.classes.area = Some(ObjectClass::Global(2));
    // The CPU: fast to start, and every machine has one.
    settings.device = evanalyzer_cfg::settings::deep_learning_settings::DeepLearningDevice::Cpu;
    settings.training = NetworkTrainingSettings {
        epochs: 2,
        patches_per_epoch: 1,
        batch_size: 1,
        patch_size: 32,
        validation: ValidationSettings::Off,
        patience: None,
        ..NetworkTrainingSettings::default()
    };
    NetworkTrainingRequest {
        project,
        settings,
        images: Default::default(),
        z_stack_handling: Default::default(),
        save_to: None,
    }
}

#[test]
fn network_training_without_annotations_maps_to_no_training_data() {
    let remote = connect();
    let result = remote.start_network_training(spotnet_request(ProjectSettings::default()));
    assert!(matches!(result, Err(StartTrainingError::NoTrainingData)));
}

#[test]
fn a_remotely_trained_network_comes_back_and_saves_as_a_model_file() {
    use bitvec::prelude::*;
    let dir = tempfile::tempdir().unwrap();
    let image = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(40, 32, |x, y| {
        let d2 = (x as f32 - 12.0).powi(2) + (y as f32 - 10.0).powi(2);
        image::Luma([(200.0 + 3000.0 * (-d2 / 8.0).exp()) as u16])
    });
    image.save(dir.path().join("spots.tif")).unwrap();
    let area = ObjectMetricSettings {
        object_class: [ObjectClass::Global(2)].into(),
        bbox: [0, 0, 39, 31],
        mask_data: bitvec![u64, Lsb0; 1; 40 * 32],
        area: 40 * 32,
        ..Default::default()
    };
    let spot = ObjectMetricSettings {
        object_class: [ObjectClass::Global(1)].into(),
        bbox: [12, 10, 12, 10],
        mask_data: bitvec![u64, Lsb0; 1; 1],
        area: 1,
        ..Default::default()
    };
    let mut project = ProjectSettings::default();
    project.images.root = Some(dir.path().to_path_buf());
    let mut entry = ImageEntry {
        rel_path: PathBuf::from("spots.tif"),
        ..Default::default()
    };
    entry.series.insert(
        0,
        SeriesSettings {
            objects: vec![area, spot],
            ..Default::default()
        },
    );
    entry.review.training = Some(evanalyzer_cfg::settings::images_settings::TrainingRole::Training);
    project
        .images
        .list
        .insert(PathBuf::from("spots.tif"), entry);

    let remote = connect();
    let training = remote
        .start_network_training(spotnet_request(project))
        .unwrap();
    assert_eq!(training.items(), TrainingItems::Images(1));
    let events: Vec<_> = training.events().iter().collect();
    assert!(matches!(
        events.last(),
        Some(TrainingProgressEvent::Finished { .. })
    ));
    let model = training.wait().unwrap();
    let path = model
        .save(remote.files(), dir.path(), "remote-spots")
        .unwrap();
    assert_eq!(
        path,
        dir.path().join("models").join("remote-spots.safetensors")
    );
    assert!(std::fs::metadata(&path).unwrap().len() > 1000);
}

#[test]
fn one_connection_serves_several_jobs_in_a_row() {
    let remote = connect();
    for _ in 0..3 {
        let (dir, settings) = project_with_fixture_image();
        let job = remote
            .start_analysis(AnalysisRequest {
                settings,
                project_path: dir.path().to_path_buf(),
                job_name: None,
                threads: Some(1),
                base_results: None,
            })
            .unwrap();
        drain(&job);
        job.wait().unwrap();
    }
}

#[test]
fn dropping_a_client_does_not_affect_the_next_one() {
    let url = start_server();
    {
        let first = RemoteBackend::connect(&url, TOKEN).unwrap();
        let _image = first.open_image(&fixture()).unwrap();
    }
    let second = RemoteBackend::connect(&url, TOKEN).unwrap();
    let image = second.open_image(&fixture()).unwrap();
    image.read_tile(&tile_request(image.as_ref(), 0)).unwrap();
}

// -- File access ----------------------------------------------------------

fn start_restricted_server(root: &std::path::Path) -> String {
    let server = Worker::bind("127.0.0.1:0", TOKEN.into()).unwrap();
    let addr = server.local_addr().unwrap();
    let backend = LocalBackend::restricted_to(&[root.to_path_buf()]).unwrap();
    std::thread::spawn(move || server.run(Arc::new(backend)));
    format!("ws://{addr}")
}

#[test]
fn remote_files_list_read_and_write_like_local_ones() {
    let remote = connect();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();

    let files = remote.files();
    assert_eq!(
        files.list_dir(dir.path()).unwrap(),
        LocalBackend::default()
            .files()
            .list_dir(dir.path())
            .unwrap()
    );
    assert_eq!(
        files.read_file(&dir.path().join("a.txt")).unwrap(),
        b"hello"
    );

    let target = dir.path().join("sub/deeper/project.evaproj");
    let big = vec![42u8; 3 * 1024 * 1024];
    files.write_file(&target, &big).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), big);
    assert!(files.stat(&target).unwrap().is_some());
    assert!(files.stat(&dir.path().join("missing")).unwrap().is_none());

    files.create_dir_all(&dir.path().join("x/y")).unwrap();
    assert!(dir.path().join("x/y").is_dir());
    assert!(!files.places().unwrap().is_empty());
}

#[test]
fn a_restricted_server_refuses_paths_outside_its_roots() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), b"x").unwrap();
    let remote = RemoteBackend::connect(&start_restricted_server(root.path()), TOKEN).unwrap();
    let files = remote.files();

    let places = files.places().unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].path, root.path().canonicalize().unwrap());

    let error = files
        .read_file(&outside.path().join("secret.txt"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("not allowed"), "{error}");
    assert!(files.list_dir(outside.path()).is_err());
    assert!(
        files
            .write_file(&outside.path().join("x.txt"), b"no")
            .is_err()
    );
    assert!(remote.open_image(&fixture()).is_err());
    files
        .write_file(&root.path().join("ok.txt"), b"yes")
        .unwrap();

    // Jobs whose project folder lies outside are refused too.
    let (dir, settings) = project_with_fixture_image();
    let result = remote.start_analysis(AnalysisRequest {
        settings,
        project_path: dir.path().to_path_buf(),
        job_name: None,
        threads: Some(1),
        base_results: None,
    });
    assert!(result.is_err());
}

// -- Project files, folder scans, templates ---------------------------------

#[test]
fn projects_save_and_load_through_the_server() {
    let remote = connect();
    let (dir, settings) = project_with_fixture_image();
    let path = dir.path().join("remote.evaproj");

    let mut project = ProjectWithRuntime {
        settings,
        ..Default::default()
    };
    project.save_project_as(remote.files(), &path).unwrap();

    let loaded = evanalyzer_app::project::load_project(remote.files(), &path).unwrap();
    assert_eq!(loaded.images.list.len(), 1);
    assert_eq!(loaded.tmp_settings.current_project, Some(path));
}

#[test]
fn a_remote_folder_scan_finds_the_same_images_as_a_local_one() {
    let remote = connect();
    let (dir, _) = project_with_fixture_image();
    let scan = |backend: &dyn Backend| {
        let mut found: Vec<(PathBuf, String)> =
            evanalyzer_app::project::collect_images_at_root(backend, dir.path())
                .into_iter()
                .map(|(path, meta)| (path, meta.name))
                .collect();
        found.sort();
        found
    };
    let remote_found = scan(&remote);
    assert_eq!(remote_found.len(), 1);
    assert_eq!(remote_found, scan(&LocalBackend::default()));
}

#[test]
fn template_folders_are_the_servers() {
    let remote = connect();
    assert_eq!(
        remote.template_folders().unwrap(),
        LocalBackend::default().template_folders().unwrap()
    );
}

// -- Results databases -------------------------------------------------------

/// Runs an analysis of the fixture image through `backend` and returns the
/// `.evadb` it wrote (plus the temp dir keeping it alive).
fn analyzed_database(backend: &dyn Backend) -> (tempfile::TempDir, PathBuf) {
    let (dir, settings) = project_with_fixture_image();
    let job = backend
        .start_analysis(AnalysisRequest {
            settings,
            project_path: dir.path().to_path_buf(),
            job_name: Some("results_test".into()),
            threads: Some(1),
            base_results: None,
        })
        .unwrap();
    drain(&job);
    let output = job.output_path().clone();
    job.wait().unwrap();
    let db = std::fs::read_dir(&output)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "evadb"))
        .expect("analysis writes an .evadb");
    (dir, db)
}

#[test]
fn remote_results_queries_match_local_ones() {
    let remote = connect();
    let (_dir, db_path) = analyzed_database(&remote);
    let remote_db = remote.open_results(&db_path).unwrap();
    let local_db = LocalBackend::default().open_results(&db_path).unwrap();

    let names = |db: &dyn evanalyzer_app::results::ResultsSource| -> Vec<String> {
        db.get_images()
            .unwrap()
            .into_iter()
            .map(|i| i.name)
            .collect()
    };
    assert_eq!(names(remote_db.as_ref()), names(local_db.as_ref()));
    assert!(!names(remote_db.as_ref()).is_empty());
    assert_eq!(
        remote_db.get_nr_of_z_stacks(),
        local_db.get_nr_of_z_stacks()
    );
    assert_eq!(
        remote_db.get_nr_of_t_stacks(),
        local_db.get_nr_of_t_stacks()
    );
    let columns = |db: &dyn evanalyzer_app::results::ResultsSource| -> Vec<String> {
        db.get_available_columns()
            .unwrap()
            .into_iter()
            .map(|c| c.display_name)
            .collect()
    };
    assert_eq!(columns(remote_db.as_ref()), columns(local_db.as_ref()));

    let filter = evanalyzer_app::results::ListFilter {
        plane: evanalyzer_app::results::PlaneFilter {
            z_stack: 0,
            t_stack: 0,
        },
        images: evanalyzer_app::results::ImageSet::All,
        object_classes: None,
        columns: vec![evanalyzer_app::results::Column::AreaSizePx],
        with_coloc_details: false,
        related_to: None,
        page: evanalyzer_app::results::Pagination {
            limit: 100,
            after: None,
        },
        transpond_table: false,
        sort: None,
    };
    let (remote_list, local_list) = (
        remote_db.get_object_list(&filter).unwrap(),
        local_db.get_object_list(&filter).unwrap(),
    );
    assert_eq!(remote_list.column_names, local_list.column_names);
    assert_eq!(remote_list.row_names, local_list.row_names);
    assert_eq!(
        remote_list.source_object_count,
        local_list.source_object_count
    );
}

#[test]
fn non_finite_chart_values_survive_the_trip() {
    let remote = connect();
    let (_dir, db_path) = analyzed_database(&remote);
    let remote_db = remote.open_results(&db_path).unwrap();
    let local_db = LocalBackend::default().open_results(&db_path).unwrap();
    // No objects at all: the scatter range keeps its +/- infinity start
    // values, which JSON couldn't carry.
    let filter = evanalyzer_app::results::ScatterFilter {
        plane: evanalyzer_app::results::PlaneFilter {
            z_stack: 0,
            t_stack: 0,
        },
        images: None,
        object_classes: None,
        x_column: evanalyzer_app::results::Column::AreaSizePx,
        y_column: evanalyzer_app::results::Column::PerimeterPx,
        max_points: Some(10),
    };
    let (remote_scatter, local_scatter) = (
        remote_db.scatter(&filter).unwrap(),
        local_db.scatter(&filter).unwrap(),
    );
    assert_eq!(remote_scatter.points.len(), local_scatter.points.len());
    for (r, l) in [
        (remote_scatter.x_min, local_scatter.x_min),
        (remote_scatter.x_max, local_scatter.x_max),
        (remote_scatter.y_min, local_scatter.y_min),
        (remote_scatter.y_max, local_scatter.y_max),
    ] {
        assert!(r == l || (r.is_nan() && l.is_nan()), "{r} vs {l}");
    }
}

/// A project's export on remote results: run on the server, next to them;
/// its progress streams back.
fn remote_run(out: &std::path::Path) -> evanalyzer_app::exports::ExportRun {
    evanalyzer_app::exports::ExportRun {
        export: serde_json::from_value(serde_json::json!({
            "id": 1, "name": "x", "entries": [
                { "kind": "DATA", "outputs": ["OBJECTS"], "columns": ["area_px"], "images": "ALL" }
            ]
        }))
        .unwrap(),
        project_dir: out.to_path_buf(),
        results_dir: out.to_path_buf(),
        output: Some(out.to_path_buf()),
        scripts: evanalyzer_app::exports::ScriptPermission::Skip,
        interpreters: Default::default(),
        drawing: None,
        grouping: Default::default(),
    }
}

#[test]
fn a_remote_export_writes_its_files_on_the_server_and_reports_progress() {
    let remote = connect();
    let (dir, db_path) = analyzed_database(&remote);
    let remote_db = remote.open_results(&db_path).unwrap();
    let out = dir.path().join("export");
    let mut progress_calls = 0;
    let report = remote_db
        .run_export(
            &remote_run(&out),
            &std::sync::atomic::AtomicBool::new(false),
            &mut |_, _, _| progress_calls += 1,
        )
        .unwrap();
    assert!(report.all_written(), "{report:?}");
    assert!(out.join("objects.csv").exists());
    assert!(progress_calls > 0);

    // The raw tables as Parquet, on the server too.
    let parquet = dir.path().join("parquet");
    std::fs::create_dir_all(&parquet).unwrap();
    remote_db
        .export_parquet(
            &parquet,
            &std::sync::atomic::AtomicBool::new(false),
            &mut |_, _, _| {},
        )
        .unwrap();
    assert!(parquet.join("objects.parquet").exists());
}

#[test]
fn a_cancelled_remote_export_reports_cancelled() {
    let remote = connect();
    let (dir, db_path) = analyzed_database(&remote);
    let remote_db = remote.open_results(&db_path).unwrap();
    let result = remote_db.run_export(
        &remote_run(&dir.path().join("export")),
        &std::sync::atomic::AtomicBool::new(true),
        &mut |_, _, _| {},
    );
    assert!(
        matches!(result, Err(InternalErrors::Cancelled))
            || result.as_ref().is_ok_and(|report| !report.all_written()),
        "{result:?}"
    );
}

#[test]
fn a_dropped_connection_shows_as_disconnected() {
    // Relay between client and server that the test can cut.
    let server_url = start_server();
    let server_addr = server_url.trim_start_matches("ws://").to_string();
    let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let relay_url = format!("ws://{}", relay.local_addr().unwrap());
    let (cut_tx, cut_rx) = std::sync::mpsc::channel::<std::net::TcpStream>();
    std::thread::spawn(move || {
        let (client, _) = relay.accept().unwrap();
        let upstream = std::net::TcpStream::connect(server_addr).unwrap();
        cut_tx.send(client.try_clone().unwrap()).unwrap();
        let (mut client_r, mut upstream_w) =
            (client.try_clone().unwrap(), upstream.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut client_r, &mut upstream_w));
        let (mut upstream_r, mut client_w) = (upstream, client);
        let _ = std::io::copy(&mut upstream_r, &mut client_w);
    });

    let remote = RemoteBackend::connect(&relay_url, TOKEN).unwrap();
    assert!(remote.is_remote());
    assert!(remote.is_connected());
    assert_eq!(remote.user(), None, "token connections have no login user");

    cut_rx
        .recv()
        .unwrap()
        .shutdown(std::net::Shutdown::Both)
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while remote.is_connected() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!remote.is_connected());
}

/// Every remaining results query gives the same answer remotely as locally,
/// and toggling an image's "disabled" flag goes through to the database.
#[test]
fn remote_grouped_matrix_and_chart_queries_match_local_ones() {
    use evanalyzer_app::results::*;
    let remote = connect();
    let (_dir, db_path) = analyzed_database(&remote);
    let remote_db = remote.open_results(&db_path).unwrap();
    let local_db = LocalBackend::default().open_results(&db_path).unwrap();
    let same = |what: &str, r: serde_json::Value, l: serde_json::Value| {
        assert_eq!(r, l, "{what} differs between remote and local");
    };
    let json = |v: &dyn erased::Json| v.json();

    let plane = PlaneFilter {
        z_stack: 0,
        t_stack: 0,
    };
    let class = remote_db
        .get_object_classes()
        .unwrap()
        .first()
        .map(|c| c.global())
        .unwrap_or(evanalyzer_cfg::core_types::ObjectClass::Unset);
    let image = remote_db.get_images().unwrap()[0].rel_path.clone();

    let grouped = GroupedByImageFilter {
        plane,
        images: evanalyzer_app::results::ImageSet::All,
        object_classes: None,
        columns: vec![Column::Count, Column::AreaSizePx],
        aggregation: vec![Aggregation::Avg],
        page: Pagination {
            limit: 100,
            after: None,
        },
        transpond_table: false,
        grouping: None,
        empty_classes: true,
        sort: None,
    };
    same(
        "grouped by image",
        json(&remote_db.get_grouped_by_image(&grouped).unwrap()),
        json(&local_db.get_grouped_by_image(&grouped).unwrap()),
    );

    let plate = PlateFilter {
        plane,
        grouping: Grouping::Auto,
        aggregation: Aggregation::Avg,
        object_class: class,
        column: Column::AreaSizePx,
        color_schema: ColorSchema::default(),
        color_scale: ColorScale::Auto,
        plate_size: PlateSize::Auto,
    };
    for view in [View::List, View::Heatmap] {
        same(
            "plate",
            json(&remote_db.get_group_by_plate(&plate, &view).unwrap()),
            json(&local_db.get_group_by_plate(&plate, &view).unwrap()),
        );
    }
    let well = WellFilter {
        plane,
        group_name: String::new(),
        grouping: Grouping::Auto,
        aggregation: Aggregation::Avg,
        object_class: class,
        column: Column::AreaSizePx,
        color_schema: ColorSchema::default(),
        color_scale: ColorScale::Auto,
        well_size: None,
        well_order: None,
    };
    same(
        "well",
        json(&remote_db.get_group_by_well(&well, &View::Heatmap).unwrap()),
        json(&local_db.get_group_by_well(&well, &View::Heatmap).unwrap()),
    );
    for grouping in [Grouping::Auto, Grouping::Folder] {
        assert_eq!(
            remote_db.grouping_regex(&grouping).unwrap(),
            local_db.grouping_regex(&grouping).unwrap(),
            "grouping regex"
        );
    }
    let heatmap = ImageHeatmapFilter {
        plane,
        image_rel_path: image.to_string_lossy().into_owned(),
        aggregation: Aggregation::Avg,
        object_class: class,
        column: Column::AreaSizePx,
        color_schema: ColorSchema::default(),
        color_scale: ColorScale::Auto,
        square_size: Some(64),
    };
    same(
        "image heatmap",
        json(
            &remote_db
                .get_image_heatmap(&heatmap, &View::Heatmap)
                .unwrap(),
        ),
        json(
            &local_db
                .get_image_heatmap(&heatmap, &View::Heatmap)
                .unwrap(),
        ),
    );
    let boxplot = BoxplotFilter {
        plane,
        images: None,
        object_classes: None,
        column: Column::AreaSizePx,
        group_by: Default::default(),
        grouping: Default::default(),
        per_image: false,
    };
    same(
        "boxplot",
        json(&remote_db.boxplot(&boxplot).unwrap()),
        json(&local_db.boxplot(&boxplot).unwrap()),
    );

    // Disabling an image through the server is seen by a local reader.
    let rel = image.to_string_lossy().into_owned();
    remote_db.enable_image(&rel, true).unwrap();
    let disabled = |db: &dyn ResultsSource| {
        db.get_images()
            .unwrap()
            .into_iter()
            .find(|i| i.rel_path == image)
            .unwrap()
            .disabled
    };
    assert!(disabled(remote_db.as_ref()));
    assert!(disabled(local_db.as_ref()));
    remote_db.enable_image(&rel, false).unwrap();
    assert!(!disabled(local_db.as_ref()));
}

/// `serde_json::Value` of any serializable results type, for comparing
/// remote and local answers structurally.
mod erased {
    pub trait Json {
        fn json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap()
        }
    }
}

#[test]
fn remote_files_can_be_renamed() {
    let remote = connect();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
    remote
        .files()
        .rename(&dir.path().join("a.txt"), &dir.path().join("b.txt"))
        .unwrap();
    assert!(dir.path().join("b.txt").exists());
    assert!(!dir.path().join("a.txt").exists());
    assert!(
        remote
            .files()
            .rename(&dir.path().join("missing"), &dir.path().join("c"))
            .is_err()
    );
}

// -- `evanalyzer server` login ------------------------------------------------

/// A stand-in for `evanalyzer server`: greets, answers the login with
/// `reply` (or a binary frame / close for the error cases) and, when the
/// login succeeds, forwards the connection byte for byte to a real worker -
/// exactly what the server crate does.
enum GatewayReply {
    Text(&'static str),
    AcceptAndForward,
    Binary,
    Close,
}

fn start_login_gateway(reply: GatewayReply) -> String {
    use std::io;
    use std::net::{Shutdown, TcpListener, TcpStream};
    use tungstenite::Message;
    let worker_url = start_server();
    let worker_addr = worker_url.trim_start_matches("ws://").to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut client = tungstenite::accept(stream).unwrap();
        client
            .send(Message::text("Welcome to EVAnalyzer server."))
            .unwrap();
        let login = client.read().unwrap().into_text().unwrap();
        assert!(login.contains("\"cmd\":\"login\""), "{login}");
        assert!(login.contains("alice"), "{login}");
        match reply {
            GatewayReply::Text(text) => {
                client.send(Message::text(text)).unwrap();
                let _ = client.read();
            }
            GatewayReply::Binary => {
                client.send(Message::binary(vec![1, 2, 3])).unwrap();
                let _ = client.read();
            }
            GatewayReply::Close => {
                let _ = client.close(None);
                let _ = client.flush();
            }
            GatewayReply::AcceptAndForward => {
                client
                    .send(Message::text(format!(
                        r#"{{"response":"Accepted","msg":"Logged in","session_token":"{TOKEN}"}}"#
                    )))
                    .unwrap();
                let hello = client.read().unwrap();
                let worker_stream = TcpStream::connect(&worker_addr).unwrap();
                let (mut worker, _) =
                    tungstenite::client(format!("ws://{worker_addr}/"), worker_stream).unwrap();
                worker.send(hello).unwrap();
                let (c, w) = (
                    client.get_ref().try_clone().unwrap(),
                    worker.get_ref().try_clone().unwrap(),
                );
                let (mut c_read, mut w_write) = (c.try_clone().unwrap(), w.try_clone().unwrap());
                std::thread::spawn(move || {
                    let _ = io::copy(&mut c_read, &mut w_write);
                    let _ = w_write.shutdown(Shutdown::Both);
                });
                let (mut w_read, mut c_write) = (w, c);
                let _ = io::copy(&mut w_read, &mut c_write);
                let _ = c_write.shutdown(Shutdown::Both);
            }
        }
    });
    url
}

#[test]
fn logging_in_through_a_server_attaches_to_its_worker() {
    let url = start_login_gateway(GatewayReply::AcceptAndForward);
    let remote =
        RemoteBackend::connect_with_login(&url, "alice", "secret", &TlsTrust::default()).unwrap();
    assert_eq!(remote.user().as_deref(), Some("alice"));
    assert!(remote.is_connected());
    assert_eq!(
        remote.connection_security(),
        ConnectionSecurity::Unencrypted,
        "ws://"
    );
    // Requests now reach the worker behind the server.
    let image = remote.open_image(&fixture()).unwrap();
    assert!(!image.meta().series.is_empty());
}

#[test]
fn a_refused_login_reports_the_servers_reason() {
    let url = start_login_gateway(GatewayReply::Text(
        r#"{"response":"Error","msg":"Invalid username or password"}"#,
    ));
    let err = RemoteBackend::connect_with_login(&url, "alice", "wrong", &TlsTrust::default())
        .err()
        .expect("refused");
    assert!(
        err.to_string().contains("Invalid username or password"),
        "{err}"
    );
}

#[test]
fn a_login_accepted_without_a_session_is_an_error() {
    let url = start_login_gateway(GatewayReply::Text(
        r#"{"response":"Accepted","msg":"Logged in"}"#,
    ));
    let err = RemoteBackend::connect_with_login(&url, "alice", "x", &TlsTrust::default())
        .err()
        .unwrap();
    assert!(err.to_string().contains("sent no session"), "{err}");
}

#[test]
fn logging_in_at_a_worker_or_a_closing_server_fails_clearly() {
    let url = start_login_gateway(GatewayReply::Binary);
    let err = RemoteBackend::connect_with_login(&url, "alice", "x", &TlsTrust::default())
        .err()
        .unwrap();
    assert!(
        err.to_string().contains("not an EVAnalyzer server"),
        "{err}"
    );

    let url = start_login_gateway(GatewayReply::Close);
    let err = RemoteBackend::connect_with_login(&url, "alice", "x", &TlsTrust::default())
        .err()
        .unwrap();
    let text = err.to_string();
    assert!(
        text.contains("closed the connection") || text.contains("No answer"),
        "{text}"
    );
}

/// Server mode: annotations exported as GeoJSON into a folder on the
/// server, imported again from there and measured on the server's image -
/// all through the connection.
#[test]
fn annotations_go_to_geojson_and_back_through_the_server() {
    use evanalyzer_app::project::{
        apply_import, export_image_geojson, measure_on_source, measure_pending, read_image_geojson,
    };
    let remote = connect();
    let (_dir, settings) = project_with_fixture_image();
    let mut project = ProjectWithRuntime {
        settings,
        tmp_settings: Default::default(),
    };
    let rel = project.images.list.keys().next().unwrap().clone();
    let series = *project
        .images
        .list
        .get(&rel)
        .unwrap()
        .series
        .keys()
        .next()
        .unwrap();
    project
        .images
        .list
        .get_mut(&rel)
        .unwrap()
        .series
        .get_mut(&series)
        .unwrap()
        .objects
        .push(ObjectMetricSettings {
            bbox: [2, 3, 4, 4],
            mask_data: bitvec::bitvec![u64, bitvec::order::Lsb0; 1, 1, 1, 0, 1, 0],
            area: 4,
            ..Default::default()
        });

    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("annotations.geojson");
    let written = export_image_geojson(
        &project,
        remote.files(),
        &rel,
        &std::collections::HashSet::from([None]),
        &file,
        evanalyzer_app::project::PipelineObjects {
            objects: &[],
            series,
        },
    )
    .unwrap();
    assert_eq!(written, 1);

    // Into the same image, replacing: the shape back, measured.
    let mut pending = read_image_geojson(&project, remote.files(), &file, &rel, series).unwrap();
    measure_pending(&mut pending, |path, series, objects| {
        remote
            .open_image(path)
            .and_then(|source| measure_on_source(source.as_ref(), series, objects))
            .map_err(|e| e.to_string())
    });
    let report = apply_import(&mut project, pending, true, &Default::default());
    assert_eq!(report.objects, 1);
    assert!(report.unmeasured_images.is_empty(), "{report:?}");
    let object = &project.images.list.get(&rel).unwrap().series[&series].objects[0];
    assert_eq!(object.bbox, [2, 3, 4, 4]);
    assert_eq!(object.area, 4);
    assert!(
        !object.intensities.is_empty(),
        "measured on the server's image"
    );
}
