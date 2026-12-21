//! # internal_script
//!
//! An `INTERNAL` export script: Python code from the project run by the
//! app's own interpreter (`evanalyzer_script`) with the standard library,
//! pandas and matplotlib subsets. It gets the same call as a file script -
//! `sys.argv` is `[<output>.py, --input, <output folder>, --output,
//! <output folder>/<output>]` and `__name__` is `"__main__"` - so the
//! code runs unchanged in real Python.
//!
//! Sandboxed, which is why it runs without the user's OK: it reads
//! only below `--input` (the export's output folder, with what the entries
//! before it wrote) and writes only below `--output`; no network, no
//! processes, no environment. Relative paths are relative to the project
//! folder, as for a file script. No operation cap (Q4): only cancelling
//! ends a long run. It may take the memory the computer has left, not more:
//! the script ends with an error then, not the app.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::exports::local::Output;
use crate::exports::local::script::{LOG_LIMIT, tail, written_files};
use crate::exports::types::{EntryReport, EntryStatus, ExportRun};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_core::memory::SystemRam;
use evanalyzer_script::{
    ExcKind, FatalKind, FileKind, Host, Limits, Modules, NativeError, RunOptions, ScriptErrorKind,
    StdlibOptions, Value, compile, register_matplotlib, register_pandas, register_scipy,
    register_stdlib,
};
use std::any::Any;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Runs `code` writing into the folder `folder` of the export's output.
pub(crate) fn run(
    run: &ExportRun,
    code: &str,
    folder: &str,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let input = output.path(Path::new(""));
    let out_dir = output.path(Path::new(folder));
    let done = execute(
        &run.project_dir,
        code,
        folder,
        &input,
        &out_dir,
        cancel,
        false,
    )?;
    report.files = written_files(&out_dir, output);
    match done.outcome {
        Outcome::Done => {}
        Outcome::Cancelled => return Err(InternalErrors::Cancelled),
        Outcome::Failed(why) => report.status = EntryStatus::Failed(why),
    }
    report.log = tail(&done.log, LOG_LIMIT);
    Ok(())
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// To its end (or `sys.exit(0)`).
    Done,
    Cancelled,
    /// Why: "line 4: KeyError: 'area'", or the check's problems.
    Failed(String),
}

/// A run of an internal script: what it printed, how it ended, its
/// top-level variables (only when asked for).
pub struct Executed {
    pub log: String,
    pub outcome: Outcome,
    pub variables: Vec<TestVariable>,
}

/// A top-level name after a test run.
#[derive(Debug, Clone, PartialEq)]
pub struct TestVariable {
    pub name: String,
    pub type_name: String,
    /// One line: the value, or a table's size.
    pub value: String,
    /// The value in full (a table's first rows), at most [`DETAIL_LINES`].
    pub detail: String,
}

/// How much of a variable's value a test run keeps.
const DETAIL_LINES: usize = 40;

/// Runs `code` with `--input input --output out_dir` (made first), in
/// `cwd`; with `variables` its top-level names come back too.
pub fn execute(
    cwd: &Path,
    code: &str,
    folder: &str,
    input: &Path,
    out_dir: &Path,
    cancel: &AtomicBool,
    variables: bool,
) -> Result<Executed, InternalErrors> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| InternalErrors::Io(format!("Could not create {}: {e}", out_dir.display())))?;
    let argv = vec![
        format!("{folder}.py"),
        "--input".to_string(),
        input.to_string_lossy().into_owned(),
        "--output".to_string(),
        out_dir.to_string_lossy().into_owned(),
    ];
    let modules = modules(argv);
    let program = match compile(code, &modules) {
        Ok(p) => p,
        Err(problems) => {
            let text: Vec<String> = problems.iter().map(ToString::to_string).collect();
            return Ok(Executed {
                log: String::new(),
                outcome: Outcome::Failed(format!("the script has problems: {}", text.join("; "))),
                variables: Vec::new(),
            });
        }
    };
    let mut host = ExportHost::new(cwd, input, out_dir, cancel);
    let options = RunOptions {
        report_globals: variables,
        ..options()
    };
    let result = program.run(&mut host, &modules, &options);
    let mut log = std::mem::take(&mut host.log);
    let outcome = match result {
        Ok(()) => Outcome::Done,
        // `sys.exit(0)` / `sys.exit()` end it as in Python: fine.
        Err(e) if e.kind == ScriptErrorKind::Fatal(FatalKind::Exit(0)) => Outcome::Done,
        Err(_) if cancel.load(Ordering::Relaxed) => Outcome::Cancelled,
        Err(e) => {
            log.push_str(&format!("{e}\n"));
            Outcome::Failed(e.to_string())
        }
    };
    let variables = std::mem::take(&mut host.globals)
        .into_iter()
        .map(|(name, v)| test_variable(&name, &v))
        .collect();
    Ok(Executed {
        log,
        outcome,
        variables,
    })
}

fn test_variable(name: &str, v: &Value) -> TestVariable {
    let full = evanalyzer_script::repr(v);
    let lines: Vec<&str> = full.lines().collect();
    let value = match v {
        // A table: its size, the rows go to the detail.
        Value::Object(o) if lines.len() > 1 => match o.len() {
            Some(n) => format!("{n} {}", if n == 1 { "row" } else { "rows" }),
            None => format!("{} lines", lines.len()),
        },
        _ => {
            let one = lines.join(" ");
            if one.chars().count() > 200 {
                format!("{}…", one.chars().take(200).collect::<String>())
            } else {
                one
            }
        }
    };
    let mut detail: Vec<&str> = lines.iter().take(DETAIL_LINES).copied().collect();
    if lines.len() > DETAIL_LINES {
        detail.push("…");
    }
    TestVariable {
        name: name.to_string(),
        type_name: v.type_name().to_string(),
        value,
        detail: detail.join("\n"),
    }
}

thread_local! {
    /// The modules for checking and listing (no `sys.argv`), built on this
    /// thread's first check.
    static CHECK_MODULES: Modules = modules(Vec::new());
}

/// The problems the check finds in `code` before running it, each with
/// its line: "line 3: ...". Empty: it can run.
pub fn problems(code: &str) -> Vec<String> {
    CHECK_MODULES.with(|m| {
        evanalyzer_script::check(code, m)
            .iter()
            .map(ToString::to_string)
            .collect()
    })
}

/// [`problems`] placed for the code editor.
pub fn editor_problems(code: &str) -> Vec<crate::modules::ScriptProblem> {
    CHECK_MODULES.with(|m| crate::modules::script_problems_with(code, m))
}

/// The modules of the editor's function table and their sections, in the
/// table's order.
pub const SECTIONS: &[(&str, &str)] = &[
    ("pathlib", "Read & write"),
    ("argparse", "Read & write"),
    ("csv", "Read & write"),
    ("json", "Read & write"),
    ("os.path", "Read & write"),
    ("os", "Read & write"),
    ("pandas", "Tables"),
    ("matplotlib.pyplot", "Plots"),
    ("math", "Math"),
    ("statistics", "Statistics"),
    ("scipy.stats", "Statistics"),
    ("re", "Text"),
    ("sys", "Python"),
    ("warnings", "Python"),
];

/// Every function an export script can call, by [`SECTIONS`].
pub fn functions() -> Vec<crate::modules::ScriptFunctionDoc> {
    let sections: Vec<(&str, Option<&str>)> =
        SECTIONS.iter().map(|(m, s)| (*m, Some(*s))).collect();
    CHECK_MODULES.with(|m| crate::modules::module_functions(m, &sections))
}

/// What an export script can import.
pub fn modules(argv: Vec<String>) -> Modules {
    let mut m = Modules::new();
    register_stdlib(&mut m, &StdlibOptions { argv });
    register_pandas(&mut m);
    register_matplotlib(&mut m);
    register_scipy(&mut m);
    m
}

/// What a script creates before the computer's memory is looked at again.
const MEMORY_STEP: usize = 256 << 20;

/// No operation cap (Q4), larger texts and lists than a pipeline script
/// (a table of a whole experiment); the script is the program.
pub fn options() -> RunOptions {
    RunOptions {
        limits: Limits {
            max_memory: Some(MEMORY_STEP),
            memory_from_host: true,
            ..Limits::unlimited_operations()
        },
        dunder_name: Some("__main__".into()),
        ..RunOptions::default()
    }
}

/// The sandbox: files below `input` readable, below `output` writable.
pub(crate) struct ExportHost<'a> {
    cwd: PathBuf,
    input: PathBuf,
    output: PathBuf,
    cancel: &'a AtomicBool,
    /// Printed text and warnings, in order.
    pub log: String,
    /// The top-level names at the end (`RunOptions::report_globals`).
    globals: Vec<(Rc<str>, Value)>,
    /// What `as_any_mut` hands out: nothing downcasts this host, and it
    /// borrows the cancel flag, so it can't be `Any` itself.
    no_downcast: (),
}

impl<'a> ExportHost<'a> {
    pub(crate) fn new(cwd: &Path, input: &Path, output: &Path, cancel: &'a AtomicBool) -> Self {
        ExportHost {
            cwd: cwd.to_path_buf(),
            input: real(input),
            output: real(output),
            cancel,
            log: String::new(),
            globals: Vec::new(),
            no_downcast: (),
        }
    }

    /// `path` as the script means it (relative to the project folder),
    /// with `.` and `..` resolved and symbolic links followed as far as it
    /// exists; an error unless it lies below `root`.
    fn inside(&self, path: &str, root: &Path, what: &str) -> Result<PathBuf, NativeError> {
        let joined = self.cwd.join(path);
        let resolved = real(&lexical(&joined));
        if resolved.starts_with(root) {
            Ok(resolved)
        } else {
            Err(NativeError::new(
                ExcKind::PermissionError,
                format!(
                    "an export script {what} only below its --{}: '{path}'",
                    if what == "writes" { "output" } else { "input" }
                ),
            ))
        }
    }

    fn readable(&self, path: &str) -> Result<PathBuf, NativeError> {
        self.inside(path, &self.input, "reads")
    }

    fn writable(&self, path: &str) -> Result<PathBuf, NativeError> {
        self.inside(path, &self.output, "writes")
    }
}

/// Adds `text` to a script's `log`. Of a script that prints without end only
/// the last part is kept (the app shows less than that).
pub(crate) fn add_to_log(log: &mut String, text: &str) {
    const MAX_LOG: usize = 4 << 20;
    log.push_str(text);
    if log.len() > MAX_LOG {
        let mut from = log.len() - MAX_LOG / 2;
        while !log.is_char_boundary(from) {
            from += 1;
        }
        log.replace_range(..from, "...\n");
    }
}

/// `Host::more_memory` of the app's scripts: as long as the computer has
/// memory left.
pub(crate) fn more_memory(created: usize) -> Option<usize> {
    let ram = SystemRam::now();
    // The rest of the app and the system go on. (0: unknown.)
    let reserve = (ram.total / 10).min(1 << 30);
    (ram.total == 0 || ram.available > reserve + MEMORY_STEP as u64)
        .then(|| created.saturating_add(MEMORY_STEP))
}

/// `path` without `.` and with `..` taken back (no file system access).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` with its symbolic links followed: the longest part that exists
/// canonicalized, the rest appended as it is.
fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut base = path.to_path_buf();
    loop {
        if let Ok(c) = std::fs::canonicalize(&base) {
            let mut out = c;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                base = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// An I/O error as Python names it.
pub(crate) fn os_error(e: std::io::Error, path: &str) -> NativeError {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => NativeError::new(
            ExcKind::FileNotFoundError,
            format!("[Errno 2] No such file or directory: '{path}'"),
        ),
        PermissionDenied => NativeError::new(
            ExcKind::PermissionError,
            format!("[Errno 13] Permission denied: '{path}'"),
        ),
        _ => NativeError::new(ExcKind::OSError, format!("{e}: '{path}'")),
    }
}

impl Host for ExportHost<'_> {
    fn print(&mut self, text: &str, _line: u32) {
        add_to_log(&mut self.log, text);
    }

    fn more_memory(&mut self, created: usize) -> Option<usize> {
        more_memory(created)
    }

    fn cancelled(&mut self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn warn(&mut self, text: &str, line: u32) {
        add_to_log(
            &mut self.log,
            &format!("line {line}: UserWarning: {text}\n"),
        );
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        let p = self.readable(path)?;
        std::fs::read(p).map_err(|e| os_error(e, path))
    }

    fn open_file<'b>(&'b mut self, path: &str) -> Result<Box<dyn std::io::Read + 'b>, NativeError> {
        let p = self.readable(path)?;
        let file = std::fs::File::open(p).map_err(|e| os_error(e, path))?;
        Ok(Box::new(file))
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), NativeError> {
        let p = self.writable(path)?;
        std::fs::write(p, data).map_err(|e| os_error(e, path))
    }

    fn render_png(
        &mut self,
        svg: &str,
        width: u32,
        height: u32,
        dpi: f64,
    ) -> Result<Vec<u8>, NativeError> {
        crate::charts::export::plot_png(svg, width, height, dpi).map_err(NativeError::runtime_error)
    }

    fn file_kind(&mut self, path: &str) -> Option<FileKind> {
        let p = self.readable(path).ok()?;
        let meta = std::fs::metadata(p).ok()?;
        Some(if meta.is_dir() {
            FileKind::Dir
        } else {
            FileKind::File
        })
    }

    fn list_dir(&mut self, path: &str) -> Result<Vec<String>, NativeError> {
        let p = self.readable(path)?;
        let mut names: Vec<String> = std::fs::read_dir(p)
            .map_err(|e| os_error(e, path))?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Ok(names)
    }

    fn make_dir(&mut self, path: &str) -> Result<(), NativeError> {
        let p = self.writable(path)?;
        std::fs::create_dir_all(p).map_err(|e| os_error(e, path))
    }

    fn finished(&mut self, globals: Vec<(Rc<str>, Value)>) {
        self.globals = globals;
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.no_downcast
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `code` with `dir/in` as `--input`, `dir/out` as `--output`,
    /// `dir` as the working folder.
    fn run_in(dir: &Path, code: &str, cancel: bool) -> Executed {
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        let cancel = AtomicBool::new(cancel);
        execute(dir, code, "out", &input, &dir.join("out"), &cancel, true).unwrap()
    }

    /// Folders and files below its folders: made, listed, checked and read;
    /// a warning goes to the log with its line.
    #[test]
    fn a_script_uses_folders_and_files_below_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("in/sub")).unwrap();
        std::fs::write(dir.path().join("in/b.txt"), "hello").unwrap();
        std::fs::write(dir.path().join("in/a.txt"), "x").unwrap();
        std::fs::write(dir.path().join("in/t.csv"), "a\n1\n2\n").unwrap();
        let done = run_in(
            dir.path(),
            r#"
import os
import warnings
from pathlib import Path
print(os.listdir("in"))
print(os.path.isdir("in/sub"), os.path.isfile("in/b.txt"), os.path.exists("in/none"))
print(Path("in/b.txt").read_text())
import pandas as pd
print(len(pd.read_csv("in/t.csv")))
os.makedirs("./out/./deep/er", exist_ok=True)
Path("out/deep/er/x.txt").write_text("y")
warnings.warn("careful")
"#,
            false,
        );
        assert_eq!(done.outcome, Outcome::Done, "{}", done.log);
        let lines: Vec<&str> = done.log.lines().collect();
        assert_eq!(lines[0], "['a.txt', 'b.txt', 'sub', 't.csv']");
        assert_eq!(lines[1], "True True False");
        assert_eq!(lines[2], "hello");
        assert_eq!(lines[3], "2");
        assert!(
            done.log.contains("line 12: UserWarning: careful"),
            "{}",
            done.log
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("out/deep/er/x.txt")).unwrap(),
            "y"
        );
    }

    /// Listing or making a folder outside its folders is refused.
    #[test]
    fn folders_outside_the_sandbox_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let done = run_in(dir.path(), "import os\nos.makedirs('in/x')", false);
        let Outcome::Failed(why) = done.outcome else {
            panic!("{:?}", done.outcome)
        };
        assert!(why.contains("writes only below its --output"), "{why}");
        assert!(!dir.path().join("in/x").exists());

        let done = run_in(dir.path(), "import os\nprint(os.listdir('.'))", false);
        let Outcome::Failed(why) = done.outcome else {
            panic!("{:?}", done.outcome)
        };
        assert!(why.contains("reads only below its --input"), "{why}");
        // Not there: as Python says it.
        let done = run_in(dir.path(), "import os\nos.listdir('in/none')", false);
        let Outcome::Failed(why) = done.outcome else {
            panic!("{:?}", done.outcome)
        };
        assert!(why.contains("[Errno 2]"), "{why}");
    }

    /// Code that doesn't compile fails with its problems, nothing run.
    #[test]
    fn code_with_problems_fails_before_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let done = run_in(dir.path(), "print(\n", false);
        let Outcome::Failed(why) = done.outcome else {
            panic!("{:?}", done.outcome)
        };
        assert!(why.starts_with("the script has problems: "), "{why}");
        assert!(done.log.is_empty());
        assert!(done.variables.is_empty());
    }

    /// Cancelled: the run ends as cancelled, not failed.
    #[test]
    fn a_cancelled_run_ends_as_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let done = run_in(dir.path(), "while True:\n    pass", true);
        assert_eq!(done.outcome, Outcome::Cancelled);
    }

    /// The variables after a test run: a table by its size, a long value
    /// cut to one line, the detail at most `DETAIL_LINES` lines.
    #[test]
    fn variables_show_a_tables_size_and_cut_long_values() {
        let dir = tempfile::tempdir().unwrap();
        let done = run_in(
            dir.path(),
            r#"
import pandas as pd
table = pd.DataFrame({"a": list(range(100))})
one = pd.DataFrame({"a": [1]})
text = "x" * 500
n = 3
"#,
            false,
        );
        assert_eq!(done.outcome, Outcome::Done, "{}", done.log);
        let var = |name: &str| {
            done.variables
                .iter()
                .find(|v| v.name == name)
                .unwrap_or_else(|| panic!("{name} in {:?}", done.variables))
        };
        assert_eq!(var("table").value, "100 rows");
        assert!(var("table").detail.lines().count() <= DETAIL_LINES + 1);
        assert_eq!(var("one").value, "1 row");
        let text = &var("text").value;
        assert!(text.ends_with('…'), "{text}");
        assert_eq!(text.chars().count(), 201);
        assert_eq!(var("n").value, "3");
        assert_eq!(var("n").type_name, "int");
    }

    #[test]
    fn paths_are_resolved_without_the_file_system_where_nothing_exists() {
        assert_eq!(lexical(Path::new("a/./b/../c")), PathBuf::from("a/c"));
        let nowhere = Path::new("no-such-folder-here/x/y");
        assert_eq!(real(nowhere), nowhere);
    }

    #[test]
    fn io_errors_are_named_as_python_names_them() {
        use std::io::{Error, ErrorKind};
        let e = os_error(Error::from(ErrorKind::NotFound), "a.csv");
        assert_eq!(e.kind, ExcKind::FileNotFoundError);
        assert_eq!(e.message, "[Errno 2] No such file or directory: 'a.csv'");
        let e = os_error(Error::from(ErrorKind::PermissionDenied), "a.csv");
        assert_eq!(e.kind, ExcKind::PermissionError);
        assert_eq!(e.message, "[Errno 13] Permission denied: 'a.csv'");
        let e = os_error(Error::other("broken"), "a.csv");
        assert_eq!(e.kind, ExcKind::OSError);
        assert_eq!(e.message, "broken: 'a.csv'");
    }
}
