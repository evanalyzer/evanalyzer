---
title: AI Models
description: Overview of the deep-learning models EVAnalyzer runs - SpotNet, which you train yourself, and the pretrained StarDist, U-Net and Cellpose-SAM.
---

EVAnalyzer runs deep-learning models as a segmentation step in a pipeline. The models run inside EVAnalyzer itself - there is nothing extra to install, and every package can run them. A model is one `.safetensors` file ([safetensors](https://github.com/huggingface/safetensors) with EVAnalyzer's metadata, which says what the model is). Ready-made models are on the [Add-ons page](/add-ons/#ai-models); each command page says how to convert other models of the same architecture. [SpotNet](/ai-analysis/spotnet/) models you train yourself, in EVAnalyzer.

Looking for a model built from your own annotations rather than one you supply? [Training a Network](/ai-analysis/training-networks/) trains a SpotNet on spots you click, and [Training a Classifier](/ai-analysis/training/) trains a Random Forest, k-Nearest Neighbors, or neural-network pixel/object classifier from examples you paint directly on your images.

These models are steps of a pipeline. The [AI assistant](/ai-assistant/overview/), which helps you build pipelines and answers questions with a large language model, is a chapter of its own.

Four architectures are implemented as pipeline commands:

| Model                                           | Predicts                                  | Separates touching objects?       |
| ----------------------------------------------- | ----------------------------------------- | --------------------------------- |
| [SpotNet](/commands/ai-segmentation/spotnet/)   | Spot-centre probability per pixel - one one-pixel object per spot; trained by you | Yes, directly (one peak per spot) |
| [Stardist](/commands/ai-segmentation/stardist/) | Star-convex polygon per object instance   | Yes, directly                     |
| [UNet](/commands/ai-segmentation/unet/)         | Per-pixel foreground/background mask      | No - requires a follow-up step    |
| [Cellpose](/commands/ai-segmentation/cellpose/) | Flow field (dY/dX) + cell-probability map, via a Cellpose-SAM model | Yes, directly (via flow dynamics) |

---

## SpotNet

[SpotNet](/ai-analysis/spotnet/) is EVAnalyzer's own small network for **spots** - vesicles, puncta, foci, single molecules. Six dilated convolutions give every pixel the probability of being a spot centre, and every peak above a threshold becomes one spot, so touching spots stay separate. There is no pretrained model: you train it in a few minutes on spots you click in your own images, optionally with a reference channel whose structures it learns to ignore.

**When to use it:** spots that a threshold or Find Maxima merges, misses or confuses with debris - see [When to use SpotNet](/ai-analysis/spotnet/#when-to-use-spotnet).

See the [SpotNet](/ai-analysis/spotnet/) page for how it works, [Training a Network](/ai-analysis/training-networks/) for training it, and the [command reference](/commands/ai-segmentation/spotnet/) for the step.

---

## Stardist

[Stardist](https://github.com/stardist/stardist) represents each detected object as a **star-convex polygon**: a set of radial distances from the object centroid to its boundary, sampled at fixed angles. Because the model predicts complete object instances directly, EVAnalyzer's [Stardist](/commands/ai-segmentation/stardist/) command needs no follow-up splitting step - touching, non-overlapping objects (e.g. nuclei) come out already separated.

**When to use it:** objects that are roughly convex and don't overlap - stained nuclei are the classic case.

See the [Stardist command reference](/commands/ai-segmentation/stardist/) for parameters and the supported models.

---

## UNet

[U-Net](https://en.wikipedia.org/wiki/U-Net) is a convolutional encoder–decoder network with skip connections between matching encoder/decoder levels, which preserve fine spatial detail lost during downsampling. EVAnalyzer's [UNet](/commands/ai-segmentation/unet/) command only extracts a **semantic foreground mask** - it has no concept of individual object instances, so touching objects come out as one merged blob unless you address it explicitly:

- **Boundary-aware models** (mask + boundary channels) - use the boundary channel to carve gaps between objects, then a plain Connected Components step.
- **Mask-only models** - chain Connected Components → Watershed to split blobs that still have a "waist".

**When to use it:** irregular or elongated shapes, or any model trained for pixel-level semantic segmentation rather than instance detection.

See the [UNet command reference](/commands/ai-segmentation/unet/) for the full parameter list and both splitting strategies.

---

## Cellpose

[Cellpose-SAM](https://github.com/MouseLand/cellpose) predicts a **flow field**: a vector at every pixel pointing toward the centre of the object it belongs to, plus a cell-probability map. It pairs Cellpose's original flow-field dynamics with a transformer image encoder from Meta's Segment Anything Model (SAM) for improved generalization over earlier, convolutional Cellpose versions. EVAnalyzer's [Cellpose](/commands/ai-segmentation/cellpose/) command follows these flows pixel by pixel until they converge to a sink, then groups pixels that converge to the same sink into one instance - recovering individual objects directly, including ones with irregular or overlapping shapes that defeat star-convex polygons. The ready-made model is on the [Add-ons page](/add-ons/#ai-models).

**When to use it:** whole cells (cytoplasm), irregular morphology, or any case where objects aren't well approximated by convex polygons.

See the [Cellpose command reference](/commands/ai-segmentation/cellpose/) for parameters, the download/setup workflow, and how to convert other checkpoints.

---

## Choosing a Model

```
Spots (small bright dots) rather than cells or nuclei?
  └─ Yes → SpotNet, trained on your spots (or Find Maxima / Wavelet Spots without training)

Does the model predict individual object instances directly?
  ├─ StarDist model (probability + ray distances)              → Stardist
  ├─ Cellpose-SAM model (flow field + cell probability)         → Cellpose
  └─ No, it's a semantic mask (foreground vs. background, optionally + boundary)
              └─ UNet, with Connected Components (+ Watershed or boundary carving)
```

---

## Where AI models run

AI models run on every **discrete GPU** EVAnalyzer finds - a graphics card with its own memory, from NVIDIA, AMD or Intel - and otherwise on the CPU. All they need is the normal graphics driver: on Windows and Linux it must support Vulkan (current drivers do), there is no CUDA or other extra download. Integrated GPUs (sharing the computer's RAM, e.g. Intel's in most laptops) and software renderers are never used. On a Mac with Apple Silicon this means the CPU: its GPU shares the RAM and counts as integrated. See [System Requirements](/getting-started/system-requirements/#gpu-for-ai-models).

To see where AI runs on your computer, open **EVA › About › System**: the **GPU** row names the GPU AI runs on, or says why AI runs on the CPU - see [Checking the GPU](/getting-started/installation/#checking-the-gpu).

- **Choosing the devices** - by default every discrete GPU is used. The setting **AI models only on the CPU** ([Settings](/guide/settings/#viewport), after a restart) keeps AI on the CPU, e.g. when Ollama on the same computer needs the GPU's memory. On the command line, which wins over the setting, `--ai-devices cpu` keeps AI on the CPU and `--ai-devices 0,2` uses only those GPUs (for a server: `workers.ai_devices`, see [Remote Control](/remote/remote-control/)).
- **Several models at once** - each GPU runs one model at a time by default; `--gpu-slots N` (server: `workers.gpu_slots`) lets it run more, for GPUs with memory to spare.
- **Out of GPU memory** - if an image doesn't fit into the GPU's memory, that one run is done on the CPU and the GPU stays in use for the next. If a GPU keeps failing, it runs fewer models at once and is finally given up; then the CPU takes over. The log says so.
- **The first run on a GPU is slower** - EVAnalyzer first finds the fastest way to run each model on that GPU (for Cellpose-SAM about 28 s more on the first image). The result is kept in the `cache/gpu` folder of [EVAnalyzer's folder](/guide/settings/#where-evanalyzer-stores-its-data), so later runs - also after a restart - start at full speed. Another GPU or a new EVAnalyzer version tunes again.
- **Same results** - on a GPU, StarDist, U-Net and Cellpose-SAM compute in half precision (f16), so results differ from the CPU's only by rounding. SpotNet computes in full precision (f32) everywhere.

The [classifiers you train yourself](/ai-analysis/training/) always run on the CPU. [Training a network](/ai-analysis/training-networks/) uses the GPU by default.
