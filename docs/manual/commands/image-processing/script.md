---
title: Script
description: Write a part of the pipeline in Python - the regular pipeline commands with loops, conditions and functions around them.
commands: [SCRIPT]
---

The **Script** command builds a part of the pipeline with a short **Python** script. The script calls the regular pipeline commands and adds what a fixed list of steps can't have: loops, conditions, functions and calculated settings.

```python
import evanalyzer as eva

size = eva.param(5, name="Blur size")  # a setting on the step card

raw = eva.image()
background = eva.gaussian_blur(kernel_size=size * 8 + 1, sigma=size)
clean = raw - background

eva.threshold(thresholds=[{"method": "otsu", "segmentation_class": 1}])
eva.connected_components(min_size=5)
eva.extract_objects(class_mapping=[{"segmentation_class": 1, "object_class": 1}])
```

![The loop of a script records three Gaussian Blur commands and a Threshold; the analysis runs these four commands on every image, like steps](../../assets/figures/scripting-recording.svg)

The script runs once, before any image is opened, and the commands it calls take the place of the step. So a script is as fast as the same steps - but it can't decide on pixels or counted objects.

Script belongs to the **Utility** category: it fits anywhere in a pipeline and the command picker always lists it. The step after it looks past it to the step before (see [Command categories](/commands/overview/#command-categories)).

:::tip[The Scripting chapter]
How to write scripts has its own chapter: [Your first script](/scripting/first-script/), the [language](/scripting/language/), its [limits](/scripting/limits/), [breakpoints](/scripting/debugging/) and the [command reference](/scripting/command-reference/).
:::

## Parameters

| Parameter | Description |
| --- | --- |
| **Script** | The code. The step card shows its description (the comment it starts with), its first lines and the result of the check. Click it to open the [script editor](/scripting/editor/). |
| The script's own settings | One row per `eva.param…` in the code, e.g. **Blur size** above. See [Give the script settings](/scripting/first-script/#3-give-the-script-settings). |

The object classes a script uses are read from its code.

## Measurements

A command in a script measures the same values as the step. They are named after the command's `id`, or, without one, after the command: `threshold_script_01`. See [Measurement IDs](/scripting/language/#measurement-ids).

## In a project file

```json
{ "type": "SCRIPT",
  "source": "import evanalyzer as eva\n\nsize = eva.param(3)\neva.gaussian_blur(kernel_size=size)\n",
  "values": { "size": 5 } }
```

`values` holds the settings that differ from the default in the code.

## Scripts from earlier versions

Scripts used to be written in Rhai (`run("gaussian_blur", …)`). Such scripts no longer run and have to be rewritten in Python; the step marks them as a problem. Two things have changed besides the language:

- A script can no longer read pixels, statistics or object counts (`max()`, `instance_count()`). [Limits](/scripting/limits/#no-pixels-and-no-measured-values) lists what to use instead.
- The **Classes** parameter is gone.
