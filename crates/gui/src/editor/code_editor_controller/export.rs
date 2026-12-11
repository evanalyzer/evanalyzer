//! # export
//!
//! *Save as .py* in the code editor (R12): a pipeline script as a Python
//! file with a run block at its end (R45), so it runs in real Python once
//! the `evanalyzer` bindings exist. In the app the block never runs
//! (`__name__` isn't `"__main__"` there) and the code above it is unchanged.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// The file's name for a step called `title`: lower case, words joined by
/// `_`, `script` when nothing is left.
pub(super) fn file_name(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "script.py".to_string()
    } else {
        format!("{}.py", words.join("_"))
    }
}

/// `source` with the run block appended (once).
pub(super) fn python_file(source: &str) -> String {
    let mut out = source.trim_end().to_string();
    if out.contains("run_script_main(") {
        out.push('\n');
        return out;
    }
    // The name the script gave the module, else import it in the block.
    let alias = source.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("import evanalyzer as ")?;
        let name = rest.split_whitespace().next()?;
        name.chars()
            .all(|c| c.is_alphanumeric() || c == '_')
            .then(|| name.to_string())
    });
    let call = match alias {
        Some(a) => format!("    {a}.run_script_main()\n"),
        None => "    import evanalyzer\n    evanalyzer.run_script_main()\n".to_string(),
    };
    if !out.is_empty() {
        out.push_str("\n\n\n");
    }
    out.push_str("if __name__ == \"__main__\":\n");
    out.push_str(&call);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_block_uses_the_scripts_name_for_the_module() {
        assert_eq!(
            python_file("import evanalyzer as eva\nimg = eva.image()\n\n"),
            "import evanalyzer as eva\nimg = eva.image()\n\n\nif __name__ == \"__main__\":\n    eva.run_script_main()\n"
        );
        assert_eq!(
            python_file("from evanalyzer import image\nimg = image()"),
            "from evanalyzer import image\nimg = image()\n\n\nif __name__ == \"__main__\":\n    import evanalyzer\n    evanalyzer.run_script_main()\n"
        );
    }

    #[test]
    fn the_run_block_is_added_once() {
        let once = python_file("import evanalyzer as e\n");
        assert!(once.ends_with("    e.run_script_main()\n"), "{once}");
        assert_eq!(python_file(&once), once);
    }

    #[test]
    fn the_file_is_named_after_the_step() {
        assert_eq!(file_name("Find nuclei (v2)"), "find_nuclei_v2.py");
        assert_eq!(file_name(" - "), "script.py");
    }
}
