//! # ai_settings_controller
//!
//! Settings › AI assistant (design canvases "LLM in the UI: settings and
//! prompt field" S1/S2 and "AI assistant: several server connections" A):
//! the connections (Claude, a local Ollama, ChatGPT, ...), the one in use,
//! each one's model and API key. A row opens in place; its fields are
//! Claude's or a server's. Always this computer's settings (`llm` in its
//! app settings) and keys (`llm_keys.json`, kept only here), also when
//! connected to a server. A key is never shown whole; everything changed
//! is saved on Apply only, Cancel forgets it.
//!
//! An OpenAI-compatible server is asked for its models (`GET /models`)
//! when the dialog opens, its address was typed or the list opens, in the
//! background; the list is kept while the dialog is open, for one address
//! and key.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-16
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::helper::ui_thread;
use crate::{AiSettingsState, AppWindow, UiState};
use evanalyzer_app::llm::{LlmError, ServerModel, list_models};
use evanalyzer_app::user::llm::stored_key;
use evanalyzer_app::user::{
    ClaudeSettings, LlmConnection, LlmConnectionKind, LlmKeys, LlmSettings, OpenAiSettings,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// The Claude models offered: id, name shown, and whether it has the
/// server-side fallback on refusals (Haiku hasn't).
pub(crate) const CLAUDE_MODELS: [(&str, &str, bool); 3] = [
    ("claude-opus-5-5", "Claude Opus 5.5", true),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", true),
    ("claude-haiku-5-5", "Claude Haiku 5.5", false),
];

/// The thinking levels shown (Low, Medium, High, Max).
pub(crate) const EFFORTS: [&str; 4] = ["low", "medium", "high", "max"];

/// The request sizes offered for Claude, in tokens.
const CLAUDE_CONTEXTS: [u32; 4] = [32_000, 64_000, 128_000, 200_000];

/// The context sizes offered for an OpenAI-compatible server, in tokens:
/// small local models up to cloud models behind OpenRouter or OpenAI.
const LOCAL_CONTEXTS: [u32; 7] = [4_096, 8_192, 16_384, 32_768, 65_536, 128_000, 200_000];

/// The index of `size` in `offered`; -1 for a size set by hand in the
/// settings file, which stays unless another one is picked.
fn context_index(offered: &[u32], size: u32) -> i32 {
    offered
        .iter()
        .position(|&s| s == size)
        .map_or(-1, |i| i as i32)
}

/// The most models shown in the list at once: a search narrows the rest.
const SHOWN_MODELS: usize = 200;

/// What "Add connection" offers: name, line shown, and for a server its
/// address, model and context window (`None`: Claude).
const PRESETS: [(&str, &str, Option<(&str, &str, u32)>); 8] = [
    ("Claude", "Anthropic's API · needs a key", None),
    (
        "Ollama",
        "on this computer · localhost:11434",
        Some(("http://localhost:11434/v1", "qwen3:8b", 16_384)),
    ),
    (
        "llama.cpp",
        "on this computer · localhost:8080",
        Some(("http://localhost:8080/v1", "", 16_384)),
    ),
    (
        "LM Studio",
        "on this computer · localhost:1234",
        Some(("http://localhost:1234/v1", "", 16_384)),
    ),
    (
        "vLLM",
        "a server · port 8000",
        Some(("http://localhost:8000/v1", "", 32_768)),
    ),
    (
        "OpenAI",
        "ChatGPT's models · needs a key",
        Some(("https://api.openai.com/v1", "", 128_000)),
    ),
    (
        "OpenRouter",
        "many providers · needs a key",
        Some(("https://openrouter.ai/api/v1", "", 128_000)),
    ),
    (
        "Other server",
        "any server with OpenAI's API",
        Some(("", "", 16_384)),
    ),
];

pub struct AiSettingsController {
    ui: slint::Weak<AppWindow>,
    app_state: Arc<UiState>,
    loaded: Mutex<Loaded>,
    models: Mutex<ServerModels>,
}

/// The OpenAI-compatible server's models.
#[derive(Default)]
struct ServerModels {
    /// The address and key they were asked with (`None`: not asked).
    asked: Option<(String, Option<String>)>,
    /// Counts the requests: only the last one's answer is shown.
    generation: u64,
    busy: bool,
    list: Vec<ServerModel>,
    /// Why the server sent none ("": it did, or wasn't asked).
    problem: String,
    /// What the list's search holds.
    search: String,
}

/// What the dialog opened with, and what was changed since - Apply saves
/// only what differs.
#[derive(Default)]
struct Loaded {
    settings: LlmSettings,
    /// The settings as changed in the dialog (the open connection's
    /// fields are read back into it when it closes, and on Apply).
    working: LlmSettings,
    /// `None`: the key file couldn't be read - nothing is saved over it.
    keys: Option<LlmKeys>,
    /// Keys typed in for connections no longer open, by id.
    new_keys: BTreeMap<String, String>,
    /// Keys removed (also those of removed connections), by id.
    removed_keys: BTreeSet<String>,
    /// The id of the connection open (its fields shown).
    open: Option<String>,
    /// The open Claude connection's model ids in the order shown (a model
    /// set by hand in the settings file is shown too).
    claude_models: Vec<String>,
    /// The thinking level shown when it opened.
    effort: i32,
}

impl AiSettingsController {
    pub fn new(ui: slint::Weak<AppWindow>, app_state: Arc<UiState>) -> Self {
        Self {
            ui,
            app_state,
            loaded: Mutex::new(Loaded::default()),
            models: Mutex::new(ServerModels::default()),
        }
    }

    pub fn attach_callbacks(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let this = self.clone();
        state.on_load(move || this.load());
        let this = self.clone();
        state.on_apply(move || this.apply());
        let this = self.clone();
        state.on_open_connection(move |i| this.open_connection(i));
        let this = self.clone();
        state.on_use_connection(move |i| this.use_connection(i));
        let this = self.clone();
        state.on_remove_connection(move |i| this.remove_connection(i));
        let this = self.clone();
        state.on_add_connection(move |i| this.add_connection(i));
        let this = self.clone();
        state.on_name_edited(move || {
            this.commit_open();
            this.show_rows();
        });
        let this = self.clone();
        state.on_fetch_models(move || this.fetch_models());
        let this = self.clone();
        state.on_filter_models(move |search| {
            this.models.lock().expect("Poisoned").search = search.to_string();
            this.show_models();
        });
    }

    /// Asks the server at the address shown for its models, in the
    /// background - unless asked already with this address and key, and
    /// not failed.
    fn fetch_models(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let url = state
            .get_local_url()
            .trim()
            .trim_end_matches('/')
            .to_string();
        // The key typed in, else the stored one unless removed.
        let typed = state.get_local_new_key().trim().to_string();
        let key = if !typed.is_empty() {
            Some(typed)
        } else if state.get_local_key_removed() {
            None
        } else {
            let loaded = self.loaded.lock().expect("Poisoned");
            loaded.open.as_ref().and_then(|id| current_key(&loaded, id))
        };
        let generation = {
            let mut models = self.models.lock().expect("Poisoned");
            let asking = Some((url.clone(), key.clone()));
            if models.asked == asking && models.problem.is_empty() {
                return;
            }
            models.asked = asking;
            models.generation += 1;
            models.list.clear();
            models.problem.clear();
            models.busy = !url.is_empty();
            models.generation
        };
        self.show_models();
        if url.is_empty() {
            return;
        }
        let this = self.clone();
        ui_thread::spawn(move || {
            let answer = list_models(&url, key.as_deref()).map_err(|e| match e {
                LlmError::Backend(message) => message,
                other => other.to_string(),
            });
            ui_thread::invoke_from_event_loop(move || this.models_arrived(generation, answer)).ok();
        });
    }

    /// The server answered request `generation`.
    fn models_arrived(&self, generation: u64, answer: Result<Vec<ServerModel>, String>) {
        {
            let mut models = self.models.lock().expect("Poisoned");
            if models.generation != generation {
                return;
            }
            models.busy = false;
            match answer {
                Ok(list) => models.list = list,
                Err(problem) => models.problem = problem,
            }
        }
        self.show_models();
    }

    /// The models matching the search, and the line about them.
    fn show_models(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let models = self.models.lock().expect("Poisoned");
        let words: Vec<String> = models
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let matching: Vec<&ServerModel> = models
            .list
            .iter()
            .filter(|m| {
                let id = m.id.to_lowercase();
                words.iter().all(|w| id.contains(w.as_str()))
            })
            .collect();
        let shown = &matching[..matching.len().min(SHOWN_MODELS)];
        let names: Vec<SharedString> = shown.iter().map(|m| m.id.as_str().into()).collect();
        let details: Vec<SharedString> = shown
            .iter()
            .map(|m| m.context.map(context_label).unwrap_or_default().into())
            .collect();
        state.set_local_models(ModelRc::new(VecModel::from(names)));
        state.set_local_model_details(ModelRc::new(VecModel::from(details)));
        let note = models_note(&models, matching.len());
        state.set_local_models_note(note.into());
    }

    /// Reads the settings and keys anew (the dialog opened); the
    /// connection in use is open.
    fn load(self: &Arc<Self>) {
        let settings = self.app_state.llm_settings();
        let keys = self.app_state.local_backend().load_llm_keys();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        match &keys {
            Ok(_) => state.set_key_problem("".into()),
            Err(e) => {
                log::warn!("Could not read the API keys: {e}");
                state.set_key_problem(
                    format!("The key file can't be read, so keys can't be changed here: {e}")
                        .into(),
                );
            }
        }
        let names: Vec<SharedString> = PRESETS.iter().map(|p| p.0.into()).collect();
        let details: Vec<SharedString> = PRESETS.iter().map(|p| p.1.into()).collect();
        state.set_presets(ModelRc::new(VecModel::from(names)));
        state.set_preset_details(ModelRc::new(VecModel::from(details)));
        state.set_enabled(settings.enabled);
        *self.loaded.lock().expect("Poisoned") = Loaded {
            working: settings.clone(),
            settings,
            keys: keys.ok(),
            ..Default::default()
        };
        // All closed: a row opens its fields when clicked.
        self.open(None);
    }

    /// Shows connection `id`'s fields (`None`: all closed) - the one open
    /// before is read back first.
    fn open(self: &Arc<Self>, id: Option<String>) {
        self.commit_open();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let server = {
            let mut loaded = self.loaded.lock().expect("Poisoned");
            loaded.open = id.clone();
            let connection = id
                .as_deref()
                .and_then(|id| loaded.working.connections.iter().find(|c| c.id == id))
                .cloned();
            state.set_claude_new_key("".into());
            state.set_claude_key_removed(false);
            state.set_local_new_key("".into());
            state.set_local_key_removed(false);
            let Some(connection) = connection else {
                drop(loaded);
                self.show_rows();
                return;
            };
            let hint = current_key(&loaded, &connection.id)
                .map(|k| key_hint(&k))
                .unwrap_or_default();
            state.set_edit_name(connection.name.as_str().into());
            match &connection.kind {
                LlmConnectionKind::Claude(claude) => {
                    let mut models: Vec<String> =
                        CLAUDE_MODELS.iter().map(|m| m.0.to_string()).collect();
                    if !models.contains(&claude.model) {
                        models.push(claude.model.clone());
                    }
                    let names: Vec<SharedString> = models
                        .iter()
                        .map(|id| claude_model_name(id).into())
                        .collect();
                    state.set_claude_models(ModelRc::new(VecModel::from(names)));
                    state.set_claude_model(
                        models
                            .iter()
                            .position(|id| *id == claude.model)
                            .unwrap_or(0) as i32,
                    );
                    loaded.effort = effort_index(&claude.effort);
                    state.set_claude_effort(loaded.effort);
                    state.set_claude_context(context_index(&CLAUDE_CONTEXTS, claude.context_size));
                    state.set_claude_key_hint(hint.into());
                    loaded.claude_models = models;
                    false
                }
                LlmConnectionKind::OpenAiCompatible(server) => {
                    state.set_local_url(server.base_url.as_str().into());
                    state.set_local_model(server.model.as_str().into());
                    state.set_local_json(server.json_mode);
                    state.set_local_context(context_index(&LOCAL_CONTEXTS, server.context_size));
                    state.set_local_key_hint(hint.into());
                    true
                }
            }
        };
        self.show_rows();
        *self.models.lock().expect("Poisoned") = ServerModels::default();
        self.show_models();
        if server {
            self.fetch_models();
        }
    }

    /// Reads the open connection's fields back into the working settings.
    fn commit_open(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let mut loaded = self.loaded.lock().expect("Poisoned");
        let Some(id) = loaded.open.clone() else {
            return;
        };
        let name = state.get_edit_name().trim().to_string();
        let unique_name = (!name.is_empty()).then(|| loaded.working.unique_name(&name, &id));
        let claude_model = loaded
            .claude_models
            .get(state.get_claude_model().max(0) as usize)
            .cloned();
        let shown_effort = loaded.effort;
        let Some(connection) = loaded.working.connection_mut(&id) else {
            return;
        };
        if let Some(name) = unique_name {
            connection.name = name;
        }
        let (new_key, removed) = match &mut connection.kind {
            LlmConnectionKind::Claude(claude) => {
                if let Some(model) = claude_model
                    && model != claude.model
                {
                    if let Some(offered) = CLAUDE_MODELS.iter().find(|m| m.0 == model) {
                        claude.refusal_fallback = offered.2;
                    }
                    claude.model = model;
                }
                // Unchanged keeps a level set by hand that isn't offered (xhigh).
                let effort = state.get_claude_effort();
                if effort != shown_effort
                    && let Some(level) = EFFORTS.get(effort.max(0) as usize)
                {
                    claude.effort = level.to_string();
                }
                if let Some(&size) = usize::try_from(state.get_claude_context())
                    .ok()
                    .and_then(|i| CLAUDE_CONTEXTS.get(i))
                {
                    claude.context_size = size;
                }
                (state.get_claude_new_key(), state.get_claude_key_removed())
            }
            LlmConnectionKind::OpenAiCompatible(server) => {
                server.base_url = state.get_local_url().trim().to_string();
                server.model = state.get_local_model().trim().to_string();
                server.json_mode = state.get_local_json();
                if let Some(&size) = usize::try_from(state.get_local_context())
                    .ok()
                    .and_then(|i| LOCAL_CONTEXTS.get(i))
                {
                    server.context_size = size;
                }
                (state.get_local_new_key(), state.get_local_key_removed())
            }
        };
        let new_key = new_key.trim();
        if !new_key.is_empty() {
            loaded.removed_keys.remove(&id);
            loaded.new_keys.insert(id, new_key.to_string());
        } else if removed {
            loaded.new_keys.remove(&id);
            loaded.removed_keys.insert(id);
        }
        // Read back once: the next commit starts from what's saved here.
        loaded.effort = state.get_claude_effort();
        state.set_claude_new_key("".into());
        state.set_claude_key_removed(false);
        state.set_local_new_key("".into());
        state.set_local_key_removed(false);
        drop(loaded);
        // The key hint follows what was typed or removed.
        let hint = {
            let loaded = self.loaded.lock().expect("Poisoned");
            loaded
                .open
                .as_ref()
                .and_then(|id| current_key(&loaded, id))
                .map(|k| key_hint(&k))
                .unwrap_or_default()
        };
        state.set_claude_key_hint(hint.as_str().into());
        state.set_local_key_hint(hint.into());
    }

    /// The connection rows, the one in use marked, the open one.
    fn show_rows(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let loaded = self.loaded.lock().expect("Poisoned");
        let active = loaded.working.active_connection().map(|c| c.id.clone());
        let rows: Vec<crate::AiConnectionRow> = loaded
            .working
            .connections
            .iter()
            .map(|c| crate::AiConnectionRow {
                name: c.name.as_str().into(),
                line: connection_line(c, current_key(&loaded, &c.id).is_some()).into(),
                claude: matches!(c.kind, LlmConnectionKind::Claude(_)),
                in_use: active.as_deref() == Some(c.id.as_str()),
            })
            .collect();
        let open = loaded
            .open
            .as_ref()
            .and_then(|id| loaded.working.connections.iter().position(|c| c.id == *id))
            .map_or(-1, |i| i as i32);
        state.set_connections(ModelRc::new(VecModel::from(rows)));
        state.set_open(open);
    }

    /// The id of row `index`.
    fn row_id(&self, index: i32) -> Option<String> {
        let loaded = self.loaded.lock().expect("Poisoned");
        usize::try_from(index)
            .ok()
            .and_then(|i| loaded.working.connections.get(i))
            .map(|c| c.id.clone())
    }

    /// Row `index` clicked: it opens, or closes if open.
    fn open_connection(self: &Arc<Self>, index: i32) {
        let id = self.row_id(index);
        let open = self.loaded.lock().expect("Poisoned").open.clone();
        self.open(if id == open { None } else { id });
    }

    /// Connection `index` is asked from now on (once applied).
    fn use_connection(&self, index: i32) {
        let Some(id) = self.row_id(index) else {
            return;
        };
        self.commit_open();
        self.loaded.lock().expect("Poisoned").working.active = id;
        self.show_rows();
    }

    /// Removes connection `index` and, once applied, its key.
    fn remove_connection(self: &Arc<Self>, index: i32) {
        let Some(id) = self.row_id(index) else {
            return;
        };
        self.commit_open();
        let open = {
            let mut loaded = self.loaded.lock().expect("Poisoned");
            loaded.working.connections.retain(|c| c.id != id);
            if loaded.working.active == id {
                loaded.working.active = loaded
                    .working
                    .connections
                    .first()
                    .map(|c| c.id.clone())
                    .unwrap_or_default();
            }
            loaded.new_keys.remove(&id);
            loaded.removed_keys.insert(id.clone());
            let open = loaded.open.clone().filter(|o| *o != id);
            // Nothing to read back from the removed one.
            loaded.open = None;
            open
        };
        self.open(open);
    }

    /// A new connection from preset `index` of "Add connection", open.
    fn add_connection(self: &Arc<Self>, index: i32) {
        let Some(&(name, _, server)) = usize::try_from(index).ok().and_then(|i| PRESETS.get(i))
        else {
            return;
        };
        self.commit_open();
        let id = {
            let mut loaded = self.loaded.lock().expect("Poisoned");
            let id = loaded.working.new_id(name);
            let name = loaded.working.unique_name(name, &id);
            let kind = match server {
                None => LlmConnectionKind::Claude(ClaudeSettings::default()),
                Some((url, model, context)) => {
                    LlmConnectionKind::OpenAiCompatible(OpenAiSettings {
                        base_url: url.to_string(),
                        model: model.to_string(),
                        context_size: context,
                        ..Default::default()
                    })
                }
            };
            loaded
                .working
                .connections
                .push(LlmConnection::new(id.clone(), name, kind));
            // A key left from an earlier one with this id isn't its key.
            loaded.removed_keys.insert(id.clone());
            id
        };
        self.open(Some(id));
    }

    /// Saves what changed (Apply): the settings, and the keys typed in or
    /// removed.
    fn apply(&self) {
        self.commit_open();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let mut loaded = self.loaded.lock().expect("Poisoned");
        loaded.working.enabled = ui.global::<AiSettingsState>().get_enabled();
        if loaded.working != loaded.settings {
            let settings = loaded.working.clone();
            self.app_state.save_llm_settings(settings.clone());
            crate::editor::ai_assistant_controller::show_model(
                &ui.global::<crate::AiAssistantState>(),
                &settings,
            );
            loaded.settings = settings;
        }

        let Some(saved) = loaded.keys.clone() else {
            return;
        };
        let mut keys = saved.clone();
        for id in &loaded.removed_keys {
            keys.keys.remove(id);
        }
        for (id, key) in &loaded.new_keys {
            keys.keys.insert(id.clone(), key.clone());
        }
        // Keys of connections no longer there go too.
        let ids: BTreeSet<&str> = loaded
            .working
            .connections
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        keys.keys.retain(|id, _| ids.contains(id.as_str()));
        loaded.new_keys.clear();
        loaded.removed_keys.clear();
        if keys == saved {
            return;
        }
        match self.app_state.local_backend().save_llm_keys(&keys) {
            Ok(()) => loaded.keys = Some(keys),
            Err(e) => log::warn!("Could not save the API keys: {e}"),
        }
    }
}

/// The key connection `id` has as changed in the dialog: typed in, else
/// none if removed, else the stored one.
fn current_key(loaded: &Loaded, id: &str) -> Option<String> {
    if let Some(key) = loaded.new_keys.get(id) {
        return Some(key.clone());
    }
    if loaded.removed_keys.contains(id) {
        return None;
    }
    loaded
        .keys
        .as_ref()
        .and_then(|k| stored_key(k, id))
        .map(str::to_owned)
}

/// The line under a connection's name: "Anthropic · Opus 5.5 · key set",
/// "local · qwen3:8b", "openai.com · no model · no key".
fn connection_line(connection: &LlmConnection, key: bool) -> String {
    use crate::editor::ai_assistant_controller::server_name;
    match &connection.kind {
        LlmConnectionKind::Claude(claude) => {
            let name = claude_model_name(&claude.model);
            let name = name.strip_prefix("Claude ").unwrap_or(&name);
            let key = if key { "key set" } else { "no key" };
            format!("Anthropic · {name} · {key}")
        }
        LlmConnectionKind::OpenAiCompatible(server) => {
            let place = if server.base_url.trim().is_empty() {
                "no address".to_string()
            } else {
                server_name(&server.base_url)
            };
            let model = if server.model.trim().is_empty() {
                "no model"
            } else {
                server.model.trim()
            };
            let key = if key { " · key set" } else { "" };
            format!("{place} · {model}{key}")
        }
    }
}

/// The line about the server's models; `matching` of them match the
/// search.
fn models_note(models: &ServerModels, matching: usize) -> String {
    if models.busy {
        return "Asking the server for its models…".into();
    }
    if !models.problem.is_empty() {
        return format!("The server sent no models: {}", models.problem);
    }
    if models.asked.as_ref().is_none_or(|(url, _)| url.is_empty()) {
        return String::new();
    }
    let all = models.list.len();
    let mut note = match all {
        0 => "The server offers no models.".to_string(),
        1 => "1 model on the server.".to_string(),
        n => format!("{n} models on the server."),
    };
    if matching > SHOWN_MODELS {
        note.push_str(&format!(
            " {SHOWN_MODELS} of {matching} shown - search to narrow."
        ));
    }
    note
}

/// "128k context" for a context window in tokens.
fn context_label(tokens: u32) -> String {
    if tokens >= 1000 {
        format!("{}k context", tokens / 1000)
    } else {
        format!("{tokens} context")
    }
}

/// "Claude Sonnet 5.5" - an id not offered is shown as it is.
pub(crate) fn claude_model_name(id: &str) -> String {
    CLAUDE_MODELS
        .iter()
        .find(|m| m.0 == id)
        .map(|m| m.1.to_string())
        .unwrap_or_else(|| id.to_string())
}

/// The level shown for `effort`; one not offered (xhigh) shows as High.
pub(crate) fn effort_index(effort: &str) -> i32 {
    match effort {
        "low" => 0,
        "medium" => 1,
        "max" => 3,
        _ => 2,
    }
}

/// "sk-ant-…3f9a": enough to tell keys apart, never the key. A short key
/// shows nothing of itself.
fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() < 16 {
        return "•••• (set)".to_string();
    }
    let head: String = chars[..7].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::test_support::*;
    use slint::Model;

    fn controller() -> (AppWindow, Arc<UiState>, Arc<AiSettingsController>) {
        let ui = test_ui_window();
        let ui_state = ui_state_with_window(&ui, Default::default());
        let controller = Arc::new(AiSettingsController::new(ui.as_weak(), ui_state.clone()));
        controller.attach_callbacks();
        (ui, ui_state, controller)
    }

    fn rows(state: &AiSettingsState) -> Vec<(String, String, bool)> {
        state
            .get_connections()
            .iter()
            .map(|r| (r.name.to_string(), r.line.to_string(), r.in_use))
            .collect()
    }

    /// The dialog shows the connections, Claude open; a key typed in is
    /// saved on Apply only, shown masked afterwards, and the settings
    /// changed are saved.
    #[test]
    fn a_new_key_and_settings_are_saved_on_apply() {
        let (ui, ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(
            rows(&state),
            [
                (
                    "Claude".into(),
                    "Anthropic · Opus 5.5 · no key".into(),
                    true
                ),
                ("Ollama".into(), "local · qwen3:8b".into(), false),
            ]
        );
        assert_eq!(state.get_open(), -1, "all closed");
        state.invoke_open_connection(0);
        assert_eq!(state.get_open(), 0);
        assert_eq!(state.get_claude_key_hint(), "");
        assert_eq!(state.get_claude_effort(), 2);

        state.set_claude_new_key(" sk-ant-api03-abcdefghijklmnop3f9a ".into());
        state.set_claude_model(1);
        state.set_claude_effort(1);
        // Cancel: opened again, nothing is saved.
        state.invoke_load();
        assert_eq!(state.get_claude_new_key(), "");
        let backend = ui_state.local_backend();
        assert!(backend.load_llm_keys().unwrap().keys.is_empty());
        state.invoke_open_connection(0);

        state.set_claude_new_key(" sk-ant-api03-abcdefghijklmnop3f9a ".into());
        state.set_claude_model(2);
        state.set_claude_effort(1);
        state.invoke_apply();
        let keys = backend.load_llm_keys().unwrap();
        assert_eq!(
            stored_key(&keys, "claude"),
            Some("sk-ant-api03-abcdefghijklmnop3f9a")
        );
        let LlmConnectionKind::Claude(claude) = ui_state
            .llm_settings()
            .connection("claude")
            .unwrap()
            .kind
            .clone()
        else {
            panic!("not Claude");
        };
        assert_eq!(claude.model, "claude-haiku-5-5");
        assert_eq!(claude.effort, "medium");
        assert!(!claude.refusal_fallback, "Haiku has no fallback");

        state.invoke_load();
        assert_eq!(state.get_claude_key_hint(), "sk-ant-…3f9a");
        assert_eq!(state.get_claude_model(), 2);
        assert_eq!(rows(&state)[0].1, "Anthropic · Haiku 5.5 · key set");
    }

    /// Two servers side by side: one added from a preset, named, given a
    /// key and put in use; the other's fields kept as they were.
    #[test]
    fn a_server_is_added_named_and_used() {
        let (ui, ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        let openai = PRESETS.iter().position(|p| p.0 == "OpenAI").unwrap() as i32;
        state.invoke_add_connection(openai);
        assert_eq!(state.get_open(), 2);
        assert_eq!(state.get_edit_name(), "OpenAI");
        assert_eq!(state.get_local_url(), "https://api.openai.com/v1");
        state.set_edit_name("ChatGPT".into());
        state.invoke_name_edited();
        assert_eq!(rows(&state)[2].0, "ChatGPT");
        state.set_local_model(" gpt-5.2 ".into());
        state.set_local_new_key("sk-proj-0123456789abcdef".into());
        // Opening another one keeps what was typed.
        state.invoke_open_connection(1);
        assert_eq!(state.get_local_url(), "http://localhost:11434/v1");
        assert_eq!(rows(&state)[2].1, "openai.com · gpt-5.2 · key set");
        state.invoke_use_connection(2);
        state.invoke_apply();

        let settings = ui_state.llm_settings();
        let chatgpt = settings.active_connection().unwrap();
        assert_eq!(
            (chatgpt.id.as_str(), chatgpt.name.as_str()),
            ("openai", "ChatGPT")
        );
        assert_eq!(chatgpt.model(), "gpt-5.2");
        assert_eq!(chatgpt.context_size(), 128_000);
        assert_eq!(settings.connection("ollama").unwrap().model(), "qwen3:8b");
        let keys = ui_state.local_backend().load_llm_keys().unwrap();
        assert_eq!(
            stored_key(&keys, "openai"),
            Some("sk-proj-0123456789abcdef")
        );
        assert_eq!(stored_key(&keys, "claude"), None);
    }

    /// Remove takes the connection and its key; the one in use moves to
    /// the first. A name taken gets a number.
    #[test]
    fn remove_takes_the_connection_and_its_key() {
        let (ui, ui_state, _controller) = controller();
        let backend = ui_state.local_backend();
        let mut keys = LlmKeys::default();
        keys.keys
            .insert("claude".into(), "sk-ant-api03-0123456789".into());
        keys.keys.insert("ollama".into(), "local".into());
        backend.save_llm_keys(&keys).unwrap();
        let mut settings = LlmSettings::default();
        settings.active = "ollama".into();
        ui_state.save_llm_settings(settings);

        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(state.get_open(), -1, "all closed, also the one in use");
        state.invoke_open_connection(1);
        assert_eq!(state.get_local_key_hint(), "•••• (set)");
        state.set_local_json(false);
        state.set_edit_name("claude".into());
        state.invoke_name_edited();
        assert_eq!(rows(&state)[1].0, "claude 2");
        state.invoke_remove_connection(0);
        assert_eq!(state.get_open(), 0, "still open, one row up");
        assert!(rows(&state)[0].2, "in use");
        state.invoke_apply();

        let settings = ui_state.llm_settings();
        assert_eq!(settings.connections.len(), 1);
        assert_eq!(settings.active, "ollama");
        let LlmConnectionKind::OpenAiCompatible(server) = &settings.connections[0].kind else {
            panic!("not a server");
        };
        assert!(!server.json_mode);
        let keys = backend.load_llm_keys().unwrap();
        assert_eq!(stored_key(&keys, "claude"), None);
        assert_eq!(stored_key(&keys, "ollama"), Some("local"));
    }

    /// Answers one `GET /v1/models` with `body`; the URL up to `/v1`.
    fn serve_models(body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut head = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            reader.get_mut().write_all(reply.as_bytes()).unwrap();
            head
        });
        (url, handle)
    }

    /// The server is asked once per address for its models; the search
    /// narrows them, the context window shows where the server tells it.
    #[test]
    fn the_servers_models_are_listed_and_searched() {
        ui_thread::fresh_test_queue();
        let (ui, _ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(state.get_local_models().row_count(), 0);

        let (url, server) = serve_models(
            r#"{"data":[{"id":"qwen3:8b"},{"id":"gemma3:4b"},{"id":"qwen3:32b","context_length":40960}]}"#,
        );
        state.invoke_open_connection(1);
        state.set_local_url(format!("{url}/").into());
        state.invoke_fetch_models();
        assert_eq!(
            state.get_local_models_note(),
            "Asking the server for its models…"
        );
        ui_thread::drain_ui_queue();
        assert!(server.join().unwrap().starts_with("GET /v1/models "));
        assert_eq!(state.get_local_models_note(), "3 models on the server.");
        let names = |state: &AiSettingsState| -> Vec<String> {
            state
                .get_local_models()
                .iter()
                .map(|n| n.to_string())
                .collect()
        };
        assert_eq!(names(&state), ["gemma3:4b", "qwen3:32b", "qwen3:8b"]);
        assert_eq!(
            state.get_local_model_details().row_data(1).unwrap(),
            "40k context"
        );

        state.invoke_filter_models("QWEN 32".into());
        assert_eq!(names(&state), ["qwen3:32b"]);
        // Asked already at this address: no second request (none is served).
        state.invoke_fetch_models();
        ui_thread::drain_ui_queue();
        assert_eq!(state.get_local_models_note(), "3 models on the server.");
    }

    /// A server that isn't there says so; asked again it is tried again.
    #[test]
    fn an_unreachable_server_shows_its_problem() {
        ui_thread::fresh_test_queue();
        let (ui, _ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        state.invoke_open_connection(1);
        ui_thread::drain_ui_queue();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        drop(listener);
        state.set_local_url(url.into());
        state.invoke_fetch_models();
        ui_thread::drain_ui_queue();
        let note = state.get_local_models_note().to_string();
        assert!(note.starts_with("The server sent no models: "), "{note}");
        assert_eq!(state.get_local_models().row_count(), 0);
        state.set_local_url("".into());
        state.invoke_fetch_models();
        assert_eq!(state.get_local_models_note(), "");
    }

    /// A level set by hand that isn't offered (xhigh) shows as High and is
    /// kept unless another one is picked.
    #[test]
    fn an_effort_not_offered_is_kept_until_changed() {
        let (ui, ui_state, _controller) = controller();
        let mut settings = LlmSettings::default();
        let LlmConnectionKind::Claude(claude) = &mut settings.connections[0].kind else {
            panic!("not Claude");
        };
        claude.effort = "xhigh".into();
        claude.model = "claude-fable-5-2".into();
        ui_state.save_llm_settings(settings.clone());
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        state.invoke_open_connection(0);
        assert_eq!(state.get_claude_effort(), 2);
        assert_eq!(state.get_claude_model(), 3, "shown after the offered ones");
        // Closed and opened again, still unchanged.
        state.invoke_open_connection(0);
        state.invoke_open_connection(0);
        state.invoke_apply();
        assert_eq!(ui_state.llm_settings(), settings);
    }

    /// "Use an AI model" off is saved on Apply and switches the panel to
    /// manual search; the connections stay.
    #[test]
    fn ai_switched_off_is_saved_and_shown_in_the_panel() {
        let (ui, ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert!(state.get_enabled(), "on by default");
        state.set_enabled(false);
        state.invoke_apply();
        let saved = ui_state.llm_settings();
        assert!(!saved.enabled);
        assert_eq!(saved.connections, LlmSettings::default().connections);
        assert!(ui.global::<crate::AiAssistantState>().get_ai_off());

        state.invoke_load();
        assert!(!state.get_enabled());
        state.set_enabled(true);
        state.invoke_apply();
        assert!(ui_state.llm_settings().enabled);
        assert!(!ui.global::<crate::AiAssistantState>().get_ai_off());
    }

    #[test]
    fn a_key_shows_only_its_ends() {
        assert_eq!(key_hint("sk-ant-api03-xyzxyzxyz-1234"), "sk-ant-…1234");
        assert_eq!(key_hint("short"), "•••• (set)");
    }
}
