//! # local_backend
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::backend::Backend;
use crate::backend::SystemInfo;
use crate::backend::TemplateFolders;
use crate::files::FileSystem;
use crate::files::LocalFileSystem;
use crate::images::ImageMeta;
use crate::images::ImageSource;
use crate::images::local::open_image_source;
use crate::jobs::AnalysisRequest;
use crate::jobs::PreviewRequest;
use crate::jobs::RunningJob;
use crate::jobs::StartPreviewError;
use crate::results::ResultsSource;
use crate::results::local::LocalResults;
use crate::training::RunningTraining;
use crate::training::StartTrainingError;
use crate::training::TrainingRequest;
use crate::user::folder;
use crate::user::llm::{self, LlmKeys};
use crate::user::settings::{self, AppSettings};
use crate::user::trust::{self, ScriptTrust};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_core::{ImageReader, ReadMode};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Every operation forwards to the `job`/`ai_learning` functions that hold
/// the actual logic. Optionally confined to a set of folders (a server's
/// `--root`s): then every path a request names - files, images, the project
/// and image folders - must lie inside them.
#[derive(Debug, Default)]
pub struct LocalBackend {
    files: LocalFileSystem,
    /// The user folder (templates) when set explicitly - a worker's
    /// `--home`, see [`Self::with_home`]. `None`: this machine's user's.
    user_folder: Option<PathBuf>,
}

impl LocalBackend {
    /// The template folders stay reachable too, so clients can list and
    /// save templates: this account's to read and write, the bundled ones
    /// (shared by every user of a server) only to read.
    pub fn restricted_to(roots: &[PathBuf]) -> Result<Self, InternalErrors> {
        let folders = local_template_folders();
        let existing = |folder: PathBuf| folder.is_dir().then_some(folder);
        let user: Vec<PathBuf> = existing(folders.user).into_iter().collect();
        let bundled: Vec<PathBuf> = existing(folders.bundled).into_iter().collect();
        Ok(Self {
            files: LocalFileSystem::restricted_to(roots)?
                .also_allowing(&user)?
                .also_allowing_reading(&bundled)?,
            user_folder: None,
        })
    }

    /// Keeps the user folder (templates) in `home` - a worker serving a
    /// logged-in user - instead of this process's account. When restricted
    /// to `--root`s, its templates folder replaces this account's: users
    /// whose workers run as the server's account (users file, single user)
    /// can't plant templates for each other.
    pub fn with_home(mut self, home: &Path) -> Result<Self, InternalErrors> {
        let user_folder = folder::user_folder_in(home);
        let templates = super::templates::user_templates_folder_in(&user_folder);
        if self.files.is_restricted() {
            self.files = std::mem::take(&mut self.files).replacing_hidden(&[templates])?;
        }
        self.user_folder = Some(user_folder);
        Ok(self)
    }

    /// Where this backend keeps the user's folder (templates, settings):
    /// the one set by [`Self::with_home`], else this account's.
    fn user_folder(&self) -> PathBuf {
        self.user_folder
            .clone()
            .unwrap_or_else(folder::get_user_folder)
    }

    /// The paths a project makes the backend read or write.
    fn check_project_paths(
        &self,
        project_path: Option<&Path>,
        settings: &evanalyzer_cfg::settings::project_settings::ProjectSettings,
    ) -> Result<(), InternalErrors> {
        if !self.files.is_restricted() {
            return Ok(());
        }
        // A job writes its results next to the project.
        if let Some(project_path) = project_path {
            self.files.check_write(project_path)?;
        }
        if let Some(root) = &settings.images.root {
            self.files.check(root)?;
        }
        // The model files the steps load (absolute: the client resolved
        // them from its project folder).
        for path in crate::project::utils::command_file_paths(settings) {
            self.files.check(&path)?;
        }
        // Each image joined onto that root stays in it.
        evanalyzer_core::check_image_paths(settings)
    }
}

impl Backend for LocalBackend {
    fn system_info(&self) -> Result<SystemInfo, InternalErrors> {
        let (cpu_cores, ram_total_bytes) = super::system::cpu_ram_diagnostics();
        Ok(SystemInfo {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            cpu_cores,
            ram_total_bytes,
            gpus: super::system::gpus(),
        })
    }

    fn load_app_settings(&self) -> Result<AppSettings, InternalErrors> {
        Ok(settings::load_app_settings_from(&folder::settings_file_in(
            &self.user_folder(),
        )))
    }

    fn save_app_settings(&self, app_settings: &AppSettings) -> Result<(), InternalErrors> {
        let path = folder::settings_file_in(&self.user_folder());
        settings::save_app_settings_to(&path, app_settings)
            .map_err(|e| InternalErrors::Io(format!("Could not save {}: {e}", path.display())))
    }

    fn load_script_trust(&self) -> Result<ScriptTrust, InternalErrors> {
        Ok(trust::load_trust_from(&folder::trust_file_in(
            &self.user_folder(),
        )))
    }

    fn save_script_trust(&self, script_trust: &ScriptTrust) -> Result<(), InternalErrors> {
        let path = folder::trust_file_in(&self.user_folder());
        trust::save_trust_to(&path, script_trust)
            .map_err(|e| InternalErrors::Io(format!("Could not save {}: {e}", path.display())))
    }

    fn load_llm_keys(&self) -> Result<LlmKeys, InternalErrors> {
        llm::load_llm_keys_from(&folder::llm_keys_file_in(&self.user_folder()))
    }

    fn save_llm_keys(&self, keys: &LlmKeys) -> Result<(), InternalErrors> {
        let path = folder::llm_keys_file_in(&self.user_folder());
        llm::save_llm_keys_to(&path, keys)
            .map_err(|e| InternalErrors::Io(format!("Could not save {}: {e}", path.display())))
    }

    fn image_formats(&self) -> Vec<String> {
        super::system::supported_image_formats()
    }

    fn start_analysis(&self, req: AnalysisRequest) -> Result<RunningJob, InternalErrors> {
        self.check_project_paths(Some(&req.project_path), &req.settings)?;
        crate::jobs::local::start_analysis(
            req.settings,
            req.project_path,
            req.job_name,
            req.threads,
            req.base_results,
        )
    }

    fn start_preview(&self, req: PreviewRequest) -> Result<RunningJob, StartPreviewError> {
        self.check_project_paths(Some(&req.project_path), &req.settings)?;
        crate::jobs::local::start_preview(req)
    }

    fn start_training(&self, req: TrainingRequest) -> Result<RunningTraining, StartTrainingError> {
        self.check_project_paths(None, &req.project)
            .map_err(StartTrainingError::Failed)?;
        crate::training::local::start_training(
            &req.project,
            req.settings,
            req.pixel_params,
            &req.images,
        )
    }

    fn start_network_training(
        &self,
        req: crate::training::NetworkTrainingRequest,
    ) -> Result<
        crate::training::RunningTraining<crate::training::TrainedNetworkModel>,
        StartTrainingError,
    > {
        self.check_project_paths(None, &req.project)
            .map_err(StartTrainingError::Failed)?;
        crate::training::network::start_network_training(req)
    }

    fn open_image(&self, path: &Path) -> Result<Arc<dyn ImageSource>, InternalErrors> {
        let path = self.files.check(path)?;
        Ok(Arc::new(open_image_source(&path)?))
    }

    fn open_results(&self, path: &Path) -> Result<Arc<dyn ResultsSource>, InternalErrors> {
        let path = self.files.check(path)?;
        Ok(Arc::new(LocalResults::open(path, self.files.clone())?))
    }

    fn read_image_meta(&self, path: &Path) -> Result<ImageMeta, InternalErrors> {
        let path = self.files.check(path)?;
        let reader = ImageReader::new(&path, ReadMode::SplitChannels)?;
        Ok(reader.get_image_meta().clone())
    }

    fn read_format_metadata(
        &self,
        path: &Path,
        series: i32,
    ) -> Result<Vec<(String, String)>, InternalErrors> {
        let path = self.files.check(path)?;
        let reader = ImageReader::new(&path, ReadMode::SplitChannels)?;
        reader.format_metadata(series)
    }

    fn template_folders(&self) -> Result<TemplateFolders, InternalErrors> {
        Ok(match &self.user_folder {
            Some(user_folder) => TemplateFolders {
                user: super::templates::user_templates_folder_in(user_folder),
                bundled: super::templates::get_app_templates_folder(),
            },
            None => local_template_folders(),
        })
    }

    fn files(&self) -> &dyn FileSystem {
        &self.files
    }

    fn description(&self) -> String {
        "local".into()
    }

    fn is_remote(&self) -> bool {
        false
    }
}

fn local_template_folders() -> TemplateFolders {
    TemplateFolders {
        user: crate::backend::local::templates::get_user_templates_folder(),
        bundled: crate::backend::local::templates::get_app_templates_folder(),
    }
}

#[cfg(test)]
mod home_tests {
    use super::*;

    #[test]
    fn a_worker_s_templates_live_in_the_user_s_home() {
        let home = tempfile::tempdir().unwrap();

        let backend = LocalBackend::default().with_home(home.path()).unwrap();

        let templates = backend.template_folders().unwrap().user;
        assert_eq!(
            templates,
            home.path().join(folder::USER_FOLDER_NAME).join("templates")
        );
        assert!(templates.is_dir(), "created on demand");
    }

    #[test]
    fn a_worker_keeps_the_user_s_app_settings_in_their_home() {
        let home = tempfile::tempdir().unwrap();
        let backend = LocalBackend::default().with_home(home.path()).unwrap();
        assert_eq!(
            backend.load_app_settings().unwrap().color_scheme,
            settings::ColorScheme::Light,
            "defaults first"
        );

        let settings = AppSettings {
            color_scheme: settings::ColorScheme::Dark,
            ..Default::default()
        };
        backend.save_app_settings(&settings).unwrap();

        let file = folder::settings_file_in(&folder::user_folder_in(home.path()));
        assert!(file.is_file(), "{}", file.display());
        assert_eq!(
            backend.load_app_settings().unwrap().color_scheme,
            settings::ColorScheme::Dark
        );
    }

    #[test]
    fn a_restricted_worker_can_still_reach_its_templates_folder() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();

        let backend = LocalBackend::restricted_to(&[data.path().to_path_buf()])
            .unwrap()
            .with_home(home.path())
            .unwrap();

        let templates = backend.template_folders().unwrap().user;
        backend
            .files()
            .write_file(&templates.join("t.evaproj.template"), b"{}")
            .expect("templates folder is reachable");
        assert!(
            backend
                .files()
                .write_file(&home.path().join("outside.txt"), b"x")
                .is_err(),
            "the rest of the home stays outside the allowed folders"
        );
        // The server account's own templates (shared by every user whose
        // worker runs as that account) are no longer reachable.
        let server_templates = super::super::templates::get_user_templates_folder();
        assert!(
            backend
                .files
                .check(&server_templates.join("planted.evaproj.template"))
                .is_err()
        );
    }

    /// A client's project with an image outside the allowed folders (`..`,
    /// absolute) is refused before any job - analysis, preview, training -
    /// reads it.
    #[test]
    fn a_restricted_worker_refuses_images_outside_its_folders() {
        let data = tempfile::tempdir().unwrap();
        let backend = LocalBackend::restricted_to(&[data.path().to_path_buf()]).unwrap();
        let project = |image: &str| {
            let mut settings =
                evanalyzer_cfg::settings::project_settings::ProjectSettings::default();
            settings.images.root = Some(data.path().to_path_buf());
            std::sync::Arc::make_mut(&mut settings.images.list.0)
                .insert(PathBuf::from(image), Default::default());
            settings
        };

        assert!(backend.check_project_paths(None, &project("a.tif")).is_ok());
        for outside in ["../a.tif", "/etc/passwd", r"sub\..\..\a.tif"] {
            assert!(
                backend
                    .check_project_paths(None, &project(outside))
                    .is_err(),
                "{outside}"
            );
        }
    }

    /// A client's pipeline names the model files a job loads: outside the
    /// allowed folders (or relative - resolved against the worker's own
    /// folder) they are refused, in a pipeline's steps and a module's.
    #[test]
    fn a_restricted_worker_refuses_model_files_outside_its_folders() {
        use evanalyzer_cfg::core_types::{ImageAddress, PipelineId, StepId};
        use evanalyzer_cfg::settings::modules::ModuleDefinition;
        use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
        use evanalyzer_cfg::settings::pipeline_command_settings::StardistSettings;
        use evanalyzer_cfg::settings::pipeline_settings::{
            PipelineSettings, PipelineStepSettings, StepContent,
        };
        use evanalyzer_cfg::settings::project_settings::ProjectSettings;

        let data = tempfile::tempdir().unwrap();
        let backend = LocalBackend::restricted_to(&[data.path().to_path_buf()]).unwrap();
        let steps = |model: &std::path::Path| {
            vec![PipelineStepSettings {
                id: StepId(1),
                enabled: true,
                content: StepContent::Command(PipelineCommand::Stardist(StardistSettings {
                    model_path: model.to_path_buf(),
                    ..Default::default()
                })),
                note: String::new(),
            }]
        };
        let in_pipeline = |model: &std::path::Path| {
            let mut project = ProjectSettings::default();
            project.pipelines.push(PipelineSettings {
                id: PipelineId(0),
                name: "".into(),
                image_source: ImageAddress::Channel(0),
                enabled: true,
                steps: steps(model),
                description: None,
                sections: Vec::new(),
                runs_on: Default::default(),
            });
            project
        };
        let in_module = |model: &std::path::Path| {
            let mut project = ProjectSettings::default();
            project.modules.push(ModuleDefinition {
                key: "NUCLEI".into(),
                meta: Default::default(),
                classes: vec![],
                steps: steps(model),
                parameters: vec![],
                origin: None,
            });
            project
        };

        let inside = data.path().join("models/stardist.pt");
        assert!(
            backend
                .check_project_paths(None, &in_pipeline(&inside))
                .is_ok()
        );
        assert!(
            backend
                .check_project_paths(None, &in_module(&inside))
                .is_ok()
        );
        let outside = tempfile::tempdir().unwrap();
        for model in [
            outside.path().join("stardist.pt"),
            data.path().join("../stardist.pt"),
            PathBuf::from("models/stardist.pt"),
        ] {
            for project in [in_pipeline(&model), in_module(&model)] {
                assert!(
                    backend.check_project_paths(None, &project).is_err(),
                    "{}",
                    model.display()
                );
            }
        }
        // The desktop loads them wherever they are.
        let desktop = LocalBackend::default();
        assert!(
            desktop
                .check_project_paths(None, &in_pipeline(&outside.path().join("m.pt")))
                .is_ok()
        );
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    /// The vendor formats' file extensions must be offered, or the file
    /// dialog and folder scans silently skip every VSI/CZI/ND2/LIF image.
    #[test]
    fn the_vendor_formats_are_offered() {
        let formats = LocalBackend::default().image_formats();
        for format in ["tif", "vsi", "czi", "nd2", "lif"] {
            assert!(
                formats.iter().any(|f| f == format),
                "{format} missing in {formats:?}"
            );
        }
    }
}
