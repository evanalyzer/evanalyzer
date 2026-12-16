//! # llm
//!
//! `evanalyzer cli llm ...`: build or change a project's pipelines with an
//! LLM, ask it about EVAnalyzer or image processing, list the providers
//! and the models of the OpenAI-compatible server, store their API keys.
//!
//! The providers come from the settings (`llm` in `settings.json`), their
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

use crate::args::{LlmKeyArgs, LlmModelsArgs, LlmProviderArg, LlmRunArgs, LlmSubCommand};
use clap::ValueEnum;
use evanalyzer_app::backend::Backend;
use evanalyzer_app::llm::{budget, generator, server_models};
use evanalyzer_app::project::{ProjectWithRuntime, load_project};
use evanalyzer_app::user::folder::{llm_keys_file_in, settings_file_in};
use evanalyzer_app::user::llm::{load_llm_keys_from, save_llm_keys_to, stored_key};
use evanalyzer_app::user::settings::load_app_settings_from;
use evanalyzer_app::user::{LlmProvider, LlmSettings};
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
                eprintln!(
                    "Paste the API key for {} and press Enter:",
                    name(args.provider)
                );
            }
            set_key(&args, stdin.lock(), user_folder)
        }
    }
}

fn provider(arg: LlmProviderArg) -> LlmProvider {
    match arg {
        LlmProviderArg::Claude => LlmProvider::Claude,
        LlmProviderArg::OpenAiCompatible => LlmProvider::OpenAiCompatible,
    }
}

/// The provider's name as on the command line and in the settings.
fn name(arg: LlmProviderArg) -> String {
    arg.to_possible_value()
        .map(|v| v.get_name().to_owned())
        .unwrap_or_default()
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
        budget: budget(&settings, args.backend.map(provider)),
    };

    if args.print_prompt {
        let first = evanalyzer_llm::prompt::choose(task, &request).map_err(llm_error)?;
        if let Some(first) = &first {
            println!("##### request 1 of 2: the model chooses the commands #####\n");
            print_chat(first, &request);
            println!("##### request 2 of 2: here without chosen commands #####\n");
        }
        let messages = evanalyzer_llm::prompt::build(task, &request).map_err(llm_error)?;
        print_chat(&messages, &request);
        return Ok(());
    }

    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let generator = generator(
        &settings,
        args.backend.map(provider),
        args.model.as_deref(),
        &keys,
    )?;
    eprintln!("Asking {} ...", generator.name());
    if task == Task::Ask {
        let asked = generator.ask(&request).map_err(llm_error)?;
        println!("{}", asked.text);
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

/// Every provider: model, address, key - the active one marked.
/// The server's models, one per line: the saved one marked with `*`, the
/// context window where the server tells it.
fn models_text(args: &LlmModelsArgs, user_folder: &Path) -> Result<String, InternalErrors> {
    let settings = llm_settings(user_folder);
    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let models = server_models(&settings, args.url.as_deref(), &keys).map_err(llm_error)?;
    let saved = &settings.open_ai_compatible.model;
    let mut text = String::new();
    for model in models {
        text.push_str(if model.id == *saved { "* " } else { "  " });
        text.push_str(&model.id);
        if let Some(context) = model.context {
            text.push_str(&format!("  ({}k context)", context / 1000));
        }
        text.push('\n');
    }
    Ok(text)
}

fn list_text(user_folder: &Path) -> Result<String, InternalErrors> {
    let settings = llm_settings(user_folder);
    let keys = load_llm_keys_from(&llm_keys_file_in(user_folder))?;
    let mut text = String::new();
    for &arg in LlmProviderArg::value_variants() {
        let p = provider(arg);
        let has_key = stored_key(&keys, p).is_some();
        let (model, url, key) = match p {
            LlmProvider::Claude => (
                &settings.claude.model,
                &settings.claude.base_url,
                if has_key { "key set" } else { "NO KEY" },
            ),
            LlmProvider::OpenAiCompatible => (
                &settings.open_ai_compatible.model,
                &settings.open_ai_compatible.base_url,
                if has_key { "key set" } else { "no key" },
            ),
        };
        let mark = if p == settings.active { "*" } else { " " };
        text.push_str(&format!(
            "{mark} {:<17} {model:<20} {url}  ({key})\n",
            name(arg)
        ));
    }
    Ok(text)
}

/// Stores the key read from `input` (its first line) for the provider,
/// or deletes it with `--remove`.
fn set_key(
    args: &LlmKeyArgs,
    mut input: impl BufRead,
    user_folder: &Path,
) -> Result<(), InternalErrors> {
    let p = provider(args.provider);
    let path = llm_keys_file_in(user_folder);
    let mut keys = load_llm_keys_from(&path)?;
    if args.remove {
        if keys.keys.remove(&p).is_none() {
            return Err(InternalErrors::InvalidArgument(format!(
                "no key stored for {}",
                name(args.provider)
            )));
        }
        println!("Removed the key of {}", name(args.provider));
    } else {
        let mut line = String::new();
        input
            .read_line(&mut line)
            .map_err(|e| InternalErrors::Io(format!("Could not read the key: {e}")))?;
        let key = line.trim();
        if key.is_empty() {
            return Err(InternalErrors::InvalidArgument("no key given".into()));
        }
        keys.keys.insert(p, key.to_owned());
        println!(
            "Stored the key of {} in {}",
            name(args.provider),
            path.display()
        );
    }
    save_llm_keys_to(&path, &keys)
        .map_err(|e| InternalErrors::Io(format!("Could not save {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_app::backend::local::LocalBackend;
    use evanalyzer_app::user::AppSettings;
    use evanalyzer_app::user::llm::{LLM_KEYS_VERSION, LlmKeys, OpenAiSettings};
    use evanalyzer_app::user::settings::save_app_settings_to;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn run_args(prompt: &str) -> LlmRunArgs {
        LlmRunArgs {
            prompt: prompt.into(),
            project: None,
            out: None,
            backend: None,
            model: None,
            examples: Vec::new(),
            context: String::new(),
            print_prompt: false,
        }
    }

    /// A user folder with a local server at `url` as the active provider.
    fn user_with_local_backend(folder: &Path, url: &str) {
        let mut settings = AppSettings::default();
        settings.llm.active = LlmProvider::OpenAiCompatible;
        settings.llm.open_ai_compatible = OpenAiSettings {
            base_url: url.into(),
            model: "test-model".into(),
            ..Default::default()
        };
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
        // Two requests: the commands chosen, then the answer.
        let (url, server) = serve_answers(vec![
            "{\"commands\": [\"RANK_FILTER\"]}".into(),
            "Use a Median first.".into(),
        ]);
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
            provider: LlmProviderArg::Claude,
            remove: false,
        };
        set_key(&args, "sk-abc\n".as_bytes(), dir.path()).unwrap();
        let keys = load_llm_keys_from(&llm_keys_file_in(dir.path())).unwrap();
        assert_eq!(stored_key(&keys, LlmProvider::Claude), Some("sk-abc"));

        let list = list_text(dir.path()).unwrap();
        assert!(list.contains("* claude"), "{list}");
        assert!(list.contains("key set"), "{list}");
        assert!(!list.contains("sk-abc"), "{list}");

        let remove = LlmKeyArgs {
            provider: LlmProviderArg::Claude,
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
}
