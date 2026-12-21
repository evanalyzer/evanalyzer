//! # jobs
//!
//! `jobs list` and `jobs attach`: the analyses on a `--remote` server, which keep
//! running when the client disconnects.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::args::AttachArgs;
use evanalyzer_app::backend::Backend;
use evanalyzer_app::jobs::{JobInfo, JobState};
use evanalyzer_cfg::core_types::InternalErrors;
use std::time::SystemTime;

pub fn run_list(backend: &dyn Backend) -> Result<(), InternalErrors> {
    let jobs = backend.list_jobs()?;
    if jobs.is_empty() {
        println!("{}", no_jobs(backend));
        return Ok(());
    }
    for job in &jobs {
        println!(
            "{}  {:<24} {:<20} started {}",
            job.id,
            describe(&job.state),
            job.name(),
            ago(job.started_at)
        );
    }
    Ok(())
}

pub fn run_attach(args: AttachArgs, backend: &dyn Backend) -> Result<(), InternalErrors> {
    let jobs = backend.list_jobs()?;
    let info = match &args.job {
        Some(id) => jobs.iter().find(|job| job.id == *id),
        None => Some(
            running(&jobs).ok_or_else(|| InternalErrors::InvalidArgument(no_running(backend)))?,
        ),
    };
    let id = info.map_or_else(
        || args.job.clone().unwrap_or_default(),
        |job| job.id.clone(),
    );
    let job = backend.attach_job(&id)?;
    println!("Analysis:  {id}");
    println!("Output:    {}", job.output_path().display());
    println!("(Ctrl+C cancels the analysis)\n");
    let started = info.map_or_else(SystemTime::now, |job| job.started_at);
    super::analyze::follow(job, backend, 0, started)
}

fn running(jobs: &[JobInfo]) -> Option<&JobInfo> {
    jobs.iter().find(|job| job.is_running())
}

fn no_jobs(backend: &dyn Backend) -> String {
    if backend.is_remote() {
        "No analyses on the server.".into()
    } else {
        "No analyses: only a server (--remote) keeps track of them.".into()
    }
}

fn no_running(backend: &dyn Backend) -> String {
    if backend.is_remote() {
        "No analysis is running on the server (`cli jobs list` lists the finished ones).".into()
    } else {
        "Nothing to attach to: only a server (--remote) runs analyses in the background.".into()
    }
}

fn describe(state: &JobState) -> String {
    match state {
        JobState::Running { done, total } => format!("running {done}/{total}"),
        JobState::Succeeded => "finished".into(),
        JobState::Cancelled => "cancelled".into(),
        JobState::Failed(_) => "failed".into(),
    }
}

/// "5 min ago".
fn ago(at: SystemTime) -> String {
    let minutes = SystemTime::now()
        .duration_since(at)
        .unwrap_or_default()
        .as_secs()
        / 60;
    match minutes {
        0 => "just now".into(),
        1..=119 => format!("{minutes} min ago"),
        _ => format!("{} h ago", minutes / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_app::backend::local::LocalBackend;
    use std::time::Duration;

    #[test]
    fn states_and_ages_read_naturally() {
        assert_eq!(
            describe(&JobState::Running { done: 3, total: 10 }),
            "running 3/10"
        );
        assert_eq!(describe(&JobState::Failed("x".into())), "failed");
        let now = SystemTime::now();
        assert_eq!(ago(now), "just now");
        assert_eq!(ago(now - Duration::from_secs(5 * 60)), "5 min ago");
        assert_eq!(ago(now - Duration::from_secs(3 * 3600)), "3 h ago");
    }

    #[test]
    fn locally_there_is_nothing_to_list_or_attach_to() {
        let local = LocalBackend::default();
        run_list(&local).unwrap();
        let error = run_attach(AttachArgs { job: None }, &local)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("--remote"), "{error}");
    }

    #[test]
    fn the_running_job_is_the_default_to_attach_to() {
        let job = |id: &str, state| JobInfo {
            id: id.into(),
            output_path: "/p/results/x".into(),
            started_at: SystemTime::now(),
            state,
        };
        let jobs = [
            job("old", JobState::Succeeded),
            job("now", JobState::Running { done: 0, total: 1 }),
        ];
        assert_eq!(running(&jobs).unwrap().id, "now");
        assert!(running(&jobs[..1]).is_none());
    }

    /// A backend that keeps track of analyses, as a server does: `jobs`
    /// to list, everything else from a local backend.
    struct Tracking {
        local: LocalBackend,
        jobs: Vec<JobInfo>,
    }

    impl Backend for Tracking {
        fn start_analysis(
            &self,
            req: evanalyzer_app::jobs::AnalysisRequest,
        ) -> Result<evanalyzer_app::jobs::RunningJob, InternalErrors> {
            self.local.start_analysis(req)
        }
        fn list_jobs(&self) -> Result<Vec<JobInfo>, InternalErrors> {
            Ok(self.jobs.clone())
        }
        fn attach_job(&self, id: &str) -> Result<evanalyzer_app::jobs::RunningJob, InternalErrors> {
            Err(InternalErrors::InvalidArgument(format!(
                "cannot attach to {id}"
            )))
        }
        fn start_preview(
            &self,
            req: evanalyzer_app::jobs::PreviewRequest,
        ) -> Result<evanalyzer_app::jobs::RunningJob, evanalyzer_app::jobs::StartPreviewError>
        {
            self.local.start_preview(req)
        }
        fn start_training(
            &self,
            req: evanalyzer_app::training::TrainingRequest,
        ) -> Result<
            evanalyzer_app::training::RunningTraining,
            evanalyzer_app::training::StartTrainingError,
        > {
            self.local.start_training(req)
        }
        fn open_image(
            &self,
            path: &std::path::Path,
        ) -> Result<std::sync::Arc<dyn evanalyzer_app::images::ImageSource>, InternalErrors>
        {
            self.local.open_image(path)
        }
        fn open_results(
            &self,
            path: &std::path::Path,
        ) -> Result<std::sync::Arc<dyn evanalyzer_app::results::ResultsSource>, InternalErrors>
        {
            self.local.open_results(path)
        }
        fn read_image_meta(
            &self,
            path: &std::path::Path,
        ) -> Result<evanalyzer_app::images::ImageMeta, InternalErrors> {
            self.local.read_image_meta(path)
        }
        fn template_folders(
            &self,
        ) -> Result<evanalyzer_app::backend::TemplateFolders, InternalErrors> {
            self.local.template_folders()
        }
        fn files(&self) -> &dyn evanalyzer_app::files::FileSystem {
            self.local.files()
        }
        fn is_remote(&self) -> bool {
            true
        }
        fn description(&self) -> String {
            "tracking test backend".into()
        }
        fn system_info(&self) -> Result<evanalyzer_app::backend::SystemInfo, InternalErrors> {
            self.local.system_info()
        }
        fn image_formats(&self) -> Vec<String> {
            self.local.image_formats()
        }
        fn load_app_settings(&self) -> Result<evanalyzer_app::user::AppSettings, InternalErrors> {
            Ok(Default::default())
        }
        fn save_app_settings(
            &self,
            _settings: &evanalyzer_app::user::AppSettings,
        ) -> Result<(), InternalErrors> {
            Ok(())
        }
        fn load_script_trust(&self) -> Result<evanalyzer_app::user::ScriptTrust, InternalErrors> {
            Ok(Default::default())
        }
        fn save_script_trust(
            &self,
            _trust: &evanalyzer_app::user::ScriptTrust,
        ) -> Result<(), InternalErrors> {
            Ok(())
        }
    }

    fn tracking(jobs: Vec<JobInfo>) -> Tracking {
        Tracking {
            local: LocalBackend::default(),
            jobs,
        }
    }

    fn job(id: &str, state: JobState) -> JobInfo {
        JobInfo {
            id: id.into(),
            output_path: "/p/results/x".into(),
            started_at: SystemTime::now(),
            state,
        }
    }

    #[test]
    fn a_server_lists_its_analyses() {
        run_list(&tracking(vec![
            job("a1", JobState::Succeeded),
            job("a2", JobState::Running { done: 1, total: 4 }),
        ]))
        .unwrap();
        run_list(&tracking(Vec::new())).unwrap();
        assert_eq!(no_jobs(&tracking(Vec::new())), "No analyses on the server.");
        assert_eq!(describe(&JobState::Succeeded), "finished");
        assert_eq!(describe(&JobState::Cancelled), "cancelled");
    }

    #[test]
    fn attaching_on_a_server_picks_the_running_or_the_named_analysis() {
        // Nothing runs: no default to attach to.
        let finished = tracking(vec![job("a1", JobState::Succeeded)]);
        let err = run_attach(AttachArgs { job: None }, &finished)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("No analysis is running on the server"),
            "{err}"
        );

        // The running one by default, the named one (known or not) else.
        let jobs = tracking(vec![
            job("a1", JobState::Succeeded),
            job("a2", JobState::Running { done: 0, total: 1 }),
        ]);
        let err = run_attach(AttachArgs { job: None }, &jobs)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            InternalErrors::InvalidArgument("cannot attach to a2".into()).to_string()
        );
        let err = run_attach(
            AttachArgs {
                job: Some("a1".into()),
            },
            &jobs,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("cannot attach to a1"), "{err}");
        let err = run_attach(
            AttachArgs {
                job: Some("zz".into()),
            },
            &jobs,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("cannot attach to zz"), "{err}");
    }
}
