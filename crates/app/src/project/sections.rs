//! # sections
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! A pipeline's sections: titled runs of its steps, for reading it ("Ladder
//! image" over steps 5-10). A run doesn't see them. A section's steps
//! follow each other and a step is in one section at most - every change
//! of the steps keeps it so: a step moved or inserted next to a section
//! joins or leaves it as the list shows it.

use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;

use evanalyzer_cfg::core_types::{InternalErrors, StepId};
use evanalyzer_cfg::settings::pipeline_settings::{PipelineSection, PipelineSettings};

/// Where a step is among the sections, for showing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepSection {
    /// The section (index into `PipelineSettings::sections`).
    pub section: usize,
    /// The section's first step: its header goes above it.
    pub first: bool,
    /// How many steps the section has.
    pub count: usize,
    /// How many of them are enabled.
    pub enabled: usize,
}

/// The section of the step at `index`, if it's in one.
pub fn section_at(pipeline: &PipelineSettings, index: usize) -> Option<usize> {
    let id = pipeline.steps.get(index)?.id;
    pipeline.sections.iter().position(|s| s.steps.contains(&id))
}

/// The steps' places among the sections, one per step.
pub fn step_sections(pipeline: &PipelineSettings) -> Vec<Option<StepSection>> {
    let of: HashMap<StepId, usize> = pipeline
        .sections
        .iter()
        .enumerate()
        .flat_map(|(n, s)| s.steps.iter().map(move |id| (*id, n)))
        .collect();
    let mut counts = vec![(0usize, 0usize); pipeline.sections.len()];
    for step in &pipeline.steps {
        if let Some(&n) = of.get(&step.id) {
            counts[n].0 += 1;
            counts[n].1 += usize::from(step.enabled);
        }
    }
    let mut previous = None;
    pipeline
        .steps
        .iter()
        .map(|step| {
            let section = of.get(&step.id).copied();
            let place = section.map(|n| StepSection {
                section: n,
                first: previous != Some(n),
                count: counts[n].0,
                enabled: counts[n].1,
            });
            previous = section;
            place
        })
        .collect()
}

/// The positions of section `n`'s steps (first..=last); `None` for no
/// steps.
pub fn span(pipeline: &PipelineSettings, n: usize) -> Option<RangeInclusive<usize>> {
    let ids = &pipeline.sections.get(n)?.steps;
    let mut at = pipeline
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| ids.contains(&s.id))
        .map(|(i, _)| i);
    let first = at.next()?;
    Some(first..=at.next_back().unwrap_or(first))
}

/// Makes steps `range` a section titled `title`. Steps of other sections
/// in it leave them; refused inside another section (sections don't
/// nest), for a blank title or steps that aren't there. Returns the new
/// section's index.
pub fn group(
    pipeline: &mut PipelineSettings,
    range: RangeInclusive<usize>,
    title: &str,
    note: &str,
) -> Result<usize, InternalErrors> {
    let title = title.trim();
    if title.is_empty() {
        return Err(InternalErrors::InvalidArgument(
            "a section needs a title".into(),
        ));
    }
    if range.is_empty() || *range.end() >= pipeline.steps.len() {
        return Err(InternalErrors::InvalidArgument(format!(
            "steps {}-{} aren't there",
            range.start() + 1,
            range.end() + 1
        )));
    }
    for n in 0..pipeline.sections.len() {
        if let Some(span) = span(pipeline, n)
            && span.start() < range.start()
            && span.end() > range.end()
        {
            return Err(InternalErrors::InvalidArgument(format!(
                "the steps are inside section “{}” - sections can't be inside each other",
                pipeline.sections[n].title
            )));
        }
    }
    let ids: Vec<StepId> = pipeline.steps[range].iter().map(|s| s.id).collect();
    for section in &mut pipeline.sections {
        section.steps.retain(|id| !ids.contains(id));
    }
    pipeline.sections.push(PipelineSection {
        title: title.to_string(),
        note: note.trim().to_string(),
        steps: ids.clone(),
    });
    tidy(pipeline);
    Ok(pipeline
        .sections
        .iter()
        .position(|s| s.steps == ids)
        .expect("just added"))
}

/// Removes section `n`; its steps stay where they are. Whether it was
/// there.
pub fn ungroup(pipeline: &mut PipelineSettings, n: usize) -> bool {
    if n >= pipeline.sections.len() {
        return false;
    }
    pipeline.sections.remove(n);
    true
}

/// Gives section `n` title `title` and note `note`; refused for a blank
/// title. Whether anything changed.
pub fn edit(
    pipeline: &mut PipelineSettings,
    n: usize,
    title: &str,
    note: &str,
) -> Result<bool, InternalErrors> {
    let title = title.trim();
    if title.is_empty() {
        return Err(InternalErrors::InvalidArgument(
            "a section needs a title".into(),
        ));
    }
    let Some(section) = pipeline.sections.get_mut(n) else {
        return Ok(false);
    };
    let note = note.trim();
    if section.title == title && section.note == note {
        return Ok(false);
    }
    section.title = title.to_string();
    section.note = note.to_string();
    Ok(true)
}

/// Switches all steps of section `n` on or off. Whether any changed.
pub fn set_enabled(pipeline: &mut PipelineSettings, n: usize, enabled: bool) -> bool {
    let Some(section) = pipeline.sections.get(n) else {
        return false;
    };
    let mut changed = false;
    for step in pipeline
        .steps
        .iter_mut()
        .filter(|s| section.steps.contains(&s.id))
    {
        changed |= step.enabled != enabled;
        step.enabled = enabled;
    }
    changed
}

/// Steps `count` just inserted at `index` join the section of the step
/// before them - the insert line right under a section's last step is
/// still in it. At the top they're in none.
pub fn place_new_steps(pipeline: &mut PipelineSettings, index: usize, count: usize) {
    let Some(n) = index.checked_sub(1).and_then(|i| section_at(pipeline, i)) else {
        tidy(pipeline);
        return;
    };
    let ids: Vec<StepId> = pipeline
        .steps
        .iter()
        .skip(index)
        .take(count)
        .map(|s| s.id)
        .collect();
    for section in &mut pipeline.sections {
        section.steps.retain(|id| !ids.contains(id));
    }
    pipeline.sections[n].steps.extend(ids);
    tidy(pipeline);
}

/// Moves the step at `index` one place up (`delta` -1) or down (+1) as the
/// list shows it: at a section's edge it first leaves the section, next
/// to one it first joins it, and the only step of a section moves the
/// whole section. Whether anything moved.
pub fn move_step(pipeline: &mut PipelineSettings, index: usize, delta: i32) -> bool {
    if index >= pipeline.steps.len() || !(delta == 1 || delta == -1) {
        return false;
    }
    let own = section_at(pipeline, index);
    if let Some(n) = own
        && pipeline.sections[n].steps.len() == 1
    {
        return move_section(pipeline, n, delta);
    }
    let neighbour = if delta > 0 {
        Some(index + 1).filter(|i| *i < pipeline.steps.len())
    } else {
        index.checked_sub(1)
    };
    let id = pipeline.steps[index].id;
    let theirs = neighbour.and_then(|i| section_at(pipeline, i));
    match (own, theirs) {
        // At its section's edge: out of it, in place.
        (Some(n), other) if other != Some(n) => {
            pipeline.sections[n].steps.retain(|s| *s != id);
            tidy(pipeline);
            true
        }
        // Next to a section: into it, in place.
        (None, Some(n)) => {
            pipeline.sections[n].steps.push(id);
            tidy(pipeline);
            true
        }
        // Within a section, or between steps of none.
        _ => match neighbour {
            Some(to) => {
                pipeline.steps.swap(index, to);
                true
            }
            None => false,
        },
    }
}

/// Moves section `n` with its steps past the next step up (`delta` -1) or
/// down (+1) - past a whole section, if that step is in one. Whether it
/// moved.
pub fn move_section(pipeline: &mut PipelineSettings, n: usize, delta: i32) -> bool {
    let Some(own) = span(pipeline, n) else {
        return false;
    };
    let (first, last) = (*own.start(), *own.end());
    if delta > 0 {
        let Some(next) = Some(last + 1).filter(|i| *i < pipeline.steps.len()) else {
            return false;
        };
        let end = section_at(pipeline, next)
            .and_then(|other| span_end(pipeline, other))
            .unwrap_or(next);
        pipeline.steps[first..=end].rotate_left(last - first + 1);
        tidy(pipeline);
        true
    } else if delta < 0 {
        let Some(previous) = first.checked_sub(1) else {
            return false;
        };
        let start = section_at(pipeline, previous)
            .and_then(|other| span(pipeline, other).map(|s| *s.start()))
            .unwrap_or(previous);
        pipeline.steps[start..=last].rotate_right(last - first + 1);
        tidy(pipeline);
        true
    } else {
        false
    }
}

fn span_end(pipeline: &PipelineSettings, n: usize) -> Option<usize> {
    span(pipeline, n).map(|s| *s.end())
}

/// Keeps the sections right after any change of the steps: steps no
/// longer there leave their section, a section keeps only its first run
/// of steps (one in two sections stays in the first), a section without
/// steps goes, and they're in the order of their steps.
pub fn tidy(pipeline: &mut PipelineSettings) {
    let at: HashMap<StepId, usize> = pipeline
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id, i))
        .collect();
    let mut taken = HashSet::new();
    for section in &mut pipeline.sections {
        let mut places: Vec<usize> = section
            .steps
            .iter()
            .filter_map(|id| at.get(id).copied())
            .filter(|i| !taken.contains(i))
            .collect();
        places.sort_unstable();
        places.dedup();
        let run = places
            .windows(2)
            .position(|w| w[1] != w[0] + 1)
            .map_or(places.len(), |end| end + 1);
        places.truncate(run);
        taken.extend(places.iter().copied());
        section.steps = places.iter().map(|i| pipeline.steps[*i].id).collect();
    }
    pipeline.sections.retain(|s| !s.steps.is_empty());
    pipeline
        .sections
        .sort_by_key(|s| s.steps.first().and_then(|id| at.get(id)).copied());
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::core_types::{ImageAddress, PipelineId};
    use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
    use evanalyzer_cfg::settings::pipeline_command_settings::BlurSettings;
    use evanalyzer_cfg::settings::pipeline_settings::{PipelineStepSettings, StepContent};

    /// Steps with ids 1..=count.
    fn pipeline(count: u32) -> PipelineSettings {
        PipelineSettings {
            id: PipelineId(1),
            name: "Lanes".into(),
            description: None,
            image_source: ImageAddress::Channel(0),
            enabled: true,
            steps: (1..=count)
                .map(|id| PipelineStepSettings {
                    id: StepId(id),
                    enabled: true,
                    content: StepContent::Command(PipelineCommand::Blur(BlurSettings::default())),
                    note: String::new(),
                })
                .collect(),
            sections: Vec::new(),
            runs_on: Default::default(),
        }
    }

    /// The step ids in order, a section's in brackets: "1 [2 3] 4".
    fn shown(p: &PipelineSettings) -> String {
        let places = step_sections(p);
        let mut out = Vec::new();
        for (i, step) in p.steps.iter().enumerate() {
            let mut text = step.id.0.to_string();
            if let Some(place) = places[i] {
                if place.first {
                    text = format!("[{text}");
                }
                if places.get(i + 1).copied().flatten().map(|q| q.section) != Some(place.section) {
                    text.push(']');
                }
            }
            out.push(text);
        }
        out.join(" ")
    }

    #[test]
    fn grouping_makes_a_section_and_takes_steps_from_others_but_never_nests() {
        let mut p = pipeline(6);
        assert_eq!(group(&mut p, 1..=3, " Ladder ", "").unwrap(), 0);
        assert_eq!(shown(&p), "1 [2 3 4] 5 6");
        assert_eq!(p.sections[0].title, "Ladder");
        // Overlapping the end: those steps move to the new one.
        assert_eq!(group(&mut p, 3..=4, "Bands", "rows").unwrap(), 1);
        assert_eq!(shown(&p), "1 [2 3] [4 5] 6");
        // Inside one: refused.
        let mut q = pipeline(6);
        group(&mut q, 0..=4, "All", "").unwrap();
        assert!(group(&mut q, 1..=2, "Inner", "").is_err());
        assert!(group(&mut q, 0..=0, "  ", "").is_err());
        assert!(group(&mut q, 4..=9, "Out", "").is_err());
        // The same steps again: it replaces the old one.
        group(&mut q, 0..=4, "Again", "").unwrap();
        assert_eq!(q.sections.len(), 1);
        assert_eq!(q.sections[0].title, "Again");
    }

    #[test]
    fn the_places_count_the_steps_and_their_enabled_ones() {
        let mut p = pipeline(4);
        group(&mut p, 1..=2, "S", "").unwrap();
        p.steps[2].enabled = false;
        let places = step_sections(&p);
        assert_eq!(places[0], None);
        assert_eq!(
            places[1],
            Some(StepSection {
                section: 0,
                first: true,
                count: 2,
                enabled: 1
            })
        );
        assert!(!places[2].unwrap().first);
        assert!(set_enabled(&mut p, 0, true));
        assert!(!set_enabled(&mut p, 0, true));
        assert!(p.steps.iter().all(|s| s.enabled));
    }

    #[test]
    fn moving_a_step_leaves_or_joins_a_section_at_its_edge_first() {
        let mut p = pipeline(5);
        group(&mut p, 1..=2, "S", "").unwrap();
        assert_eq!(shown(&p), "1 [2 3] 4 5");
        // Step 3 down: out of the section, still in place.
        assert!(move_step(&mut p, 2, 1));
        assert_eq!(shown(&p), "1 [2] 3 4 5");
        // Then past step 4.
        assert!(move_step(&mut p, 2, 1));
        assert_eq!(shown(&p), "1 [2] 4 3 5");
        // Step 4 up: next to the section, into it.
        assert!(move_step(&mut p, 2, -1));
        assert_eq!(shown(&p), "1 [2 4] 3 5");
        // Within it: swapped.
        assert!(move_step(&mut p, 2, -1));
        assert_eq!(shown(&p), "1 [4 2] 3 5");
        // Step 1 at the top can't go up.
        assert!(!move_step(&mut p, 0, -1));
        // The last step of all, in a section, leaves it.
        let mut q = pipeline(3);
        group(&mut q, 1..=2, "S", "").unwrap();
        assert!(move_step(&mut q, 2, 1));
        assert_eq!(shown(&q), "1 [2] 3");
    }

    #[test]
    fn the_only_step_of_a_section_moves_it_past_a_whole_section() {
        let mut p = pipeline(5);
        group(&mut p, 1..=1, "One", "").unwrap();
        group(&mut p, 2..=3, "Two", "").unwrap();
        assert_eq!(shown(&p), "1 [2] [3 4] 5");
        assert!(move_step(&mut p, 1, 1));
        assert_eq!(shown(&p), "1 [3 4] [2] 5");
        assert!(move_step(&mut p, 3, 1));
        assert_eq!(shown(&p), "1 [3 4] 5 [2]");
        assert!(!move_step(&mut p, 4, 1));
        // A section up past a single step and a section.
        assert!(move_section(&mut p, 0, -1));
        assert_eq!(shown(&p), "[3 4] 1 5 [2]");
        assert!(move_section(&mut p, 1, -1));
        assert!(move_section(&mut p, 1, -1));
        assert_eq!(shown(&p), "[3 4] [2] 1 5");
        assert!(move_section(&mut p, 1, -1));
        assert_eq!(shown(&p), "[2] [3 4] 1 5");
    }

    #[test]
    fn inserted_steps_join_the_section_of_the_step_before_them() {
        let mut p = pipeline(4);
        group(&mut p, 1..=2, "S", "").unwrap();
        let new = |id: u32| PipelineStepSettings {
            id: StepId(id),
            enabled: true,
            content: StepContent::Command(PipelineCommand::Blur(BlurSettings::default())),
            note: String::new(),
        };
        // Under its last step.
        p.steps.insert(3, new(9));
        place_new_steps(&mut p, 3, 1);
        assert_eq!(shown(&p), "1 [2 3 9] 4");
        // At the top: in none.
        p.steps.insert(0, new(8));
        place_new_steps(&mut p, 0, 1);
        assert_eq!(shown(&p), "8 1 [2 3 9] 4");
        // Under a step of none, before the section: in none.
        p.steps.insert(2, new(7));
        place_new_steps(&mut p, 2, 1);
        assert_eq!(shown(&p), "8 1 7 [2 3 9] 4");
    }

    #[test]
    fn tidying_drops_gone_steps_keeps_one_run_and_orders_the_sections() {
        let mut p = pipeline(6);
        p.sections = vec![
            PipelineSection {
                title: "Late".into(),
                note: String::new(),
                steps: vec![StepId(5), StepId(6)],
            },
            PipelineSection {
                title: "Split".into(),
                note: String::new(),
                steps: vec![StepId(1), StepId(2), StepId(4), StepId(99)],
            },
            PipelineSection {
                title: "Gone".into(),
                note: String::new(),
                steps: vec![StepId(42)],
            },
        ];
        tidy(&mut p);
        assert_eq!(shown(&p), "[1 2] 3 4 [5 6]");
        assert_eq!(p.sections[0].title, "Split");
        assert_eq!(p.sections.len(), 2);
        // A removed step leaves its section; the last one takes it along.
        p.steps.retain(|s| s.id != StepId(1) && s.id != StepId(2));
        tidy(&mut p);
        assert_eq!(shown(&p), "3 4 [5 6]");
    }

    #[test]
    fn editing_and_ungrouping() {
        let mut p = pipeline(3);
        group(&mut p, 0..=1, "S", "").unwrap();
        assert!(edit(&mut p, 0, "Ladder", " the tall stripes ").unwrap());
        assert_eq!(p.sections[0].note, "the tall stripes");
        assert!(!edit(&mut p, 0, "Ladder", "the tall stripes").unwrap());
        assert!(edit(&mut p, 0, " ", "").is_err());
        assert!(ungroup(&mut p, 0));
        assert!(!ungroup(&mut p, 0));
        assert_eq!(shown(&p), "1 2 3");
    }
}
