---
title: Limits
description: What a pipeline script can't do, what to use instead, and the size limits of a script.
---

Whatever a script can't do is reported in the [editor](/scripting/editor/) while you type, with its line and the reason. Nothing is skipped silently.

## No pixels and no measured values

A script runs [once, before an image is opened](/scripting/overview/#how-a-script-runs). So it can decide on everything it can calculate by itself, but not on what is in the image:

| Code | Works? |
| --- | --- |
| `if size > 3:`, `for channel in (0, 1, 2):`, your own functions and settings | yes |
| `raw - background` (two images) | yes |
| `img.mean()`, `img.width`, `if img > 10:` | no, needs the pixels |
| `img * 0.5` | no, an image can only be combined with another image |
| `if eva.count("nuclei") > 50:` | no, the objects aren't counted yet |

Put such a decision into a command, which runs when the image is there:

| You want to … | Use |
| --- | --- |
| adapt to the brightness of each image | an automatic method of [Threshold](/commands/segmentation/threshold/), e.g. `"method": "otsu"` |
| multiply or shift the pixel values | [Intensity Transformation](/commands/image-processing/intensity-transform/) |
| keep objects by size, shape or intensity | [Classify Objects](/commands/object/classify-objects/) |
| leave out images that are out of focus or too dim | a Measure command and [Exclude Image](/commands/measure/exclude-image/) |
| subtract one channel from another with the right factor | [Subtract Reference Channel](/commands/image-processing/subtract-reference-channel/) |

There is also no access to single pixels or single objects. Scripts combine commands; they don't replace them.

## No files, network or packages

A pipeline script can't read or write files, open web pages, start programs, or use the clock or random numbers. That also makes scripts safe to run: a project from someone else can't do anything to your computer through a Script step, so EVAnalyzer never asks for permission.

Only `evanalyzer`, `math` and `statistics` can be imported. NumPy, scikit-image or your own packages can't. Scripts in an [export](/guide/exports/#script) have more modules, and can also run in your own Python or R.

## Python that is not supported

| Not supported | Instead |
| --- | --- |
| `class`, decorators (`@…`) | functions, dicts |
| `global`, `nonlocal` | pass values in and `return` them |
| `yield`, `async`, `await` | build and return a list |
| `match` | `if` / `elif` |
| `:=` | assign on a line of its own |
| complex numbers, byte texts (`b"…"`), `@` for matrices | - |
| `open`, `input`, `eval`, `exec`, `getattr`, `globals` | - |

Whole numbers have 64 bits. A larger result is an error, not a wrong number.

## Size limits

They are far above what a normal script needs. Reaching one usually means a loop doesn't end.

| Limit | Value | Message |
| --- | --- | --- |
| Commands a script records | 10,000 | _"the script runs more than 10000 commands - a loop without end?"_ |
| Operations (calculations, loop rounds, calls) | 1,000,000 | _"the script runs too long - a loop without end?"_ |
| Memory for its lists and texts, also those no longer used | 64 MB | _"the script's lists and texts need more than 64 MB …"_ |
| Entries in one list, characters in one text | about 1 million | |
| Functions calling each other (also themselves) | 64 deep | |
| Blocks and brackets inside each other | 50 deep | |

These limits are for pipeline scripts. Scripts in an export may run as long as they need.

## Order of the commands

Commands run in the order of the script, with the same exception as steps: those that work on the **image** run tile by tile before those that work on the **whole image's objects**. A `gaussian_blur` below a `measure_object_shape` still runs first. The editor marks such a line with a gap in the [coloured stripe](/scripting/editor/#the-coloured-stripe).

[Dataset commands](/guide/pipelines/#dataset-steps) like the trackers run once, after all images. They do nothing in the preview.

## Other limits

- A script can't contain another Script step. It can use [modules](/scripting/language/#modules-of-the-project).
- `eva.param…` settings need a plain default and a place outside of functions, as EVAnalyzer reads them without running the script.
- A size in **nm** needs an image with a pixel size. Without one the image stops with an error that names the line and the setting, as for a step.
