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
}
