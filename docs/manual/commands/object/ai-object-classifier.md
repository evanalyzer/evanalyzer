---
title: AI Object Classifier
description: Classify already-extracted objects with a Random Forest, k-Nearest Neighbors, or neural-network model trained in the Train Classifier dialog.
commands: [AI_OBJECT_CLASSIFIER]
---

The **AI Object Classifier** command applies an object classifier trained via the app's [Train Classifier dialog](/ai-analysis/training/) as a classification step: every object in the pipeline cache matching **Input Classes** is scored independently, using the same feature recipe used at training time, then remapped through **Segmentation Mapping** into this project's own classes and applied via **Match Handling**.

![Each object's features - shape, intensity and, for the ring features, the ring around it - go through the model; a predicted class with a mapping is applied to the object, an unmapped one leaves it untouched](../../assets/figures/cmd-ai-object-classifier.svg)

It uses the same input-selection logic as [Classify Objects](/commands/object/classify-objects/), but the output class comes from a trained model's prediction instead of a fixed shape/intersection rule - use it where the populations aren't cleanly separable by shape criteria, or to complement a Classify Objects step earlier in the pipeline.

The classifier runs on the CPU.

## Parameters

| Parameter | Description |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Model Path** | Path to a trained object classifier `.evamodel` file, saved from the [Train Classifier](/ai-analysis/training/) dialog |
| **Segmentation Mapping** | Maps each of the model's predicted classes to one of this project's object classes (despite the name, this maps *object* classes, not segmentation classes - a naming quirk carried over from the pixel classifier's equivalent field) |
| **Input Classes** | Restrict scoring to objects that already carry **at least one** of these classes - same OR semantics as Classify Objects' Input Classes (see [Object Classes](/fundamentals/classes/)). With no input class chosen the step does nothing, and the editor warns that it _classifies nothing_ (earlier versions scored every object then, giving objects an earlier step removed a class again) |
| **Match Handling** | What to do with an object's classes once a mapped prediction is applied - see below |
| **Min Certainty** | Objects the model is less sure about than this are left as they are (0 = off, the default). The certainty is the share of trees (Random Forest) or neighbours (k-NN) voting for the class, or the probability of the class (MLP) - see [Improve the model](/ai-analysis/training/#improve-the-model) |

### Match Handling

| Mode (GUI label) | Effect |
| --------------------------------------- | --------------------------------------------------------- |
| **Add class on match** | Add the mapped class alongside the object's existing classes |
| **Reclassify on match** *(default)* | Clear every class the object carries, then assign only the mapped class |

:::note[Unmapped predictions leave the object untouched]
A predicted class with no matching **Segmentation Mapping** entry - including a mapping row still left at its default, unset target - leaves the object's classes completely unchanged, in either **Match Handling** mode. This differs from [AI Pixel Classifier](/commands/ai-segmentation/pixel-classifier/), where an unmapped prediction resets the pixel to `Background`: here, "no rule matched" means "don't touch it," matching how a partially-configured mapping list is expected to behave mid-setup.
:::

## Features

The model brings its own feature list from training, and the step measures the same features. Shape and intensity features are the object's own [metrics](/fundamentals/metrics/), as stored when it was extracted.

The **ring features** describe an object's surroundings: the **mean intensity of the ring** around the object, and the **contrast** - the object's mean intensity minus its ring's. The ring is every pixel at most the model's ring width (5 px unless set otherwise in training) away from the object, cut at the image border. Neighbouring objects inside the ring count - it is the surroundings as they are. The step measures the ring of every object on the channels' images, the same way as in training.

See [Training](/ai-analysis/training/) for choosing the features and the ring width.

The command errors if **Model Path** doesn't exist, or if it points at a model trained as a **Pixel Classifier** instead of an **Object Classifier**.

## Example

An object classifier `debris-vs-ev.evamodel` was trained on two classes: `Background` and `EV` (extracellular vesicle), using shape metrics to separate genuine vesicles from imaging debris that survived thresholding.

```
Model Path:            models/debris-vs-ev.evamodel
Input Classes:         cy5@spot
Segmentation Mapping:  EV → cy5@ev
Match Handling:        Reclassify on match
```

Every `cy5@spot` object is scored; objects predicted as `EV` are reclassified to `cy5@ev`, while objects predicted as `Background` (left unmapped) keep their original `cy5@spot` class untouched.
