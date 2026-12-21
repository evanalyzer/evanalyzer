---
title: Open Models with Ollama
description: Run the AI assistant on an open model with Ollama - on a GPU server you connect to, or on your own computer - and which model fits which GPU.
---

The [AI assistant](/ai-assistant/overview/) can ask an open model instead of
Claude: free of charge, and the questions never leave your institute.
[Ollama](https://ollama.com) runs such models and speaks the API EVAnalyzer
talks to, on Windows, macOS and Linux.

An open model needs a graphics card (GPU) with enough memory for the model
and the text it reads. A laptop or an office PC has too little for a model
that builds pipelines well: it answers slowly, cuts long requests and makes
more mistakes. So the recommended setup is **Ollama on a GPU server** -
a workstation of your group, the institute's GPU cluster or a rented cloud
GPU - and EVAnalyzer on your computer connecting to it. Your images,
pipelines and analyses stay on your computer; only the request goes to the
server.

![EVAnalyzer on your computer sends the AI assistant's requests to localhost:11434; an SSH tunnel carries them encrypted to the GPU server, where Ollama listens on 127.0.0.1:11434 and runs the model in the GPU's memory](../assets/figures/ai-ollama-server.svg)

## Which model

What a model needs depends on what you ask it:

- **Ask** - a question about EVAnalyzer or image processing. A small model
  does, with a context of 16k tokens.
- **Build** - a whole pipeline as a project file. It needs 32k tokens or
  more, and a model that writes long, exact JSON. Small models often
  forget settings or invent them; here a big model makes the difference.
- **Pictures** - a picture of the image with the question (see
  [Pictures of the image](/ai-assistant/overview/#pictures-of-the-image)).
  Only a model that reads pictures can use them.

Starting points by graphics memory (Ollama's library, December 2026).
**Pictures** says whether the model reads pictures (multimodal, marked
*vision* in Ollama's library):

| GPU memory | Model | Pictures | Good for |
|---|---|---|---|
| 8 GB (laptop) | `qwen3:8b` (the default) | no | Ask, 16k context. Build only for simple pipelines |
| 8 GB (laptop) | `qwen3.5:9b` | yes | Ask with pictures, 16k context |
| 16 GB | `gpt-oss:20b` | no | Ask and Build, 32k context |
| 16 GB | `gemma4:12b` | yes | Ask with pictures, 32k context. Build only for simple pipelines |
| 24 GB | `qwen3.6:27b` | yes | Ask, Build and pictures, 32k context |
| 24 GB | `gemma4:31b` | yes | Ask, Build and pictures, 32k context |
| 48 GB | `qwen3.6:35b` | yes | Ask, Build and pictures, 64k context |
| 80 GB | `gpt-oss:120b` | no | the best builds, 64k context - add a second connection with `qwen3.6:27b` or `gemma4:31b` for pictures |

![Download sizes: qwen3:8b 5.2 GB, qwen3.5:9b 6.6 GB, gemma4:12b 7.7 GB, gpt-oss:20b 14 GB, qwen3.6:27b 18 GB, gemma4:31b 19 GB, qwen3.6:35b 23 GB, gpt-oss:120b 65 GB, against GPU memories of 8, 16, 24, 48 and 80 GB](../assets/figures/ai-ollama-model-sizes.svg)

The model must fit into the GPU's memory together with its context - a 32k
context takes about 1 to 5 GB more, depending on the model. If it doesn't
fit, Ollama runs part of it on the CPU, which is many times slower.
`ollama ps` on the server shows it: `100% GPU` is right.

New models come out every few months. Any model of the
[Ollama library](https://ollama.com/library) works; prefer one marked
*tools* and *thinking* (it writes the project file more reliably) and, for
pictures, *vision*. Try a new one with a few of your own questions before
you rely on it.

## On a GPU server

The steps for a Linux server; you need an account on it that may install
software, or someone who does it for you.

**1. Install Ollama** on the server:

```sh
curl -fsSL https://ollama.com/install.sh | sh
```

It runs as the service `ollama` and listens only on the server itself
(`127.0.0.1:11434`) - no one else can reach it yet.

**2. Give it a large enough context.** Ollama reads only 4k tokens by
default when the GPU has less than 24 GB, and cuts everything beyond that
without telling anyone. Set the context for the service:

```sh
sudo systemctl edit ollama.service
```

and add:

```ini
[Service]
Environment="OLLAMA_CONTEXT_LENGTH=32768"
Environment="OLLAMA_FLASH_ATTENTION=1"
Environment="OLLAMA_KV_CACHE_TYPE=q8_0"
```

`OLLAMA_KV_CACHE_TYPE=q8_0` halves the memory the context takes (it needs
flash attention). Use `65536` for a 64k context. Then restart it:

```sh
sudo systemctl daemon-reload
sudo systemctl restart ollama
```

**3. Download the model** and check that it runs on the GPU with the full
context:

```sh
ollama pull qwen3.6:27b
ollama run qwen3.6:27b "Hello"
ollama ps        # CONTEXT 32768, PROCESSOR 100% GPU
```

**4. Connect your computer** through an SSH tunnel. On your computer -
Linux, macOS, or Windows in PowerShell:

```sh
ssh -N -L 11434:localhost:11434 you@gpu-server
```

While this runs, `localhost:11434` on your computer is the server's Ollama,
encrypted and only for you. Leave the window open while you work. If an
Ollama runs on your computer too, it already has port 11434: take another
one, `-L 11435:localhost:11434`, and the address
`http://localhost:11435/v1` below.

**5. Add the connection in EVAnalyzer.** **EVA › Settings… › AI assistant ›
Add connection › Ollama**:

![Settings › AI assistant: the connections Claude and Ollama, and the Add connection menu with Claude, Ollama, llama.cpp, LM Studio, vLLM, OpenAI, OpenRouter and Other server](../assets/screenshots/screenshot-ai-add-connection.webp)

Give it a name ("GPU server"), keep the address `http://localhost:11434/v1`,
pick the model under **Models** - the list comes from the server, so an
empty list means the tunnel or Ollama isn't running - and set **Context
size** to what you set on the server. **Apply**.

![The connection "GPU server" opened: its name, the server address http://localhost:11434/v1, the model qwen3:8b with the Models list of the server open (gemma4:latest, qwen3:8b), Context size 32k, JSON only on](../assets/screenshots/screenshot-ai-connection.webp)

**6. Choose it in the AI panel.** The chip under the prompt lists the
models of all connections; Ask and Build each keep their own. Ask with a
small model and Build with the big one: add a second connection with the
same address and the other model.

![The AI panel's model chip open: Claude's Opus 5.5, Sonnet 5.5 and Haiku 5.5, the GPU server's qwen3:8b ticked, Manual only and AI settings…](../assets/screenshots/screenshot-ai-model-chip.webp)

### Without a tunnel

Ollama can also listen on the network (`OLLAMA_HOST=0.0.0.0:11434` in the
service, as in step 2) and EVAnalyzer connect to
`http://gpu-server:11434/v1`. Ollama has no login: everyone who reaches the
port can use the GPU. Do this only inside a network you trust or a VPN,
never open to the internet. When a reverse proxy in front of it asks for a
key, put the key into the connection's **API key**; EVAnalyzer sends it as
`Authorization: Bearer`.

### Several people, one server

Ollama answers one request at a time per model and queues the others.
`OLLAMA_NUM_PARALLEL=2` answers two at once, but each takes its own
context: twice the memory. Unless the GPU has room to spare, keep one and
let the queue do its work.

## On your own computer

Without a server, Ollama runs on your computer: the installer is on
[ollama.com](https://ollama.com/download). The connection **Ollama** is
already set up in EVAnalyzer, with `qwen3:8b`; download it once:

```sh
ollama pull qwen3:8b
```

Then raise the context: in the Ollama app's settings, **Context length**
to 16k or 32k; or, started by hand, `OLLAMA_CONTEXT_LENGTH=16384 ollama
serve`. With the 4k default, the panel shows a red warning under the
answer:

![An Ask answered by qwen3:8b on an 8 GB laptop GPU: the answer, then "1 request · 2.0k in · 540 out · 39.0 s" and the red warning "The server read only 2.0k of about 6.2k tokens: it cut the request…"](../assets/screenshots/screenshot-ai-context-warning.webp)

Here a laptop GPU with 8 GB read only a third of the request, so the model
missed most of the manual pages it was sent, and it took 39 seconds. That is
fine to try the assistant, and for questions. For pipelines, use a server.

Without a GPU, Ollama runs on the CPU: it works, but an answer takes
minutes.

Ollama keeps the model in the GPU's memory for 5 minutes after each
answer. An analysis with AI models (Cellpose-SAM, StarDist, U-Net) on the
same GPU then has less memory and gets slower, and so does Ollama. Stop the
model before a large analysis (`ollama stop qwen3:8b`), or keep EVAnalyzer's
AI models on the CPU with the setting **AI models only on the CPU**
([Settings](/guide/settings/#viewport)).

## When the answers are poor

- **A red warning "The server read only …"** - the server's context is
  smaller than the connection's **Context size**: raise it on the server
  (step 2), or lower the connection's to match.
- **Very slow** - `ollama ps` shows part of the model on the CPU: take a
  smaller model or a smaller context.
- **Build fails three times** - the model can't write the project: take a
  bigger one; check that **JSON only** is on.
- **Empty Models list** - the server isn't reachable: is the tunnel
  running, is Ollama running (`ollama ps` on the server)?
- **Pictures are ignored** - the model doesn't read pictures; take one
  marked *vision*.

**What is sent** (the list with a magnifier next to the prompt) shows how
large a request is before it goes; see
[How much the model reads](/ai-assistant/overview/#how-much-the-model-reads).
