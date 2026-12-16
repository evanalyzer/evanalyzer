# The AI assistant

EVAnalyzer can ask a large language model in two ways:

- **Build** - create a project's pipelines or change them, from a sentence
  such as "count DAPI nuclei and measure their GFP intensity". The model
  answers with a whole project file, which EVAnalyzer loads like a saved
  project; if it doesn't load, the problems go back to the model, up to
  three tries in all.
- **Ask** - a question about EVAnalyzer or image processing ("how do I
  separate touching nuclei?"). The model answers in text; nothing changes.

Both send the current project, your request and the parts of what this
version of EVAnalyzer documents that match the request, from
`docs/reference`, built into the program:

| File | What |
|---|---|
| `llms-full.txt` | the user guide (once it is in the folder) |
| `project.schema.json` | the project file format, every command and setting described |
| `ai_learning.schema.json` | the AI training settings |
| `script_reference.md` | the script engine |

The list is in `crates/llm/build.rs`.

Several connections can be set up side by side - e.g. Claude, a local
Ollama and ChatGPT - and the one in use switched in the AI assistant's
model chip. Each connection talks to one of two kinds of provider:

| Provider | What | Key |
|---|---|---|
| `claude` | Anthropic's Claude API | needed |
| `openAiCompatible` | any server with OpenAI's chat completions API: a local one - llama.cpp (`llama-server`), Ollama, vLLM, LM Studio - or OpenAI | only if the server asks for one |

Models from Hugging Face run through one of the local servers.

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

## Settings

In `settings.json` in the user folder (see the README), section `llm`. A
field left out has the default shown:

```json
"llm": {
  "active": "claude",
  "connections": [
    {
      "id": "claude",
      "name": "Claude",
      "provider": "claude",
      "model": "claude-opus-5-5",
      "effort": "high",
      "maxTokens": 64000,
      "baseUrl": "https://api.anthropic.com",
      "refusalFallback": true,
      "timeoutSecs": 1200,
      "contextSize": 128000
    },
    {
      "id": "ollama",
      "name": "Ollama",
      "provider": "openAiCompatible",
      "baseUrl": "http://localhost:11434/v1",
      "model": "qwen3:8b",
      "jsonMode": true,
      "timeoutSecs": 3600,
      "contextSize": 16384
    }
  ]
}
```

Settings › AI assistant › Connections lists them: a row opens its fields
in place, "Add connection" offers Claude, Ollama, llama.cpp, LM Studio,
vLLM, OpenAI, OpenRouter or any other server.

- `active` - the `id` of the connection used when none is named; one that
  isn't there means the first.
- `id` - fixed once made; the key and `active` follow it. `name` - shown in
  the chip and the settings, may be changed; unique.
- `provider` - `claude` or `openAiCompatible`; the other fields are that
  provider's.
- `effort` - how hard Claude thinks: `low`, `medium`, `high`, `xhigh`, `max`.
- `refusalFallback` - when Claude's safety check declines a request, the API
  runs it again on another model. Turn it off for models that don't support
  it (e.g. Haiku).
- `baseUrl` of a local server, up to and with `/v1`: Ollama
  `http://localhost:11434/v1`, llama.cpp `http://localhost:8080/v1`.
- `jsonMode` - asks the server for JSON only when building a project or
  choosing the commands of an Ask, which keeps small models from writing
  text around it (never for an Ask's answer, which is text). Turn it off for a server that rejects it.
- `contextSize` - the tokens of one request, prompt and answer (see "What
  the model gets"). For Claude a cost limit; for a local server its context
  window: start the server with at least this much, else it cuts the
  request off without saying so. Ollama: `OLLAMA_CONTEXT_LENGTH=16384
  ollama serve`; llama.cpp: `llama-server -c 16384`.
- `maxTokens` (local) - left out, the server's limit applies.

## API keys

Keys are not in `settings.json` - that file gets copied to other computers
and attached to bug reports. They are in a file of their own in the user
folder, `llm_keys.json` (by connection id), which only your account can read (on Linux and
macOS its permissions are set to 0600). It is read only when a request is
sent. Don't copy it to another computer; set the key there again.

Set a key from the command line. It is read from the input, not given as an
argument, so it doesn't stay in the shell history:

```sh
evanalyzer cli llm set-key claude          # a connection's id or name; paste the key, press Enter
evanalyzer cli llm set-key ChatGPT
evanalyzer cli llm set-key claude --remove
```

## Command line

```sh
evanalyzer cli llm list                    # connections, their models, which have a key
evanalyzer cli llm models --connection ollama   # the models a server offers (default: the one in use)
evanalyzer cli llm models --connection ollama --url https://openrouter.ai/api/v1

# a new project
evanalyzer cli llm build --prompt "count DAPI nuclei" --out nuclei.evaproj

# change a project: steps and pipelines may be added, removed or replaced
evanalyzer cli llm build --project in.evaproj --prompt "..." --out out.evaproj

# a question, with or without a project to look at
evanalyzer cli llm ask --project in.evaproj --prompt "why are touching nuclei counted as one?"
```

Options of `build` and `ask`:

- `--connection <id or name>` - another connection than the one in use.
- `--model <id>` - another model than the saved one.
- `--example <project>` - an example project shown to the model; its
  description is the example's prompt. Can be given several times.
- `--context "<text>"` - more to know, e.g. the pixel size.
- `--print-prompt` - prints what would be sent instead of sending it, with
  its size; nothing is asked and no key is needed. A Build or Ask in two
  requests shows both; the second without the commands the model would
  choose.

The input project is never changed and `--out` is never overwritten.
Check the result with `evanalyzer cli project validate <out>`.

With `--remote`, projects are read from and written to the server, but the
model is asked from this computer, with the settings and keys of this
computer's user folder.
