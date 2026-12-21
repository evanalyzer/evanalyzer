---
title: Keyboard Shortcuts
description: Every keyboard shortcut in EVAnalyzer, grouped by context.
---

Press **F1**, or choose **EVA › Help › Shortcuts**, to open this same reference inside the app at any time.

## File

| Shortcut       | Action                |
| -------------- | --------------------- |
| `Ctrl+S`       | Save                  |
| `Ctrl+Shift+S` | Save As               |
| `Ctrl+O`       | Open                  |
| `Ctrl+I`       | Open one image        |
| `Ctrl+Shift+O` | Select an image folder |

## Edit

| Shortcut                  | Action                         |
| ------------------------- | ------------------------------ |
| `Ctrl+Z`                  | Undo                           |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Redo                           |
| `Delete`                  | Delete the selected object/ROI |

`Delete` opens the same confirmation as **Delete object** in the [Objects](/guide/classification/#managing-objects) panel, rather than deleting immediately. With no object selected, it removes the selected step instead (see below).

Every brush stroke and every drawn shape is an undo step of its own.

## Pipeline

| Shortcut          | Action                                             |
| ----------------- | -------------------------------------------------- |
| `F5`              | Refresh the preview - with a [breakpoint](/guide/pipelines/#breakpoints) set: start or continue it |
| `Shift+F5`        | Preview the whole image                            |
| `F`               | Focus on the selected pipeline (again: show all)   |
| `Alt`+click       | Focus on a pipeline (again: show all)              |
| `Ctrl+Page Up` / `Ctrl+Page Down` | The previous / next pipeline           |
| Double-click      | Edit a pipeline's name and image source            |
| `Enter`           | The selected step's settings                       |
| `Ctrl+/`          | Disable / enable the selected step                 |
| `N`               | [Note](/guide/pipelines/#step-notes) of the selected step |
| `Ctrl+Shift+N`    | Show / hide the notes of all steps                 |
| `F9`              | Stop at the selected step, or remove its [breakpoint](/guide/pipelines/#breakpoints) |
| `Ctrl+D`          | Duplicate the selected step                        |
| `Ctrl+G`          | Group steps into a [section](/guide/pipelines/#sections), from the selected one |
| `Ctrl+Shift+G`    | Create a [module](/guide/modules/) of steps, from the selected one |
| `Alt+↑` / `Alt+↓` | Move the selected step                             |
| `Delete`          | Remove the selected step (no object selected)      |

`F5` re-runs the pipeline preview once - the same as **Refresh preview** in the top bar - a single dry-run, distinct from switching **Auto preview** on or off. `Shift+F5` runs it once on the [whole image](/guide/pipelines/#live-preview) instead of only the part in view.

`F` and `Alt`+click are the quick way into [Focus Mode](/guide/pipelines/#focus-mode): they show only the channel and classes of one pipeline. Plain `F` is used because `Ctrl+F` is the image search.

While the preview is **paused** at a [breakpoint](/guide/pipelines/#breakpoints):

| Shortcut | Action |
| --- | --- |
| `F5` | Continue to the next stop |
| `F10` | Step over |
| `F11` | Step into a module or script |
| `Shift+F11` | Step out |
| `Ctrl+Shift+F5` | Restart |
| `Shift+F5` | Stop the preview |

The [script editor](/scripting/editor/#keys) has keys of its own.

**Number fields** also take `↑` / `↓`, `Ctrl` + mouse wheel and their **-** / **+**; dragging sideways over the number doesn't change it.

## Canvas tools

| Shortcut       | Action            |
| -------------- | ----------------- |
| `M` / `Escape` | Move              |
| `S`            | Select            |
| `K`            | Paint marker      |
| `L`            | Ruler (measure a line's length) |
| `X`            | Spot (mark a one-pixel spot; needs a class) |
| `R`            | Paint rectangle   |
| `E`            | Paint ellipse     |
| `P`            | Paint polygon     |
| `W`            | Wand              |
| `O`            | Show / hide the objects |
| `A`            | Show / hide the annotate tool bar |

These are unmodified single-letter mnemonics, so they only fire when the image (not a text field) has keyboard focus - typing into a search box or name field types the letter normally instead of switching tools.

While [comparing](/guide/pipelines/#compare-with-the-original) a breakpoint image with the original, hold `Space` to see the whole original.

## Image notes

| Shortcut | Action |
| -------- | ------ |
| `Alt+1` … `Alt+6` | Mark the open image (red, orange, yellow, green, blue, purple) |
| `Alt+0`      | Remove the marker |
| `N`      | Note and marker of the open image (in Pipelines: with no step selected) |

In Images and Pipelines, with an image open. See [Notes, markers and leaving out](/guide/images/#notes-markers-and-leaving-out). Not in Results: there the notes are the results' own.

## Channels

| Shortcut | Action |
| -------- | ------ |
| `0` … `9` | Show only the channel with that number; again: show all |
| `[` / `]` | Show only the previous / next channel |

The numbers are those of the [Image panel](/guide/images/#image-panel). These keys work wherever the image is shown.

## Z stack and time series

| Shortcut                | Action                      |
| ----------------------- | --------------------------- |
| `Page Up` / `Page Down` | The previous / next Z slice (with **Slice** or **3D**) |
| `,` / `.`               | The previous / next frame   |

## Navigation

| Shortcut | Action                                              |
| -------- | --------------------------------------------------- |
| `Ctrl+K` | Command palette: find an action, a step, a command  |
| `Ctrl+1` | Images                                              |
| `Ctrl+2` | Pipelines                                           |
| `Ctrl+3` | Results                                             |
| `Ctrl+4` | Exports                                             |
| `Ctrl+F` | Jump to the image search field                      |
| `Tab`    | Hide / show all panels (nothing focused)            |
| `Ctrl++` / `Ctrl+-` | Bigger / smaller buttons and text ([interface size](/guide/workspace/#view)) |
| `Ctrl+0` | Buttons and text at 100 % |

`Ctrl+1`..`4` switch the [modes](/guide/workspace/#bottom-bar-and-modes) in the bottom bar. Single [panels](/guide/workspace/#view) are shown and hidden in **EVA › View** or the command palette. `Tab` hides all panels only while no field or button has the keyboard focus - there it still moves the focus. `Ctrl+F` switches to Images first if it isn't already active, then focuses its search field.

In the [command palette](/guide/workspace/#command-palette), `↑` / `↓` choose, `Enter` runs and `Escape` closes.

## Results, split with the image

| Shortcut  | Action                       |
| --------- | ---------------------------- |
| `↑` / `↓` | The previous / next object   |
| `Escape`  | Clear the selected object    |

See [Split with the image](/guide/results/#split-with-the-image).

## AI assistant

| Shortcut      | Action                                                  |
| ------------- | ------------------------------------------------------- |
| `Enter`       | Send the question                                       |
| `Shift+Enter` | A new line in the question                              |
| `Enter`       | While picking a picture: add the rectangle drawn        |
| `Escape`      | While picking a picture: leave without one              |

See [AI Assistant](/ai-assistant/overview/).

## Dialogs

| Shortcut | Action                |
| -------- | --------------------- |
| `Escape` | Close the open dialog |
| `F1`     | Show this help        |

Dialogs don't block the window, so `Escape` closes the open dialog even after you clicked into the image. In a dialog that edits something - like the module settings - `Escape` works like **Cancel** and undoes the changes made while it was open.

Otherwise `Tab` moves between buttons, switches, list rows and steps; `Space` or `Enter` presses the focused one. The focus ring only shows when you use the keyboard.
