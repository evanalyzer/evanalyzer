# The AI assistant: how requests are built

How to use the assistant, its settings and its command line are in the
manual: [docs/manual/ai-assistant/overview.md](../manual/ai-assistant/overview.md).
This file is about what the model is sent.

Build and Ask send the current project, your request and the parts of what this
version of EVAnalyzer documents that match the request, from
`docs/reference`, built into the program:

| File | What |
|---|---|
| `llms-full.txt` | the manual: every page of `docs/manual` with its web address, commands and figure, written by the build |
| `project.schema.json` | the project file format, every command and setting described |
| `ai_learning.schema.json` | the AI training settings |
| `script_reference.md` | the script engine |

The list is in `crates/llm/build.rs`.

## What the model gets

The whole reference is about 500,000 tokens: more than any model reads at
once, and a small local model reads 8,000 to 32,000. So each request gets
excerpts (`crates/llm/src/excerpts.rs`):

- The reference is cut into chunks: the texts at their headings (long
  sections again at paragraphs), the schemas into the file layout, one
  chunk per command and one per other top-level field, each with the
  definitions it uses.
- The chunks are ranked by the words of the request and the user's two
  prompts before it (BM25), and the best are taken until the budget is
  full.
- An Ask takes one request (`crates/llm/src/help.rs`). The manual's
  sections are ranked by the question and the user's two questions
  before it, with a few words put in the manual's terms ("puncta" →
  spot); the script reference only for a question about scripts. The
  best sections scoring at least half of the best one go along, from at
  most 5 pages and up to 12,000 tokens, each under "=== [n] Page >
  Section ===". The pages come back as sources (title, section,
  description, address on the website, command figure): the panel shows
  them as cards before the answer, also without a model, and the model
  cites them as [n]. The list of all commands only goes with a budget
  from 32,000 tokens on; the project is left out where it would take
  more than a third of the budget.
- The commands an Ask's answer names by their exact name (whole words,
  not in code), then those of the pages it cites (a source's `commands`,
  the page's `Commands:` line), become links in the answer and rows under
  it, with the number of the page about each
  (`gui/src/editor/ai_assistant_controller.rs`). Their "+" goes through
  `PipelinesPanelState.add-command`, the Add step dialog's insert:
  at the shown steps' insertion cursor (`insert-after`, kept per
  pipeline by `pipelines_controller/insert_cursor.rs`), one undo step; Undo removes that step by id
  (`remove-added-step`).
- The module library (`CommandPickerState.library-modules`, picker ids
  from `LIBRARY_MODULE_PICKER_ID_BASE`) takes part too: an Ask's request
  lists the modules (`PipelineRequest::modules`, at most 40, name and
  short description; not searched, not sent with a Build), the first list
  gets those `help::matching` ranks for the question (BM25 like the
  manual), and their names in the answer become links and rows (last,
  under "Module").
- A Build always gets the file layout and the commands the project uses.
  If the budget holds every command's settings (about 75,000 tokens: Claude
  with `contextSize` 200,000), it gets all of them in one request. Else it
  takes two requests: first the model chooses the commands it needs from
  the list of all, helped by up to 16,000 tokens of the guide sections that
  match the request; then the Build gets the settings of those commands
  first. What is left is filled with
  commands up to 60 %: those the best matching guide sections name ("count
  nuclei" never says Threshold, the guide's nucleus workflow does), then
  the best ranked ones.
- Every command is listed by name with its first sentence in the system
  message (for an Ask only from 32,000 tokens on), so the model knows
  what exists even without its settings.
  That message is the same for every request, so Claude reads it from its
  prompt cache.

The budget is `contextSize`, the tokens of one request with the answer.
Kept for the answer: `maxTokens`, at most half; for a local server without
`maxTokens` a third. The excerpts get what the rules, the conversation,
the project and the answer leave.

A bigger model with a bigger `contextSize` gets more of the reference and
answers harder questions: no code change, only the settings. Building
pipelines needs about 32k: a command's settings are 500 to 3,000 tokens,
and the answer is a whole project. `--print-prompt` shows what a request
would get.

## How the answer comes back

Every request is streamed, with every provider: Claude (`stream: true`,
Messages API events) and the OpenAI-compatible servers (`stream: true`,
`stream_options.include_usage`, the tokens in the last chunk). The
backends tell each piece as a `Delta` (`crates/llm/src/lib.rs`):
`Thinking` (Claude's thinking blocks; `reasoning` from Ollama and
OpenRouter, `reasoning_content` from llama.cpp and vLLM, or a `<think>`
block at the start of the text, which is never part of the answer) and
`Text`. A server that answers in one piece anyway is read as a whole
answer.

- `complete_streamed`, `answer_streamed` and `build_streamed` take the
  callback; `complete`, `answer` and `build` are the same without one.
  The callback returning `false` stops the request (`LlmError::Stopped`)
  and closes the connection, so a local server stops writing.
- The panel's waiting slot (`waiting-*` in `AiAssistantState`) shows the
  phases: reading, thinking (seconds), writing (tokens). An Ask's text
  types into it; a Build's JSON is not shown. The worker tells the panel
  each new phase at once and the text at most every 100 ms
  (`Streaming` in `gui/src/editor/ai_assistant_controller.rs`); the
  finished answer then replaces the slot, with its command links.
