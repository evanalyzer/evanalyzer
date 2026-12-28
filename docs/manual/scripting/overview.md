---
title: Scripting
description: Write a pipeline, or a part of it, in Python - what a script can do, how it runs and when to use one instead of steps.
---

A [Script](/commands/script/) step builds a part of the pipeline in **Python**. It calls the same commands as the steps - `eva.gaussian_blur(...)` is the Gaussian Blur step - and adds what a list of steps can't have: loops, conditions, functions and calculated settings.

```python
import evanalyzer as eva

rounds = eva.param(3, name="Rounds")  # a setting on the step card

for i in range(rounds):
    eva.gaussian_blur(kernel_size=3)

eva.threshold(thresholds=[{"method": "otsu", "segmentation_class": 1}])
eva.connected_components(min_size=5)
eva.extract_objects(class_mapping=[{"segmentation_class": 1, "object_class": 1}])
```

No Python installation is needed. EVAnalyzer runs the script itself, in a [subset of Python 3](/scripting/language/).

## In this chapter

| Page | What it covers |
| --- | --- |
| [Your first script](/scripting/first-script/) | Step by step: from a template to a script with its own settings |
| [Language](/scripting/language/) | The Python syntax and functions a script can use |
| [Limits](/scripting/limits/) | What a script can't do, and what to use instead |
| [Script editor](/scripting/editor/) | Completion, checks, templates and keys |
| [Breakpoints and debugging](/scripting/debugging/) | Stop at a line, look at its image and variables |
| [Command reference](/scripting/command-reference/) | Every command with its settings, defaults and ranges |

## When to use a script

| Use a script to … | Use steps when … |
| --- | --- |
| repeat commands in a loop, e.g. a series of thresholds | the pipeline is a fixed list of commands |
| calculate settings from each other, e.g. a background blur eight times the spot size | you want to see and tune each step on its own |
| switch parts on and off with one setting | others who don't know Python will edit it |
| write the same commands for several channels or classes | |

You can go back and forth: a pipeline [converts to a script](#steps-to-a-script-and-back) and a script back to steps. To reuse steps without any code, a [module](/guide/modules/) is often enough.

## How a script runs

This is the one thing to know before writing a script:

**The script runs once, before any image is opened. It doesn't process the image - it writes the list of commands that will.**

Each `eva.…` call adds its command to that list. The list then takes the place of the Script step, and the analysis runs it on every image like normal steps.

![The script's loop runs three times and records three Gaussian Blur commands and a Threshold; the analysis then runs these four commands on every image, like steps](../assets/figures/scripting-recording.svg)

What follows from it:

- **Same speed and results as steps.** While an image is analysed, no Python runs.
- **Every command works**, also those for the whole image (Classify Objects, the Measure commands), the [trackers](/guide/pipelines/#dataset-steps) and the [modules](/guide/modules/) of the project.
- **A script can't look at the image.** `if img.mean() > 100:` is an error: there is no image yet. See [Limits](/scripting/limits/#no-pixels-and-no-measured-values) for what to use instead.
- **The order is that of steps.** Commands that work on the image (Blur, Threshold, …) run first, tile by tile. Commands that work on the whole image's objects (Classify, Measure, …) run after the last tile - also when the script has them further up.

## Steps to a script, and back

| Where | Entry | What it does |
| --- | --- | --- |
| A pipeline's **⋯** | **Copy as Python** | Copies the whole pipeline as a script. The pipeline stays as it is. |
| A pipeline's **⋯** | **Convert pipeline to script** | Replaces all its steps by one Script step. |
| A [section](/guide/pipelines/#sections)'s **⋯** | **Convert to Script step** | The same for the steps of the section. |
| A Script step's **⋯** | **Convert to steps** | Replaces the script by the commands it records. |

Each conversion is one step for **Undo**.

**To a script**, every setting is written out, section titles and notes become comments, and steps that are switched off are kept as comments. It is a quick way to learn how a step is written in Python.

**To steps**, a plain list of commands comes back with its notes and sections. A script with loops, conditions or settings becomes the steps it gives with its current values: the loop is written out, and its `eva.param` settings and comments are gone.

## Pipelines as a document

**EVA › Export › Python script…** writes all pipelines of the project into one `.py` file, to read, compare or archive:

- **The header** has the project's name, description and authors, its classes with their numbers, the modules it uses and the citations of the enabled pipelines.
- **Each pipeline is a function** with every setting written out. Its first lines say which image it starts on and whether it is disabled.
- **Each module the pipelines use is a function too**, with every setting of its steps at the module's default. A pipeline uses it with one `eva.use_module(...)` call; a comment above a step says which of its settings that call replaces.

The file is documentation: it can't be run or imported. To use a pipeline as a script in the app, take **Copy as Python** or **Convert pipeline to script**. The same on the command line: [`project export script`](/cli/cli/#project-export-script).

## Scripts in exports

[Exports](/guide/exports/#script) can run Python in the app too, to make tables and plots from the results. It is the same language with other modules: `pandas`, `matplotlib.pyplot`, `scipy.stats` and parts of the standard library instead of `evanalyzer`. See [Scripts that run in the app](/guide/exports/#scripts-that-run-in-the-app).
