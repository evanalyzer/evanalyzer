---
title: The Workspace
description: The EVAnalyzer window - the image first, panels floating over it, the EVA menu, the four modes and the command palette.
---

EVAnalyzer keeps the image in the middle of everything. The window has a **top bar**, a **bottom bar**, and between them the image. The panels float over the image instead of sitting beside it, so the image always gets the whole window. The window is at least 1280 × 680 pixels.

![Top bar, steps panel on the left, Classes / Objects / Image panels on the right, the bottom bar with Images · Pipelines · Results. Light colors](../assets/screenshots/screenshot-workspace.webp)

## Start page

As long as no project is open - when EVAnalyzer starts, and after **EVA › New** - the **Start** page fills the window:

| Action | What it does |
| --- | --- |
| **Select image folder…** (`Ctrl+Shift+O`) | The main way in: a new project for the images of a folder. Save it when you like. |
| **Open image…** (`Ctrl+I`) <span class="evx-new">NEW</span> | One image file, opened right away - the other images of its folder are listed too. |
| **Open project…** (`Ctrl+O`) | An `.evaproj` file - its images, pipelines and results. |
| **Empty project** | No images yet - to look at a pipeline or build a simple one. The **Images** tab of the bottom bar does the same. |

Below them, **New project from a template…** starts from the classes, plate settings and pipelines of a [project template](/guide/pipelines/#saving-a-project-as-a-template), and **Connect to a server…** works on a server with [remote control](/remote/remote-control/).

**Recent projects** lists up to 12 projects you opened or saved, with their path, the number of images and pipelines and when you last used them. A project that has moved shows **Locate…**. Hovering a project shows its **✕**, which takes it off the list - also for a project that wasn't found; **Clear list** empties the list. Tick **Open the last project when EVAnalyzer starts** to skip the Start page.

Whatever you open - images, a project, an empty project or a template - EVAnalyzer continues in **Images**.

![The four actions, Connect to a server…, and a few recent projects - cells drifting in the background](../assets/screenshots/screenshot-start-page.webp)

## Top bar

From left to right:

- **EVA** - the [EVA menu](#the-eva-menu).
- **Undo**, **Redo**, **Save**, **Annotate** (switches the [annotate bar](/guide/images/#annotating-the-image) on and off, `A`) and **AI training…** (opens [AI training](/ai-analysis/training/), which learns from the annotations).
- The **image chip** - the image shown; click it to [go to another image](/guide/images/#go-to-image) by typing part of its name. **Note** beside it (`N`) opens the image's [note and marker](/guide/images/#notes-markers-and-leaving-out). For files with several series, **Series 2 of 5 ▾** beside it picks the [series](/guide/images/#series-selection).
- The project's name in the middle.
- **Compare** (only with a [breakpoint](/guide/pipelines/#breakpoints)), then the preview in one group - **Refresh preview** (`F5`), **Preview the whole image** (`Shift+F5`, see [Live preview](/guide/pipelines/#live-preview)) and **Auto preview** - and **Run**. While an analysis or an [export](/guide/exports/) runs, **Auto preview** and **Run** give way to its progress - see [Working while an analysis runs](#working-while-an-analysis-runs).
- **Hide all panels** / **Show the panels** at the right end.

In **Results** the top bar holds the results' controls instead - the analysis, the [views](/guide/results/#views) as tabs, **Full | Split with image** and **Export…** - see [Results](/guide/results/#the-results-bar).

## The EVA menu

Everything that used to be in the menu bar is in the **EVA** menu at the top left:

| Section | Items |
| --- | --- |
| **Project** | **New**, **Open…** (`Ctrl+O`), **Open recent ›**, **New from template…**, **Select image folder…** (`Ctrl+Shift+O`), **Save** (`Ctrl+S`), **Save as…**, **Save as template…**, **Settings…**, **Export ›** (**Citations…**, **Python script…**), **View ›** |
| **Tools** | **AI training…**, **Debug mode**, **Connect to server…** (and **Disconnect** while connected) |
| | **Help ›** (**Shortcuts** `F1`, **evanalyzer.org**), **About** |

**Open…** opens a project (`.evaproj`), a project template (`.evatemplate`), an image, or a module file (`.evamodule`). A module file is copied into the project's modules, as from the [module library](/guide/modules/#module-library) - **Module added** then says how to use it: in a pipeline with **Add step › Modules**.

![The EVA menu: Project, Open recent, View, Tools, Help and About](../assets/screenshots/screenshot-eva-menu.webp)

## The file dialog

EVAnalyzer opens and saves every file through its own file dialog - the same on every system, and on a server it lists the server's folders (see [Remote Control](/remote/remote-control/)).

On the left, **Places** lists, above **Home** and the drives:

- **Project** - the folder of the open project file (once it is saved),
- **Images** - the project's image folder, when it is somewhere else,
- **Templates** - the `templates` folder of [EVAnalyzer's folder](/guide/settings/#where-evanalyzer-stores-its-data), if it exists.

Below them come your own places <span class="evx-new">NEW</span>: **Add this folder** at the bottom of the list adds the folder shown; the **×** that appears when you point at one of them takes it off again. Your places are kept in the app settings (on a server, in the server's settings).

A dialog that doesn't open in a folder of its own starts in the last folder chosen for this project - else the project's folder, the image folder or Home. Drives and network folders can take a few seconds to list; a spinner shows while the places or a folder load.

![The Open dialog: under PLACES Project (open), Templates, Home, Computer and a folder of your own, data, the pointer on it showing its ×; the project's folder listed beside it, Add this folder at the bottom](../assets/screenshots/screenshot-file-dialog.webp)

### View

**EVA › View ›** decides what the workspace shows:

| Item | Key | What it does |
| --- | --- | --- |
| **Steps** (or **Images**), **Classes**, **Image**, **Objects**, **Measurements** | | Show or hide that panel. |
| **Hide all panels** / **Show the panels** | `Tab` | Only the image - again: the panels come back. `Tab` does this while no field or button has the keyboard. |
| **Show step notes** | `Ctrl+Shift+N` | The [notes](/guide/pipelines/#step-notes) of all steps in the steps panel. |
| **Step values on a second line** | | A step's values below its name instead of beside it. |
| **Navigator** | | **Auto** (only zoomed in), **Always** or **Never**. |
| **Colors** | | **Light**, **Dark** or **Dim** - see [Colors](#colors). |
| **Size** | `Ctrl++` / `Ctrl+-`, `Ctrl+0` | Buttons and text at **100**, **125**, **150**, **175** or **200 %** - bigger for a high-resolution or a far-away screen. `Ctrl+0` goes back to 100 %. It applies at once, without a restart, and is kept in this computer's user settings instead of following the screen's own scale. Also in the command palette. |
| **Blur behind panels** | | Panels, dialogs, popovers and menus blur what lies behind them. Off by default; not drawn with **Draw in software** ([Settings](/guide/settings/#viewport)) or on Windows. |

![EVA › View: the panels, Hide all panels (Tab), Step values on a second line, Navigator, Colors and Size](../assets/screenshots/screenshot-eva-view.webp)

## Bottom bar and modes

The bottom bar switches between the four modes of the window - **Images**, **Pipelines**, **Results** and **Exports** (`Ctrl+1` … `Ctrl+4`) - and shows the state of what you are doing: an analysis' or an export's progress (**Analyzing**, **Exporting**), and at the right **Ready** (or **Opening**, **Rendering**, **Drawing**), the zoom and where you work (**This computer** or the server's name, see [Remote Control](/remote/remote-control/)). The pointer's position and pixel values are in the [image bar](/guide/images/#position-and-pixel-value).

When the window is drawn by a graphics card that turns out to be emulated on the CPU (a virtual machine, remote desktop, no driver), the bottom bar says **Slow drawing**; its popover has **Turn on Draw in software** for the next start - see [Settings](/guide/settings/#viewport).

| Mode | Left | Right |
| --- | --- | --- |
| **Images** | The [images](/guide/images/) - by folder or by group | Classes, objects, image controls |
| **Pipelines** | The [steps](/guide/pipelines/) of the shown pipeline | Classes, objects, image controls |
| **Results** | The [results](/guide/results/) fill the window - or share it with the image | |
| **Exports** | The project's [exports](/guide/exports/): the tables, images and scripts written from the results | |

Switching modes keeps the image's zoom and position. The bottom bar also reminds you of the panel tricks: _Click a panel's title to fold it · Tab hides all panels · O objects on/off_.

## Floating panels

The panels float over the image and only take the room they need; the image shows through around them. On the left are the images or the steps; on the right one panel with its sections one below the other. Click a section's title to fold it to its head (folded, it shows a short summary), `Alt+1` … `Alt+5` show and hide them one by one, and `Tab` hides them all. Which panels are folded or hidden is remembered.

- **Image** - [Image info](/guide/images/#image-info), channels and the [histogram](/guide/images/#histogram).
- **Classes** - the project's [classes](/guide/classification/). The class picked here filters the objects below. Which classes are hidden on the image is saved with the project (an unsaved change, no undo step).
- **Objects** - the objects of the image, as a list or as a [table](/guide/classification/#objects-as-a-table).
- **Measurements** <span class="evx-new">NEW</span> - the values the preview's [measurement steps](/guide/pipelines/#measurement-steps) measured. Shown only when a pipeline or module has a measurement step.

The objects, Z and T, and the values under the pointer are in the [image bar](/guide/images/#the-image-bar) at the bottom of the image; the [navigator](/guide/images/#navigator) is in a corner.

Dialogs open where they belong - step settings next to the steps, class settings left of the right-hand panel, Settings as a sheet on the right. They don't block the window: the image, the panels and the shortcuts stay usable, and every dialog can be moved by its head. `Esc` closes the open one - except the AI training panel, which stays open (there `Esc` is for the image).

## Command palette

Press `Ctrl+K` (or the **Ctrl K** button at the foot of the steps panel) to find anything by typing: an action, a step of the pipeline, a setting, a command to add, an image or a class. A setting is found by its name - _"min"_ shows **Min Size · #8 ClassifyObjects · 5** - and opens its step. `↑` `↓` choose, `Enter` runs, `Esc` closes.

![The command palette with min typed: steps, settings such as Min Size of step 8 ClassifyObjects, and commands to add](../assets/screenshots/screenshot-command-palette.webp)

## Colors

EVAnalyzer has three color schemes, picked under **EVA › View › Colors**:

- **Light** - white panels on a light grey ground.
- **Dark** - near-black panels; the image behind them is black.
- **Dim** - a softer dark grey, for long sessions in a dark room.

In every scheme the image's background stays black, so fluorescence reads the same. Buttons are black (white in the dark schemes); one indigo marks focus. The selected row of every list - the shown pipeline, the open image, the picked class - is lifted, with a thin ring; in the results tables (List, Tracks) the selected row is filled grey instead. The colors of channels and classes come with your data and are never changed by the scheme.

![Light, Dark and Dim: colors light](../assets/screenshots/screenshot-colors-light.webp)

![Light, Dark and Dim: colors dark](../assets/screenshots/screenshot-colors-dark.webp)

![Light, Dark and Dim: colors dim](../assets/screenshots/screenshot-colors-dim.webp)

## Working while an analysis runs

An analysis no longer locks the window. While it runs, **Run** in the top bar turns into its progress - **Analyzing ▬ 12 / 48 · ~2 s** and **Stop** - and the bottom bar names the image in work - the one started first, with the number of others running beside it (_"Analyzing · A03_01.tif (+3) · image 12 / 48"_). You can keep looking at images meanwhile.

Every run starts with the steps locked: the steps panel says **Steps are locked while the analysis runs.**, the settings can't be changed and no preview runs, so the analysis has the computer's memory to itself. **Unlock** in that strip lets you edit and preview anyway - _"The run uses a snapshot. Edits apply to the next run."_ - and **Lock** locks them again. When the analysis ends - finished, stopped or failed - the steps unlock by themselves and, with **Auto preview** on, the image shown is previewed again. Switching to another project asks first.

Closing the window, opening another project or disconnecting while an analysis runs asks first (**Analysis running**), and **Back** leaves everything as it is:

- **Closing EVAnalyzer** - an analysis on this computer stops with the window (**Stop analysis and close**). One on a [server](/remote/remote-control/) can go on without it: **Keep running on server** (EVAnalyzer shows it again the next time you connect) or **Cancel analysis**.
- **Disconnecting from a server** - **Keep running and disconnect** or **Cancel analysis**.
- **Opening another project** - **Keep running**: the analysis goes on with the settings it started with and writes its results into its own project's folder; or **Stop analysis**.

When the analysis has [exports](/guide/exports/#after-every-analysis) set to run after analysis, they are its last step: the progress then says **Exporting**, and **Stop** stops them. Only one runs at a time - no export starts while an analysis runs, and no analysis while an export runs.

When it is done, **Analysis finished · 48 images** appears under the top bar, with **Open results** - and with exports, what they wrote (**Open in Exports** on a problem).

![Analysis finished · 48 images, with Open results, over the image](../assets/screenshots/screenshot-analysis-finished.webp)

![The top bar while an analysis runs: Analyzing, the progress, 12 / 48 images, about 2 s left, and Stop](../assets/screenshots/screenshot-analysis-running.webp)
