//! # proposal
//!
//! A Build answer of the AI assistant as changes the user can tick off
//! one by one (design canvas "LLM in the UI: settings and prompt field",
//! board B3): each step changed, added or removed, each pipeline added or
//! removed, the classes and the modules. [`Proposal::apply`] makes the
//! project with only the ticked ones, and says which steps to mark in the
//! preview.
//!
//! Only the pipelines, modules and classes are taken from the answer: the
//! model saw a shortened image list, and the rest (images, plate,
//! exports, views) isn't its to change.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::project::utils::assign_step_ids;
use evanalyzer_cfg::core_types::{PipelineId, StepId};
use evanalyzer_cfg::settings::pipeline_settings::{
    PipelineSettings, PipelineStepSettings, StepContent,
};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// What a [`Change`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Changed,
    New,
    Removed,
}

/// One change of a proposal, as the user ticks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    /// "Rolling Ball · Radius 50", "Pipeline “Nuclei”", "Classes".
    pub text: String,
    /// The pipeline it is in ("" for the classes and modules).
    pub pipeline: String,
}

/// How a step of the preview is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Changed,
    New,
}

/// What a change refers to.
#[derive(Debug, Clone, Copy)]
enum Target {
    Classes,
    Modules,
    /// A pipeline of the answer that the project hasn't (index in it).
    NewPipeline(usize),
    /// A pipeline of the project the answer hasn't (index in it).
    RemovedPipeline(usize),
    /// A pipeline's name, image source, ... (not its steps).
    PipelineProps(PipelineId),
    ChangedStep(PipelineId, StepId),
    /// A step of the answer's pipeline that the project's hasn't (index in
    /// the answer's steps).
    NewStep(PipelineId, usize),
    RemovedStep(PipelineId, StepId),
}

/// The project before, the model's answer and the changes between them.
#[derive(Debug, Clone)]
pub struct Proposal {
    before: ProjectSettings,
    after: ProjectSettings,
    changes: Vec<(Change, Target)>,
}

impl Proposal {
    /// The changes from `before` to the model's `answer`.
    pub fn new(before: ProjectSettings, answer: ProjectSettings) -> Self {
        let mut changes = Vec::new();
        if json(&before.classification) != json(&answer.classification) {
            changes.push((
                change(ChangeKind::Changed, "Classes".into(), ""),
                Target::Classes,
            ));
        }
        if json(&before.modules) != json(&answer.modules) {
            changes.push((
                change(ChangeKind::Changed, "Modules".into(), ""),
                Target::Modules,
            ));
        }
        let answer_ids: HashSet<PipelineId> = answer.pipelines.iter().map(|p| p.id).collect();
        for (i, pipeline) in answer.pipelines.iter().enumerate() {
            match known_pipeline(&before, &answer, i) {
                Some(old) => step_changes(old, pipeline, &mut changes),
                None => changes.push((
                    change(
                        ChangeKind::New,
                        format!("Pipeline \u{201c}{}\u{201d}", pipeline.name),
                        &pipeline.name,
                    ),
                    Target::NewPipeline(i),
                )),
            }
        }
        for (i, pipeline) in before.pipelines.iter().enumerate() {
            if !answer_ids.contains(&pipeline.id) {
                changes.push((
                    change(
                        ChangeKind::Removed,
                        format!("Pipeline \u{201c}{}\u{201d}", pipeline.name),
                        &pipeline.name,
                    ),
                    Target::RemovedPipeline(i),
                ));
            }
        }
        Self {
            before,
            after: answer,
            changes,
        }
    }

    /// The changes, in the order shown.
    pub fn changes(&self) -> Vec<Change> {
        self.changes.iter().map(|(c, _)| c.clone()).collect()
    }

    /// Nothing to change: the answer is the project as it is.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The project with the changes whose `ticked` is true (one per
    /// change; missing ones count as not ticked), and the marks of the
    /// changed and new steps, by pipeline and step.
    pub fn apply(&self, ticked: &[bool]) -> (ProjectSettings, HashMap<(PipelineId, StepId), Mark>) {
        let on = |target: &dyn Fn(&Target) -> bool| {
            self.changes
                .iter()
                .zip(ticked.iter().copied().chain(std::iter::repeat(false)))
                .any(|((_, t), tick)| tick && target(t))
        };
        let mut project = self.before.clone();
        if on(&|t| matches!(t, Target::Classes)) {
            project.classification = self.after.classification.clone();
        }
        if on(&|t| matches!(t, Target::Modules)) {
            project.modules = self.after.modules.clone();
        }

        let mut marks = HashMap::new();
        let mut pipelines: Vec<PipelineSettings> = Vec::new();
        let mut new_pipelines = Vec::new();
        for (i, answer) in self.after.pipelines.iter().enumerate() {
            match known_pipeline(&self.before, &self.after, i) {
                Some(old) => {
                    let (pipeline, new_steps, changed) = self.merge(old, answer, &on);
                    for step in changed {
                        marks.insert((pipeline.id, step), Mark::Changed);
                    }
                    for index in new_steps {
                        marks.insert((pipeline.id, pipeline.steps[index].id), Mark::New);
                    }
                    pipelines.push(pipeline);
                }
                None if on(&|t| matches!(t, Target::NewPipeline(n) if *n == i)) => {
                    new_pipelines.push(pipelines.len());
                    pipelines.push(answer.clone());
                }
                None => {}
            }
        }
        // Removals not ticked: the pipeline stays where it was.
        for (i, old) in self.before.pipelines.iter().enumerate() {
            let removed = !self.after.pipelines.iter().any(|p| p.id == old.id);
            if removed && !on(&|t| matches!(t, Target::RemovedPipeline(n) if *n == i)) {
                let at = i.min(pipelines.len());
                for index in &mut new_pipelines {
                    if *index >= at {
                        *index += 1;
                    }
                }
                pipelines.insert(at, old.clone());
            }
        }
        // A new pipeline gets an id of its own (the model may reuse one),
        // and its steps theirs.
        let mut next = pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
        for &index in &new_pipelines {
            let taken = pipelines
                .iter()
                .enumerate()
                .any(|(j, p)| j != index && p.id == pipelines[index].id);
            if taken {
                pipelines[index].id = PipelineId(next);
                next += 1;
            }
            let pipeline = &mut pipelines[index];
            assign_step_ids(&mut pipeline.steps);
            for step in &pipeline.steps {
                marks.insert((pipeline.id, step.id), Mark::New);
            }
        }
        project.pipelines = pipelines;
        (project, marks)
    }

    /// `old` with the ticked changes of `answer` (same pipeline id): the
    /// pipeline, the indices of its new steps and the ids of its changed
    /// ones.
    fn merge(
        &self,
        old: &PipelineSettings,
        answer: &PipelineSettings,
        on: &dyn Fn(&dyn Fn(&Target) -> bool) -> bool,
    ) -> (PipelineSettings, Vec<usize>, Vec<StepId>) {
        let id = old.id;
        let mut pipeline = if on(&|t| matches!(t, Target::PipelineProps(p) if *p == id)) {
            answer.clone()
        } else {
            old.clone()
        };
        let olds: HashMap<StepId, &PipelineStepSettings> = known_steps(old);
        let mut steps: Vec<PipelineStepSettings> = Vec::new();
        let mut is_new = Vec::new();
        let mut changed = Vec::new();
        for (i, step) in answer.steps.iter().enumerate() {
            match olds.get(&step.id).filter(|_| is_known(step, answer, i)) {
                Some(previous) => {
                    let ticked = on(
                        &|t| matches!(t, Target::ChangedStep(p, s) if *p == id && *s == step.id),
                    );
                    if ticked {
                        changed.push(step.id);
                        steps.push(step.clone());
                    } else {
                        steps.push((*previous).clone());
                    }
                    is_new.push(false);
                }
                None => {
                    if on(&|t| matches!(t, Target::NewStep(p, n) if *p == id && *n == i)) {
                        let mut step = step.clone();
                        // A fresh id: the model's may be missing or taken.
                        step.id = StepId::UNASSIGNED;
                        steps.push(step);
                        is_new.push(true);
                    }
                }
            }
        }
        // Removals not ticked: after the step that was before them.
        let kept_ids = kept_steps(old, answer);
        for (i, step) in old.steps.iter().enumerate() {
            let removed = !kept_ids.contains(&step.id);
            if removed
                && !on(&|t| matches!(t, Target::RemovedStep(p, s) if *p == id && *s == step.id))
            {
                let at = old.steps[..i]
                    .iter()
                    .rev()
                    .find_map(|prev| steps.iter().position(|s| s.id == prev.id))
                    .map_or(0, |p| p + 1);
                steps.insert(at, step.clone());
                is_new.insert(at, false);
            }
        }
        assign_step_ids(&mut steps);
        pipeline.steps = steps;
        let new_steps = is_new
            .iter()
            .enumerate()
            .filter_map(|(i, &n)| n.then_some(i))
            .collect();
        (pipeline, new_steps, changed)
    }
}

/// The pipeline of `before` that pipeline `i` of `answer` is: the one with
/// its id, if it is the first of the answer with that id.
fn known_pipeline<'a>(
    before: &'a ProjectSettings,
    answer: &ProjectSettings,
    i: usize,
) -> Option<&'a PipelineSettings> {
    let id = answer.pipelines[i].id;
    if answer.pipelines.iter().position(|p| p.id == id) != Some(i) {
        return None;
    }
    before.pipelines.iter().find(|p| p.id == id)
}

/// The steps of `pipeline` by id - those with one (an unassigned or
/// repeated id names no step).
fn known_steps(pipeline: &PipelineSettings) -> HashMap<StepId, &PipelineStepSettings> {
    let mut seen = HashMap::new();
    let mut repeated = HashSet::new();
    for step in &pipeline.steps {
        if seen.insert(step.id, step).is_some() {
            repeated.insert(step.id);
        }
    }
    seen.retain(|id, _| *id != StepId::UNASSIGNED && !repeated.contains(id));
    seen
}

/// The ids of the old steps `answer` keeps: those it has as known steps
/// (see [`is_known`]) and `old` names (see [`known_steps`]). Every other
/// old step - also one whose id is repeated - is removed, so it is put
/// back unless that removal is ticked.
fn kept_steps(old: &PipelineSettings, answer: &PipelineSettings) -> HashSet<StepId> {
    let olds = known_steps(old);
    answer
        .steps
        .iter()
        .enumerate()
        .filter(|(i, s)| is_known(s, answer, *i) && olds.contains_key(&s.id))
        .map(|(_, s)| s.id)
        .collect()
}

/// Whether step `i` of `answer` is the old step with its id: the first
/// step with that id, which is a real one.
fn is_known(step: &PipelineStepSettings, answer: &PipelineSettings, i: usize) -> bool {
    step.id != StepId::UNASSIGNED && answer.steps.iter().position(|s| s.id == step.id) == Some(i)
}

/// The changes of the steps (and the pipeline itself) between `old` and
/// `answer`, both the same pipeline.
fn step_changes(
    old: &PipelineSettings,
    answer: &PipelineSettings,
    changes: &mut Vec<(Change, Target)>,
) {
    let name = &answer.name;
    let mut old_props = json(old);
    let mut new_props = json(answer);
    for props in [&mut old_props, &mut new_props] {
        if let Value::Object(map) = props {
            map.remove("steps");
        }
    }
    if old_props != new_props {
        changes.push((
            change(
                ChangeKind::Changed,
                format!("Pipeline \u{201c}{name}\u{201d}"),
                name,
            ),
            Target::PipelineProps(old.id),
        ));
    }
    let olds = known_steps(old);
    for (i, step) in answer.steps.iter().enumerate() {
        match olds.get(&step.id).filter(|_| is_known(step, answer, i)) {
            Some(previous) => {
                let (before, after) = (json(*previous), json(step));
                if before != after {
                    let mut text = step_name(step);
                    let settings = changed_settings(&before, &after);
                    if !settings.is_empty() {
                        text = format!("{text} · {settings}");
                    }
                    changes.push((
                        change(ChangeKind::Changed, text, name),
                        Target::ChangedStep(old.id, step.id),
                    ));
                }
            }
            None => changes.push((
                change(ChangeKind::New, step_name(step), name),
                Target::NewStep(old.id, i),
            )),
        }
    }
    let kept = kept_steps(old, answer);
    for step in &old.steps {
        if !kept.contains(&step.id) {
            changes.push((
                change(ChangeKind::Removed, step_name(step), name),
                Target::RemovedStep(old.id, step.id),
            ));
        }
    }
}

fn change(kind: ChangeKind, text: String, pipeline: &str) -> Change {
    Change {
        kind,
        text,
        pipeline: pipeline.to_string(),
    }
}

/// "Rolling Ball", or a module's key.
fn step_name(step: &PipelineStepSettings) -> String {
    match &step.content {
        StepContent::Command(command) => command.name().to_string(),
        StepContent::Module(module) => module.key.clone(),
    }
}

/// The settings whose values differ, with the new value: "Radius 50 ·
/// Min Size 3" - at most two, then "…".
fn changed_settings(before: &Value, after: &Value) -> String {
    let mut found = Vec::new();
    leaves_changed("", before, after, &mut found);
    let shown: Vec<String> = found.iter().take(2).cloned().collect();
    let mut text = shown.join(" · ");
    if found.len() > 2 {
        text.push_str(" · …");
    }
    text
}

fn leaves_changed(key: &str, before: &Value, after: &Value, found: &mut Vec<String>) {
    match (before, after) {
        (Value::Object(b), Value::Object(a)) => {
            for (k, value) in a {
                leaves_changed(k, b.get(k).unwrap_or(&Value::Null), value, found);
            }
        }
        _ if before != after && key != "id" => {
            let value = match after {
                Value::String(s) => s.clone(),
                Value::Null => "-".into(),
                Value::Array(_) | Value::Object(_) => "…".into(),
                other => other.to_string(),
            };
            found.push(format!("{} {value}", words(key)));
        }
        _ => {}
    }
}

/// "minSize" → "Min Size".
fn words(key: &str) -> String {
    let mut text = String::new();
    for (i, c) in key.chars().enumerate() {
        if i == 0 {
            text.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            text.push(' ');
            text.push(c);
        } else if c == '_' {
            text.push(' ');
        } else {
            text.push(c);
        }
    }
    text
}

fn json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_cfg::load_project_settings_from_str;

    fn example() -> ProjectSettings {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/example.improj"
        );
        let mut project =
            load_project_settings_from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        // As the app loads it: every step has an id.
        for pipeline in &mut project.pipelines {
            assign_step_ids(&mut pipeline.steps);
        }
        project
    }

    /// The answer with step 1 of pipeline 0 changed, a copy of it added at
    /// the end (without id) and step 2 removed.
    fn answer(before: &ProjectSettings) -> ProjectSettings {
        let mut answer = before.clone();
        let steps = &mut answer.pipelines[0].steps;
        let mut changed = json(&steps[0]);
        changed["enabled"] = Value::Bool(!steps[0].enabled);
        steps[0] = serde_json::from_value(changed).unwrap();
        let mut added = steps[0].clone();
        added.id = StepId::UNASSIGNED;
        steps.remove(1);
        steps.push(added);
        answer
    }

    #[test]
    fn the_changes_are_listed_per_step() {
        let before = example();
        let proposal = Proposal::new(before.clone(), answer(&before));
        let kinds: Vec<ChangeKind> = proposal.changes().iter().map(|c| c.kind).collect();
        assert_eq!(
            kinds,
            [ChangeKind::Changed, ChangeKind::New, ChangeKind::Removed]
        );
        assert!(proposal.changes()[0].text.contains("Enabled"));
        assert!(Proposal::new(before.clone(), before).is_empty());
    }

    #[test]
    fn all_ticked_is_the_answer_none_ticked_the_project() {
        let before = example();
        let answer = answer(&before);
        let proposal = Proposal::new(before.clone(), answer.clone());

        let (none, marks) = proposal.apply(&[]);
        assert_eq!(json(&none), json(&before));
        assert!(marks.is_empty());

        let (all, marks) = proposal.apply(&[true, true, true]);
        let steps = &all.pipelines[0].steps;
        assert_eq!(steps.len(), answer.pipelines[0].steps.len());
        assert_eq!(steps[0].enabled, answer.pipelines[0].steps[0].enabled);
        let pid = all.pipelines[0].id;
        assert_eq!(marks.get(&(pid, steps[0].id)), Some(&Mark::Changed));
        let added = steps.last().unwrap();
        assert_ne!(added.id, StepId::UNASSIGNED);
        assert_eq!(marks.get(&(pid, added.id)), Some(&Mark::New));
        // The images are never the model's.
        assert_eq!(all.images.list.0.len(), before.images.list.0.len());
    }

    /// An unticked removal keeps the step where it was.
    #[test]
    fn an_unticked_removal_keeps_the_step_in_place() {
        let before = example();
        let proposal = Proposal::new(before.clone(), answer(&before));
        let (project, _) = proposal.apply(&[true, true, false]);
        let ids: Vec<StepId> = project.pipelines[0].steps.iter().map(|s| s.id).collect();
        let old: Vec<StepId> = before.pipelines[0].steps.iter().map(|s| s.id).collect();
        assert_eq!(&ids[..old.len()], &old[..]);
        assert_eq!(ids.len(), old.len() + 1);
    }

    /// A pipeline the model added with an id already taken is a new one,
    /// with an id of its own.
    #[test]
    fn a_new_pipeline_gets_an_id_of_its_own() {
        let before = example();
        let mut answer = before.clone();
        let mut extra = answer.pipelines[0].clone();
        extra.name = "Extra".into();
        answer.pipelines.push(extra);
        let proposal = Proposal::new(before.clone(), answer);
        let changes = proposal.changes();
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!(changes[0].kind, ChangeKind::New);
        assert!(changes[0].text.contains("Extra"));

        let (project, marks) = proposal.apply(&[true]);
        let ids: HashSet<PipelineId> = project.pipelines.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), before.pipelines.len() + 1);
        let new = project.pipelines.last().unwrap();
        assert!(
            new.steps
                .iter()
                .all(|s| marks.get(&(new.id, s.id)) == Some(&Mark::New))
        );
    }

    /// The classes and the modules each one change: ticked they are the
    /// answer's, else the project's.
    #[test]
    fn classes_and_modules_are_one_change_each() {
        let before = example();
        let mut with_module = json(&before);
        with_module["classification"]["classes"]
            .as_array_mut()
            .unwrap()
            .pop();
        with_module["modules"] = serde_json::json!([{
            "key": "MY_MODULE",
            "meta": {
                "name": "Mine", "shortDescription": "", "description": "",
                "creationTime": "2026-12-20T00:00:00Z"
            },
            "steps": [],
            "parameters": []
        }]);
        let answer: ProjectSettings = serde_json::from_value(with_module).unwrap();
        let proposal = Proposal::new(before.clone(), answer.clone());
        let changes = proposal.changes();
        let texts: Vec<&str> = changes.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["Classes", "Modules"]);
        assert!(
            changes
                .iter()
                .all(|c| c.kind == ChangeKind::Changed && c.pipeline.is_empty())
        );

        let (classes_only, marks) = proposal.apply(&[true, false]);
        assert_eq!(
            json(&classes_only.classification),
            json(&answer.classification)
        );
        assert_eq!(json(&classes_only.modules), json(&before.modules));
        assert!(marks.is_empty());
        let (modules_only, _) = proposal.apply(&[false, true]);
        assert_eq!(
            json(&modules_only.classification),
            json(&before.classification)
        );
        assert_eq!(json(&modules_only.modules), json(&answer.modules));
    }

    /// A pipeline the answer leaves out is a removal: ticked it's gone,
    /// else it stays in its place - a new pipeline after it.
    #[test]
    fn a_removed_pipeline_stays_in_place_unless_ticked() {
        let before = example();
        assert!(before.pipelines.len() >= 2);
        let mut answer = before.clone();
        let removed = answer.pipelines.remove(0);
        let mut extra = answer.pipelines[0].clone();
        extra.id = PipelineId(900);
        extra.name = "Extra".into();
        answer.pipelines.push(extra);
        let proposal = Proposal::new(before.clone(), answer);
        let changes = proposal.changes();
        let kinds: Vec<ChangeKind> = changes.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [ChangeKind::New, ChangeKind::Removed], "{changes:?}");
        assert_eq!(
            changes[1].text,
            format!("Pipeline \u{201c}{}\u{201d}", removed.name)
        );

        let (both, _) = proposal.apply(&[true, true]);
        let names: Vec<&str> = both.pipelines.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, [before.pipelines[1].name.as_str(), "Extra"]);

        let (kept, marks) = proposal.apply(&[true, false]);
        let names: Vec<&str> = kept.pipelines.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                removed.name.as_str(),
                before.pipelines[1].name.as_str(),
                "Extra"
            ]
        );
        // The new pipeline's steps are marked where it now is.
        let extra = &kept.pipelines[2];
        assert!(
            extra
                .steps
                .iter()
                .all(|s| marks.get(&(extra.id, s.id)) == Some(&Mark::New))
        );
    }

    /// The pipeline's own settings (its name) are a change of their own.
    #[test]
    fn a_renamed_pipeline_is_a_change_of_its_own() {
        let before = example();
        let mut answer = before.clone();
        answer.pipelines[0].name = "Renamed".into();
        let proposal = Proposal::new(before.clone(), answer);
        let changes = proposal.changes();
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!(changes[0].kind, ChangeKind::Changed);
        assert_eq!(changes[0].text, "Pipeline \u{201c}Renamed\u{201d}");
        assert_eq!(changes[0].pipeline, "Renamed");
        assert_eq!(proposal.apply(&[true]).0.pipelines[0].name, "Renamed");
        assert_eq!(
            proposal.apply(&[false]).0.pipelines[0].name,
            before.pipelines[0].name
        );
    }

    /// A copy of a step that keeps the step's id is a new step, with an id
    /// of its own when ticked; the step itself is unchanged.
    #[test]
    fn a_copied_step_with_the_same_id_is_new() {
        let before = example();
        let mut answer = before.clone();
        let copy = answer.pipelines[0].steps[0].clone();
        answer.pipelines[0].steps.insert(1, copy);
        let proposal = Proposal::new(before.clone(), answer);
        let kinds: Vec<ChangeKind> = proposal.changes().iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [ChangeKind::New]);
        let (project, marks) = proposal.apply(&[true]);
        let steps = &project.pipelines[0].steps;
        assert_eq!(steps.len(), before.pipelines[0].steps.len() + 1);
        assert_eq!(steps[0].id, before.pipelines[0].steps[0].id);
        assert_ne!(steps[1].id, steps[0].id);
        let pid = project.pipelines[0].id;
        assert_eq!(marks.get(&(pid, steps[1].id)), Some(&Mark::New));
        assert_eq!(marks.get(&(pid, steps[0].id)), None);
    }

    /// A project whose steps repeat an id: an answer the same as the
    /// project, nothing ticked, must be the project.
    #[test]
    fn nothing_ticked_keeps_steps_with_a_repeated_id() {
        let mut before = example();
        let steps = &mut before.pipelines[0].steps;
        steps[1].id = steps[0].id;
        let proposal = Proposal::new(before.clone(), before.clone());
        let (project, _) = proposal.apply(&[]);
        assert_eq!(
            project.pipelines[0].steps.len(),
            before.pipelines[0].steps.len()
        );
    }

    /// At most two changed settings are named, with their new values.
    #[test]
    fn changed_settings_name_two_then_an_ellipsis() {
        let before = serde_json::json!({
            "id": 1, "radius": 5, "name": "a", "list": [1], "gone": 1, "nested": { "minSize": 1 }
        });
        let after = serde_json::json!({
            "id": 2, "radius": 50, "name": "b", "list": [2], "gone": null, "nested": { "minSize": 3 }
        });
        let mut found = Vec::new();
        leaves_changed("", &before, &after, &mut found);
        assert_eq!(
            found,
            ["Radius 50", "Name b", "List …", "Gone -", "Min Size 3"]
        );
        assert_eq!(changed_settings(&before, &after), "Radius 50 · Name b · …");
        let one = serde_json::json!({ "radius": 50 });
        assert_eq!(
            changed_settings(&serde_json::json!({ "radius": 5 }), &one),
            "Radius 50"
        );
        assert_eq!(words("sub_pixel"), "Sub pixel");
    }

    #[test]
    fn keys_read_as_words() {
        assert_eq!(words("minSize"), "Min Size");
        assert_eq!(words("radius"), "Radius");
    }
}
