//! # evanalyzer_llm::help
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-16
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The manual's pages an Ask is answered from, found here without the
//! model: users ask what the manual says, mostly without having read it.
//!
//! - The manual's sections ([`MANUAL`], written by `build.rs` from
//!   `docs/manual`) are ranked by the words of the question and the
//!   user's two questions before it (BM25, a heading's words count three
//!   times), with a few words of the field put in the manual's terms
//!   ([`SYNONYMS`]). The script reference only for a question about
//!   scripts.
//! - The best sections, scoring at least half of the best one, are taken
//!   as long as they fit the budget, from at most [`MAX_SOURCES`] pages.
//! - Each page is a [`Source`]: numbered, with its title, the section
//!   found, its description, its address on the website and the commands
//!   it is about. The model cites them as `[1]`; the app shows them as
//!   links before the answer comes, also without a model.
//! - [`matching`] ranks other things the same way, e.g. the user's
//!   library modules for the assistant's first list.
//!
//! Nothing is kept: cutting and ranking take milliseconds.

use crate::PipelineRequest;
use crate::excerpts::{self, Chunk};

/// The website the manual is published on.
pub const DOCS_URL: &str = "https://evanalyzer.org";

/// The manual as one text, as `build.rs` writes it.
pub const MANUAL: &str = "llms-full.txt";

/// The script reference; on the website one page.
const SCRIPT_REFERENCE: &str = "script_reference.md";
const SCRIPT_PAGE: &str = "/scripting/command-reference/";

/// The most pages an answer is made from: enough for a comparison, few
/// enough to read as cards.
pub const MAX_SOURCES: usize = 5;

/// Words of a question put in the manual's terms as well ("puncta" are
/// spots there).
const SYNONYMS: [(&str, &str); 8] = [
    ("punctum", "spot"),
    ("focus", "spot"),
    ("dot", "spot"),
    ("segment", "segmentation"),
    ("segmentation", "segment"),
    ("colocalisation", "colocalization"),
    ("normalise", "normalize"),
    ("deep", "ai"),
];

/// Words that make a question one about scripts.
const SCRIPT_WORDS: [&str; 4] = ["script", "python", "code", "function"];

/// A page of the manual an answer is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its title, e.g. "AI Cellpose Segmentation".
    pub title: String,
    /// The section found, e.g. "Usage" or "Parameters > Normalization";
    /// empty for the page's start.
    pub section: String,
    /// What the page is about, in one sentence.
    pub description: String,
    /// Its address on the website, at the section found.
    pub url: String,
    /// Its command figure (`cmd-cellpose.svg`, see [`crate::figure`]).
    pub image: Option<&'static str>,
    /// The commands it describes, by their type in the project file
    /// (`CELLPOSE`); most pages none, a few two.
    pub commands: Vec<String>,
}

/// What an Ask is answered from.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The pages, numbered from 1 in this order: best first.
    pub sources: Vec<Source>,
    /// The sections sent, each under "=== [n] Page > Section ===".
    pub text: String,
}

/// A page's lines under its title, as `build.rs` writes them.
#[derive(Debug, Clone, Default)]
struct Page {
    title: String,
    path: String,
    description: String,
    image: Option<&'static str>,
    commands: Vec<String>,
}

/// The pages of the manual (and of the script reference, if asked about
/// scripts) best matching `request`, as many sections as fit `budget`
/// tokens.
pub fn find(request: &PipelineRequest, budget: usize) -> Found {
    let query = expanded(&crate::prompt::query(request));
    let scripts = asks_about_scripts(&query);
    let all = excerpts::chunks(request.references);
    let (chunks, pages): (Vec<Chunk>, Vec<usize>) = with_pages(&all, scripts).into_iter().unzip();
    let page_list = page_list(&all, scripts);
    if chunks.is_empty() {
        return Found::default();
    }
    let scores = excerpts::rank(&chunks, &query);
    let best = scores.iter().copied().fold(0.0f32, f32::max);
    if best <= 0.0 {
        return Found::default();
    }
    let least = best * excerpts::ASK_MIN_SCORE;
    let mut order: Vec<usize> = (0..chunks.len()).filter(|&i| scores[i] >= least).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));

    // Pages in order of their best section; each page's sections taken.
    let mut chosen: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut left = budget;
    for i in order {
        let cost = excerpts::cost(&chunks[i]) + 4;
        if cost > left {
            continue;
        }
        let page = pages[i];
        match chosen.iter().position(|(p, _)| *p == page) {
            Some(at) => chosen[at].1.push(i),
            None if chosen.len() < MAX_SOURCES => chosen.push((page, vec![i])),
            None => continue,
        }
        left -= cost;
    }

    let mut found = Found::default();
    for (n, (page, mut taken)) in chosen.into_iter().enumerate() {
        let page = &page_list[page];
        let first = &chunks[taken[0]];
        let section = section(&first.title, &page.title);
        let anchor = section
            .rsplit(" > ")
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| format!("#{}", slug(s)))
            .unwrap_or_default();
        found.sources.push(Source {
            title: page.title.clone(),
            section: section.to_owned(),
            description: page.description.clone(),
            url: format!("{DOCS_URL}{}{anchor}", page.path),
            image: page.image,
            commands: page.commands.clone(),
        });
        // In the page's order, so a section stays next to its neighbours.
        taken.sort_unstable();
        for i in taken {
            let chunk = &chunks[i];
            found.text.push_str(&format!(
                "\n=== [{}] {} ===\n{}\n",
                n + 1,
                chunk.title,
                chunk.text.trim_end()
            ));
        }
    }
    found
}

/// `query` with the manual's terms for its words appended.
fn expanded(query: &str) -> String {
    let mut out = query.to_owned();
    excerpts::words(query, |w| {
        for (word, term) in SYNONYMS {
            if w == word {
                out.push(' ');
                out.push_str(term);
            }
        }
    });
    out
}

fn asks_about_scripts(query: &str) -> bool {
    let mut found = false;
    excerpts::words(query, |w| found |= SCRIPT_WORDS.contains(&w.as_str()));
    found
}

/// The chunks searched - the manual's, the script reference's if
/// `scripts` - each with the index of its page in [`page_list`].
fn with_pages(all: &[Chunk], scripts: bool) -> Vec<(Chunk, usize)> {
    let mut out = Vec::new();
    let mut page = None;
    let mut count = 0usize;
    for chunk in all {
        if chunk.source == MANUAL {
            if page_start(chunk).is_some() {
                page = Some(count);
                count += 1;
            }
            if let Some(p) = page {
                out.push((chunk.clone(), p));
            }
        } else if scripts && chunk.source == SCRIPT_REFERENCE {
            out.push((chunk.clone(), count));
            count += 1;
        }
    }
    out
}

/// The pages of [`with_pages`], in the same order.
fn page_list(all: &[Chunk], scripts: bool) -> Vec<Page> {
    let mut out = Vec::new();
    for chunk in all {
        if chunk.source == MANUAL {
            if let Some(page) = page_start(chunk) {
                out.push(page);
            }
        } else if scripts && chunk.source == SCRIPT_REFERENCE {
            let title = untitled_part(&chunk.title);
            let last = title.rsplit(" > ").next().unwrap_or(title);
            out.push(Page {
                title: title.to_owned(),
                path: SCRIPT_PAGE.to_owned(),
                description: String::new(),
                image: None,
                commands: Vec::new(),
            });
            // The section is the title's last part: its anchor.
            if let Some(page) = out.last_mut()
                && !last.is_empty()
            {
                page.path = format!("{SCRIPT_PAGE}#{}", slug(last));
            }
        }
    }
    out
}

/// The page a chunk starts ("# Title" and its `Source:` line), if one.
fn page_start(chunk: &Chunk) -> Option<Page> {
    let mut lines = chunk.text.lines();
    let title = lines.next()?.strip_prefix("# ")?.trim();
    let path = lines.next()?.strip_prefix("Source: ")?.trim();
    let mut page = Page {
        title: title.to_owned(),
        path: path.to_owned(),
        ..Page::default()
    };
    for line in lines {
        if let Some(list) = line.strip_prefix("Commands: ") {
            page.commands = list.split(',').map(|c| c.trim().to_owned()).collect();
        } else if let Some(image) = line.strip_prefix("Image: ") {
            page.image = crate::FIGURES
                .iter()
                .find(|(name, _)| *name == image.trim())
                .map(|(name, _)| *name);
        } else if let Some(description) = line.strip_prefix("> ") {
            page.description = description.trim().to_owned();
            break;
        } else if line.starts_with("## ") {
            break;
        }
    }
    Some(page)
}

/// The address on the website of the manual's page about the command of
/// type `command` (`CELLPOSE`), if it has one.
pub fn command_page(command: &str) -> Option<String> {
    let manual = crate::references().iter().find(|r| r.name == MANUAL)?;
    let mut source = None;
    for line in manual.text.lines() {
        if let Some(path) = line.strip_prefix("Source: ") {
            source = Some(path.trim());
        } else if let Some(list) = line.strip_prefix("Commands: ")
            && list.split(',').any(|c| c.trim() == command)
        {
            return source.map(|path| format!("{DOCS_URL}{path}"));
        }
    }
    None
}

/// Which of `items` (a name and what it does, e.g. the user's library
/// modules) `question` asks about, best first: ranked like the manual's
/// sections, those scoring at least half of the best one.
pub fn matching(question: &str, items: &[(&str, &str)]) -> Vec<usize> {
    let chunks: Vec<Chunk> = items
        .iter()
        .map(|(name, text)| Chunk {
            source: "library",
            title: (*name).to_owned(),
            text: std::borrow::Cow::Owned((*text).to_owned()),
            command: None,
            layout: false,
        })
        .collect();
    let scores = excerpts::rank(&chunks, &expanded(question));
    let best = scores.iter().copied().fold(0.0f32, f32::max);
    if best <= 0.0 {
        return Vec::new();
    }
    let least = best * excerpts::ASK_MIN_SCORE;
    let mut order: Vec<usize> = (0..items.len()).filter(|&i| scores[i] >= least).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    order
}

/// A chunk's title without " (part 2)".
fn untitled_part(title: &str) -> &str {
    title.rsplit_once(" (part ").map_or(title, |(t, _)| t)
}

/// The part of a chunk's `title` below its page's: "Usage" of
/// "AI Cellpose Segmentation > Usage".
fn section<'t>(title: &'t str, page: &str) -> &'t str {
    let title = untitled_part(title);
    title
        .strip_prefix(page)
        .map(|rest| rest.trim_start_matches(" > "))
        .unwrap_or(if title == page { "" } else { title })
}

/// A heading's anchor on the website, as Starlight makes it: lower case,
/// only letters, digits, `-` and `_`, spaces as `-`.
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Budget, Reference};

    const MANUAL_TEXT: &str = "\
# AI Cellpose Segmentation
Source: /commands/ai-segmentation/cellpose/
Commands: CELLPOSE
Image: cmd-cellpose.svg

> Instance segmentation using a pretrained Cellpose-SAM model.

Runs Cellpose-SAM on the image.

## Getting a model
Download the Cellpose model file.

# Save a Project
Source: /guide/projects/

> Where projects are saved.

Press Ctrl+S to save the project file.
";

    fn request<'a>(prompt: &'a str, refs: &'a [Reference]) -> PipelineRequest<'a> {
        PipelineRequest {
            user_prompt: prompt,
            references: refs,
            project: None,
            examples: &[],
            history: &[],
            context: "",
            workspace: "",
            pictures: &[],
            modules: "",
            budget: Budget::UNLIMITED,
        }
    }

    fn refs() -> [Reference; 1] {
        [Reference {
            name: MANUAL,
            text: MANUAL_TEXT,
        }]
    }

    #[test]
    fn a_question_finds_its_page_with_address_and_figure() {
        let refs = refs();
        let found = find(
            &request("is there a command that runs cellpose?", &refs),
            10_000,
        );
        let first = &found.sources[0];
        assert_eq!(first.title, "AI Cellpose Segmentation");
        assert_eq!(
            first.description,
            "Instance segmentation using a pretrained Cellpose-SAM model."
        );
        assert!(
            first
                .url
                .starts_with("https://evanalyzer.org/commands/ai-segmentation/cellpose/"),
            "{}",
            first.url
        );
        assert_eq!(first.image, Some("cmd-cellpose.svg"));
        assert_eq!(first.commands, ["CELLPOSE"]);
        assert!(found.text.contains("=== [1] AI Cellpose Segmentation"));
        assert!(!found.sources.iter().any(|s| s.title == "Save a Project"));
    }

    #[test]
    fn a_section_found_links_to_its_heading() {
        let refs = refs();
        let found = find(&request("how do I get the model file?", &refs), 10_000);
        let source = &found.sources[0];
        assert_eq!(source.section, "Getting a model");
        assert!(
            source.url.ends_with("/cellpose/#getting-a-model"),
            "{}",
            source.url
        );
    }

    #[test]
    fn nothing_matching_finds_nothing_and_no_budget_sends_nothing() {
        let refs = refs();
        assert!(find(&request("hello", &refs), 10_000).sources.is_empty());
        let none = find(&request("save the project", &refs), 0);
        assert!(none.sources.is_empty() && none.text.is_empty());
    }

    #[test]
    fn a_command_s_page_is_found_by_its_type() {
        assert_eq!(
            command_page("CELLPOSE").as_deref(),
            Some("https://evanalyzer.org/commands/ai-segmentation/cellpose/")
        );
        assert_eq!(command_page("NO_SUCH_COMMAND"), None);
    }

    /// The library modules a question is about, best first; none for a
    /// question about something else.
    #[test]
    fn a_question_matches_the_modules_it_is_about() {
        let modules = [
            (
                "Nuclei Count",
                "Segments nuclei with StarDist and counts them.",
            ),
            ("Vessel Area", "Measures the area of blood vessels."),
            (
                "Spot Colocalization",
                "Finds spots in two channels and relates them.",
            ),
        ];
        assert_eq!(matching("how do I count nuclei?", &modules), vec![0]);
        assert_eq!(matching("colocalization of spots", &modules), vec![2]);
        assert!(matching("save the project", &modules).is_empty());
    }

    #[test]
    fn headings_become_starlight_anchors() {
        assert_eq!(slug("Getting a model"), "getting-a-model");
        assert_eq!(slug("`maxResize` (advanced)"), "maxresize-advanced");
        assert_eq!(
            slug("Where EVAnalyzer stores its data"),
            "where-evanalyzer-stores-its-data"
        );
    }

    #[test]
    fn synonyms_put_a_question_in_the_manual_s_terms() {
        assert!(expanded("count puncta").contains("spot"));
        assert!(expanded("segment cells").contains("segmentation"));
    }

    /// The real manual: a question about Cellpose finds its command page
    /// in what a 4,096-token model has room for.
    #[test]
    fn the_real_manual_finds_cellpose_in_a_small_budget() {
        let found = find(
            &request(
                "is there a command which can run cellpose",
                crate::references(),
            ),
            1_500,
        );
        assert!(!found.sources.is_empty());
        assert!(
            found
                .sources
                .iter()
                .any(|s| s.title == "AI Cellpose Segmentation"),
            "{:?}",
            found.sources.iter().map(|s| &s.title).collect::<Vec<_>>()
        );
        let cellpose = found
            .sources
            .iter()
            .find(|s| s.title == "AI Cellpose Segmentation")
            .unwrap();
        assert_eq!(cellpose.image, Some("cmd-cellpose.svg"));
        assert!(
            crate::figure("cmd-cellpose.svg")
                .is_some_and(|svg| svg.windows(4).any(|w| w == b"<svg"))
        );
    }

    /// Questions users ask and the pages that answer them: each finds one
    /// of its pages in the room an Ask gets with Claude
    /// ([`crate::prompt::ASK_EXCERPTS`]). Checked against stricter cuts:
    /// every one that sends fewer tokens drops sections of these pages, so
    /// the cut stays at [`excerpts::ASK_MIN_SCORE`].
    #[test]
    fn questions_find_the_pages_that_answer_them() {
        /// Questions users ask, each with the pages any one of which answers it.
        const QUESTIONS: &[(&str, &[&str])] = &[
            ("What is blur for?", &["Blur", "Gaussian Blur"]),
            ("what does the threshold command do", &["Threshold"]),
            (
                "is there a command that runs cellpose?",
                &["AI Cellpose Segmentation"],
            ),
            (
                "How can I separate touching cells?",
                &["Watershed", "Propagation"],
            ),
            (
                "how do I remove uneven background illumination",
                &["Rolling Ball", "Illumination Correction"],
            ),
            (
                "how do I measure colocalization of two channels",
                &[
                    "Measure Image & Object Colocalization",
                    "Colocalize Objects",
                    "Spot Colocalization",
                ],
            ),
            ("How do I count spots per cell?", &["Spot Count per Cell"]),
            ("how do I export results to excel", &["Exports"]),
            (
                "how do I track cells over time",
                &[
                    "Track LAP",
                    "Track Overlap",
                    "Track Kalman",
                    "Track Nearest Neighbor",
                ],
            ),
            (
                "what is an object class",
                &["Object Classes", "Classes & Objects"],
            ),
            (
                "Which image formats can EVAnalyzer open?",
                &["Image Formats"],
            ),
            (
                "how much RAM does my computer need",
                &["System Requirements"],
            ),
            (
                "keyboard shortcut to switch channels",
                &["Keyboard Shortcuts"],
            ),
            (
                "how do I write a python script",
                &["Your first script", "Scripting", "Language"],
            ),
            (
                "how do I set a breakpoint in a script",
                &["Breakpoints and debugging"],
            ),
            (
                "how to train a random forest pixel classifier",
                &[
                    "Training a Classifier",
                    "AI Pixel Classifier",
                    "Random Forest",
                ],
            ),
            (
                "how do I measure the area and circularity of objects",
                &["Measure Object Shape", "Objects & Metrics"],
            ),
            (
                "fill holes inside objects",
                &["Fill Object Holes", "Fill Holes"],
            ),
            (
                "how to get the distance of spots to the nucleus",
                &["Measure Object Distance To Parent", "Relate Objects"],
            ),
            (
                "how do I skeletonize neurons and measure branches",
                &[
                    "Skeletonize Objects",
                    "Measure Object Skeleton",
                    "Measure Filament Tree",
                    "Trace Filaments",
                ],
            ),
            ("separate H&E stain into channels", &["Color Deconvolution"]),
            (
                "can I run an analysis from the command line",
                &["Command Line Interface"],
            ),
            (
                "whole slide images: objects cut at tile borders",
                &["Cross-Tile Object Merging"],
            ),
            (
                "detect spots with a neural network",
                &["AI SpotNet Spot Detection", "SpotNet"],
            ),
            ("what does Voronoi do", &["Voronoi"]),
            (
                "how to enhance the contrast of a dark image",
                &["Enhance Contrast", "Intensity Transform"],
            ),
            (
                "how do I detect edges",
                &["Canny Edge Detection", "Sobel Edge Detection"],
            ),
            (
                "measure the texture of cells",
                &["Measure Image & Object Texture"],
            ),
            ("what is a module", &["Modules"]),
            ("find local maxima as seeds", &["Find Maxima"]),
            (
                "how does the AI assistant work and what is sent",
                &["AI Assistant"],
            ),
            (
                "control EVAnalyzer from another computer",
                &["Remote Control"],
            ),
            (
                "stardist or cellpose for nuclei?",
                &["AI Stardist Segmentation", "AI Cellpose Segmentation"],
            ),
            ("how do I classify objects by size", &["Classify Objects"]),
        ];
        let mut missed = Vec::new();
        for (question, pages) in QUESTIONS {
            let found = find(
                &request(question, crate::references()),
                crate::prompt::ASK_EXCERPTS,
            );
            if !found
                .sources
                .iter()
                .any(|s| pages.contains(&s.title.as_str()))
            {
                missed.push(format!(
                    "{question}: {:?}",
                    found.sources.iter().map(|s| &s.title).collect::<Vec<_>>()
                ));
            }
        }
        assert!(missed.is_empty(), "{missed:#?}");
    }
}
