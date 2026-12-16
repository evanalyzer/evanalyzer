//! # ai_settings_controller
//!
//! Settings › AI assistant (design canvas "LLM in the UI: settings and
//! prompt field", boards S1 and S2): the provider "Ask AI" uses, its model
//! and the API keys. Always this computer's settings (`llm` in its app
//! settings) and keys (`llm_keys.json`, kept only here), also when
//! connected to a server. A key is never shown whole, and a new one is
//! saved on Apply only; Cancel forgets it.
//!
//! An OpenAI-compatible server is asked for its models (`GET /models`)
//! when the dialog opens, its address was typed or the list opens, in the
//! background; the list is kept while the dialog is open, for one address
//! and key.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::helper::ui_thread;
use crate::{AiSettingsState, AppWindow, UiState};
use evanalyzer_app::llm::{LlmError, ServerModel, list_models};
use evanalyzer_app::user::llm::stored_key;
use evanalyzer_app::user::{LlmKeys, LlmProvider, LlmSettings};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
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

/// What the dialog opened with - Apply saves only what differs from it.
#[derive(Default)]
struct Loaded {
    settings: LlmSettings,
    /// `None`: the key file couldn't be read - nothing is saved over it.
    keys: Option<LlmKeys>,
    /// The Claude model ids in the order shown (a model set by hand in the
    /// settings file is shown too).
    models: Vec<String>,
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
        state.on_load(move || {
            this.load();
            *this.models.lock().expect("Poisoned") = ServerModels::default();
            this.show_models();
            if this.app_state.llm_settings().active == LlmProvider::OpenAiCompatible {
                this.fetch_models();
            }
        });
        let this = self.clone();
        state.on_apply(move || this.apply());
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
            self.loaded
                .lock()
                .expect("Poisoned")
                .keys
                .as_ref()
                .and_then(|k| stored_key(k, LlmProvider::OpenAiCompatible))
                .map(str::to_owned)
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

    /// Reads the settings and keys anew (the dialog opened).
    fn load(&self) {
        let settings = self.app_state.llm_settings();
        let keys = self.app_state.local_backend().load_llm_keys();
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let mut models: Vec<String> = CLAUDE_MODELS.iter().map(|m| m.0.to_string()).collect();
        if !models.contains(&settings.claude.model) {
            models.push(settings.claude.model.clone());
        }
        let names: Vec<SharedString> = models
            .iter()
            .map(|id| claude_model_name(id).into())
            .collect();
        let effort = effort_index(&settings.claude.effort);
        state.set_provider(match settings.active {
            LlmProvider::Claude => 0,
            LlmProvider::OpenAiCompatible => 1,
        });
        state.set_claude_models(ModelRc::new(VecModel::from(names)));
        state.set_claude_model(
            models
                .iter()
                .position(|id| *id == settings.claude.model)
                .unwrap_or(0) as i32,
        );
        state.set_claude_effort(effort);
        state.set_claude_context(context_index(
            &CLAUDE_CONTEXTS,
            settings.claude.context_size,
        ));
        state.set_local_context(context_index(
            &LOCAL_CONTEXTS,
            settings.open_ai_compatible.context_size,
        ));
        state.set_local_url(settings.open_ai_compatible.base_url.as_str().into());
        state.set_local_model(settings.open_ai_compatible.model.as_str().into());
        state.set_local_json(settings.open_ai_compatible.json_mode);
        let hint =
            |keys: &LlmKeys, provider| stored_key(keys, provider).map(key_hint).unwrap_or_default();
        match &keys {
            Ok(keys) => {
                state.set_claude_key_hint(hint(keys, LlmProvider::Claude).into());
                state.set_local_key_hint(hint(keys, LlmProvider::OpenAiCompatible).into());
                state.set_key_problem("".into());
            }
            Err(e) => {
                log::warn!("Could not read the API keys: {e}");
                state.set_claude_key_hint("".into());
                state.set_local_key_hint("".into());
                state.set_key_problem(
                    format!("The key file can't be read, so keys can't be changed here: {e}")
                        .into(),
                );
            }
        }
        state.set_claude_new_key("".into());
        state.set_claude_key_removed(false);
        state.set_local_new_key("".into());
        state.set_local_key_removed(false);
        *self.loaded.lock().expect("Poisoned") = Loaded {
            settings,
            keys: keys.ok(),
            models,
            effort,
        };
    }

    /// Saves what changed (Apply): the settings, and the keys if one was
    /// typed in or removed.
    fn apply(&self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiSettingsState>();
        let mut loaded = self.loaded.lock().expect("Poisoned");

        let mut settings = loaded.settings.clone();
        settings.active = if state.get_provider() == 1 {
            LlmProvider::OpenAiCompatible
        } else {
            LlmProvider::Claude
        };
        if let Some(id) = loaded.models.get(state.get_claude_model().max(0) as usize)
            && *id != settings.claude.model
        {
            settings.claude.model = id.clone();
            if let Some(model) = CLAUDE_MODELS.iter().find(|m| m.0 == id) {
                settings.claude.refusal_fallback = model.2;
            }
        }
        // Unchanged keeps a level set by hand that isn't offered (xhigh).
        let effort = state.get_claude_effort();
        if effort != loaded.effort
            && let Some(level) = EFFORTS.get(effort.max(0) as usize)
        {
            settings.claude.effort = level.to_string();
        }
        if let Some(&size) = usize::try_from(state.get_claude_context())
            .ok()
            .and_then(|i| CLAUDE_CONTEXTS.get(i))
        {
            settings.claude.context_size = size;
        }
        if let Some(&size) = usize::try_from(state.get_local_context())
            .ok()
            .and_then(|i| LOCAL_CONTEXTS.get(i))
        {
            settings.open_ai_compatible.context_size = size;
        }
        let local = &mut settings.open_ai_compatible;
        local.base_url = state.get_local_url().trim().to_string();
        local.model = state.get_local_model().trim().to_string();
        local.json_mode = state.get_local_json();
        if settings != loaded.settings {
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
        for (provider, new_key, removed) in [
            (
                LlmProvider::Claude,
                state.get_claude_new_key(),
                state.get_claude_key_removed(),
            ),
            (
                LlmProvider::OpenAiCompatible,
                state.get_local_new_key(),
                state.get_local_key_removed(),
            ),
        ] {
            let new_key = new_key.trim();
            if !new_key.is_empty() {
                keys.keys.insert(provider, new_key.to_string());
            } else if removed {
                keys.keys.remove(&provider);
            }
        }
        // Typed keys don't stay in the dialog once applied.
        state.set_claude_new_key("".into());
        state.set_local_new_key("".into());
        if keys == saved {
            return;
        }
        match self.app_state.local_backend().save_llm_keys(&keys) {
            Ok(()) => loaded.keys = Some(keys),
            Err(e) => log::warn!("Could not save the API keys: {e}"),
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

    /// The dialog shows the defaults; a key typed in is saved on Apply
    /// only, shown masked afterwards, and the settings changed are saved.
    #[test]
    fn a_new_key_and_settings_are_saved_on_apply() {
        let (ui, ui_state, _controller) = controller();
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(state.get_provider(), 0);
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

        state.set_claude_new_key(" sk-ant-api03-abcdefghijklmnop3f9a ".into());
        state.set_claude_model(2);
        state.set_claude_effort(1);
        state.invoke_apply();
        let keys = backend.load_llm_keys().unwrap();
        assert_eq!(
            stored_key(&keys, LlmProvider::Claude),
            Some("sk-ant-api03-abcdefghijklmnop3f9a")
        );
        let claude = ui_state.llm_settings().claude;
        assert_eq!(claude.model, "claude-haiku-5-5");
        assert_eq!(claude.effort, "medium");
        assert!(!claude.refusal_fallback, "Haiku has no fallback");

        state.invoke_load();
        assert_eq!(state.get_claude_key_hint(), "sk-ant-…3f9a");
        assert_eq!(state.get_claude_model(), 2);
    }

    /// Remove deletes only that provider's key; the local server's settings
    /// are saved trimmed.
    #[test]
    fn remove_deletes_one_key_and_local_settings_are_saved() {
        let (ui, ui_state, _controller) = controller();
        let backend = ui_state.local_backend();
        let mut keys = LlmKeys::default();
        keys.keys
            .insert(LlmProvider::Claude, "sk-ant-api03-0123456789".into());
        keys.keys
            .insert(LlmProvider::OpenAiCompatible, "local".into());
        backend.save_llm_keys(&keys).unwrap();

        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(state.get_local_key_hint(), "•••• (set)");
        state.set_claude_key_removed(true);
        state.set_provider(1);
        state.set_local_url(" http://lab-gpu:8080/v1 ".into());
        state.set_local_model("qwen3.8:27b".into());
        state.set_local_json(false);
        state.invoke_apply();

        let keys = backend.load_llm_keys().unwrap();
        assert_eq!(stored_key(&keys, LlmProvider::Claude), None);
        assert_eq!(
            stored_key(&keys, LlmProvider::OpenAiCompatible),
            Some("local")
        );
        let settings = ui_state.llm_settings();
        assert_eq!(settings.active, LlmProvider::OpenAiCompatible);
        assert_eq!(
            settings.open_ai_compatible.base_url,
            "http://lab-gpu:8080/v1"
        );
        assert_eq!(settings.open_ai_compatible.model, "qwen3.8:27b");
        assert!(!settings.open_ai_compatible.json_mode);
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
        state.set_provider(1);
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
        settings.claude.effort = "xhigh".into();
        settings.claude.model = "claude-fable-5-2".into();
        ui_state.save_llm_settings(settings);
        let state = ui.global::<AiSettingsState>();
        state.invoke_load();
        assert_eq!(state.get_claude_effort(), 2);
        assert_eq!(state.get_claude_model(), 3, "shown after the offered ones");
        state.set_provider(1);
        state.invoke_apply();
        let claude = ui_state.llm_settings().claude;
        assert_eq!(claude.effort, "xhigh");
        assert_eq!(claude.model, "claude-fable-5-2");
    }

    #[test]
    fn a_key_shows_only_its_ends() {
        assert_eq!(key_hint("sk-ant-api03-xyzxyzxyz-1234"), "sk-ant-…1234");
        assert_eq!(key_hint("short"), "•••• (set)");
    }
}
