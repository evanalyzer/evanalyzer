//! # templates
//!
//! Scripts to start from (R34): the empty editor offers them, and the
//! *Templates* button replaces the text with one. Each is a `.py` file
//! next to this module, built into the app, for one use.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::{CodeEditorUse, CodeTemplate};

struct Template {
    use_: CodeEditorUse,
    title: &'static str,
    description: &'static str,
    source: &'static str,
}

const TEMPLATES: &[Template] = &[
    Template {
        use_: CodeEditorUse::PipelineScript,
        title: "Empty",
        description: "The current image, nothing done with it yet.",
        source: include_str!("templates/pipeline_empty.py"),
    },
    Template {
        use_: CodeEditorUse::PipelineScript,
        title: "Smooth and threshold",
        description: "A blur against noise, then a threshold; both images shown in the preview.",
        source: include_str!("templates/pipeline_smooth_threshold.py"),
    },
    Template {
        use_: CodeEditorUse::PipelineScript,
        title: "Repeat a command",
        description: "Runs a command a number of times set in the step's settings.",
        source: include_str!("templates/pipeline_repeat.py"),
    },
    Template {
        use_: CodeEditorUse::PipelineScript,
        title: "Threshold with fallback",
        description: "Thresholds with Otsu; with too little foreground it takes Triangle, then finds the objects.",
        source: include_str!("templates/pipeline_threshold_fallback.py"),
    },
    Template {
        use_: CodeEditorUse::ExportScript,
        title: "Read a table",
        description: "Reads the objects table the export wrote before the script and prints its first rows.",
        source: include_str!("templates/export_read.py"),
    },
    Template {
        use_: CodeEditorUse::ExportScript,
        title: "Summary per image",
        description: "Counts the objects per image and their mean area, written as summary.csv.",
        source: include_str!("templates/export_table.py"),
    },
    Template {
        use_: CodeEditorUse::ExportScript,
        title: "Histogram",
        description: "A histogram of the objects' areas, written as areas.png.",
        source: include_str!("templates/export_plot.py"),
    },
];

/// The templates of `use_`, in the order offered.
pub(super) fn templates(use_: CodeEditorUse) -> Vec<CodeTemplate> {
    TEMPLATES
        .iter()
        .filter(|t| t.use_ == use_)
        .map(|t| CodeTemplate {
            title: t.title.into(),
            description: t.description.into(),
            source: t.source.into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::code_editor_controller::check::problems;
    use crate::editor::code_editor_controller::format::format_script;

    /// Every template passes the check the step makes before it runs and is
    /// formatted already.
    #[test]
    fn every_template_is_a_valid_formatted_script() {
        for t in TEMPLATES {
            let found = problems(t.source, t.use_);
            assert!(found.is_empty(), "{}: {found:?}", t.title);
            assert_eq!(format_script(t.source), t.source, "{}", t.title);
            assert!(t.description.ends_with('.'));
        }
    }

    /// The export templates run on an objects table as the export writes
    /// it, and write what they say.
    #[test]
    fn every_export_template_runs() {
        use evanalyzer_app::exports::internal_script::{Outcome, execute};
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(
            input.join("objects.csv"),
            "image,class,object_id,area_px,area_um2\nA1/a.tif,Nucleus,1,100,1\nA1/a.tif,Nucleus,2,50,0.5\nB1/b.tif,Nucleus,1,70,0.7\n",
        )
        .unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        for (t, wrote) in TEMPLATES
            .iter()
            .filter(|t| t.use_ == CodeEditorUse::ExportScript)
            .zip([None, Some("summary.csv"), Some("areas.png")])
        {
            let out = dir.path().join(t.title);
            let ran =
                execute(dir.path(), t.source, "script", &input, &out, &cancel, false).unwrap();
            assert_eq!(ran.outcome, Outcome::Done, "{}: {}", t.title, ran.log);
            if let Some(file) = wrote {
                assert!(out.join(file).is_file(), "{}: no {file}", t.title);
            }
        }
        let summary =
            std::fs::read_to_string(dir.path().join("Summary per image/summary.csv")).unwrap();
        assert_eq!(
            summary,
            "image,count,mean\nA1/a.tif,2,75.0\nB1/b.tif,1,70.0\n"
        );
    }
}
