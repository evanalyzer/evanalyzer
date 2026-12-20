//! # ai_sent
//!
//! "What is sent" (design canvas "AI assistant: what is sent", board App):
//! the requests of the next question as the model will get them, before
//! Send - built by [`prompt::preview`] as sending builds them. Each request
//! is listed by its parts: EVAnalyzer's own (the same for everyone, fixed)
//! and the user's (the question, the project, the pictures, the earlier
//! chat, the library's modules). The text can't be changed; the user's own
//! data can be left out of this question ([`LeftOut`]), except what the
//! request needs (the question, a Build's project).
//!
//! Kept only while the dialog is open.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-19
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::AiSentPart;
use evanalyzer_app::llm::prompt::{PartKind, Preview};
use evanalyzer_app::llm::{Picture, Task};
use std::collections::BTreeSet;

/// Most characters of one text the dialog shows: a longer one is cut
/// (Copy and Save as text give all of it), so a large request doesn't make
/// the dialog slow.
pub(crate) const MAX_SHOWN: usize = 60_000;

/// The user's data left out of the next question; for it only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LeftOut {
    pub earlier: bool,
    pub modules: bool,
    /// Only an Ask: a Build changes the project.
    pub project: bool,
    /// The pictures by name.
    pub pictures: BTreeSet<String>,
}

impl LeftOut {
    /// Leaves part `key` out, or takes it in again.
    pub(crate) fn toggle(&mut self, key: &Key) {
        match key {
            Key::Kind(PartKind::Earlier) => self.earlier = !self.earlier,
            Key::Kind(PartKind::Modules) => self.modules = !self.modules,
            Key::Kind(PartKind::Project) => self.project = !self.project,
            Key::Picture(name) => {
                if !self.pictures.remove(name) {
                    self.pictures.insert(name.clone());
                }
            }
            Key::Kind(_) => {}
        }
    }
}

/// A row the dialog keeps when the requests are made again (a part left
/// out or taken in): a part by its kind, a picture by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    Kind(PartKind),
    Picture(String),
}

/// Whether the user can leave a part out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leave {
    /// EVAnalyzer's own: the same for everyone, nothing of the user's.
    Fixed,
    /// The user's own: a switch.
    Switch,
    /// The user's own, but the request needs it: why.
    Always(&'static str),
}

/// One row of a request: a part, or the user's data left out of it.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub key: Key,
    pub kind: PartKind,
    pub name: String,
    /// What it is, under its name in the text pane.
    pub about: &'static str,
    /// As sent; empty if left out.
    pub text: String,
    pub tokens: usize,
    pub leave: Leave,
    pub left_out: bool,
    pub picture: Option<Picture>,
}

/// One request as the dialog shows it.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    /// "Request 1 · choose commands"; "" if it is the only one.
    pub label: String,
    pub exact: bool,
    pub rows: Vec<Row>,
    /// The HTTP request as the provider sends it, if it shows it.
    pub raw: Option<String>,
}

impl Request {
    /// About how many tokens the model reads for it.
    pub(crate) fn tokens(&self) -> usize {
        self.rows.iter().map(|r| r.tokens).sum()
    }

    /// How many pictures go with it.
    pub(crate) fn pictures(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.picture.is_some() && !r.left_out)
            .count()
    }
}

/// The user's data a question could send: what a request doesn't hold is
/// listed as left out.
#[derive(Debug, Clone, Default)]
pub(crate) struct Offered {
    /// The chat has earlier turns.
    pub earlier: bool,
    /// The library has modules (only an Ask sends them).
    pub modules: bool,
    /// The pictures' names, in the chips' order.
    pub pictures: Vec<String>,
}

/// The requests of `previews` as rows: their parts, the user's data left
/// out of them in their place.
pub(crate) fn requests(
    task: Task,
    previews: &[Preview],
    raws: Vec<Option<String>>,
    left_out: &LeftOut,
    offered: &Offered,
) -> Vec<Request> {
    let count = previews.len();
    previews
        .iter()
        .zip(raws)
        .enumerate()
        .map(|(i, preview)| {
            let (preview, raw) = preview;
            let label = if count > 1 {
                format!("Request {} · {}", i + 1, preview.label.to_lowercase())
            } else {
                String::new()
            };
            Request {
                label,
                exact: preview.exact,
                rows: rows(task, preview, left_out, offered),
                raw,
            }
        })
        .collect()
}

/// A request's rows, in the order they are sent.
fn rows(task: Task, preview: &Preview, left_out: &LeftOut, offered: &Offered) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(preview.parts.len() + 4);
    let mut sent_pictures = 0;
    for part in &preview.parts {
        let key = match &part.picture {
            Some(p) => Key::Picture(p.name.clone()),
            None => Key::Kind(part.kind),
        };
        let name = match &part.picture {
            Some(p) => {
                sent_pictures += 1;
                format!("Picture {sent_pictures} · {}", p.name)
            }
            None => name(task, preview.label, part.kind).to_string(),
        };
        rows.push(Row {
            key,
            kind: part.kind,
            name,
            about: about(task, part.kind),
            text: part.text.clone(),
            tokens: part.tokens(),
            leave: leave(task, part.kind),
            left_out: false,
            picture: part.picture.clone(),
        });
    }
    // The user's data left out: listed where it would go.
    let mut missing: Vec<(Key, PartKind, String)> = Vec::new();
    if offered.earlier && left_out.earlier {
        missing.push((
            Key::Kind(PartKind::Earlier),
            PartKind::Earlier,
            String::new(),
        ));
    }
    if task == Task::Ask && offered.modules && left_out.modules {
        missing.push((
            Key::Kind(PartKind::Modules),
            PartKind::Modules,
            String::new(),
        ));
    }
    for name in offered
        .pictures
        .iter()
        .filter(|n| left_out.pictures.contains(*n))
    {
        missing.push((Key::Picture(name.clone()), PartKind::Picture, name.clone()));
    }
    if task == Task::Ask && left_out.project && !rows.iter().any(|r| r.kind == PartKind::Project) {
        missing.push((
            Key::Kind(PartKind::Project),
            PartKind::Project,
            String::new(),
        ));
    }
    for (key, kind, picture) in missing {
        let at = rows
            .iter()
            .position(|r| {
                r.kind > kind
                    || (kind == PartKind::Picture
                        && r.kind == PartKind::Picture
                        && picture_order(offered, &r.key) > picture_order(offered, &key))
            })
            .unwrap_or(rows.len());
        let name = if picture.is_empty() {
            name(task, preview.label, kind).to_string()
        } else {
            picture
        };
        rows.insert(
            at,
            Row {
                key,
                kind,
                name,
                about: about(task, kind),
                text: String::new(),
                tokens: 0,
                leave: Leave::Switch,
                left_out: true,
                picture: None,
            },
        );
    }
    rows
}

/// Where picture `key` is among the chips.
fn picture_order(offered: &Offered, key: &Key) -> usize {
    match key {
        Key::Picture(name) => offered
            .pictures
            .iter()
            .position(|n| n == name)
            .unwrap_or(usize::MAX),
        Key::Kind(_) => usize::MAX,
    }
}

/// A part's name in the list.
fn name(task: Task, request: &str, kind: PartKind) -> &'static str {
    match kind {
        PartKind::Rules => "Rules",
        PartKind::Commands => "Command list",
        PartKind::Reference => "Command settings",
        PartKind::Examples => "Examples",
        PartKind::Earlier => "Earlier chat",
        PartKind::Task => match (task, request) {
            (Task::Ask, _) => "Task: answer",
            (Task::Build, "Choose commands") => "Task: choose commands",
            (Task::Build, _) => "Task: build",
        },
        PartKind::Excerpts => match task {
            Task::Ask => "Manual excerpts",
            Task::Build => "Reference excerpts",
        },
        PartKind::Modules => "Library modules",
        PartKind::Context => "Image context",
        PartKind::Workspace => "Where you are",
        PartKind::Picture => "Picture",
        PartKind::Project => "Current project",
        PartKind::Request => match task {
            Task::Ask => "Your question",
            Task::Build => "Your request",
        },
    }
}

/// What a part is, for the text pane.
fn about(task: Task, kind: PartKind) -> &'static str {
    match kind {
        PartKind::Rules => {
            "What EVAnalyzer is and that the model relies only on the excerpts. The same for everyone."
        }
        PartKind::Commands => {
            "Every command of this version, one line each. The same for everyone."
        }
        PartKind::Reference => {
            "The project file's layout and the settings of every command. The same for every Build, so the provider can keep it in its cache and charges less for it from the second Build on."
        }
        PartKind::Examples => "Worked examples for the model.",
        PartKind::Earlier => {
            "Your earlier questions and the answers in this chat, so a follow-up makes sense. Pictures are not sent again."
        }
        PartKind::Task => "What the model is asked to do. Fixed text.",
        PartKind::Excerpts => {
            "The parts of EVAnalyzer's documentation that match your words, picked on this computer."
        }
        PartKind::Modules => {
            "The names of the modules in your library, so the model can suggest one."
        }
        PartKind::Context => "More about the image.",
        PartKind::Workspace => {
            "The pipeline you have open, where new steps go, and the script open in the editor (with your changes not yet applied), so the model changes what you look at."
        }
        PartKind::Picture => {
            "The region you picked, as the viewer shows it, and its facts. No file name or metadata of the image."
        }
        PartKind::Project => match task {
            Task::Ask => {
                "Your project, shortened (the first images of the list), so the answer fits it."
            }
            Task::Build => {
                "Your project, shortened (the first images of the list): Build changes it."
            }
        },
        PartKind::Request => "What you typed.",
    }
}

/// Whether the user can leave a part out.
fn leave(task: Task, kind: PartKind) -> Leave {
    match kind {
        PartKind::Earlier | PartKind::Modules | PartKind::Picture => Leave::Switch,
        PartKind::Project => match task {
            Task::Ask => Leave::Switch,
            Task::Build => {
                Leave::Always("Build changes this project: without it a new one would be built")
            }
        },
        PartKind::Request => Leave::Always("Your question itself: change it in the input"),
        _ => Leave::Fixed,
    }
}

/// `tokens` short: "190", "4.8k".
pub(crate) fn short_tokens(tokens: usize) -> String {
    if tokens >= 1000 {
        format!("{:.1}k", tokens as f64 / 1000.0)
    } else {
        tokens.to_string()
    }
}

/// The rows of one group as the dialog lists them: EVAnalyzer's
/// (`yours` false) or the user's. `index` is the row's place in the
/// request.
pub(crate) fn ui_rows(request: &Request, yours: bool, selected: &Key) -> Vec<AiSentPart> {
    request
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind.from_evanalyzer() != yours)
        .map(|(i, r)| AiSentPart {
            index: i as i32,
            name: r.name.as_str().into(),
            meta: if r.left_out {
                "left out".into()
            } else {
                format!("≈ {} tokens", short_tokens(r.tokens)).into()
            },
            leave: match r.leave {
                Leave::Fixed => 0,
                Leave::Switch => 1,
                Leave::Always(_) => 2,
            },
            left_out: r.left_out,
            why: match r.leave {
                Leave::Always(why) => why.into(),
                Leave::Switch => "Send it with this question".into(),
                Leave::Fixed => Default::default(),
            },
            selected: &r.key == selected,
        })
        .collect()
}

/// `text` cut to [`MAX_SHOWN`] characters, saying how much more there is.
pub(crate) fn shown_text(text: &str) -> String {
    match text.char_indices().nth(MAX_SHOWN) {
        Some((at, _)) => format!(
            "{}\n\n… {} more characters: Copy or Save as text gives all of it.",
            &text[..at],
            text[at..].chars().count()
        ),
        None => text.to_string(),
    }
}

/// Everything that is sent, as text: each request with its parts under
/// their names, then the request as the provider sends it. For Copy all
/// and Save as text.
pub(crate) fn all_text(requests: &[Request], to: &str) -> String {
    let mut out = format!(
        "What is sent to {to}\n\
         The API key goes in a header and is not part of this. Pictures go as PNG with the text.\n"
    );
    for request in requests {
        if !request.label.is_empty() {
            out.push_str(&format!("\n\n==== {} ====", request.label));
        }
        if !request.exact {
            out.push_str(&format!("\n({NOT_EXACT})"));
        }
        for row in &request.rows {
            let from = if row.kind.from_evanalyzer() {
                "EVAnalyzer"
            } else {
                "you"
            };
            out.push_str(&format!("\n\n---- {} (from {from}) ----\n", row.name));
            if row.left_out {
                out.push_str("Left out: not sent with this question.");
            } else {
                out.push_str(row.text.trim_start_matches('\n'));
            }
        }
        if let Some(raw) = &request.raw {
            out.push_str("\n\n---- The request as sent ----\n");
            out.push_str(raw);
        }
    }
    out.push('\n');
    out
}

/// Why a Build's second request isn't shown exactly.
pub(crate) const NOT_EXACT: &str = "The command settings in it are those of the commands the model picks in request 1; shown are the ones your words match.";

#[cfg(test)]
mod tests {
    use super::*;
    use evanalyzer_app::llm::prompt::Part;
    use evanalyzer_app::llm::{Message, Role};
    use std::sync::Arc;

    fn picture(name: &str) -> Picture {
        Picture {
            name: name.into(),
            png: Arc::from(&b"png"[..]),
            width: 75,
            height: 10,
            facts: String::new(),
        }
    }

    fn part(kind: PartKind, text: &str) -> Part {
        Part {
            kind,
            text: text.into(),
            picture: None,
        }
    }

    fn ask(parts: Vec<Part>) -> Preview {
        Preview {
            label: "Ask",
            exact: true,
            messages: vec![Message::new(Role::System, "rules")],
            parts,
        }
    }

    /// What the user left out stays listed where it would go, with a
    /// switch to take it in again; EVAnalyzer's parts have none, and an
    /// Ask's question has none either.
    #[test]
    fn left_out_parts_stay_listed_in_their_place() {
        let mut shot = part(PartKind::Picture, "Picture 1 \"Region 2\"");
        shot.picture = Some(picture("Region 2"));
        let preview = ask(vec![
            part(PartKind::Rules, "rules"),
            part(PartKind::Task, "Task: Ask."),
            shot,
            part(PartKind::Request, "count"),
        ]);
        let left_out = LeftOut {
            earlier: true,
            modules: true,
            project: true,
            pictures: BTreeSet::from(["Region 1".to_string()]),
        };
        let offered = Offered {
            earlier: true,
            modules: true,
            pictures: vec!["Region 1".into(), "Region 2".into()],
        };
        let requests = requests(Task::Ask, &[preview], vec![None], &left_out, &offered);
        let rows: Vec<(&str, bool, Leave)> = requests[0]
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r.left_out, r.leave))
            .collect();
        assert_eq!(
            rows,
            [
                ("Rules", false, Leave::Fixed),
                ("Earlier chat", true, Leave::Switch),
                ("Task: answer", false, Leave::Fixed),
                ("Library modules", true, Leave::Switch),
                ("Region 1", true, Leave::Switch),
                ("Picture 1 · Region 2", false, Leave::Switch),
                ("Current project", true, Leave::Switch),
                (
                    "Your question",
                    false,
                    Leave::Always("Your question itself: change it in the input")
                ),
            ]
        );
        assert_eq!(requests[0].pictures(), 1);
        assert_eq!(
            requests[0].tokens(),
            requests[0].rows.iter().map(|r| r.tokens).sum::<usize>()
        );
        // EVAnalyzer's group and the user's.
        let ours = ui_rows(&requests[0], false, &Key::Kind(PartKind::Rules));
        assert_eq!(ours.len(), 2);
        assert!(ours[0].selected);
        let yours = ui_rows(&requests[0], true, &Key::Kind(PartKind::Rules));
        assert_eq!(yours.len(), 6);
        assert_eq!(yours[0].meta, "left out");
    }

    /// A Build's project always goes along.
    #[test]
    fn a_build_always_sends_the_project() {
        assert!(matches!(
            leave(Task::Build, PartKind::Project),
            Leave::Always(_)
        ));
        assert_eq!(leave(Task::Ask, PartKind::Project), Leave::Switch);
    }

    /// A long text is cut for the dialog; Copy and Save give all of it.
    #[test]
    fn long_texts_are_cut_for_the_dialog_only() {
        let long = "é".repeat(MAX_SHOWN + 5);
        let shown = shown_text(&long);
        assert!(shown.starts_with(&"é".repeat(MAX_SHOWN)));
        assert!(shown.ends_with("5 more characters: Copy or Save as text gives all of it."));
        assert_eq!(shown_text("short"), "short");

        let request = Request {
            label: "Request 2 · build".into(),
            exact: false,
            rows: vec![Row {
                key: Key::Kind(PartKind::Excerpts),
                kind: PartKind::Excerpts,
                name: "Reference excerpts".into(),
                about: "",
                text: long.clone(),
                tokens: 1,
                leave: Leave::Fixed,
                left_out: false,
                picture: None,
            }],
            raw: Some("POST https://x".into()),
        };
        let all = all_text(&[request], "Claude");
        assert!(all.contains(&long));
        assert!(all.contains("==== Request 2 · build ===="));
        assert!(all.contains(NOT_EXACT));
        assert!(all.contains("---- Reference excerpts (from EVAnalyzer) ----"));
        assert!(all.contains("POST https://x"));
    }
}
