---
title: Breakpoints and debugging
description: Pause the preview at a line of a script, look at its image and variables, and step through the script.
---

A breakpoint shows what the image and the variables are like at a line of the script. Breakpoints act in the **preview** only; an analysis never stops at one.

They work the same for lines of a script and for [steps of a pipeline](/guide/pipelines/#breakpoints).

## Two kinds

| | Set it with | What it does |
| --- | --- | --- |
| **Stop** (red dot) | a click on the line number | The preview pauses **after** the line and waits for you. You can set any number of stops. |
| **Show** (amber eye) | `Alt`+click on the line number | The preview keeps the image after the line and runs on to the end. There is only one; a new one moves it. |

Click a breakpoint again to remove it. A right-click on the number has the same choices as a menu.

Breakpoints are kept while EVAnalyzer is open. They are not saved in the project.

## Pausing at a line

![The script editor paused at a stop: the red dot and the marked line, the debug buttons at the foot and the variables with their values; with Compare on, the image of the line beside the original](../assets/screenshots/screenshot-script-debugger.webp)

1. Click the number of the line you want to look at.
2. The preview runs and pauses. The line is marked and the status row says _"Paused after line 12"_.
3. Switch on **Compare** in the top bar to see the image after that line beside the original. It stays on for the next pauses.
4. Open the variables with the table button. They show each name with its value at that point.
5. Go on with the buttons at the foot of the editor:

| Button | Key | Goes on to |
| --- | --- | --- |
| **Continue** | `F5` | the next stop |
| **Step over** | `F10` | the next line; a call of your own function runs as a whole |
| **Step into** | `F11` | the next line, also inside a function or a module |
| **Step out** | `Shift+F11` | the line after the function, the module or the Script step |
| **Restart** | `Ctrl+Shift+F5` | the first stop again, from the top |
| **Stop** | `Shift+F5` | ends the preview |

The buttons appear with the first breakpoint. **⋯** beside them lists all breakpoints and removes them.

## What to expect

Because a script [records its commands first](/scripting/overview/#how-a-script-runs), a few things differ from a debugger for ordinary Python:

- **The pause is after the commands of a line**, when its image is ready - not before the line.
- **Lines without a command have no place in the run.** A stop on `size = 5` or `if …:` pauses at the next line that has one.
- **In a loop** the preview pauses in every round. **Continue** goes to the next round.
- **The variables** are those from the moment the script came past that line. An image is shown as `<image of line 4>`, as it is only a reference.
- **Commands on objects** (Classify Objects, the Measure commands, …) pause too, but after the last tile - and so after image commands that are written further down. The image and the object list then show all objects of the whole image as they are at that point.
- **[Dataset commands](/guide/pipelines/#dataset-steps)** run once after all images and not in the preview, so they never pause.

On large images the preview works on the part in view, as without breakpoints.

## Comparing images

The image of a breakpoint is only shown with **Compare** on; without it the viewer stays on the original. [Compare with the original](/guide/pipelines/#compare-with-the-original) describes the divider and its keys.

A threshold or a connected-components line doesn't change the image itself: it makes a mask or objects. To see those,

1. set a **Show** on the line and **Apply** the script,
2. run the preview,
3. choose **Segmentation** or **Instances** under **Breakpoint image** at the foot of the steps panel.

To look at several images of one run without pausing, use `eva.show` in the script. Each gets a chip on the image:

```python
background = eva.gaussian_blur(raw, kernel_size=49, sigma=8)
eva.show(background, "background")
```

## Writing to the log

`print(...)` writes to the log - handy to check what a calculation gave:

```python
for i in range(rounds):
    size = 2 * i + 3
    print(f"round {i}: kernel {size}")
```

As the script runs once and not per image, each line is printed once, not for every image.

## Keys

| Key | Action |
| --- | --- |
| Click / `Alt`+click a line number | Stop / show |
| `F5` | Continue |
| `F10` / `F11` / `Shift+F11` | Step over / into / out |
| `Ctrl+F10` | Run to the line of the cursor |
| `Ctrl+Shift+F5` | Restart |
| `Shift+F5` | Stop the preview |
