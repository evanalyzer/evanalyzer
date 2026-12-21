---
title: Settings
description: Project settings, the viewer settings for this computer, and the trusted scripts.
---

Open **EVA › Settings…** to change the settings of the open project and of EVAnalyzer on this computer. They open as a sheet on the right; the image and the panels stay usable beside it. The settings are grouped under **THIS PROJECT** and **THIS COMPUTER** (**THE SERVER** when you work on a [server](/remote/remote-control/)). Each section opens and closes by its head. Use **Search settings** at the top to find a setting by name, e.g. _"plate"_, _"merge"_ or _"memory"_.

**Project settings are saved with the project; the settings under This computer on this computer.** **Apply** saves the changes, **Cancel** discards them, and **Reset to defaults** sets the shown section back to its defaults.

![The settings sheet on the right: the search on top, Project › General open, Plate & grouping and Objects folded, This computer with Viewport and Trusted scripts below](../assets/screenshots/screenshot-project-settings.webp)

## Project

### General

| Setting          | Description                     |
| ---------------- | ------------------------------- |
| **Project name** | Name of the project.            |
| **Author**       | Who created the project.        |
| **Organization** | University, institute, company. |

### Plate & grouping

How images are grouped - into the wells of a plate, or any groups by name - and how the plate and the wells are laid out: **Grouping**, **Regex**, **Plate size**, **Well size** (**Rows** / **Columns**) and **Images in well**. These are the same settings as in the [Results' Plate view](/guide/results/#grouping-images-into-wells) and, for the grouping, in the Images panel's [List settings](/guide/images/#grouping); see there for what they mean.

### Objects

The settings of [cross-tile object merging](/fundamentals/cross-tile-merging/#settings) - **Merge objects across tiles**, **Exclude classes**, **Connectivity** and **Max fragments per group** - and what the results keep of the objects:

| Setting | Description |
| --- | --- |
| **Keep object outlines in the results** <span class="evx-new">NEW</span> | On (the default): the results store each object's mask, so the [split view](/guide/results/#split-with-the-image) draws its real outline. Off: a smaller results file; the split view draws the objects as ellipses. |

## This computer

### Viewport

How the image viewer works on this computer: its memory - which matters most for large and whole slide images; the defaults suit most computers - and how images and objects open.

| Setting                                  | Description                                                                                                                                                                                               |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Keep earlier high-resolution renders** | Panning back or zooming shows the sharp earlier renders instead of the blurry overview - most useful for whole slide images. Off: only the current render and one overview are kept (least RAM).          |
| **Memory for earlier renders**           | In MB. The graphics card holds about as much again.                                                                                                                                                       |
| **Object overlay margin**                | In pixels: how far objects are drawn past the visible area, so panning doesn't uncover an empty border. 0 uses the least RAM; objects at a newly uncovered edge then appear once you stop moving.         |
| **Size caches automatically**            | Sizes the tile and overview caches from this computer's RAM. Off: use the sizes below.                                                                                                                    |
| **Tile cache**                           | In MB: image tiles kept after reading, so panning back or returning to an image doesn't read them from disk again.                                                                                        |
| **Overview cache**                       | In MB: whole-image overviews kept, so switching between images shows them at once.                                                                                                                        |
| **Preview tiles**                        | At most this many tiles in a preview - zoomed out further, zoom in first. **Auto**: one per 4 GB of RAM of the computer running it.                                                                         |
| **Breakpoint tiles**                     | The visible tiles nearest the middle show their [breakpoint image](/guide/pipelines/#breakpoints) - each up to ~190 MB RAM while a breakpoint is set (freed when it is cleared or an analysis starts). **Auto**: as this computer's RAM allows. |
| **Undo history**                         | RAM the undo steps may use, in MB - the oldest steps go first, but the last 10 always stay. **Auto** (default): what this computer can spare next to an analysis on all its cores. |
| **Draw in software**                     | On (the default for a new installation): the window is drawn without the graphics card - less RAM, a fast start and no graphics driver involved; works in virtual machines and over remote desktop. Off: drawn by the graphics card (Direct3D 12 on Windows, Metal on macOS, Vulkan on Linux), less CPU while panning large images. Takes effect after a restart. When the graphics card turns out to be emulated on the CPU, the status bar says **Slow drawing**; its popover turns **Draw in software** on for the next start. |
| **Most CPU cores**                       | For the analysis, AI models and everything else - fewer keep this computer usable during a long analysis. **Auto**: all of them. Takes effect after a restart; `--max-threads` on the [command line](/cli/cli/#global-options) wins. |
| **Most RAM**                             | In MB (512 or more): caches, threads and the results database are sized as if this computer had no more - not a hard limit on every allocation. **Auto**: all of it. Takes effect after a restart; `--max-ram` on the [command line](/cli/cli/#global-options) wins. |
| **AI models only on the CPU**            | Cellpose-SAM, StarDist and U-Net never use the graphics card - e.g. when another program needs its memory, such as [Ollama on this computer](/ai-assistant/ollama/#on-your-own-computer). Off (the default): on the graphics card if there is one; **EVA › About › System** shows which. Takes effect after a restart; `--ai-devices` on the [command line](/cli/cli/#global-options) wins. |
| **Small caches while an analysis runs**  | Gives a local analysis the RAM of both caches: they keep 64 MB each until it ends.                                                                                                                         |
| **Objects as a table**                   | The objects open as a [table](/guide/classification/#objects-as-a-table) below the image. Off: as a list in the right panel. Its ⋯ switches either way.                                                    |
| **Auto-scale new images**                | An image opened the first time is auto-scaled, every channel. Off: the full value range. The scaling is kept in the project either way.                                                                     |
| **Color channels without a wavelength**  | When an image opens, channels the file gives no emission wavelength get distinct colors (kept in the project as their wavelength). Off: white.                                                             |
| **Reduce motion**                        | No animated moves: the results' [split view](/guide/results/#split-with-the-image) jumps to an object instead of flying there.                                                                              |

### Trusted scripts

The folders and scripts [exports](/guide/exports/#trusted-scripts) may run without asking. _"Nothing trusted - an export asks before it runs a script."_ until you allow one.

- **Folders** - _"Every script in these folders runs without asking, also after it changes."_
- **Scripts** - _"Run without asking while unchanged. Allowing a changed script again replaces its entry."_ A script whose file differs from the version allowed is marked _changed_ - the next export asks again.

**Revoke** next to an entry, **Remove missing** (scripts whose file is gone) and **Revoke all** take the trust back. Revoking takes effect when you press **Apply**. The list is kept in `trust.json`, not in `settings.json` - see below. On the command line, [`cli export trust`](/cli/cli/#export-trust) manages the same list.

### AI assistant

Who answers the [AI assistant](/ai-assistant/overview/): Claude, an
[open model with Ollama](/ai-assistant/ollama/), ChatGPT or another server.
Each connection is a row; a click opens its fields (name, API key or server
address, model, context size), **Add connection** adds one from a preset.
Ask and Build choose their model in the AI panel; a row says which of them
asks it. The connections are this computer's, also when you work on a
server - the AI is asked from here. All fields are described under
[Settings of the AI assistant](/ai-assistant/overview/#settings).

## Colors

The color scheme - **Light**, **Dark** or **Dim** - is picked under **EVA › View › Colors**, not here. See [Colors](/guide/workspace/#colors).

## Where EVAnalyzer stores its data

Your settings and templates are in one folder in your home folder:

| System  | Folder                       |
| ------- | ---------------------------- |
| Linux   | `~/.evanalyzer/`             |
| macOS   | `~/evanalyzer/`              |
| Windows | `C:\Users\<name>\evanalyzer\` |

```
evanalyzer/
├── settings.json      settings for this computer, incl. the servers you trust
├── trust.json         the folders and scripts exports may run without asking
├── llm_keys.json      the AI assistant's API keys - only your account can read it
├── templates/         your project templates and modules
├── cache/gpu/         the GPU's tuning results and compiled kernels for AI models
└── logs/crash.log     details of crashes - also when an analysis runs out of memory (how much, and in which step) - for bug reports
```

Copy this folder to take your settings, templates and modules to another computer - without `llm_keys.json`: set the keys there again. When you [work on a server](/remote/remote-control/), the same folder is in your home folder on the server.

Project settings are not in this folder - they are saved in the project file (`.evaproj`).
