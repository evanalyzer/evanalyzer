---
title: Script editor
description: Write scripts with completion, live checks, quick fixes, templates and a preview of the draft.
---

Click the code on a Script step's card to open the editor at that line. It takes the place of the steps panel, so the image and its preview stay in view.

![The script editor: the head with the number of commands, the code with line numbers and the coloured stripe, the status row with Preview, Cancel and Apply](../assets/screenshots/screenshot-script-editor.webp)

The code you type is a **draft**. **Apply** writes it to the step, **Cancel** closes the editor and leaves the step as it was. The draft is kept while you look at another tab, and `Esc` doesn't close the editor, so a stray key can't lose your work.

**Run** in the top bar while the draft has changes not applied asks how to run: _"The script has changes not applied"_ - **Apply and run** applies the draft first, **Run without them** runs the step as it was applied (the draft stays open). While the draft has a problem (_"The script has a problem - not applied"_), **Apply and run** is greyed out.

## Preview of the draft

With **Auto preview** on, the preview runs the draft shortly after you stop typing. `Ctrl+Enter` or **Preview** runs it at once. While the script has a problem, nothing runs. The project isn't changed before **Apply**.

`eva.show(img, "name")` lines appear as chips on the image and as a ring beside the line number. Click one to compare that image with the result.

## Checks

The script is checked while you type, by the same rules as a run. A problem gets a bar at the left edge of its line, its message after the line and a mark in the scrollbar:

- **red** - an error, such as a misspelled setting or a value out of range,
- **amber** - correct Python that scripts don't [support](/scripting/limits/).

`F8` goes to the next problem. `Ctrl+.` offers a **quick fix** where there is one, for example the name you probably meant or a missing import.

## The coloured stripe

The stripe between the line numbers and the code shows when a line's commands run. Its colours are those of the step categories:

| Colour | The line's commands run |
| --- | --- |
| <span class="evx-cat evx-cat-preprocess"></span> | on the image, tile by tile |
| <span class="evx-cat evx-cat-classify"></span> | on the whole image, after all tiles |
| <span class="evx-cat evx-cat-dataset"></span> | once, after all images |
| <span class="evx-cat evx-cat-utility"></span> | Image Cache and Save Image |

A gap in the stripe marks a line that runs before one above it. Point at the stripe to read it as a sentence.

## Help while typing

- **Completion** offers commands, settings, variables and the values of a setting: the choices of a dropdown, your classes and channels. It opens by itself; `Ctrl+Space` opens it at any time.
- The **signature** of the command you are in is shown with the setting at the cursor.
- Point at a name for its description, or press `F1` with the cursor on it.

## The ⋯ menu

| Entry | What it does |
| --- | --- |
| **Templates…** | Starts from an example: an empty script, smooth and threshold, background correction, or repeated commands. Replaces the script. |
| **Format** | Cleans up the indentation. |
| **Save as .py…** | Saves the script as a file. |
| **Auto preview** | Switches the preview while typing on or off. |
| **All keys** | The list below. |

## On the step card

The card shows the script's settings, the first paragraph of the comment it starts with, its first lines and the result of the check with the classes it uses. EVAnalyzer reads the classes from the code; there is nothing to list by hand.

## Keys

| Key | Action |
| --- | --- |
| `Ctrl+Enter` | Preview the draft now |
| `Ctrl+Space` | Complete the word |
| `Ctrl+Shift+Space` | Show the signature again |
| `F1` | Help for the name at the cursor |
| `Ctrl+.` | Quick fix |
| `F8` | Next problem |
| `Tab` / `Shift+Tab` | Indent / outdent |
| `Ctrl+/` | Comment lines in or out |
| `Alt+↑` / `Alt+↓` | Move lines |
| `Ctrl+Shift+D` / `Ctrl+Shift+K` | Duplicate / delete lines |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+F` / `Ctrl+H` | Find / replace |
| `F3` / `Shift+F3` | Next / previous match |
| `Ctrl+G` | Go to line |
| `Ctrl+Shift+F` | Format the script |
| `Ctrl` + mouse wheel, `Ctrl+0` | Code size, back to normal |
| `Ctrl+K` | List of these keys |

The keys for breakpoints are in [Breakpoints and debugging](/scripting/debugging/#keys).

## Checking a script on the command line

```sh
./evanalyzer cli script check my_script.py --pipeline
```

It lists every problem with its line and column, or says _"No problems"_, and fails when there is one. Without `--pipeline` the file is checked as a script of an [export](/guide/exports/#script).
