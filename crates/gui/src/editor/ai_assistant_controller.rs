//! # ai_assistant_controller
//!
//! The AI assistant panel (design canvas "LLM in the UI", board B3). Ask
//! answers a question about EVAnalyzer, image processing or the project;
//! Build changes the project's pipelines.
//!
//! A Build answer becomes a preview in the project itself, so the
//! Pipelines panel shows it with its changed and new steps marked: its
//! changes are listed with a tick each, a tick rewrites the preview, Apply
//! keeps it, Discard restores the project. The preview is one undo step -
//! after Apply, Ctrl+Z takes the whole answer back.
//!
//! The model is asked off the UI thread; Stop forgets the request (its
//! answer is dropped when it comes).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::editor::undo_redo_controller::UndoRedoController;
use crate::helper::markdown::{AnswerBlock, answer_blocks as split_answer};
use crate::helper::ui_thread;
use crate::{AiAssistantState, AiBlock, AiCard, AiChange, AiMessage, AppWindow, UiState};
use evanalyzer_app::llm::proposal::{ChangeKind, Proposal};
use evanalyzer_app::llm::{Message, PipelineGenerator, PipelineRequest, Role, references};
use evanalyzer_app::user::{LlmProvider, LlmSettings};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// A message as the panel shows it: in its turn, folded or not.
#[derive(Debug, PartialEq)]
struct Shown<'a> {
    kind: i32,
    text: &'a str,
    turn: i32,
    /// For a prompt: 0 the latest turn's, 1 folded, 2 unfolded.
    fold: i32,
    /// The turn's prompt, for what came back ("" for a prompt).
    prompt: &'a str,
}

/// The messages in their turns (a prompt starts one). An earlier turn not
/// in `open` shows only its prompt, folded; the latest is always open.
fn shown_messages<'a>(shown: &'a [(i32, String)], open: &BTreeSet<i32>) -> Vec<Shown<'a>> {
    let last = shown.iter().filter(|(k, _)| *k == USER).count() as i32 - 1;
    let mut out = Vec::with_capacity(shown.len());
    let mut turn = -1;
    let mut prompt = "";
    for (kind, text) in shown {
        if *kind == USER {
            turn += 1;
            prompt = text;
        }
        let folded = turn < last && !open.contains(&turn);
        let fold = match (*kind == USER, turn < last, folded) {
            (false, _, _) | (true, false, _) => 0,
            (true, true, true) => 1,
            (true, true, false) => 2,
        };
        if folded && *kind != USER {
            continue;
        }
        out.push(Shown {
            kind: *kind,
            text,
            turn: turn.max(0),
            fold,
            prompt: if *kind == USER { "" } else { prompt },
        });
    }
    out
}

/// Makes the generator a request is sent to (the settings' provider; a
/// fake one in tests).
type MakeGenerator = dyn Fn(&UiState) -> Result<Box<dyn PipelineGenerator>, String> + Send + Sync;

/// A chat message shown: 0 the user's, 1 an answer, 2 a note, 3 an error.
const USER: i32 = 0;
const ANSWER: i32 = 1;
const NOTE: i32 = 2;
const ERROR: i32 = 3;

pub struct AiAssistantController {
    ui: slint::Weak<AppWindow>,
    app_state: Arc<UiState>,
    undo_redo: Arc<UndoRedoController>,
    make_generator: Box<MakeGenerator>,
    chat: Mutex<Chat>,
}

#[derive(Default)]
struct Chat {
    /// Counts the requests: an answer for an older one (stopped) is dropped.
    generation: u64,
    busy: bool,
    /// What the model saw: the prompts and its answers, alternating.
    history: Vec<Message>,
    shown: Vec<(i32, String)>,
    /// Earlier turns unfolded by the user; the latest is always open.
    open_turns: BTreeSet<i32>,
    pending: Option<Pending>,
}

/// A Build answer shown as a preview in the project.
struct Pending {
    proposal: Proposal,
    ticked: Vec<bool>,
    /// The project's pipelines, modules and classes as the preview wrote
    /// them - differing ones were edited by the user since.
    preview: serde_json::Value,
}

/// What a request asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Build,
    Ask,
}

/// What came back from the model.
enum Answer {
    Built {
        project: ProjectSettings,
        note: String,
    },
    Text(String),
}

impl AiAssistantController {
    pub fn new(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        undo_redo: Arc<UndoRedoController>,
    ) -> Self {
        Self::with_generator(ui, app_state, undo_redo, Box::new(settings_generator))
    }

    fn with_generator(
        ui: slint::Weak<AppWindow>,
        app_state: Arc<UiState>,
        undo_redo: Arc<UndoRedoController>,
        make_generator: Box<MakeGenerator>,
    ) -> Self {
        Self {
            ui,
            app_state,
            undo_redo,
            make_generator,
            chat: Mutex::new(Chat::default()),
        }
    }

    pub fn attach_callbacks(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        state.set_provider_name(provider_name(&self.app_state.llm_settings()).into());
        let this = self.clone();
        state.on_send(move |text| this.send(text.as_str()));
        let this = self.clone();
        state.on_stop(move || this.stop());
        let this = self.clone();
        state.on_toggle_change(move |i| this.toggle(i as usize));
        let this = self.clone();
        state.on_apply(move || this.apply());
        let this = self.clone();
        state.on_discard(move || this.discard());
        let this = self.clone();
        state.on_new_chat(move || this.new_chat());
        let this = self.clone();
        state.on_toggle_turn(move |turn| this.toggle_turn(turn));
    }

    /// Folds or unfolds an earlier turn (the latest stays open).
    fn toggle_turn(&self, turn: i32) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if !chat.open_turns.remove(&turn) {
                chat.open_turns.insert(turn);
            }
        }
        self.push();
    }

    /// Sends `text` as Build or Ask, as the panel's switch is.
    fn send(self: &Arc<Self>, text: &str) {
        let prompt = text.trim().to_string();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        if prompt.is_empty() || self.chat.lock().expect("Poisoned").busy {
            return;
        }
        let mode = if state.get_mode() == 0 {
            Mode::Build
        } else {
            Mode::Ask
        };
        state.set_provider_name(provider_name(&self.app_state.llm_settings()).into());
        // A new prompt goes from the project without the preview.
        self.discard_quietly();

        let generator = (self.make_generator)(&self.app_state);
        let generation = {
            let mut chat = self.chat.lock().expect("Poisoned");
            // Only the new turn is open.
            chat.open_turns.clear();
            chat.shown.push((USER, prompt.clone()));
            match &generator {
                Ok(_) => {
                    chat.generation += 1;
                    chat.busy = true;
                }
                Err(e) => chat.shown.push((ERROR, e.clone())),
            }
            chat.generation
        };
        state.set_draft(SharedString::new());
        self.push();
        let Ok(generator) = generator else {
            return;
        };

        let project = self.app_state.get_project().settings.clone();
        let history = self.chat.lock().expect("Poisoned").history.clone();
        let budget = evanalyzer_app::llm::budget(&self.app_state.llm_settings(), None);
        let this = self.clone();
        ui_thread::spawn(move || {
            let request = PipelineRequest {
                user_prompt: &prompt,
                references: references(),
                project: Some(&project),
                examples: &[],
                history: &history,
                context: "",
                budget,
            };
            let answer = match mode {
                Mode::Build => generator.build(&request).map(|built| Answer::Built {
                    project: built.project,
                    note: built.note,
                }),
                Mode::Ask => generator.ask(&request).map(Answer::Text),
            }
            .map_err(|e| e.to_string());
            ui_thread::invoke_from_event_loop(move || {
                this.answered(generation, prompt, answer);
            })
            .ok();
        });
    }

    /// The model answered request `generation`.
    fn answered(&self, generation: u64, prompt: String, answer: Result<Answer, String>) {
        let preview = {
            let mut chat = self.chat.lock().expect("Poisoned");
            if chat.generation != generation || !chat.busy {
                return;
            }
            chat.busy = false;
            match answer {
                Err(e) => {
                    chat.shown.push((ERROR, e));
                    None
                }
                Ok(Answer::Text(text)) => {
                    chat.history.push(Message::new(Role::User, prompt));
                    chat.history
                        .push(Message::new(Role::Assistant, text.clone()));
                    chat.shown.push((ANSWER, text));
                    None
                }
                Ok(Answer::Built { project, note }) => {
                    // The model sees its note again, not the whole project:
                    // the next request carries the project as it is then.
                    let said = if note.is_empty() {
                        "I changed the project.".to_string()
                    } else {
                        note.clone()
                    };
                    chat.history.push(Message::new(Role::User, prompt));
                    chat.history.push(Message::new(Role::Assistant, said));
                    if !note.is_empty() {
                        chat.shown.push((ANSWER, note));
                    }
                    let current = self.app_state.get_project().settings.clone();
                    let proposal = Proposal::new(current, project);
                    if proposal.is_empty() {
                        chat.shown
                            .push((NOTE, "The answer changes nothing.".into()));
                        None
                    } else {
                        let ticked = vec![true; proposal.changes().len()];
                        Some((proposal, ticked))
                    }
                }
            }
        };
        if let Some((proposal, ticked)) = preview {
            // One undo step from the project before to the preview; the
            // ticks rewrite it within that step.
            self.app_state.begin_undo_step();
            let pending = self.write_preview(proposal, ticked, true);
            self.chat.lock().expect("Poisoned").pending = Some(pending);
            self.undo_redo.refresh_all_panels();
        }
        self.push();
    }

    /// Writes the preview with `ticked` into the project and marks its
    /// steps. `checkpoint`: the first write, which takes the undo step.
    fn write_preview(&self, proposal: Proposal, ticked: Vec<bool>, checkpoint: bool) -> Pending {
        let (project, marks) = proposal.apply(&ticked);
        {
            let mut current = if checkpoint {
                self.app_state.get_project_write()
            } else {
                self.app_state.get_project_runtime_write()
            };
            current.settings.pipelines = project.pipelines;
            current.settings.modules = project.modules;
            current.settings.classification = project.classification;
        }
        self.app_state.mark_dirty();
        self.app_state.set_ai_marks(marks);
        Pending {
            proposal,
            ticked,
            preview: self.edited_part(),
        }
    }

    /// What a preview writes, to see whether the user changed it since.
    fn edited_part(&self) -> serde_json::Value {
        let project = self.app_state.get_project();
        let s = &project.settings;
        serde_json::to_value((&s.pipelines, &s.modules, &s.classification))
            .unwrap_or(serde_json::Value::Null)
    }

    /// Takes the pending proposal if the project still shows its preview.
    /// Edited since: the proposal ends there (the edits stay) and `None`.
    fn take_unedited(&self) -> Option<Pending> {
        let pending = self.chat.lock().expect("Poisoned").pending.take()?;
        if pending.preview == self.edited_part() {
            return Some(pending);
        }
        self.app_state.set_ai_marks(HashMap::new());
        self.say(
            NOTE,
            "The pipelines were changed since - the preview stays as it is.",
        );
        self.undo_redo.refresh_all_panels();
        None
    }

    fn toggle(&self, index: usize) {
        let Some(mut pending) = self.take_unedited() else {
            self.push();
            return;
        };
        if let Some(tick) = pending.ticked.get_mut(index) {
            *tick = !*tick;
        }
        let pending = self.write_preview(pending.proposal, pending.ticked, false);
        self.chat.lock().expect("Poisoned").pending = Some(pending);
        self.undo_redo.refresh_all_panels();
        self.push();
    }

    fn apply(&self) {
        if self.chat.lock().expect("Poisoned").pending.take().is_some() {
            self.app_state.set_ai_marks(HashMap::new());
            self.say(NOTE, "Applied. Undo takes it back.");
            self.undo_redo.refresh_all_panels();
        }
        self.push();
    }

    fn discard(&self) {
        if self.discard_quietly() {
            self.say(NOTE, "Discarded.");
        }
        self.push();
    }

    /// Restores the project from before the preview; whether there was one.
    fn discard_quietly(&self) -> bool {
        let Some(_) = self.take_unedited() else {
            return false;
        };
        self.app_state.set_ai_marks(HashMap::new());
        if self.app_state.undo() {
            // The preview is gone for good, not a redo away.
            self.app_state.forget_redo();
        }
        self.undo_redo.refresh_all_panels();
        true
    }

    fn stop(&self) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if !chat.busy {
                return;
            }
            chat.busy = false;
            chat.generation += 1;
            chat.shown.push((NOTE, "Stopped.".into()));
        }
        self.push();
    }

    fn new_chat(&self) {
        self.discard_quietly();
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            chat.generation += 1;
            chat.busy = false;
            chat.history.clear();
            chat.shown.clear();
            chat.open_turns.clear();
        }
        self.push();
    }

    fn say(&self, kind: i32, text: &str) {
        self.chat
            .lock()
            .expect("Poisoned")
            .shown
            .push((kind, text.into()));
    }

    /// Shows the chat and the pending proposal in the panel.
    fn push(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        let chat = self.chat.lock().expect("Poisoned");
        let shown = shown_messages(&chat.shown, &chat.open_turns);
        let last_turn = shown.iter().map(|m| m.turn).max().unwrap_or(0);
        let (latest, earlier): (Vec<Shown>, Vec<Shown>) =
            shown.into_iter().partition(|m| m.turn == last_turn);
        let to_ui = |list: Vec<Shown>| -> Vec<AiMessage> {
            list.into_iter()
            .map(|m| AiMessage {
                kind: m.kind,
                text: m.text.into(),
                blocks: if m.kind == ANSWER {
                    answer_blocks(m.text)
                } else {
                    ModelRc::default()
                },
                turn: m.turn,
                fold: m.fold,
                prompt: m.prompt.into(),
            })
            .collect()
        };
        let messages = to_ui(earlier);
        let latest = to_ui(latest);
        let changes: Vec<AiChange> = chat
            .pending
            .as_ref()
            .map(|p| {
                p.proposal
                    .changes()
                    .into_iter()
                    .zip(p.ticked.iter())
                    .map(|(c, on)| AiChange {
                        text: c.text.into(),
                        pipeline: c.pipeline.into(),
                        kind: match c.kind {
                            ChangeKind::Changed => 0,
                            ChangeKind::New => 1,
                            ChangeKind::Removed => 2,
                        },
                        on: *on,
                    })
                    .collect()
            })
            .unwrap_or_default();
        state.set_busy(chat.busy);
        state.set_proposal(chat.pending.is_some());
        state.set_messages(ModelRc::new(VecModel::from(messages)));
        state.set_latest(ModelRc::new(VecModel::from(latest)));
        state.set_message_count(chat.shown.len() as i32);
        state.set_changes(ModelRc::new(VecModel::from(changes)));
    }
}

/// An answer in the parts the panel draws (see [`AnswerBlock`]).
fn answer_blocks(text: &str) -> ModelRc<AiBlock> {
    let block = |kind: i32, text: String, cards: Vec<AiCard>| AiBlock {
        kind,
        text: text.into(),
        cards: ModelRc::new(VecModel::from(cards)),
    };
    let blocks: Vec<AiBlock> = split_answer(text)
        .into_iter()
        .map(|b| match b {
            AnswerBlock::Paragraph(t) => block(0, t, Vec::new()),
            AnswerBlock::Heading(t) => block(1, t, Vec::new()),
            AnswerBlock::List(t) => block(2, t, Vec::new()),
            AnswerBlock::Code(t) => block(3, t, Vec::new()),
            AnswerBlock::Cards(cards) => block(
                4,
                String::new(),
                cards
                    .into_iter()
                    .map(|c| AiCard {
                        title: c.title.into(),
                        detail: c.detail.into(),
                        settings: c
                            .chips
                            .iter()
                            .map(|chip| format!("`{chip}`"))
                            .collect::<Vec<_>>()
                            .join("  ")
                            .into(),
                    })
                    .collect(),
            ),
        })
        .collect();
    ModelRc::new(VecModel::from(blocks))
}

/// The generator of the provider in the settings, with this computer's key.
fn settings_generator(app_state: &UiState) -> Result<Box<dyn PipelineGenerator>, String> {
    let keys = app_state
        .local_backend()
        .load_llm_keys()
        .map_err(|e| format!("The API keys couldn't be read: {e}"))?;
    evanalyzer_app::llm::generator(&app_state.llm_settings(), None, None, &keys).map_err(|e| {
        let text = e.to_string();
        if text.contains("no API key") {
            "No API key for Claude - add it in Settings › AI assistant.".to_string()
        } else {
            text
        }
    })
}

/// The model asked, as the panel's head shows it ("Claude Sonnet 5.5",
/// "local: qwen3-8b").
pub fn provider_name(settings: &LlmSettings) -> String {
    match settings.active {
        LlmProvider::Claude => {
            crate::editor::ai_settings_controller::claude_model_name(&settings.claude.model)
        }
        LlmProvider::OpenAiCompatible => format!("local: {}", settings.open_ai_compatible.model),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::test_support::{
        project_with_one_image, test_ui_window, ui_state_with_window,
    };
    use crate::editor::undo_redo_controller::tests::controller_for;
    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_app::llm::LlmError;
    use evanalyzer_app::llm::Message;
    use evanalyzer_app::project::utils::assign_step_ids;
    use evanalyzer_cfg::load_project_settings_from_str;
    use slint::Model;

    /// Answers with the given texts in turn and keeps every chat it got.
    #[derive(Clone, Default)]
    struct Fake {
        answers: Arc<Mutex<Vec<String>>>,
        chats: Arc<Mutex<Vec<Vec<Message>>>>,
    }

    impl PipelineGenerator for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn complete(
            &self,
            messages: &[Message],
            _task: evanalyzer_app::llm::Task,
        ) -> Result<String, LlmError> {
            // A Build's first request, choosing its commands: none chosen,
            // not counted - the tests are about the Build answer.
            if messages
                .last()
                .is_some_and(|m| m.content.starts_with("Task: Choose commands"))
            {
                return Ok("{\"commands\": []}".into());
            }
            self.chats.lock().unwrap().push(messages.to_vec());
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() {
                return Err(LlmError::Backend("no more answers".into()));
            }
            Ok(answers.remove(0))
        }
    }

    struct Setup {
        ui: AppWindow,
        app_state: Arc<UiState>,
        controller: Arc<AiAssistantController>,
        fake: Fake,
    }

    /// The example project open, the panel on a window, `answers` from the
    /// model.
    fn setup(answers: &[String]) -> Setup {
        let ui = test_ui_window();
        let app_state = ui_state_with_window(&ui, project_with_one_image());
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/example.improj"
        );
        let mut project =
            load_project_settings_from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for pipeline in &mut project.pipelines {
            assign_step_ids(&mut pipeline.steps);
        }
        {
            let mut current = app_state.get_project_runtime_write();
            current.settings.pipelines = project.pipelines;
            current.settings.modules = project.modules;
            current.settings.classification = project.classification;
        }
        let fake = Fake::default();
        *fake.answers.lock().unwrap() = answers.to_vec();
        let made = fake.clone();
        let controller = Arc::new(AiAssistantController::with_generator(
            ui.as_weak(),
            app_state.clone(),
            controller_for(ui.as_weak(), app_state.clone()),
            Box::new(move |_: &UiState| Ok(Box::new(made.clone()) as Box<dyn PipelineGenerator>)),
        ));
        controller.attach_callbacks();
        Setup {
            ui,
            app_state,
            controller,
            fake,
        }
    }

    /// The open project with its first step switched off and its second
    /// removed, as a Build answer.
    fn build_answer(app_state: &UiState) -> String {
        let mut answer = app_state.get_project().settings.clone();
        let steps = &mut answer.pipelines[0].steps;
        steps[0].enabled = !steps[0].enabled;
        steps.remove(1);
        format!(
            "Switched the first step off.\n```json\n{}\n```",
            serde_json::to_string(&answer).unwrap()
        )
    }

    fn build(s: &Setup) {
        s.ui.global::<AiAssistantState>().set_mode(0);
        s.controller.send("switch it off");
        drain_ui_queue();
    }

    /// The messages shown: the earlier turns, then the latest.
    fn messages(ui: &AppWindow) -> Vec<(i32, String)> {
        all_messages(ui)
            .into_iter()
            .map(|m| (m.kind, m.text.to_string()))
            .collect()
    }

    fn all_messages(ui: &AppWindow) -> Vec<AiMessage> {
        let state = ui.global::<AiAssistantState>();
        state.get_messages().iter().chain(state.get_latest().iter()).collect()
    }

    fn steps(app_state: &UiState) -> usize {
        app_state.get_project().settings.pipelines[0].steps.len()
    }

    #[test]
    fn a_build_answer_is_previewed_and_discard_restores_the_project() {
        let s = setup(&[]);
        *s.fake.answers.lock().unwrap() = vec![build_answer(&s.app_state)];
        let before = s.controller.edited_part();
        let count = steps(&s.app_state);
        build(&s);

        let state = s.ui.global::<AiAssistantState>();
        assert!(state.get_proposal());
        let changes: Vec<AiChange> = state.get_changes().iter().collect();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(changes.iter().all(|c| c.on));
        assert_eq!(
            steps(&s.app_state),
            count - 1,
            "the preview is in the project"
        );
        let pipeline = s.app_state.get_project().settings.pipelines[0].id;
        assert_eq!(
            s.app_state
                .ai_marks_of(pipeline)
                .values()
                .copied()
                .collect::<Vec<_>>(),
            vec![1]
        );
        assert_eq!(
            messages(&s.ui),
            vec![
                (USER, "switch it off".into()),
                (ANSWER, "Switched the first step off.".into())
            ]
        );

        s.controller.discard();
        drain_ui_queue();
        assert_eq!(s.controller.edited_part(), before);
        assert!(!state.get_proposal());
        assert!(s.app_state.ai_marks_of(pipeline).is_empty());
        assert!(!s.app_state.redo(), "a discarded preview is no redo step");
    }

    #[test]
    fn an_unticked_change_is_left_out_and_apply_is_one_undo_step() {
        let s = setup(&[]);
        *s.fake.answers.lock().unwrap() = vec![build_answer(&s.app_state)];
        let before = s.controller.edited_part();
        let count = steps(&s.app_state);
        build(&s);

        let state = s.ui.global::<AiAssistantState>();
        let removal = state
            .get_changes()
            .iter()
            .position(|c| c.kind == 2)
            .unwrap();
        s.controller.toggle(removal);
        assert_eq!(
            steps(&s.app_state),
            count,
            "the unticked removal is left out"
        );
        assert!(!state.get_changes().row_data(removal).unwrap().on);

        s.controller.apply();
        assert!(!state.get_proposal());
        assert_ne!(s.controller.edited_part(), before);
        assert!(s.app_state.undo());
        assert_eq!(
            s.controller.edited_part(),
            before,
            "one undo takes the answer back"
        );
    }

    #[test]
    fn an_edited_preview_is_not_discarded() {
        let s = setup(&[]);
        *s.fake.answers.lock().unwrap() = vec![build_answer(&s.app_state)];
        build(&s);
        s.app_state.get_project_write().settings.pipelines[0].name = "Mine".into();

        s.controller.discard();
        assert_eq!(s.app_state.get_project().settings.pipelines[0].name, "Mine");
        assert!(!s.ui.global::<AiAssistantState>().get_proposal());
        assert_eq!(messages(&s.ui).last().unwrap().0, NOTE);
    }

    #[test]
    fn ask_answers_and_the_next_question_carries_the_chat() {
        let s = setup(&["Use a **Median**.".into(), "Radius 2.".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller.send("How do I remove noise?");
        drain_ui_queue();
        s.controller.send("Which radius?");
        drain_ui_queue();

        // The first turn folded to its question, the latest open.
        assert_eq!(
            messages(&s.ui),
            vec![
                (USER, "How do I remove noise?".into()),
                (USER, "Which radius?".into()),
                (ANSWER, "Radius 2.".into()),
            ]
        );
        assert_eq!(all_messages(&s.ui)[0].fold, 1);
        assert_eq!(state.get_latest().row_count(), 2, "the latest turn apart");
        state.invoke_toggle_turn(0);
        assert_eq!(
            messages(&s.ui),
            vec![
                (USER, "How do I remove noise?".into()),
                (ANSWER, "Use a **Median**.".into()),
                (USER, "Which radius?".into()),
                (ANSWER, "Radius 2.".into()),
            ]
        );
        let answer = all_messages(&s.ui)[1].clone();
        assert_eq!(answer.prompt, "How do I remove noise?", "pinned above it");
        // An answer comes in parts to draw.
        let answer = state.get_messages().row_data(1).unwrap();
        let block = answer.blocks.row_data(0).unwrap();
        assert_eq!((answer.blocks.row_count(), block.kind), (1, 0));
        assert_eq!(block.text, "Use a **Median**.");
        let question = state.get_messages().row_data(0).unwrap();
        assert_eq!(question.blocks.row_count(), 0);
        let chats = s.fake.chats.lock().unwrap();
        let second = &chats[1];
        assert!(
            second
                .iter()
                .any(|m| m.role == Role::Assistant && m.content == "Use a **Median**.")
        );
        assert!(!state.get_busy());
        assert!(!state.get_proposal(), "Ask never changes the project");
    }

    #[test]
    fn a_stopped_request_drops_its_answer() {
        let s = setup(&["Too late.".into()]);
        s.ui.global::<AiAssistantState>().set_mode(1);
        s.controller.send("Hello?");
        s.controller.stop();
        drain_ui_queue();
        assert_eq!(
            messages(&s.ui),
            vec![(USER, "Hello?".into()), (NOTE, "Stopped.".into())]
        );
        assert!(!s.ui.global::<AiAssistantState>().get_busy());
    }

    #[test]
    fn a_failed_request_shows_its_error() {
        let s = setup(&[]);
        s.ui.global::<AiAssistantState>().set_mode(1);
        s.controller.send("Hello?");
        drain_ui_queue();
        let shown = messages(&s.ui);
        assert_eq!(shown[1].0, ERROR);
        assert!(shown[1].1.contains("no more answers"), "{shown:?}");
    }

    /// Earlier turns fold to their prompt unless opened; the latest stays
    /// open; what came back carries its prompt for the pinned bar.
    #[test]
    fn earlier_turns_fold_to_their_prompt() {
        let shown: Vec<(i32, String)> = [
            (USER, "q1"),
            (ANSWER, "a1"),
            (NOTE, "n1"),
            (USER, "q2"),
            (ANSWER, "a2"),
            (USER, "q3"),
            (ANSWER, "a3"),
        ]
        .into_iter()
        .map(|(k, t)| (k, t.to_string()))
        .collect();
        let rows = |open: &[i32]| -> Vec<(String, i32, i32, String)> {
            shown_messages(&shown, &open.iter().copied().collect())
                .into_iter()
                .map(|m| (m.text.to_string(), m.turn, m.fold, m.prompt.to_string()))
                .collect()
        };
        let row = |t: &str, turn, fold, prompt: &str| (t.to_string(), turn, fold, prompt.to_string());
        assert_eq!(
            rows(&[]),
            [
                row("q1", 0, 1, ""),
                row("q2", 1, 1, ""),
                row("q3", 2, 0, ""),
                row("a3", 2, 0, "q3"),
            ]
        );
        assert_eq!(
            rows(&[0]),
            [
                row("q1", 0, 2, ""),
                row("a1", 0, 0, "q1"),
                row("n1", 0, 0, "q1"),
                row("q2", 1, 1, ""),
                row("q3", 2, 0, ""),
                row("a3", 2, 0, "q3"),
            ]
        );
        // A note before any prompt belongs to no turn and stays.
        let early = vec![(NOTE, "hello".to_string())];
        assert_eq!(shown_messages(&early, &BTreeSet::new()).len(), 1);
    }
}
