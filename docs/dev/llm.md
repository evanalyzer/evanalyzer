# The AI assistant: how requests are built

How to use the assistant, its settings and its command line are in the
manual: [docs/manual/guide/ai-assistant.md](../manual/guide/ai-assistant.md).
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
- An Ask takes two requests. First the model chooses up to 5 commands
  its answer needs from the list of all, without excerpts (about 3,300
  tokens): it knows by what they do which fit, while a question rarely
  names them ("noise" never finds Rolling Ball by its words). Then the
  answer gets each chosen command's settings and the start of its guide
  sections, found by their heading (up to 2,000 tokens a command), the
  best first. Other chunks only if they score at least half of the best
  one, however large the budget: "Hello" gets no excerpts at all.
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
  message, so the model knows what exists even without its settings.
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
