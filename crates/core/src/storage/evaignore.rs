//! # evaignore
//!
//! Marks a folder EVAnalyzer writes into (results, exports) with a
//! `.evaignore` file, so the image scan never adds what it wrote - e.g. the
//! PNGs of a chart export inside the image folder.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-30
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::IGNORE_FILE_NAME;
use std::path::Path;

/// What EVAnalyzer writes into a `.evaignore` file - only comments.
const CONTENT: &str = "# Written by EVAnalyzer: EVAnalyzer wrote this folder.\n\
# The image scan leaves out this folder and all its subfolders.\n\
# Delete this file to scan it again.\n";

/// Writes a `.evaignore` file into `dir` (an existing folder) unless one is
/// there. A failure is only logged: the results or exports are written all
/// the same, the scan may then list their images.
pub fn mark_folder_ignored(dir: &Path) {
    let file = dir.join(IGNORE_FILE_NAME);
    if file.exists() {
        return;
    }
    if let Err(e) = std::fs::write(&file, CONTENT) {
        log::warn!("Could not write {}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_file_once_and_keeps_a_users_file() {
        let dir = tempfile::tempdir().unwrap();
        mark_folder_ignored(dir.path());
        let file = dir.path().join(IGNORE_FILE_NAME);
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.lines().all(|line| line.starts_with('#')));

        std::fs::write(&file, "# mine\n").unwrap();
        mark_folder_ignored(dir.path());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# mine\n");
    }

    #[test]
    fn a_missing_folder_is_no_error() {
        mark_folder_ignored(Path::new("/definitely/does/not/exist/anywhere"));
    }
}
