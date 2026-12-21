//! # script
//!
//! A `SCRIPT` entry: a script run on the files the entries before it wrote,
//! called with `--input <output folder> --output <output folder>/<output>`.
//! - `INTERNAL`: Python code from the project, run by the app itself
//!   (see `exports::internal_script`) - sandboxed, so it needs no OK; only `--no-scripts`
//!   skips it.
//! - `PYTHON` / `R`: the project's file run by its interpreter, in the
//!   project's folder, nothing else passed (no environment variables).
//!   Only with the user's OK for this script's content, or for all
//!   (`--allow-scripts`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-24
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::Output;
use crate::exports::naming;
use crate::exports::script_hash;
use crate::exports::types::{EntryReport, EntryStatus, ExportRun, ScriptPermission};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::export_settings::{ScriptExport, ScriptRunner};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// At most this much of a script's output is kept (its end).
pub(crate) const LOG_LIMIT: usize = 64 * 1024;

/// Runs the script at `index` of the export's entries.
pub(super) fn run(
    run: &ExportRun,
    script: &ScriptExport,
    index: usize,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let folder = naming::with_prefix(&run.export, &naming::script_output_at(&run.export, index));
    if script.runner == ScriptRunner::Internal {
        if matches!(run.scripts, ScriptPermission::Skip) {
            report.status = EntryStatus::Skipped("scripts are off for this run".into());
            return Ok(());
        }
        return crate::exports::internal_script::run(
            run,
            &script.code,
            &folder,
            output,
            report,
            cancel,
        );
    }
    run_file(run, script, &folder, output, report, cancel)
}

/// A `PYTHON` or `R` file, by its interpreter.
fn run_file(
    run: &ExportRun,
    script: &ScriptExport,
    folder: &str,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let file = run.project_dir.join(script.file.trim().replace('\\', "/"));
    let content = std::fs::read(&file).map_err(|e| {
        InternalErrors::Io(format!("Could not read the script {}: {e}", file.display()))
    })?;
    let hash = script_hash(&content);
    let allowed = match &run.scripts {
        ScriptPermission::All => true,
        ScriptPermission::Trusted(trust) => trust.allows(&file, &hash),
        ScriptPermission::Skip => {
            report.status = EntryStatus::Skipped("scripts are off for this run".into());
            return Ok(());
        }
        ScriptPermission::Refused(why) => {
            report.status = EntryStatus::Skipped(why.clone());
            return Ok(());
        }
    };
    if !allowed {
        // The app and the command line each say what to do about it.
        report.status = EntryStatus::Skipped(crate::exports::NOT_ALLOWED.into());
        report.notes.push(format!("script hash {hash}"));
        return Ok(());
    }

    let out_dir = output.path(Path::new(folder));
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| InternalErrors::Io(format!("Could not create {}: {e}", out_dir.display())))?;
    let interpreter = interpreter(run, script.runner);
    let mut child = Command::new(&interpreter)
        .arg(&file)
        .arg("--input")
        .arg(output.path(Path::new("")))
        .arg("--output")
        .arg(&out_dir)
        .current_dir(&run.project_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            InternalErrors::Io(format!(
                "Could not start {} - is it installed? Its path can be set in the settings ({e})",
                interpreter.display()
            ))
        })?;

    // Both streams read meanwhile, so a chatty script never blocks on a
    // full pipe.
    let read = |stream: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_end(&mut text);
            }
            text
        })
    };
    let stdout = read(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let stderr = read(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(InternalErrors::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                return Err(InternalErrors::Io(format!(
                    "Could not wait for {}: {e}",
                    interpreter.display()
                )));
            }
        }
    };
    let mut log = stdout.join().unwrap_or_default();
    log.extend(stderr.join().unwrap_or_default());
    report.log = tail(&String::from_utf8_lossy(&log), LOG_LIMIT);

    report.files = written_files(&out_dir, output);
    if !status.success() {
        report.status = EntryStatus::Failed(match status.code() {
            Some(code) => format!("{} stopped with exit code {code}", script.file),
            None => format!("{} was stopped", script.file),
        });
    }
    Ok(())
}

/// The files below `out_dir`, relative to the export's output folder.
pub(crate) fn written_files(out_dir: &Path, output: &Output) -> Vec<PathBuf> {
    files_below(out_dir)
        .into_iter()
        .filter_map(|path| {
            path.strip_prefix(output.path(Path::new("")))
                .ok()
                .map(Path::to_path_buf)
        })
        .collect()
}

/// The interpreter of a file runner: the set one, else its usual name on
/// the `PATH`.
fn interpreter(run: &ExportRun, runner: ScriptRunner) -> PathBuf {
    let (set, name) = match runner {
        ScriptRunner::R | ScriptRunner::Internal => (&run.interpreters.r, "Rscript"),
        ScriptRunner::Python => (
            &run.interpreters.python,
            if cfg!(windows) { "python" } else { "python3" },
        ),
    };
    set.clone().unwrap_or_else(|| PathBuf::from(name))
}

/// The last `limit` bytes of `text` (at a character boundary).
pub(crate) fn tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &text[start..])
}

fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last bytes, from a character boundary, marked as cut.
    #[test]
    fn the_tail_of_a_text_starts_at_a_character() {
        assert_eq!(tail("short", 10), "short");
        assert_eq!(tail("abcdef", 3), "…def");
        // 'é' is two bytes: a cut inside it starts after it.
        assert_eq!(tail("aéb", 2), "…b");
    }

    #[test]
    fn every_file_below_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("x/y")).unwrap();
        std::fs::write(dir.path().join("x/y/b.csv"), "").unwrap();
        std::fs::write(dir.path().join("a.csv"), "").unwrap();
        assert_eq!(
            files_below(dir.path()),
            [dir.path().join("a.csv"), dir.path().join("x/y/b.csv")]
        );
        assert!(files_below(&dir.path().join("none")).is_empty());
    }
}
