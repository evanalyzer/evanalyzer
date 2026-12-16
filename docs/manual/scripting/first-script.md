---
title: Your first script
description: Write a script step by step - find objects, give the script its own settings and repeat commands in a loop.
---

This walkthrough builds a script that finds bright objects, then adds settings to it, so it can be tuned without touching the code. You need a project with images and one class ([First steps](/getting-started/first-steps/) shows how to get there). You don't need to know Python.

## 1. Add a Script step

1. Switch to **Pipelines** (`Ctrl+2`) and add a pipeline with **Channel** as its image source.
2. Click **Add step**, pick **Script** under **Utility** and close the picker with **Done**.
3. Click the step, then its code. The [script editor](/scripting/editor/) opens in place of the steps panel.

A new Script step already has three lines that blur the image. Select everything (`Ctrl+A`) and delete it: the empty editor then offers the templates.

## 2. Find the objects

Type this, or copy it:

```python
# Finds bright spots.
import evanalyzer as eva

eva.gaussian_blur(kernel_size=5)
eva.threshold(thresholds=[
    {"method": "otsu", "segmentation_class": 1},
])
eva.connected_components(min_size=5)
eva.extract_objects(class_mapping=[
    {"segmentation_class": 1, "object_class": 1},
])
```

Line by line:

- A line that starts with `#` is a comment. The one at the top is shown as the description on the step card.
- `import evanalyzer as eva` gives the script the pipeline commands. Every script starts with it.
- `eva.gaussian_blur(kernel_size=5)` smooths the image against noise. `kernel_size` is the same setting as on the Gaussian Blur step; settings you leave out keep their default.
- `eva.threshold(...)` marks the bright pixels. Its thresholds are a list, as on the step, so they are written in `[` `]`. Each one is a group of named values in `{` `}`.
- `eva.connected_components(...)` splits the marked pixels into single objects and drops those under 5 pixels.
- `eva.extract_objects(...)` turns them into objects of class 1. Use the number of your own class: the [Classes](/guide/classification/) panel shows it as **Class ID**.

Each command works on the result of the one above it, like steps.

With **Auto preview** on, the objects appear shortly after you stop typing. If not, press `Ctrl+Enter`. The editor's head says what the script does: _"Records 4 commands"_.

![The script editor in place of the steps panel: the script with its line numbers, the result of the draft on the image](../assets/screenshots/screenshot-script-editor.webp)

## 3. Give the script settings

Values you want to change later shouldn't be buried in the code. `eva.param(...)` makes a value a **setting of the step**:

```python ins={4-7}
# Finds bright spots.
import evanalyzer as eva

blur = eva.param(5, name="Blur size")
method = eva.param_choice(
    "otsu", ["otsu", "li", "triangle"], name="Method")
min_size = eva.param(5, name="Smallest object")

eva.gaussian_blur(kernel_size=blur)
eva.threshold(thresholds=[
    {"method": method, "segmentation_class": 1},
])
eva.connected_components(min_size=min_size)
eva.extract_objects(class_mapping=[
    {"segmentation_class": 1, "object_class": 1},
])
```

Click **Apply**. The step card now shows **Blur size**, **Method** and **Smallest object**. Change one: the preview follows, and the code stays as it is.

![The Script step's card: the settings Blur size, Method and Smallest object below the code](../assets/screenshots/screenshot-script-params.webp)

The value in the code (`5`) is the default. There is a function for each kind of setting:

| In the script | On the step card |
| --- | --- |
| `eva.param(5)` | a whole number |
| `eva.param(2.5)` | a decimal number |
| `eva.param(True)` | a switch |
| `eva.param("otsu")` | a text |
| `eva.param_choice("otsu", ["otsu", "li"])` | a dropdown |
| `eva.param_channel(0)` | a channel |
| `eva.param_class(1)` | a class |

Two rules, both checked while you type:

- A setting isn't made inside a function, and each name only once.
- Its default is a plain value (`5`), not a calculation (`2 + 3`).

Without `name=`, the setting is named like the variable.

## 4. Repeat commands in a loop

Now something steps can't do. This script thresholds the image at a series of values and gives each its own class, with the first value, the distance and the number of thresholds as settings:

```python
# Sorts bright areas into classes, one per threshold.
import evanalyzer as eva

channel = eva.param_channel(0, name="Channel")
first = eva.param(400, name="First threshold")
distance = eva.param(400, name="Distance")
count = eva.param(3, name="Number of thresholds")

for i in range(count):
    number = i + 1
    eva.load_channel(channel=channel)
    eva.threshold(thresholds=[{
        "method": "manual",
        "min_threshold": first + i * distance,
        "segmentation_class": number,
    }])
    eva.connected_components(min_size=5)
    eva.extract_objects(class_mapping=[{
        "segmentation_class": number,
        "object_class": number,
    }])

print(f"{count} thresholds, the last one at {first + (count - 1) * distance}")
```

- `range(count)` gives 0, 1, 2 - so `number` is 1, 2, 3 and the thresholds are 400, 800, 1200.
- Everything indented below `for` is repeated. The editor indents by itself after a `:`.
- `eva.load_channel(...)` starts each round from the channel again, not from the result of the round before.
- `print(...)` writes to the [log](/guide/workspace/).

The head now says _"Records 12 commands"_: four commands, three times. Set **Number of thresholds** to 5 on the card and it is 20. The classes 1 to 5 have to exist in the project; one that is missing is reported as a [problem](/guide/pipelines/#problems) on the step.

## 5. Look at what happens in between

Click the number of the `eva.threshold(` line: a red dot, a **stop**. The preview pauses after that line. Switch on **Compare** in the top bar to see the image at that point beside the original. **Continue** (`F5`) runs on to the next round of the loop. The **Variables** show `i`, `number` and the other values at that moment.

This is the quickest way to find out why a script gives other objects than you expect. [Breakpoints and debugging](/scripting/debugging/) has the details.

## Next

- Make it reusable: put the step into a [module](/guide/modules/). Its settings can be module parameters like those of any other step.
- See what else a script can call in the [Command reference](/scripting/command-reference/).
- Write one of your pipelines as a script with **⋯ › Copy as Python** and compare.
