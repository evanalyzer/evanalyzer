---
title: AI UNet Segmentation
description: Semantic segmentation using a pretrained U-Net model.
commands: [U_NET]
---

The **AI UNet Segmentation** command runs semantic segmentation using a pretrained [U-Net](https://en.wikipedia.org/wiki/U-Net) model. Unlike [AI Stardist Segmentation](/commands/ai-segmentation/stardist/), U-Net produces only a foreground/background mask - it has no notion of individual object instances. Touching objects must be separated with a follow-up step (see [Splitting touching objects](#splitting-touching-objects) below).

U-Net's defining feature is its symmetric shape: an encoder repeatedly downsamples the image to build up coarse, high-level context, and a decoder mirrors it back up to full resolution - but at each level, the decoder also receives the encoder's same-resolution features directly via a "skip connection", so fine spatial detail lost during downsampling doesn't have to be reconstructed from scratch.

![An encoder downsamples for context; a decoder upsamples back to full resolution, with skip connections carrying fine detail across](../../assets/figures/cmd-unet.svg)

## Parameters

| Parameter                 | Description                                                                                                                                                     |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Model path**            | The U-Net model file (`.safetensors`) - see [Getting a model](#getting-a-model).                                                                                     |
| **Segmentation class**    | The segmentation class assigned to pixels classified as foreground.                                                                                             |
| **Probability threshold** | Probability above which a pixel is classified as foreground. Range: 0.0–1.0 (default 0.5).                                                                      |
| **Output mode**           | _(advanced)_ How to interpret a multi-channel model output - **Softmax classes** (default) or **Independent channels**. Ignored for single-channel outputs. See [Output mode](#output-mode). |
| **Foreground channel**    | _(advanced)_ Index of the channel holding the foreground probability, used only when the output has more than one channel. Range: 0–16 (default 1).                          |
| **Boundary channel**      | _(advanced)_ Index of an optional boundary channel for boundary-aware models. Set to `-1` to disable (default). Range: −1–16.                                                |
| **Boundary threshold**    | _(advanced)_ Boundary probability at or above which a pixel is excluded from the foreground. Only used when **Boundary channel** is enabled. Range: 0.0–1.0 (default 0.5).   |
| **Piece size**            | _(advanced)_ How large the pieces are that a large tile runs through the network in: smaller ones take less RAM, larger ones are faster. **Auto** (default) or **Fixed** with a **Side** (default 1024 px, 256-4096) - see [Large tiles](#large-tiles). |
| **Normalization**         | _(advanced)_ How the image is scaled before the model sees it, computed over each tile. **Model default** (default): what the model file says it was trained with - for the bioimage.io U-Nets zero mean and unit variance, for others possibly nothing. **Percentile**: your own **Low** and **High** percentile (0–100, defaults 1 and 99.8) become 0 and 1. **Off**: the pixels as read, scaled by their bit depth to 0..1. |

## Getting a model

EVAnalyzer runs U-Nets itself and reads its model weights as `.safetensors` files with EVAnalyzer's metadata. Ready-made U-Nets are on the [Add-ons page](/add-ons/#ai-models) - download the `.safetensors` file and point **Model path** at it.

Supported is the U-Net architecture of [torch-em](https://github.com/constantinpape/torch-em) (`UNet2d`), which most U-Nets on [bioimage.io](https://bioimage.io) use. The step feeds the model one channel, so the model must take a single-channel image. It gives either:

- one channel: the per-pixel foreground probability (the model applies its final sigmoid itself), or
- more than one channel, in which case **Output mode** and **Foreground channel** decide how the foreground probability is taken.

Converting another torch-em U-Net takes two steps with the dev tools of the EVAnalyzer repository: [`export_unet_weights.py`](https://github.com/evanalyzer/evanalyzer/blob/main/tools/export_unet_weights.py) writes the network's weights as a safetensors file, and the `convert_unet` example of the `evanalyzer_nn` crate adds the architecture (from the model's `rdf.yaml`) and writes the model file (`.safetensors`). This needs EVAnalyzer [built from source](https://github.com/evanalyzer/evanalyzer/blob/main/CONTRIBUTING.md#development-setup); the usage is described at the top of `crates/nn/examples/convert_unet.rs`. With `--check=<test_input_0.npy>,<test_output_0.npy>` (the package's test files) it runs the written model on the test input and refuses the conversion if the result differs from the package's test output beyond rounding.

Any tile size works. A U-Net halves the image several times (four times for the usual depth of 4) and fails on sizes that aren't a multiple of 16 then, so EVAnalyzer mirror-pads each tile to that multiple plus a 16 px border - context for the pixels at the tile edge, like the "halo" bioimage.io models declare - and crops the prediction back to the tile. On a GPU the convolutions run in half precision (f16); the results match the CPU's up to rounding. See [Where AI models run](/ai-analysis/overview/#where-ai-models-run).


### Checking the model file

Under **Model path** the step shows what the chosen file is. A U-Net model gets a card - _"✓ U-Net · runs in this step"_ - with the model's name, description, licence and source as far as the file says. A model of another kind (e.g. a SpotNet) is marked in amber with the step that runs it. A file that isn't an EVAnalyzer model (e.g. a Cellpose `.pt` - convert it once), a model this version doesn't run, or a file that can't be read is marked in red. The field's border and the ⚠ in the step's header show the problem too, and a run with the wrong file stops with a message naming the step to use.

## Output mode

| Mode                    | Use for                                                                                                                                                                                                        |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Softmax classes**     | A mutually-exclusive class head (e.g. a 2-class background/foreground classifier). Softmax is applied across channels first, then **Foreground channel** is read (typically `1` for a 2-class head).           |
| **Independent channels** | Independent, already-activated probability maps that are _not_ mutually exclusive - e.g. a foreground-mask channel plus a separate boundary channel. **Foreground channel** is read directly, with no softmax. |

:::caution
Boundary-aware models (mask + boundary heads) must use **Independent channels**. Running softmax across mask and boundary channels, or picking the boundary channel by mistake, is the most common cause of "I get outlines, not filled objects".
:::

## Splitting touching objects

U-Net emits one shared class for "foreground", so two touching objects become a single connected blob after segmentation. How you split them depends on the model:

### Boundary-aware models (recommended)

Models that predict an explicit boundary channel - e.g. bioimage.io's [`affable-shark`](https://bioimage.io/#/?id=affable-shark) (_NucleiSegmentationBoundaryModel_) - let you carve the boundary out as a thin gap between objects:

1. Set **Output mode** to **Independent channels**.
2. Set **Boundary channel** to the model's boundary channel index (commonly `1`).
3. Set **Boundary threshold** (~0.5). A pixel is foreground only where the foreground probability reaches **Probability threshold** _and_ the boundary probability stays below **Boundary threshold**.
4. Chain a plain [Connected Components](/commands/segmentation/connected-components/) afterward - no watershed needed:

```
AI UNet Segmentation (foreground_channel: 0, boundary_channel: 1) → Connected Components → Extract Objects
```

Discarding the boundary channel and relying on watershed instead is the most common reason touching objects "won't split" - a distance-map watershed can't separate a blob that has no waist, and the waist information lives in the boundary channel.

### Mask-only models

If the model gives only a foreground mask (no boundary), chain a distance-map watershed instead:

```
AI UNet Segmentation → Connected Components → Watershed → Extract Objects
```

[Connected Components](/commands/segmentation/connected-components/) labels each blob; [Watershed](/commands/segmentation/watershed/) re-splits any blob containing more than one object. This only works when touching objects form a pinched "peanut" shape - heavily overlapping objects with no waist cannot be split from the mask alone.

## Large tiles

A tile up to the piece size runs through the network whole; a larger one - e.g. of a whole slide - runs in square pieces, each with a margin (halo) as wide as the model's view, so the pieces fit together without seams. **Piece size** sets their side:

- **Auto**: for a model that sees only a limited neighbourhood, as large as this computer's RAM allows - 2048, 1024 or 512 px; the result is the same whatever the size, up to rounding. A model that normalises by the whole image (InstanceNorm) always gets 1024 px with a 128 px halo, because there the piece size changes the result a little (0.06-0.18 % of the pixels) - so it is the same on every computer.
- **Fixed**: the same **Side** for every model on every computer.

As a guide, a U-Net on a slide takes about 2.6 GB at once with 1024 px pieces and about 8.5 GB with 2048 px. In a project file: `"pieceSize": {"type": "AUTO"}` or `{"type": "FIXED", "side": 1024}`.

## Background

Olaf Ronneberger, Philipp Fischer, and Thomas Brox, "U-Net: Convolutional Networks for Biomedical Image Segmentation," *Medical Image Computing and Computer-Assisted Intervention (MICCAI)*, 2015, pp. 234-241.
