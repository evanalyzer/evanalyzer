---
title: SpotNet
description: EVAnalyzer's own small deep-learning network for spot detection - how it is built, how it learns from the spots you click, and when to use it instead of a threshold or Find Maxima.
---

**SpotNet** is a small neural network built into EVAnalyzer that finds **spots**: small, bright, roughly round signals such as vesicles, puncta, foci, single molecules or RNA dots. You don't download it. You train it in a few minutes on your own images by clicking spot centres, then run it in a pipeline with the [AI SpotNet Spot Detection](/commands/ai-segmentation/spotnet/) step.

It answers one question for every pixel: _how likely is this pixel the centre of a spot?_ Each peak in that answer becomes one spot - including two spots that touch, which a threshold merges into one object.

| | |
| --- | --- |
| **Finds** | Spot centres, one one-pixel object per spot |
| **Learns from** | Spot centres you click with the Spot tool, inside training areas you draw |
| **Input** | The spot channel, optionally plus a reference channel |
| **Size** | 6 layers, about 12 000 weights - trains on a laptop CPU, faster on a GPU |
| **Trained in** | **EVA › AI training… › Deep-Learning** - see [Training a Network](/ai-analysis/training-networks/) |
| **Model file** | `.safetensors`, saved in the project's `models` folder |

## When to use SpotNet

Start with the classical tools. They need no training, and for clean images they are as good:

- **[Threshold](/commands/segmentation/threshold/)** + [Connected Components](/commands/segmentation/connected-components/) - well-separated spots on an even background.
- **[Find Maxima](/commands/segmentation/find-maxima/)** - one point per local brightness peak with a prominence; fine when touching spots each have a clear peak.
- **[Wavelet Spots](/commands/filters/wavelet-spots/)** or **[Laplacian of Gaussian](/commands/filters/laplacian-of-gaussian/)** - spots of a known size in noise or on an uneven background.

Reach for SpotNet when these keep failing and tuning doesn't help:

- **Touching or clustered spots** that a threshold merges and Find Maxima splits wrongly or not at all.
- **Spots that look different from image to image** - dim and bright, sharp and blurred. With the training changing brightness at random, one model covers them without retuning a threshold per image.
- **Spots that must be told apart from look-alikes** - bright debris, aggregates, cell edges or out-of-focus blobs that pass every size and brightness filter. SpotNet learns what _your_ spots look like, including their neighbourhood.
- **Spots on a structure that must not count** - e.g. vesicles on top of a serum or matrix background visible in another channel. A model trained with a **reference channel** sees both channels and learns to ignore signal that also shows in the reference, tolerating channels a few pixels out of register.

SpotNet is not the right tool for:

- **Object outlines.** SpotNet returns centres, not shapes. For the area of each spot, grow regions from the centres (see [After SpotNet](/commands/ai-segmentation/spotnet/#after-spotnet)), or segment cells and nuclei with [StarDist](/commands/ai-segmentation/stardist/), [Cellpose](/commands/ai-segmentation/cellpose/) or [U-Net](/commands/ai-segmentation/unet/).
- **Large objects.** It sees about 20 px around each pixel. Spots up to about 10 px across work best; larger objects don't fit its view.
- **Spots closer than the optical resolution.** Two spots that merge into a single blob in the image can't be told apart by any method.
- **Several kinds of spots at once.** One model learns one spot class. Train one model per kind, or classify the spots afterwards with an [AI Object Classifier](/commands/object/ai-object-classifier/).
- **3D.** SpotNet works on 2D planes: z-stacks are trained and analysed per plane or as a projection, as the project's z-stack handling says. Training refuses a project that handles z-stacks as volumes (3D).

## How it works

![SpotNet: the spot channel (and an optional reference channel), scaled to 0-1, goes through six 3 × 3 convolutions with 16 feature maps each and dilations 1, 1, 2, 4, 8 and 1, then a 1 × 1 convolution with a sigmoid. The output is a spot-centre probability for every pixel; its peaks above 0.5 are the spots, one pixel each. Below left: the region one output pixel sees grows from 3 × 3 px after the first layer to 35 × 35 px after the sixth. Below right: along a line through two touching spots the brightness stays above the threshold between them - one object - while SpotNet's probability has two separate peaks - two spots](../assets/figures/ai-spotnet-network.svg)

### 1. Scaling the input

Microscope images come as 8, 12 or 16 bit, with exposures that differ between days and samples. Before the network sees the pixels, each channel is scaled so that its **1st percentile becomes 0 and its 99.8th percentile becomes 1**. The background then sits near 0, the brightest spots near 1, and a few hot pixels don't squash the rest. The same scaling is used in training and in prediction - it is stored in the model file. In the pipeline step it is computed per tile (the whole image when the image isn't processed in tiles); **Normalization** in the step's advanced settings can change it.

### 2. The network

SpotNet is a **fully convolutional network**: a stack of small filters, each sliding over the whole image. A layer reads a 3 × 3 neighbourhood of every pixel from the layer before and writes 16 new values per pixel - 16 _feature maps_, each answering a learned question such as "bright centre, darker ring?" or "edge running left to right?". Each layer is followed by a ReLU, which keeps the positive answers and sets the rest to 0.

| Layer | Filter | Dilation | Output | Sees (px) |
| --- | --- | --- | --- | --- |
| 1 | 3 × 3 | 1 | 16 maps | 3 × 3 |
| 2 | 3 × 3 | 1 | 16 maps | 5 × 5 |
| 3 | 3 × 3 | 2 | 16 maps | 9 × 9 |
| 4 | 3 × 3 | 4 | 16 maps | 17 × 17 |
| 5 | 3 × 3 | 8 | 16 maps | 33 × 33 |
| 6 | 3 × 3 | 1 | 16 maps | 35 × 35 |
| Output | 1 × 1, sigmoid | - | 1 map, 0-1 | 35 × 35 |

**Dilation** is the trick that keeps the network small and sharp. A dilated filter reads its 9 pixels with gaps between them - with dilation 4, every 4th pixel. The view of each output pixel doubles from layer to layer without pooling or downscaling, so the network never loses resolution: the probability map has exactly as many pixels as the image, and spot positions are exact to the pixel. Mathematically each output pixel depends on a 35 × 35 px window; in practice the inner ~20 px carry most of the weight, which is why spots of up to about 10 px suit it best.

The last layer combines the 16 maps of each pixel into one number, and a **sigmoid** squeezes it into 0-1: the probability that this pixel is a spot centre.

Applying the network to the whole image at once is the same as asking a small classifier _"is the centre of this 35 × 35 window a spot?"_ at every pixel - only far faster, because neighbouring windows share their computations.

With a **reference channel** the first layer reads 2 channels instead of 1. The filters then learn combinations - "bright in the spot channel, but not in the reference" - and, since the training shifts the reference channel by up to 3 px against the spot channel, they tolerate channels that are slightly out of register.

### 3. From probabilities to spots

A pixel is a spot when its probability is **above the threshold** (0.5 by default) and **no neighbour is higher** - a peak of the map, where a plateau of equal values gives one spot. This _non-maximum suppression_ makes each spot exactly one pixel, its centre, written as its own object with its own ID.

Two spots that touch in the image keep two peaks with a dip between them in the probability map, because the network was trained exactly that way (see below). A threshold on the image itself only sees one bright area.

## How it learns

![Training: 1. You mark spot centres with the Spot tool inside a training area (every spot inside must be marked); a validation area is only checked, never trained on; spots outside every area are ignored. 2. The answer the network should give: a soft hill of height 1 and σ = 1.5 px at every marked centre, 0 everywhere else in the area. 3. Where mistakes count: weight 1 in the area and up to 11 on a spot, nothing outside. Every epoch: 64 random 128-px crops centred in training areas are rotated, mirrored and changed in brightness, the network guesses, the weighted error improves the weights (Adam), and the held-back spots are checked - found within 2 px gives F1. The best epoch is kept; training stops early after 20 epochs without a better one](../assets/figures/ai-spotnet-training.svg)

### What you provide

- **Spot centres** - one click per spot with the [Spot tool](/guide/images/#annotating-the-image) (**X**). A shape you draw in the spot class (a circle, a rectangle) counts as one spot at its centre.
- **Training areas** - rectangles or polygons in a class of their own. Inside an area, **every** spot must be marked: SpotNet learns that an unmarked spot-like thing there is _not_ a spot. Outside every area nothing is learned, so you can annotate a few representative regions instead of whole images. An image without an area counts as fully marked.
- **Optionally, validation areas** - areas in a third class that are never trained on. The training checks itself there after every epoch.

### The answer it should give

From your clicks, SpotNet builds the perfect answer for each training area: a soft **hill** at every marked centre - a Gaussian of height 1 and width σ = 1.5 px - and 0 everywhere else. Where two hills overlap, the higher value counts, not the sum, so a dip stays between close spots. The network learns to draw these hills, and that dip is what lets it separate touching spots.

A hill instead of a single 1 at the clicked pixel forgives clicks that are a pixel off, and tells the network that _next to_ a spot centre is almost right, not completely wrong.

### Measuring mistakes

The error is the **binary cross-entropy** between the network's map and the perfect answer, counted only inside the training areas. Almost every pixel of a spot image is background, so a network that never finds a spot would already be nearly perfect. To prevent that, the pixels on a hill weigh up to **11 times** as much as the background (1 + 10 × the hill's height): missing a spot costs more than a few false alarms.

### One epoch

Each epoch the network sees **64 crops** of 128 × 128 px, each centred on a random pixel in a training area and taken image by image, so only one image is in memory at a time. Every crop is changed at random before the network sees it:

- **rotated** by 0°, 90°, 180° or 270° and **mirrored** - a spot has no orientation;
- **brighter or dimmer**, each channel by its own factor of 0.7-1.4 - exposure shouldn't matter;
- the reference channel **shifted** by up to 3 px against the spot channel - real channels are rarely in perfect register.

The spots move with the crop, and the hills are drawn after the change. The crops go through the network in batches of 8; after each batch the weights are improved with the Adam optimizer (learning rate 0.001). The network never sees the same crop twice, which keeps it from memorizing your examples.

### Checking itself

After every epoch, SpotNet runs on the **held-back** regions - your validation areas, or with **Automatic** and no validation areas, a fifth of the training images (from 5 images on). There, it finds spots as in prediction (peaks above 0.5) and matches them one to one with your marked spots within **2 px**:

- **Found** - how many of the marked spots it found (_recall_);
- **Wrongly found** - spots it found where none is marked;
- **F1** - one number combining both; 1 is perfect.

The epoch with the best F1 is kept - not the last one and not the one with the lowest error, because a network that is still unsure everywhere can have a low error while it finds nothing. Training stops early when F1 hasn't improved for **20 epochs** (counted once it finds anything), and at the latest after **200 epochs**.

The same images, annotations, settings and **seed** always give the same model. The model file records the seed and all settings.

## Training it yourself

The full workflow - marking images for training, the Spot tool, the settings and reading the progress - is on [Training a Network](/ai-analysis/training-networks/). In short:

1. Mark images for training in the images list (image card › **Use for training** › **Training**).
2. Create classes for the spots and for the training areas. Draw areas and click every spot inside them with the Spot tool (**X**). 100 spots or more are a good start.
3. Open **EVA › AI training…**, choose **Deep-Learning**, pick the spot channel and the classes, name the model and click **Train**.
4. Watch the found and wrongly found spots per epoch. The best epoch's spots are shown on the open image while training runs.
5. Click **Add to pipeline**, or set the model in an [AI SpotNet Spot Detection](/commands/ai-segmentation/spotnet/) step yourself.

To improve a model later, mark more spots - especially where it was wrong - and train again with **Start from › Fine-tune a model file**.

## Citation

SpotNet is EVAnalyzer's own network. If you use it in a publication, cite EVAnalyzer - see [Citation](/citation/). **EVA › Export › Citations…** lists it with every other method a project's pipelines use.
