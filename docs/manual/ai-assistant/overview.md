---
title: AI Assistant
description: Ask a large language model - Claude or a local one - to build a pipeline or to answer a question about EVAnalyzer and image processing.
---

The AI assistant panel asks a large language model - a chatbot such as
Claude, or an open model on your own server - to help you build pipelines
and to answer questions. It works next to the analysis: the models that
find and classify objects in a pipeline are described under
[AI Models](/ai-analysis/overview/).

The panel asks the model in two ways:

- **Build** - create a project's pipelines or change them, from a sentence
  such as "count DAPI nuclei and measure their GFP intensity". The model
  answers with a whole project file, which EVAnalyzer loads like a saved
  project; if it doesn't load, the problems go back to the model, up to
  three tries in all.
- **Ask** - a question about EVAnalyzer or image processing ("how do I
  separate touching nuclei?", "how do I save the project?"). EVAnalyzer
  first looks up the pages of this manual that match the question and
  shows them as links under "From the manual": the page and the section
  found. A click opens the page on the website. The
  model then answers from these pages and cites them as [1], [2]; nothing
  changes. The links also come without an AI connection.

  The commands the answer names are links: a command's name opens its
  details in the panel (the same as in **Add step**: description, RAM,
  what to cite, its manual page), where **Add to pipeline** adds it to
  the pipeline that is open. Under the answer, "Commands in this answer"
  lists them by category, with the number of the page about each and a
  **+** that adds one at once. A command is added
  at its defaults where the blue cursor is in the Pipeline sidebar (see
  [Where new steps go](/guide/pipelines/#where-new-steps-go)), and the cursor
  moves after it, so the next one goes after it. The chip next to
  "Commands in this answer" and in the details says where
  (_Nuclei · after 3 · Fill Holes_); its menu picks another pipeline or
  place. A bar above the prompt
  says where it went; **Undo** takes it out again (Ctrl+Z works too:
  every add is one undo step).

  While the model works, the answer's place under your question shows
  who answers, for how long, and what is done: the manual searched, how
  much the model got, how long it thinks (a model that thinks first,
  e.g. qwen3 or Claude) and how much it has written. The answer then
  types in right there as the model writes it; its command links come
  once it is complete. Stop ends the request at once - a local model
  stops writing too.

  The list comes at once with the pages, while the model still thinks:
  the commands of the pages found, and the modules of your module
  library (the templates folders) that match the question. The answer
  then sorts it: what it names or cites stays, of the rest only what you
  opened or added. The model is told your library's modules too, so it
  can recommend one; a module is added as one step, like in **Add step**.

![The AI assistant panel puts the request together - your question and the earlier chat, the matching parts of the manual and the command reference, the project, where you are and the pictures you add. A connection from Settings › AI assistant sends it to one model: the Claude API, an OpenAI-compatible cloud server (OpenAI, OpenRouter) or your own server (Ollama, llama.cpp, LM Studio, vLLM). The answer comes back to the panel: for Ask a text with sources and command links, for Build a project file that is checked and loaded](../assets/figures/ai-assistant-connection.svg)

With every request the model gets the parts of this manual and of the
command reference that match it. They are built into the program, so the
answers fit the version you use.

Ask and Build each choose their model in the chip next to the prompt. By
default no model is asked and nothing is sent anywhere: an Ask only
searches this manual on your computer ("Manual only") and Build is off.
Pick a model in the Ask tab's chip for answers by a model, and in the Build
tab's chip to build - each tab keeps its own: questions can go to a small,
cheap model (e.g. Claude Haiku) or stay with the manual while builds ask a
bigger one (e.g. Claude Opus). The chip's "Manual only" (Ask) or "Off"
(Build) goes back to no model.

Several connections can be set up side by side - e.g. Claude, a local
Ollama and ChatGPT; the chip lists their models. Each connection talks to
one of two kinds of provider:

| Provider | What | Key |
|---|---|---|
| `claude` | Anthropic's Claude API | needed |
| `openAiCompatible` | any server with OpenAI's chat completions API: a local one - llama.cpp (`llama-server`), Ollama, vLLM, LM Studio - or OpenAI | only if the server asks for one |

Models from Hugging Face run through one of the local servers. How to set
up an open model with Ollama - best on a GPU server you connect to - and
which model fits which GPU: [Open Models with Ollama](/ai-assistant/ollama/).

## Where you are

Every request tells the model where you work, so "add a blur here" lands
where you look:

- the pipeline shown in the Pipeline panel - or the module open in it -
  which Build changes unless you name another one;
- the step cursor: new steps go after the step it stands at, unless you
  say where;
- the script open in the script editor: its step and the line the cursor
  is on, and, when it has changes not applied yet, the script as it is in
  the editor - so Build changes what you see.

**What is sent** shows this as **Where you are**. It is not used to search
the manual.

When a Build's preview, its Apply or Discard, or Undo and Redo change the
step whose script is open, the editor follows: it shows the new script with
a note. Changes of yours not applied yet stay - the note says the step
changed meanwhile: Apply puts yours in its place, Cancel keeps the new one.
Apply always goes to the step the editor was opened for, also when steps
were added before it.

## Pictures of the image

A model sees your cells better than it can read about them: the size of
the nuclei, whether they touch, how noisy the background is. The camera
button next to the model chip adds a picture of the image to the next
question, in Build and in Ask:

1. Click the camera. The viewer dims; drag a rectangle over the part to
   show (its size in image pixels stands above it), or click **Whole
   view** for everything in view. Esc or **Cancel** leaves.
2. Tick **Objects** to draw the objects into the picture - for questions
   about a result ("why are these two nuclei one object?").
3. **Add to question** puts the picture over the prompt as a chip; the
   chip's tip shows what goes to the model, ✕ takes it out. Up to four
   pictures go with one question, e.g. one that looks right and one that
   doesn't ("Region 1 is fine, Region 2 is too bright").

The picture shows the image as the viewer does - the channels in their
colours and contrast - at most one picture pixel per image pixel and at
most 1024 pixels long. It goes along with what it can't show: where it
lies in the image, its size in pixels and µm, the pixel size, the
channels shown and the pixel type, so the model can turn "about 28 px
wide" into a filter radius. A picture is taken when it is added: zooming
or changing the contrast afterwards doesn't change it.

The pictures go only with the question they were added to; the chat keeps
their names, not the pictures. Nothing is saved in the project, and New
chat drops them. A 1024 x 1024 picture costs about 1,400 tokens with Claude.
A question sent earlier keeps its pictures as thumbnails, also when its
turn is folded (a picture mark with their count; open the turn to see
them).

Before the first picture goes to a server on another computer (Claude,
OpenRouter, ChatGPT), the panel asks: the pictures leave this computer, so
don't send patient or unpublished data unless your institution allows it.
**Don't ask again for this connection** remembers the answer. A model on
this computer (Ollama, llama.cpp) is never asked about, but it must be
one that reads pictures (e.g. `qwen2.5vl`, `gemma3`, `llama3.2-vision`);
a text-only model rejects the request or ignores the picture.

## What is sent

Before you press Send you can see everything the model gets. The list
with a magnifier next to the region button (or **Show what is sent** in the pictures
question) opens **What is sent** for the question you typed: each request
as it will go, split into its parts.

- **From EVAnalyzer** - the same for everyone and fixed by this version:
  the rules, the list of all commands, the task and the parts of the
  manual or of the file schemas that match your words.
- **From you** - your question, the current project (shortened: the first
  images of the list, no results), where you are (see
  [Where you are](#where-you-are)), the pictures with their facts, the
  earlier chat and, in Ask, the names of your library modules.

Click a part to read its text; **Raw request** shows the HTTP request as
the provider gets it. The API key goes in a header and is never shown,
and a picture's data is replaced by its size. The text can't be edited.
Your own parts have a switch: leave the pictures, the earlier chat, the
library modules or, in Ask, the project out of this question; the tokens
update. Your question always goes, and so does the project in Build (it is
what Build changes). **Send** sends the question as shown, without asking
about the pictures again; what you left out is for this question only.
**Copy all** and **Save as text…** give every part of every request, e.g.
for a methods section.

A Build that is too large for one request first lets the model pick its
commands (request 1), then builds with their settings (request 2). Request
2 can't be shown exactly before: its command settings depend on the
model's answer, so the dialog shows the ones your words match.

## How much the model reads

A model reads a limited number of tokens per request (its context):
Claude reads a lot, a small local model 4,000 to 32,000. The setting
`contextSize` tells EVAnalyzer how much it may send; the bigger it is, the
more of the manual the model gets and the better it answers harder
questions. Building pipelines needs about 32k.

Of `contextSize`, a part is kept free for the answer (see `maxTokens` under
[Settings](#settings)); the request gets the rest. A Build sends the
settings of every command when they and 16,000 tokens of the guide fit in
it, in one request; otherwise the model first chooses the commands it
needs, and a second request brings only their settings. The same rule
holds for Claude and every server. With Claude that takes `contextSize`
200,000; at 128,000 a Build is two requests.

The chat so far goes along, so a follow-up ("and its settings?") is
understood - but only its last three turns (`earlierTurns`), and fewer
when they'd take more than a quarter of the request. A chat never started
anew thus doesn't get dearer, and doesn't push the manual out. When older
turns stop going, the chat says so once; **New chat** starts afresh.

In one request the settings of every command come first and are the same
text for every Build, so the provider keeps them in its cache: within five
minutes of a Build, the next one pays a small part of the price for them.
Claude charges more for the first, which writes them into the cache.

A local server must be started with at least `contextSize`, else it cuts
the request without saying so. Ollama, for example, reads only 4,096 tokens
unless told otherwise: `OLLAMA_CONTEXT_LENGTH=16384 ollama serve`, or the
Context length setting of the Ollama app; llama.cpp: `llama-server -c
16384`. When the server read much less than was sent, the panel shows a red
warning under the answer ("The server read only 2.0k of about 10.9k
tokens"): raise the server's context length, or lower `contextSize` to what
the server reads. See [Open Models with Ollama](/ai-assistant/ollama/#on-a-gpu-server)
for a server set up for it.

## Settings

In `settings.json` in the user folder (see [Where EVAnalyzer stores its data](/guide/settings/#where-evanalyzer-stores-its-data)), section `llm`. A
field left out has the default shown:

```json
"llm": {
  "ask": "manual",
  "earlierTurns": 3,
  "connections": [
    {
      "id": "claude",
      "name": "Claude",
      "provider": "claude",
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

Settings › AI assistant lists them: a row opens its fields
in place, "Add connection" offers Claude, Ollama, llama.cpp, LM Studio,
vLLM, OpenAI, OpenRouter or any other server.

- `ask` - what an Ask asks, the Ask tab's chip: `"manual"` (the default)
  searches this manual only, nothing is sent; or a model, e.g.
  `{ "connection": "claude", "model": "claude-haiku-5-5", "effort": "low" }`.
  `connection` is a connection's `id`; `model` and `effort` (how hard
  Claude thinks: `low`, `medium`, `high`, `xhigh`, `max`) may be left out -
  Claude then asks Opus 5.5 at `high`, a server its own `model` (a `model`
  named here replaces it, e.g. another model of the same Ollama). A
  connection removed means `"manual"`.
- `build` - what a Build asks, the Build tab's chip, the same fields, e.g.
  `{ "connection": "claude", "model": "claude-opus-5-5", "effort": "high" }`;
  left out (the default), or its connection removed, Build is off.
  Settings › AI assistant marks each connection with the tasks that ask
  it. The command line's `llm ask` and `llm build` use
  these too, unless `--connection` names another.
- `earlierTurns` - the most earlier turns of the chat sent with a request
  (default 3, `0`: none); fewer when they'd take more than a quarter of it
  (see [How much the model reads](#how-much-the-model-reads)).
- `id` - fixed once made; the key and the choices follow it. `name` - shown in
  the chip and the settings, may be changed; unique.
- `provider` - `claude` or `openAiCompatible`; the other fields are that
  provider's.
- `refusalFallback` - when Claude's safety check declines a request, the API
  runs it again on another model. Never for a model without it (Haiku),
  whatever is set here.
- `baseUrl` of a local server, up to and with `/v1`: Ollama
  `http://localhost:11434/v1`, llama.cpp `http://localhost:8080/v1`.
- `jsonMode` - asks the server for JSON only when building a project
  (and choosing its commands), which keeps small models from writing
  text around it (never for an Ask's answer, which is text). Turn it off for a server that rejects it.
- `contextSize` - the tokens of one request, prompt and answer (see [How much the model reads](#how-much-the-model-reads)). For Claude a cost limit; for a local server its context
  window: start the server with at least this much, else it cuts the
  request off without saying so. Ollama: `OLLAMA_CONTEXT_LENGTH=16384
  ollama serve`; llama.cpp: `llama-server -c 16384`.
- `maxTokens` - the most tokens of one answer, thinking included. The same
  rule for every connection: set, that much of `contextSize` (at most half)
  is kept for the answer; left out, a third is kept, and the server's limit
  applies (Claude is asked for 64,000).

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
evanalyzer cli llm list                    # connections, which have a key, what Ask and Build ask
evanalyzer cli llm models --connection ollama   # the models a server offers (default: the one Build asks, else Ask's)
evanalyzer cli llm models --connection ollama --url https://openrouter.ai/api/v1

# a new project
evanalyzer cli llm build --prompt "count DAPI nuclei" --out nuclei.evaproj

# change a project: steps and pipelines may be added, removed or replaced
evanalyzer cli llm build --project in.evaproj --prompt "..." --out out.evaproj

# a question, with or without a project to look at
evanalyzer cli llm ask --project in.evaproj --prompt "why are touching nuclei counted as one?"
```

Options of `build` and `ask`:

- `--connection <id or name>` - another connection than the one the task asks (needed while Ask is "manual" or Build off).
- `--model <id>` - another model than the saved one.
- `--example <project>` - an example project shown to the model; its
  description is the example's prompt. Can be given several times.
- `--context "<text>"` - more to know, e.g. the pixel size.
- `--print-prompt` - prints what would be sent instead of sending it, with
  its size; nothing is asked and no key is needed. A Build in two
  requests shows both, the second without the commands the model would
  choose; an Ask also lists the manual's pages it would be answered
  from.

The input project is never changed and `--out` is never overwritten.
Check the result with `evanalyzer cli project validate <out>`.

With `--remote`, projects are read from and written to the server, but the
model is asked from this computer, with the settings and keys of this
computer's user folder.
