# Plan: one breakpoint mechanism for pipeline steps and script lines

Status: built 2026-12-12 (steps 1-6, protocol 84). Since scripts record their pipeline
(2026-12-13, R55), a script line works like a step: the run pauses **after** the commands
recorded from it, not before the line, and no Python runs at a pause. The parts below about
the interpreter's `pause` hook are history; see [script_engine.md](script_engine.md). Canvas "Debugging: buttons, breakpoints, pipeline steps"
(boards A, B, B-try, C).

## Why

Breakpoints work in two different ways today, and users can't tell them apart:

- **Pipeline steps:** one breakpoint for the whole app (`Option<BreakpointSettings>`), on one step.
  - *Stop* returns early from `Pipeline::run_commands` and sends the step's image. The tile's output is
    thrown away, so the preview ends there and there is no way to go on.
  - *Snapshot* sends the image and runs on.
- **Script lines (R49):** a *Stop* line pauses the run. The script's thread waits on a
  `DebugSession` for an answer: continue, step over/into/out, or stop (cancel also ends the wait).
  A *Snapshot* line keeps the image variables as chips. The lines travel inside the step breakpoint
  (`BreakpointSettings::lines`), so they only work together with it.
- **The click cycle:** both use none → Stop → Snapshot → none on the number, which nothing explains.

The goal is one mechanism, the script's, for both. A breakpoint is a place (a step, a step inside a
module, or a line in a Script step) and a kind (**Stop here** or **Show here**). Stop always
pauses; you can step on from there, also from step to step. Show always keeps the image to compare
and runs on. The old early-return Stop goes.

## Decisions taken (2026-12-12)

- **A1, built:** debugger buttons with the usual icons: continue, step over, step into, step out
  (new, Shift+F11), restart (Ctrl+Shift+F5) and stop. A click on a line number ends a pause and runs
  the preview again after 350 ms, also with auto preview off.
- **B2:** one click per breakpoint, like VS Code and Zed (canvas
  https://claude.ai/artifact/3j9urjS9p5ktPnzyrQjfT5, option A, 2026-12-12): a click on an empty
  number (script line or pipeline step) sets a Stop, Alt+click a Show, a right-click opens a small
  menu (Stop here · Click / Show the image here · Alt+click / Remove); the hover tip names the three.
  A click on a number that has a breakpoint removes it. The kind is a mark beside the number, not a
  coloured number: a red dot for Stop, an amber eye for Show. No click cycle.
- **C:** steps and lines share one model, one store and one pause mechanism (below). The old step
  breakpoint (one per app, Stop ends the preview) is removed.

## Decisions taken (2026-12-12, second round)

- **Several Stops, one Show.** Any number of Stop breakpoints; Continue (F5) runs on to the next one.
  Only one Show at a time - the compare shows one image beside the original, and each Show copies a
  tile. "Show here" elsewhere moves it; the menu says from where ("Show here - moves it from step
  3"). `eva.show()` calls in the code stay apart (part of the script, kept while the editor is open).
- **Steps and lines mix.** One run order: the pipelines in their order, the steps in theirs, a Script
  step's lines inside its step. Continue goes to the next Stop in that order, a step or a line.
- **Hidden breakpoints are marked from outside.** A closed module with breakpoints inside keeps its
  ring; a Script step with line breakpoints gets the same ring and a tip ("Stops at lines 4, 9 · Show
  at line 6").
- **Line breakpoints work with the editor closed.** A pause at a line opens the editor on that line.
- **Overview in the floating bar.** The bar shows the count ("2 stops · 1 show"); its menu lists each
  by place ("after 3 · Threshold", "Script (step 5) · line 9") to jump to or remove, plus "Remove
  all stops" and "Remove the show". No breakpoints panel.
- **Debugging scrolls along.** While paused the editor keeps the paused line in view.
- **Export scripts get their own editor.** The export script editor is its own instance, a modal
  dialog (canvas "Export script editor"), not the docked pipeline editor.

## Model

- `Breakpoint { place: BreakPlace, kind: BreakKind }` with `BreakKind::{Stop, Show}`.
- `BreakPlace { pipeline_id, path: Vec<StepId>, line: Option<u32> }`.
  - `path` is the step, then its id inside a module, and so on, as `step_id` + `inner` are today.
  - `line` is set for a Script step's line.
  - A step place means *after* the step, as today.
- **Store:** any number of breakpoints, in the GUI's RAM per project while the app runs, not in the
  project file (as now). Step and line breakpoints go into one store, replacing `breakpoint` +
  `script_line_breaks`. A breakpoint whose step is removed goes with it (as today).
- **Preview request:** `PipelineTask` / `start_preview` carry `Vec<Breakpoint>` instead of
  `Option<BreakpointSettings>`, plus one `DebugSession` only when one of them is a Stop (or run to
  cursor asks for one). A Show never pauses. The R40 snapshot at the edited step
  becomes a Show breakpoint that the editor adds while it is open.
- **One session per preview** (`DebugSession`, extended):
  - `stops_at(place)` and `run_to(place)`;
  - `wait(paused, cancel)` → Continue / StepOver / StepInto / StepOut / Stop.
  - The answer means, at a step pause:
    - StepOver: pause after the next step at the same level.
    - StepInto: on a module, the module's first step; on a Script step, its first line (the code
      editor opens on it).
    - StepOut: after the enclosing module, or from a script line to after its step.
  - At a line pause the answers stay as they are; StepOut at the script's top level goes to after the
    step.
- **Paused** (`ScriptPaused` → `Paused`): the place, the image, segmentation and instances (what a
  step Stop sends today) and the tile. For a line pause also the variables and their images.

## Executor

- **Hook:** `Pipeline::run_commands` gets the preview's breakpoints of this pipeline and the session,
  instead of `breakpoint_step` + `snapshot_mode`. After each command:
  - **Show at this place:** capture as today's Snapshot and run on.
  - **Stop at this place, or stepping asks for this step:** report and wait on the session, on this
    tile's thread, as a script line does.
  - **Stop answered:** the run ends with `Cancelled`, as the script's Stop does. No early return
    with a half result any more.
- **Script lines:** the interpreter's `pause` hook asks the same session. Show lines are kept as
  today; Stop lines and stepping as today.
- **Whole-image preview:** breakpoints are ignored.
- **Whole-image commands** (added 2026-12-13; Classify, Voronoi, Measure, … - steps and script
  lines): a Stop pauses after the command, when every tile is done. The pause has the objects
  (`Paused::objects`) and the breakpoint tile's last image (`DebugView`). A step or line with both
  kinds of commands ends after its last whole-image one; its Show stays at its last tile command,
  as that has the image. A Show on a whole-image command alone has the tile's last image.
- **Tiles:** only the first breakpoint tile (the visible one nearest the centre) pauses, as for
  scripts today. The other tiles run through and keep their Show images (as `breakpoint_tiles`
  says). Results and objects of a paused preview are not shown until it ends.
- **Modules:** stepping into a module needs every command of an expanded module to know its path.
  The job generator gives the commands of preview jobs their path (today only the one command with
  the breakpoint gets `INNER_BREAKPOINT`). Analyses keep their commands as now.
- **Analyses:** no breakpoints and no session, so the hook is one check of an `Option` per command.
  Measure it (below).
- **Server:** a preview on a server can't wait. There a Stop works like Show, as script lines do
  today. The protocol carries the breakpoint list: `PROTOCOL_VERSION` 84.

## GUI

- **Pipeline steps:** B2 menu on the number; red dot or eye beside it.
  - A module that is closed and has a breakpoint inside keeps its ring and tip.
  - While paused at a step: that row amber ("paused after this"), the next step ringed, steps already
    done with their time.
- **Script gutter:** the same B2 menu and marks as the steps.
- **Debugger buttons:**
  - In the code editor, the A1 row in the Variables head, as now.
  - For a pause at a step: the same buttons in a floating bar over the image (board C, decided),
    blurred like every floating surface.
  - Keys F5 / F10 / F11 / Shift+F11 / Shift+F5 / Ctrl+Shift+F5 work in both.
- **Chips over the image:** one list of what Show kept, e.g. "after 3 · Threshold", "img · line 6",
  "mask · show()". It replaces the step's single snapshot plus the script chips. A chip picks the
  image the compare shows.
- **Changes:** a change of a setting, of a breakpoint or of the code ends a pause at once (an
  outdated pause holds the worker, see 848e997c) and runs again.
  - A breakpoint click always runs again, as the A1 fix does for lines.
  - A setting change follows auto preview.

## Removed

- `BreakpointMode::Stop`'s early return in `run_commands`, `PipelineResult::breakpoint_hit`, and
  discarding the tile's output on a Stop.
- `BreakpointSettings` (`mode`, `lines`, `inner`) → `Breakpoint` / `BreakPlace`.
- `script_lines` on the pipeline.
- `breakpoint-pipeline-id`, `breakpoint-step-id`, `breakpoint-mode` and the click cycle in
  `pipelines.slint` (`toggle-breakpoint-at`), and the separate `line-breaks` / `line-stops` cycle in
  `script_draft.rs`.

## RAM and speed

- **RAM:** a pause holds one tile's image, segmentation and instances, the same as a step Stop holds
  today. A Show copies the image where it is set, as a Snapshot does today. Nothing is held when no
  breakpoint is set.
- **Speed:** the preview without breakpoints and every analysis stay as fast as now.
  - Measure before and after, on many 1024² to 2048² images and on a whole slide, with the release
    build (`cargo build-linux`), alternating old and new.
  - Report wall time, CPU time and peak RAM. A slowdown rejects the change.

## Build order

1. **Model and store:** `Breakpoint` / `BreakPlace` in `cfg`, the GUI store (steps and lines), the
   B2 menu and marks for steps and script lines. The executor still gets the old form, converted.
2. **Core:** a breakpoint list in the job; Show at steps from the list; the session waits at step
   Stops; the early return goes; protocol 84.
3. **Stepping at steps:** Continue / Next step / Stop / Restart, the row marks, the floating bar and
   the keys.
4. **Into and out of modules:** paths for the commands of preview jobs.
5. **Into and out of Script steps:** one session from the step into the script's lines and back.
6. **Clean up:** remove the old types and fields; update the docs (`docs/server.md` if it names the
   protocol; plan R49 / R40 marked as superseded by this one).

Each step: narrow tests (`cargo test -p <crate> --lib <filter>`), clippy, a look in the running app
with blur on, and a commit after the user's yes.

## Tests

- **core:**
  - A Stop at a step pauses and Continue finishes the run with full results.
  - Stop ends it as cancelled.
  - A Show at a step keeps the image and changes no result.
  - Next step pauses after the following step.
  - Into a module pauses at its first inner step; Out pauses after the module.
  - Into a Script step pauses at line 1; Out pauses after the step.
  - Only the first breakpoint tile waits.
  - A cancel ends a wait.
- **gui:**
  - The B2 menu sets Stop or Show; a click on a set number removes it.
  - Steps and lines live in one store; removing a step drops its breakpoints.
  - A Stop added or removed while paused joins the running session (no new run, a running script
    re-reads its Stop lines after each pause); a Show change ends the pause and runs again.
  - A pause at a line (or Into a Script step) opens the code editor on that step; the editor scrolls
    along with the paused line.
  - The debugger toolbar sits at the foot of the steps panel or the code editor (whichever is shown)
    as soon as a breakpoint is set (no floating bar). Nothing waiting, ▶ (F5) starts the preview and the
    step buttons are off; with auto preview off a breakpoint change no longer runs the preview itself.
  - Marks sit left of the numbers; hovering an empty number shows a faint dot; a module or Script step
    with breakpoints inside gets a hollow red dot. The editor's Variables are hidden until the toolbar's
    ▦ shows them.
  - The export script editor is its own instance (`ExportEditorState`), a modal dialog over the
    Exports tab.
- **app / remote:** the breakpoint list round-trips on the wire; on a server a Stop shows.

## Answered (2026-12-12)

1. **Debugger buttons for a step pause:** a floating bar over the image (board C).
2. **Whole-image preview:** breakpoints are ignored there.
3. **Only a Stop pauses.** A Show is only a snapshot of the image at that point, and the run goes on.
   A session exists only when a Stop is set (or run to cursor asks for one).
