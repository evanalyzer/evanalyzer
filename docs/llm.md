# The AI assistant

EVAnalyzer can ask a large language model in two ways:

- **Build** - create a project's pipelines or change them, from a sentence
  such as "count DAPI nuclei and measure their GFP intensity". The model
  answers with a whole project file, which EVAnalyzer loads like a saved
  project; if it doesn't load, the problems go back to the model, up to
  three tries in all.
- **Ask** - a question about EVAnalyzer or image processing ("how do I
  separate touching nuclei?"). The model answers in text; nothing changes.

Both send the current project, your request and what this version of
EVAnalyzer documents, from `docs/reference`, built into the program:

| File | What |
|---|---|
| `llms-full.txt` | the user guide (once it is in the folder) |
| `project.schema.json` | the project file format, every command and setting described |
| `ai_learning.schema.json` | the AI training settings |
| `script_reference.md` | the script engine |

The list is in `crates/llm/build.rs`.

Two kinds of provider can be used:

| Provider | What | Key |
|---|---|---|
| `claude` | Anthropic's Claude API | needed |
| `openAiCompatible` | any server with OpenAI's chat completions API: a local one - llama.cpp (`llama-server`), Ollama, vLLM, LM Studio - or OpenAI | only if the server asks for one |

Models from Hugging Face run through one of the local servers.

The request is large: the reference alone is about 110,000 tokens without
the user guide. Claude reads it from its prompt cache after the first
request (Build and Ask share it), so later requests cost a tenth for it.
A local model needs a context window that large.

## Settings

In `settings.json` in the user folder (see the README), section `llm`. A
field left out has the default shown:

```json
"llm": {
  "active": "claude",
  "claude": {
    "model": "claude-opus-5-5",
    "effort": "high",
    "maxTokens": 64000,
    "baseUrl": "https://api.anthropic.com",
    "refusalFallback": true,
    "timeoutSecs": 1200
  },
  "openAiCompatible": {
    "baseUrl": "http://localhost:11434/v1",
    "model": "qwen3:8b",
    "jsonMode": true,
    "timeoutSecs": 3600
  }
}
```

- `active` - the provider used when none is named: `claude` or
  `openAiCompatible`.
- `effort` - how hard Claude thinks: `low`, `medium`, `high`, `xhigh`, `max`.
- `refusalFallback` - when Claude's safety check declines a request, the API
  runs it again on another model. Turn it off for models that don't support
  it (e.g. Haiku).
- `baseUrl` of a local server, up to and with `/v1`: Ollama
  `http://localhost:11434/v1`, llama.cpp `http://localhost:8080/v1`.
- `jsonMode` - asks the server for JSON only, which keeps small models from
  writing text around the project. Turn it off for a server that rejects it.
- `maxTokens` (local) - left out, the server's limit applies.

## API keys

Keys are not in `settings.json` - that file gets copied to other computers
and attached to bug reports. They are in a file of their own in the user
folder, `llm_keys.json`, which only your account can read (on Linux and
macOS its permissions are set to 0600). It is read only when a request is
sent. Don't copy it to another computer; set the key there again.

Set a key from the command line. It is read from the input, not given as an
argument, so it doesn't stay in the shell history:

```sh
evanalyzer cli llm set-key claude          # paste the key, press Enter
evanalyzer cli llm set-key claude --remove
```

## Command line

```sh
evanalyzer cli llm list                    # providers, models, which have a key

# a new project
evanalyzer cli llm build --prompt "count DAPI nuclei" --out nuclei.evaproj

# change a project: steps and pipelines may be added, removed or replaced
evanalyzer cli llm build --project in.evaproj --prompt "..." --out out.evaproj

# a question, with or without a project to look at
evanalyzer cli llm ask --project in.evaproj --prompt "why are touching nuclei counted as one?"
```

Options of `build` and `ask`:

- `--backend claude|openAiCompatible` - another provider than the active one.
- `--model <id>` - another model than the saved one.
- `--example <project>` - an example project shown to the model; its
  description is the example's prompt. Can be given several times.
- `--context "<text>"` - more to know, e.g. the pixel size.
- `--print-prompt` - prints what would be sent instead of sending it, with
  its size; nothing is asked and no key is needed.

The input project is never changed and `--out` is never overwritten.
Check the result with `evanalyzer cli project validate <out>`.

With `--remote`, projects are read from and written to the server, but the
model is asked from this computer, with the settings and keys of this
computer's user folder.
