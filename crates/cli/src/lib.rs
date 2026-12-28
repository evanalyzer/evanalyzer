//! # evanalyzer_cli
//!
//! Batch CLI commands: analyze a project, export results, and peek at a
//! results database. Unlike the GUI, the CLI doesn't run an event loop - each
//! command loads what it needs, does the work, prints a result and returns,
//! so it has no `Frontend` impl (that trait models a long-running UI loop).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
mod args;
mod commands;
mod overrides;
mod table;

pub use args::{
    CliCommand, ExportSubCommand, JobsSubCommand, LlmSubCommand, ProjectSubCommand,
    ResultsSubCommand, TrustSubCommand,
};

use evanalyzer_app::backend::Backend;
use evanalyzer_cfg::core_types::InternalErrors;

/// Runs `command`. Analysis and training run on `backend` (local or a
/// server); the other commands only read local files.
pub fn run(command: CliCommand, backend: &dyn Backend) -> Result<(), InternalErrors> {
    match command {
        CliCommand::Analyze(analyze_args) => commands::analyze::run(analyze_args, backend),
        CliCommand::Project(project_sub_command) => match project_sub_command {
            args::ProjectSubCommand::New(project_new_args) => commands::project::new_project(
                project_new_args,
                backend,
                &evanalyzer_app::backend::local::LocalBackend::default(),
            ),
            args::ProjectSubCommand::Info(project_info_args) => {
                commands::project::run(project_info_args, backend)
            }
            args::ProjectSubCommand::Validate(validate_args) => {
                commands::project::run_validate(validate_args, backend)
            }
            args::ProjectSubCommand::Export(args::ProjectExportSubCommand::Cite(cite_args)) => {
                commands::project::run_cite(cite_args, backend)
            }
            args::ProjectSubCommand::Export(args::ProjectExportSubCommand::Script(script_args)) => {
                commands::project::run_script(script_args, backend)
            }
        },
        CliCommand::Results(results_sub_command) => match results_sub_command {
            args::ResultsSubCommand::Export(export_args) => {
                commands::export::run(export_args, backend)
            }
            args::ResultsSubCommand::View(view_args) => commands::view::run(view_args, backend),
            args::ResultsSubCommand::Columns(columns_args) => {
                commands::view::run_columns(columns_args, backend)
            }
        },
        CliCommand::Jobs(jobs_sub_command) => match jobs_sub_command {
            args::JobsSubCommand::List => commands::jobs::run_list(backend),
            args::JobsSubCommand::Attach(attach_args) => {
                commands::jobs::run_attach(attach_args, backend)
            }
        },
        CliCommand::Export(export_sub_command) => match export_sub_command {
            args::ExportSubCommand::List(list_args) => {
                commands::exports::run_list(list_args, backend)
            }
            args::ExportSubCommand::View(view_args) => {
                commands::exports::run_view(view_args, backend)
            }
            args::ExportSubCommand::Run(run_args) => commands::exports::run_run(run_args, backend),
            args::ExportSubCommand::Trust(trust) => commands::trust::run(trust, backend),
        },
        CliCommand::Train(train_sub_command) => match train_sub_command {
            args::TrainSubCommand::Classifier(train_args) => {
                commands::train::classifier::run(train_args, backend)
            }
            args::TrainSubCommand::Network(train_args) => {
                commands::train::network::run(train_args, backend)
            }
        },
        CliCommand::Script(args::ScriptSubCommand::Check(check_args)) => {
            commands::script::run_check(check_args, backend)
        }
        // Keys and settings are this computer's: the model is asked from
        // here, also with --remote (whose files the project is read from).
        CliCommand::Llm(llm_sub_command) => commands::llm::run(
            llm_sub_command,
            backend,
            &evanalyzer_app::user::folder::get_user_folder(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use evanalyzer_app::backend::local::LocalBackend;

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        command: CliCommand,
    }

    fn parse(args: &[&str]) -> CliCommand {
        Cli::try_parse_from(std::iter::once("cli").chain(args.iter().copied()))
            .unwrap_or_else(|e| panic!("{args:?}: {e}"))
            .command
    }

    /// Every command reaches its handler: with files that aren't there,
    /// each fails naming what it couldn't read - none of them succeeds by
    /// doing nothing.
    #[test]
    fn every_command_is_run_by_its_handler() {
        let dir = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let backend = LocalBackend::default().with_home(home.path()).unwrap();
        let missing = dir.path().join("missing.evaproj");
        let missing = missing.to_str().unwrap();
        let db = dir.path().join("missing.evadb");
        let db = db.to_str().unwrap();
        let out = dir.path().join("out.csv");
        let out = out.to_str().unwrap();
        let script = dir.path().join("missing.py");
        let script = script.to_str().unwrap();
        let settings = dir.path().join("missing.json");
        let settings = settings.to_str().unwrap();
        for args in [
            vec!["analyze", "--project", missing],
            vec!["project", "info", "--project", missing],
            vec!["project", "validate", "--project", missing],
            vec!["project", "export", "cite", "--project", missing],
            vec!["project", "export", "script", "--project", missing],
            vec!["results", "view", "--db", db],
            vec!["results", "columns", "--db", db],
            vec!["results", "export", "csv", "--db", db, "--out", out],
            vec!["results", "export", "parquet", "--db", db, "--out", out],
            vec!["jobs", "attach"],
            vec!["export", "list", "--project", missing],
            vec!["export", "view", "Tables", "--project", missing],
            vec!["export", "run", "Tables", "--project", missing],
            vec!["script", "check", script],
            vec![
                "train",
                "classifier",
                "--project",
                missing,
                "--settings",
                settings,
            ],
            vec![
                "train",
                "network",
                "--project",
                missing,
                "--settings",
                settings,
            ],
        ] {
            let result = run(parse(&args), &backend);
            assert!(result.is_err(), "{args:?} succeeded");
        }
        assert!(!std::path::Path::new(out).exists(), "nothing written");
    }

    #[test]
    fn commands_that_need_nothing_succeed() {
        let home = tempfile::tempdir().unwrap();
        let backend = LocalBackend::default().with_home(home.path()).unwrap();
        run(parse(&["jobs", "list"]), &backend).unwrap();
        run(parse(&["export", "trust", "list"]), &backend).unwrap();

        // `project new` is left out: it reads the author from this
        // computer's real settings.
        let file = commands::test_support::TempProjectFile::new(&Default::default());
        run(
            parse(&["project", "info", "--project", file.path.to_str().unwrap()]),
            &backend,
        )
        .unwrap();
        run(
            parse(&[
                "project",
                "validate",
                "--project",
                file.path.to_str().unwrap(),
            ]),
            &backend,
        )
        .unwrap();
    }
}
