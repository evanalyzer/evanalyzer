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

use crate::editor::ai_settings_controller::{
    CLAUDE_MODELS, EFFORTS, claude_model_name, effort_index,
};
use crate::editor::undo_redo_controller::UndoRedoController;
use crate::helper::markdown::{AnswerBlock, answer_blocks as split_answer};
use crate::helper::ui_thread;
use crate::{
    AiAssistantState, AiBlock, AiCard, AiChange, AiListItem, AiMessage, AiSource, AppWindow,
    UiState,
};
use evanalyzer_app::llm::proposal::{ChangeKind, Proposal};
use evanalyzer_app::llm::help::Source;
use evanalyzer_app::llm::{
    Message, PipelineGenerator, PipelineRequest, Requests, Role, figure, prompt, references,
};
use evanalyzer_app::user::{LlmConnectionKind, LlmSettings};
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

/// A chat message shown: 0 the user's, 1 an answer, 2 a note, 3 an error,
/// 4 what the requests of an answer took (tokens, time), 5 the manual's
/// pages an Ask's answer is made from.
const USER: i32 = 0;
const ANSWER: i32 = 1;
const NOTE: i32 = 2;
const ERROR: i32 = 3;
const USAGE: i32 = 4;
const SOURCES: i32 = 5;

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
    /// What each turn's requests took, by turn.
    usage: HashMap<i32, Requests>,
    /// The manual's pages each Ask was answered from, by turn.
    sources: HashMap<i32, Vec<Source>>,
    pending: Option<Pending>,
}

impl Chat {
    /// Shows under turn `turn`'s answer what its requests took.
    fn note_usage(&mut self, turn: i32, requests: Requests) {
        if requests.is_empty() {
            return;
        }
        self.shown.push((USAGE, requests.summary()));
        if let Some(warning) = requests.cut_warning() {
            self.shown.push((ERROR, warning));
        }
        self.usage.insert(turn, requests);
    }

    /// The latest turn's sources moved to its end: they come before the
    /// answer, and stay under it once it is there.
    fn sources_last(&mut self) {
        let start = self.shown.iter().rposition(|(k, _)| *k == USER).unwrap_or(0);
        if let Some(at) = self.shown[start..].iter().position(|(k, _)| *k == SOURCES) {
            let sources = self.shown.remove(start + at);
            self.shown.push(sources);
        }
    }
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
        requests: Requests,
    },
    Text {
        text: String,
        requests: Requests,
    },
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
        show_model(&state, &self.app_state.llm_settings());
        let this = self.clone();
        state.on_pick_model(move |i| this.pick_model(i));
        let this = self.clone();
        state.on_pick_effort(move |i| this.pick_effort(i));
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

    /// The model chip's menu: entry `index` - a Claude connection's model
    /// or a server's (once it has a model). Saved at once.
    fn pick_model(&self, index: i32) {
        let mut settings = self.app_state.llm_settings();
        let Some((id, model)) = usize::try_from(index)
            .ok()
            .and_then(|i| chip_entries(&settings).into_iter().nth(i))
        else {
            return;
        };
        let Some(connection) = settings.connection_mut(&id) else {
            return;
        };
        match (&mut connection.kind, model) {
            (LlmConnectionKind::Claude(claude), Some(model)) => {
                if claude.model != model {
                    if let Some(offered) = CLAUDE_MODELS.iter().find(|m| m.0 == model) {
                        claude.refusal_fallback = offered.2;
                    }
                    claude.model = model;
                }
            }
            (LlmConnectionKind::OpenAiCompatible(server), _) if !server.model.trim().is_empty() => {
            }
            _ => return,
        }
        settings.active = id;
        self.save_model(settings);
    }

    /// The model chip's thinking level (0 Low … 3 Max), a Claude
    /// connection's only.
    fn pick_effort(&self, index: i32) {
        let Some(level) = usize::try_from(index).ok().and_then(|i| EFFORTS.get(i)) else {
            return;
        };
        let mut settings = self.app_state.llm_settings();
        let Some(id) = settings.active_connection().map(|c| c.id.clone()) else {
            return;
        };
        let Some(connection) = settings.connection_mut(&id) else {
            return;
        };
        let LlmConnectionKind::Claude(claude) = &mut connection.kind else {
            return;
        };
        claude.effort = level.to_string();
        self.save_model(settings);
    }

    fn save_model(&self, settings: LlmSettings) {
        if settings != self.app_state.llm_settings() {
            self.app_state.save_llm_settings(settings.clone());
        }
        if let Some(ui) = self.ui.upgrade() {
            show_model(&ui.global::<AiAssistantState>(), &settings);
        }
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
        show_model(&state, &self.app_state.llm_settings());
        // A new prompt goes from the project without the preview.
        self.discard_quietly();

        let generator = (self.make_generator)(&self.app_state);
        // Without a model an Ask still shows the manual's pages.
        let search_only = generator.is_err() && mode == Mode::Ask;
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
        let generator = generator.ok();
        if generator.is_none() && !search_only {
            return;
        }

        let project = self.app_state.get_project().settings.clone();
        let history = self.chat.lock().expect("Poisoned").history.clone();
        let budget = self.app_state.llm_settings().active_connection().map_or(
            evanalyzer_app::llm::Budget::UNLIMITED,
            evanalyzer_app::llm::budget,
        );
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
            let answer = match (mode, generator) {
                (Mode::Build, Some(generator)) => {
                    generator.build(&request).map(|built| Answer::Built {
                        project: built.project,
                        note: built.note,
                        requests: built.requests,
                    })
                }
                (Mode::Ask, generator) => {
                    let chat = prompt::ask(&request);
                    // The pages are shown while the model answers.
                    if let Ok(chat) = &chat {
                        let sources = chat.sources.clone();
                        let this = this.clone();
                        ui_thread::invoke_from_event_loop(move || {
                            this.found(generation, sources);
                        })
                        .ok();
                    }
                    let Some(generator) = generator else {
                        return;
                    };
                    chat.and_then(|chat| generator.answer(chat))
                        .map(|asked| Answer::Text {
                            text: asked.text,
                            requests: asked.requests,
                        })
                }
                (Mode::Build, None) => return,
            }
            .map_err(|e| e.to_string());
            ui_thread::invoke_from_event_loop(move || {
                this.answered(generation, prompt, answer);
            })
            .ok();
        });
    }

    /// The manual's pages for request `generation`, before its answer.
    fn found(&self, generation: u64, sources: Vec<Source>) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if chat.generation != generation || sources.is_empty() {
                return;
            }
            let turn = chat.shown.iter().filter(|(k, _)| *k == USER).count() as i32 - 1;
            chat.sources.insert(turn, sources);
            chat.shown.push((SOURCES, String::new()));
        }
        self.push();
    }

    /// The model answered request `generation`.
    fn answered(&self, generation: u64, prompt: String, answer: Result<Answer, String>) {
        let preview = {
            let mut chat = self.chat.lock().expect("Poisoned");
            if chat.generation != generation || !chat.busy {
                return;
            }
            chat.busy = false;
            // The turn this answers: its prompt is shown already.
            let turn = chat.shown.iter().filter(|(k, _)| *k == USER).count() as i32 - 1;
            let preview = match answer {
                Err(e) => {
                    chat.shown.push((ERROR, e));
                    None
                }
                Ok(Answer::Text { text, requests }) => {
                    chat.history.push(Message::new(Role::User, prompt));
                    chat.history
                        .push(Message::new(Role::Assistant, text.clone()));
                    chat.shown.push((ANSWER, text));
                    chat.note_usage(turn, requests);
                    None
                }
                Ok(Answer::Built {
                    project,
                    note,
                    requests,
                }) => {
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
                    chat.note_usage(turn, requests);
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
            };
            chat.sources_last();
            preview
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
            chat.usage.clear();
            chat.sources.clear();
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
                    sources: match (m.kind, chat.sources.get(&m.turn)) {
                        (SOURCES, Some(found)) => source_cards(found),
                        _ => ModelRc::default(),
                    },
                    turn: m.turn,
                    fold: m.fold,
                    prompt: m.prompt.into(),
                    // Under the answer: each request; a folded prompt: the
                    // turn's tokens.
                    detail: match (m.kind, chat.usage.get(&m.turn)) {
                        (USAGE, Some(r)) => r.details().into(),
                        (USER, Some(r)) => r.short().into(),
                        _ => SharedString::new(),
                    },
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

/// The manual's pages as cards, numbered as the answer cites them; a
/// command's figure decoded only now, for the turn shown.
fn source_cards(sources: &[Source]) -> ModelRc<AiSource> {
    let cards: Vec<AiSource> = sources
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let image = s
                .image
                .and_then(figure)
                .and_then(|svg| slint::Image::load_from_svg_data(svg).ok());
            AiSource {
                number: n as i32 + 1,
                title: s.title.as_str().into(),
                section: s.section.as_str().into(),
                description: s.description.as_str().into(),
                url: s.url.as_str().into(),
                has_image: image.is_some(),
                image: image.unwrap_or_default(),
            }
        })
        .collect();
    ModelRc::new(VecModel::from(cards))
}

/// An answer in the parts the panel draws (see [`AnswerBlock`]).
fn answer_blocks(text: &str) -> ModelRc<AiBlock> {
    let block = |kind: i32, text: String, cards: Vec<AiCard>| AiBlock {
        kind,
        text: text.into(),
        cards: ModelRc::new(VecModel::from(cards)),
        ..Default::default()
    };
    let blocks: Vec<AiBlock> = split_answer(text)
        .into_iter()
        .map(|b| match b {
            AnswerBlock::Paragraph(t) => block(0, t, Vec::new()),
            AnswerBlock::Heading(t) => block(1, t, Vec::new()),
            AnswerBlock::List(items) => AiBlock {
                kind: 2,
                items: ModelRc::new(VecModel::from(
                    items
                        .into_iter()
                        .map(|i| AiListItem {
                            level: i.level as i32,
                            marker: i.marker.into(),
                            text: i.text.into(),
                        })
                        .collect::<Vec<_>>(),
                )),
                ..Default::default()
            },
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

/// The generator of the connection in use, with this computer's key.
fn settings_generator(app_state: &UiState) -> Result<Box<dyn PipelineGenerator>, String> {
    let keys = app_state
        .local_backend()
        .load_llm_keys()
        .map_err(|e| format!("The API keys couldn't be read: {e}"))?;
    let settings = app_state.llm_settings();
    evanalyzer_app::llm::generator(&settings, None, None, &keys).map_err(|e| {
        let text = e.to_string();
        if text.contains("no API key") {
            let name = settings
                .active_connection()
                .map_or("Claude", |c| c.name.as_str());
            format!("No API key for {name} - add it in Settings › AI assistant.")
        } else {
            text
        }
    })
}

/// The model chip's menu entries in order: per connection, a Claude
/// connection's models (`Some`) or a server's one model (`None`).
fn chip_entries(settings: &LlmSettings) -> Vec<(String, Option<String>)> {
    settings
        .connections
        .iter()
        .flat_map(|c| match &c.kind {
            LlmConnectionKind::Claude(_) => CLAUDE_MODELS
                .iter()
                .map(|m| (c.id.clone(), Some(m.0.to_string())))
                .collect::<Vec<_>>(),
            LlmConnectionKind::OpenAiCompatible(_) => vec![(c.id.clone(), None)],
        })
        .collect()
}

/// Shows the model asked on the composer's chip and in its menu: a
/// section per connection, its name as caption.
pub fn show_model(state: &AiAssistantState, settings: &LlmSettings) {
    let short = |name: &str| name.strip_prefix("Claude ").unwrap_or(name).to_string();
    let active = settings.active_connection();
    let mut names: Vec<SharedString> = Vec::new();
    let mut details: Vec<SharedString> = Vec::new();
    let mut captions: Vec<SharedString> = Vec::new();
    let mut selected = -1;
    for c in &settings.connections {
        let in_use = active.is_some_and(|a| a.id == c.id);
        match &c.kind {
            LlmConnectionKind::Claude(claude) => {
                for (i, m) in CLAUDE_MODELS.iter().enumerate() {
                    if in_use && m.0 == claude.model {
                        selected = names.len() as i32;
                    }
                    captions.push(if i == 0 {
                        c.name.to_uppercase().into()
                    } else {
                        "".into()
                    });
                    names.push(short(m.1).into());
                    details.push(["strongest", "faster", "cheapest"][i].into());
                }
            }
            LlmConnectionKind::OpenAiCompatible(server) => {
                if in_use {
                    selected = names.len() as i32;
                }
                captions.push(c.name.to_uppercase().into());
                let model = server.model.trim();
                names.push(model.into());
                details.push(if model.is_empty() {
                    "".into()
                } else {
                    // 16_384 → "16k", 128_000 → "128k".
                    let size = server.context_size;
                    // A whole thousand first: 128_000 is 125 × 1024 too.
                    let k = if size % 1000 == 0 {
                        size / 1000
                    } else {
                        size / 1024
                    };
                    format!("{} · {k}k", server_name(&server.base_url)).into()
                });
            }
        }
    }
    let (label, effort, claude) = match active.map(|a| &a.kind) {
        Some(LlmConnectionKind::Claude(claude)) => {
            let effort = effort_index(&claude.effort);
            let level = ["Low", "Medium", "High", "Max"][effort as usize];
            (
                format!("{} · {level}", short(&claude_model_name(&claude.model))),
                effort,
                true,
            )
        }
        _ => (provider_name(settings), 2, false),
    };
    let sections = captions.iter().filter(|c| !c.is_empty()).count() as i32;
    state.set_provider_name(provider_name(settings).into());
    state.set_model_label(label.into());
    state.set_model_names(ModelRc::new(VecModel::from(names)));
    state.set_model_details(ModelRc::new(VecModel::from(details)));
    state.set_model_captions(ModelRc::new(VecModel::from(captions)));
    state.set_model_sections(sections);
    state.set_model_selected(selected);
    state.set_effort(effort);
    state.set_effort_enabled(claude);
}

/// The model asked, as the panel's head shows it ("Claude Sonnet 5.5",
/// "qwen3:8b · local", "anthropic/claude-sonnet-4.5 · openrouter.ai"; ""
/// with no connection).
pub fn provider_name(settings: &LlmSettings) -> String {
    match settings.active_connection().map(|c| &c.kind) {
        Some(LlmConnectionKind::Claude(claude)) => claude_model_name(&claude.model),
        Some(LlmConnectionKind::OpenAiCompatible(s)) => {
            format!("{} · {}", s.model, server_name(&s.base_url))
        }
        None => String::new(),
    }
}

/// Where an OpenAI-compatible server runs: "local" on this computer, else
/// its host without port and a leading `api.` ("openrouter.ai",
/// "openai.com", "192.168.1.5").
pub(crate) fn server_name(base_url: &str) -> String {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or_default();
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let host = host.to_ascii_lowercase();
    if host == "localhost" || host == "::1" || host.starts_with("127.") {
        return "local".to_string();
    }
    host.strip_prefix("api.").unwrap_or(&host).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::test_support::{
        project_with_one_image, test_ui_window, ui_state_with_window,
    };
    use crate::editor::undo_redo_controller::tests::controller_for;
    use crate::helper::ui_thread::drain_ui_queue;
    use evanalyzer_app::llm::Message;
    use evanalyzer_app::llm::{Completion, LlmError, Tokens};
    use evanalyzer_app::project::utils::assign_step_ids;
    use evanalyzer_cfg::load_project_settings_from_str;
    use slint::Model;

    #[test]
    fn provider_name_names_model_and_server() {
        let mut settings = LlmSettings {
            active: "ollama".into(),
            ..Default::default()
        };
        assert_eq!(provider_name(&settings), "qwen3:8b · local");
        let LlmConnectionKind::OpenAiCompatible(server) = &mut settings.connections[1].kind else {
            panic!("not a server");
        };
        server.base_url = "https://openrouter.ai/api/v1".into();
        server.model = "anthropic/claude-sonnet-4.5".into();
        assert_eq!(
            provider_name(&settings),
            "anthropic/claude-sonnet-4.5 · openrouter.ai"
        );
        for (url, name) in [
            ("https://api.openai.com/v1", "openai.com"),
            ("http://127.0.0.1:8080/v1", "local"),
            ("http://[::1]:8080/v1", "local"),
            ("http://192.168.1.5:11434/v1", "192.168.1.5"),
            ("HTTP://LocalHost:11434/v1", "local"),
        ] {
            assert_eq!(server_name(url), name, "{url}");
        }
    }

    /// Answers with the given texts in turn and keeps every chat it got.
    #[derive(Clone, Default)]
    struct Fake {
        answers: Arc<Mutex<Vec<String>>>,
        chats: Arc<Mutex<Vec<Vec<Message>>>>,
        /// The tokens each request reports sent (default: none told).
        sent: Arc<Mutex<Option<u32>>>,
    }

    impl PipelineGenerator for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn complete(
            &self,
            messages: &[Message],
            _task: evanalyzer_app::llm::Task,
        ) -> Result<Completion, LlmError> {
            let sent = *self.sent.lock().unwrap();
            let tokens = Tokens {
                sent,
                cached: None,
                received: sent.map(|_| 500),
            };
            let reply = |text: String| Completion { text, tokens };
            // The first request of a Build, choosing its commands: none
            // chosen, not kept - the tests are about the answer.
            if messages
                .last()
                .is_some_and(|m| m.content.starts_with("Task: Choose commands"))
            {
                return Ok(reply("{\"commands\": []}".into()));
            }
            self.chats.lock().unwrap().push(messages.to_vec());
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() {
                return Err(LlmError::Backend("no more answers".into()));
            }
            Ok(reply(answers.remove(0)))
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

    /// The messages shown: the earlier turns, then the latest - without
    /// the usage lines (their time differs each run; tested on their own).
    fn messages(ui: &AppWindow) -> Vec<(i32, String)> {
        all_messages(ui)
            .into_iter()
            .filter(|m| m.kind != USAGE && m.kind != SOURCES)
            .map(|m| (m.kind, m.text.to_string()))
            .collect()
    }

    fn all_messages(ui: &AppWindow) -> Vec<AiMessage> {
        let state = ui.global::<AiAssistantState>();
        state
            .get_messages()
            .iter()
            .chain(state.get_latest().iter())
            .collect()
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

    /// What the requests took shows under the answer, each request in its
    /// tip; a folded turn shows its tokens.
    #[test]
    fn answers_show_what_their_requests_took() {
        let s = setup(&["Use a **Median**.".into(), "Radius 2.".into()]);
        *s.fake.sent.lock().unwrap() = Some(14_200);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller.send("How do I remove noise?");
        drain_ui_queue();
        let shown = all_messages(&s.ui);
        let usage = &shown[2];
        assert_eq!(usage.kind, USAGE);
        // An Ask takes one request: its pages are found without the model.
        assert!(
            usage.text.starts_with("1 request · 14.2k in · 500 out · "),
            "{}",
            usage.text
        );
        let lines: Vec<&str> = usage.detail.lines().collect();
        assert_eq!(lines.len(), 1, "{}", usage.detail);
        assert!(lines[0].starts_with("Ask: 14.2k in"), "{}", usage.detail);

        s.controller.send("Which radius?");
        drain_ui_queue();
        let folded = &all_messages(&s.ui)[0];
        assert_eq!((folded.kind, folded.fold), (USER, 1));
        assert_eq!(folded.detail, "14.2k in · 500 out");
    }

    #[test]
    fn build_answer_shows_its_requests() {
        let s = setup(&[]);
        *s.fake.answers.lock().unwrap() = vec![build_answer(&s.app_state)];
        *s.fake.sent.lock().unwrap() = Some(9_000);
        build(&s);
        let shown = all_messages(&s.ui);
        let usage = shown
            .iter()
            .find(|m| m.kind == USAGE)
            .expect("a usage line");
        // Choosing the commands and building: two requests.
        assert!(
            usage
                .text
                .starts_with("2 requests · 18.0k in · 1.0k out · "),
            "{}",
            usage.text
        );
        let labels: Vec<&str> = usage
            .detail
            .lines()
            .map(|l| l.split(':').next().unwrap())
            .collect();
        assert_eq!(labels, ["Choose commands", "Build"]);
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
        // Prompt, answer and what its request took (and the manual's pages).
        let latest: Vec<i32> = state
            .get_latest()
            .iter()
            .map(|m| m.kind)
            .filter(|&k| k != SOURCES)
            .collect();
        assert_eq!(latest, [USER, ANSWER, USAGE], "the latest turn apart");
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

    /// An Ask shows the manual's pages it is answered from as cards
    /// under the answer: numbered, with address and command figure.
    #[test]
    fn ask_shows_the_manual_s_pages_under_the_answer() {
        let s = setup(&["Yes: **AI Cellpose Segmentation** [1].".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller.send("Is there a command which can run Cellpose?");
        drain_ui_queue();

        let kinds: Vec<i32> = state.get_latest().iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [USER, ANSWER, USAGE, SOURCES]);
        let found = state.get_latest().row_data(3).unwrap().sources;
        let cards: Vec<AiSource> = found.iter().collect();
        assert_eq!(cards[0].number, 1);
        let cellpose = cards
            .iter()
            .find(|c| c.title == "AI Cellpose Segmentation")
            .expect("the Cellpose page is found");
        assert!(cellpose.has_image, "its command figure");
        assert!(
            cellpose
                .url
                .starts_with("https://evanalyzer.org/commands/ai-segmentation/cellpose/")
        );
        // The model got the same pages, numbered.
        let chats = s.fake.chats.lock().unwrap();
        let last = &chats[0].last().unwrap().content;
        assert!(last.contains("=== [1] "), "{last}");

        s.controller.new_chat();
        assert_eq!(state.get_latest().row_count(), 0);
    }

    /// Without a working AI connection an Ask still shows the manual's
    /// pages, under the connection's error.
    #[test]
    fn ask_without_a_model_still_shows_the_manual_s_pages() {
        let ui = test_ui_window();
        let app_state = ui_state_with_window(&ui, project_with_one_image());
        let controller = Arc::new(AiAssistantController::with_generator(
            ui.as_weak(),
            app_state.clone(),
            controller_for(ui.as_weak(), app_state),
            Box::new(|_: &UiState| Err("No API key for Claude.".into())),
        ));
        controller.attach_callbacks();
        let state = ui.global::<AiAssistantState>();
        state.set_mode(1);
        controller.send("How do I save the project?");
        drain_ui_queue();

        let kinds: Vec<i32> = state.get_latest().iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [USER, ERROR, SOURCES]);
        assert!(!state.get_busy());
        // A Build without a model shows only the error.
        state.set_mode(0);
        controller.send("count nuclei");
        drain_ui_queue();
        let kinds: Vec<i32> = state.get_latest().iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [USER, ERROR]);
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
    /// The model chip's menu saves a model and a thinking level at once;
    /// a section per connection; a server is offered once it has a model,
    /// and has no level of its own.
    #[test]
    fn model_chip_switches_model_and_thinking() {
        use evanalyzer_app::user::{LlmConnection, OpenAiSettings};
        let s = setup(&[]);
        let state = s.ui.global::<AiAssistantState>();
        let mut settings = LlmSettings::default();
        let LlmConnectionKind::OpenAiCompatible(server) = &mut settings.connections[1].kind else {
            panic!("not a server");
        };
        server.model = String::new();
        s.app_state.save_llm_settings(settings);
        s.controller.pick_model(1);
        assert_eq!(state.get_model_label(), "Sonnet 5.5 · High");
        assert_eq!(state.get_model_selected(), 1);
        assert!(state.get_effort_enabled());

        s.controller.pick_effort(3);
        s.controller.pick_model(2);
        let claude = s.app_state.llm_settings().connections[0].kind.clone();
        let LlmConnectionKind::Claude(claude) = claude else {
            panic!("not Claude");
        };
        assert_eq!(claude.effort, "max");
        assert_eq!(claude.model, "claude-haiku-5-5");
        assert!(!claude.refusal_fallback);
        assert_eq!(state.get_model_label(), "Haiku 5.5 · Max");

        // No model on the server: offered as "", picking it changes nothing.
        let names = state.get_model_names();
        assert_eq!(names.row_count(), 4);
        assert_eq!(names.row_data(3).unwrap(), "");
        s.controller.pick_model(3);
        assert_eq!(s.app_state.llm_settings().active, "claude");

        let mut settings = s.app_state.llm_settings();
        let LlmConnectionKind::OpenAiCompatible(server) = &mut settings.connections[1].kind else {
            panic!("not a server");
        };
        server.model = "qwen3:8b".into();
        settings.connections.push(LlmConnection::new(
            "openai",
            "ChatGPT",
            LlmConnectionKind::OpenAiCompatible(OpenAiSettings {
                base_url: "https://api.openai.com/v1".into(),
                model: "gpt-5.2".into(),
                context_size: 128_000,
                ..Default::default()
            }),
        ));
        s.app_state.save_llm_settings(settings);
        s.controller.pick_model(3);
        assert_eq!(s.app_state.llm_settings().active, "ollama");
        assert_eq!(state.get_model_label(), "qwen3:8b · local");
        assert_eq!(state.get_model_selected(), 3);
        assert!(!state.get_effort_enabled());
        let captions: Vec<String> = state
            .get_model_captions()
            .iter()
            .map(|c| c.to_string())
            .collect();
        assert_eq!(captions, ["CLAUDE", "", "", "OLLAMA", "CHATGPT"]);
        assert_eq!(state.get_model_sections(), 3);

        s.controller.pick_model(4);
        assert_eq!(s.app_state.llm_settings().active, "openai");
        assert_eq!(state.get_model_label(), "gpt-5.2 · openai.com");
        assert_eq!(
            state.get_model_details().row_data(4).unwrap(),
            "openai.com · 128k"
        );
        // Thinking is Claude's only.
        s.controller.pick_effort(0);
        assert_eq!(state.get_model_label(), "gpt-5.2 · openai.com");
    }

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
        let row =
            |t: &str, turn, fold, prompt: &str| (t.to_string(), turn, fold, prompt.to_string());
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
