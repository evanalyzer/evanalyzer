//! # script
//!
//! `evanalyzer cli script check <file.py> [--pipeline]`: the static check
//! of a script - every problem with its line and column, nothing run.
//! An export script by default, a Script step's with `--pipeline`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::args::ScriptCheckArgs;
use evanalyzer_app::backend::Backend;
use evanalyzer_cfg::core_types::InternalErrors;

pub fn run_check(args: ScriptCheckArgs, backend: &dyn Backend) -> Result<(), InternalErrors> {
    let bytes = backend.files().read_file(&args.file)?;
    let source = String::from_utf8(bytes).map_err(|_| {
        InternalErrors::InvalidArgument(format!("{} is not UTF-8 text", args.file.display()))
    })?;
    let report = check_report(&source, args.pipeline);
    print!("{report}");
    if report.starts_with("No problems") {
        Ok(())
    } else {
        Err(InternalErrors::InvalidArgument(format!(
            "{} can't run - see the problems above",
            args.file.display()
        )))
    }
}

/// One line per problem, `line:column: message` (1-based), or that there
/// are none.
fn check_report(source: &str, pipeline: bool) -> String {
    let problems = if pipeline {
        evanalyzer_app::modules::script_problems(source)
    } else {
        evanalyzer_app::exports::internal_script::editor_problems(source)
    };
    if problems.is_empty() {
        return format!(
            "No problems - it runs as {}.\n",
            if pipeline {
                "a Script step's script"
            } else {
                "an export script"
            }
        );
    }
    let mut out = String::new();
    for p in &problems {
        let line_start = source[..p.start.min(source.len())]
            .rfind('\n')
            .map_or(0, |n| n + 1);
        let column = source[line_start..p.start.min(source.len())]
            .chars()
            .count()
            + 1;
        let kind = if p.unsupported {
            "not supported in the app"
        } else {
            "error"
        };
        out.push_str(&format!("{}:{column}: {kind}: {}\n", p.line, p.message));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::check_report;

    #[test]
    fn a_report_names_line_and_column_or_says_it_is_fine() {
        assert_eq!(
            check_report("import pandas as pd\nprint(pd.read_csv('a.csv'))\n", false),
            "No problems - it runs as an export script.\n"
        );
        let report = check_report("x = 1\nimport numpy\n", false);
        assert!(report.starts_with("2:8: "), "{report}");
        assert!(report.contains("numpy"), "{report}");
        // pandas is no pipeline module.
        assert!(!check_report("import pandas\n", true).starts_with("No problems"));
        assert!(
            check_report("import evanalyzer as eva\nimport math\n", true)
                .starts_with("No problems")
        );
    }

    fn check(file: &std::path::Path, pipeline: bool) -> Result<(), super::InternalErrors> {
        super::run_check(
            crate::args::ScriptCheckArgs {
                file: file.to_path_buf(),
                pipeline,
            },
            &evanalyzer_app::backend::local::LocalBackend::default(),
        )
    }

    #[test]
    fn a_script_file_passes_or_fails_its_check() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("plot.py");
        std::fs::write(&good, "import pandas as pd\nprint(pd.read_csv('a.csv'))\n").unwrap();
        check(&good, false).unwrap();

        let step = dir.path().join("step.py");
        std::fs::write(&step, "import evanalyzer as eva\n").unwrap();
        check(&step, true).unwrap();
        // pandas is no pipeline module: as a Script step's script it fails.
        let err = check(&good, true).unwrap_err().to_string();
        assert!(err.contains("plot.py"), "{err}");
        assert!(err.contains("can't run"), "{err}");
    }

    #[test]
    fn a_script_that_is_no_text_or_missing_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("binary.py");
        std::fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let err = check(&binary, false).unwrap_err().to_string();
        assert!(err.contains("is not UTF-8 text"), "{err}");

        assert!(check(&dir.path().join("missing.py"), false).is_err());
    }
}
