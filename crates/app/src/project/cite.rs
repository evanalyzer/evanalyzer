//! # cite_project
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-08-23
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_settings::StepContent;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_core::{ExpandedCommand, ScopeCounter, expand_step, into_pipeline_step};

/// What `command` cites - the publications of the method it implements -
/// one per line: "Authors (year). Title. Container, pp. x. doi:…". Empty if
/// it cites nothing (or can't be built).
pub fn command_citations(
    command: &evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
) -> Vec<String> {
    let Ok(step) = into_pipeline_step(command.clone()) else {
        return Vec::new();
    };
    step.cite()
        .into_iter()
        .map(|cite| {
            let mut line = format!(
                "{} ({}). {}.",
                cite.authors.join(", "),
                cite.year,
                cite.title
            );
            let mut trailer = Vec::new();
            if let Some(container) = cite.container {
                trailer.push(container.to_string());
            }
            if let Some(pages) = cite.pages {
                trailer.push(format!("pp. {pages}"));
            }
            if !trailer.is_empty() {
                line.push_str(&format!(" {}.", trailer.join(", ")));
            }
            if let Some(doi) = cite.doi {
                line.push_str(&format!(" doi:{doi}"));
            }
            line
        })
        .collect()
}

/// Renders every enabled pipeline as an ASCII/Unicode flow diagram followed
/// by a consolidated reference list of every citation used, and writes the
/// result as a single markdown file to `output_file`.
/// Writes through `files` (the backend's), so the citation lands next to
/// the project wherever it lives.
pub fn cite_project(
    files: &dyn crate::files::FileSystem,
    config: &ProjectSettings,
    output_file: &Path,
) -> Result<(), InternalErrors> {
    let mut out = String::new();
    let mut citations: BTreeMap<&'static str, &'static CitationMetadata> = BTreeMap::new();
    // EVAnalyzer is cited by every methods text, whatever the steps cite.
    citations.insert(
        CitationMetadata::DANMAYR.cite_key,
        &CitationMetadata::DANMAYR,
    );
    // Per pipeline its steps with their citation keys, for the methods text.
    let mut methods: Vec<(&str, Vec<(String, Vec<&'static str>)>)> = Vec::new();

    writeln!(out, "```text").ok();
    writeln!(out, "{}", "=".repeat(80)).ok();
    writeln!(out, "PIPELINE EXECUTION FLOW").ok();
    writeln!(out, "{}", "=".repeat(80)).ok();

    for pipeline_setting in &config.pipelines {
        if !pipeline_setting.enabled {
            continue;
        }

        let steps: Vec<_> = pipeline_setting
            .steps
            .iter()
            .filter(|step| step.enabled)
            .collect();

        writeln!(out).ok();
        writeln!(out, "Pipeline: {}", pipeline_setting.name).ok();

        let mut rows = Vec::with_capacity(steps.len());
        let mut method_steps = Vec::with_capacity(steps.len());
        for (i, step) in steps.iter().enumerate() {
            // A module is cited with every method its commands use.
            let (name, cites) = match &step.content {
                // A script with the commands it runs.
                StepContent::Command(PipelineCommand::Script(_)) => {
                    let mut names: Vec<&'static str> = Vec::new();
                    let mut cites: Vec<&'static CitationMetadata> = Vec::new();
                    for ExpandedCommand { command, .. } in
                        expand_step(step, &config.modules, &mut ScopeCounter::default())?
                    {
                        let algo = into_pipeline_step(command)?;
                        if !names.contains(&algo.name()) {
                            names.push(algo.name());
                        }
                        for cite in algo.cite() {
                            if !cites.iter().any(|c| c.cite_key == cite.cite_key) {
                                cites.push(cite);
                            }
                        }
                    }
                    (format!("Script ({})", names.join(", ")), cites)
                }
                StepContent::Command(command) => {
                    // Image and dataset steps alike.
                    let algo = into_pipeline_step(command.clone())?;
                    (algo.name().to_string(), algo.cite())
                }
                StepContent::Module(module) => {
                    let mut cites: Vec<&'static CitationMetadata> = Vec::new();
                    for ExpandedCommand { command, .. } in
                        expand_step(step, &config.modules, &mut ScopeCounter::default())?
                    {
                        for cite in into_pipeline_step(command)?.cite() {
                            if !cites.iter().any(|c| c.cite_key == cite.cite_key) {
                                cites.push(cite);
                            }
                        }
                    }
                    let name = config
                        .modules
                        .iter()
                        .find(|d| d.key == module.key)
                        .map_or_else(|| module.key.clone(), |d| d.meta.name.clone());
                    (format!("Module: {name}"), cites)
                }
            };
            method_steps.push((
                name.clone(),
                cites.iter().map(|cite| cite.cite_key).collect(),
            ));
            let label = format!("[Step {}] {}", i + 1, name);
            let citation_marker = if cites.is_empty() {
                "(Uncited)".to_string()
            } else {
                for cite in &cites {
                    citations.entry(cite.cite_key).or_insert(cite);
                }
                cites
                    .iter()
                    .map(|cite| format!("[@{}]", cite.cite_key))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            rows.push((label, citation_marker));
        }
        methods.push((&pipeline_setting.name, method_steps));

        let target_col = rows
            .iter()
            .map(|(l, _)| l.chars().count())
            .max()
            .unwrap_or(0)
            + 4;

        for (i, (label, citation_marker)) in rows.iter().enumerate() {
            let is_last = i == rows.len() - 1;
            let connector = if is_last { "└──" } else { "├──" };
            let dots = target_col.saturating_sub(label.chars().count()).max(3);
            writeln!(
                out,
                " {} {} {} {}",
                connector,
                label,
                ".".repeat(dots),
                citation_marker
            )
            .ok();
        }
    }

    writeln!(out).ok();
    writeln!(out, "{}", "=".repeat(80)).ok();
    writeln!(out, "CITATIONS").ok();
    writeln!(out, "{}", "=".repeat(80)).ok();
    writeln!(out).ok();

    for cite in citations.values() {
        writeln!(out, "[@{}]", cite.cite_key).ok();
        writeln!(
            out,
            "    {} ({}). {}.",
            cite.authors.join(", "),
            cite.year,
            cite.title
        )
        .ok();

        let mut trailer = Vec::new();
        if let Some(container) = cite.container {
            trailer.push(container.to_string());
        }
        if let Some(pages) = cite.pages {
            trailer.push(format!("pp. {}", pages));
        }
        if !trailer.is_empty() {
            writeln!(out, "    {}.", trailer.join(", ")).ok();
        }
        if let Some(doi) = cite.doi {
            writeln!(out, "    DOI: {}", doi).ok();
        } else if let Some(url) = cite.url {
            writeln!(out, "    {}", url).ok();
        }
        writeln!(out).ok();
    }

    writeln!(out, "```").ok();

    let mut doc = String::new();
    writeln!(doc, "# Citations for \"{}\"", config.meta.name).ok();
    writeln!(doc).ok();
    writeln!(doc, "Generated by evanalyzer {}", env!("CARGO_PKG_VERSION")).ok();
    writeln!(doc).ok();
    writeln!(doc, "## Methods").ok();
    writeln!(doc).ok();
    writeln!(doc, "{}", methods_text(&methods)).ok();
    writeln!(doc).ok();
    writeln!(doc, "## Pipelines and references").ok();
    writeln!(doc).ok();
    doc.push_str(&out);

    files.write_file(output_file, doc.as_bytes())?;

    Ok(())
}

/// A methods paragraph ready to paste into a paper: the software with its
/// version, then each pipeline's steps in order, each followed by the
/// citations of the method it uses (`[@key]`, Pandoc/Zotero style, matching
/// the reference list). EVAnalyzer's own citation is given once at the
/// start, so steps implemented in EVAnalyzer carry no marker.
fn methods_text(pipelines: &[(&str, Vec<(String, Vec<&'static str>)>)]) -> String {
    let own = CitationMetadata::DANMAYR.cite_key;
    let mut text = format!(
        "Images were analysed with EVAnalyzer {} [@{own}].",
        env!("CARGO_PKG_VERSION")
    );
    for (pipeline, steps) in pipelines {
        if steps.is_empty() {
            continue;
        }
        let steps: Vec<String> = steps
            .iter()
            .map(|(name, keys)| {
                let markers: Vec<String> = keys
                    .iter()
                    .filter(|key| **key != own)
                    .map(|key| format!("[@{key}]"))
                    .collect();
                if markers.is_empty() {
                    name.clone()
                } else {
                    format!("{name} {}", markers.join(" "))
                }
            })
            .collect();
        text.push_str(&format!(
            " The pipeline \"{pipeline}\" consisted of the following steps: {}.",
            steps.join(", ")
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use crate::files::LocalFileSystem;

    use super::*;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_command_settings::{
        BlurSettings, GaussianBlurSettings, RollingBallSettings,
        SegmentationThresholdThresholdMethodSettings, ThresholdEntrySettings, ThresholdSettings,
    };
    use evanalyzer_cfg::settings::pipeline_settings::{PipelineSettings, PipelineStepSettings};

    #[test]
    fn a_module_step_is_cited_with_the_methods_of_its_commands() {
        let threshold = |method| PipelineStepSettings {
            id: evanalyzer_cfg::core_types::StepId(1),
            enabled: true,
            content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                PipelineCommand::Threshold(ThresholdSettings {
                    id: String::new(),
                    thresholds: vec![ThresholdEntrySettings {
                        method,
                        ..Default::default()
                    }],
                }),
            ),
            note: String::new(),
        };
        let mut config = ProjectSettings::default();
        config
            .modules
            .push(evanalyzer_cfg::settings::modules::ModuleDefinition {
                key: "SEGMENT".into(),
                meta: evanalyzer_cfg::settings::meta_data::MetaData {
                    name: "Segment nuclei".into(),
                    ..Default::default()
                },
                classes: vec![],
                steps: vec![threshold(SegmentationThresholdThresholdMethodSettings::Li)],
                parameters: vec![],
                origin: None,
            });
        config.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "Nuclei".to_string(),
            image_source: ImageAddress::Scratchpad,
            enabled: true,
            steps: vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId(1),
                enabled: true,
                content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Module(
                    evanalyzer_cfg::settings::modules::ModuleInstance {
                        key: "SEGMENT".into(),
                        values: Default::default(),
                    },
                ),
                note: String::new(),
            }],
            description: None,
            sections: Vec::new(),
        });

        let dir = tempfile::tempdir().unwrap();
        let output_file = dir.path().join("cite.md");
        cite_project(&LocalFileSystem::default(), &config, &output_file).unwrap();
        let content = std::fs::read_to_string(&output_file).unwrap();
        assert!(
            content.contains("[Step 1] Module: Segment nuclei"),
            "{content}"
        );
        assert!(
            content.contains("Li"),
            "the threshold method is cited: {content}"
        );
    }

    #[test]
    fn a_step_with_several_citations_lists_all_of_them() {
        let entry = |method| ThresholdEntrySettings {
            method,
            ..Default::default()
        };
        let mut config = ProjectSettings::default();
        config.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "Two thresholds".to_string(),
            image_source: ImageAddress::Scratchpad,
            enabled: true,
            steps: vec![PipelineStepSettings {
                id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                enabled: true,
                content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                    PipelineCommand::Threshold(ThresholdSettings {
                        id: String::new(),
                        thresholds: vec![
                            entry(SegmentationThresholdThresholdMethodSettings::Li),
                            entry(SegmentationThresholdThresholdMethodSettings::Triangle),
                        ],
                    }),
                ),
                note: String::new(),
            }],
            description: None,
            sections: Vec::new(),
        });

        let dir = tempfile::tempdir().unwrap();
        let output_file = dir.path().join("cite.md");
        cite_project(&LocalFileSystem::default(), &config, &output_file).unwrap();
        let content = std::fs::read_to_string(&output_file).unwrap();

        assert!(
            content.contains("[@li1993minimum] [@li1998iterative] [@zack1977automatic]"),
            "{content}"
        );
        assert!(content.contains("Minimum cross entropy thresholding"));
        assert!(content.contains("An iterative algorithm for minimum cross entropy thresholding"));
        // The methods text: EVAnalyzer once, each step with its methods.
        assert!(
            content.contains(&format!(
                "Images were analysed with EVAnalyzer {} [@danmayr2026]. The pipeline \"Two thresholds\" consisted of the following steps: Threshold [@li1993minimum] [@li1998iterative] [@zack1977automatic].",
                env!("CARGO_PKG_VERSION")
            )),
            "{content}"
        );
        assert!(content.contains("[@danmayr2026]\n    Joachim Danmayr (2026)"));
        assert!(content.contains("https://github.com/evanalyzer/evanalyzer"));
        assert!(content.contains("Automatic measurement of sister chromatid exchange frequency"));
    }

    #[test]
    fn a_command_cites_the_method_it_implements() {
        use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
        use evanalyzer_cfg::settings::pipeline_command_settings::RollingBallSettings;
        let lines =
            command_citations(&PipelineCommand::RollingBall(RollingBallSettings::default()));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("Stanley R. Sternberg (1983). Biomedical Image Processing."),
            "{}",
            lines[0]
        );
        assert!(
            lines[0].ends_with("doi:10.1109/MC.1983.1654163"),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn writes_ascii_flow_and_citations() {
        let mut config = ProjectSettings::default();
        config.meta.name = "Demo Project".to_string();
        config.pipelines.push(PipelineSettings {
            id: PipelineId(1),
            name: "Cell Segmentation & Background Subtraction".to_string(),
            image_source: ImageAddress::Scratchpad,
            enabled: true,
            steps: vec![
                PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                    enabled: true,
                    content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                        PipelineCommand::RollingBall(RollingBallSettings::default()),
                    ),
                    note: String::new(),
                },
                PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                    enabled: true,
                    content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                        PipelineCommand::GaussianBlur(GaussianBlurSettings::default()),
                    ),
                    note: String::new(),
                },
                PipelineStepSettings {
                    id: evanalyzer_cfg::core_types::StepId::UNASSIGNED,
                    enabled: false,
                    content: evanalyzer_cfg::settings::pipeline_settings::StepContent::Command(
                        PipelineCommand::Blur(BlurSettings { kernel_size: 3 }),
                    ),
                    note: String::new(),
                },
            ],
            description: None,
            sections: Vec::new(),
        });

        let dir = tempfile::tempdir().unwrap();
        let output_file = dir.path().join("cite.md");
        cite_project(&LocalFileSystem::default(), &config, &output_file).unwrap();

        let content = std::fs::read_to_string(&output_file).unwrap();
        println!("{}", content);

        assert!(content.contains("Demo Project"));
        assert!(content.contains("├── [Step 1] Rolling Ball"));
        assert!(content.contains("└── [Step 2] Gaussian Blur"));
        // Gaussian Blur has no published method of its own: it cites EVAnalyzer.
        assert!(!content.contains("(Uncited)"));
        assert!(content.contains("[@danmayr2026]"));
        assert!(content.contains("EVAnalyzer: Enhanced Visual Analyzer"));
        assert!(!content.contains("[Step 3]"));
        assert!(content.contains("[@sternberg1983biomedical]"));
        assert!(content.contains("Sternberg"));
    }
}
