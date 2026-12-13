# Plan: one script language - internal Python replaces Rhai

Status: requirements draft for review (2026-12-10). Nothing built. Design canvas:
https://claude.ai/artifact/FqsK8cFin1vkuR5kc5K9d1 (see "GUI").

## Why

- Users run R scripts after an analysis, but R must be installed - and shipping R
  means shipping GPL software, relocating it on macOS and six builds.
- Pipeline scripts are Rhai today: a third language nobody knows.
- Goal: **one language everywhere** - pipeline scripts and export scripts - that runs
  **inside the app with nothing installed**, and whose export scripts run unchanged in
  real Python when a user outgrows the internal subset.

Python over R: more common overall and in bioimage analysis, regular semantics (no
lazy evaluation / non-standard evaluation / factors), so "a strict subset gives the
same result" is far easier to keep. The indentation risk is handled by the editor
(R7-R10).

## Decisions taken (2026-12-10)

| # | Decision |
|---|---|
| T1 | Internal language = a **strict subset of Python 3**: whatever runs internally gives the same result in CPython (float rounding aside), anything else is refused *before* running with "not supported internally". Never silently different. |
| T2 | Rhai is removed. Rhai scripts were never used: **no migration, no compatibility**. |
| T3 | Own interpreter in Rust, clean-room from the Python language reference + black-box behaviour of CPython. No GPL code read. CPython (PSF) / pandas / matplotlib (BSD) docs may be read. |
| T4 | Export script entries get three runners: **Internal** (code stored in the project file), **Python** (file in `scripts/`, installed interpreter), **R** (file in `scripts/`, installed `Rscript`, as today). |
| T5 | Internal scripts are stored in the project file, like every other setting. |
| T6 | One reusable script editor for pipeline scripts and export scripts, with a command table whose content depends on the use. |
| T7 | The editor exports a script to a `.py` file. |
| T8 | R stays "bring your own"; nothing GPL is shipped. |
| T9 | (2026-12-11) **One Python function per command** (`eva.gaussian_blur(img, kernel_size=5)`), generated from the command list - no `run("key", …)`. The same names are the API of later Python bindings, so a pipeline script exported to `.py` runs unchanged in real Python once they exist. |
| T10 | (2026-12-11) **Scripts orchestrate commands, they are not an image library.** A pipeline script gets the power of loops, branches and conditions over the existing `algos` commands, at their speed - the gap between image libraries (OpenCV, scikit-image) and no-code tools. No pixel access, no object manipulation from Python: what a script needs beyond the commands becomes a new Rust command. |
| T11 | (2026-12-11) **The project file stays self-contained**: internal scripts and the script libraries they import live in the project file, so one file can be sent to others. No pipeline script lives as an outside `.py` file (no "edit in VS Code" link); only the Python / R file export runners use files, by their nature. |
| T12 | (2026-12-12) **A script is a second way to write a pipeline, 1:1.** Every command (tile, whole-image, dataset, module uses) works in a script exactly as a step; the user picks the editor or a script (a pipeline whose only step is a Script step). A script *records* its pipeline (R55): Python runs once when the job is built, never per tile, so a script runs at the speed of the same steps and gives the same results. Python only adds what steps can't write: loops, branches, functions and arithmetic over settings. No per-pixel or per-object Python (TODO, only with a real use case). Measured values in conditions and settings: stage 2 (R56, whole-image commands) and stage 3 (R57, tile commands), later. |

## Non-goals

- Full Python, full pandas, full matplotlib, numpy, C extensions, `pip`.
- Pixel-identical matplotlib output: it looks like matplotlib (Q5), but anti-aliasing
  and text rendering may differ slightly.
- Running pipeline scripts in real Python *now*: that needs Python bindings of the
  commands (a later project, R46). The API is designed so that scripts need no change
  when they come.
- Pixel access (`img[y, x]`, slicing, numpy arrays) and object manipulation (iterating,
  editing, creating objects, own measurement columns) in pipeline scripts (T10): a new
  need becomes a Rust command, so scripts stay as fast as steps. Reading a command's
  result for a decision (`instance_count()`, image `mean/min/max`) stays.

## Requirements

### Language engine

- **R1 Subset**: `def`/`return`/`lambda`, `if`/`elif`/`else`, `for`/`while`/`break`/
  `continue`, `try`/`except`/`raise` (built-in exceptions only), `with` (files only),
  comprehensions (list/dict/set, generator expressions as lists), f-strings, slicing,
  tuple unpacking, `*args`/`**kwargs`, `import` / `from … import` of supported modules
  only, `int` (arbitrary size not needed: i64, overflow is an error), `float`, `bool`,
  `str`, `None`, `list`, `tuple`, `dict` (insertion order), `set`, `range`.
  Not in the subset (refused): `class`, `global`/`nonlocal`, `yield`/generators,
  `async`, decorators, `eval`/`exec`, `__dunder__` access, walrus. Each refusal names
  the construct and the line.
- **R2 Standard library subset**: `math`, `statistics`, `re` (on the `regex` crate;
  unsupported regex features are refused, not reinterpreted), `pathlib.Path`, `os.path`
  (join/basename/splitext/exists), `argparse` (`--name value`, `required`, `default`,
  `type=float/int/str`), `warnings.warn`, `sys.argv`/`sys.exit`, `print`, `json`, `csv`.
- **R3 Static check before running**: parse + resolve every name; unsupported syntax,
  modules, functions and keyword arguments are listed with line and column, without
  running anything. Same check in the editor (live), `project validate` and before a run.
- **R4 Sandbox per use**:
  - pipeline scripts: no file, network, process or clock access;
  - export scripts: read only inside `--input`, write only inside `--output`; no
    network, no processes.
  An internal script therefore runs **without a trust prompt** (decided, Q3).
- **R5 Limits**: operation counter, call depth, string/list/dict size caps, cancel
  check (today's constants: 1 000 000 operations for pipeline scripts, check every 256
  operations); export scripts have no operation cap, only cancel (Q4). Errors carry line and column.
- **R6 Hardware independent**: results never depend on thread count, RAM or platform
  beyond float rounding (dict/set order is insertion order, no hash randomisation).

### Editor (reusable)

- **R7** One Slint component + one Rust controller, configured by a *use*:
  `PipelineScript`, `ExportInternal`, `ExportFilePython`, `ExportFileR`. The use
  decides language, check, command table and buttons. Replaces
  `script_editor_panel.slint` / `script_editor_controller.rs`.
- **R8 Python editing**: Python lexer (keywords, built-ins, strings incl. f-strings and
  triple quotes, numbers, comments, decorators refused but highlighted), Tab = 4 spaces
  (tabs never stored; pasted tabs converted), Shift+Tab / Backspace at indent = one level
  back, Enter keeps the indent and adds one after `:`, block indent/outdent of a
  selection, `Ctrl+/` toggles comments.
- **R9 Seeing the structure**: indent guides (one vertical line per level), the current
  block's guide highlighted, a faint end-of-block marker (`╰ for lane in lanes`) drawn
  after a dedent - drawn only, never stored.
- **R10 Live check**: errors and "not supported internally" marked in the gutter and
  under the token; the status line names the first problem; a click jumps to it.
- **R11 Command table** (right side): searchable, grouped by category, one row per
  function with signature, one-line description and - for export scripts - whether it
  also runs in real Python (always yes for internal ones by T1). Selecting a row shows
  its documentation; double-click or *Insert* inserts a snippet with defaults at the
  cursor (today's `insert-command`). Content per use: see "Command table" below.
- **R12 Export to `.py`** (and `.R` for R files: *Save as…*): writes the script to a
  file the user picks (default `scripts/<entry name>.py`). For internal export scripts
  the dialog offers "Switch this entry to Python (file)" afterwards. Pipeline scripts
  export too, with a run block at the end (R45) so they run in real Python once the
  bindings exist (R46).
- **R13 Find** (`Ctrl+F`, next/previous) and **Format** (`Ctrl+Shift+F`: normalize
  indentation to 4 spaces, trailing blanks; no reflow).
- **R14 Test run** for export scripts: runs the script on the newest analysis into a
  temporary folder, shows its printed output, warnings and written files (images as
  thumbnails) under the code. Pipeline scripts are tried the usual way (run the
  pipeline / breakpoints).
- **R15 External files**: R and Python files in `scripts/` open in the same editor (R:
  highlight + bracket indent only, no check). Saving writes the file; the trust entry of
  a changed file asks again, as today.
- **R16 Blur**: the editor is a floating sheet → `Ink.panel-blur ? Ink.glass : Ink.panel`
  + `backdrop-blur`, checked with blur on in the running app.

### Editor: modern features (review 2026-12-10, canvas boards A, B, E)

- **R28 Completion**: opens by itself while typing an identifier, after `.` and inside
  `"…"` where the value set is known, `Ctrl+Space` by hand. Sources, all from the static
  analysis of R3 - no code is run:
  - names in scope (variables, functions, imports) and members of the module / type
    (`pd.`, `df.`, `ax.`, `Path(...).`);
  - pipeline scripts: command functions after `eva.` (or by name with the star import),
    then the command's settings as keyword arguments with type and default (board A);
    class names and channel numbers;
  - export scripts: file names of this export's entries in `Path(args.input) / "…"`,
    and **column names** after `df["` for a frame read from such a file (board B).
  `↵`/`Tab` insert, `Esc` closes.
- **R29 Signature help**: inside a call the signature is shown above the line with the
  current argument bold (`Ctrl+Shift+Space`).
- **R30 Docs on hover / F1**: the same text as the command table's documentation,
  including "✓ the same in real Python" (board E2).
- **R31 Quick fixes** (`Ctrl+.`, and on the problem line): e.g. "Remove this import",
  "Switch this entry to Python file", "Did you mean `intensity_mean_gray_ch0`?" for an
  unknown column or name (board B, E3).
- **R32 Editing comforts**: brackets and quotes close by themselves, the matching bracket
  is marked, the current line is tinted, move lines (`Alt+↑/↓`), duplicate / delete line,
  replace (`Ctrl+H`, with case and regex switches), go to line (`Ctrl+G`), next problem
  (`F8`), undo / redo across helper edits, code size with `Ctrl+wheel` (user setting),
  `Ctrl+K` lists the keys (board E5).
- **R33 Test run, variables**: after a test run a *Variables* tab lists the top-level
  names with type and short value; a DataFrame shows its first rows. A runtime error
  names the line, offers "Go to line" and a did-you-mean where it fits (board E3).
  Values are kept only until the editor closes (no RAM held otherwise).
- **R34 Templates**: a new script starts from a template picked in the empty editor
  ("Plot per image", "Compare groups", "Threshold with fallback", "Empty"); templates
  are files shipped with the app, filtered by use (board E4).
- **Not planned**: code folding, multiple cursors, minimap (expensive on Slint's
  `TextInput`, little gain for scripts of a few hundred lines).

### Editor: preview while editing (decided 2026-12-11: board K = J in the real design, 600 ms)

The same comfort as with step settings: change the code, the preview follows.

- **R35 Real viewport**: a pipeline script's preview goes to the normal viewport (zoom,
  channels, overlays, object card), never to a second image inside the editor (F4
  rejected).
- **R36 Making room** (*superseded 2026-12-11 by R54*): the sheet has a compact width (~560 px) with the command table
  folded into a rail (Ctrl+Shift+C slides it over the code); its edge can be dragged, the
  width is remembered in the user settings; "Wide" gives the 900 px sheet (F1).
  **Peek**: holding Alt alone, or holding the "Peek" button, fades the sheet to an
  outline until released - for laptops where no width leaves room (F2). "Minimize to a
  bar" (F3) is optional, later.
- **R37 Draft preview**: the preview runs the editor's text, not yet applied; the image
  pill says "draft, not applied". Cancel drops the draft; the next preview uses the
  applied script again. The draft never reaches the project file before Apply.
- **R38 Trigger**: the top bar's Auto preview switch (mirrored in the editor footer). On:
  a run starts after a 600 ms pause (settings: 400 ms), only if the check passes and
  the code differs from the last run's when comments, blank lines and formatting are
  ignored (compare the token stream). A new edit cancels a running preview (cancel
  flag, checked every 256 operations). Ctrl+Enter runs at once, also with auto off.
- **R39 Last good image**: while the check fails, nothing runs; the last good result
  stays, dimmed and marked outdated - no flicker to an error image.
- **R40 What is shown**: the image after the Script step (as "View from this step").
  Each `show(img, "name")` becomes a chip on the image ("Result | blurred · line 6 |
  mask · line 8"); a ◉ in the gutter beside a `show()` line picks the same image.
  Shown images are kept only for the current preview (the existing breakpoint
  buffers), never cached beyond it.
- **R41 Footer states**: one footer line shared by the check and the preview: up to
  date (time, objects), typing, running (Stop/Esc), not run (check error, Go to line),
  failed (run error at a line, Go to line), auto preview off (Turn on, Ctrl+Enter).
- **R42 Export scripts**: no viewport; the test run (R14, R33) is the preview. It reruns
  by itself only if the last run took under 1 s, else on Ctrl+Enter.
- **R43 Steps panel folds** (*superseded 2026-12-11 by R54*): while the editor is open, the steps panel (left) folds to a
  48 px rail: the step numbers with their category stripe, the edited step lifted, the
  pipeline name upright; its caret or Ctrl+B slides the steps over the editor (floating,
  blur) until the next click into the code; closing the editor unfolds them. The sheet's
  x follows the rail (72 instead of 384). The right column (Image, Classes, Objects)
  stays - it shows what the preview found. On the image: a "Script shows" bar for the
  `show()` images, the preview pill adds "draft · not applied", the stack bar moves
  next to the sheet (board K).
- **R54 Docked editor** (2026-12-11, editor redesign canvas boards A, B3, C, D, F, G):
  the editor is the left panel of its tab - a Script step's in Pipelines (in the place
  of the steps panel, which stays hidden), an export's in Exports (the view moves right).
  Fixed at the left, full height, its right edge dragged (480-1400 px, user setting
  `editor.width`); no rail, no Peek, no Wide. Another tab shows its own panels; coming
  back shows the editor as it was left (draft, cursor, undo). Open until Apply, Cancel or
  ✕; opening another script while one is open shows the open one ("Apply or cancel this
  script first"). Head: the script's name, the run scope (R51), ⋯ (Templates…, Format,
  Find, Save as .py…, Auto preview, All keys) and ✕ = Cancel. No function table: Ctrl+Space
  completes, F1 shows the documentation in a card at the cursor. Hovering a word shows
  a card: a function's signature, name and summary; a setting's meaning and its choices
  (the one set marked, a click writes another). Zed-like scrollbars: thin over the code,
  wider under the mouse, the vertical one marks problems, find matches, the cursor's
  and the paused line (a click jumps there). One status row: check / run state,
  `Ln, Col`, quick fix hint, Stop / Go to line / Preview, Cancel, Apply; the debugger's
  buttons sit in the Variables panel's head. Run in the top bar with changes not
  applied asks: Apply and run (off while the script fails its check) / Run without them. Quitting or opening another project
  with changes not applied shows the editor with "Apply or cancel the script first";
  without changes the editor just closes. No tab chip.

### Pipeline scripts

- **R17** The Script step runs Python. API module `evanalyzer` (explicit import, so an
  exported `.py` reads correctly); templates and exported files use
  `import evanalyzer as eva` (`eva.` lists every command, no clash with Python's own
  names); `from evanalyzer import *` is allowed too:
  `param(default, name=…)`, `param_channel`, `param_class`, `param_choice`,
  `channel(i)` (numbered as the UI shows channels, Q2), `image()`, `set_image(img)`,
  `instance_count()`, `show(img, label)`; images support `+ - * /`, comparisons,
  `.width/.height`, `mean/min/max`, `dot`.
- **R17a Command functions** (T9): every tile command is a function named by its key,
  `eva.gaussian_blur(img=None, *, kernel_size=5, …)`: the input image first (default:
  the current image), the settings as keyword-only arguments with the command's
  defaults; it returns the result image; commands that make objects
  (`eva.connected_components(mask, object_class="Nuclei")`) store them in that class as
  today's `run` does and also return the image, as such a step does in the pipeline (decided 2026-12-11) - `instance_count()` reads the objects. Generated from the command list at
  start-up - a new command is a new function without extra code. A command key that
  is a Python built-in or keyword (`min`, `filter`, …) gets one fixed new name, checked
  by a test over all keys.
- **R18** Command functions, classes and channels must be named literally
  (`eva.threshold(...)`, not `f = eva.threshold; f(...)`, no `getattr`) - read
  statically for planning (today's `referenced_commands`,
  `check_referenced_commands`, citations); anything else is refused by the check with
  the reason. Settings are keyword arguments with nested values for list settings
  (`thresholds=[{"method": "otsu"}]`); `class` → `object_class`. A choice is written
  as its enum name in lower snake_case, the project file's spelling in lower case
  (`op="white_top_hat"`, `metric="avg"`; decided 2026-12-11); reading also takes the
  dropdown's label in any case ("White Top Hat"). A renamed command is
  rewritten in stored scripts by the project migration (as for every renamed setting).
  (2026-12-13) The Script step's classes setting is gone: its classes are read from the
  code - a number, a top-level constant (`NUCLEI = 1`) or a variable from
  `eva.param_class(…)` (the step's value). A computed class is marked in the editor until
  scripts are recorded (R55b); one the check can't see (`**settings`) is refused when the
  call runs.
- **R19 Same speed and RAM as steps**: compiled once per thread and source (today's
  cache); images freed after their last use (liveness from the parse tree), so a command
  can write in place instead of copy-on-write. Acceptance: see "Benchmarks".
- **R45 Run block**: "Export to .py" of a pipeline script adds at the end
  `if __name__ == "__main__": eva.run_script_main()` - with the bindings,
  `python find_nuclei.py --image A01.tif [--series 0] [--out result.tif]` opens that image
  as the current one, runs the script and writes the result. In the app the block is
  never executed (`__name__` is not `"__main__"` there) and the code above it is
  unchanged.
- **R46 Python bindings (later, own project)**: a pip package `evanalyzer` built from
  the Rust crates (pyo3/maturin, permissive) exposing the same functions with the same
  signatures, plus a `.pyi` stub generated from the command list so VS Code / PyCharm
  complete them. Until then a pipeline script runs only in the app.
  - **Recording (R55) stays**: the bindings wrap the same recorder the app uses - CPython
    runs the loops and branches, `eva.<command>(…)` appends to the same list, and
    `eva.run_script_main()` (R45) at the end of the file runs the list on the image of
    the command line. Same list, same results and speed as in the app; what needs
    pixels is refused there too, so a script behaves the same in both.
  - Not guaranteed in CPython: the same list every time - a script may use `random`,
    the clock or files there, which the app's sandbox doesn't have.
  - **Immediate mode (later option)**: for notebooks, every call runs at once and
    returns real pixels (`img.mean()`, NumPy). Switched on explicitly; recording is the
    default, as such a script doesn't run in the app.
- **R47 Run to cursor** (low priority): Ctrl+Enter on a line runs the draft up to that
  line and shows the image there, without `show()`; a Variables panel for pipeline
  scripts lists the image variables (a click shows one in the viewport).
- **R48 print → log**: `print()` in a pipeline script writes a log entry (level info,
  with image, step and line) into the run's log, like the commands' own messages; in the
  preview it shows in the editor's Output. `warnings.warn` writes a warning entry. Never
  to stdout, never held beyond the run's log.
- **R49 Debugger, breakpoints like the steps'**: a click on a line number sets a
  breakpoint, drawn like a step's breakpoint (the number in a red circle). Same two
  modes as the steps (click again to switch, third click off): **Stop** - the preview
  halts before the line, the viewport shows the current image, a Variables panel shows
  the values, the editor marks the line; *Continue* (F5), *Step over* (F10), *Step into*
  (F11, into own functions and library functions), *Stop* (Shift+F5). **Snapshot** -
  the image at that line is captured and the run goes on; the snapshot shows as a chip
  in the "Script shows" bar. Breakpoints act in the preview only, like the steps'
  breakpoints; an analysis run ignores them. They are kept per script while the project
  is open, not stored in the project file. The interpreter checks one flag per line
  (one per statement, not per operation) - measured: no cost without breakpoints.
- **R50 Time per line** (not needed - nice-to-have in TODO, decided 2026-12-11): a faint column beside the line numbers
  with each line's time in the last preview.
- **R51 Tiles on whole slides**: the editor head says how the script runs for the shown
  image - "runs per tile (2048 × 2048)" for a tiled whole slide, "whole image" otherwise;
  commands that need the whole image are marked in the code (gutter + hover) and the
  check refuses them where today's `check_tile_scope` would.
- **R52 Script libraries** (*later*, on the TODO list since 2026-12-11; not in P1-P7): own functions shared between scripts, as Python modules
  stored in the project file (T11) - `from lib.spots import find_spots`. Managed like
  modules: a library can be inserted from the **two templates folders** (the bundled
  `templates/` next to the app and the user's templates folder) as a copy that
  remembers its origin (file, version, fingerprint), so a newer file shows as an update
  and the update knows whether the project changed the copy (the module library's
  `origin` mechanism). "Save to templates" writes a library to the user's folder as a
  `.py` file. Libraries may only use what a pipeline script may (T10); they are part of
  the static check (commands, citations, planning) of every script that imports them.
  "Export to .py" writes the libraries the script imports next to it.
- **R20** "Copy pipeline as Python" (steps → script, always works) and "Convert script to
  steps" (straight-line scripts only, otherwise refused with the reason). *Built
  2026-12-11* (canvas B, `core::script_convert` + `app::project::script_steps`): pipeline ⋯
  "Copy as Python" (note: copied, or what can't run in a Script step); step ⋯ "Convert to
  Script step" takes the step to its section's end (outside one: to the next section),
  section ⋯ the whole section - one undo step, the Script step stays in the section and gets
  the classes its commands use; a module or a command that needs the whole image (or a
  dataset step) is refused with the step and the reason. Script step ⋯ "Convert to steps",
  greyed with the line and reason when the code isn't straight-line. Rules: every setting
  written out; `# --- Title ---` ↔ section (comments under it its note, `# ---` ends it),
  comments right above a call ↔ the step's note, `# off: ` before each line ↔ a step that
  is off; a module is its steps under `# Module "Name"`; a Script step in the range is
  copied in with its params at their set values. Straight-line = imports, `eva.<command>(…)`
  calls with plain values (no image argument, nothing computed), comments.
- **R53 Whole-image commands in straight-line scripts** (proposed 2026-12-11, *superseded
  2026-12-12 by R55*, which records every script, not only straight-line ones): a Script step whose code is straight-line (R20's rule, after its params are
  put in at their set values - `kernel_size=eva.param(9, name="Size")` stays
  straight, `size = eva.param(...)` on its own line doesn't) may call whole-image
  commands. The job never runs such a step as Python: `expand_step` turns it into its
  commands, as it does a module, and the job generator sorts them into the tile and the
  whole-image phase with kept images like any steps. Only a script with a whole-image
  call is expanded; every other script runs as today. The check allows a whole-image
  call only in straight-line code and else says why at the first line that isn't
  ("whole-image commands need a script of plain command calls - line 4 is code"), with
  "Convert to steps" as the way out. Use: Copy as Python of a whole pipeline pasted into
  a Script step runs; pipelines kept as text (diff, review, generated) stay one step.
  - Same order rule as steps: whole-image commands run after every tile command of the
    pipeline, also those written below them. The editor marks a tile call after a
    whole-image call ("runs before line N").
  - Errors and the preview's breakpoints name the script's line (each command keeps
    its call's line); the debugger (R49) and `show()` (R40) don't apply - no Python
    runs - so the editor head says "Runs as steps (whole-image commands)".
  - Classes, measurement IDs, citations: as for the commands as steps; the Script
    step's classes are those of the commands (as R20's conversion sets them).
  - No cost: no Python at run time, one parse when the job is made (the step is
    compiled today anyway); no RAM.

### Pipeline scripts: recording (stage 1, decided 2026-12-12, T12)

- **R55 A script records its pipeline.** The Script step's Python runs **once when the
  job is built** (analysis and preview), not per tile. Every `eva.<command>(…)` call
  appends the command to a list instead of running it; `expand_step` turns the Script
  step into that list as it turns a module use into its commands, and the job generator
  sorts them into the tile phase, kept images, the whole-image phase and the dataset
  steps like any steps. At run time no Python runs.
  ```python
  import evanalyzer as eva

  size = eva.param(5, name="Blur size")
  eva.load_channel(channel=0)
  for factor in (1, 3):                    # runs while recording
      eva.gaussian_blur(kernel_size=size * factor)
  eva.threshold(id="nuclei", …)
  eva.measure_object_shape(…)              # whole-image command: recorded like the rest
  ```
  records `Load Image Channel → Blur 5 → Blur 15 → Threshold → Measure Object Shape`.
  - **Every command**: tile, whole-image and dataset commands, and module uses
    (`eva.use_module("Nuclei", channel=0, …)`, its settings as keywords; expanded with
    its own scope as a module step is). `script` itself is refused ("a script can't
    contain a Script step").
  - **Same speed and results as steps, by construction**: the recorded list *is* a
    pipeline. Recording costs one Python run per job build (µs-ms; the preview builds a
    job per run). Acceptance: the job of a script equals the job of the same steps
    (commands, settings, phases, kept images, RAM plan), checked by test for every
    command; results equal on small images and on a whole slide.
  - **What Python may branch on**: params, constants, its own variables - everything
    known before an image is opened. The recording is deterministic (sandbox: no time,
    random, files), so the editor, the job generator, the server and the CLI record the
    same list. `import random` / `time` / `datetime`
    are refused by the check in stage 1.
  - **Random numbers and the clock (possible later, 2026-12-13)**: a new value on every
    run is what a user of `random` expects, and the recorder could take it as it is (the
    value is known while recording). Not in stage 1 (no use case yet). Conditions:
    - the recorded command list is saved with the analysis' results, so it can be looked
      up what ran (the project only holds `randint(1, 5)`, not the 3 that was drawn);
    - one recording per analysis: all images and everything in the job use the same list;
    - classes and measurement IDs must not depend on it - the editor, later steps and
      exports know them from another recording; the job check reports one that differs.
  - **The recorder doesn't depend on our interpreter** (decided 2026-12-13): a plain Rust
    type that takes a command, its settings, the images it refers to and the call's line
    stack, and returns a reference. No interpreter types (`Value`, `CallCtx`) in its
    API; the `evanalyzer` module of `script_module` is a thin layer on it, the Python
    bindings (R46) will be the second one.
  - **Refused with the line and reason**: anything that needs pixels or results -
    `img.mean()/min()/max()`, `.width/.height`, `dot`, `instance_count()`, a
    measurement value, a comparison of images (`img > 10`), arithmetic between an
    image and a number. Message: "line 7 needs the image's pixels - a script builds
    the pipeline; put the condition into a command (e.g. Exclude Image, Classify
    Objects)". Documented as a restriction in the user docs (see TODO for per-pixel /
    per-object Python and stage 2).
  - **Room for measured values (R56, R57)** (decided 2026-12-13): stage 1 refuses, with line
    and reason, everything the later stages give a meaning to, so adding them changes no
    script that works. Never silently true, false or skipped:
    1. **References aren't values**: `if img`, `while img`, `not img`, `img and …`,
       `bool(img)`, `==`/`<`/`>`/`in` with a reference and `img + 1` are errors (Python
       itself takes every object as true). Only `a + - * / b` between two images works
       (R55a).
    2. **Commands without a result image** (whole-image and dataset commands) return a
       "no result" value: it may be assigned, any other use is an error as in 1 - not
       `None`, which an `if` would silently skip.
    3. **Reserved names**: the functions for measured values (`eva.count`, `eva.value`,
       `eva.mean`, `eva.median`, `eva.min`, `eva.max`, `eva.sum`, `eva.std`,
       `eva.percentile`) exist and say "measured values aren't supported yet"; a test
       keeps command keys from taking one of them.
  - **Limits**: today's operation cap counts per recording instead of per tile; at
    most 10 000 recorded commands per Script step (a runaway loop says so at its line).

- **R55a Images as values.** A command returns a reference to its result image
  ("the image after line 4"), not pixels. The pipeline's model stays: commands work on
  the current image; `img=` picks another one.
  - The recorder turns references into memory slots itself: an image used later while
    another one is current gets an internal Store after the command that made it and a
    Load before the command that uses it; Image Math's second image (`a - b`, `a + b`,
    `a * b`, `a / b` between two images → Image Math with the second in a slot).
  - Internal slots are numbered from 2³¹ per job (never clashing with the user's
    `image_cache` slots) and are freed right after their
    last Load - the recorded list is straight, so the last use is exact. RAM: never
    more than the same steps with Image Cache steps.
  - `eva.image()` (the current image), `set_image(img)` (records a Load) stay;
    `channel(i)` goes - `eva.load_channel(channel=i)` is the one way (it returns the
    reference too).
  - Whole-image commands with an image input (Grow Regions) take `img=` as their kept
    image (`KeptSource::Memory` of its slot, `PipelineStep` when it is the current one).
    Whole-image commands without an image input refuse `img=`.

- **R55b What follows from recording**:
  - **Classes, measurement IDs, channels, citations, step roles** come from the
    recorded commands. Computed values are fine (`id=f"int_{ch}"` in a loop) - R18's
    "literal only" rule falls away except for the function names themselves. The
    Script step's own classes setting is gone (2026-12-13, read from the code, see R18);
    with the recording its classes are those of its commands
    (scripts were never released: no migration).
  - **Pipeline checks see the commands**: a pipeline with Input image *None* whose
    script starts with `eva.load_channel(...)` passes `loads_image` (the special case
    for Script steps added 2026-12-12 goes again); `pipeline_channels` /
    `check_pipeline_channels` record scripts as they expand modules.
  - **Order rule as for steps** (from R53): whole-image commands run after every tile
    command of the pipeline. A tile call recorded after a whole-image call is marked in
    the editor ("runs before line N, like a step after a measurement").
  - **The per-tile Script runtime goes**: `ScriptAlgorithm`, the per-thread compiled
    script cache, `check_tile_scope` (R51's tile hint becomes the phase marks below).
    `PipelineCommand::Script` never reaches `into_pipeline_step`.
  - **`print()`** (R48) runs once per recording - into the job's log, not per image;
    in the preview into the editor's Output.
  - **R20**: "Copy as Python" unchanged (now also whole-image and dataset commands and
    module uses as `eva.use_module`). "Convert to steps" works for every script: the
    recording is the step list (loops unrolled, params replaced by their values - the
    dialog says so); straight-line scripts stay the lossless case.

- **R55c Editor**:
  - The live check (R10) records the draft after parsing; a refusal or error is marked
    at its line. The recording also drives the gutter: each line gets the colour of the
    phase its commands run in (step role colours: tile / whole-image / dataset), and
    the head says "Records N commands" instead of R51's tile hint.
  - Command table (R11): every command, by category as in the Add-step list, plus
    `use_module` with the project's modules; the Images section shrinks to `image`,
    `set_image`, `show`.
  - `show(img, "label")` (R40) is recorded as a Show breakpoint at that place: in the
    preview it keeps that image (in a loop the last one, as today); nothing in an
    analysis.
  - **Debugger (R49, breakpoints plan C)**: each recorded command keeps the line stack
    of its call (line, and the lines of the own functions it was called from). A Stop
    or Show on a line is a breakpoint on every command recorded from it (in a loop: each
    time); the existing command breakpoints of plan C do the rest. Step over = to the
    next command of another line at the same depth, Step into = next command, Step out
    = next command outside the current function. The Variables panel shows the image
    references alive there (their images, from the slots) and the Python values as they
    were when that command was recorded (kept only while breakpoints are set).
  - Run to cursor (R47) = a one-off Stop on the cursor line's first command.

- **R55d Build order** (each step: narrow tests, user commits):
  1. Recorder in `core::algos::script`, without interpreter types: command functions record (references, internal
     slots + frees, Image Math for image operators), refusals with line, limits, the
     three rules that leave room for measured values; unit tests: script → expected command
     list, one test per refused use.
  2. Job integration: `expand_step` records Script steps (line stack on
     `ExpandedCommand`); classes / IDs / channels / citations / roles from the
     recording; per-tile runtime removed; tests: script job == steps job for every
     command, results equal (small images + whole slide).
  3. `eva.use_module`.
  4. Editor: check by recording, phase gutter + order mark, command table, `show` as Show.
  5. Debugger: line → command breakpoints, stepping, Variables.
  6. R20 for every script; user docs (restrictions); benchmark: recording time in the
     preview, analysis wall / CPU / peak RAM script vs. steps (small images + whole
     slide), idle RAM unchanged.

### Pipeline scripts: measured values (stages 2 and 3, later)

The recorder resolves every condition and loop whose values can be calculated without an
image. A measured value (`eva.count("nuclei")`) isn't one of them: it exists per image, and
on a whole slide only after its last tile.

- **R56 Stage 2: measured values for whole-image commands** (decided 2026-12-13; after
  stage 1). While recording, a measured value is a *known later* marker; the engine fills it
  in per image. No extra pass over the tiles, no image kept, no Python at run time.
  - **Conditions**: a plain Python `if`. The interpreter walks **both** branches when the
    condition is *known later* and records each command with its condition; `elif`,
    `else`, `and`/`or`/`not`, comparisons and nesting work. The engine decides in the
    whole-image phase, in order.
    ```python
    if eva.count("nuclei") > 50:
        eva.classify_objects(…)          # recorded: only if count > 50
    ```
  - **Formulas**: arithmetic with a *known later* value gives a formula, and a variable
    set differently in both branches becomes one (`count > 50 ? 100 : 200`). A number
    setting of a whole-image command takes it; the engine calculates it just before the
    command starts.
    ```python
    size = 100 if eva.count("nuclei") > 50 else 200
    eva.classify_objects(…, min_size=size)
    eva.classify_objects(…, min_size=eva.median("nuclei/area") * 0.5)
    ```
  - **Refused, with line and reason**: a tile command in such a branch or with such a
    setting (stage 3); classes, channels and measurement IDs from a measured value (the
    job needs them beforehand); dataset commands (tracking: they run once after all images,
    the value is per image); `while`, `range()` and other loops over one; `break`,
    `continue`, `return` and changes to lists or dicts of outside in such a branch.
  - **Checks at run time**: a formula's result outside the setting's range, or a
    measurement without a value, is an error of that image that names the line.
  - **Results**: the values used (conditions taken, calculated settings) are saved per
    image. A measurement in a branch not taken is empty for that image.
  - **Editor**: such lines are marked "decided per image".
  - **Pipeline editor**: the same for steps (T12, 1:1) - a condition on a step and a formula
    in a number field; needs its own design.
  - **Python bindings (R46)**: CPython's `if` takes one branch only, so the bindings have
    to rewrite the script before it runs (as TensorFlow's AutoGraph does); until then
    such an `if` is an error with that reason.
  - Acceptance: projects without measured values as fast and small as before, small
    images and whole slide.

- **R57 Stage 3: tile commands after a measured value** (possible later, only with a real use
  case). `if eva.count("nuclei") > 50: eva.watershed(…)`, `eva.threshold(…)` with a
  calculated value. Allowed for every image size or not at all, so a script doesn't work
  on one image and fail on the next; the editor warns about the cost:
  - **Small image (one tile)**: no second pass, but the image is held past the tile phase,
    where it is freed today - 16 MB for a gray 2048² image, per thread; to be measured.
  - **Whole slide**: the pixels are gone when the value exists, so the commands after it
    need **another pass over the tiles** per value (chosen 2026-12-13). Not every tile kept
    in RAM: only the time goes up, the RAM stays low. Only such scripts pay; tools whose
    commands each read the image themselves pay a pass for every pixel command.
  - **Values from a small pyramid level**: whole-image brightness values (mean,
    percentiles, an automatic threshold) calculated on a low-resolution level are known
    before the first tile, so tile commands can use them without another pass
    (`eva.threshold(…)` adapted to the slide's brightness). Approximate, so asked for
    explicitly, with a fixed level rule: the level must not depend on the computer. A
    small image uses its full resolution. Not for object counts or areas: small objects
    are gone at that level.
  - Loops over measured values (`while`) belong here: the script would have to wait for
    the value (run the list so far, continue with the real number), recorded per image.

### Export scripts

- **R21 Runners** (T4). An internal script gets exactly the same call contract as an
  external one: `--input <export folder>` (sees everything the entries before it wrote)
  and `--output <export folder>/<output>`, `sys.argv` filled the same way - so the
  exported `.py` runs unchanged with `python script.py --input … --output …`.
- **R22 pandas subset**: `read_csv`/`to_csv` (format 1/2 tables), `DataFrame(dict|list)`,
  column access, boolean masks, `.loc` (label + mask), `.iloc` (scalar/row), `assign`,
  `sort_values`, `groupby` (iteration, `agg`/`mean`/`median`/`sum`/`count`/`std`/`size`),
  `dropna`, `fillna`, `isin`, `between`, `str.strip/contains/startswith/replace`, `diff`,
  `cumsum`, `shift`, `rank`, `unique`, `nunique`, `value_counts`, `merge`, `concat`,
  `pivot_table`, `describe`, `to_list`, `len`, `.columns`, `.empty`, `pd.isna`,
  `pd.api.types.is_numeric_dtype`. Index: default range index + groupby keys only (no
  MultiIndex manipulation).
- **R23 matplotlib subset**: `pyplot` state API + `Figure`/`Axes`: `figure`, `subplots`,
  `add_subplot`, `plot` (format strings), `scatter`, `bar`/`barh`, `hist`, `boxplot`,
  `errorbar`, `fill_between`, `axhline`/`axvline`, `text`, `legend`, `set_*`
  (title/labels/limits/ticks/scale log), `grid`, `tight_layout`, `savefig` (`.png`
  with `dpi`, `.svg`), `close`. Unknown keyword arguments are refused, never ignored.
- **R24 Statistics** (phase 7): `scipy.stats` subset `ttest_ind`, `ttest_rel`,
  `mannwhitneyu`, `wilcoxon`, `f_oneway`, `kruskal`, `pearsonr`, `spearmanr`,
  `linregress`; `statsmodels` Tukey HSD maybe later. Results compared to SciPy in the
  conformance suite.

### Project file

- **R25 Script entry** (next schema version + migration step `language` → `runner`):
  ```json
  { "kind": "SCRIPT", "runner": "INTERNAL", "code": "import pandas as pd\n…", "output": "lanes" }
  { "kind": "SCRIPT", "runner": "PYTHON",   "file": "scripts/stats.py", "output": "" }
  { "kind": "SCRIPT", "runner": "R",        "file": "scripts/stats.R",  "output": "" }
  ```
  `code` only with `INTERNAL`, `file` only with the others (check error otherwise).
  No name field (Q6): the code sits in the entry like a Script step's `source`; an
  empty `output` means the automatic name `script` (`script_2`, … when taken), and
  the entry card shows the output folder as its title.
  `docs/exports.md` + `docs/reference/project.schema.json` updated.
- **R26** Pipeline Script step: the `source` setting holds Python; nothing else changes.
  An old Rhai text simply fails the check with its line (T2).

### CLI / server

- **R27** `export run` runs internal scripts without `--allow-scripts` (sandboxed, decided Q3);
  `script check <file|--project …>` prints the R3 report; remote workers run internal
  scripts without the `allow_scripts` switch (it stays for external ones).

## Architecture

```
gui ─┐
cli ─┼─ app ──── core ──── script        (new crate evanalyzer_script)
srv ─┘   │        │         ├─ lexer, parser (own, indentation-aware), AST + static check
         │        │         ├─ evaluator (tree-walking, Rc values, copy-on-write)
         │        │         ├─ builtins + stdlib subset (R2)
         │        │         ├─ pandas subset (columnar frames: f64 / i64 / bool / str + NA)
         │        │         └─ Host trait: modules, file sandbox, limits, docs for the table
         │        └─ `evanalyzer` module (R17), Script step
         └─ `matplotlib` module: figure model → layout → charts/svg.rs → resvg PNG
            `scipy.stats` module (R24), export runner (R21)
```

- **Native modules** are registered by the host (`core` registers `evanalyzer`, `app`
  registers `matplotlib.pyplot`, `scipy.stats`). Each module brings its functions'
  docs (signature, summary, category, snippet), so the **command table is generated**
  from what the use actually registers - it can't drift from what runs.
- **Plots** reuse the low-level parts of `crates/app/src/charts` (`svg.rs` builder,
  resvg rendering in `export.rs`): no new crate. Layout, ticks and style follow
  matplotlib's defaults (Q5), not the app's chart theme, so they are their own code;
  DejaVu Sans is embedded for plot text (~0.7 MB, Bitstream Vera licence, permissive).
  A figure is recorded and drawn only at `savefig`.
- **Values**: `Rc` + `make_mut` copy-on-write; images wrap today's
  `Arc<ImageContainer>` (`ScriptImage`). Liveness pass marks each name's last use;
  the evaluator drops the value there (R19).
- **Dependencies**: `regex` (already used), nothing else new. Rhai and its MPL
  transitive dependency `smartstring` leave `about.toml`.
- **RAM**: nothing allocated while idle; a per-thread compiled-script cache (as today).

## Command table

Generated from the registered modules (see Architecture), grouped like this:

| Use | Categories (top to bottom) |
|---|---|
| Pipeline script | **Commands** (every tile command as `eva.<key>(img, …)` with its settings - today's list), **Images** (`channel`, `image`, `set_image`, `show`, image maths), **Objects** (`instance_count`, …), **Step settings** (`param*`), **Python** (built-ins, `math`, `statistics`) |
| Export script (internal) | **Read & write** (`pd.read_csv`, `to_csv`, `Path`, `argparse` boilerplate), **Tables** (pandas subset), **Plots** (pyplot subset), **Statistics** (`scipy.stats` subset), **Python** (built-ins, `math`, `re`, …), **This export's files** (the tables the entries before it write, with their columns - inserts `pd.read_csv(Path(args.input) / "objects.csv")`) |
| Export script (Python file) | same as internal - a hint says the installed Python may offer more |
| Export script (R file) | **This export's files** only (with `read.csv(...)` snippets) |

## GUI

Design canvas https://claude.ai/artifact/FqsK8cFin1vkuR5kc5K9d1 - boards A editor
for a pipeline script, B editor for an internal export script with test run and a
"not in the app" problem, C Exports tab with the Script entry on *In the app*, D the
Python file / R file runners, the Script step in the steps panel and the
export-to-file dialog.

- The Exports tab keeps its three columns (exports list 300 px | export 520 px | entry
  panel 400-440 px). The Script entry's panel gets: runner segmented control
  *Internal | Python file | R file*; Internal shows a code preview card + *Edit script*
  (opens the editor) + output folder; file runners keep today's file picker and output
  folder plus *Open in editor*. The entry card's badge shows `Py` (internal: `Py` with
  a small "in app" mark), `Py file`, `R`.
- The editor stays a docked sheet (`InkDialogPlacement.sheet`) like today, wider
  (≥ 1100 px when room), code left, command table right (300 px), problems/test-run
  strip at the bottom.

## Conformance and tests

- Every interpreter feature has unit tests in the script crate (parse, check, evaluate).
- **Conformance suite** `tests/conformance/*.py` of the script crate: each script runs internally
  and - in dev/CI only, never shipped - in CPython with pinned pandas/matplotlib/SciPy
  versions; printed output and written CSVs must match (floats with a relative
  tolerance). Plots compare the recorded figure model (artists, data, limits, labels),
  not pixels. The lane script from the 2026-12-10 discussion is the first case.
- Today's Rhai Script step tests are ported 1:1 to Python.
- Editor helpers (lexer, indent, check, snippets) keep unit tests like today's
  controller.

## Benchmarks (acceptance)

Release build (`cargo build-linux`), old/new alternated, one thread per image:
- Script step vs. Rhai (phase 2) and vs. the same pipeline as steps: many 1024²-2048²
  images + one whole slide; wall, CPU, peak RAM. Straight-line script ≤ steps + noise,
  and ≤ Rhai. A slowdown or more RAM on small images rejects the phase.
- Export: lane script on the blot test data and a 100k-object table: wall + peak RAM,
  internal vs. CPython (information, no gate).
- Idle RAM of the app unchanged.

## Phases

| Phase | Content | Done when |
|---|---|---|
| P1 | script crate: lexer, parser, static check, evaluator, built-ins, limits, sandbox host trait, line hooks for the debugger (R49) | language unit tests + first conformance scripts (no pandas) pass - *built 2026-12-11* (`crates/script`, 59 tests, 8 conformance scripts vs CPython 3.13) |
| P2 | Script step on Python (`evanalyzer` module with command functions R17a, print → log R48, tile check R51, liveness, param reading, citations), Rhai removed | ported tests pass, benchmark gate met, `about.toml` without smartstring - *built 2026-12-11* (Rhai and smartstring gone; tests in `crates/core/src/tests/script_*.rs`; same speed and RAM as Rhai, loops ~7 % faster - BENCHMARK.md "Script step: Python instead of Rhai") |
| P3 | Reusable editor (+ debugger R49, tile hint R51, run to cursor R47 last): Python lexer/indent/guides/check/find/format, command table generated per use, export to `.py`, completion / signature / hover / quick fixes / editing comforts (R28-R32), templates (R34), draft preview (R35-R41), steps fold (R43); used by the Script step | gui tests, looked at live with blur on - *step 1 built 2026-12-11*: reusable `CodeEditorPanel` + `code_editor_controller` (use `pipeline-script`), editing keys R8, guides + end markers R9, live check with every problem in gutter and under the token R10, find + format R13, own undo history (Slint's resets on every helper edit); *step 2 built*: command table generated from the module + built-in docs, by section (R11), Save as .py with run block (R12, R45), templates (R34, `code_editor_controller/templates/*.py`); *step 3 built*: completion (R28: module, image members, names, built-ins, keywords, a call's unused keywords), signature of the call at the cursor (R29), F1 documentation instead of hover (R30: a hover area would take the editor's clicks), quick fixes on Ctrl+. (R31: suggested name, `eva.` prefix, missing import, remove unsupported line), Esc no longer closes the editor; *step 4 built*: R32 comforts - brackets and quotes close by themselves (wrap a selection, step over the closer, `"""`), matching bracket boxed, Alt+↑/↓ move lines, Ctrl+Shift+D / Ctrl+Shift+K duplicate / delete lines, replace (Ctrl+H, case + regex, `$1` groups), Ctrl+G go to line, Ctrl+wheel code size (user setting `editor.fontSize`), Ctrl+K key list; *step 5 built*: draft preview (R37: the editor's text runs in the preview's own copy of the settings, never in the project before Apply; Cancel runs the applied script again; pill "draft, not applied"), R38 (600 ms pause, check must pass, only code changes - not comments, blank lines, spacing - run; a new edit stops a running preview; Ctrl+Enter / Preview at once), R39 (check fails: nothing runs, pill "outdated"), R41 footer (typing, running + Stop/Esc, failed + Go to line, up to date, stopped, auto preview off + Turn on; time/objects not shown); *step 6 built*: R36 compact sheet 560 px - the function list a rail beside the code, its list slides over the code (click, Ctrl+Shift+C, Esc closes), the sheet's right edge dragged (480-1400 px) or Wide (900 px, list beside the code) is remembered (user setting `editor.width`), Peek (Alt held alone or the eye button held) fades the sheet; R43 steps fold to a 48 px rail (numbers with category stripe, edited step lifted, pipeline name upright), caret / Ctrl+B shows the steps until the next move in the code (the sheet moves beside them, not over them), the pill and the stack bar sit beside the sheet while there is room; *step 7 built*: R40 - while the editor is open and no breakpoint is set, the preview takes a snapshot at the edited step; `show(img, "label")` keeps its image only there (one per call site, a loop replaces it; nothing in an analysis), sent with the breakpoint tile (protocol 82); chips "Script shows: Result | label · line N" on the image and a ◉ in the gutter pick the image the compare shows next to the original (Compare is how this app views a step: switched on, divider in the middle of the image beside the sheet); closing the editor drops the snapshot and the chips; *step 8 built*: R51 - the editor head says "Runs on the whole image (W × H)" or "Runs per tile (4096 × 4096) - the image is W × H" (analysis tiles, `MAX_TILE_SIZE`); whole-image commands were already refused by the check and marked in the gutter with their message; *step 9 built*: R49 part 1 - a click on a line number sets a Snapshot line breakpoint (drawn like a step's snapshot: the number on an amber pill), again clears it; kept per script while the app runs, never in the project; the preview's breakpoint at the edited step carries the lines (`BreakpointSettings::lines`, protocol 83), the interpreter pauses there only then and the image variables become chips "name · line N"; lines stay at their number when lines are inserted above; *step 10 built*: R49 part 2 - a click on a line number goes none → Stop (red pill) → Snapshot (amber) → none like a step's breakpoint; at a Stop line a local preview pauses before the line on the script's thread (cancel still ends it): the image the step works on in the viewport, the image variables as chips, the paused line marked (band; the footer a pause sign), a Variables panel (name, type, value cut to 200 characters; an image row picks it for the compare), footer Continue (F5) / Step over (F10) / Step into (F11) / Stop (Shift+F5, also cancels the preview); a remote preview never pauses (its Stop lines snapshot); *step 11 built*: R47 run to cursor on **Ctrl+F10** (Ctrl+Enter stays "preview the draft now"): a one-off Stop at the cursor's line - from no pause the draft runs and pauses there once, while paused the script steps on by itself to that line (a Stop line on the way halts it first); the key list (Ctrl+K) names the debugger keys; a remote preview takes the line as a snapshot. P3 done |
| P4 | Stdlib subset (R2) + pandas subset (R22) | conformance tables match CPython - *built 2026-12-11*: `math`, `statistics`, `re` (regex crate), `json`, `csv`, `os`/`os.path`/`pathlib`, `argparse`, `sys`, `warnings` (`register_stdlib`, files only through the host sandbox); 7 stdlib conformance scripts match CPython 3.13. pandas (`register_pandas`): Series/DataFrame on typed columns (int/float/bool/str + NA), numpy-exact reductions (pairwise sum, nanvar, `_lerp` quantile; groupby Kahan/Welford), masks, `loc`/`iloc`, groupby (agg/transform/quantile/iteration), merge/concat/pivot_table/describe, read_csv/to_csv, pandas' printing of frames and series; `apply` and other per-row Python callbacks refused. 4 pandas conformance scripts match pandas 2.2.3. Pipeline scripts get `math` and `statistics` too (decided 2026-12-11; `register_math_statistics`, in the function table as sections Math / Statistics, completion, signature, F1 and an *Add `import math`* quick fix) - not `re`/`json`, which belong to export scripts |
| P5 | matplotlib subset (R23) on `charts` | figure-model conformance + visual check - *built 2026-12-11*, differing from the architecture sketch: the figure model, layout (MaxNLocator, ScalarFormatter with offset, log decades, margins + sticky edges, tight_layout, `bbox_inches="tight"`, legend `best`) and SVG writer live in the script crate (`register_matplotlib`), text measured with a generated DejaVu Sans advance table; PNG goes through `Host::render_png`, which the app implements with `app::charts::export::plot_png` (resvg + DejaVu Sans) - wired into a host in P6. Looked at as PNG (line/legend/grid, 2×2 bars + error bars + hist + boxes + log errorbar + fill, categories + offset, shared y, scatter). Figure-model conformance: `tests/conformance_matplotlib/` with `figdump.py` for real matplotlib; 3 scripts match matplotlib 3.10.9 (axes positions within 0.01: matplotlib measures text in hinted pixels) |
| P6 | Export runners (R21, R25 schema + migration), Exports tab UI, editor use for exports, test run (R14) with variables (R33) and auto rerun (R42), CLI/server (R27), `docs/exports.md` | lane script runs internally from the Exports tab and the CLI; exported `.py` runs in CPython with the same CSV - *built 2026-12-11*: schema 7 (`language` → `runner` INTERNAL\|PYTHON\|R, `code` for INTERNAL), `app::exports::internal_script` (sandboxed host: reads below `--input`, writes below `--output`; no trust prompt; skipped only with `--no-scripts`), automatic output folders `script`, `script_2`…; Exports tab "Runs: In the app \| Python file \| R file" with a code card; editor use `export-script` (check, pandas/matplotlib table with `pd`/`plt`, alias quick fixes, 3 templates checked against CPython); test run in the editor (entries before it once into a temporary folder, Output/Files/Variables strip, auto rerun after 600 ms only while a run takes < 1 s, local only, folder deleted on close); CLI `script check <file.py> [--pipeline]`. Acceptance: `crates/app/tests/conformance_exports/lanes.py` (lane numbering + normalisation to lane 1) prints and writes byte for byte what CPython + pandas 2.2 does |
| P7 | `scipy.stats` subset (R24) | matches SciPy within tolerance - *built 2026-12-11*: `register_scipy` in the script crate (`scipy/special.rs`: Lanczos log-gamma, incomplete beta and gamma by DLMF continued fractions/series; `scipy/stats.rs`: the nine tests with SciPy 1.18's statistics, exact Mann-Whitney (Gaussian binomial counts) and signed-rank distributions, Wilcoxon permutation test over all sign patterns with ties or zeros (≤ 13 values), tie and continuity corrections, `alternative`, `nan_policy`, `method`); results unpack and show like SciPy's (`TtestResult(statistic=np.float64(…), …)`); `zero_method` other than `wilcox`, `axis`, permutations refused. Checked against an independent plain-Python reference (numeric integration, enumeration) within 1e-9; `tests/conformance_scipy/` (3 scripts, 39 printed lines) matches CPython + SciPy 1.18.1 to the 10 printed digits |
| P8 (later) | steps ↔ script conversion (R20), seaborn subset, time per line (R50), script libraries (R52) | - *R20 built 2026-12-11* (pulled forward; canvas B): every tile command round-trips steps → Python → steps with the same settings (`tests/script_convert.rs`); seaborn not planned (decided 2026-12-11: random bootstrap intervals, little over matplotlib); R50 not needed, nice-to-have in TODO (2026-12-11) |
| P9 (later, own project) | Python bindings (R46): pip package, `.pyi` stubs, `run_script_main` (R45) | an exported pipeline script gives the same objects in CPython as in the app |
| P10 | Recording scripts (R55, stage 1): build order R55d | script job == steps job for every command, same results on small images and a whole slide, benchmark gate met - *built 2026-12-13*, see [script_engine.md](script_engine.md); differing from the plan: a line breakpoint acts after the line's commands, internal slots are numbered per job |

The user reviews and commits each phase.

## Questions answered (review 2026-12-10)

- **Q1 Crate name** - decided: `evanalyzer_script` (`crates/script`). Doesn't clash
  with Python bindings later; today's `core::algos::script` module (the Script step)
  stays and uses the crate.
- **Q2 Channel numbers** - decided: the same numbers the UI shows (0-based today; to be
  checked once in P2 against the channel list and the 0…9 channel shortcuts).
- **Q3 Trust prompt** - decided: internal scripts never ask (sandboxed, R4); Python and
  R files keep today's trust rules.
- **Q4 Operation cap** - decided: pipeline scripts keep today's cap (1 000 000
  operations per tile); export scripts have **no operation cap** - only Stop / cancel
  and a server's job time limit, like an external script today.
- **Q5 Plot look** - decided: **look like real matplotlib** - its default colour cycle,
  sizes, margins, tick placement, white background and DejaVu Sans (embedded,
  permissive licence), so a plot looks the same internally and in real Python.
  `plt.rcParams[...]` styles it. Checked by rendering the conformance plots in both and
  comparing them side by side (visual review, no pixel gate).
- **Q6 Name of an internal script** - decided: no name field (see R25).

## Risks

- **pandas semantics** (index alignment, dtype rules, NA handling) are the largest
  source of silent differences → keep the index model minimal (R22), refuse what isn't
  modelled, lean on the conformance suite.
- **Editor in Slint**: indent guides and gutter markers over a `TextInput` follow
  today's highlight-layer trick (monospace layers); large scripts may need the layers
  limited to the visible lines - measure typing latency on a 2 000-line script.
  Popups (completion, signature, hover) are placed from `cursor-position-changed` /
  the monospace grid; completion must answer within one frame (static analysis is
  incremental per edit or debounced, measured on the 2 000-line script).
- **Preview cost while typing**: a preview per pause may run often - the gates (check,
  token-stream compare, cancel) keep it to real changes; measure CPU while typing on a
  whole slide with auto preview on.
- **Scope creep**: every new function is added only with a conformance test and a
  real user script asking for it.
