# Script engine

How Python scripts run in EVAnalyzer: the interpreter, how a Script step works in a
pipeline, and what changes with recording. For developers working on
`crates/script` and `crates/core/src/algos/script`.

**Status (2026-12-13).** The interpreter and the Script step exist. **Recording is
planned, not built**: sections marked *planned* describe the target. Requirements,
decisions and build order are in [python_scripting_plan.md](python_scripting_plan.md)
(R55-R57).

- [In short](#in-short)
- [Parts](#parts)
- [The interpreter](#the-interpreter)
- [How commands get into Python](#how-commands-get-into-python)
- [How a pipeline runs](#how-a-pipeline-runs)
- [The Script step today](#the-script-step-today)
- [Recording (planned)](#recording-planned)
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
- **Today** a Script step runs its Python once per tile and can only call tile commands.
- **Planned**, the Python runs once when the job is built and *records* the commands. The
  engine then runs them like normal steps: same speed, same results, every command.

## Parts

| Part | Job |
|---|---|
| `evanalyzer_script` (`crates/script`) | The language: lexer, parser, check, interpreter. Knows nothing about images or pipelines. |
| Modules | What a script can import. The program embedding the interpreter registers them. |
| `Host` (trait) | The interpreter's only way to the outside: `print`, files, cancelling, debugger pauses. |
| Script step (`core::algos::script`) | Registers the `evanalyzer` module and runs the script in a pipeline. |
| Export scripts (`app::exports::internal_script`) | The second user of the same interpreter, with other modules. |

The two uses differ in what they register:

| | Pipeline script | Export script |
|---|---|---|
| Modules | `evanalyzer`, `math`, `statistics` | standard library, pandas, matplotlib and SciPy subsets |
| Files | none | reads below `--input`, writes below `--output` |
| Operation limit | 1,000,000 per run | none |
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
a command often holds the only reference to an image and can write in place.

## How commands get into Python

The `evanalyzer` module is generated from the list of pipeline commands; a new command
becomes a function without extra code. `eva.gaussian_blur(kernel_size=5)` goes through
these steps:

1. The interpreter finds the registered Rust function and passes it the arguments.
2. The arguments are checked and applied to the command's default settings. The names are
   those of the step's settings in the app (`size.width` becomes `size_width`).
3. The result is a `PipelineCommand`, the same type a step in the project has.
4. `StepHost::run_command` **runs it now on the tile's image**. This is the one place
   that recording replaces.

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

## The Script step today

For the pipeline, a Script step is **one tile command**. It runs its whole Python code in
every tile, and each `eva` call runs its command immediately.

- Python sees the tile's pixels: `img.mean()` works, but for this tile only.
- Whole-image commands are refused (`check_tile_scope`), and dataset commands too.
- The job can't see inside. What it needs beforehand, such as classes and citations, is
  read from the code as written, without running it.
- The checked script is cached per thread, so it isn't parsed again for every tile.
- In a preview, a breakpoint on a line pauses the tile's thread, see
  [breakpoints_plan.md](breakpoints_plan.md).

## Recording (planned)

The script runs **once, when the job is built**, without an image. An `eva` call no longer
runs its command but appends it to a list. `expand_step` puts that list in the place of the
Script step, as it does for a module. At run time there is no Python.

### What happens to the Python code

![A loop traced line by line, today and planned](images/script_engine/python_code.svg)

Variables, loops, branches and functions are worked through as always. The list only holds
their outcome: `kernel_size=size * f` is recorded as the number it has at that moment. This
technique is called *tracing*; it isn't a JIT compiler, as no code is generated.

### A pipeline with only a script

![A pipeline with only a Script step, today and planned](images/script_engine/script_only.svg)

### Steps and a script mixed

![Steps and a Script step in one pipeline, today and planned](images/script_engine/mixed.svg)

### What follows from it

- **Same speed and results as steps**, because the recorded list *is* a pipeline. The
  acceptance test compares the job of a script with the job of the same steps.
- **Every command works**, including whole-image and dataset commands and modules.
- Classes, measurement IDs, channels and citations come from the recorded commands.
- **Images become references** ("the image after line 4"). If a script uses an earlier
  image again, the recorder stores it in a memory slot and frees it after its last use.
- Each command remembers its line, for errors and breakpoints.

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

Everything refused gives an error with its line, never a silent result. That way later
stages can allow more without changing what existing scripts do.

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
| [script_executor.rs](../crates/core/src/algos/script/script_executor.rs) | the Script step, cache of checked scripts |
| [script_module.rs](../crates/core/src/algos/script/script_module.rs) | the `evanalyzer` module, `run_command` |
| [script_bridge.rs](../crates/core/src/algos/script/script_bridge.rs) | from arguments to a command |
| [script_params.rs](../crates/core/src/algos/script/script_params.rs) | `eva.param(...)` |
| [script_convert.rs](../crates/core/src/algos/script/script_convert.rs) | steps to Python and back |
| [script_debug.rs](../crates/core/src/algos/script/script_debug.rs) | pausing at a line |
| [job_generator.rs](../crates/core/src/job/job_generator.rs), [modules.rs](../crates/core/src/job/modules.rs) | job build, `expand_step` |

Tests: the scripts in `crates/script/tests/conformance*` run in our interpreter, and their
output is compared with stored results from CPython. `crates/core/src/tests/script_*.rs`
cover the Script step.
