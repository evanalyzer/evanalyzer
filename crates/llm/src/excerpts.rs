//! # evanalyzer_llm::excerpts
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The parts of the reference that match a request, as many as fit its
//! token budget. The whole reference (user guide, schemas, script
//! reference) is about half a million tokens: more than any model reads at
//! once, and a small local model reads 8,000 to 32,000. So every request
//! gets only excerpts:
//!
//! - The reference is cut into [`Chunk`]s: a text at its headings (`#` to
//!   `###`, long sections again at paragraphs), a JSON schema into its
//!   file layout, one chunk per command and one per other top-level field,
//!   each with the definitions it uses.
//! - The chunks are ranked by the words of the request (BM25), and the
//!   best ones are taken until the budget is full. A Build always gets the
//!   file layout and the commands its project uses, and fills
//!   [`BUILD_COMMAND_SHARE`] of the rest with commands first: it can't
//!   write a step without its settings, while the guide's prose ranks
//!   higher for most requests. The commands the best matching guide
//!   sections name come first: "count nuclei" never says Threshold, the
//!   guide's nucleus workflow does.
//! - What the model can't get in full it knows by name: [`catalog`] lists
//!   every command with its first sentence, in the system message.
//!
//! Nothing is kept between requests: cutting and ranking take a few
//! milliseconds, nothing compared with the model's answer, and keep no
//! RAM while the assistant isn't asked.

use crate::Reference;
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Longest piece of a text section, in bytes: about 2,000 tokens, so a
/// small budget still gets several pieces.
const MAX_PIECE: usize = 6000;

/// The top-level fields of a project schema that make up its file layout:
/// what every Build needs to write a project at all.
const LAYOUT_FIELDS: [&str; 2] = ["pipelines", "classification"];

/// Share of a Build's budget (after the chunks it must get) for the best
/// matching commands, before all chunks are ranked together.
pub const BUILD_COMMAND_SHARE: f32 = 0.6;

/// A chunk an Ask gets for its question is sent only if it scores at
/// least this share of the best one: a large budget (Claude) isn't filled
/// with chunks that match one word of the question.
pub const ASK_MIN_SCORE: f32 = 0.5;

/// How many of the best ranked text chunks name the commands that go
/// first into a Build's share.
const NAMING_CHUNKS: usize = 5;

/// Words too common to tell chunks apart. "command" is in every
/// question about one, and in hundreds of chunks; "available" or "EVA"
/// say nothing about what a page is about.
const STOP_WORDS: [&str; 60] = [
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "by",
    "can",
    "do",
    "does",
    "for",
    "from",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "my",
    "of",
    "on",
    "or",
    "so",
    "that",
    "the",
    "this",
    "to",
    "use",
    "want",
    "what",
    "when",
    "which",
    "why",
    "with",
    "you",
    "your",
    "me",
    "we",
    "command",
    "tell",
    "there",
    "any",
    "other",
    "way",
    "possibility",
    "option",
    "have",
    "get",
    "need",
    "should",
    "would",
    "available",
    "usable",
    "possible",
    "able",
    "eva",
    "evanalyzer",
    "program",
];

/// About how many tokens `text` costs. Rather too many than too few: a
/// local server cuts a request that is too long without saying so. JSON
/// and English run at 3 to 4 bytes a token.
pub fn tokens(text: &str) -> usize {
    text.len().div_ceil(3)
}

/// One part of a reference file.
#[derive(Debug, Clone)]
pub struct Chunk {
    /// The file it is from, e.g. `project.schema.json`.
    pub source: &'static str,
    /// Where in the file, e.g. "Guide > Pipelines" or "command WATERSHED".
    pub title: String,
    pub text: Cow<'static, str>,
    /// The command it describes (`WATERSHED`), if one.
    pub command: Option<String>,
    /// The project file's layout: always sent with a Build.
    pub layout: bool,
}

/// All chunks of `references`, in their order.
pub fn chunks(references: &[Reference]) -> Vec<Chunk> {
    let mut out = Vec::new();
    for reference in references {
        let schema = reference
            .name
            .ends_with(".json")
            .then(|| serde_json::from_str::<Value>(reference.text).ok())
            .flatten();
        match schema {
            Some(schema) if schema.get("$defs").is_some() => {
                split_schema(reference.name, &schema, &mut out)
            }
            Some(other) => out.push(Chunk {
                source: reference.name,
                title: String::new(),
                text: other.to_string().into(),
                command: None,
                layout: false,
            }),
            None => split_text(reference.name, reference.text, &mut out),
        }
    }
    out
}

/// Every command of the project schema in `references`, one line each:
/// its type and the first sentence of its description. Empty if there is
/// no project schema.
pub fn catalog(references: &[Reference]) -> String {
    let mut text = String::new();
    for reference in references.iter().filter(|r| r.name.ends_with(".json")) {
        let Ok(schema) = serde_json::from_str::<Value>(reference.text) else {
            continue;
        };
        let Some(defs) = schema.get("$defs").and_then(Value::as_object) else {
            continue;
        };
        for (kind, def) in commands(defs) {
            let description = defs
                .get(def)
                .and_then(|d| d.get("description"))
                .and_then(Value::as_str)
                .unwrap_or("");
            text.push_str(&format!("- {kind}: {}\n", first_sentence(description)));
        }
    }
    text
}

/// The project file's layout and the settings of every command in one
/// piece, each definition they use once: a chunk per command repeats the
/// ones they share, about 10,000 tokens more. The same text for every
/// request, so a provider's prompt cache serves it. Empty without a
/// project schema.
pub fn every_command(references: &[Reference]) -> String {
    for reference in references.iter().filter(|r| r.name.ends_with(".json")) {
        let Ok(schema) = serde_json::from_str::<Value>(reference.text) else {
            continue;
        };
        let Some(defs) = schema.get("$defs").and_then(Value::as_object) else {
            continue;
        };
        let mut root = schema.as_object().cloned().unwrap_or_default();
        root.remove("$defs");
        let fields = root
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if !fields.contains_key("pipelines") {
            continue;
        }
        let commands = commands(defs);
        let mut stop: BTreeSet<&str> = commands.iter().map(|(_, d)| *d).collect();
        stop.insert("PipelineCommand");
        let mut start: Vec<&str> = LAYOUT_FIELDS
            .iter()
            .filter_map(|f| fields.get(*f))
            .flat_map(refs)
            .collect();
        let mut list = Vec::with_capacity(commands.len());
        for (kind, def) in &commands {
            let settings = defs.get(*def).unwrap_or(&Value::Null);
            start.extend(refs(settings));
            list.push(json!({ "type": kind, "settings": settings }));
        }
        let used = closure(defs, &start, &stop);
        return json!({ "schema": root, "commands": list, "$defs": pick_defs(defs, &used) })
            .to_string();
    }
    String::new()
}

/// The chunks to send: those in `must` first, then up to `command_share`
/// of what is left the commands named by the best ranked texts and the
/// best ranked commands, then the best ranked of all by `query`, as long
/// as they fit `budget` tokens. Ranked chunks scoring below `min_score`
/// times the best one are left out, room or not. Returned in the order of
/// the reference, so a section stays next to its neighbours.
pub fn pick<'c>(
    chunks: &'c [Chunk],
    query: &str,
    must: &[usize],
    command_share: f32,
    min_score: f32,
    budget: usize,
) -> Vec<&'c Chunk> {
    let mut left = budget;
    let mut taken = vec![false; chunks.len()];
    let mut take = |i: usize, left: &mut usize| {
        let cost = cost(&chunks[i]);
        if !taken[i] && cost <= *left {
            taken[i] = true;
            *left -= cost;
        }
    };
    for &i in must {
        take(i, &mut left);
    }
    let scores = rank(chunks, query);
    let best = scores.iter().copied().fold(0.0f32, f32::max);
    let least = (best * min_score).max(f32::MIN_POSITIVE);
    let mut order: Vec<usize> = (0..chunks.len()).filter(|&i| scores[i] >= least).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    let for_commands = (left as f32 * command_share) as usize;
    if for_commands > 0 {
        let mut commands = for_commands;
        for i in named_commands(chunks, &order) {
            take(i, &mut commands);
        }
        for &i in order.iter().filter(|&&i| chunks[i].command.is_some()) {
            take(i, &mut commands);
        }
        left -= for_commands - commands;
    }
    for &i in &order {
        take(i, &mut left);
    }
    chunks
        .iter()
        .zip(taken)
        .filter_map(|(c, t)| t.then_some(c))
        .collect()
}

/// The command chunks whose command the [`NAMING_CHUNKS`] best of
/// `order` (ranked, best first) that aren't commands name - `EXTRACT_OBJECTS`
/// as "extract objects" - in the order they are first named. Whole words
/// only, and a name inside a longer one doesn't count: "Gaussian Blur"
/// names `GAUSSIAN_BLUR`, not `BLUR`.
fn named_commands(chunks: &[Chunk], order: &[usize]) -> Vec<usize> {
    let names: Vec<(usize, String)> = chunks
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((i, c.command.as_ref()?.to_lowercase().replace('_', " "))))
        .collect();
    let texts = order
        .iter()
        .filter(|&&i| chunks[i].command.is_none())
        .take(NAMING_CHUNKS)
        .map(|&i| chunks[i].text.to_lowercase());
    // (text, where, chunk) of each command's first mention.
    let mut first: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (t, text) in texts.enumerate() {
        let mut found: Vec<(usize, usize, usize)> = Vec::new();
        for (i, name) in &names {
            found.extend(
                text.match_indices(name.as_str())
                    .map(|(at, _)| (at, at + name.len(), *i))
                    .filter(|&(at, end, _)| whole_word(&text, at, end)),
            );
        }
        let inside = |&(at, end, _): &(usize, usize, usize)| {
            found
                .iter()
                .any(|&(a, e, _)| a <= at && end <= e && e - a > end - at)
        };
        for &(at, end, i) in &found {
            if !inside(&(at, end, i)) {
                first.entry(i).or_insert((t, at));
            }
        }
    }
    let mut named: Vec<((usize, usize), usize)> = first.into_iter().map(|(i, w)| (w, i)).collect();
    named.sort_unstable();
    named.into_iter().map(|(_, i)| i).collect()
}

/// Whether `text[at..end]` is a whole word (not part of a longer one).
fn whole_word(text: &str, at: usize, end: usize) -> bool {
    let before = text[..at].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}

/// The chunks a Build always gets: the file layout, then the `commands`
/// in their order - those chosen for it and those the current project
/// uses (it is written anew in full). Each once; a name that is no command
/// is left out.
pub fn must(chunks: &[Chunk], commands: &[String]) -> Vec<usize> {
    let mut out: Vec<usize> = (0..chunks.len()).filter(|&i| chunks[i].layout).collect();
    for name in commands {
        let Some(i) = chunks.iter().position(|c| c.command.as_ref() == Some(name)) else {
            continue;
        };
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// The command types (`WATERSHED`) `project` (as JSON) uses: every
/// string under a `type` key that is a command of `chunks`.
pub fn used_commands(chunks: &[Chunk], project: &Value) -> BTreeSet<String> {
    let known: BTreeSet<&str> = chunks.iter().filter_map(|c| c.command.as_deref()).collect();
    let mut used = BTreeSet::new();
    let mut stack = vec![project];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(kind)) = map.get("type")
                    && known.contains(kind.as_str())
                {
                    used.insert(kind.clone());
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    used
}

/// The text of the picked chunks, each under its file and place.
pub fn render(picked: &[&Chunk]) -> String {
    let mut text = String::new();
    for chunk in picked {
        text.push_str(&header(chunk));
        text.push_str(chunk.text.trim_end());
        text.push('\n');
    }
    text
}

fn header(chunk: &Chunk) -> String {
    if chunk.title.is_empty() {
        format!("\n=== {} ===\n", chunk.source)
    } else {
        format!("\n=== {}: {} ===\n", chunk.source, chunk.title)
    }
}

/// Tokens of a chunk as [`render`] writes it.
pub fn cost(chunk: &Chunk) -> usize {
    tokens(&chunk.text) + tokens(&header(chunk))
}

// ---------------------------------------------------------------- texts

/// Cuts `text` at its headings `#` to `###` (not inside code blocks); a
/// section longer than [`MAX_PIECE`] at its paragraphs.
fn split_text(source: &'static str, text: &'static str, out: &mut Vec<Chunk>) {
    let mut path: [&str; 3] = [""; 3];
    let mut start = 0;
    let mut title = String::new();
    let mut fence = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        let level = line.bytes().take_while(|&b| b == b'#').count();
        if !fence && (1..=3).contains(&level) && line.as_bytes().get(level) == Some(&b' ') {
            push_section(source, &title, &text[start..at], out);
            path[level - 1] = heading(&line[level..]);
            path[level..].iter_mut().for_each(|p| *p = "");
            title = path
                .iter()
                .filter(|p| !p.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" > ");
            start = at;
        }
        at += line.len();
    }
    push_section(source, &title, &text[start..], out);
}

/// A heading's text, a link's label for a linked one.
fn heading(line: &str) -> &str {
    let line = line.trim();
    match (line.strip_prefix('['), line.find("](")) {
        (Some(_), Some(end)) => &line[1..end],
        _ => line,
    }
}

fn push_section(source: &'static str, title: &str, section: &'static str, out: &mut Vec<Chunk>) {
    if section.trim().is_empty() {
        return;
    }
    let pieces = pieces(section);
    let many = pieces.len() > 1;
    for (n, piece) in pieces.into_iter().enumerate() {
        out.push(Chunk {
            source,
            title: if many {
                format!("{title} (part {})", n + 1)
            } else {
                title.to_owned()
            },
            text: Cow::Borrowed(piece),
            command: None,
            layout: false,
        });
    }
}

/// `section` in pieces of at most [`MAX_PIECE`] bytes, cut at blank
/// lines, else at line ends. A single longer line stays whole.
fn pieces(section: &'static str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut rest = section;
    while rest.len() > MAX_PIECE {
        let end = floor_char(rest, MAX_PIECE);
        let window = &rest[..end];
        let cut = window
            .rfind("\n\n")
            .map(|i| i + 2)
            .or_else(|| window.rfind('\n').map(|i| i + 1))
            .or_else(|| rest[end..].find('\n').map(|i| end + i + 1))
            .unwrap_or(rest.len());
        out.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    if !rest.trim().is_empty() {
        out.push(rest);
    }
    out
}

/// The largest char boundary of `text` at or below `at`.
fn floor_char(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

// -------------------------------------------------------------- schemas

/// Cuts a JSON schema: its file layout (the schema without `$defs`, with
/// the definitions of [`LAYOUT_FIELDS`]), one chunk per command and one
/// per other top-level field, each with the definitions it uses.
fn split_schema(source: &'static str, schema: &Value, out: &mut Vec<Chunk>) {
    let Some(defs) = schema.get("$defs").and_then(Value::as_object) else {
        return;
    };
    let commands = commands(defs);
    let mut stop: BTreeSet<&str> = commands.iter().map(|(_, d)| *d).collect();
    stop.insert("PipelineCommand");
    let mut root = schema.as_object().cloned().unwrap_or_default();
    root.remove("$defs");
    let fields = root
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let layout_refs: Vec<&str> = LAYOUT_FIELDS
        .iter()
        .filter_map(|f| fields.get(*f))
        .flat_map(refs)
        .collect();
    let mut layout = Map::new();
    layout.insert("schema".into(), Value::Object(root));
    layout.insert(
        "$defs".into(),
        Value::Object(pick_defs(defs, &closure(defs, &layout_refs, &stop))),
    );
    // Only a project schema has a layout every Build needs.
    let is_project = fields.contains_key("pipelines");
    out.push(Chunk {
        source,
        title: "file layout".into(),
        text: Value::Object(layout).to_string().into(),
        command: None,
        layout: is_project,
    });

    for (name, field) in &fields {
        if LAYOUT_FIELDS.contains(&name.as_str()) {
            continue;
        }
        let used = closure(defs, &refs(field), &stop);
        if used.is_empty() {
            continue;
        }
        out.push(Chunk {
            source,
            title: format!("field {name}"),
            text: json!({ "field": name, "$defs": pick_defs(defs, &used) })
                .to_string()
                .into(),
            command: None,
            layout: false,
        });
    }

    for (kind, def) in &commands {
        let settings = defs.get(*def).cloned().unwrap_or(Value::Null);
        let used = closure(defs, &refs(&settings), &stop);
        out.push(Chunk {
            source,
            title: format!("command {kind}"),
            text: json!({ "type": kind, "settings": settings, "$defs": pick_defs(defs, &used) })
                .to_string()
                .into(),
            command: Some((*kind).to_owned()),
            layout: false,
        });
    }
}

/// The commands of `PipelineCommand`: their type and the name of their
/// settings' definition.
fn commands(defs: &Map<String, Value>) -> Vec<(&str, &str)> {
    let Some(variants) = defs
        .get("PipelineCommand")
        .and_then(|c| c.get("oneOf"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    variants
        .iter()
        .filter_map(|v| {
            let kind = v.pointer("/properties/type/const")?.as_str()?;
            let def = v.get("$ref")?.as_str()?.strip_prefix("#/$defs/")?;
            Some((kind, def))
        })
        .collect()
}

/// The definitions `value` names with `$ref` (not those they name).
fn refs(value: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    let mut stack = vec![value];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if let Some(name) = map
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|r| r.strip_prefix("#/$defs/"))
                {
                    out.push(name);
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    out
}

/// The definitions `start` needs, with those they need in turn - but not
/// those in `stop` (the commands, each a chunk of its own).
fn closure<'d>(
    defs: &'d Map<String, Value>,
    start: &[&'d str],
    stop: &BTreeSet<&str>,
) -> BTreeSet<&'d str> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<&str> = start.to_vec();
    while let Some(name) = todo.pop() {
        if stop.contains(name) || seen.contains(name) {
            continue;
        }
        let Some((key, def)) = defs.get_key_value(name) else {
            continue;
        };
        seen.insert(key.as_str());
        todo.extend(refs(def));
    }
    seen
}

fn pick_defs(defs: &Map<String, Value>, names: &BTreeSet<&str>) -> Map<String, Value> {
    names
        .iter()
        .filter_map(|n| defs.get(*n).map(|d| ((*n).to_owned(), d.clone())))
        .collect()
}

/// The first sentence of `text` (at most about 160 characters).
fn first_sentence(text: &str) -> String {
    let paragraph = text.split("\n\n").next().unwrap_or("").replace('\n', " ");
    let end = paragraph
        .find(". ")
        .map(|i| i + 1)
        .unwrap_or(paragraph.len());
    let sentence = paragraph[..end].trim();
    if sentence.chars().count() > 160 {
        let cut: String = sentence.chars().take(157).collect();
        format!("{cut}...")
    } else {
        sentence.to_owned()
    }
}

// -------------------------------------------------------------- ranking

/// The words of `text` for ranking: lower case, `camelCase` and
/// `SNAKE_CASE` also as their parts, plurals as the singular, without
/// [`STOP_WORDS`].
pub(crate) fn words(text: &str, mut each: impl FnMut(String)) {
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.len() < 2 {
            continue;
        }
        let lower = word.to_lowercase();
        let has_parts = word.char_indices().skip(1).any(|(i, c)| {
            c.is_uppercase() && word[..i].chars().last().is_some_and(char::is_lowercase)
        });
        if has_parts {
            let mut part = String::new();
            let mut previous_lower = false;
            for c in word.chars() {
                if c.is_uppercase() && previous_lower {
                    emit(&part, &mut each);
                    part.clear();
                }
                previous_lower = c.is_lowercase();
                part.extend(c.to_lowercase());
            }
            emit(&part, &mut each);
        }
        emit(&lower, &mut each);
    }
}

fn emit(word: &str, each: &mut impl FnMut(String)) {
    if word.len() < 2 || STOP_WORDS.contains(&word) {
        return;
    }
    let one = singular(word);
    if !STOP_WORDS.contains(&one.as_str()) {
        each(one);
    }
}

/// English plural to singular, roughly: `cells` → `cell`, `classes` →
/// `class`, `intensities` → `intensity`, `nuclei` → `nucleus`. Enough for
/// ranking.
fn singular(word: &str) -> String {
    match word {
        "nuclei" => return "nucleus".to_owned(),
        "foci" => return "focus".to_owned(),
        "puncta" => return "punctum".to_owned(),
        _ => {}
    }
    let n = word.len();
    if n > 4 && word.ends_with("ies") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 4 && (word.ends_with("sses") || word.ends_with("xes") || word.ends_with("ches")) {
        return word[..n - 2].to_owned();
    }
    if n > 3 && word.ends_with('s') && !word.ends_with("ss") && !word.ends_with("us") {
        return word[..n - 1].to_owned();
    }
    word.to_owned()
}

/// BM25 score of each chunk for `query` (0: no word of it). A word of a
/// chunk's title counts three times.
pub(crate) fn rank(chunks: &[Chunk], query: &str) -> Vec<f32> {
    let mut terms: Vec<String> = Vec::new();
    words(query, |w| {
        if !terms.contains(&w) {
            terms.push(w);
        }
    });
    if terms.is_empty() || chunks.is_empty() {
        return vec![0.0; chunks.len()];
    }
    let index: HashMap<&str, usize> = terms
        .iter()
        .enumerate()
        .map(|(i, t)| (t.as_str(), i))
        .collect();
    // Per chunk: its length in words and how often each term is in it.
    let mut lengths = Vec::with_capacity(chunks.len());
    let mut counts: Vec<BTreeMap<usize, u32>> = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let mut length = 0usize;
        let mut found = BTreeMap::new();
        let mut count = |w: String, weight: u32, length: &mut usize| {
            *length += weight as usize;
            if let Some(&t) = index.get(w.as_str()) {
                *found.entry(t).or_insert(0) += weight;
            }
        };
        words(&chunk.title, |w| count(w, 3, &mut length));
        if let Some(kind) = &chunk.command {
            words(kind, |w| count(w, 3, &mut length));
        }
        words(&chunk.text, |w| count(w, 1, &mut length));
        lengths.push(length.max(1));
        counts.push(found);
    }
    let n = chunks.len() as f32;
    let average = lengths.iter().sum::<usize>() as f32 / n;
    let mut documents = vec![0u32; terms.len()];
    for found in &counts {
        for &t in found.keys() {
            documents[t] += 1;
        }
    }
    let idf: Vec<f32> = documents
        .iter()
        .map(|&d| (1.0 + (n - d as f32 + 0.5) / (d as f32 + 0.5)).ln())
        .collect();
    const K1: f32 = 1.2;
    const B: f32 = 0.75;
    counts
        .iter()
        .zip(&lengths)
        .map(|(found, &length)| {
            let norm = K1 * (1.0 - B + B * length as f32 / average);
            found
                .iter()
                .map(|(&t, &tf)| {
                    let tf = tf as f32;
                    idf[t] * tf * (K1 + 1.0) / (tf + norm)
                })
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUIDE: &str = "\
# Guide
Intro text.

## Segmentation
### Watershed
Splits touching nuclei at their necks.

```
# not a heading
```
## Results
Tables of every object, also after a Blur.
";

    const SCHEMA: &str = r##"{
      "title": "project",
      "properties": {
        "pipelines": {"type": "array", "items": {"$ref": "#/$defs/PipelineSettings"}},
        "exports": {"type": "array", "items": {"$ref": "#/$defs/ExportSettings"}},
        "schemaVersion": {"type": "integer"}
      },
      "$defs": {
        "PipelineSettings": {"properties": {"steps": {"items": {"$ref": "#/$defs/PipelineCommand"}}}},
        "ExportSettings": {"description": "Where tables go."},
        "PipelineCommand": {"oneOf": [
          {"properties": {"type": {"const": "WATERSHED"}}, "$ref": "#/$defs/WatershedSettings"},
          {"properties": {"type": {"const": "BLUR"}}, "$ref": "#/$defs/BlurSettings"}
        ]},
        "WatershedSettings": {"description": "Splits touching objects. More text.", "properties": {"seed": {"$ref": "#/$defs/SeedSource"}}},
        "SeedSource": {"enum": ["DISTANCE_MAP", "INTENSITY"]},
        "BlurSettings": {"description": "Smooths the image with a Gaussian kernel.", "properties": {"sigma": {"type": "number"}}}
      }
    }"##;

    fn refs() -> [Reference; 2] {
        [
            Reference {
                name: "guide.txt",
                text: GUIDE,
            },
            Reference {
                name: "project.schema.json",
                text: SCHEMA,
            },
        ]
    }

    #[test]
    fn text_is_cut_at_headings_with_their_path() {
        let chunks = chunks(&refs()[..1]);
        let titles: Vec<&str> = chunks.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Guide",
                "Guide > Segmentation",
                "Guide > Segmentation > Watershed",
                "Guide > Results"
            ]
        );
        assert!(
            chunks[2].text.contains("# not a heading"),
            "code block kept"
        );
    }

    #[test]
    fn long_sections_are_cut_at_paragraphs() {
        let paragraph = format!("{}\n\n", "word ".repeat(400));
        let text: &'static str = format!("## Long\n{}", paragraph.repeat(5)).leak();
        let mut out = Vec::new();
        split_text("t", text, &mut out);
        assert!(out.len() > 1);
        assert!(out.iter().all(|c| c.text.len() <= MAX_PIECE));
        assert_eq!(out[1].title, "Long (part 2)");
        let joined: String = out.iter().map(|c| c.text.as_ref()).collect();
        assert_eq!(joined, text, "nothing lost");
    }

    #[test]
    fn a_schema_is_cut_into_layout_fields_and_commands() {
        let chunks = chunks(&refs()[1..]);
        let titles: Vec<&str> = chunks.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "file layout",
                "field exports",
                "command WATERSHED",
                "command BLUR"
            ]
        );
        assert!(chunks[0].layout);
        assert!(chunks[0].text.contains("PipelineSettings"));
        assert!(
            !chunks[0].text.contains("WatershedSettings"),
            "commands apart"
        );
        let watershed = &chunks[2];
        assert_eq!(watershed.command.as_deref(), Some("WATERSHED"));
        assert!(watershed.text.contains("DISTANCE_MAP"), "with what it uses");
        assert!(!watershed.text.contains("sigma"));
    }

    #[test]
    fn the_catalog_lists_every_command_with_its_first_sentence() {
        assert_eq!(
            catalog(&refs()),
            "- WATERSHED: Splits touching objects.\n- BLUR: Smooths the image with a Gaussian kernel.\n"
        );
    }

    #[test]
    fn the_best_matching_chunks_fit_the_budget() {
        let chunks = chunks(&refs());
        let titles = |picked: Vec<&Chunk>| -> Vec<String> {
            picked.iter().map(|c| c.title.clone()).collect()
        };
        let best = titles(pick(
            &chunks,
            "how do I separate touching nuclei?",
            &[],
            0.0,
            0.0,
            10_000,
        ));
        assert!(
            best.contains(&"Guide > Segmentation > Watershed".to_string()),
            "{best:?}"
        );
        assert!(best.contains(&"command WATERSHED".to_string()), "{best:?}");
        assert!(!best.contains(&"command BLUR".to_string()), "{best:?}");
        // A budget for one chunk only: the best one.
        let one = pick(
            &chunks,
            "gaussian blur sigma",
            &[],
            0.0,
            0.0,
            cost(&chunks[chunks.len() - 1]) + 5,
        );
        assert_eq!(titles(one), ["command BLUR"]);
        assert!(pick(&chunks, "nuclei", &[], 0.0, 0.0, 0).is_empty());
        // A chunk far below the best is left out, though there is room.
        let weak = |min_score| {
            titles(pick(
                &chunks,
                "touching nuclei after",
                &[],
                0.0,
                min_score,
                10_000,
            ))
        };
        assert!(weak(0.0).contains(&"Guide > Results".to_string()));
        assert!(!weak(0.9).contains(&"Guide > Results".to_string()));
        assert!(weak(0.9).contains(&"Guide > Segmentation > Watershed".to_string()));
        // With a share for commands, a command goes before better prose.
        let watershed = chunks
            .iter()
            .find(|c| c.title == "command WATERSHED")
            .unwrap();
        let budget = cost(watershed) + 5;
        let prose = titles(pick(
            &chunks,
            "separate touching nuclei",
            &[],
            0.0,
            0.0,
            budget,
        ));
        assert!(
            !prose.contains(&"command WATERSHED".to_string()),
            "{prose:?}"
        );
        let command = titles(pick(
            &chunks,
            "separate touching nuclei",
            &[],
            1.0,
            0.0,
            budget,
        ));
        assert_eq!(command, ["command WATERSHED"]);
        // A command the best text names, though the query doesn't.
        let blur = chunks.iter().find(|c| c.title == "command BLUR").unwrap();
        let named = titles(pick(
            &chunks,
            "results tables",
            &[],
            1.0,
            0.0,
            cost(blur) + 5,
        ));
        assert_eq!(named, ["command BLUR"]);
    }

    #[test]
    fn a_build_always_gets_the_layout_and_the_commands_in_use() {
        let chunks = chunks(&refs());
        let project = json!({"pipelines": [{"steps": [{"type": "BLUR"}, {"type": "OTHER"}]}]});
        let used = used_commands(&chunks, &project);
        assert_eq!(used.into_iter().collect::<Vec<_>>(), ["BLUR"]);
        let used: Vec<String> = used_commands(&chunks, &project).into_iter().collect();
        let must = must(&chunks, &used);
        let titles: Vec<&str> = must.iter().map(|&i| chunks[i].title.as_str()).collect();
        assert_eq!(titles, ["file layout", "command BLUR"]);
        // Chosen first, each once, in their order; unknown names left out.
        let chosen = ["WATERSHED", "NOPE", "BLUR", "WATERSHED"].map(String::from);
        let order = super::must(&chunks, &chosen);
        let titles: Vec<&str> = order.iter().map(|&i| chunks[i].title.as_str()).collect();
        assert_eq!(titles, ["file layout", "command WATERSHED", "command BLUR"]);
        let picked = pick(&chunks, "", &must, 0.0, 0.0, usize::MAX);
        assert_eq!(picked.len(), 2);
    }

    #[test]
    fn a_name_inside_a_longer_one_names_only_the_longer() {
        let chunk = |title: &str, text: &'static str, command: Option<&str>| Chunk {
            source: "t",
            title: title.into(),
            text: text.into(),
            command: command.map(str::to_owned),
            layout: false,
        };
        let chunks = [
            chunk(
                "guide",
                "Use Gaussian Blur, then a Threshold. Not BLURRY.",
                None,
            ),
            chunk("command BLUR", "", Some("BLUR")),
            chunk("command GAUSSIAN_BLUR", "", Some("GAUSSIAN_BLUR")),
            chunk("command THRESHOLD", "", Some("THRESHOLD")),
        ];
        assert_eq!(named_commands(&chunks, &[0]), [2, 3]);
    }

    #[test]
    fn words_split_camel_case_and_plurals() {
        let mut all = Vec::new();
        words("maximumFinderTolerance of the CELLS, classes", |w| {
            all.push(w)
        });
        assert_eq!(
            all,
            [
                "maximum",
                "finder",
                "tolerance",
                "maximumfindertolerance",
                "cell",
                "class"
            ]
        );
    }

    /// The real reference, cut: every chunk fits a small budget, and
    /// nothing is lost.
    #[test]
    fn the_embedded_reference_is_cut_into_small_chunks() {
        let chunks = chunks(crate::references());
        assert!(!chunks.is_empty());
        let largest = chunks.iter().map(cost).max().unwrap();
        assert!(largest < 8_000, "largest chunk {largest} tokens");
        if crate::references()
            .iter()
            .any(|r| r.name == "project.schema.json")
        {
            assert!(chunks.iter().any(|c| c.layout));
            assert!(catalog(crate::references()).lines().count() > 50);
        }
    }

    /// Every command's settings in one piece: each command once, each
    /// definition once - smaller than the command chunks together, which
    /// repeat the definitions they share.
    #[test]
    fn every_command_writes_each_definition_once() {
        let text = every_command(crate::references());
        let value: Value = serde_json::from_str(&text).unwrap();
        let chunks = chunks(crate::references());
        let listed: Vec<&str> = value["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["type"].as_str().unwrap())
            .collect();
        let commands: Vec<&str> = chunks.iter().filter_map(|c| c.command.as_deref()).collect();
        assert_eq!(listed, commands);
        assert!(value["schema"]["properties"]["pipelines"].is_object());
        // Every $ref of the commands and their definitions is defined in
        // it - but the list of commands and their settings, which
        // "commands" holds. (The file layout's other fields come with
        // excerpts of their own, as in the layout chunk.)
        let schema: Value = serde_json::from_str(
            crate::references()
                .iter()
                .find(|r| r.name == "project.schema.json")
                .unwrap()
                .text,
        )
        .unwrap();
        let defs = schema["$defs"].as_object().unwrap();
        let inline: Vec<&str> = super::commands(defs).iter().map(|(_, d)| *d).collect();
        let used = super::refs(&value["commands"])
            .into_iter()
            .chain(super::refs(&value["$defs"]));
        for name in used {
            assert!(
                value["$defs"].get(name).is_some()
                    || name == "PipelineCommand"
                    || inline.contains(&name),
                "{name}"
            );
        }
        let separate: usize = chunks
            .iter()
            .filter(|c| c.layout || c.command.is_some())
            .map(cost)
            .sum();
        assert!(
            tokens(&text) < separate * 9 / 10,
            "{} vs {separate}",
            tokens(&text)
        );
        // The same text every time: a provider's cache needs it so.
        assert_eq!(text, every_command(crate::references()));
    }

    /// References that are no project schema add no commands.
    #[test]
    fn without_a_project_schema_there_is_no_catalog_and_no_settings() {
        let broken = [Reference {
            name: "broken.json",
            text: "{ not json",
        }];
        assert_eq!(catalog(&broken), "");
        assert_eq!(every_command(&broken), "");
        let no_defs = [Reference {
            name: "other.json",
            text: "{\"title\": \"x\"}",
        }];
        assert_eq!(catalog(&no_defs), "");
        assert_eq!(every_command(&no_defs), "");
        let no_pipelines = [Reference {
            name: "other.schema.json",
            text: "{\"properties\": {\"x\": {}}, \"$defs\": {\"A\": {\"type\": \"object\"}}}",
        }];
        assert_eq!(every_command(&no_pipelines), "");
    }

    #[test]
    fn a_linked_heading_is_its_label() {
        assert_eq!(
            heading("  [Watershed](commands/watershed.md) "),
            "Watershed"
        );
        assert_eq!(heading("Watershed"), "Watershed");
        assert_eq!(heading("[not a link"), "[not a link");
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let text = "aµb";
        assert_eq!(floor_char(text, 2), 1, "inside µ: before it");
        assert_eq!(floor_char(text, 1), 1);
        assert_eq!(floor_char(text, 3), 3);
    }

    #[test]
    fn an_empty_section_is_no_chunk() {
        let mut out = Vec::new();
        push_section("guide.md", "Empty", "  \n\n ", &mut out);
        assert!(out.is_empty());
        push_section("guide.md", "Full", "Some text.", &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Full");
        assert_eq!(out[0].text, "Some text.");
    }
}
