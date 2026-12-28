---
title: AI SpotNet Spot Detection
description: Finds spots with a SpotNet model you trained in EVAnalyzer - one one-pixel object per spot, touching spots included.
commands: [SPOTNET]
---

The **AI SpotNet Spot Detection** command finds spots with a [SpotNet](/ai-analysis/spotnet/) model - EVAnalyzer's own small network, trained on your images in **EVA › AI training… › Deep-Learning** (see [Training a Network](/ai-analysis/training-networks/)). Every pixel gets the probability of being a spot centre, and every peak above **Threshold** becomes one object of one pixel: the spot's centre. Touching spots stay separate, where a threshold would merge them.

![SpotNet: the spot channel and an optional reference channel go through six dilated 3 × 3 convolutions to a spot-centre probability per pixel; its peaks above the threshold are the spots](../../assets/figures/ai-spotnet-network.svg)

## Parameters

| Parameter | Description |
| --- | --- |
| **Model path** | The SpotNet model file (`.safetensors`) - saved by the training in the project's `models` folder. The field shows what the file is; see [The model file](#the-model-file). |
| **Segmentation class** | The class every found spot gets. All other pixels are background. |
| **Threshold** | A peak of the spot probability counts as a spot from this value on. Lower finds fainter spots, and more wrong ones. Range: 0.0–1.0 (default 0.5). |
| **Reference** | The second input of a model trained with a reference channel: **None** (default) for a model of the spot channel alone, or **Channel** with the **Channel** that shows only the structures spots must not be found on. It must match how the model was trained. |
| **Piece size** | _(advanced)_ How large the pieces are that a large tile runs through the network in: smaller ones take less RAM, larger ones are faster. **Auto** (default) or **Fixed** with a **Side** (default 1024 px, 256-4096). The pieces overlap by half the network's view (17 px), so the result doesn't depend on the piece size. |
| **Normalization** | _(advanced)_ How the image is scaled before the model sees it, computed per tile for each channel. **Model default** (default): the percentiles stored in the model file - 1st and 99.8th become 0 and 1, as in training. **Percentile**: your own **Low** and **High** percentile (0–100). **Off**: the pixels as read, scaled by their bit depth to 0..1. |

## Using it

The quickest way is **Add to pipeline** in the training panel after a training. It adds a pipeline named _"AI · <model name>"_ on the spot channel with this step - model, class and reference channel set - followed by [Extract Objects](/commands/object/extract-objects/).

To set it up by hand:

1. Start a pipeline on the **spot channel** - the channel the model was trained on - as read, without preprocessing. SpotNet learned what the raw spots look like; a blur or background subtraction before it changes the picture.
2. Add **AI SpotNet Spot Detection**, choose the model file and the segmentation class. For a model with a reference channel, set **Reference** to **Channel** and pick the same reference channel as in training. The reference channel is always taken as read.
3. Add [Extract Objects](/commands/object/extract-objects/) to turn the spots into objects you can measure, count and colocalize.

The step needs no [Connected Components](/commands/segmentation/connected-components/) or [Watershed](/commands/segmentation/watershed/): every spot already has its own instance ID.

### Choosing the threshold

Start with 0.5 - the training picked its best epoch with that value. With [auto preview](/guide/pipelines/#live-preview) on, move the threshold and watch the spots:

- spots missed → lower it (0.3–0.4);
- spots found on background or debris → raise it (0.6–0.7).

If no threshold works, the model needs more examples rather than a different threshold: mark the missed and wrong spots in a training area and [fine-tune](/ai-analysis/training-networks/#improving-a-model) it.

## After SpotNet

Each spot is one pixel at its centre: count, position and intensity at the centre are measured directly. For a spot's area or summed intensity, give the spots a size:

- [Grow Regions](/commands/object/grow-regions/) from the spots into a thresholded mask of the spot channel, or
- [Transform Objects](/commands/object/transform-objects/) with **Expand Without Overlap** to grow every spot by a fixed margin without merging neighbours.

To relate spots to cells or nuclei, segment those in a second pipeline and use [Relate Objects](/commands/object/relate-objects/) or [Measure Colocalization](/commands/measure/colocalization/).

## The model file

A SpotNet model is a `.safetensors` file with EVAnalyzer's metadata: the network's layout, the input normalization, the width of the training hills and how it was trained (seed and settings). Under **Model path** the step shows a card with the model's kind, name and use. A file that isn't a SpotNet model - e.g. a StarDist or U-Net model - is marked in amber with the step that runs it; a file that can't be read at all is marked in red.

The number of input channels is part of the model: a model trained with a reference channel needs **Reference** set to a channel, a model without one needs **None**. Otherwise the run stops with _"SpotNet: the model takes 2 channel(s), the image has 1"_.

## Where it runs

Like the other AI steps, SpotNet runs on a discrete GPU when there is one, otherwise on the CPU - see [Where AI models run](/ai-analysis/overview/#where-ai-models-run). SpotNet is a small network (about 12 000 weights) and runs in full precision (f32) on the GPU too.

## Background

SpotNet is EVAnalyzer's own network: a fully convolutional spot-centre detector with dilated convolutions, trained on Gaussian targets with a spot-weighted cross-entropy. How it is built and trained is explained on the [SpotNet](/ai-analysis/spotnet/) page. **EVA › Export › Citations…** lists EVAnalyzer as the citation for this step.
