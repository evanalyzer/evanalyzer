//! # script_outline
//!
//! The script editor's check of a pipeline script: it is recorded as for a
//! run - with the step's values and the project's modules, without an image
//! - so the editor marks what a run would refuse, and shows what the script
//! becomes: how many commands, and per line when they run.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_executor::{ScriptProblem, record_script};
use crate::algos::script::script_module::KnownModules;
use crate::algos::script::script_recorder::{CommandPhase, Recorder, Work, command_phase};
use crate::pipeline::step_roles::module_commands;
use evanalyzer_cfg::settings::modules::ModuleDefinition;
use evanalyzer_cfg::settings::pipeline_command::CommandCategory;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use std::collections::BTreeMap;

/// When the commands of a script's line run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptLine {
    /// 1-based.
    pub line: u32,
    /// Of its last command (a line can use a module with several).
    pub phase: CommandPhase,
    /// Only utility commands (Image Cache, Save Image): grey, as in the
    /// step list.
    pub utility: bool,
    /// A line above whose commands run only after some of this one's: every
    /// tile command runs before the whole-image ones, as steps do.
    pub runs_before: Option<u32>,
}

/// What [`outline`] finds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptOutline {
    /// Empty: the script runs.
    pub problems: Vec<ScriptProblem>,
    /// Commands recorded, those of the modules it uses counted one by one.
    pub commands: usize,
    /// The lines with commands, in order.
    pub lines: Vec<ScriptLine>,
}

/// Checks the script of a Script step by recording it. `modules`: the
/// project's.
pub fn outline(settings: &ScriptSettings, modules: &[ModuleDefinition]) -> ScriptOutline {
    match record_script(settings, KnownModules::of(settings, modules), false) {
        Err(problems) => ScriptOutline {
            problems,
            ..ScriptOutline::default()
        },
        Ok(recording) => of_recording(&recording.recorder, modules),
    }
}

fn of_recording(recorder: &Recorder, modules: &[ModuleDefinition]) -> ScriptOutline {
    let mut lines: BTreeMap<u32, ScriptLine> = BTreeMap::new();
    let mut commands = 0;
    // The lines of the first whole-image and the first dataset command.
    let mut first: [Option<u32>; 2] = [None, None];
    for (line, phase, work) in recorder.runs() {
        let phases = match work {
            Some(Work::Module(instance)) => module_commands(&instance.key, modules)
                .iter()
                .filter_map(|c| command_phase(c).ok())
                .collect(),
            _ => vec![phase],
        };
        commands += phases.len();
        let (Some(earliest), Some(latest)) = (phases.iter().min(), phases.iter().max()) else {
            continue;
        };
        let later = match earliest {
            CommandPhase::Tile => first[0].into_iter().chain(first[1]).min(),
            CommandPhase::WholeImage => first[1],
            CommandPhase::Dataset => None,
        };
        // In a loop the line can also be below: no surprise there.
        let later = later.filter(|l| *l < line);
        let entry = lines.entry(line).or_insert(ScriptLine {
            line,
            phase: *latest,
            utility: true,
            runs_before: None,
        });
        entry.utility &=
            matches!(work, Some(Work::Command(c)) if *c.category() == CommandCategory::Utility);
        entry.phase = entry.phase.max(*latest);
        entry.runs_before = entry.runs_before.or(later);
        for (at, phase) in first
            .iter_mut()
            .zip([CommandPhase::WholeImage, CommandPhase::Dataset])
        {
            if phases.contains(&phase) {
                at.get_or_insert(line);
            }
        }
    }
    ScriptOutline {
        problems: Vec::new(),
        commands,
        lines: lines.into_values().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_functions;

    fn of(body: &str) -> ScriptOutline {
        outline(
            &ScriptSettings {
                source: format!("import evanalyzer as eva\n{body}"),
                values: Default::default(),
            },
            &[],
        )
    }

    fn line(line: u32, phase: CommandPhase, runs_before: Option<u32>) -> ScriptLine {
        ScriptLine {
            line,
            phase,
            utility: false,
            runs_before,
        }
    }

    #[test]
    fn lines_have_the_phase_of_their_commands() {
        let found = of("\
img = eva.gaussian_blur(kernel_size=3)
img - eva.fill_holes()
eva.voronoi()
");
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        // The blur, the fill, the subtraction, the Voronoi.
        assert_eq!(found.commands, 4);
        assert_eq!(
            found.lines,
            [
                line(2, CommandPhase::Tile, None),
                line(3, CommandPhase::Tile, None),
                line(4, CommandPhase::WholeImage, None),
            ]
        );
    }

    #[test]
    fn a_tile_command_below_a_whole_image_one_runs_before_it() {
        let found = of("eva.voronoi()\neva.fill_holes()\n");
        assert_eq!(
            found.lines,
            [
                line(2, CommandPhase::WholeImage, None),
                line(3, CommandPhase::Tile, Some(2)),
            ]
        );
        // Again in a loop: the line above is still above.
        let found = of("for _ in range(3):\n    eva.fill_holes()\n    eva.voronoi()\n");
        assert_eq!(found.commands, 6);
        assert!(found.lines.iter().all(|l| l.runs_before.is_none()));
    }

    /// Grey in the gutter - also below a whole-image command, where the gap
    /// still says that it runs before.
    #[test]
    fn utility_commands_are_marked() {
        let found = of("\
eva.image_cache(mode=\"store\", address=\"memory:2\")
eva.voronoi()
eva.image_cache(mode=\"load\", address=\"memory:2\")
eva.fill_holes()
");
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        let marks: Vec<_> = found
            .lines
            .iter()
            .map(|l| (l.utility, l.runs_before))
            .collect();
        assert_eq!(
            marks,
            [
                (true, None),
                (false, None),
                (true, Some(3)),
                (false, Some(3))
            ]
        );
    }

    #[test]
    fn what_a_run_refuses_is_a_problem_of_its_line() {
        let found = of("x = 1\neva.use_module(\"Nuclei\")\n");
        assert_eq!(found.commands, 0);
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.problems[0].line, 3);
        assert!(
            found.problems[0].message.contains("no module `Nuclei`"),
            "{}",
            found.problems[0].message
        );
    }

    /// As steps get theirs when they are added.
    #[test]
    fn measurements_without_an_id_are_named_in_the_scripts_order() {
        let works = crate::script_works(
            &ScriptSettings {
                source: "import evanalyzer as eva\nfor _ in range(2):\n    eva.threshold()\neva.threshold(id=\"mine\")\neva.measure_object_shape()\n".into(),
                values: Default::default(),
            },
            &[],
        );
        let ids: Vec<&str> = works
            .iter()
            .filter_map(|w| match w {
                Work::Command(c) => c.measurement_id(),
                Work::Module(_) => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                "threshold_script_01",
                "threshold_script_02",
                "mine",
                "shape_script_01"
            ]
        );
    }

    /// The command table offers what a script can record.
    #[test]
    fn the_functions_offered_include_every_phase() {
        let keys: Vec<&str> = script_functions()
            .iter()
            .filter_map(|f| f.command_key)
            .collect();
        assert!(keys.contains(&"voronoi") && keys.contains(&"gaussian_blur"));
        assert!(!keys.contains(&"script"));
    }
}
