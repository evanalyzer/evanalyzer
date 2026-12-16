---
title: Language
description: The Python syntax, functions and modules a pipeline script can use.
---

Scripts are written in a subset of **Python 3**. What the subset has works as in Python; what it doesn't have is refused before the script runs, with the line and the reason. This page is a short reference. To learn Python itself, the [official tutorial](https://docs.python.org/3/tutorial/) is a good start - chapters 3 to 5 cover what a pipeline script needs.

## Calling commands

```python
import evanalyzer as eva

eva.gaussian_blur(kernel_size=5, sigma=1.2)
```

- Every pipeline command is a function. Its name and settings are in the [Command reference](/scripting/command-reference/), and the editor completes them.
- Settings are given by name, in any order. One you leave out has its default.
- **Dropdowns** take the choice as a text in lower case: `method="otsu"`, `op="white_top_hat"`.
- **Classes** are their number, `-1` for none. A list of classes is written `[1, 2]`.
- **Channels** are counted from 0.
- **Lists of entries**, like the thresholds of Threshold, take a list of dicts: `thresholds=[{"method": "otsu", "segmentation_class": 1}]`.
- A setting that belongs to a choice can only be given together with it: `function_factor` needs `function="scale"`.

### Measurement IDs

`id` names what a command measures in the results. Leave it out and it is named after the command, in the order of the script (`threshold_script_01`). With two Script steps in a project, give the commands of one of them their own `id`: the same name twice is refused.

## Images

A command works on the **current image** and makes its result the current one. To go back to an earlier image, or to combine two, keep them in variables:

```python
raw = eva.image()                            # the image the step gets
background = eva.gaussian_blur(raw, kernel_size=49, sigma=8)
clean = raw - background                     # now the current image

eva.threshold(thresholds=[{"method": "otsu", "segmentation_class": 1}])
```

| Code | Meaning |
| --- | --- |
| `eva.image()` | The current image |
| `eva.gaussian_blur(raw, …)` | Runs the command on `raw` instead of the current image |
| `eva.set_image(raw)` | Makes an earlier image the current one again |
| `eva.load_channel(channel=2)` | Loads a channel of the original image |
| `a + b`, `a - b`, `a * b`, `a / b` | Calculates with two images, pixel by pixel (the [Image Math](/commands/image-processing/image-math/) command) |
| `eva.show(img, "background")` | Offers the image in the preview while the editor is open. Does nothing in an analysis. |

An image in a variable is only a reference to a result, so keeping one costs nothing until it is used again. Commands on objects (Classify Objects, the Measure commands, …) make no image and take none.

## Settings of the step

| Function | Setting |
| --- | --- |
| `eva.param(default, name=None)` | A number, decimal, switch or text, depending on the default |
| `eva.param_choice(default, options, name=None)` | A dropdown of texts |
| `eva.param_channel(default, name=None)` | A channel |
| `eva.param_class(default, name=None)` | A class, `-1` for none |

They stand outside of functions, with a plain value as default. See [Give the script settings](/scripting/first-script/#3-give-the-script-settings). The step stores only values that differ from the default.

## Modules of the project

`eva.use_module("Nuclei", channel=0)` runs a [module](/guide/modules/) of the project by its name, with its parameters as settings.

## Python in short

### Values and variables

```python
size = 5                        # a whole number
factor = 1.5                    # a decimal number
strict = True                   # True or False
name = "nuclei"                 # a text
sizes = [3, 5, 7]               # a list: sizes[0] is 3
low, high = 100, 200            # two at once
limits = {"low": 100, "high": 200}   # a dict: limits["low"] is 100
```

`None` means "nothing". Text after `#` is a comment.

### Calculating

```python
size * 2 + 1      # + - * /
7 // 2            # 3, division without remainder
7 % 2             # 1, the remainder
2 ** 10           # 1024
int(7.8)          # 7
round(7.8)        # 8
```

Kernel sizes have to be odd. `size * 2 + 1` always is.

### Conditions

```python
if size > 10 and strict:
    eva.median_subtract()
elif size > 5:
    eva.gaussian_blur(kernel_size=5)
else:
    print("no background correction")

kernel = 3 if size < 10 else 5
```

Compare with `==`, `!=`, `<`, `<=`, `>`, `>=` and `in`; combine with `and`, `or` and `not`.

### Loops

```python
for i in range(3):                    # 0, 1, 2
    eva.gaussian_blur(kernel_size=3)

for channel in (0, 2):                # these two values
    eva.load_channel(channel=channel)

for number, limit in enumerate([100, 250, 800], start=1):
    print(number, limit)              # 1 100, then 2 250, then 3 800
```

`range(start, end, step)` stops **before** `end`. `while`, `break` and `continue` work too.

### Functions

```python
def find_objects(channel, output_class, method="otsu"):
    """The objects of one channel."""
    eva.load_channel(channel=channel)
    eva.gaussian_blur(kernel_size=3)
    eva.threshold(thresholds=[{"method": method, "segmentation_class": 1}])
    eva.connected_components(min_size=5)
    eva.extract_objects(class_mapping=[{"segmentation_class": 1, "object_class": output_class}])

find_objects(0, output_class=1)
find_objects(1, output_class=2, method="li")
```

### Texts

`f"class {number}"` puts a value into a text, `f"{factor:.2f}"` with two decimals.

### Errors

`raise ValueError("pick an odd size")` stops the script with your message, which is shown at that line. `try` / `except` and `assert` work as in Python.

## What is available

| | |
| --- | --- |
| **Statements** | `if` / `elif` / `else`, `for`, `while`, `break`, `continue`, `pass`, `def`, `return`, `lambda`, `try` / `except` / `else` / `finally`, `raise`, `assert`, `with`, `del`, `import`, `from … import` |
| **Expressions** | list, dict and set comprehensions, slices, unpacking, `*args` and `**kwargs`, conditional expressions, f-strings |
| **Types** | `bool`, `int`, `float`, `str`, `list`, `tuple`, `dict`, `set`, `range` with their usual methods |
| **Functions** | `print`, `len`, `abs`, `min`, `max`, `sum`, `round`, `sorted`, `reversed`, `enumerate`, `zip`, `map`, `filter`, `any`, `all`, `isinstance`, `divmod`, `pow`, `hex`, `oct`, `bin`, `chr`, `ord`, `repr`, `ascii`, `iter`, `next`, `format`, `callable`, `hash` |
| **Modules** | `evanalyzer`, `math`, `statistics` |

What is missing, and the size limits of a script, are on the [Limits](/scripting/limits/) page.
