---
title: AI Cellpose Segmentation
description: Instance segmentation using a pretrained Cellpose-SAM model.
commands: [CELLPOSE]
---

The **AI Cellpose Segmentation** command runs instance segmentation using a pretrained [Cellpose-SAM](https://github.com/MouseLand/cellpose) model - Cellpose-SAM integrates the transformer image encoder from Meta's Segment Anything Model (SAM) with Cellpose's flow-field dynamics for improved generalization over earlier, convolutional Cellpose versions.
Like [Stardist](/commands/ai-segmentation/stardist/), it recovers individual object instances directly - no [Connected Components](/commands/segmentation/connected-components/) or [Watershed](/commands/segmentation/watershed/) step is needed afterward.

Rather than predicting a shape directly, the model predicts a vector field: at every pixel, "which direction is the centre of my cell?" Simulating each pixel's short walk along that field causes every pixel belonging to the same cell to converge on the same point - so instances fall out of _where pixels end up_, which handles irregular and overlapping shapes that a fixed polygon representation (like Stardist's) can't.

![Every foreground pixel is pushed along the predicted flow field toward its cell's centre; shared destinations become one instance](../../assets/figures/cmd-cellpose.svg)

## Usage

1. **Download the model.** The Cellpose-SAM model file (`.safetensors`) is on the [Add-ons page](/add-ons/#ai-models). See [Getting a model](#getting-a-model) below if you need a different checkpoint.
2. **Add AI Cellpose Segmentation to the pipeline.** Point **Model path** at the downloaded model file and tune the parameters below. The step normalizes the image itself (see **Normalization**), so no contrast step is needed before it.
3. **Fill the holes (optional).** Cellpose fills the holes inside every object as the last post-processing step. Add [Fill Object Holes](/commands/morphology/fill-object-holes/) directly after this command to get the same result.
4. **Follow with Extract Objects.** Append [Extract Objects](/commands/object/extract-objects/) after this command (or after Fill Object Holes) - AI Cellpose Segmentation already writes a per-instance label map, so Extract Objects can turn it straight into object records without a Connected Components/Watershed step in between. From there, [Classify Objects](/commands/object/classify-objects/) assigns the final object class.

## Parameters

| Parameter                 | Description                                                                                                                                                                                                      |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Model path**             | The Cellpose-SAM model file (`.safetensors`) - see [Getting a model](#getting-a-model).                                                                                                                               |
| **Segmentation class**     | The segmentation class assigned to every detected object's pixels.                                                                                                                                              |
| **Input channels**         | _(advanced)_ Number of input channels the model expects. The grayscale image goes in channel 0; any further channels are zero-filled (or filled with copies of the image, see **Replicate gray channel**). `2` (cytoplasm + optional nucleus) is standard; `1` is for single-channel exports. Range: 1–3 (default 2), matching Cellpose-SAM's patch-embedding convolution, which only has weights for up to 3 input channels. |
| **Probability threshold**  | Cell probability above which a pixel takes part in the flow dynamics and can be assigned to an object. Range: 0.0–1.0 (default 0.5 - corresponds to Cellpose's default logit threshold of `0`).                |
| **Flow iterations**        | _(advanced)_ Number of Euler integration steps used to follow the flow field. Higher values let pixels in large cells reach their sink, at the cost of runtime. Range: 1–1000 (default 200, matching Cellpose's own default). |
| **Min object size**        | Minimum instance size in pixels; smaller instances are discarded after the dynamics. `0` disables the filter. Range: 0–100000 (default 15).                                                                                       |
| **Max resize**             | _(advanced)_ Longest image side, in pixels, the image is scaled down to before segmentation; the masks are scaled back up to the original size afterwards. Smaller values make large cells look like the cell sizes the model was trained on, and are faster. The scale is taken from the full image, so every tile is scaled the same. `0` (default) keeps the full resolution - the Cellpose web demo uses `1000`. |
| **Flow threshold**         | _(advanced)_ Flow error threshold: an object whose shape doesn't match the flows the model predicted (mean squared error above this value) is removed. Increase to keep more objects, decrease to keep only clean ones. `0` disables the check. Range: 0–10 (default 0.4, matching Cellpose). |
| **Cellpose postprocessing** | _(advanced)_ Build the objects from the flows exactly like Cellpose does: pixels follow the interpolated flows, an object only starts where more than 10 pixels end up together, and pixels that reach no such spot become background. Off, every spot any pixel ends up at starts an object, which can join touching cells. Default: on. |
| **Replicate gray channel** | _(advanced)_ Copy the gray image into every input channel instead of filling the extra channels with zeros. With **Input channels** = 3 this matches Cellpose run on an RGB image whose channels are (nearly) equal. Default: on. |
| **Normalization**          | _(advanced)_ How the image is scaled before the model sees it, computed over each tile. **Model default** (default): the tile's 1st and 99th percentile become 0 and 1, as Cellpose does. **Percentile**: your own **Low** and **High** percentile (0–100, defaults 1 and 99.8) become 0 and 1. **Off**: the pixels as read, scaled by their bit depth to 0..1. See [Normalization](#normalization). |

## Getting a model

The ready-made Cellpose-SAM model is on the [Add-ons page](/add-ons/#ai-models): download the model file file and point **Model path** at it.

EVAnalyzer runs Cellpose-SAM itself and reads its model weights as `.safetensors` files with EVAnalyzer's metadata. To use a different checkpoint (e.g. a fine-tuned one), convert it once with [`convert_cellpose_sam.py`](https://github.com/evanalyzer/evanalyzer/blob/main/tools/convert_cellpose_sam.py) from the EVAnalyzer repository. It takes the checkpoint as the `cellpose` package saves it (e.g. `cpsam_v2` from [huggingface.co/mouseland/cellpose-sam](https://huggingface.co/mouseland/cellpose-sam)) and writes the model file:

```bash
pip install "cellpose>=4" torch safetensors
python convert_cellpose_sam.py cpsam_v2 cellpose_sam_v2.safetensors
```

Only the Cellpose-SAM family (`cpsam`/`cpsam_v2`) is supported - classic Cellpose (v3.x and earlier, the convolutional CPnet architecture) has a different architecture and isn't handled by this command or the conversion script.


### Checking the model file

Under **Model path** the step shows what the chosen file is. A Cellpose-SAM model gets a card - _"✓ Cellpose-SAM · runs in this step"_ - with the model's name, description, licence and source as far as the file says. A model of another kind (e.g. a SpotNet) is marked in amber with the step that runs it. A file that isn't an EVAnalyzer model (e.g. a Cellpose `.pt` - convert it once), a model this version doesn't run, or a file that can't be read is marked in red. The field's border and the ⚠ in the step's header show the problem too, and a run with the wrong file stops with a message naming the step to use.

## How it works

This is a Rust port of Cellpose's own _dynamics_ step, with tiling added for Cellpose-SAM's fixed input size:

1. If **Max resize** is set and the image is larger, it is scaled down so its longest side matches that value.
2. The image is normalized (see **Normalization**). With any extra **Input channels** zero-filled, or filled with copies of the image, it is padded and split into overlapping 256×256 tiles - Cellpose-SAM's ViT encoder only accepts that fixed size. Each tile is run through the model, and the per-tile flow/probability outputs are blended back into one image-sized tensor with a feathered (sigmoid taper) weight per tile, matching Cellpose's own `transforms.average_tiles`, so a segmentation spanning a tile boundary doesn't show a seam.
3. Pixels whose cell probability reaches **Probability threshold** are advected along the flow field for **Flow iterations** Euler steps (the predicted flow is divided by Cellpose's training scale factor of 5 to keep each step near one pixel), converging toward the centre ("sink") of their object.
4. Pixels that converge to the same sink are grouped into one instance. With **Cellpose postprocessing** on, pixels follow the interpolated flow field and an instance only starts where more than 10 pixels end up together, exactly as Cellpose does; pixels reaching no such spot become background.
5. Instances whose shape doesn't match the predicted flows (error above **Flow threshold**) and instances smaller than **Min object size** are discarded; survivors are renumbered to contiguous instance IDs.
6. If the image was scaled down, the masks are scaled back up to the original size and written to the segmentation and instance maps.

The model runs on a discrete GPU when there is one, otherwise on the CPU - see [Where AI models run](/ai-analysis/overview/#where-ai-models-run). On a GPU the matrix products and convolutions run in half precision (f16); the results match the CPU's up to rounding. The first run on a new GPU is slower (about 28 s more for Cellpose-SAM), see the same section. Cellpose-SAM is a large network (a ViT-L encoder): on the CPU it takes much longer than StarDist or a U-Net.

## Normalization

Cellpose scales every image so its 1st percentile becomes 0 and its 99th percentile becomes 1 before the network sees it. The step does the same with **Normalization** = **Model default**, so you get results comparable to the Cellpose GUI without a contrast step in front.

The percentiles are computed over each tile. An image up to 4096 x 4096 px is one tile; on a whole slide every tile is scaled by its own pixels, so a tile that is mostly background has its noise stretched. Use **Percentile** with other **Low** / **High** values to change the range, or **Off** if you have already normalized the image in an earlier step.

:::tip[Choosing between Cellpose-SAM and Stardist]
Cellpose-SAM's flow-based approach handles irregular, elongated, and overlapping-but-distinct cell shapes that Stardist's star-convex polygons can't represent well. For round, convex objects like nuclei, Stardist is faster and equally accurate - see [Choosing a Model](/ai-analysis/overview/#choosing-a-model).
:::

## Background

Cellpose-SAM combines Cellpose's flow-field dynamics with a Segment-Anything-based image encoder:

Marius Pachitariu, Michael Rariden, and Carsen Stringer, "Cellpose-SAM: superhuman generalization for cellular segmentation," _bioRxiv_, 2025.

Carsen Stringer, Tim Wang, Michalis Michaelos, and Marius Pachitariu, "Cellpose: A Generalist Algorithm for Cellular Segmentation," _Nature Methods_, vol. 18, pp. 100-106, 2021.
