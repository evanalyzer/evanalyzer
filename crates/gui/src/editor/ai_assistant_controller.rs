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
//! The commands an Ask's answer names (and those of the pages it cites)
//! become links in the answer and rows under it, as in Add step (design
//! canvas "AI assistant: add a found command to the pipeline", board F): a
//! command's details open in the panel, its "+" adds it to the shown
//! pipeline at its defaults - after the selected step, which the new one
//! becomes - and Undo takes the last one out again.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::editor::ai_pictures;
use crate::editor::ai_sent::{self, Key, LeftOut, Offered};
use crate::editor::ai_settings_controller::{
    CLAUDE_MODELS, EFFORTS, claude_model_name, effort_index,
};
use crate::editor::pipelines_controller::{LIBRARY_MODULE_PICKER_ID_BASE, to_command_def};
use crate::editor::undo_redo_controller::UndoRedoController;
use crate::helper::markdown::{AnswerBlock, answer_blocks as split_answer};
use crate::helper::ui_thread;
use crate::{
    AiAssistantState, AiBlock, AiCard, AiChange, AiCommand, AiListItem, AiMessage, AiModelChoice,
    AiPicture, AiSource, AppWindow, CommandDef, CommandPickerState, DialogType, FileRequest,
    GlobalAppState, ImageMetaData, PipelinesPanelState, UiState, ViewportState,
};
use evanalyzer_app::llm::help::Source;
use evanalyzer_app::llm::proposal::{ChangeKind, Proposal};
use evanalyzer_app::llm::{
    Budget, Delta, Message, Picture, PipelineGenerator, PipelineRequest, Requests, Role, Task,
    excerpts, help, prompt, references,
};
use evanalyzer_app::user::{LlmChoice, LlmConnectionKind, LlmSettings};
use evanalyzer_cfg::settings::pipeline_command::{all_command_meta, default_command};
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use slint::{
    ComponentHandle, Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel,
};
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

/// Shown once a chat, when its oldest turns are no longer sent.
const EARLIER_DROPPED: &str = "Older turns of this chat are no longer sent to the model, so it stays fast and cheap. New chat starts afresh.";

/// What a Build without a model says.
const BUILD_OFF: &str = "Build needs an AI model - choose one in the chip below: Claude (with an API key) or a server like a local Ollama.";

/// Makes the generator a request is sent to (the settings' provider; a
/// fake one in tests).
type MakeGenerator =
    dyn Fn(&UiState, Task) -> Result<Box<dyn PipelineGenerator>, String> + Send + Sync;

/// A chat message shown: 0 the user's, 1 an answer, 2 a note, 3 an error,
/// 4 what the requests of an answer took (tokens, time), 5 the manual's
/// pages an Ask's answer is made from, 6 the commands it names.
const USER: i32 = 0;
const ANSWER: i32 = 1;
const NOTE: i32 = 2;
const ERROR: i32 = 3;
const USAGE: i32 = 4;
const SOURCES: i32 = 5;
const COMMANDS: i32 = 6;
/// The answer's place while the model works (state `waiting-*`): taken out
/// when the answer, an error or Stop comes.
const WAITING: i32 = 7;

/// A command an Ask's answer names, or one a page it cites describes.
#[derive(Debug, Clone, PartialEq)]
struct Named {
    id: i32,
    /// The number the answer cites its page by.
    reference: Option<usize>,
}

/// A module of the user's library (the templates folders), as the
/// assistant suggests it: by its picker id.
#[derive(Debug, Clone, PartialEq)]
struct LibraryModule {
    id: i32,
    name: String,
    summary: String,
    description: String,
}

/// Most library modules an Ask's request lists for the model.
const MAX_LISTED_MODULES: usize = 40;

/// A picture of the next question (a chip over the prompt), or of one sent
/// (shown over it, its PNG gone).
struct ChatPicture {
    name: String,
    /// Under the name: "412 × 300 px".
    line: String,
    /// What the model is told about it.
    facts: String,
    thumb: SharedPixelBuffer<Rgb8Pixel>,
    /// Until it is sent.
    picture: Option<Picture>,
}

impl ChatPicture {
    fn to_ui(&self) -> AiPicture {
        AiPicture {
            name: self.name.as_str().into(),
            line: self.line.as_str().into(),
            facts: self.facts.as_str().into(),
            thumb: slint::Image::from_rgb8(self.thumb.clone()),
        }
    }
}

/// The step the last "+" added: Undo takes it out.
#[derive(Debug, Clone, Copy)]
struct LastAdded {
    command: i32,
    pipeline: i32,
    step: i32,
}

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
    /// The commands each Ask's answer names, by turn.
    commands: HashMap<i32, Vec<Named>>,
    /// How often each command was added from this chat: its "+" is a ✓.
    added: HashMap<i32, usize>,
    /// The commands whose details were opened: they stay in the list when
    /// the answer doesn't name them.
    opened: BTreeSet<i32>,
    /// The library's modules as the latest request saw them.
    library: Vec<LibraryModule>,
    /// Where the next [`AiAssistantController::push`] scrolls the chat;
    /// none: it stays where the user reads (an answer done, a step
    /// added, a turn folded).
    scroll: Option<Scroll>,
    last_added: Option<LastAdded>,
    pending: Option<Pending>,
    /// The pictures of the next question.
    pictures: Vec<ChatPicture>,
    /// The pictures sent with each turn's question, by turn.
    turn_pictures: HashMap<i32, Vec<ChatPicture>>,
    /// Pictures taken in this chat: the next is "Region n + 1".
    taken: usize,
    /// Connections the user let pictures go to in this session (kept over
    /// New chat).
    pictures_ok: BTreeSet<String>,
    /// The user's data left out of the next question ("What is sent").
    left_out: LeftOut,
    /// The user pressed Send in "What is sent": they saw the next
    /// question's pictures go, so they aren't asked again for it.
    agreed: bool,
    /// The note that older turns are no longer sent is shown (once a chat).
    earlier_noted: bool,
    /// "What is sent", while it is open.
    sent: Option<Sent>,
    /// Counts its previews: one made before the latest change is dropped.
    sent_generation: u64,
}

/// "What is sent" while it is open: the requests of the draft, the one
/// shown and its part.
#[derive(Debug)]
struct Sent {
    /// The model and where it runs: "Claude Opus 5.5 · anthropic.com".
    to: String,
    requests: Vec<ai_sent::Request>,
    /// Why the requests couldn't be put together.
    error: Option<String>,
    busy: bool,
    request: usize,
    selected: Key,
    raw: bool,
}

impl Sent {
    fn current(&self) -> Option<&ai_sent::Request> {
        self.requests.get(self.request)
    }

    /// The selected part of the request shown.
    fn row(&self) -> Option<&ai_sent::Row> {
        self.current()?.rows.iter().find(|r| r.key == self.selected)
    }
}

/// What a question's request is made of besides the prompt and the
/// pictures, without what the user left out: the same for Send and "What
/// is sent".
struct Inputs {
    project: Option<ProjectSettings>,
    library: Vec<LibraryModule>,
    modules: String,
    history: Vec<Message>,
    budget: Budget,
    /// Where the user is: the pipeline shown, the step cursor, the open
    /// script.
    workspace: String,
}

impl Chat {
    /// The waiting slot goes: the request ended.
    fn drop_waiting(&mut self) {
        self.shown.retain(|(kind, _)| *kind != WAITING);
    }

    /// Command or library module `id`'s name.
    fn name_of(&self, id: i32) -> Option<String> {
        if id >= LIBRARY_MODULE_PICKER_ID_BASE {
            return self
                .library
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.name.clone());
        }
        all_command_meta()
            .into_iter()
            .find(|m| m.id == id)
            .map(|m| m.name.to_owned())
    }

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

    /// The latest turn's message of `kind` moved to its end: the pages
    /// and commands come before the answer, and stay under it once it is
    /// there.
    fn move_to_end(&mut self, kind: i32) {
        let start = self
            .shown
            .iter()
            .rposition(|(k, _)| *k == USER)
            .unwrap_or(0);
        if let Some(at) = self.shown[start..].iter().position(|(k, _)| *k == kind) {
            let message = self.shown.remove(start + at);
            self.shown.push(message);
        }
    }
}

/// Where the chat scrolls ([`Chat::scroll`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scroll {
    /// The latest question at the top: its answer is read from there.
    Question,
    /// The end: a note at the end (applied, discarded).
    Bottom,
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

impl Mode {
    /// What the model is asked to do in this mode.
    fn task(self) -> Task {
        match self {
            Mode::Build => Task::Build,
            Mode::Ask => Task::Ask,
        }
    }
}

/// The task of the panel's tab `mode` (0 Build, 1 Ask).
fn task_of(mode: i32) -> Task {
    if mode == 0 { Task::Build } else { Task::Ask }
}

/// What came back from the model.
enum Answer {
    Built {
        /// Boxed: a whole project is far larger than the other answer.
        project: Box<ProjectSettings>,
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
        state.on_pick_model(move |mode, i| this.pick_model(task_of(mode), i));
        let this = self.clone();
        state.on_pick_effort(move |mode, i| this.pick_effort(task_of(mode), i));
        let this = self.clone();
        state.on_pick_none(move |mode| this.pick_none(task_of(mode)));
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
        let this = self.clone();
        state.on_answer_link(move |url| this.answer_link(&url));
        let this = self.clone();
        state.on_open_command(move |id| this.open_command(id));
        let this = self.clone();
        state.on_add_command(move |id| this.add_command(id));
        let this = self.clone();
        state.on_undo_add(move || this.undo_add());
        let this = self.clone();
        state.on_start_capture(move || this.start_capture());
        let this = self.clone();
        state.on_capture(move |x, y, w, h, whole| this.capture([x, y, w, h], whole));
        let this = self.clone();
        state.on_remove_picture(move |i| this.remove_picture(i as usize));
        let this = self.clone();
        state.on_privacy_answer(move |send, remember| this.privacy_answer(send, remember));
        let this = self.clone();
        state.on_show_sent(move || this.show_sent());
        let this = self.clone();
        state.on_sent_pick(move |i| this.sent_pick(i as usize));
        let this = self.clone();
        state.on_sent_leave(move |i| this.sent_leave(i as usize));
        let this = self.clone();
        state.on_sent_pick_request(move |i| this.sent_pick_request(i as usize));
        let this = self.clone();
        state.on_sent_view(move |raw| this.sent_view(raw));
        let this = self.clone();
        state.on_sent_full_text(move || this.sent_full_text().into());
        let this = self.clone();
        state.on_sent_all_text(move || this.sent_all_text().into());
        let this = self.clone();
        state.on_sent_save(move || this.sent_save());
        let this = self.clone();
        state.on_sent_send(move || this.sent_send());
        let this = self.clone();
        state.on_sent_close(move || this.sent_close());
    }

    /// The viewer waits for a region (the camera in the prompt).
    fn start_capture(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let full = self.chat.lock().expect("Poisoned").pictures.len() >= ai_pictures::MAX_PICTURES;
        if !full
            && self
                .app_state
                .get_project()
                .get_selected_image_series()
                .is_some()
        {
            ui.global::<AiAssistantState>().set_capturing(true);
        } else if !full {
            self.say(
                ERROR,
                "Open an image first: the picture is taken from the viewer.",
            );
            self.push();
        }
    }

    /// `region` (image pixels; the whole view if `whole`) as the viewer
    /// shows it, a picture of the next question.
    fn capture(&self, region: [f32; 4], whole: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        state.set_capturing(false);
        match self.take_picture(&ui, region, whole) {
            Ok(picture) => self.chat.lock().expect("Poisoned").pictures.push(picture),
            Err(e) => self.say(ERROR, &e),
        }
        self.push();
    }

    fn take_picture(
        &self,
        ui: &AppWindow,
        [x, y, w, h]: [f32; 4],
        whole: bool,
    ) -> Result<ChatPicture, String> {
        let project = self.app_state.get_project();
        let series = project
            .get_selected_image_series()
            .ok_or("Open an image first: the picture is taken from the viewer.")?;
        let (image_w, image_h) = (series.image_width as f32, series.image_height as f32);
        // Whole image pixels, inside the image: rounded as the size the
        // viewer showed while dragging.
        let x0 = x.max(0.0).round();
        let y0 = y.max(0.0).round();
        let x1 = (x0 + w.round()).min(image_w);
        let y1 = (y0 + h.round()).min(image_h);
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return Err("The region lies outside the image.".into());
        }
        let region = [x0, y0, x1 - x0, y1 - y0];
        let view = ui.global::<ViewportState>();
        let image = ui
            .get_display_image()
            .to_rgb8()
            .ok_or("The image isn't drawn yet - try again in a moment.")?;
        let objects = ui.global::<AiAssistantState>().get_capture_objects();
        let object_layer = objects.then(|| ui.get_object_image().to_rgba8()).flatten();
        let shown = ai_pictures::Shown {
            image: &image,
            image_rect: [
                view.get_hr_img_x(),
                view.get_hr_img_y(),
                view.get_hr_img_w(),
                view.get_hr_img_h(),
            ],
            objects: object_layer.as_ref().map(|layer| {
                (
                    layer,
                    [
                        view.get_obj_img_x(),
                        view.get_obj_img_y(),
                        view.get_obj_img_w(),
                        view.get_obj_img_h(),
                    ],
                )
            }),
        };
        let taken = ai_pictures::take(&shown, region)
            .ok_or("The image isn't drawn yet - try again in a moment.")?;
        let png = taken.png()?;

        let sizes = project.get_pixel_sizes();
        let colors = project.get_channel_display_colors();
        let channels: Vec<(String, [f32; 3])> = series
            .channels
            .iter()
            .filter(|(_, c)| c.visible.unwrap_or(true))
            .map(|(id, c)| {
                let name = if c.name.is_empty() {
                    format!("channel {id}")
                } else {
                    c.name.clone()
                };
                (name, colors.get(id).copied().unwrap_or([1.0, 1.0, 1.0]))
            })
            .collect();
        let file = project
            .get_current_image_path_cloned()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let pixel_type = ui.global::<ImageMetaData>().get_pixel_type();
        let whole_px = region.map(|v| v as u32);
        let facts = ai_pictures::facts(&ai_pictures::Facts {
            file: &file,
            image_w: series.image_width,
            image_h: series.image_height,
            region: whole_px,
            whole_view: whole,
            picture: (taken.width, taken.height),
            // 1 nm is the default of an image that doesn't say.
            pixel_nm: (sizes.x > 1.0 && sizes.y > 1.0).then_some((sizes.x, sizes.y)),
            channels,
            rgb_image: series.rgb,
            pixel_type: &pixel_type,
            objects: object_layer.is_some(),
        });
        let name = {
            let mut chat = self.chat.lock().expect("Poisoned");
            chat.taken += 1;
            if whole {
                format!("View {}", chat.taken)
            } else {
                format!("Region {}", chat.taken)
            }
        };
        Ok(ChatPicture {
            line: ai_pictures::chip_line(whole_px, object_layer.is_some()),
            thumb: taken.thumbnail(),
            picture: Some(Picture {
                name: name.clone(),
                png: png.into(),
                width: taken.width,
                height: taken.height,
                facts: facts.clone(),
            }),
            name,
            facts,
        })
    }

    fn remove_picture(&self, index: usize) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if index < chat.pictures.len() {
                let gone = chat.pictures.remove(index);
                chat.left_out.pictures.remove(&gone.name);
            }
        }
        self.push();
    }

    /// The answer to "Send pictures of the image to …?": send the question
    /// now (and don't ask again for this connection), or keep it.
    fn privacy_answer(self: &Arc<Self>, send: bool, remember: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        state.set_privacy_open(false);
        if !send {
            return;
        }
        let mut settings = self.app_state.llm_settings();
        let task = self.mode(&state).task();
        let Some(id) = settings.connection_for(task).map(|c| c.connection.id) else {
            return;
        };
        self.chat
            .lock()
            .expect("Poisoned")
            .pictures_ok
            .insert(id.clone());
        if remember {
            if let Some(c) = settings.connections.iter_mut().find(|c| c.id == id) {
                c.pictures_allowed = true;
            }
            self.save_model(settings);
        }
        self.send(state.get_draft().as_str());
    }

    /// The connection pictures would go to, if the user must be asked
    /// first: on another computer, not allowed for good or this session.
    fn ask_before_pictures(&self, task: Task) -> Option<String> {
        let settings = self.app_state.llm_settings();
        let connection = settings.connection_for(task)?;
        let local = server_name(connection.base_url()) == "local";
        let chat = self.chat.lock().expect("Poisoned");
        let going = chat
            .pictures
            .iter()
            .any(|p| !chat.left_out.pictures.contains(&p.name));
        (going
            && !chat.agreed
            && !local
            && !connection.pictures_allowed
            && !chat.pictures_ok.contains(&connection.id))
        .then(|| connection.name.clone())
    }

    /// A link of an answer: a command's name opens its details (with
    /// Add to pipeline).
    fn answer_link(&self, url: &str) {
        if let Some(id) = url
            .strip_prefix("eva:command/")
            .and_then(|id| id.parse::<i32>().ok())
        {
            self.open_command(id);
        }
    }

    /// Shows command `id`'s details in the panel, in the answer's place.
    fn open_command(&self, id: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let detail = ui.global::<CommandPickerState>().invoke_describe(id);
        if detail.name.is_empty() {
            return;
        }
        let (reference, url) = {
            let chat = self.chat.lock().expect("Poisoned");
            // The latest turn naming it.
            let mut turns: Vec<&i32> = chat.commands.keys().collect();
            turns.sort_unstable_by(|a, b| b.cmp(a));
            let named = turns.into_iter().find_map(|turn| {
                chat.commands[turn]
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| (*turn, n.reference))
            });
            let reference = named.and_then(|(_, r)| r);
            // Its own page, else the page it is cited from.
            let url = command_type(id)
                .and_then(|kind| help::command_page(&kind))
                .or_else(|| {
                    let (turn, reference) = named?;
                    let source = chat.sources.get(&turn)?.get(reference? - 1)?;
                    Some(source.url.clone())
                })
                .unwrap_or_default();
            (reference, url)
        };
        self.chat.lock().expect("Poisoned").opened.insert(id);
        let state = ui.global::<AiAssistantState>();
        state.set_detail(detail);
        state.set_detail_reference(reference.map_or(SharedString::new(), |r| r.to_string().into()));
        state.set_detail_url(url.into());
        state.set_detail_id(id);
        self.show_added(&ui);
    }

    /// The details' "Add again".
    fn show_added(&self, ui: &AppWindow) {
        let state = ui.global::<AiAssistantState>();
        let id = state.get_detail_id();
        let added = self
            .chat
            .lock()
            .expect("Poisoned")
            .added
            .get(&id)
            .is_some_and(|n| *n > 0);
        state.set_detail_added(added);
    }

    /// Command `id` into the shown pipeline (see `add-command`), shown in
    /// the bar above the prompt with Undo.
    fn add_command(&self, id: i32) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let added = ui.global::<PipelinesPanelState>().invoke_add_command(id);
        if added.step_id < 0 {
            return;
        }
        let name = {
            let mut chat = self.chat.lock().expect("Poisoned");
            let name = chat.name_of(id).unwrap_or_default();
            *chat.added.entry(id).or_default() += 1;
            chat.last_added = Some(LastAdded {
                command: id,
                pipeline: added.pipeline_id,
                step: added.step_id,
            });
            name
        };
        let state = ui.global::<AiAssistantState>();
        state.set_added_name(name.into());
        state.set_added_place(added.place);
        self.show_added(&ui);
        self.push();
    }

    /// Takes the step the last "+" added out again.
    fn undo_add(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let Some(last) = self.chat.lock().expect("Poisoned").last_added.take() else {
            return;
        };
        if ui
            .global::<PipelinesPanelState>()
            .invoke_remove_added_step(last.pipeline, last.step)
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if let Some(n) = chat.added.get_mut(&last.command) {
                *n = n.saturating_sub(1);
            }
        }
        let state = ui.global::<AiAssistantState>();
        state.set_added_name(SharedString::new());
        state.set_added_place(SharedString::new());
        self.show_added(&ui);
        self.push();
    }

    /// The model chip's menu: entry `index` - a Claude connection's model
    /// or a server's (once it has a model) - for `task`'s tab, a Build's or
    /// an Ask's own choice. The thinking level stays on the same
    /// connection. Saved at once.
    fn pick_model(&self, task: Task, index: i32) {
        let mut settings = self.app_state.llm_settings();
        let Some((id, model)) = usize::try_from(index)
            .ok()
            .and_then(|i| chip_entries(&settings).into_iter().nth(i))
        else {
            return;
        };
        let usable = match settings.connection(&id).map(|c| &c.kind) {
            Some(LlmConnectionKind::Claude(_)) => model.is_some(),
            Some(LlmConnectionKind::OpenAiCompatible(server)) => !server.model.trim().is_empty(),
            None => false,
        };
        if !usable {
            return;
        }
        let effort = settings
            .choice_for(task)
            .filter(|c| c.connection == id)
            .and_then(|c| c.effort);
        let choice = LlmChoice {
            connection: id,
            model,
            effort,
        };
        settings.set_choice(task, Some(choice));
        self.save_model(settings);
    }

    /// The model chip's "no model" entry for `task`'s tab: an Ask only
    /// searches the manual ("Manual only"), Build is off ("Off"). A model
    /// picked asks it again.
    fn pick_none(&self, task: Task) {
        let mut settings = self.app_state.llm_settings();
        settings.set_choice(task, None);
        self.save_model(settings);
    }

    /// The model chip's thinking level (0 Low … 3 Max), a Claude
    /// connection's only, for `task`'s tab.
    fn pick_effort(&self, task: Task, index: i32) {
        let Some(level) = usize::try_from(index).ok().and_then(|i| EFFORTS.get(i)) else {
            return;
        };
        let mut settings = self.app_state.llm_settings();
        let Some(mut choice) = settings.choice_for(task).filter(|c| c.effort.is_some()) else {
            return;
        };
        choice.effort = Some(level.to_string());
        settings.set_choice(task, Some(choice));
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

    /// Build or Ask, as the panel's switch is.
    fn mode(&self, state: &AiAssistantState) -> Mode {
        if state.get_mode() == 0 {
            Mode::Build
        } else {
            Mode::Ask
        }
    }

    /// What the request of a question is made of besides its prompt and
    /// pictures, without what the user `left_out`: the project (a Build's
    /// always), the library's modules (only an Ask's), the chat so far and
    /// the budget. Send and "What is sent" both take it from here.
    fn inputs(&self, ui: &AppWindow, mode: Mode, left_out: &LeftOut) -> Inputs {
        // The library's modules: suggested like commands, and an Ask's
        // model may recommend them.
        let library = library_modules(ui);
        let modules = if mode == Mode::Ask && !left_out.modules {
            modules_text(&library)
        } else {
            String::new()
        };
        let project = (mode == Mode::Build || !left_out.project)
            .then(|| self.app_state.get_project().settings.clone());
        let budget = self.budget(mode);
        let history = if left_out.earlier {
            Vec::new()
        } else {
            let chat = self.chat.lock().expect("Poisoned");
            self.earlier(&chat.history, mode).to_vec()
        };
        let workspace = ui
            .global::<PipelinesPanelState>()
            .invoke_ai_workspace()
            .to_string();
        Inputs {
            project,
            library,
            modules,
            history,
            budget,
            workspace,
        }
    }

    /// The tokens one request of `mode` may take: its connection's.
    fn budget(&self, mode: Mode) -> Budget {
        self.app_state
            .llm_settings()
            .connection_for(mode.task())
            .as_ref()
            .map_or(Budget::UNLIMITED, |u| evanalyzer_app::llm::budget(u))
    }

    /// The end of `history` sent with a request of `mode`: the last
    /// `earlierTurns` turns that fit a quarter of it.
    fn earlier<'h>(&self, history: &'h [Message], mode: Mode) -> &'h [Message] {
        let turns = self.app_state.llm_settings().earlier_turns as usize;
        prompt::earlier(history, turns, self.budget(mode).context)
    }

    /// Opens "What is sent" for the draft, on the first picture going (or
    /// the question).
    fn show_sent(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        if state.get_draft().trim().is_empty() {
            return;
        }
        let settings = self.app_state.llm_settings();
        let task = self.mode(&state).task();
        let place = settings
            .connection_for(task)
            .map(|c| server_name(c.base_url()))
            .unwrap_or_default();
        let model = model_choice(&settings, task).label.to_string();
        let to = match (model.is_empty(), place.as_str()) {
            (true, _) => place.clone(),
            (false, "") => model,
            (false, "local") => format!("{model} · this computer"),
            (false, _) => format!("{model} · {place}"),
        };
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            let selected = chat
                .pictures
                .iter()
                .find(|p| !chat.left_out.pictures.contains(&p.name))
                .map_or(Key::Kind(prompt::PartKind::Request), |p| {
                    Key::Picture(p.name.clone())
                });
            chat.sent = Some(Sent {
                to,
                requests: Vec::new(),
                error: None,
                busy: true,
                request: 0,
                selected,
                raw: false,
            });
        }
        state.set_privacy_open(false);
        ui.global::<GlobalAppState>()
            .set_active_dialog(DialogType::AiSent);
        self.refresh_sent();
    }

    /// Puts the draft's requests together again (opened, a part left out
    /// or taken in), off the UI thread: as Send would make them.
    fn refresh_sent(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        let mode = self.mode(&state);
        let task = match mode {
            Mode::Build => Task::Build,
            Mode::Ask => Task::Ask,
        };
        let prompt = state.get_draft().trim().to_string();
        let (left_out, pictures, mut offered, generation) = {
            let mut chat = self.chat.lock().expect("Poisoned");
            let Some(sent) = chat.sent.as_mut() else {
                return;
            };
            sent.busy = true;
            chat.sent_generation += 1;
            let offered = Offered {
                earlier: !self.earlier(&chat.history, mode).is_empty(),
                modules: false,
                pictures: chat.pictures.iter().map(|p| p.name.clone()).collect(),
            };
            let pictures: Vec<Picture> = chat
                .pictures
                .iter()
                .filter(|p| !chat.left_out.pictures.contains(&p.name))
                .filter_map(|p| p.picture.clone())
                .collect();
            (
                chat.left_out.clone(),
                pictures,
                offered,
                chat.sent_generation,
            )
        };
        let inputs = self.inputs(&ui, mode, &left_out);
        offered.modules = !inputs.library.is_empty();
        let generator = (self.make_generator)(&self.app_state, mode.task());
        self.push_sent();
        let this = self.clone();
        ui_thread::spawn(move || {
            let request = PipelineRequest {
                user_prompt: &prompt,
                references: references(),
                project: inputs.project.as_ref(),
                examples: &[],
                history: &inputs.history,
                context: "",
                workspace: &inputs.workspace,
                pictures: &pictures,
                modules: &inputs.modules,
                budget: inputs.budget,
            };
            let made = prompt::preview(task, &request)
                .map(|previews| {
                    let raws = previews
                        .iter()
                        .map(|p| {
                            generator
                                .as_ref()
                                .ok()
                                .and_then(|g| g.shown_request(&p.messages, task))
                        })
                        .collect();
                    ai_sent::requests(task, &previews, raws, &left_out, &offered)
                })
                .map_err(|e| e.to_string());
            ui_thread::invoke_from_event_loop(move || this.sent_made(generation, made)).ok();
        });
    }

    /// The draft's requests are put together: shown, unless the dialog
    /// closed or something changed since.
    fn sent_made(&self, generation: u64, made: Result<Vec<ai_sent::Request>, String>) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if chat.sent_generation != generation {
                return;
            }
            let Some(sent) = chat.sent.as_mut() else {
                return;
            };
            sent.busy = false;
            match made {
                Ok(requests) => {
                    sent.requests = requests;
                    sent.error = None;
                }
                Err(e) => {
                    sent.requests.clear();
                    sent.error = Some(e);
                }
            }
            sent.request = sent.request.min(sent.requests.len().saturating_sub(1));
            if sent.row().is_none() {
                sent.selected = Key::Kind(prompt::PartKind::Request);
            }
        }
        self.push_sent();
    }

    /// Shows "What is sent" as it is now.
    fn push_sent(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        let chat = self.chat.lock().expect("Poisoned");
        let Some(sent) = chat.sent.as_ref() else {
            return;
        };
        state.set_sent_to(sent.to.as_str().into());
        state.set_sent_busy(sent.busy);
        state.set_sent_raw(sent.raw);
        let labels: Vec<SharedString> = sent
            .requests
            .iter()
            .filter(|r| !r.label.is_empty())
            .map(|r| r.label.as_str().into())
            .collect();
        state.set_sent_requests(ModelRc::new(VecModel::from(labels)));
        state.set_sent_request(sent.request as i32);
        let Some(request) = sent.current() else {
            state.set_sent_summary(
                sent.error
                    .as_deref()
                    .map(|e| format!("Can't put the request together: {e}"))
                    .unwrap_or_default()
                    .into(),
            );
            state.set_sent_ours(ModelRc::default());
            state.set_sent_yours(ModelRc::default());
            state.set_sent_text(SharedString::new());
            state.set_sent_has_picture(false);
            return;
        };
        let pictures = match request.pictures() {
            0 => String::new(),
            1 => " · 1 picture".to_string(),
            n => format!(" · {n} pictures"),
        };
        let tokens = ai_sent::short_tokens(request.tokens());
        state.set_sent_summary(
            match sent.requests.len() {
                1 => format!("1 request · ≈ {tokens} tokens{pictures}"),
                n => format!(
                    "{n} requests (the second after the model picks its commands) · this one ≈ {tokens} tokens{pictures}"
                ),
            }
            .into(),
        );
        state.set_sent_not_exact(if request.exact || sent.raw {
            SharedString::new()
        } else {
            ai_sent::NOT_EXACT.into()
        });
        let selected = if sent.raw {
            Key::Kind(prompt::PartKind::Rules)
        } else {
            sent.selected.clone()
        };
        let none = Key::Picture(String::new());
        let shown_key = if sent.raw { &none } else { &selected };
        state.set_sent_ours(ModelRc::new(VecModel::from(ai_sent::ui_rows(
            request, false, shown_key,
        ))));
        state.set_sent_yours(ModelRc::new(VecModel::from(ai_sent::ui_rows(
            request, true, shown_key,
        ))));
        if sent.raw {
            state.set_sent_name("The request as sent".into());
            state.set_sent_meta(SharedString::new());
            state.set_sent_about(
                "As the provider gets it. The API key goes in a header and is not shown; each picture's data is replaced by its size."
                    .into(),
            );
            state.set_sent_text(
                ai_sent::shown_text(request.raw.as_deref().unwrap_or(
                    "This connection doesn't show its request: set it up in AI settings… first.",
                ))
                .into(),
            );
            state.set_sent_left_out(false);
            state.set_sent_has_picture(false);
            return;
        }
        let Some(row) = sent.row() else {
            return;
        };
        state.set_sent_name(row.name.as_str().into());
        state.set_sent_meta(if row.left_out {
            "left out".into()
        } else {
            format!("≈ {} tokens", ai_sent::short_tokens(row.tokens)).into()
        });
        state.set_sent_about(row.about.into());
        state.set_sent_left_out(row.left_out);
        state.set_sent_text(ai_sent::shown_text(row.text.trim_start_matches('\n')).into());
        match row.picture.as_ref().and_then(picture_image) {
            Some((image, line)) => {
                state.set_sent_picture(image);
                state.set_sent_picture_line(line.into());
                state.set_sent_has_picture(true);
            }
            None => {
                state.set_sent_picture(slint::Image::default());
                state.set_sent_has_picture(false);
            }
        }
    }

    /// A row of the request shown, by its place.
    fn sent_key(&self, index: usize) -> Option<Key> {
        let chat = self.chat.lock().expect("Poisoned");
        let sent = chat.sent.as_ref()?;
        Some(sent.current()?.rows.get(index)?.key.clone())
    }

    fn sent_pick(&self, index: usize) {
        let Some(key) = self.sent_key(index) else {
            return;
        };
        if let Some(sent) = self.chat.lock().expect("Poisoned").sent.as_mut() {
            sent.selected = key;
            sent.raw = false;
        }
        self.push_sent();
    }

    /// Leaves a part of the user's out of the next question, or takes it
    /// in again: the requests are put together anew (the excerpts get
    /// what it frees).
    fn sent_leave(self: &Arc<Self>, index: usize) {
        let Some(key) = self.sent_key(index) else {
            return;
        };
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            chat.left_out.toggle(&key);
            if let Some(sent) = chat.sent.as_mut() {
                sent.selected = key;
            }
        }
        self.refresh_sent();
        // The chips show the pictures left out.
        self.push();
    }

    fn sent_pick_request(&self, index: usize) {
        if let Some(sent) = self.chat.lock().expect("Poisoned").sent.as_mut() {
            sent.request = index.min(sent.requests.len().saturating_sub(1));
        }
        self.push_sent();
    }

    fn sent_view(&self, raw: bool) {
        if let Some(sent) = self.chat.lock().expect("Poisoned").sent.as_mut() {
            sent.raw = raw;
        }
        self.push_sent();
    }

    /// All of the part shown (or of the raw request), for Copy.
    fn sent_full_text(&self) -> String {
        let chat = self.chat.lock().expect("Poisoned");
        let Some(sent) = chat.sent.as_ref() else {
            return String::new();
        };
        if sent.raw {
            return sent
                .current()
                .and_then(|r| r.raw.clone())
                .unwrap_or_default();
        }
        sent.row()
            .map(|r| r.text.trim_start_matches('\n').to_string())
            .unwrap_or_default()
    }

    /// Every request, all parts and as sent, for Copy all and Save as
    /// text.
    fn sent_all_text(&self) -> String {
        let chat = self.chat.lock().expect("Poisoned");
        chat.sent
            .as_ref()
            .map(|s| ai_sent::all_text(&s.requests, &s.to))
            .unwrap_or_default()
    }

    /// Saves [`sent_all_text`](Self::sent_all_text) as a text file the
    /// user picks.
    fn sent_save(&self) {
        let text = self.sent_all_text();
        if text.is_empty() {
            return;
        }
        let backend = self.app_state.backend();
        self.app_state.file_browser.open(
            FileRequest::save_file("Save what is sent")
                .filter("Text files", &["txt"])
                .file_name("what-is-sent.txt"),
            move |path| {
                let Some(path) = path else { return };
                std::thread::spawn(move || {
                    match backend.files().write_file(&path, text.as_bytes()) {
                        Ok(()) => log::info!("What is sent saved as {}", path.display()),
                        Err(e) => log::warn!("What is sent not saved as {}: {e}", path.display()),
                    }
                });
            },
        );
    }

    /// Send in "What is sent": the draft goes as shown. The user saw its
    /// pictures go, so they aren't asked again for this question.
    fn sent_send(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let draft = ui.global::<AiAssistantState>().get_draft();
        self.chat.lock().expect("Poisoned").agreed = true;
        self.sent_close();
        self.send(draft.as_str());
    }

    /// Closes "What is sent": nothing of it is kept.
    fn sent_close(&self) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            chat.sent = None;
            chat.sent_generation += 1;
        }
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        state.set_sent_ours(ModelRc::default());
        state.set_sent_yours(ModelRc::default());
        state.set_sent_requests(ModelRc::default());
        state.set_sent_text(SharedString::new());
        state.set_sent_picture(slint::Image::default());
        state.set_sent_has_picture(false);
        let app = ui.global::<GlobalAppState>();
        if app.get_active_dialog() == DialogType::AiSent {
            app.set_active_dialog(DialogType::None);
        }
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
        // No model chosen: an Ask only searches the manual, Build is off.
        let mode = self.mode(&state);
        let enabled = self
            .app_state
            .llm_settings()
            .connection_for(mode.task())
            .is_some();
        show_model(&state, &self.app_state.llm_settings());
        // Pictures leave this computer only once the user agreed.
        if enabled && let Some(to) = self.ask_before_pictures(mode.task()) {
            state.set_privacy_to(to.into());
            state.set_privacy_open(true);
            return;
        }
        state.set_privacy_open(false);
        // A new prompt goes from the project without the preview.
        self.discard_quietly();

        let generator = match (enabled, mode) {
            (true, _) => Some((self.make_generator)(&self.app_state, mode.task())),
            (false, Mode::Build) => Some(Err(BUILD_OFF.to_string())),
            (false, Mode::Ask) => None,
        };
        // Without a model an Ask still shows the manual's pages.
        let search_only = mode == Mode::Ask && !matches!(generator, Some(Ok(_)));
        let (generation, pictures, left_out) = {
            let mut chat = self.chat.lock().expect("Poisoned");
            // Only the new turn is open.
            chat.open_turns.clear();
            // The pictures go with a request to a model; without one
            // (an error, the manual only) they stay for the next try, and
            // so does what the user left out. Pictures left out go.
            let mut pictures = Vec::new();
            let mut left_out = chat.left_out.clone();
            if matches!(generator, Some(Ok(_))) {
                left_out = std::mem::take(&mut chat.left_out);
                chat.agreed = false;
                let turn = chat.shown.iter().filter(|(k, _)| *k == USER).count() as i32;
                let mut sent: Vec<ChatPicture> = std::mem::take(&mut chat.pictures)
                    .into_iter()
                    .filter(|p| !left_out.pictures.contains(&p.name))
                    .collect();
                pictures = sent.iter_mut().filter_map(|p| p.picture.take()).collect();
                if !sent.is_empty() {
                    chat.turn_pictures.insert(turn, sent);
                }
            }
            chat.shown.push((USER, prompt.clone()));
            // Once a chat, under the question: older turns are no longer
            // sent.
            if matches!(generator, Some(Ok(_)))
                && !left_out.earlier
                && !chat.earlier_noted
                && self.earlier(&chat.history, mode).len() < chat.history.len()
            {
                chat.earlier_noted = true;
                chat.shown.push((NOTE, EARLIER_DROPPED.into()));
            }
            match &generator {
                Some(Ok(_)) => {
                    chat.generation += 1;
                    chat.busy = true;
                    chat.shown.push((WAITING, String::new()));
                }
                Some(Err(e)) => chat.shown.push((ERROR, e.clone())),
                None => {}
            }
            chat.scroll = Some(Scroll::Question);
            (chat.generation, pictures, left_out)
        };
        state.set_draft(SharedString::new());
        // The model short ("qwen3:8b", "Sonnet 5.5"), as the chip shows it.
        let model = model_choice(&self.app_state.llm_settings(), mode.task()).label;
        state.set_waiting_model(model.split(" · ").next().unwrap_or_default().into());
        state.set_waiting_build(mode == Mode::Build);
        state.set_waiting_searched(false);
        state.set_waiting_pages(SharedString::new());
        state.set_waiting_tokens(SharedString::new());
        state.set_waiting_seconds(0);
        state.set_waiting_phase(0);
        state.set_waiting_think_from(-1);
        state.set_waiting_thought(-1);
        state.set_waiting_written(SharedString::new());
        state.set_waiting_blocks(ModelRc::default());
        // The new answer is read in the chat, not a command's details.
        state.set_detail_id(-1);
        self.push();
        let generator = generator.and_then(Result::ok);
        if generator.is_none() && !search_only {
            return;
        }

        let inputs = self.inputs(&ui, mode, &left_out);
        let library = inputs.library.clone();
        self.chat.lock().expect("Poisoned").library = library.clone();
        // The chat keeps the question with the names of its pictures: they
        // aren't sent again.
        let remembered = if pictures.is_empty() {
            prompt.clone()
        } else {
            let names: Vec<&str> = pictures.iter().map(|p| p.name.as_str()).collect();
            format!(
                "{prompt}\n\n(Pictures shown with this question, not sent again: {}.)",
                names.join(", ")
            )
        };
        let this = self.clone();
        ui_thread::spawn(move || {
            let request = PipelineRequest {
                user_prompt: &prompt,
                references: references(),
                project: inputs.project.as_ref(),
                examples: &[],
                history: &inputs.history,
                context: "",
                workspace: &inputs.workspace,
                pictures: &pictures,
                modules: &inputs.modules,
                budget: inputs.budget,
            };
            // The model's phases and an Ask's text as they stream, to the
            // panel at most every 100 ms; Stop (a newer generation) ends
            // the request.
            let mut stream = Streaming::new(mode == Mode::Ask);
            let streamer = this.clone();
            let mut on = move |delta: Delta<'_>| -> bool {
                if streamer.chat.lock().expect("Poisoned").generation != generation {
                    return false;
                }
                if let Some(update) = stream.take(delta) {
                    let this = streamer.clone();
                    ui_thread::invoke_from_event_loop(move || this.streamed(generation, update))
                        .ok();
                }
                true
            };
            let answer =
                match (mode, generator) {
                    (Mode::Build, Some(generator)) => generator
                        .build_streamed(&request, &mut on)
                        .map(|built| Answer::Built {
                            project: Box::new(built.project),
                            note: built.note,
                            requests: built.requests,
                        }),
                    (Mode::Ask, generator) => {
                        let chat = prompt::ask(&request);
                        // The pages and their commands, shown at once - a fast
                        // first list, which the answer then sorts.
                        if let Ok(chat) = &chat {
                            let sources = chat.sources.clone();
                            let mut commands = page_commands(&sources);
                            commands.extend(matching_modules(&prompt, &library));
                            let tokens: usize = chat.messages.iter().map(Message::tokens).sum();
                            let this = this.clone();
                            ui_thread::invoke_from_event_loop(move || {
                                this.found(generation, sources, commands, tokens);
                            })
                            .ok();
                        }
                        let Some(generator) = generator else {
                            return;
                        };
                        chat.and_then(|chat| generator.answer_streamed(chat, &mut on))
                            .map(|asked| Answer::Text {
                                text: asked.text,
                                requests: asked.requests,
                            })
                    }
                    (Mode::Build, None) => return,
                }
                .map_err(|e| e.to_string());
            ui_thread::invoke_from_event_loop(move || {
                this.answered(generation, remembered, answer);
            })
            .ok();
        });
    }

    /// What the model of request `generation` does now (it streams): the
    /// waiting slot's phase, how long it thought, how much it wrote, and an
    /// Ask's text so far.
    fn streamed(&self, generation: u64, update: StreamUpdate) {
        {
            let chat = self.chat.lock().expect("Poisoned");
            if chat.generation != generation || !chat.busy {
                return;
            }
        }
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        let seconds = state.get_waiting_seconds();
        let was = state.get_waiting_phase();
        if update.phase != was {
            if update.phase == 1 {
                state.set_waiting_think_from(seconds);
            }
            if was == 1 && update.phase == 2 {
                let from = state.get_waiting_think_from().max(0);
                state.set_waiting_thought((seconds - from).max(1));
            }
            state.set_waiting_phase(update.phase);
        }
        if update.phase == 2 {
            state.set_waiting_written(format!("{} tokens", short_count(update.written)).into());
        }
        if !update.text.is_empty() {
            state.set_waiting_blocks(answer_blocks(update.text.trim_start(), &[]));
        }
    }

    /// The manual's pages for request `generation` and the commands they
    /// describe, found before its answer: shown at once, under the
    /// answer's place (the waiting slot, which now tells the pages found
    /// and what the model got).
    fn found(&self, generation: u64, sources: Vec<Source>, commands: Vec<Named>, tokens: usize) {
        {
            let mut chat = self.chat.lock().expect("Poisoned");
            if chat.generation != generation {
                return;
            }
            // The waiting slot: searched, and what the model got.
            if chat.busy
                && let Some(ui) = self.ui.upgrade()
            {
                let state = ui.global::<AiAssistantState>();
                state.set_waiting_searched(true);
                state.set_waiting_pages(
                    match sources.len() {
                        0 => "no page".to_string(),
                        1 => "1 page".to_string(),
                        n => format!("{n} pages"),
                    }
                    .into(),
                );
                state.set_waiting_tokens(format!("about {} tokens", short_count(tokens)).into());
            }
            if sources.is_empty() && commands.is_empty() {
                return;
            }
            let turn = chat.shown.iter().filter(|(k, _)| *k == USER).count() as i32 - 1;
            if !commands.is_empty() {
                chat.commands.insert(turn, commands);
                chat.shown.push((COMMANDS, String::new()));
            }
            // Without a model they are the answer: read from the
            // question. With one the chat is there already, and stays
            // where the user reads.
            if !chat.busy {
                chat.scroll = Some(Scroll::Question);
            }
            if !sources.is_empty() {
                chat.sources.insert(turn, sources);
                chat.shown.push((SOURCES, String::new()));
            }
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
            chat.drop_waiting();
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
                    // The answer sorts the first list: what it names or
                    // cites; of the rest only what was opened or added.
                    let mut named = named_commands(
                        &text,
                        chat.sources.get(&turn).map_or(&[][..], Vec::as_slice),
                        &chat.library,
                    );
                    let kept: Vec<Named> = chat
                        .commands
                        .get(&turn)
                        .into_iter()
                        .flatten()
                        .filter(|n| {
                            !named.iter().any(|m| m.id == n.id)
                                && (chat.opened.contains(&n.id)
                                    || chat.added.get(&n.id).is_some_and(|c| *c > 0))
                        })
                        .cloned()
                        .collect();
                    named.extend(kept);
                    let start = chat
                        .shown
                        .iter()
                        .rposition(|(k, _)| *k == USER)
                        .unwrap_or(0);
                    if let Some(at) = chat.shown[start..].iter().position(|(k, _)| *k == COMMANDS) {
                        chat.shown.remove(start + at);
                    }
                    chat.shown.push((ANSWER, text));
                    chat.note_usage(turn, requests);
                    // Under the answer and its tokens.
                    if named.is_empty() {
                        chat.commands.remove(&turn);
                    } else {
                        chat.commands.insert(turn, named);
                        chat.shown.push((COMMANDS, String::new()));
                    }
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
                    let proposal = Proposal::new(current, *project);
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
            // The commands and the pages under the answer (or its error).
            chat.move_to_end(COMMANDS);
            chat.move_to_end(SOURCES);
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
            chat.drop_waiting();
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
            chat.commands.clear();
            chat.added.clear();
            chat.opened.clear();
            chat.last_added = None;
            chat.pictures.clear();
            chat.turn_pictures.clear();
            chat.taken = 0;
            chat.left_out = LeftOut::default();
            chat.agreed = false;
            chat.earlier_noted = false;
        }
        if let Some(ui) = self.ui.upgrade() {
            let state = ui.global::<AiAssistantState>();
            state.set_capturing(false);
            state.set_privacy_open(false);
            state.set_detail_id(-1);
            state.set_added_name(SharedString::new());
            state.set_added_place(SharedString::new());
        }
        self.push();
    }

    /// A note at the end of the chat, scrolled to.
    fn say(&self, kind: i32, text: &str) {
        let mut chat = self.chat.lock().expect("Poisoned");
        chat.shown.push((kind, text.into()));
        chat.scroll = Some(Scroll::Bottom);
    }

    /// Shows the chat and the pending proposal in the panel.
    fn push(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiAssistantState>();
        let mut chat = self.chat.lock().expect("Poisoned");
        let shown = shown_messages(&chat.shown, &chat.open_turns);
        let last_turn = shown.iter().map(|m| m.turn).max().unwrap_or(0);
        let (latest, earlier): (Vec<Shown>, Vec<Shown>) =
            shown.into_iter().partition(|m| m.turn == last_turn);
        // The commands a turn's answer names: their names become links.
        let links = |turn: i32| -> Vec<(String, i32)> {
            chat.commands
                .get(&turn)
                .into_iter()
                .flatten()
                .filter_map(|n| Some((chat.name_of(n.id)?, n.id)))
                .flat_map(|(name, id)| spellings(&name).into_iter().map(move |n| (n, id)))
                .collect()
        };
        // Library modules are listed as the picker lists them.
        let library: Vec<CommandDef> = if chat
            .commands
            .values()
            .flatten()
            .any(|n| n.id >= LIBRARY_MODULE_PICKER_ID_BASE)
        {
            ui.global::<CommandPickerState>()
                .invoke_library_modules()
                .iter()
                .collect()
        } else {
            Vec::new()
        };
        let to_ui = |list: Vec<Shown>| -> Vec<AiMessage> {
            list.into_iter()
                .map(|m| AiMessage {
                    kind: m.kind,
                    text: m.text.into(),
                    blocks: if m.kind == ANSWER {
                        answer_blocks(m.text, &links(m.turn))
                    } else {
                        ModelRc::default()
                    },
                    sources: match (m.kind, chat.sources.get(&m.turn)) {
                        (SOURCES, Some(found)) => source_cards(found),
                        _ => ModelRc::default(),
                    },
                    commands: match (m.kind, chat.commands.get(&m.turn)) {
                        (COMMANDS, Some(named)) => command_rows(named, &chat.added, &library),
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
                    pictures: match (m.kind, chat.turn_pictures.get(&m.turn)) {
                        // Folded too: the row shows their count.
                        (USER, Some(sent)) => ModelRc::new(VecModel::from(
                            sent.iter().map(ChatPicture::to_ui).collect::<Vec<_>>(),
                        )),
                        _ => ModelRc::default(),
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
        state.set_pictures(ModelRc::new(VecModel::from(
            chat.pictures
                .iter()
                .map(ChatPicture::to_ui)
                .collect::<Vec<_>>(),
        )));
        let full = chat.pictures.len() >= ai_pictures::MAX_PICTURES;
        state.set_can_capture(!full);
        state.set_capture_off_reason(if full {
            format!(
                "At most {} pictures per question",
                ai_pictures::MAX_PICTURES
            )
            .into()
        } else {
            SharedString::new()
        });
        state.set_proposal(chat.pending.is_some());
        state.set_messages(ModelRc::new(VecModel::from(messages)));
        state.set_latest(ModelRc::new(VecModel::from(latest)));
        state.set_changes(ModelRc::new(VecModel::from(changes)));
        if let Some(scroll) = chat.scroll.take() {
            state.set_scroll_bottom(scroll == Scroll::Bottom);
            state.set_scroll_seq(state.get_scroll_seq().wrapping_add(1));
        }
    }
}

/// The manual's pages as links, numbered as the answer cites them.
fn source_cards(sources: &[Source]) -> ModelRc<AiSource> {
    let cards: Vec<AiSource> = sources
        .iter()
        .enumerate()
        .map(|(n, s)| AiSource {
            number: n as i32 + 1,
            title: s.title.as_str().into(),
            section: s.section.as_str().into(),
            url: s.url.as_str().into(),
        })
        .collect();
    ModelRc::new(VecModel::from(cards))
}

/// An answer in the parts the panel draws (see [`AnswerBlock`]); the
/// names of `commands` (name, id) in its text and lists as links.
fn answer_blocks(text: &str, commands: &[(String, i32)]) -> ModelRc<AiBlock> {
    let linked = |t: String| match commands.is_empty() {
        true => t,
        false => link_commands(&t, commands),
    };
    let block = |kind: i32, text: String, cards: Vec<AiCard>| AiBlock {
        kind,
        text: text.into(),
        cards: ModelRc::new(VecModel::from(cards)),
        ..Default::default()
    };
    let blocks: Vec<AiBlock> = split_answer(text)
        .into_iter()
        .map(|b| match b {
            AnswerBlock::Paragraph(t) => block(0, linked(t), Vec::new()),
            AnswerBlock::Heading(t) => block(1, t, Vec::new()),
            AnswerBlock::List(items) => AiBlock {
                kind: 2,
                items: ModelRc::new(VecModel::from(
                    items
                        .into_iter()
                        .map(|i| AiListItem {
                            level: i.level as i32,
                            marker: i.marker.into(),
                            text: linked(i.text).into(),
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

/// Where the names of `names` (name, id) stand in `text`: (start, length,
/// id) in the text's order. Whole words only, a longer name before one
/// inside it ("Fill Object Holes" before "Fill Holes" would not overlap,
/// "Threshold" in "Auto Threshold" does), not in code (between
/// backticks) and not as a link's text already.
fn find_names(text: &str, names: &[(&str, i32)]) -> Vec<(usize, usize, i32)> {
    let mut longest_first: Vec<&(&str, i32)> =
        names.iter().filter(|(n, _)| !n.is_empty()).collect();
    longest_first.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut found: Vec<(usize, usize, i32)> = Vec::new();
    for (name, id) in longest_first {
        for (at, _) in text.match_indices(name) {
            let end = at + name.len();
            let whole = !word(text[..at].chars().next_back()) && !word(text[end..].chars().next());
            let in_code = text[..at].matches('`').count() % 2 == 1;
            let a_link = text[..at].ends_with('[') && text[end..].starts_with(']');
            let overlaps = found.iter().any(|&(a, l, _)| at < a + l && a < end);
            if whole && !in_code && !a_link && !overlaps {
                found.push((at, name.len(), *id));
            }
        }
    }
    found.sort_unstable();
    found
}

/// `text` with the names of `commands` (name, id) as links: the name
/// opens the command's details, where Add to pipeline adds it (the list
/// under the answer has a + of its own).
fn link_commands(text: &str, commands: &[(String, i32)]) -> String {
    let names: Vec<(&str, i32)> = commands.iter().map(|(n, id)| (n.as_str(), *id)).collect();
    let mut out = String::with_capacity(text.len() + 64);
    let mut last = 0;
    for (at, len, id) in find_names(text, &names) {
        out.push_str(&text[last..at]);
        out.push_str(&format!("[{}](eva:command/{id})", &text[at..at + len]));
        last = at + len;
    }
    out.push_str(&text[last..]);
    out
}

/// How an answer may write command `name`: as it is and, for a name in
/// one word ("GaussianBlur"), in words ("Gaussian Blur").
fn spellings(name: &str) -> Vec<String> {
    let mut spaced = String::with_capacity(name.len() + 4);
    let mut before: Option<char> = None;
    for c in name.chars() {
        if c.is_uppercase() && before.is_some_and(|b| b.is_lowercase()) {
            spaced.push(' ');
        }
        spaced.push(c);
        before = Some(c);
    }
    if spaced == name {
        vec![spaced]
    } else {
        vec![name.to_owned(), spaced]
    }
}

/// Every command's types (`CELLPOSE`) by id - each takes building the
/// command, so only when needed.
fn command_types() -> Vec<(i32, String)> {
    all_command_meta()
        .iter()
        .filter_map(|m| Some((m.id, command_type(m.id)?)))
        .collect()
}

/// The commands the pages of `sources` describe, in their order, each
/// with its page's number: the first list, before the answer.
fn page_commands(sources: &[Source]) -> Vec<Named> {
    if sources.iter().all(|s| s.commands.is_empty()) {
        return Vec::new();
    }
    let types = command_types();
    let mut out: Vec<Named> = Vec::new();
    for (n, source) in sources.iter().enumerate() {
        for kind in &source.commands {
            if let Some((id, _)) = types.iter().find(|(_, t)| t == kind)
                && !out.iter().any(|named| named.id == *id)
            {
                out.push(Named {
                    id: *id,
                    reference: Some(n + 1),
                });
            }
        }
    }
    out
}

/// What the panel is told of a streaming answer ([`Streaming::take`]).
struct StreamUpdate {
    /// 1 thinking, 2 writing (the waiting slot's `waiting-phase`).
    phase: i32,
    /// About how many tokens of text came.
    written: usize,
    /// An Ask's text so far ("" for a Build: its JSON isn't shown).
    text: String,
}

/// A streaming answer on the worker thread: its phase and text, told to
/// the panel when the phase changes and else at most every 100 ms - the
/// panel lays out the text anew each time.
struct Streaming {
    show_text: bool,
    phase: i32,
    text: String,
    told: Option<std::time::Instant>,
}

impl Streaming {
    const EVERY: std::time::Duration = std::time::Duration::from_millis(100);

    fn new(show_text: bool) -> Self {
        Self {
            show_text,
            phase: 0,
            text: String::new(),
            told: None,
        }
    }

    /// Takes `delta`; what to tell the panel now, if anything.
    fn take(&mut self, delta: Delta<'_>) -> Option<StreamUpdate> {
        let phase = match delta {
            // Thinking after text (a Build's next request): still writing.
            Delta::Thinking(_) => self.phase.max(1),
            Delta::Text(piece) => {
                self.text.push_str(piece);
                2
            }
        };
        let changed = phase != self.phase;
        self.phase = phase;
        let due = self.told.is_none_or(|t| t.elapsed() >= Self::EVERY);
        if !changed && (phase != 2 || !due) {
            return None;
        }
        self.told = Some(std::time::Instant::now());
        Some(StreamUpdate {
            phase,
            written: excerpts::tokens(&self.text),
            text: if self.show_text {
                self.text.clone()
            } else {
                String::new()
            },
        })
    }
}

/// A token count as the usage line writes it: `850`, `25.1k`.
fn short_count(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{:.1}k", n as f64 / 1000.0)
    }
}

/// A picture of the request as "What is sent" shows it, and a line of
/// what it is.
fn picture_image(picture: &Picture) -> Option<(slint::Image, String)> {
    let rgba = image::load_from_memory_with_format(&picture.png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let buffer = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    let line = format!(
        "PNG · {} × {} px · {} KB\n≈ {} tokens for the picture, its facts below\n\nAs the viewer shows it: 8-bit, the channels in their display colours and contrast.",
        picture.width,
        picture.height,
        picture.png.len().div_ceil(1024),
        ai_sent::short_tokens(picture.tokens())
    );
    Some((slint::Image::from_rgba8(buffer), line))
}

/// The library's modules, as the step picker has them.
fn library_modules(ui: &AppWindow) -> Vec<LibraryModule> {
    ui.global::<CommandPickerState>()
        .invoke_library_modules()
        .iter()
        .map(|d| LibraryModule {
            id: d.id,
            name: d.name.to_string(),
            summary: d.summary.to_string(),
            description: d.description.to_string(),
        })
        .collect()
}

/// The library's modules for an Ask's model, one `- Name: summary` line
/// each.
fn modules_text(library: &[LibraryModule]) -> String {
    library
        .iter()
        .take(MAX_LISTED_MODULES)
        .map(|m| format!("- {}: {}\n", m.name, m.summary))
        .collect()
}

/// The library modules question `prompt` is about, best first: the first
/// list's modules, before the answer.
fn matching_modules(prompt: &str, library: &[LibraryModule]) -> Vec<Named> {
    let about: Vec<String> = library
        .iter()
        .map(|m| format!("{}\n{}", m.summary, m.description))
        .collect();
    let items: Vec<(&str, &str)> = library
        .iter()
        .zip(&about)
        .map(|(m, about)| (m.name.as_str(), about.as_str()))
        .collect();
    help::matching(prompt, &items)
        .into_iter()
        .map(|i| Named {
            id: library[i].id,
            reference: None,
        })
        .collect()
}

/// A command's type in the project file and the manual (`CELLPOSE`).
fn command_type(id: i32) -> Option<String> {
    default_command(id).map(|c| c.key().to_ascii_uppercase())
}

/// The commands and library modules `text` (an answer) names, in its
/// order, then the commands of the
/// pages of `sources` it cites ("[2]") - each with the number of the page
/// about it, if one is there.
fn named_commands(text: &str, sources: &[Source], library: &[LibraryModule]) -> Vec<Named> {
    let metas = all_command_meta();
    let spelled: Vec<(String, i32)> = metas
        .iter()
        .map(|m| (m.name, m.id))
        .chain(library.iter().map(|m| (m.name.as_str(), m.id)))
        .flat_map(|(name, id)| spellings(name).into_iter().map(move |n| (n, id)))
        .collect();
    let names: Vec<(&str, i32)> = spelled.iter().map(|(n, id)| (n.as_str(), *id)).collect();
    let mut ids: Vec<i32> = Vec::new();
    for (_, _, id) in find_names(text, &names) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let cited: Vec<&Source> = sources
        .iter()
        .enumerate()
        .filter(|(n, s)| !s.commands.is_empty() && text.contains(&format!("[{}]", n + 1)))
        .map(|(_, s)| s)
        .collect();
    if ids.is_empty() && cited.is_empty() {
        return Vec::new();
    }
    let types = command_types();
    for source in cited {
        for kind in &source.commands {
            if let Some((id, _)) = types.iter().find(|(_, t)| t == kind)
                && !ids.contains(id)
            {
                ids.push(*id);
            }
        }
    }
    ids.into_iter()
        .map(|id| Named {
            id,
            reference: types
                .iter()
                .find(|(i, _)| *i == id)
                .and_then(|(_, kind)| sources.iter().position(|s| s.commands.contains(kind)))
                .map(|n| n + 1),
        })
        .collect()
}

/// The rows of `named`, by category in Add step's order (the answer's
/// order within one), each category's first with its header; the library
/// modules (`library`, as the picker lists them) last.
fn command_rows(
    named: &[Named],
    added: &HashMap<i32, usize>,
    library: &[CommandDef],
) -> ModelRc<AiCommand> {
    let metas = all_command_meta();
    let mut rows: Vec<(u8, AiCommand)> = named
        .iter()
        .filter_map(|n| {
            // Library modules last, as in the picker.
            let (order, def) = match metas.iter().find(|m| m.id == n.id) {
                Some(m) => (m.category.display_order(), to_command_def(m)),
                None => (u8::MAX, library.iter().find(|d| d.id == n.id)?.clone()),
            };
            Some((
                order,
                AiCommand {
                    def,
                    reference: n
                        .reference
                        .map_or(SharedString::new(), |r| r.to_string().into()),
                    added: added.get(&n.id).is_some_and(|c| *c > 0),
                    group_first: false,
                    group_count: 0,
                },
            ))
        })
        .collect();
    rows.sort_by_key(|(order, _)| *order);
    for i in 0..rows.len() {
        let order = rows[i].0;
        rows[i].1.group_first = i == 0 || rows[i - 1].0 != order;
        rows[i].1.group_count = rows.iter().filter(|(o, _)| *o == order).count() as i32;
    }
    ModelRc::new(VecModel::from(
        rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>(),
    ))
}

/// The generator of the connection in use, with this computer's key.
fn settings_generator(
    app_state: &UiState,
    task: Task,
) -> Result<Box<dyn PipelineGenerator>, String> {
    let keys = app_state
        .local_backend()
        .load_llm_keys()
        .map_err(|e| format!("The API keys couldn't be read: {e}"))?;
    let settings = app_state.llm_settings();
    evanalyzer_app::llm::generator(&settings, None, None, task, &keys).map_err(|e| {
        let text = e.to_string();
        if text.contains("no API key") {
            let name = settings
                .connection_for(task)
                .map_or_else(|| "Claude".to_string(), |c| c.connection.name);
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

/// Shows the models asked on the composer's chip and in its menu: a
/// section per connection, its name as caption; the chip per tab, as a
/// Build and an Ask each ask their own.
pub fn show_model(state: &AiAssistantState, settings: &LlmSettings) {
    let mut names: Vec<SharedString> = Vec::new();
    let mut details: Vec<SharedString> = Vec::new();
    let mut captions: Vec<SharedString> = Vec::new();
    for c in &settings.connections {
        match &c.kind {
            LlmConnectionKind::Claude(_) => {
                for (i, m) in CLAUDE_MODELS.iter().enumerate() {
                    captions.push(if i == 0 {
                        c.name.to_uppercase().into()
                    } else {
                        "".into()
                    });
                    names.push(short_model(m.1).into());
                    details.push(["strongest", "faster", "cheapest"][i].into());
                }
            }
            LlmConnectionKind::OpenAiCompatible(server) => {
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
    let sections = captions.iter().filter(|c| !c.is_empty()).count() as i32;
    state.set_model_names(ModelRc::new(VecModel::from(names)));
    state.set_model_details(ModelRc::new(VecModel::from(details)));
    state.set_model_captions(ModelRc::new(VecModel::from(captions)));
    state.set_model_sections(sections);
    state.set_build_model(model_choice(settings, Task::Build));
    state.set_ask_model(model_choice(settings, Task::Ask));
}

/// "Claude Sonnet 5.5" → "Sonnet 5.5".
fn short_model(name: &str) -> String {
    name.strip_prefix("Claude ").unwrap_or(name).to_string()
}

/// The chip of `task`: its label, its entry in the menu ([`chip_entries`])
/// and its thinking level.
fn model_choice(settings: &LlmSettings, task: Task) -> AiModelChoice {
    let Some(used) = settings.connection_for(task) else {
        return AiModelChoice {
            label: SharedString::new(),
            selected: -1,
            effort: 2,
            effort_enabled: false,
            off: true,
        };
    };
    let selected = chip_entries(settings)
        .iter()
        .position(|(id, model)| {
            *id == used.id
                && match (&used.kind, model) {
                    (LlmConnectionKind::Claude(_), Some(m)) => used.model == *m,
                    (LlmConnectionKind::OpenAiCompatible(_), None) => true,
                    _ => false,
                }
        })
        .map_or(-1, |i| i as i32);
    match &used.effort {
        Some(level) => {
            let effort = effort_index(level);
            let level = ["Low", "Medium", "High", "Max"][effort as usize];
            AiModelChoice {
                label: format!("{} · {level}", short_model(&claude_model_name(&used.model))).into(),
                selected,
                effort,
                effort_enabled: true,
                off: false,
            }
        }
        None => AiModelChoice {
            label: provider_name(settings, task).into(),
            selected,
            effort: 2,
            effort_enabled: false,
            off: false,
        },
    }
}

/// The model `task` asks, as the panel's head shows it ("Claude Sonnet
/// 5.5", "qwen3:8b · local", "anthropic/claude-sonnet-4.5 · openrouter.ai";
/// "" with no connection).
pub fn provider_name(settings: &LlmSettings, task: Task) -> String {
    let Some(used) = settings.connection_for(task) else {
        return String::new();
    };
    match &used.kind {
        LlmConnectionKind::Claude(_) => claude_model_name(&used.model),
        LlmConnectionKind::OpenAiCompatible(s) => {
            format!("{} · {}", used.model, server_name(&s.base_url))
        }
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
    use crate::{AddedStep, CommandDef};
    use evanalyzer_app::llm::Message;
    use evanalyzer_app::llm::{Completion, LlmError, Tokens};
    use evanalyzer_app::project::utils::assign_step_ids;
    use evanalyzer_app::user::AskChoice;
    use evanalyzer_cfg::load_project_settings_from_str;
    use slint::Model;

    #[test]
    fn provider_name_names_model_and_server() {
        let mut settings = LlmSettings {
            build: Some(LlmChoice::of("ollama")),
            ..Default::default()
        };
        assert_eq!(provider_name(&settings, Task::Build), "qwen3:8b · local");
        let LlmConnectionKind::OpenAiCompatible(server) = &mut settings.connections[1].kind else {
            panic!("not a server");
        };
        server.base_url = "https://openrouter.ai/api/v1".into();
        server.model = "anthropic/claude-sonnet-4.5".into();
        assert_eq!(
            provider_name(&settings, Task::Build),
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
        // Claude for both: by default an Ask only searches the manual and
        // Build is off.
        let mut llm = LlmSettings::default();
        llm.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        llm.set_choice(Task::Ask, Some(LlmChoice::of("claude")));
        app_state.save_llm_settings(llm);
        let fake = Fake::default();
        *fake.answers.lock().unwrap() = answers.to_vec();
        let made = fake.clone();
        let controller = Arc::new(AiAssistantController::with_generator(
            ui.as_weak(),
            app_state.clone(),
            controller_for(ui.as_weak(), app_state.clone()),
            Box::new(move |_: &UiState, _: Task| {
                Ok(Box::new(made.clone()) as Box<dyn PipelineGenerator>)
            }),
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
            .filter(|m| m.kind != USAGE && m.kind != SOURCES && m.kind != COMMANDS)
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

    fn test_picture(name: &str) -> ChatPicture {
        ChatPicture {
            name: name.into(),
            line: "4 × 4 px".into(),
            facts: "pixel size unknown".into(),
            thumb: SharedPixelBuffer::new(4, 4),
            picture: Some(Picture {
                name: name.into(),
                png: Arc::from(&[1u8][..]),
                width: 4,
                height: 4,
                facts: "pixel size unknown".into(),
            }),
        }
    }

    /// A region dragged over the shown image becomes a chip with its
    /// facts, cut to the image; one outside it is an error, no chip.
    #[test]
    fn a_region_of_the_shown_image_becomes_a_chip_with_its_facts() {
        let s = setup(&[]);
        s.ui.set_display_image(slint::Image::from_rgb8(
            SharedPixelBuffer::<Rgb8Pixel>::new(2, 2),
        ));
        let view = s.ui.global::<ViewportState>();
        view.set_hr_img_w(2.0);
        view.set_hr_img_h(2.0);
        let state = s.ui.global::<AiAssistantState>();
        state.invoke_start_capture();
        assert!(state.get_capturing());
        state.invoke_capture(0.2, 0.3, 5.0, 5.0, false);
        assert!(!state.get_capturing());
        let chips = state.get_pictures();
        assert_eq!(chips.row_count(), 1);
        let chip = chips.row_data(0).unwrap();
        assert_eq!(chip.name, "Region 1");
        assert_eq!(chip.line, "2 × 2 px");
        assert!(
            chip.facts.contains("region x 0, y 0, 2 × 2 px"),
            "{}",
            chip.facts
        );
        assert!(chip.facts.contains("channels shown: Ch0"), "{}", chip.facts);

        state.invoke_capture(5.0, 5.0, 1.0, 1.0, false);
        assert_eq!(state.get_pictures().row_count(), 1);
        assert_eq!(
            messages(&s.ui).last().unwrap(),
            &(ERROR, "The region lies outside the image.".into())
        );
        state.invoke_remove_picture(0);
        assert_eq!(state.get_pictures().row_count(), 0);
    }

    /// Pictures go with the question - once the user agreed that they may
    /// leave this computer - and show over it, no longer as chips. The
    /// next question names them, but doesn't send them again.
    #[test]
    fn pictures_go_with_the_question_once_agreed() {
        let s = setup(&["Use Cellpose.".into(), "Yes.".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller
            .chat
            .lock()
            .unwrap()
            .pictures
            .push(test_picture("Region 1"));
        s.controller.push();
        assert_eq!(state.get_pictures().row_count(), 1);
        // Claude, not allowed yet: asked first, nothing sent, the draft kept.
        state.set_draft("Which command?".into());
        s.controller.send("Which command?");
        drain_ui_queue();
        assert!(state.get_privacy_open());
        assert_eq!(state.get_privacy_to(), "Claude");
        assert!(s.fake.chats.lock().unwrap().is_empty());
        assert_eq!(state.get_draft(), "Which command?");

        state.invoke_privacy_answer(true, true);
        drain_ui_queue();
        assert!(!state.get_privacy_open());
        {
            let chats = s.fake.chats.lock().unwrap();
            assert_eq!(chats.len(), 1);
            let last = chats[0].last().unwrap();
            assert_eq!(last.pictures.len(), 1);
            assert!(
                last.content.contains("Picture 1 \"Region 1\""),
                "{}",
                last.content
            );
        }
        assert_eq!(state.get_pictures().row_count(), 0);
        let question = all_messages(&s.ui)
            .into_iter()
            .find(|m| m.kind == USER)
            .unwrap();
        assert_eq!(question.pictures.row_count(), 1);
        assert!(
            s.app_state
                .llm_settings()
                .connection_for(Task::Build)
                .unwrap()
                .pictures_allowed
        );

        s.controller
            .chat
            .lock()
            .unwrap()
            .pictures
            .push(test_picture("Region 2"));
        s.controller.send("And this one?");
        drain_ui_queue();
        assert!(!state.get_privacy_open(), "not asked again");
        let chats = s.fake.chats.lock().unwrap();
        let chat = &chats[1];
        assert!(
            chat.iter()
                .any(|m| m.content.contains("not sent again: Region 1."))
        );
        let sent: Vec<&str> = chat
            .iter()
            .flat_map(|m| m.pictures.iter().map(|p| p.name.as_str()))
            .collect();
        assert_eq!(sent, ["Region 2"]);
        drop(chats);

        // The first question folds to a row and keeps its picture, opened
        // as well as folded.
        let first = |s: &Setup| {
            all_messages(&s.ui)
                .into_iter()
                .find(|m| m.kind == USER && m.turn == 0)
                .unwrap()
        };
        assert_eq!((first(&s).fold, first(&s).pictures.row_count()), (1, 1));
        s.controller.toggle_turn(0);
        assert_eq!((first(&s).fold, first(&s).pictures.row_count()), (2, 1));
    }

    /// "What is sent" shows the draft's request by its parts, the user's
    /// with Leave out switches. Send there sends it as shown - a picture
    /// left out stays home, the earlier chat left out isn't sent - without
    /// asking about the pictures again; what was left out is for that
    /// question only.
    #[test]
    fn what_is_sent_shows_the_parts_and_sends_without_what_is_left_out() {
        let s = setup(&["Otsu.".into(), "Yes.".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller.send("Which threshold?");
        drain_ui_queue();
        {
            let mut chat = s.controller.chat.lock().unwrap();
            chat.pictures.push(test_picture("Region 1"));
            chat.pictures.push(test_picture("Region 2"));
        }
        state.set_draft("And here?".into());
        state.invoke_show_sent();
        drain_ui_queue();
        let dialog = || s.ui.global::<GlobalAppState>().get_active_dialog();
        assert_eq!(dialog(), DialogType::AiSent);
        assert!(!state.get_sent_busy());
        let rows = |rows: ModelRc<crate::AiSentPart>| -> Vec<(String, i32)> {
            rows.iter().map(|r| (r.name.to_string(), r.leave)).collect()
        };
        let ours = rows(state.get_sent_ours());
        assert_eq!(ours[0], ("Rules".to_string(), 0));
        assert!(ours.iter().all(|(_, leave)| *leave == 0), "{ours:?}");
        let yours = rows(state.get_sent_yours());
        for (name, leave) in [
            ("Earlier chat", 1),
            ("Picture 1 · Region 1", 1),
            ("Picture 2 · Region 2", 1),
            ("Current project", 1),
            ("Your question", 2),
        ] {
            assert!(yours.contains(&(name.to_string(), leave)), "{yours:?}");
        }
        // It opens on the first picture.
        assert_eq!(state.get_sent_name(), "Picture 1 · Region 1");
        assert!(state.get_sent_summary().contains("2 pictures"));

        let index = |name: &str| {
            state
                .get_sent_yours()
                .iter()
                .find(|r| r.name == name)
                .unwrap()
                .index
        };
        state.invoke_sent_leave(index("Picture 1 · Region 1"));
        drain_ui_queue();
        state.invoke_sent_leave(index("Earlier chat"));
        drain_ui_queue();
        let left: Vec<String> = state
            .get_sent_yours()
            .iter()
            .filter(|r| r.left_out)
            .map(|r| r.name.to_string())
            .collect();
        assert_eq!(left, ["Earlier chat", "Region 1"]);
        assert!(state.get_sent_summary().contains("1 picture"));
        assert!(state.invoke_sent_all_text().contains("Left out: not sent"));

        state.invoke_sent_send();
        drain_ui_queue();
        assert!(!state.get_privacy_open(), "not asked: they saw it go");
        assert_eq!(dialog(), DialogType::None);
        {
            let chats = s.fake.chats.lock().unwrap();
            let last = chats.last().unwrap();
            assert_eq!(last.len(), 2, "rules and the question, no earlier chat");
            let pictures: Vec<&str> = last
                .iter()
                .flat_map(|m| m.pictures.iter().map(|p| p.name.as_str()))
                .collect();
            assert_eq!(pictures, ["Region 2"]);
        }
        let chat = s.controller.chat.lock().unwrap();
        assert!(chat.pictures.is_empty());
        assert_eq!(chat.left_out, LeftOut::default());
        assert!(!chat.agreed);
        assert!(chat.sent.is_none());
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

    fn page(title: &str, kind: &str) -> Source {
        Source {
            title: title.into(),
            section: String::new(),
            description: String::new(),
            url: format!("https://evanalyzer.org/{}/", kind.to_lowercase()),
            image: None,
            commands: vec![kind.into()],
        }
    }

    /// The pages and their commands come at once, a fast first list; the
    /// answer then sorts it: what it cites or names stays, of the rest only
    /// what was opened or added.
    #[test]
    fn the_first_list_comes_with_the_pages_and_the_answer_sorts_it() {
        let s = setup(&[]);
        let generation = {
            let mut chat = s.controller.chat.lock().unwrap();
            chat.shown.push((USER, "How do I split nuclei?".into()));
            chat.shown.push((WAITING, String::new()));
            chat.busy = true;
            chat.generation
        };
        let state = s.ui.global::<AiAssistantState>();
        assert!(!state.get_waiting_searched());
        let pages = vec![
            page("AI Cellpose Segmentation", "CELLPOSE"),
            page("AI StarDist Segmentation", "STARDIST"),
            page("Watershed", "WATERSHED"),
        ];
        let first = page_commands(&pages);
        assert_eq!(first.len(), 3);
        assert_eq!(first[2].reference, Some(3));
        s.controller.found(generation, pages, first, 25_100);
        let kinds: Vec<i32> = all_messages(&s.ui).iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [USER, WAITING, COMMANDS, SOURCES],
            "at once, under the answer's place, while it thinks"
        );
        assert!(state.get_waiting_searched());
        assert_eq!(state.get_waiting_pages(), "3 pages");
        assert_eq!(state.get_waiting_tokens(), "about 25.1k tokens");
        assert_eq!(rows(&s.ui).len(), 3);

        let stardist = command_id("AI Stardist Segmentation");
        s.controller.chat.lock().unwrap().opened.insert(stardist);
        s.controller.answered(
            generation,
            "How do I split nuclei?".into(),
            Ok(Answer::Text {
                text: "Use AI Cellpose Segmentation [1].".into(),
                requests: Requests::default(),
            }),
        );
        let kinds: Vec<i32> = all_messages(&s.ui).iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [USER, ANSWER, COMMANDS, SOURCES],
            "the answer in the waiting slot's place"
        );
        let mut ids: Vec<i32> = rows(&s.ui).iter().map(|r| r.def.id).collect();
        ids.sort_unstable();
        let mut wanted = vec![command_id("AI Cellpose Segmentation"), stardist];
        wanted.sort_unstable();
        assert_eq!(ids, wanted, "Watershed, neither cited nor opened, goes");
    }

    /// The library's modules are suggested like commands: a first list
    /// by the question's words, the model knows them, the answer's names
    /// become links and rows (after the commands), "+" adds one.
    #[test]
    fn library_modules_are_suggested_and_added_like_commands() {
        let module = LIBRARY_MODULE_PICKER_ID_BASE;
        let library = vec![LibraryModule {
            id: module,
            name: "Nuclei Count".into(),
            summary: "Segments nuclei and counts them".into(),
            description: String::new(),
        }];
        let first = matching_modules("How do I count my nuclei?", &library);
        assert_eq!(
            first,
            [Named {
                id: module,
                reference: None
            }]
        );
        assert!(matching_modules("How do I save?", &library).is_empty());

        let s = setup(&["Use the **Nuclei Count** module, then Watershed.".into()]);
        let picker = s.ui.global::<CommandPickerState>();
        picker.on_library_modules(move || {
            ModelRc::new(VecModel::from(vec![CommandDef {
                id: module,
                name: "Nuclei Count".into(),
                summary: "Segments nuclei and counts them".into(),
                category: crate::StepCategory::Module,
                is_module: true,
                ..Default::default()
            }]))
        });
        picker.on_describe(move |id| CommandDef {
            id,
            name: if id == module {
                "Nuclei Count".into()
            } else {
                "".into()
            },
            ..Default::default()
        });
        let panel = s.ui.global::<PipelinesPanelState>();
        let asked: Arc<Mutex<Vec<i32>>> = Arc::default();
        let log = asked.clone();
        panel.on_add_command(move |id| {
            log.lock().unwrap().push(id);
            AddedStep {
                step_id: 4,
                pipeline_id: 1,
                place: "after step 3 · Nuclei".into(),
            }
        });
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller.send("How do I count nuclei?");
        drain_ui_queue();

        let sent = s.fake.chats.lock().unwrap()[0]
            .last()
            .unwrap()
            .content
            .clone();
        assert!(
            sent.contains("- Nuclei Count: Segments nuclei and counts them"),
            "{sent}"
        );
        let text = answer_text(&s.ui);
        assert!(
            text.contains(&format!("[Nuclei Count](eva:command/{module})")),
            "{text}"
        );
        let rows = rows(&s.ui);
        assert_eq!(rows.last().unwrap().def.id, module, "modules last");
        assert!(rows.last().unwrap().group_first);
        assert!(rows.iter().any(|r| r.def.id == command_id("Watershed")));

        state.invoke_open_command(module);
        assert_eq!(state.get_detail_id(), module);
        assert_eq!(state.get_detail().name, "Nuclei Count");
        state.invoke_add_command(module);
        assert_eq!(*asked.lock().unwrap(), [module]);
        assert_eq!(state.get_added_name(), "Nuclei Count");
    }

    /// A stream tells the panel each new phase at once, the text at most
    /// every 100 ms; a Build's text (JSON) not at all.
    #[test]
    fn a_stream_tells_phases_at_once_and_text_now_and_then() {
        let mut ask = Streaming::new(true);
        assert_eq!(ask.take(Delta::Thinking("hm")).unwrap().phase, 1);
        assert!(
            ask.take(Delta::Thinking("more")).is_none(),
            "still thinking"
        );
        let first = ask.take(Delta::Text("Use ")).unwrap();
        assert_eq!((first.phase, first.text.as_str()), (2, "Use "));
        assert!(ask.take(Delta::Text("Otsu.")).is_none(), "within 100 ms");
        std::thread::sleep(Streaming::EVERY);
        assert_eq!(
            ask.take(Delta::Text(" Done.")).unwrap().text,
            "Use Otsu. Done."
        );
        // Thinking again (a Build's next request) stays writing.
        assert!(ask.take(Delta::Thinking("")).is_none());

        let mut build = Streaming::new(false);
        let update = build.take(Delta::Text("{\"pipelines\": []}")).unwrap();
        assert_eq!(update.phase, 2);
        assert!(update.text.is_empty() && update.written > 0);
    }

    /// The waiting slot follows the model: thinking from its second,
    /// thought for how long once it writes, the text as written - then the
    /// answer takes its place.
    #[test]
    fn the_waiting_slot_follows_the_stream_and_the_answer_replaces_it() {
        let s = setup(&[]);
        let generation = {
            let mut chat = s.controller.chat.lock().unwrap();
            chat.shown.push((USER, "How do I split nuclei?".into()));
            chat.shown.push((WAITING, String::new()));
            chat.busy = true;
            chat.generation
        };
        let state = s.ui.global::<AiAssistantState>();
        state.set_waiting_seconds(5);
        let update = |phase: i32, text: &str| StreamUpdate {
            phase,
            written: 210,
            text: text.into(),
        };
        s.controller.streamed(generation, update(1, ""));
        assert_eq!(state.get_waiting_phase(), 1);
        assert_eq!(state.get_waiting_think_from(), 5);
        assert_eq!(state.get_waiting_thought(), -1);

        state.set_waiting_seconds(12);
        s.controller
            .streamed(generation, update(2, "\n\nUse **Watershed**"));
        assert_eq!(state.get_waiting_phase(), 2);
        assert_eq!(state.get_waiting_thought(), 7);
        assert_eq!(state.get_waiting_written(), "210 tokens");
        let blocks: Vec<String> = state
            .get_waiting_blocks()
            .iter()
            .map(|b| b.text.to_string())
            .collect();
        assert_eq!(blocks, ["Use **Watershed**"]);

        // An old request's stream changes nothing.
        s.controller.streamed(generation + 1, update(1, ""));
        assert_eq!(state.get_waiting_phase(), 2);
        let scrolled = state.get_scroll_seq();

        s.controller.answered(
            generation,
            "How do I split nuclei?".into(),
            Ok(Answer::Text {
                text: "Use Watershed.".into(),
                requests: Requests::default(),
            }),
        );
        let kinds: Vec<i32> = all_messages(&s.ui).iter().map(|m| m.kind).collect();
        assert!(!kinds.contains(&WAITING), "{kinds:?}");
        assert!(kinds.contains(&ANSWER));
        // The user reads it where it was typed: the chat doesn't move.
        assert_eq!(state.get_scroll_seq(), scrolled);
    }

    /// A prompt sent brings its question to the top; a note at the end
    /// scrolls there.
    #[test]
    fn a_prompt_scrolls_to_its_question_a_note_to_the_end() {
        let s = setup(&["Yes.".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        let before = state.get_scroll_seq();
        s.controller.send("Hello?");
        assert_eq!(state.get_scroll_seq(), before + 1);
        assert!(!state.get_scroll_bottom());
        drain_ui_queue();
        assert_eq!(
            state.get_scroll_seq(),
            before + 1,
            "the answer moves nothing"
        );
        s.controller.say(NOTE, "Discarded.");
        s.controller.push();
        assert_eq!(state.get_scroll_seq(), before + 2);
        assert!(state.get_scroll_bottom());
    }

    #[test]
    fn a_name_in_one_word_is_found_in_words_too() {
        assert_eq!(spellings("GaussianBlur"), ["GaussianBlur", "Gaussian Blur"]);
        assert_eq!(
            spellings("AI Cellpose Segmentation"),
            ["AI Cellpose Segmentation"]
        );
        let names = [("Blur", 1), ("Gaussian Blur", 2)];
        let found: Vec<i32> = find_names("Apply Gaussian Blur, or Blur.", &names)
            .into_iter()
            .map(|(_, _, id)| id)
            .collect();
        assert_eq!(found, [2, 1]);
    }

    /// An Ask shows the manual's pages it is answered from as links under
    /// the answer: numbered, with their address.
    #[test]
    fn ask_shows_the_manual_s_pages_under_the_answer() {
        let s = setup(&["Yes: **AI Cellpose Segmentation** [1].".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller
            .send("Is there a command which can run Cellpose?");
        drain_ui_queue();

        let kinds: Vec<i32> = state.get_latest().iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [USER, ANSWER, USAGE, COMMANDS, SOURCES]);
        let found = state.get_latest().row_data(4).unwrap().sources;
        let cards: Vec<AiSource> = found.iter().collect();
        assert_eq!(cards[0].number, 1);
        let cellpose = cards
            .iter()
            .find(|c| c.title == "AI Cellpose Segmentation")
            .expect("the Cellpose page is found");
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

    fn command_id(name: &str) -> i32 {
        all_command_meta()
            .into_iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no command {name}"))
            .id
    }

    /// The Ask of board F: the answer's command names as links, the
    /// commands under it by category, each with its page's number.
    fn ask_cellpose() -> Setup {
        let s = setup(&[
            "Yes. **AI Cellpose Segmentation** runs Cellpose-SAM [1]; then \
             Watershed splits touching cells. `Threshold` is code."
                .into(),
        ]);
        s.ui.global::<AiAssistantState>().set_mode(1);
        s.controller.send("Is cellpose available in EVA?");
        drain_ui_queue();
        s
    }

    fn rows(ui: &AppWindow) -> Vec<AiCommand> {
        let latest = ui.global::<AiAssistantState>().get_latest();
        latest
            .iter()
            .find(|m| m.kind == COMMANDS)
            .map(|m| m.commands.iter().collect())
            .unwrap_or_default()
    }

    /// The number the Cellpose page is cited by in the latest answer.
    fn cellpose_number(ui: &AppWindow) -> String {
        let latest = ui.global::<AiAssistantState>().get_latest();
        let sources = latest.iter().find(|m| m.kind == SOURCES).unwrap().sources;
        let card = sources
            .iter()
            .find(|c| c.title == "AI Cellpose Segmentation")
            .expect("the Cellpose page is found");
        card.number.to_string()
    }

    fn answer_text(ui: &AppWindow) -> String {
        let latest = ui.global::<AiAssistantState>().get_latest();
        let answer = latest.iter().find(|m| m.kind == ANSWER).unwrap();
        answer.blocks.iter().map(|b| b.text.to_string()).collect()
    }

    #[test]
    fn an_answer_s_commands_are_links_and_rows_by_category() {
        let s = ask_cellpose();
        let cellpose = command_id("AI Cellpose Segmentation");
        let watershed = command_id("Watershed");
        let text = answer_text(&s.ui);
        assert!(
            text.contains(&format!(
                "[AI Cellpose Segmentation](eva:command/{cellpose})"
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!("(eva:command/{watershed})")),
            "{text}"
        );
        assert!(text.contains("`Threshold`"), "code stays code: {text}");

        let rows = rows(&s.ui);
        let names: Vec<String> = rows.iter().map(|r| r.def.name.to_string()).collect();
        assert!(
            names.contains(&"AI Cellpose Segmentation".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"Watershed".to_string()), "{names:?}");
        assert!(
            !names.contains(&"Threshold".to_string()),
            "not from code: {names:?}"
        );
        let row = rows.iter().find(|r| r.def.id == cellpose).unwrap();
        assert_eq!(
            row.reference,
            cellpose_number(&s.ui),
            "the number of its page"
        );
        assert!(!row.added);
        // A header per category, with its count.
        let firsts = rows.iter().filter(|r| r.group_first).count();
        let categories: BTreeSet<String> = rows
            .iter()
            .map(|r| format!("{:?}", r.def.category))
            .collect();
        assert_eq!(firsts, categories.len());
        assert!(rows[0].group_first);
    }

    #[test]
    fn a_command_s_details_open_in_the_panel_and_back_returns() {
        let s = ask_cellpose();
        let state = s.ui.global::<AiAssistantState>();
        let picker = s.ui.global::<CommandPickerState>();
        picker.on_describe(|id| {
            let mut def = CommandDef::default();
            def.id = id;
            def.name = "AI Cellpose Segmentation".into();
            def.ram = "168 MB per analysis thread".into();
            def
        });
        let cellpose = command_id("AI Cellpose Segmentation");

        state.invoke_answer_link(format!("eva:command/{cellpose}").into());
        assert_eq!(state.get_detail_id(), cellpose);
        assert_eq!(state.get_detail().ram, "168 MB per analysis thread");
        assert_eq!(state.get_detail_reference(), cellpose_number(&s.ui));
        assert_eq!(
            state.get_detail_url(),
            "https://evanalyzer.org/commands/ai-segmentation/cellpose/"
        );
        assert!(!state.get_detail_added());

        // A new question goes back to the answer.
        s.controller.send("And StarDist?");
        assert_eq!(state.get_detail_id(), -1);
    }

    #[test]
    fn plus_adds_the_command_shows_it_with_undo_and_undo_takes_it_out() {
        let s = ask_cellpose();
        let state = s.ui.global::<AiAssistantState>();
        let panel = s.ui.global::<PipelinesPanelState>();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = asked.clone();
        panel.on_add_command(move |id| {
            log.lock().unwrap().push(format!("add {id}"));
            AddedStep {
                step_id: 7,
                pipeline_id: 1,
                place: "after step 3 · Nuclei".into(),
            }
        });
        let log = asked.clone();
        panel.on_remove_added_step(move |pipeline, step| {
            log.lock()
                .unwrap()
                .push(format!("remove {pipeline} {step}"));
            true
        });
        let cellpose = command_id("AI Cellpose Segmentation");

        state.invoke_add_command(cellpose);
        assert_eq!(state.get_added_name(), "AI Cellpose Segmentation");
        assert_eq!(state.get_added_place(), "after step 3 · Nuclei");
        let row = rows(&s.ui)
            .into_iter()
            .find(|r| r.def.id == cellpose)
            .unwrap();
        assert!(row.added, "its + is a ✓");
        assert!(!answer_text(&s.ui).contains("eva:add/"), "no + in the text");

        state.invoke_undo_add();
        assert_eq!(
            *asked.lock().unwrap(),
            [format!("add {cellpose}"), "remove 1 7".to_string()]
        );
        assert_eq!(state.get_added_name(), "");
        let row = rows(&s.ui)
            .into_iter()
            .find(|r| r.def.id == cellpose)
            .unwrap();
        assert!(!row.added, "a + again");
        state.invoke_undo_add();
        assert_eq!(asked.lock().unwrap().len(), 2, "nothing left to undo");
    }

    #[test]
    fn nothing_is_added_where_no_pipeline_takes_it() {
        let s = ask_cellpose();
        let state = s.ui.global::<AiAssistantState>();
        s.ui.global::<PipelinesPanelState>()
            .on_add_command(|_| AddedStep {
                step_id: -1,
                pipeline_id: -1,
                place: SharedString::new(),
            });
        state.invoke_add_command(command_id("Watershed"));
        assert_eq!(state.get_added_name(), "");
        assert!(rows(&s.ui).iter().all(|r| !r.added));
    }

    #[test]
    fn names_are_found_as_whole_words_longest_first_not_in_code() {
        let names = [("Fill Holes", 1), ("Fill Object Holes", 2), ("Blur", 3)];
        let text = "Fill Object Holes, then Fill Holes; `Blur` and Blurry, [Blur](x) and Blur.";
        let found: Vec<i32> = find_names(text, &names)
            .into_iter()
            .map(|(_, _, id)| id)
            .collect();
        assert_eq!(found, [2, 1, 3]);
        let linked = link_commands("Use Blur.", &[("Blur".to_string(), 3)]);
        assert_eq!(linked, "Use [Blur](eva:command/3).");
    }

    /// Without a working AI connection an Ask still shows the manual's
    /// pages, under the connection's error.
    #[test]
    fn ask_without_a_model_still_shows_the_manual_s_pages() {
        let ui = test_ui_window();
        let app_state = ui_state_with_window(&ui, project_with_one_image());
        let mut llm = LlmSettings::default();
        llm.set_choice(Task::Build, Some(LlmChoice::of("claude")));
        llm.set_choice(Task::Ask, Some(LlmChoice::of("claude")));
        app_state.save_llm_settings(llm);
        let controller = Arc::new(AiAssistantController::with_generator(
            ui.as_weak(),
            app_state.clone(),
            controller_for(ui.as_weak(), app_state),
            Box::new(|_: &UiState, _: Task| Err("No API key for Claude.".into())),
        ));
        controller.attach_callbacks();
        let state = ui.global::<AiAssistantState>();
        state.set_mode(1);
        controller.send("How do I save the project?");
        drain_ui_queue();

        // The commands of the pages too, if they describe any.
        let kinds: Vec<i32> = state
            .get_latest()
            .iter()
            .map(|m| m.kind)
            .filter(|k| *k != COMMANDS)
            .collect();
        assert_eq!(kinds, [USER, ERROR, SOURCES]);
        assert!(!state.get_busy());
        // A Build without a model shows only the error.
        state.set_mode(0);
        controller.send("count nuclei");
        drain_ui_queue();
        let kinds: Vec<i32> = state.get_latest().iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [USER, ERROR]);
    }

    /// By default nothing is sent: an Ask only finds the manual's pages,
    /// without error; a Build says it needs a model.
    #[test]
    fn without_a_model_ask_searches_the_manual_and_build_is_off() {
        let s = setup(&["never asked".into()]);
        s.app_state.save_llm_settings(LlmSettings::default());
        let state = s.ui.global::<AiAssistantState>();
        show_model(&state, &s.app_state.llm_settings());
        assert!(state.get_ask_model().off && state.get_build_model().off);
        state.set_mode(1);
        s.controller.send("How do I save the project?");
        drain_ui_queue();
        assert!(s.fake.chats.lock().unwrap().is_empty(), "no model asked");
        let kinds: Vec<i32> = state
            .get_latest()
            .iter()
            .map(|m| m.kind)
            .filter(|k| *k != COMMANDS)
            .collect();
        assert_eq!(kinds, [USER, SOURCES]);
        assert!(!state.get_busy());

        state.set_mode(0);
        s.controller.send("count the nuclei");
        drain_ui_queue();
        assert!(s.fake.chats.lock().unwrap().is_empty(), "no model asked");
        let latest: Vec<(i32, String)> = state
            .get_latest()
            .iter()
            .map(|m| (m.kind, m.text.to_string()))
            .collect();
        assert_eq!(latest.last(), Some(&(ERROR, BUILD_OFF.to_string())));
    }

    /// The chip's "no model" entry, per tab: "Manual only" for an Ask,
    /// "Off" for Build; picking a model asks it again.
    #[test]
    fn the_chip_switches_a_tab_to_no_model_and_back() {
        let s = setup(&[]);
        let state = s.ui.global::<AiAssistantState>();
        state.invoke_pick_none(1);
        let settings = s.app_state.llm_settings();
        assert_eq!(settings.ask, AskChoice::Manual);
        assert!(settings.build.is_some(), "Build keeps its model");
        assert!(state.get_ask_model().off && !state.get_build_model().off);
        state.invoke_pick_none(0);
        assert!(s.app_state.llm_settings().build.is_none());
        assert!(state.get_build_model().off);
        state.invoke_pick_model(1, 0);
        assert!(!state.get_ask_model().off && state.get_build_model().off);
        assert_eq!(state.get_ask_model().label, "Opus 5.5 · High");
    }

    /// A request carries only the last `earlierTurns` turns; when older
    /// ones stop going, the chat says so once. 0 sends none.
    #[test]
    fn only_the_last_turns_go_and_the_chat_says_so_once() {
        let answers: Vec<String> = (1..=5).map(|n| format!("Answer {n}.")).collect();
        let s = setup(&answers);
        let mut settings = s.app_state.llm_settings();
        settings.earlier_turns = 2;
        s.app_state.save_llm_settings(settings);
        s.ui.global::<AiAssistantState>().set_mode(1);
        let earlier_users = |chat: &Vec<Message>| {
            // The last user message is the question itself.
            chat.iter().filter(|m| m.role == Role::User).count() - 1
        };
        for n in 1..=4 {
            s.controller.send(&format!("Question {n}?"));
            drain_ui_queue();
        }
        let chats = s.fake.chats.lock().unwrap().clone();
        let sent: Vec<usize> = chats.iter().map(earlier_users).collect();
        assert_eq!(sent, [0, 1, 2, 2]);
        let last = chats.last().unwrap();
        assert!(!last.iter().any(|m| m.content.contains("Question 1?")));
        let notes = messages(&s.ui)
            .into_iter()
            .filter(|(k, t)| *k == NOTE && t == EARLIER_DROPPED)
            .count();
        assert_eq!(notes, 1, "said once");

        let mut settings = s.app_state.llm_settings();
        settings.earlier_turns = 0;
        s.app_state.save_llm_settings(settings);
        s.controller.send("Question 5?");
        drain_ui_queue();
        let chats = s.fake.chats.lock().unwrap().clone();
        assert_eq!(earlier_users(chats.last().unwrap()), 0);
    }

    #[test]
    fn a_stopped_request_drops_its_answer() {
        let s = setup(&["Too late.".into()]);
        s.ui.global::<AiAssistantState>().set_mode(1);
        s.controller.send("Hello?");
        assert!(
            all_messages(&s.ui).iter().any(|m| m.kind == WAITING),
            "the answer's place under the question"
        );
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

    /// The Ask tab's chip chooses what questions ask, the Build tab's what
    /// builds ask: Haiku for questions leaves Opus for builds, each with
    /// its own thinking level.
    #[test]
    fn ask_and_build_each_choose_their_model() {
        let s = setup(&[]);
        let state = s.ui.global::<AiAssistantState>();
        s.app_state.save_llm_settings(LlmSettings::default());
        s.controller.pick_model(Task::Build, 0);
        assert_eq!(state.get_build_model().label, "Opus 5.5 · High");
        assert!(
            state.get_ask_model().off,
            "an Ask still searches the manual"
        );

        s.controller.pick_model(Task::Ask, 2);
        s.controller.pick_effort(Task::Ask, 0);
        assert_eq!(state.get_ask_model().label, "Haiku 5.5 · Low");
        assert_eq!(state.get_ask_model().selected, 2);
        assert_eq!(state.get_build_model().label, "Opus 5.5 · High");
        let settings = s.app_state.llm_settings();
        let ask = settings.connection_for(Task::Ask).unwrap();
        assert_eq!(
            (ask.model.as_str(), ask.effort.as_deref()),
            ("claude-haiku-5-5", Some("low"))
        );
        assert!(!ask.refusal_fallback(), "Haiku has no refusal fallback");

        // A Build's change leaves an Ask's own model; the level stays on
        // the same connection.
        s.controller.pick_effort(Task::Build, 3);
        s.controller.pick_model(Task::Build, 1);
        assert_eq!(state.get_build_model().label, "Sonnet 5.5 · Max");
        assert_eq!(state.get_ask_model().label, "Haiku 5.5 · Low");
    }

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
        s.controller.pick_model(Task::Build, 1);
        assert_eq!(state.get_build_model().label, "Sonnet 5.5 · High");
        assert_eq!(state.get_build_model().selected, 1);
        assert!(state.get_build_model().effort_enabled);

        s.controller.pick_effort(Task::Build, 3);
        s.controller.pick_model(Task::Build, 2);
        let build = s
            .app_state
            .llm_settings()
            .connection_for(Task::Build)
            .unwrap();
        assert_eq!(build.effort.as_deref(), Some("max"));
        assert_eq!(build.model, "claude-haiku-5-5");
        assert!(!build.refusal_fallback());
        assert_eq!(state.get_build_model().label, "Haiku 5.5 · Max");

        // No model on the server: offered as "", picking it changes nothing.
        let names = state.get_model_names();
        assert_eq!(names.row_count(), 4);
        assert_eq!(names.row_data(3).unwrap(), "");
        s.controller.pick_model(Task::Build, 3);
        assert_eq!(
            s.app_state.llm_settings().build.unwrap().connection,
            "claude"
        );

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
        s.controller.pick_model(Task::Build, 3);
        assert_eq!(
            s.app_state.llm_settings().build.unwrap().connection,
            "ollama"
        );
        assert_eq!(state.get_build_model().label, "qwen3:8b · local");
        assert_eq!(state.get_build_model().selected, 3);
        assert!(!state.get_build_model().effort_enabled);
        let captions: Vec<String> = state
            .get_model_captions()
            .iter()
            .map(|c| c.to_string())
            .collect();
        assert_eq!(captions, ["CLAUDE", "", "", "OLLAMA", "CHATGPT"]);
        assert_eq!(state.get_model_sections(), 3);

        s.controller.pick_model(Task::Build, 4);
        assert_eq!(
            s.app_state.llm_settings().build.unwrap().connection,
            "openai"
        );
        assert_eq!(state.get_build_model().label, "gpt-5.2 · openai.com");
        assert_eq!(
            state.get_model_details().row_data(4).unwrap(),
            "openai.com · 128k"
        );
        // Thinking is Claude's only.
        s.controller.pick_effort(Task::Build, 0);
        assert_eq!(state.get_build_model().label, "gpt-5.2 · openai.com");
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

    /// A real PNG of `w` × `h` pixels.
    fn png_picture(name: &str, w: u32, h: u32) -> ChatPicture {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        ChatPicture {
            picture: Some(Picture {
                name: name.into(),
                png: Arc::from(png.as_slice()),
                width: w,
                height: h,
                facts: "pixel size unknown".into(),
            }),
            ..test_picture(name)
        }
    }

    /// What is sent: a part picked shows its text (a picture as one),
    /// the request as sent shows the provider's form, Copy gets what is
    /// shown, Save writes all of it.
    #[test]
    fn what_is_sent_shows_a_part_picked_the_raw_request_and_saves_it() {
        let s = setup(&["Otsu.".into()]);
        let state = s.ui.global::<AiAssistantState>();
        state.set_mode(1);
        s.controller
            .chat
            .lock()
            .unwrap()
            .pictures
            .push(png_picture("Region 1", 3, 2));
        state.set_draft("Which threshold?".into());
        state.invoke_show_sent();
        drain_ui_queue();
        // It opens on the picture: shown as one, with its line.
        assert_eq!(state.get_sent_name(), "Picture 1 · Region 1");
        assert!(state.get_sent_has_picture());
        assert!(
            state.get_sent_picture_line().starts_with("PNG · 3 × 2 px"),
            "{}",
            state.get_sent_picture_line()
        );
        let size = state.get_sent_picture().size();
        assert_eq!((size.width, size.height), (3, 2));

        let row = |name: &str| {
            state
                .get_sent_yours()
                .iter()
                .chain(state.get_sent_ours().iter())
                .find(|r| r.name == name)
                .unwrap_or_else(|| panic!("no row {name}"))
                .index
        };
        state.invoke_sent_pick(row("Your question"));
        drain_ui_queue();
        assert_eq!(state.get_sent_name(), "Your question");
        assert!(!state.get_sent_has_picture());
        assert!(!state.get_sent_left_out());
        assert!(
            state.invoke_sent_full_text().contains("Which threshold?"),
            "{}",
            state.invoke_sent_full_text()
        );
        // A part that isn't there: the one shown stays.
        state.invoke_sent_pick(10_000);
        drain_ui_queue();
        assert_eq!(state.get_sent_name(), "Your question");

        // As sent: this connection (a fake) has no raw request.
        state.invoke_sent_view(true);
        drain_ui_queue();
        assert_eq!(state.get_sent_name(), "The request as sent");
        assert!(state.get_sent_text().contains("doesn't show its request"));
        assert_eq!(state.get_sent_not_exact(), "");
        assert_eq!(state.invoke_sent_full_text(), "");
        state.invoke_sent_view(false);
        drain_ui_queue();
        assert_eq!(state.get_sent_name(), "Your question");

        // One request: any pick is that one.
        state.invoke_sent_pick_request(7);
        drain_ui_queue();
        assert_eq!(state.get_sent_request(), 0);

        // Save as text: everything, in the file picked.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("sent.txt");
        state.invoke_sent_save();
        crate::editor::test_support::choose_file(&s.ui, &target);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !target.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Written in a thread: wait until it is complete.
        let all = state.invoke_sent_all_text();
        let mut written = String::new();
        while std::time::Instant::now() < deadline {
            written = std::fs::read_to_string(&target).unwrap_or_default();
            if written == all.as_str() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(written, all.as_str());
        assert!(written.contains("Which threshold?"));
    }

    /// Nothing put together yet: Copy and Save have nothing.
    #[test]
    fn without_a_request_what_is_sent_has_nothing_to_copy_or_save() {
        let s = setup(&[]);
        let state = s.ui.global::<AiAssistantState>();
        assert_eq!(state.invoke_sent_full_text(), "");
        assert_eq!(state.invoke_sent_all_text(), "");
        state.invoke_sent_save();
        drain_ui_queue();
        assert!(!s.ui.global::<crate::FileBrowserState>().get_visible());
        // Picks without a request do nothing either.
        state.invoke_sent_pick(0);
        state.invoke_sent_pick_request(0);
        state.invoke_sent_view(true);
        drain_ui_queue();
        assert!(s.controller.chat.lock().unwrap().sent.is_none());
    }
}
