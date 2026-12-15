//! # project_files
//!
//! The user's own files a Script chart may read beside its table, e.g. a
//! `layout.csv` with the treatment per well: those below the project
//! folder, read only. Paths start at that folder. Nothing outside it is
//! reached, not over `..` and not over a symbolic link. With a server the
//! project folder is there: the server follows links only inside the
//! folders it gives its users.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::backend::Backend;
use crate::exports::internal_script::os_error;
use crate::files::{FileSystem, LocalFileSystem};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_script::{ExcKind, FileKind, NativeError};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

/// The files below a project's folder.
pub struct ProjectFiles<'a> {
    /// `None`: the project isn't saved yet.
    folder: Option<PathBuf>,
    files: Files<'a>,
}

enum Files<'a> {
    /// On this computer, confined to the project folder.
    Here(LocalFileSystem),
    Server(&'a dyn FileSystem),
}

impl<'a> ProjectFiles<'a> {
    /// The files beside `project_file` (`None`: not saved yet), which is
    /// where `backend` is.
    pub fn of(backend: &'a dyn Backend, project_file: Option<&Path>) -> Self {
        if backend.is_remote() {
            return Self {
                folder: project_file.and_then(Path::parent).map(Path::to_path_buf),
                files: Files::Server(backend.files()),
            };
        }
        Self::here(project_file)
    }

    fn here(project_file: Option<&Path>) -> Self {
        let confined = project_file
            .and_then(|file| std::path::absolute(file).ok())
            .and_then(|file| file.parent().map(Path::to_path_buf))
            .and_then(|folder| {
                let files = LocalFileSystem::restricted_to(std::slice::from_ref(&folder)).ok()?;
                Some((folder, files))
            });
        match confined {
            Some((folder, files)) => Self {
                folder: Some(folder),
                files: Files::Here(files),
            },
            None => Self {
                folder: None,
                files: Files::Here(LocalFileSystem::default()),
            },
        }
    }

    /// Where the script's paths start.
    pub(super) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The file a script means with `path`.
    fn find(&self, path: &str) -> Result<PathBuf, NativeError> {
        let refused = |why| NativeError::new(ExcKind::PermissionError, format!("{why}: '{path}'"));
        let Some(folder) = &self.folder else {
            return Err(refused(
                "a chart's script reads files of the project folder - save the project first",
            ));
        };
        let found = match &self.files {
            Files::Here(files) => files.check(&folder.join(path)).ok(),
            Files::Server(_) => below(folder, path).map(|name| folder.join(name)),
        };
        found.ok_or_else(|| refused("a chart's script reads only files below the project folder"))
    }

    /// The name of `path` below the project folder, `/` between folders.
    pub(super) fn name(&self, path: &str) -> Option<String> {
        below(self.folder.as_deref()?, path)
    }

    pub(super) fn open(&self, path: &str) -> Result<Box<dyn Read + 'static>, NativeError> {
        let found = self.find(path)?;
        match &self.files {
            Files::Here(_) => match std::fs::File::open(found) {
                Ok(file) => Ok(Box::new(file)),
                Err(e) => Err(os_error(e, path)),
            },
            Files::Server(files) => match files.read_file(&found) {
                Ok(bytes) => Ok(Box::new(Cursor::new(bytes))),
                Err(_) if matches!(files.stat(&found), Ok(None)) => {
                    Err(os_error(std::io::ErrorKind::NotFound.into(), path))
                }
                Err(e) => Err(failed(&e)),
            },
        }
    }

    /// The bytes of the file `path`.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, NativeError> {
        let mut bytes = Vec::new();
        self.open(path)?
            .read_to_end(&mut bytes)
            .map_err(|e| os_error(e, path))?;
        Ok(bytes)
    }

    pub(super) fn kind(&self, path: &str) -> Option<FileKind> {
        let found = self.find(path).ok()?;
        let entry = self.system().stat(&found).ok()??;
        Some(if entry.is_dir {
            FileKind::Dir
        } else {
            FileKind::File
        })
    }

    /// The names in the folder `path`, sorted.
    pub(super) fn list(&self, path: &str) -> Result<Vec<String>, NativeError> {
        let found = self.find(path)?;
        if self.kind(path).is_none() {
            return Err(os_error(std::io::ErrorKind::NotFound.into(), path));
        }
        let entries = self.system().list_dir(&found).map_err(|e| failed(&e))?;
        let mut names: Vec<String> = entries.into_iter().map(|entry| entry.name).collect();
        names.sort();
        Ok(names)
    }

    fn system(&self) -> &dyn FileSystem {
        match &self.files {
            Files::Here(files) => files,
            Files::Server(files) => *files,
        }
    }
}

fn failed(e: &InternalErrors) -> NativeError {
    NativeError::new(ExcKind::OSError, e.to_string())
}

/// `path` without `.` and `..`, from `folder` on; `None`: it leads out of
/// it. By the letters alone: the folder may be on a server, also of another
/// system, so both `/` and `\` part folders.
fn below(folder: &Path, path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let folder = folder.to_string_lossy().replace('\\', "/");
    let inside = path
        .strip_prefix(folder.trim_end_matches('/'))
        .and_then(|rest| rest.strip_prefix('/'));
    let relative = match inside {
        Some(rest) => rest,
        None if path.starts_with('/') || path.as_bytes().get(1) == Some(&b':') => return None,
        None => &path,
    };
    let mut parts = Vec::new();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
impl ProjectFiles<'static> {
    pub(super) fn beside(project_file: Option<&Path>) -> Self {
        Self::here(project_file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_taken_from_the_project_folder_and_never_leads_out() {
        for (folder, path, want) in [
            ("/p", "layout.csv", Some("layout.csv")),
            ("/p", "./data/../layout.csv", Some("layout.csv")),
            ("/p", "data\\a.csv", Some("data/a.csv")),
            ("/p", "/p/data/a.csv", Some("data/a.csv")),
            ("/p", ".", Some("")),
            ("C:\\p", "C:/p/a.csv", Some("a.csv")),
            ("/p", "../q/a.csv", None),
            ("/p", "data/../../a.csv", None),
            ("/p", "..\\a.csv", None),
            ("/p", "/p/../a.csv", None),
            ("/p", "/pq/a.csv", None),
            ("/p", "/etc/passwd", None),
            ("C:\\p", "D:\\a.csv", None),
        ] {
            assert_eq!(below(Path::new(folder), path).as_deref(), want, "{path}");
        }
    }

    /// The same files through a server as here.
    #[test]
    fn files_are_read_here_and_from_a_server() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join("data")).unwrap();
        std::fs::write(project.join("data/a.csv"), "a\n1\n").unwrap();
        std::fs::write(dir.path().join("secret.csv"), "s\n").unwrap();
        let server = LocalFileSystem::default();
        let here = ProjectFiles::beside(Some(&project.join("p.evaproj")));
        let there = ProjectFiles {
            folder: Some(project.clone()),
            files: Files::Server(&server),
        };
        for files in [&here, &there] {
            assert_eq!(files.read("data/a.csv").unwrap(), b"a\n1\n");
            assert_eq!(files.kind("data"), Some(FileKind::Dir));
            assert_eq!(files.kind("data/a.csv"), Some(FileKind::File));
            assert_eq!(files.kind("b.csv"), None);
            assert_eq!(files.kind("../secret.csv"), None);
            assert_eq!(files.list(".").unwrap(), ["data"]);
            for missing in [files.read("b.csv").err(), files.list("b").err()] {
                assert_eq!(missing.unwrap().kind, ExcKind::FileNotFoundError);
            }
            let outside = dir.path().join("secret.csv");
            for path in ["../secret.csv", outside.to_str().unwrap()] {
                let error = files.read(path).unwrap_err();
                assert_eq!(error.kind, ExcKind::PermissionError, "{path}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_folder_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(dir.path().join("secret.csv"), "s\n").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.csv"), project.join("a.csv")).unwrap();
        let files = ProjectFiles::beside(Some(&project.join("p.evaproj")));
        assert_eq!(
            files.read("a.csv").unwrap_err().kind,
            ExcKind::PermissionError
        );
        assert!(files.list(".").unwrap().is_empty());
    }

    #[test]
    fn without_a_saved_project_there_are_no_files() {
        let error = ProjectFiles::beside(None).read("a.csv").unwrap_err();
        assert!(
            error.message.contains("save the project first"),
            "{error:?}"
        );
    }
}
