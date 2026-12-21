//! # insert_cursor
//!
//! Where new steps go: the insertion cursor, one per pipeline (and per
//! module opened from it), kept in RAM while the app runs. A blue dot and
//! line in the Pipeline sidebar; a click between two steps or on a step
//! moves it. Add step, the AI assistant's "+" and its Add to pipeline
//! insert there, and each add moves it after the new step - several adds
//! come in the order they were made.
//!
//! It is kept by the step it follows, not by its position: a step inserted,
//! moved or removed above keeps it where it was. A step it follows that is
//! gone (an undo) puts it at the end, as a pipeline seen for the first
//! time.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-17
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::StepId;
use std::collections::HashMap;

/// The shown steps a cursor belongs to: the pipeline's id and the key of
/// the module opened from it (`None`: its own steps).
pub(super) type CursorKey = (u32, Option<String>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cursor {
    /// Before the first step.
    Start,
    /// After this step.
    After(StepId),
}

/// The cursors of all pipelines shown so far.
#[derive(Default)]
pub(super) struct Cursors(HashMap<CursorKey, Cursor>);

impl Cursors {
    /// After which of `ids` (the shown steps, in order) new steps go: -1
    /// before the first. Not placed yet, or after a step that's gone: the
    /// end.
    pub(super) fn after(&self, key: &CursorKey, ids: &[StepId]) -> i32 {
        let end = ids.len() as i32 - 1;
        match self.0.get(key) {
            Some(Cursor::Start) => -1,
            Some(Cursor::After(id)) => ids.iter().position(|s| s == id).map_or(end, |i| i as i32),
            None => end,
        }
    }

    /// Puts it after step `after` of `ids` (-1, or no steps: before the
    /// first; past the last: after the last).
    pub(super) fn place(&mut self, key: CursorKey, ids: &[StepId], after: i32) {
        let cursor = match usize::try_from(after) {
            Ok(i) if !ids.is_empty() => Cursor::After(ids[i.min(ids.len() - 1)]),
            _ => Cursor::Start,
        };
        self.0.insert(key, cursor);
    }

    /// Step `idx` of `ids` is about to be removed: a cursor after it goes
    /// after the step before it (the start for the first), not to the end -
    /// and a step id given again later must not take it.
    pub(super) fn removing(&mut self, key: &CursorKey, ids: &[StepId], idx: usize) {
        let Some(removed) = ids.get(idx) else {
            return;
        };
        if let Some(cursor) = self.0.get_mut(key)
            && *cursor == Cursor::After(*removed)
        {
            *cursor = match idx.checked_sub(1) {
                Some(before) => Cursor::After(ids[before]),
                None => Cursor::Start,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: u32) -> Vec<StepId> {
        (1..=n).map(StepId).collect()
    }

    #[test]
    fn a_new_pipeline_s_cursor_is_at_its_end() {
        let cursors = Cursors::default();
        assert_eq!(cursors.after(&(1, None), &ids(4)), 3);
        assert_eq!(cursors.after(&(1, None), &[]), -1);
    }

    #[test]
    fn the_cursor_stays_with_its_step_when_steps_come_or_go_above() {
        let mut cursors = Cursors::default();
        let key = (1, None);
        cursors.place(key.clone(), &ids(4), 1);
        // A step inserted before it: the cursor follows step 2.
        let more = vec![StepId(9), StepId(1), StepId(2), StepId(3), StepId(4)];
        assert_eq!(cursors.after(&key, &more), 2);
        cursors.place(key.clone(), &ids(4), -1);
        assert_eq!(cursors.after(&key, &ids(4)), -1);
        cursors.place(key.clone(), &ids(4), 99);
        assert_eq!(cursors.after(&key, &ids(4)), 3);
    }

    #[test]
    fn removing_the_step_before_the_cursor_moves_it_up_one() {
        let mut cursors = Cursors::default();
        let key = (1, None);
        cursors.place(key.clone(), &ids(4), 2);
        cursors.removing(&key, &ids(4), 2);
        let left = vec![StepId(1), StepId(2), StepId(4)];
        assert_eq!(cursors.after(&key, &left), 1);
        cursors.place(key.clone(), &left, 0);
        cursors.removing(&key, &left, 0);
        assert_eq!(cursors.after(&key, &left[1..]), -1);
    }

    #[test]
    fn each_pipeline_and_opened_module_keeps_its_own_cursor() {
        let mut cursors = Cursors::default();
        cursors.place((1, None), &ids(4), 0);
        cursors.place((1, Some("m".into())), &ids(3), -1);
        cursors.place((2, None), &ids(2), 1);
        assert_eq!(cursors.after(&(1, None), &ids(4)), 0);
        assert_eq!(cursors.after(&(1, Some("m".into())), &ids(3)), -1);
        assert_eq!(cursors.after(&(2, None), &ids(2)), 1);
    }
}
