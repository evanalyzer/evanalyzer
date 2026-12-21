---
title: Training a Network
description: Train a SpotNet deep-learning network on your own annotated images in the Deep-Learning tab of the AI training panel - marking images and spots, every setting, reading the progress, and fine-tuning.
---

The **Deep-Learning** tab of the AI training panel trains a neural network on your own images. Today that network is [SpotNet](/ai-analysis/spotnet/), which finds spots. The trained model is a `.safetensors` file in the project's `models` folder, and runs in a pipeline with [AI SpotNet Spot Detection](/commands/ai-segmentation/spotnet/).

How a network differs from the [classifiers](/ai-analysis/training/) in the same panel:

| | Pixel / Object classifier | Deep-Learning network |
| --- | --- | --- |
| **Learns from** | Features you choose (filters, shape, intensity) | The pixels themselves - it learns its own features |
| **Examples needed** | A few painted patches or objects per class | 100 or more marked spots, in fully marked areas |
| **Trains in** | Seconds | Minutes (GPU) to tens of minutes (CPU) |
| **Checks itself** | Once at the end, on a share of the examples | Every epoch, on held-back areas or images |
| **Saved as** | `.evamodel` | `.safetensors` |

## Before you start

- **Save the project.** The model is saved next to it, in `<project>/models/<model name>.safetensors`.
- **Create classes** in the classes panel: one for the spots, one for the training areas and - if you want to choose where the training checks itself - one for validation areas. Each needs its own class.
- Projects that handle z-stacks as volumes (3D) can't be trained on yet. Per plane or a projection works.

## 1. Mark images for training

Choose which images the network learns from in the images list: open an image's card (the row's **⋯**, **Note** in the top bar, or **Image info**) and set **Use for training**:

- **Training** - learned from;
- **Validation** - only checked on, never learned from. The whole image counts as a validation area, so mark every spot in it;
- **No** (default) - left out.

A folder's or group's **⋯** sets it for all of its images at once. Marked images show a grey brain icon in the list (with a ✓ for validation), and the **Training** chip under **Show:** narrows the list to them. The marks are kept when the folder is rescanned. The classifier tabs use the same marks, but leave out the validation images.

To try something quickly, **IMAGES › Only this image** in the panel trains on the image you look at, whatever is marked.

## 2. Mark the spots

Open an image and switch to [annotate mode](/guide/images/#annotating-the-image):

1. **Draw training areas.** Pick the area class and draw rectangles or polygons around representative regions - with spots, and with the background, debris or structures the network must learn to ignore.
2. **Click every spot inside them.** Pick the spot class and the **Spot** tool (**X**). Each click places a one-pixel spot; right-click removes the spot under the cursor. A shape drawn in the spot class counts as one spot at its centre.
3. **Optionally, draw validation areas** in the validation class, and mark every spot in them too.

:::caution[Mark every spot inside an area]
Inside a training area, everything that isn't marked is learned as _not a spot_. A forgotten spot teaches the network to miss spots like it. Small, fully marked areas teach more than large, half-marked ones.
:::

Outside every area nothing is learned, and spots there are left out - the panel says how many. An image without any area counts as fully marked: there, every spot of the image must be marked. With **Area class › None**, every image counts as fully marked.

How many spots? The panel warns below 100 (_"Few spots (40) – the network may learn little; 100 or more are better."_). A few hundred spots from several images, covering the range of brightness and background you expect, give a robust model.

## 3. Set up the training

Open **EVA › AI training…** and choose **Deep-Learning**. The panel's sections:

![The Deep-Learning tab of the training panel with its sections MODEL, IMAGES, LEARN FROM, FEATURES and SETTINGS, and Train in the footer; on the image, the training areas with their marked spots](../assets/screenshots/screenshot-ai-deep-learning.webp)

### MODEL

**Network**: **SpotNet – finds spots**. **Start from**: **New**, or **Fine-tune a file** to continue training a model you trained before (see [Improving a model](#improving-a-model)).

### IMAGES

**Marked for training** (the images marked in the images list) or **Only this image**. **Show in the list** narrows the images list to them. A training image without any spot is learned as having none - the panel warns about it, in case its spots are still missing.

- **Train in** - the class of your training areas. Without one, every image counts as fully marked.
- **Check in** - the class of your validation areas, if you drew some.

### LEARN FROM

Each row is a **set**: a class of marked spots and the channel they are on.

| Column | Meaning |
| --- | --- |
| **Class (spots)** | The class of your spot annotations |
| **Spot channel** | The channel with the spots |
| **Reference** | Optional: a channel showing only structures where no spots must be found (e.g. serum). The network sees both channels and compares them; a few pixels of shift are fine. The pipeline step needs the same reference channel later. |
| **Marked** | How many spots are marked |

**+ Add set** <span class="evx-new">NEW</span> adds another class and channel. All sets train **one** model together, for example spots on CY5, CY7 and FITC: the network learns what a spot looks like on every channel, and one model finds them all. With a reference channel, every set needs one.

### FEATURES

The network learns its own features. What you choose is how the crops it trains on are varied, so it learns that a spot rotated or dimmer is still a spot:

- **Off** - every crop as it is.
- **Recommended** (default) - rotated, mirrored, and brighter or dimmer.
- **Custom** - each variation with its own strength: **Rotate**, **Mirror**, **Brightness**, **Contrast**, **Zoom** and **Noise** <span class="evx-new">NEW</span>.

Leave it on unless orientation or brightness really mean something in your images.

### SETTINGS

The defaults suit most spot images.

| Setting | Default | Description |
| --- | --- | --- |
| **Epochs** | 200 | The most epochs the training runs. Each epoch trains on 64 crops in batches of 8. |
| **Crop size** | 128 px | The side of the square crops cut out of the training areas. Larger crops see more context and need more memory. |
| **Checked on** | Automatic | Where the training checks itself after every epoch: **Automatic** - the validation areas and images when there are any, otherwise a share of the training images; **Validation areas** - only those; **Not checked** - every epoch runs and the last one is kept. |
| **Held back** | 20 % | With **Automatic** and no validation areas: the share of the training images held back for the check, from 5 images on. With fewer images nothing is held back - draw validation areas instead. Images are held back whole, so nothing of them leaks into the training. |
| **Stop after** | 20 epochs | Stops when the check hasn't improved for this many epochs. 0: every epoch runs. The best epoch is kept either way. |
| **Reference shift** | 3 px | With a reference channel: how far it may lie off the spot channel. |
| **Seed** | 1 | The same images, annotations, settings and seed give the same model. |
| **Train on** | GPU | **GPU** or **CPU**. A GPU is about 3× as fast, and the computer stays free. Without one, the training uses every CPU core. See [Where AI models run](/ai-analysis/overview/#where-ai-models-run). |

## 4. Train

Name the model under **Save as** and click **Train**. The footer says whether everything is in place - _"Ready – 150 spots in 4 areas."_ - or what is missing.

While it trains, **PROGRESS** shows:

- the epoch, as _"epoch 20 / 200"_;
- two loss curves - **Training** and **Held back** - lower is better. Training falling while held back rises means the network starts to memorize the training spots;
- **Found in held-back areas**: how many of the marked spots the current model finds there (within 2 px);
- **Wrongly found**: spots found where none is marked. With several sets, both are shown per set.

![A training under way: the PROGRESS section with the loss curves, Found in held-back areas and Wrongly found, and Stop and keep best](../assets/screenshots/screenshot-ai-deep-learning-training.webp)

You can close the sheet: the **Training** pill in the top bar shows the progress on every tab <span class="evx-new">NEW</span>.

**Stop and keep best** ends the training after the current epoch and keeps the best model so far; **Cancel** throws the training away.

When it ends, the result shows the **F1** score on the held-back spots - 1 is perfect: every spot found and none wrongly - with the spots found and wrongly found. If nothing could be checked, it says why, and the last epoch is kept.

If the GPU runs out of memory, the panel offers to train again with smaller crops or on the CPU.

The training also runs on an EVAnalyzer server when the project is opened [remotely](/remote/remote-control/); **Stop and keep best** isn't available there yet.

## 5. Use the model

- **Add to pipeline** adds a pipeline _"AI · <model name>"_ on the spot channel (of the first set): [AI SpotNet Spot Detection](/commands/ai-segmentation/spotnet/) with the model, the spot class and the reference channel, then [Extract Objects](/commands/object/extract-objects/). With auto preview on, the preview shows its spots. **Undo** removes it again.
- If a pipeline already uses the model file, it picks up the new model; the preview shows it with auto preview on.

## Improving a model

When the model misses spots or finds wrong ones:

1. Run it on new images and look where it fails.
2. Draw training areas there and mark every spot - especially the missed ones and the look-alikes it took for spots.
3. Train again with **Start from › Fine-tune a file** and the old model. It keeps its network layout, normalization and target width, and starts from what it already learned, so it needs fewer epochs than a new one.

More marked spots help more than other settings. If held back keeps getting worse while training improves, the model is memorizing: add more images rather than more epochs.

## On the command line

`evanalyzer cli train network` trains the same way without the GUI, from a project and a settings file - see [CLI › train network](/cli/cli/#train-network).
