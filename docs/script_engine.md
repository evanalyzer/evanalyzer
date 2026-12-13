# Script engine

How Python scripts run in EVAnalyzer: the interpreter, and how a Script step records the
commands of its pipeline. For developers working on
`crates/script` and `crates/core/src/algos/script`.

**Status (2026-12-13).** The interpreter and recording (R55) are built. Measured values and
the Python bindings are planned later. Requirements and decisions are in
[python_scripting_plan.md](python_scripting_plan.md) (R55-R57).

- [In short](#in-short)
- [Parts](#parts)
- [The interpreter](#the-interpreter)
- [How commands get into Python](#how-commands-get-into-python)
- [How a pipeline runs](#how-a-pipeline-runs)
- [Recording](#recording)
- [The editor and the debugger](#the-editor-and-the-debugger)
- [Measured values (planned later)](#measured-values-planned-later)
- [Python bindings (planned later)](#python-bindings-planned-later)
- [Where to find what](#where-to-find-what)

## In short

- Scripts are written in a subset of Python 3. Our own interpreter in Rust runs them; no
  Python installation is involved. What it runs, CPython runs the same. What it doesn't
  support is refused before the run, with the line and the reason.
- Scripts don't process pixels themselves. They call pipeline commands
  (`eva.blur(...)`), which are compiled Rust. Python adds loops, branches, functions and
  arithmetic around them.
- The Python of a Script step runs once, when the job is built, and *records* the commands.
  The engine then runs them like normal steps: same speed, same results, every command.

## Parts

| Part | Job |
|---|---|
| `evanalyzer_script` (`crates/script`) | The language: lexer, parser, check, interpreter. Knows nothing about images or pipelines. |
| Modules | What a script can import. The program embedding the interpreter registers them. |
| `Host` (trait) | The interpreter's only way to the outside: `print`, files, cancelling, debugger pauses. |
| Script step (`core::algos::script`) | Registers the `evanalyzer` module and records the script for a job. |
| Export scripts (`app::exports::internal_script`) | The second user of the same interpreter, with other modules. |

The two uses differ in what they register:

| | Pipeline script | Export script |
|---|---|---|
| Modules | `evanalyzer`, `math`, `statistics` | standard library, pandas, matplotlib and SciPy subsets |
| Files | none | reads below `--input`, writes below `--output` |
| Operation limit | 1,000,000 per run | none |
| Memory of its lists and texts | 64 MB per run, also those dropped again | none |
| Call depth | 64 | 200 |

A script can only do what a registered module offers. There is no `open`, `eval`, network,
clock or `random`. Both uses can be cancelled.

## The interpreter

![What the interpreter does: from text to a tree, walking the tree, and calling Rust functions](images/script_engine/interpreter.svg)

**Prepare, once.** `compile(source, &modules)` returns a `Program` or the list of problems:

1. The **lexer** cuts the text into words and turns indentation into block markers.
2. The **parser** builds the syntax tree. Python outside the subset (`class`, `yield`,
   decorators, …) is refused here.
3. The **check** (`resolve`) looks up every name, import and call. Each variable gets a
   numbered slot, so nothing is looked up by name during the run.

The editor uses the same check, so it reports exactly what a run would refuse.

**Run, any number of times.** `program.run(&mut host, &modules, &options)` walks the tree,
statement by statement. There is no bytecode and no machine code: the expensive work is in
the commands, which are already compiled.

**Values** are Rust values with Python's behaviour. Lists and dicts are shared (after
`b = a`, `b.append(1)` also changes `a`). Integers have 64 bits; an overflow is an error
instead of a silently different result. A variable's value is released at its last use, so
nothing is held longer than needed.

## How commands get into Python

The `evanalyzer` module is generated from the list of pipeline commands; a new command
becomes a function without extra code. `eva.gaussian_blur(kernel_size=5)` goes through
these steps:

1. The interpreter finds the registered Rust function and passes it the arguments.
2. The arguments are checked and applied to the command's default settings. The names are
   those of the step's settings in the app (`size.width` becomes `size_width`).
3. The result is a `PipelineCommand`, the same type a step in the project has.
4. The recorder (`script_recorder`) **appends it to the list** and returns a reference to
   the image it will make. No pixel is touched.

All functions with their settings, defaults and ranges are in the generated
[script reference](reference/script_reference.md).

Settings of the script itself come from `eva.param(...)`, `param_class`, `param_channel`
and `param_choice`. They must be at the top level with a plain default value, so the app can
show them as settings of the step without running the script.

## How a pipeline runs

Scripts make sense only against this background, so here is a pipeline without one:

![A pipeline of steps: project, job build and run](images/script_engine/pipeline_steps.svg)

- **Job build, once per job.** `expand_step` turns each step into commands (a module into
  several). The job generator sorts them by where they run.
- **Tile commands** (Blur, Threshold, …) run first, tile by tile. Images up to 4096 × 4096
  pixels are one tile. The pixels of a tile are freed when it is done.
- **Whole-image commands** (Measure, Classify, …) run after the last tile, on the objects
  of all tiles.
- **Dataset commands** (tracking) run once after all images.

So the order in the project isn't always the order of the run: a Blur below a Measure step
still runs before it.

## Recording

The script runs **once, when the job is built**, without an image. An `eva` call appends
its command to a list. `expand_step` puts that list in the place of the Script step, as it
does for a module. At run time there is no Python.

Until 2026-12-13 a Script step was one tile command that ran its Python in every tile. The
pictures below compare the two.

### What happens to the Python code

![A loop traced line by line, before and with recording](images/script_engine/python_code.svg)

Variables, loops, branches and functions are worked through as always. The list only holds
their outcome: `kernel_size=size * f` is recorded as the number it has at that moment. This
technique is called *tracing*; it isn't a JIT compiler, as no code is generated.

### A pipeline with only a script

![A pipeline with only a Script step, before and with recording](images/script_engine/script_only.svg)

### Steps and a script mixed

![Steps and a Script step in one pipeline, before and with recording](images/script_engine/mixed.svg)

### What follows from it

- **Same speed and results as steps**, because the recorded list *is* a pipeline. The
  acceptance test (`tests/script_job.rs`) compares the job of a script with the job of the
  same steps, for every command.
- **Every command works**, including whole-image and dataset commands, and modules with
  `eva.use_module("Nuclei", ...)`.
- Classes, measurement IDs, channels and citations come from the recorded commands.
- **Images become references** ("the image after line 4"). If a script uses an earlier
  image again, the recorder stores it in an internal memory slot (numbers from 2³¹, apart
  from those of Image Cache steps) and frees it after its last use.
- **The order is that of steps**: a tile command written below a whole-image command still
  runs before it.
- **Measurement IDs** may be left out: the recorder names them in the order of the script
  (`threshold_script_01`). Two Script steps in a project then need an `id` of their own in
  one of them, as the same name twice is refused.
- Each command remembers its line, for errors and breakpoints.
- A script records at most 10,000 commands, so a loop without end is an error.

### What a script can't do while recording

There is no image yet, so a script can only decide on what it can calculate without one:

| Code | Works? |
|---|---|
| `if size > 3`, `for ch in (0, 1, 2)`, own functions, params | yes |
| `a - b` with two images | yes, recorded as Image Math |
| `img.mean()`, `img.width`, `img * 0.5`, `img > 10` | no, needs pixels |
| `if img:` | no, a reference is neither true nor false |
| `if eva.count("nuclei") > 50` | not yet, see below |
| `random`, `time` | no, every recording would give a different list |

As with steps, a script that keeps the mask of a threshold and loads it later gets it back
as an image; what a Morphological command then works on is the same as after an Image Cache
step.

Everything refused gives an error with its line, never a silent result. That way later
stages can allow more without changing what existing scripts do.

## The editor and the debugger

- **The check** records the draft after every change, with the step's values and the
  project's modules (`script_outline`). So it reports exactly what a run would refuse, also
  inside functions and loops, and the head shows how many commands the script records.
- **The gutter** has a colour per line for when its commands run: tile, whole image, or
  once after all images. Image Cache and Save Image lines are grey, as in the step list. A gap
  in the colour marks a line that runs before one above it.
- **Breakpoints** act in the preview's run, not while recording. A breakpoint on a line
  belongs to the commands recorded from it, and the run pauses **after** them. Lines without
  a command have no place in the run; a breakpoint there acts at the next line that has one.
  Whole-image commands (Classify, Measure, …) pause too: after the last tile, so after the
  tile commands written below them. The viewport then shows the whole image's objects as
  they are at that point, over the tile's last image. A line with both kinds pauses once,
  after its last whole-image command. Commands that run once after all images never pause.
- **Variables** shows the Python values as they were when the command was recorded, and the
  images that are still in memory.
- **Convert to steps** writes the recorded commands as steps. Plain scripts keep their
  comments as notes; loops and params are replaced by what they gave.

## Measured values (planned later)

A measured value, such as the number of nuclei, exists per image and on a whole slide only
after its last tile. By then the pixels are gone.

| Stage | What it allows | Cost |
|---|---|---|
| 2 (R56) | `if` on a measured value, and settings calculated from one, for **whole-image commands**. The recorder notes both branches or the formula; the engine decides per image. | no extra pass over the tiles |
| 3 (R57) | The same for **tile commands**, and loops over measured values. | whole slide: another pass over the tiles per value; small image: the image is held longer |

```python
# Stage 2
size = 100 if eva.count("nuclei") > 50 else 200
eva.classify_objects(min_size=size)
```

Scripts without measured values pay nothing for either stage.

## Python bindings (planned later)

A pip package could offer the same `eva` functions in real Python. The recorder isn't part
of the interpreter, so both can use it:

![The same recorder behind our interpreter and behind CPython](images/script_engine/python_bindings.svg)

The same script then gives the same list, with one exception: real Python has `random`,
the clock and files, which can make the list differ from run to run.

## Where to find what

| File | Contents |
|---|---|
| [crates/script/src/lib.rs](../crates/script/src/lib.rs) | `compile`, `check`, `Program::run` |
| [lexer.rs](../crates/script/src/lexer.rs), [parser.rs](../crates/script/src/parser.rs), [ast.rs](../crates/script/src/ast.rs) | from text to the syntax tree |
| [resolve.rs](../crates/script/src/resolve.rs) | the check, names to slots |
| [interp.rs](../crates/script/src/interp.rs) | walks the tree |
| [value.rs](../crates/script/src/value.rs), [ops.rs](../crates/script/src/ops.rs) | values and operators |
| [host.rs](../crates/script/src/host.rs) | `Host`, modules, signatures, limits |
| [script_executor.rs](../crates/core/src/algos/script/script_executor.rs) | the Script step: `record_script`, cache of checked scripts |
| [script_recorder.rs](../crates/core/src/algos/script/script_recorder.rs) | the list of commands, kept images; knows no interpreter |
| [script_module.rs](../crates/core/src/algos/script/script_module.rs) | the `evanalyzer` module on top of the recorder |
| [script_outline.rs](../crates/core/src/algos/script/script_outline.rs) | the editor's check: problems, commands, phases |
| [script_bridge.rs](../crates/core/src/algos/script/script_bridge.rs) | from arguments to a command |
| [script_params.rs](../crates/core/src/algos/script/script_params.rs) | `eva.param(...)` |
| [script_convert.rs](../crates/core/src/algos/script/script_convert.rs) | steps to Python and back |
| [script_debug.rs](../crates/core/src/algos/script/script_debug.rs) | pausing at a step or after a line |
| [job_generator.rs](../crates/core/src/job/job_generator.rs), [modules.rs](../crates/core/src/job/modules.rs) | job build, `expand_step` |

Tests: the scripts in `crates/script/tests/conformance*` run in our interpreter, and their
output is compared with stored results from CPython. `crates/core/src/tests/script_*.rs`
cover the Script step.
