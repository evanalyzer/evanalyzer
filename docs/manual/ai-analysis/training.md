---
title: Training a Classifier
description: Train your own Random Forest, k-Nearest Neighbors, or neural-network pixel and object classifiers from examples you paint directly on your images.
---

Unlike [AI Models](/ai-analysis/overview/), which run a **pretrained** deep-learning network from a model file, **AI training** trains a lightweight classical machine-learning model - Random Forest, k-Nearest Neighbors, or a small neural network (MLP) - directly from examples you paint on your own images. No external model file is needed to get started; the model is built entirely from your annotations and saved as an `.evamodel` file.

Open it with **EVA › AI training…**. It opens as a sheet on the right, so the image and your annotations stay in view while you set it up.

The sheet - **Train classifier** _from your annotations_ - has three tabs: **Pixel classifier**, **Object classifier** and **Deep-Learning**. This page covers the two classifiers; **Deep-Learning** trains a neural network on the pixels themselves - see [Training a Network](/ai-analysis/training-networks/).

![The Train classifier sheet on the right: the Pixel classifier, Object classifier and Deep-Learning tabs, the sections MODEL, IMAGES, LEARN FROM, FEATURES and SETTINGS, and the name and Train in the footer](../assets/screenshots/screenshot-ai-training.webp)

## Two Kinds of Classifier

| Classifier Type       | Classifies                                                    | Feature source                                                | Comparable to                                                                                                    |
| --------------------- | ------------------------------------------------------------- | ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| **Pixel Classifier**  | Every pixel of an image, independently                        | Intensity and texture/edge filters computed around each pixel | ilastik-style pixel classification                                                                               |
| **Object Classifier** | Objects already extracted by a pipeline (or painted directly) | Shape and per-channel intensity metrics of each object        | A learned alternative/complement to [Classify Objects](/commands/object/classify-objects/)'s rule-based criteria |

A **Pixel Classifier** produces a segmentation mask - the same output shape [Threshold](/commands/segmentation/threshold/) produces - so it slots into a pipeline before [Connected Components](/commands/segmentation/connected-components/)/[Extract Objects](/commands/object/extract-objects/).
An **Object Classifier** instead scores objects that already exist in the pipeline cache, the same input [Classify Objects](/commands/object/classify-objects/) works from.

## The sheet

All three tabs have the same sections, which fold at their heads:

| Section | What it is for |
| --- | --- |
| **MODEL** | Which kind of model learns, and whether it starts new or from a file |
| **IMAGES** | Which images the examples come from |
| **LEARN FROM** | The classes to learn, with their number of examples |
| **FEATURES** | What the model looks at |
| **SETTINGS** | The settings of the model, and how much is held back to check it |

The footer has the model's name (**Save as**) and **Train**, and says whether the examples are enough.

## Workflow

### 1. Provide examples with the painting tool

Both classifier types learn from objects you draw in [annotate mode](/guide/images/#annotating-the-image) (Rectangle, Ellipse, Polygon or the Brush), independent of any pipeline.

- **Pixel Classifier** - paint a few representative patches of each class you want to predict, **and paint a couple of background patches too**. The classifier needs negative examples of everything that _isn't_ a target class, not just positive examples of the classes themselves - a model trained only on "Nucleus" patches has never seen what a non-nucleus pixel looks like.
- **Object Classifier** - give whole objects a class: paint around them, or give the objects a segmentation pipeline found a class. The examples can also be checked one by one with **Review examples**.

:::tip[Background is always included]
`Background` is always included as a prediction target (index 0), even if left unticked under **LEARN FROM** - so painting background examples and assigning them the `Background` class is enough; you don't need to explicitly select it.
:::

### 2. Open AI training and pick the model

Open **EVA › AI training…** and pick **Pixel classifier** or **Object classifier**. Under **MODEL**, choose the type: **Random forest**, **k-nearest neighbours** or **MLP neural net** - see [Choosing a Model](#choosing-a-model).

**Start from** is **New**, or **Load a file** to take the settings of a model you saved before. Change them, and **Train** makes a new classifier.

### 3. Choose the images

**IMAGES** says which images the examples come from:

- **Marked for training** (default) - the images marked in the images list: open an image's card and set **Use for training** to **Training** (a folder's or group's **⋯** marks all of its images). Marked images show a grey brain icon in the list; **Show in the list** narrows the list to them. Images marked **Validation** are left out by the classifiers.
- **Only this image** - just the image you look at, whatever is marked.

### 4. Choose the classes

**LEARN FROM** lists the project's classes with their examples: marked pixels for a pixel classifier, objects for an object classifier. The list follows while you draw. Untick a class to leave it out. Two classes are enough to start; **+ New class** adds one.

For an object classifier, **Copy pipeline objects…** copies the objects of the preview as annotations, so you only have to give them a class. **Review examples ›** lists every example with its class and area. **Show** points at it on its image, where you can change its class; untick a bad example to leave it out. Objects with an unusual area are orange.

### 5. Pick the features

**FEATURES** has the channels and a preset - **Recommended** is a good start. **Customize** opens the full table. See [Pixel features](#pixel-features) and [Object features](#object-features).

### 6. Check the settings

**SETTINGS** shows the few settings of the model that matter most; **More model settings ›** shows the rest. Two are the same for every model:

- **Held back** <span class="evx-new">NEW</span> - the share of the examples the model never trains on. It is tested on them afterwards, which gives its accuracy. With 0 % nothing is checked.
- **Seed** - the same seed and examples give the same model.

### 7. Train

Name the model under **Save as** and click **Train**. The footer says whether the examples are enough, and warns when a class has very few, or far fewer than another.

The project must be saved first (the model is stored next to it). Training refuses a project whose z-stacks are set to **3D**. No training starts while an analysis runs.

You can close the sheet while it trains: a **Training** pill in the top bar shows the progress on every tab and can cancel it.

When it is done, the result shows the **accuracy** on the examples held back - _"right on the 20 % of marked pixels held back"_, from 0 to 1 - also per class. A class with a low value needs more or better examples. **‹ Change setup and train again** goes back.

### 8. Use the model in a pipeline

The trained model is saved to `<project>/models/<model name>.evamodel`; **Show in folder** opens it.

When a newer EVAnalyzer saves classifiers in a different format, older `.evamodel` files are refused with _"the classifier … was saved by an older version of EVAnalyzer - train it again"_ - train the model again from the same annotations. Trained classifiers run on the CPU.

- If a pipeline already uses the model, it reloads it, and with **Auto preview** on the [preview](/guide/pipelines/#live-preview) shows the new result right away.
- If no pipeline uses it yet, **Add to pipeline** adds one named _"AI · <model name>"_: for a pixel classifier an [AI Pixel Classifier](/commands/ai-segmentation/pixel-classifier/) on the first trained channel, followed by Connected Components and Extract Objects; for an object classifier an [AI Object Classifier](/commands/object/ai-object-classifier/) whose input classes are the classes the enabled pipelines give objects - so objects an earlier step removed stay removed. The new pipeline is shown and previewed; **Undo** removes it again.

You can also add an AI Pixel Classifier or AI Object Classifier step yourself and point it at the file.

### Improve the model

Look at the preview on images the model hasn't seen. Where it is wrong, paint a few more examples of the right class and train again. A few examples at the mistakes help more than many where it is already right.

How sure the model has to be is set with **Min Certainty** in the [AI Pixel Classifier](/commands/ai-segmentation/pixel-classifier/) and [AI Object Classifier](/commands/object/ai-object-classifier/) steps: pixels less sure than it become background; objects less sure than it are left as they are.

### Z-stacks and time-lapses

Each example is trained on the image an analysis would use it on, by the project's [z-stack setting](/guide/images/#z-stack):

- **Slice** (the planes one by one): each example on its own plane of its frame. Examples drawn while a projection was shown are left out.
- A projection (**Max**, **Min**, **Avg**, **Sum**, **Mid**): each example on that projection of its frame - the examples drawn on single planes as well as those drawn on the projection.

An annotation remembers whether it was drawn on a plane or on a projection, and the image shows it only where it belongs: one drawn on a plane on that plane and on the projections of its frame; one drawn on a projection only on the projections. So for a z-stack analysed as a Max projection, draw your examples on the Max view.

## Choosing a Model

| Algorithm                                           | Good default when...                                                                                                | Key defaults                                                                                                                                                                                      |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **[Random Forest](/ai-analysis/random-forest/)**             | You want a robust first try - insensitive to feature scale, tolerates noisy or redundant features well              | 50 trees, max depth 20 (capped deliberately - a pixel classifier re-walks every tree for _every pixel of every image_ at inference time, so depth/tree-count trade accuracy for prediction speed) |
| **[k-Nearest Neighbors](/ai-analysis/k-nearest-neighbors/)** | Classes form simple, well-separated clusters in feature space                                                       | k = 5, Euclidean distance, distance-weighted voting, Cover Tree search                                                                                                                                                |
| **[Neural Network (MLP)](/ai-analysis/neural-network-mlp/)** | You have a larger, more varied set of labeled examples and a feature set too complex for a simple decision boundary | Hidden layers `64, 32`, ReLU, 200 epochs, Adam optimizer (learning rate 0.001)                                                                                                                    |

For the MLP, watch the two loss curves: if the held-back loss climbs while the training loss keeps falling, the model is overfitting. Add more and more varied examples or use smaller hidden layers, rather than training longer.

See [Random Forest](/ai-analysis/random-forest/), [k-Nearest Neighbors](/ai-analysis/k-nearest-neighbors/), and [Neural Network (MLP)](/ai-analysis/neural-network-mlp/) for a detailed look at how each algorithm actually works.

<a id="feature-best-practices-pixel-classifier"></a>

## Pixel features

**FEATURES** for a pixel classifier has three parts; the table opens with **Customize – filters × sizes ›**:

- **The channels** - a chip per image channel; tick one or more. Every feature is computed on each ticked channel, so a model can learn from several channels at once. The model remembers the channels by number (and their names, for information); applying it to an image that lacks one of them fails with _"… needs image channel N, which this image doesn't have"_.
- **Simple | Recommended | All** - presets for the table below. Editing the table makes it **Custom**; **Reset** goes back to the preset.
- **The table** - one row per kind of feature, one column per **Size (px)**. Tick a cell to use that feature at that size; rows with options (Hessian, structure tensor, rank filter) pick which one in a dropdown beside their name.

| Row | Captures | Options |
| --- | --- | --- |
| **Raw image (as it is)** | the pixel's own intensity, unfiltered - one box, no sizes | |
| **Gaussian blur** | the intensity smoothed over the size | |
| **Gaussian gradient (Sobel)** | edges: where the intensity changes | |
| **Laplacian of Gaussian** | spots and blobs: round bright or dark specks | |
| **Hessian of Gaussian** | lines and ridges: fibres, membranes, cell borders | determinant, eigenvalue 1, eigenvalue 2 |
| **Structure tensor** | texture: how aligned the pattern is | coherence, eigenvalue 1, eigenvalue 2 |
| **Rank filter** | median / mean / min / max around the pixel | median, mean, min, max |

**Size:** _Gaussian σ = size / 2, rank filter radius = size_. The table starts with the sizes 1, 2, 4, 8 and 16 px; **+ size** adds one (up to 16 px, at most 10 columns), a click on a size's head removes it (one always stays). The blur, gradient, Laplacian and Hessian rows smooth with that Gaussian first, then apply their filter; the structure tensor uses it as its own scale.

| Preset | Ticks |
| --- | --- |
| **Simple** | Raw image; Gaussian blur at 1 and 4; Gaussian gradient at 1 |
| **Recommended** | Raw image; Gaussian blur at 1, 4 and 16; Gaussian gradient at 1 and 4; Laplacian of Gaussian at 2 and 4; Hessian of Gaussian at 2; Rank filter at 4 |
| **All** | Every cell of every row at the default sizes |

A few rules of thumb (the same approach ilastik's pixel classification is built around):

- **Combine a few filter types across several sizes**, rather than many filter types at one size - small sizes pick up fine detail, larger ones add regional context.
- **Pick the channels that tell the classes apart.** Each ticked channel multiplies the number of features.
- **Colour (RGB) images are supported.** A colour image is one channel in an analysis, so the channel chips show a single chip, **Image (RGB)**. Every feature is computed separately on its red, green and blue planes, so the classifier sees the colour information. A model trained on colour images can only be applied to colour images, and one trained on grayscale images only to grayscale images - EVAnalyzer refuses to apply it to the other kind. All training images of one model must therefore be of the same kind; a mixed set is refused before training starts.
- More features cost more inference time (every pixel of every image needs every feature computed) without necessarily improving accuracy - start small and add features only where the classifier is actually confusing two classes.

<a id="choosing-object-metrics-object-classifier"></a>

## Object features

**FEATURES** for an object classifier has the channels, a preset - **Shape only**, **Recommended** or **All** - and, under **Customize**, two parts:

- **SHAPE** - **Area**, **Perimeter**, **Circularity**, **Solidity**, **Aspect ratio**, **Roundness**, **Max Feret**, **Min Feret**, **Eccentricity**, **Major axis**, **Minor axis**, **Compactness**, **Orientation** and **Touches edge**.
- **BRIGHTNESS** - a table of statistics × channels: **Mean**, **Median**, **Std dev** (_how uneven_), **Min / Max**, **Quartiles**, **MAD** (_uneven, robust to specks_), **Sum** (_grows with size_), **Ring mean** (_the surroundings_) and **Contrast to ring** (_stands out_). Click a channel or statistic to tick its column or row.

The ring statistics are measured in a ring around each object - every pixel at most **Ring width** px from it (default 5 px, neighbouring objects included). **Ring mean** is the mean intensity of the ring, **Contrast to ring** the object's mean minus the ring's. **Ring width** is shown as soon as a ring statistic is ticked.

**Shape only** ticks Area, Perimeter, Circularity, Solidity, Aspect ratio, Max Feret and Eccentricity; **Recommended** adds Mean, Median and Std dev of every channel; **All** ticks everything.

The intensities are measured on the image itself - under each object on the image an analysis uses it on (its own plane of its frame, or with a z-projection that projection of its frame - see [Z-stacks and time-lapses](#z-stacks-and-time-lapses)), every channel at full resolution - the same way the [AI Object Classifier](/commands/object/ai-object-classifier/) step measures them, so training and the pipeline see the same values. With shape features alone no image is read. An image that can't be read is reported and its objects skipped.

_Class and position are never used._ Including the class would leak the training label itself, and position would teach the model _where_ an object is instead of _what it looks like_, a classic overfitting trap.

Pick a handful of features that actually distinguish your classes rather than checking everything - e.g. Circularity + Solidity to separate round vesicles from irregular debris, or a channel's Mean or Contrast to ring to separate marker-positive from marker-negative objects. Fewer, meaningful features generalize better from a limited set of hand-labelled examples.
