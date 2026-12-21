//! # llm
//!
//! `evanalyzer cli llm ...`: build or change a project's pipelines with an
//! LLM, ask it about EVAnalyzer or image processing, list the AI
//! connections and a server's models, store their API keys.
//!
//! The connections come from the settings (`llm` in `settings.json`), their
//! keys from `llm_keys.json` - both in this computer's user folder: the
//! model is asked from here, also with `--remote`, whose files the projects
//! are read from and written to.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::args::{LlmKeyArgs, LlmModelsArgs, LlmRunArgs, LlmSubCommand};
use evanalyzer_app::backend::Backend;
use evanalyzer_app::llm::{budget, connection, connection_use, generator, server_models};
use evanalyzer_app::project::{ProjectWithRuntime, load_project};
use evanalyzer_app::user::folder::{llm_keys_file_in, settings_file_in};
use evanalyzer_app::user::llm::{load_llm_keys_from, save_llm_keys_to, stored_key};
use evanalyzer_app::user::settings::load_app_settings_from;
use evanalyzer_app::user::{LlmConnectionKind, LlmSettings};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::load_project_settings_from_str;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use evanalyzer_llm::{Example, PipelineRequest, Role, Task};
use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};

pub fn run(
    command: LlmSubCommand,
    backend: &dyn Backend,
    user_folder: &Path,
) -> Result<(), InternalErrors> {
    match command {
        LlmSubCommand::Build(args) => run_task(Task::Build, args, backend, user_folder),
        LlmSubCommand::Ask(args) => run_task(Task::Ask, args, backend, user_folder),
        LlmSubCommand::List => {
            print!("{}", list_text(user_folder)?);
            Ok(())
        }
        LlmSubCommand::Models(args) => {
            print!("{}", models_text(&args, user_folder)?);
            Ok(())
        }
        LlmSubCommand::SetKey(args) => {
            let stdin = std::io::stdin();
            if !args.remove && stdin.is_terminal() {
                eprintln!("Paste the API key for {} and press Enter:", args.connection);
            }
            set_key(&args, stdin.lock(), user_folder)
        }
    }
}

fn llm_settings(user_folder: &Path) -> LlmSettings {
    load_app_settings_from(&settings_file_in(user_folder)).llm
}

fn run_task(
    task: Task,
    args: LlmRunArgs,
    backend: &dyn Backend,
    user_folder: &Path,
) -> Result<(), InternalErrors> {
    let files = backend.files();
    let project = match &args.project {
        Some(path) => Some(load_project(files, path)?.settings),
        None => None,
    };
    let out = match (task, &args.out) {
        (Task::Build, None) if !args.print_prompt => {
            return Err(InternalErrors::InvalidArgument(
                "--out is needed: where the project is written".into(),
            ));
        }
        _ => args.out.clone(),
    };
    let examples = args
        .examples
        .iter()
        .map(|path| load_example(backend, path))
        .collect::<Result<Vec<_>, _>>()?;
    if task == Task::Build
        && let Some(out) = &out
        && !args.print_prompt
        && files.stat(out)?.is_some()
    {
        return Err(InternalErrors::InvalidArgument(format!(
            "{} already exists - choose another name or delete it first",
            out.display()
        )));
    }

    let settings = llm_settings(user_folder);
    let request = PipelineRequest {
        user_prompt: &args.prompt,
        references: evanalyzer_llm::references(),
        project: project.as_ref(),
        examples: &examples,
        history: &[],
        context: &args.context,
        workspace: "",
        pictures: &[],
        modules: "",
        budget: budget(
            &connection_use(&settings, args.connection.as_deref(), None, task)?.connection,
        ),
    };

    if args.print_prompt {
        let first = evanalyzer_llm::prompt::choose(task, &request).map_err(llm_error)?;
        if let Some(first) = &first {
            println!("##### request 1 of 2: the model chooses the commands #####\n");
            print_chat(first, &request);
            println!("##### request 2 of 2: here without chosen commands #####\n");
        }
        if task == Task::Ask {
            let chat = evanalyzer_llm::prompt::ask(&request).map_err(llm_error)?;
            print_chat(&chat.messages, &request);
            print_sources(&chat.sources);
            return Ok(());
        }
        let messages = evanalyzer_llm::prompt::build(task, &request).map_err(llm_error)?;
        print_chat(&messages, &request);
        return Ok(());
    }

    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let generator = generator(
        &settings,
        args.connection.as_deref(),
        args.model.as_deref(),
        task,
        &keys,
    )?;
    eprintln!("Asking {} ...", generator.name());
    if task == Task::Ask {
        let asked = generator.ask(&request).map_err(llm_error)?;
        println!("{}", asked.text);
        print_sources(&asked.sources);
        print_requests(&asked.requests);
        return Ok(());
    }
    let built = generator.build(&request).map_err(llm_error)?;
    print_requests(&built.requests);
    if !built.note.is_empty() {
        println!("{}", built.note);
    }
    let out = out.expect("checked above: --out for build");
    let written = save_result(backend, built.project, &out)?;
    println!("Written: {}", written.display());
    println!(
        "Check it with: evanalyzer cli project validate {}",
        written.display()
    );
    Ok(())
}

/// What the requests took, to stderr (the answer stays on stdout):
/// together, then one line each if there were several.
fn print_requests(requests: &evanalyzer_llm::Requests) {
    eprintln!("{}", requests.summary());
    if requests.len() > 1 {
        for line in requests.details().lines() {
            eprintln!("  {line}");
        }
    }
    if let Some(warning) = requests.cut_warning() {
        eprintln!("Warning: {warning}");
    }
}

/// The manual's pages an Ask was answered from, as the answer cites them:
/// "[1] AI Cellpose Segmentation > Usage - https://…".
fn print_sources(sources: &[evanalyzer_llm::help::Source]) {
    if sources.is_empty() {
        return;
    }
    println!("\nSources:");
    for (n, source) in sources.iter().enumerate() {
        let place = if source.section.is_empty() {
            source.title.clone()
        } else {
            format!("{} > {}", source.title, source.section)
        };
        println!("[{}] {place} - {}", n + 1, source.url);
    }
}

/// Prints a chat as `--print-prompt` shows it, its size to stderr.
fn print_chat(messages: &[evanalyzer_llm::Message], request: &PipelineRequest) {
    let chars: usize = messages.iter().map(|m| m.content.len()).sum();
    for message in messages {
        let role = match message.role {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        println!("===== {role} =====\n{}\n", message.content);
    }
    eprintln!(
        "{} messages, {chars} characters (about {} tokens of {} allowed, {} kept for the answer)",
        messages.len(),
        chars / 3,
        request.budget.context,
        request.budget.answer
    );
}

fn llm_error(e: evanalyzer_llm::LlmError) -> InternalErrors {
    InternalErrors::Generic(e.to_string())
}

/// An example: the project file as saved, its description as the prompt.
fn load_example(backend: &dyn Backend, path: &Path) -> Result<Example, InternalErrors> {
    let text = String::from_utf8(backend.files().read_file(path)?).map_err(|_| {
        InternalErrors::ParseError(format!("{} is not a text file", path.display()))
    })?;
    let meta = load_project_settings_from_str(&text)?.meta;
    let prompt = [meta.description, meta.short_description, meta.name]
        .into_iter()
        .find(|t| !t.trim().is_empty())
        .ok_or_else(|| {
            InternalErrors::InvalidArgument(format!(
                "{}: an example needs a description (what the project does) - it's the example's prompt",
                path.display()
            ))
        })?;
    Ok(Example {
        prompt,
        project: text,
    })
}

/// Saves the model's project like the app saves a project (`.evaproj`,
/// current format version), then loads it again the app's way, which
/// fills in step ids and logs module problems. Returns the path written.
fn save_result(
    backend: &dyn Backend,
    settings: ProjectSettings,
    out: &Path,
) -> Result<PathBuf, InternalErrors> {
    let mut project = ProjectWithRuntime {
        settings,
        ..Default::default()
    };
    project.save_project_as(backend.files(), out)?;
    let written = project
        .tmp_settings
        .current_project
        .clone()
        .unwrap_or_else(|| out.to_path_buf());
    load_project(backend.files(), &written)?;
    Ok(written)
}

/// The server's models, one per line: the saved one marked with `*`, the
/// context window where the server tells it.
fn models_text(args: &LlmModelsArgs, user_folder: &Path) -> Result<String, InternalErrors> {
    let settings = llm_settings(user_folder);
    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let saved = connection(&settings, args.connection.as_deref())?
        .own_model()
        .unwrap_or_default()
        .to_owned();
    let models = server_models(
        &settings,
        args.connection.as_deref(),
        args.url.as_deref(),
        &keys,
    )?;
    let mut text = String::new();
    for model in models {
        text.push_str(if model.id == saved { "* " } else { "  " });
        text.push_str(&model.id);
        if let Some(context) = model.context {
            text.push_str(&format!("  ({}k context)", context / 1000));
        }
        text.push('\n');
    }
    Ok(text)
}

/// Every connection: name, id, model, address, key, and which task asks
/// it; then what Ask and Build ask.
fn list_text(user_folder: &Path) -> Result<String, InternalErrors> {
    let settings = llm_settings(user_folder);
    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let mut text = String::new();
    for c in &settings.connections {
        let has_key = stored_key(&keys, &c.id).is_some();
        let key = match (&c.kind, has_key) {
            (_, true) => "key set",
            (LlmConnectionKind::Claude(_), false) => "NO KEY",
            (LlmConnectionKind::OpenAiCompatible(_), false) => "no key",
        };
        let used = settings.used_by(&c.id);
        let used = if used.is_empty() {
            String::new()
        } else {
            format!("  [{used}]")
        };
        text.push_str(&format!(
            "{:<14} {:<14} {:<24} {}  ({key}){used}\n",
            c.name,
            format!("({})", c.id),
            c.own_model().unwrap_or("-"),
            c.base_url()
        ));
    }
    for (task, name, none) in [
        (Task::Ask, "Ask", "the manual only"),
        (Task::Build, "Build", "off"),
    ] {
        let asked = settings.connection_for(task).map_or(none.to_string(), |u| {
            let effort = u
                .effort
                .as_deref()
                .map(|e| format!(" · {e}"))
                .unwrap_or_default();
            format!("{} · {}{effort}", u.name, u.model)
        });
        text.push_str(&format!("{name}: {asked}\n"));
    }
    Ok(text)
}

/// Stores the key read from `input` (its first line) for the connection,
/// or deletes it with `--remove`.
fn set_key(
    args: &LlmKeyArgs,
    mut input: impl BufRead,
    user_folder: &Path,
) -> Result<(), InternalErrors> {
    let settings = llm_settings(user_folder);
    let c = connection(&settings, Some(&args.connection))?;
    let path = llm_keys_file_in(user_folder);
    let mut keys = load_llm_keys_from(&path)?;
    if args.remove {
        if keys.keys.remove(&c.id).is_none() {
            return Err(InternalErrors::InvalidArgument(format!(
                "no key stored for {}",
                c.name
            )));
        }
        println!("Removed the key of {}", c.name);
    } else {
        let mut line = String::new();
        input
            .read_line(&mut line)
            .map_err(|e| InternalErrors::Io(format!("Could not read the key: {e}")))?;
        let key = line.trim();
        if key.is_empty() {
            return Err(InternalErrors::InvalidArgument("no key given".into()));
        }
        keys.keys.insert(c.id.clone(), key.to_owned());
        println!("Stored the key of {} in {}", c.name, path.display());
    }
    save_llm_keys_to(&path, &keys)
        .map_err(|e| InternalErrors::Io(format!("Could not save {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_app::backend::local::LocalBackend;
    use evanalyzer_app::user::AppSettings;
    use evanalyzer_app::user::llm::{
        AskChoice, LLM_KEYS_VERSION, LlmChoice, LlmKeys, OpenAiSettings,
    };
    use evanalyzer_app::user::settings::save_app_settings_to;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn run_args(prompt: &str) -> LlmRunArgs {
        LlmRunArgs {
            prompt: prompt.into(),
            project: None,
            out: None,
            connection: None,
            model: None,
            examples: Vec::new(),
            context: String::new(),
            print_prompt: false,
        }
    }

    /// A user folder with a local server at `url` as the connection in use.
    fn user_with_local_backend(folder: &Path, url: &str) {
        let mut settings = AppSettings::default();
        settings.llm.ask = AskChoice::Model(LlmChoice::of("ollama"));
        settings.llm.build = Some(LlmChoice::of("ollama"));
        settings.llm.connection_mut("ollama").unwrap().kind =
            LlmConnectionKind::OpenAiCompatible(OpenAiSettings {
                base_url: url.into(),
                model: "test-model".into(),
                ..Default::default()
            });
        save_app_settings_to(&settings_file_in(folder), &settings).unwrap();
    }

    /// Answers chat completions requests with `contents`, one each in turn.
    fn serve_answers(contents: Vec<String>) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            for content in contents {
                let body = serde_json::json!({
                    "choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": content}}]
                })
                .to_string();
                let (mut stream, _) = listener.accept().unwrap();
                // Read the request up to its body's end.
                let mut seen = Vec::new();
                let mut buf = [0u8; 65536];
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    seen.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&seen);
                    if let Some(head_end) = text.find("\r\n\r\n") {
                        let length: usize = text[..head_end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse().unwrap())
                            })
                            .unwrap_or(0);
                        if seen.len() >= head_end + 4 + length {
                            break;
                        }
                    }
                }
                let reply = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (url, handle)
    }

    #[test]
    fn build_writes_the_models_project_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let mut answer = ProjectSettings::default();
        answer.meta.name = "from the model".into();
        // A Build first chooses its commands (the reference doesn't fit
        // the local context), then builds.
        let (url, server) = serve_answers(vec![
            r#"{"commands": []}"#.into(),
            format!(
                "Made a new project.\n```json\n{}\n```",
                serde_json::to_string(&answer).unwrap()
            ),
        ]);
        user_with_local_backend(dir.path(), &url);
        let out = dir.path().join("new.evaproj");
        let backend = LocalBackend::default();

        let mut args = run_args("count nuclei");
        args.out = Some(out.clone());
        run(LlmSubCommand::Build(args), &backend, dir.path()).unwrap();
        server.join().unwrap();
        let written = load_project(backend.files(), &out).unwrap();
        assert_eq!(written.meta.name, "from the model");

        let mut again = run_args("count nuclei");
        again.out = Some(out);
        let err = run(LlmSubCommand::Build(again), &backend, dir.path()).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn build_needs_out() {
        let dir = tempfile::tempdir().unwrap();
        let err = run(
            LlmSubCommand::Build(run_args("x")),
            &LocalBackend::default(),
            dir.path(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("--out"), "{err}");
    }

    /// The models of the server given, the saved one marked.
    #[test]
    fn models_lists_the_servers_models() {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let body =
                r#"{"data":[{"id":"qwen3:8b"},{"id":"llama3:70b","context_length":131072}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        let args = LlmModelsArgs {
            connection: Some("ollama".into()),
            url: Some(url.clone()),
        };
        let text = models_text(&args, dir.path()).unwrap();
        assert!(server.join().unwrap().starts_with("GET /v1/models "));
        assert_eq!(text, "  llama3:70b  (131k context)\n* qwen3:8b\n");
        // Nobody there: the problem, no list.
        let err = models_text(&args, dir.path()).unwrap_err();
        assert!(err.to_string().contains(&url), "{err}");
    }

    #[test]
    fn ask_needs_no_out() {
        let dir = tempfile::tempdir().unwrap();
        // One request: the manual's pages are found without the model.
        let (url, server) = serve_answers(vec!["Use a Median first [1].".into()]);
        user_with_local_backend(dir.path(), &url);
        run(
            LlmSubCommand::Ask(run_args("how do I remove noise?")),
            &LocalBackend::default(),
            dir.path(),
        )
        .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn set_key_stores_lists_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        let args = LlmKeyArgs {
            connection: "Claude".into(),
            remove: false,
        };
        set_key(&args, "sk-abc\n".as_bytes(), dir.path()).unwrap();
        let keys = load_llm_keys_from(&llm_keys_file_in(dir.path())).unwrap();
        assert_eq!(stored_key(&keys, "claude"), Some("sk-abc"));

        let list = list_text(dir.path()).unwrap();
        assert!(list.contains("Claude         (claude)"), "{list}");
        assert!(
            list.contains("Ollama         (ollama)       qwen3:8b"),
            "{list}"
        );
        assert!(
            list.contains("Ask: the manual only\nBuild: off\n"),
            "{list}"
        );
        assert!(list.contains("key set"), "{list}");
        assert!(!list.contains("sk-abc"), "{list}");

        let remove = LlmKeyArgs {
            connection: "claude".into(),
            remove: true,
        };
        set_key(&remove, "".as_bytes(), dir.path()).unwrap();
        assert_eq!(
            load_llm_keys_from(&llm_keys_file_in(dir.path())).unwrap(),
            LlmKeys {
                version: LLM_KEYS_VERSION,
                ..Default::default()
            }
        );
        assert!(set_key(&args, "\n".as_bytes(), dir.path()).is_err());
        let unknown = LlmKeyArgs {
            connection: "ChatGPT".into(),
            remove: false,
        };
        let err = set_key(&unknown, "sk\n".as_bytes(), dir.path()).unwrap_err();
        assert!(err.to_string().contains("no AI connection"), "{err}");
    }

    #[test]
    fn an_example_needs_a_description() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ex.evaproj");
        let mut project = ProjectSettings::default();
        std::fs::write(&path, serde_json::to_string(&project).unwrap()).unwrap();
        let backend = LocalBackend::default();
        assert!(load_example(&backend, &path).is_err());
        project.meta.description = "nuclei per well".into();
        std::fs::write(&path, serde_json::to_string(&project).unwrap()).unwrap();
        assert_eq!(
            load_example(&backend, &path).unwrap().prompt,
            "nuclei per well"
        );
    }

    /// `--print-prompt` shows the chat without asking anyone: no key, no
    /// server, and a Build needs no `--out` for it.
    #[test]
    fn print_prompt_shows_the_chat_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        // Nobody listens there: a request would fail.
        user_with_local_backend(dir.path(), "http://127.0.0.1:9/v1");
        let backend = LocalBackend::default();
        let mut project = ProjectSettings::default();
        project.meta.description = "nuclei per well".into();
        let project_path = dir.path().join("p.evaproj");
        std::fs::write(&project_path, serde_json::to_string(&project).unwrap()).unwrap();

        for task in ["ask", "build"] {
            let mut args = run_args("count nuclei");
            args.print_prompt = true;
            args.project = Some(project_path.clone());
            args.examples = vec![project_path.clone()];
            args.context = "Channel 0: DAPI".into();
            let command = match task {
                "ask" => LlmSubCommand::Ask(args),
                _ => LlmSubCommand::Build(args),
            };
            run(command, &backend, dir.path()).unwrap();
        }
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            2,
            "only the settings and the project: nothing written"
        );
    }

    #[test]
    fn list_and_models_run_from_the_user_folder() {
        let dir = tempfile::tempdir().unwrap();
        run(LlmSubCommand::List, &LocalBackend::default(), dir.path()).unwrap();
        // A server that isn't there: its address in the error.
        let err = run(
            LlmSubCommand::Models(LlmModelsArgs {
                connection: Some("ollama".into()),
                url: Some("http://127.0.0.1:9/v1".into()),
            }),
            &LocalBackend::default(),
            dir.path(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("127.0.0.1:9"), "{err}");
    }

    #[test]
    fn removing_a_key_that_is_not_there_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let remove = LlmKeyArgs {
            connection: "claude".into(),
            remove: true,
        };
        let err = set_key(&remove, "".as_bytes(), dir.path()).unwrap_err();
        assert!(err.to_string().contains("no key stored for"), "{err}");
        assert!(!llm_keys_file_in(dir.path()).exists(), "nothing written");
    }

    #[test]
    fn a_build_with_a_project_that_is_not_there_fails_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut args = run_args("x");
        args.project = Some(dir.path().join("missing.evaproj"));
        args.out = Some(dir.path().join("out.evaproj"));
        assert!(
            run(
                LlmSubCommand::Build(args),
                &LocalBackend::default(),
                dir.path()
            )
            .is_err()
        );
        let mut args = run_args("x");
        args.examples = vec![dir.path().join("missing.evaproj")];
        args.print_prompt = true;
        assert!(
            run(
                LlmSubCommand::Ask(args),
                &LocalBackend::default(),
                dir.path()
            )
            .is_err()
        );
    }
}
