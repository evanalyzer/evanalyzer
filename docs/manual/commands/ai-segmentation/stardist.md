---
title: AI Stardist Segmentation
description: Instance segmentation using a pretrained StarDist model.
commands: [STARDIST]
---

The **AI Stardist Segmentation** command runs instance segmentation using a pretrained [StarDist](https://github.com/stardist/stardist) model. Unlike threshold-based segmentation, StarDist predicts individual object instances directly - no [Connected Components](/commands/segmentation/connected-components/) or [Watershed](/commands/segmentation/watershed/) step is needed afterward.

![Each grid cell predicts object probability plus distances along n rays, which trace out a star-convex polygon](../../assets/figures/cmd-stardist.svg)

## Parameters

| Parameter                 | Description                                                                                                                                                                          |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Model path**            | The StarDist model file (`.safetensors`) - see [Getting a model](#getting-a-model).                                                                                                         |
| **Segmentation class**    | The segmentation class assigned to every detected object's pixels.                                                                                                                   |
| **Probability threshold** | Probability above which a grid cell is considered a candidate object centre. Range: 0.0–1.0 (default 0.5).                                                                           |
| **NMS threshold**         | _(advanced)_ Pixel-overlap ratio (intersection / union) above which a lower-scoring candidate polygon is suppressed in favour of an overlapping higher-scoring one. Range: 0.0–1.0 (default 0.3). |
| **Piece size**            | _(advanced)_ How large the pieces are that a large tile runs through the network in: smaller ones take less RAM, larger ones are faster. **Auto** (default) or **Fixed** with a **Side** (default 1024 px, 256-4096) - see [Large tiles](#large-tiles). |
| **Normalization**         | _(advanced)_ How the image is scaled before the model sees it, computed over each tile. **Model default** (default): the tile's 1st and 99.8th percentile become 0 and 1, as StarDist's models were trained. **Percentile**: your own **Low** and **High** percentile (0–100, defaults 1 and 99.8) become 0 and 1. **Off**: the pixels as read, scaled by their bit depth to 0..1. |

## Getting a model

EVAnalyzer runs StarDist 2D itself and reads its model weights as `.safetensors` files with EVAnalyzer's metadata. Check the [Add-ons page](/add-ons/#ai-models) for ready-made models.

To use another StarDist model - e.g. the official `2D_versatile_fluo` from [stardist-models](https://github.com/stardist/stardist-models), or one you trained yourself - convert its model folder (`config.json` + `weights_best.h5`) once with [`convert_stardist.py`](https://github.com/evanalyzer/evanalyzer/blob/main/tools/convert_stardist.py) from the EVAnalyzer repository. It takes the folder that holds the model, the model's name and the file to write:

```bash
pip install tensorflow-cpu stardist safetensors
python convert_stardist.py models 2D_versatile_fluo 2D_versatile_fluo.safetensors
```

Supported are 2D StarDist models with a U-Net backbone, one object class, ReLU activations, no batch normalization and 2 x 2 pooling - the script refuses anything else. The step feeds the model one channel, so the model must take a single-channel image. If the model predicts on a coarser grid than the pixels (e.g. `grid` 2 x 2), the polygons are scaled back to the image automatically.


### Checking the model file

Under **Model path** the step shows what the chosen file is. A StarDist 2D model gets a card - _"✓ StarDist 2D · runs in this step"_ - with the model's name, description, licence and source as far as the file says. A model of another kind (e.g. a SpotNet) is marked in amber with the step that runs it. A file that isn't an EVAnalyzer model (e.g. a Cellpose `.pt` - convert it once), a model this version doesn't run, or a file that can't be read is marked in red. The field's border and the ⚠ in the step's header show the problem too, and a run with the wrong file stops with a message naming the step to use.

## How it works

1. The image is normalized (see **Normalization**), then the model runs on it, producing per-grid-cell probability and ray-distance predictions.
2. Grid cells with probability ≥ **Probability threshold** are converted into star-convex polygon candidates.
3. Candidates are filtered with greedy non-maximum suppression: lower-scoring polygons overlapping a higher-scoring one by more than **NMS threshold** are discarded.
4. Surviving polygons are rasterised directly into the pipeline's segmentation and instance maps, each with a unique instance ID.

The model runs on a discrete GPU when there is one, otherwise on the CPU - see [Where AI models run](/ai-analysis/overview/#where-ai-models-run). On a GPU the convolutions run in half precision (f16); the results match the CPU's up to rounding.

:::tip[Genuine StarDist exports only]
Only StarDist models (object probability + radial distances) work with this command. A boundary-aware U-Net (mask + boundary channels) is a different model type - use [AI UNet Segmentation](/commands/ai-segmentation/unet/) for those instead.
:::

## Large tiles

StarDist pads every side to a multiple of 16 (mirrored), so tiles and pieces of any size work.

A tile up to the piece size runs through the network whole; a larger one - e.g. of a whole slide - runs in square pieces, each with a margin (halo) as wide as the model's view, so the pieces fit together without seams. **Piece size** sets their side:

- **Auto**: for a model that sees only a limited neighbourhood, as large as this computer's RAM allows - 2048, 1024 or 512 px; the result is the same whatever the size, up to rounding. A model that normalises by the whole image (InstanceNorm) always gets 1024 px with a 128 px halo, because there the piece size changes the result a little (0.06-0.18 % of the pixels) - so it is the same on every computer.
- **Fixed**: the same **Side** for every model on every computer.

As a guide, a U-Net on a slide takes about 2.6 GB at once with 1024 px pieces and about 8.5 GB with 2048 px. In a project file: `"pieceSize": {"type": "AUTO"}` or `{"type": "FIXED", "side": 1024}`.

## Background

Uwe Schmidt, Martin Weigert, Coleman Broaddus, and Gene Myers, "Cell Detection with Star-Convex Polygons," *Medical Image Computing and Computer Assisted Intervention (MICCAI)*, 2018, pp. 265-273. The 3D extension used for volumetric data is described in Martin Weigert, Uwe Schmidt, Robert Haase, Ko Sugawara, and Gene Myers, "Star-Convex Polyhedra for 3D Object Detection and Segmentation in Microscopy," *IEEE Winter Conference on Applications of Computer Vision (WACV)*, 2020, pp. 3666-3673.
