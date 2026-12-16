---
title: Blur
description: Box (average) blur for noise reduction.
commands: [BLUR]
---

The **Blur** command applies a box (mean) filter to the image. Every pixel is replaced by the average intensity of its surrounding neighbourhood.

Because every pixel in the window contributes equally, a box blur is the cheapest possible smoothing operation - just a running average - which makes it fast, but it can also leave faint rectangular "ringing" artifacts around sharp edges that a distance-weighted kernel like [Gaussian Blur](/commands/image-processing/gaussian-blur/) avoids.

![A noisy image next to its box-blurred version](../../assets/figures/cmd-blur.svg)

## When to use

Use Blur as a fast, lightweight noise-reduction step before segmentation. For better edge preservation, consider [Gaussian Blur](/commands/image-processing/gaussian-blur/) instead.

## Parameters

| Parameter       | Description                                                             |
| --------------- | ----------------------------------------------------------------------- |
| **Kernel size** | Side length of the averaging kernel in pixels (must be odd; range 3–27) |

### Kernel size guidance

- **3–5** - subtle smoothing, preserves fine structure
- **7–11** - moderate noise reduction for typical fluorescence images
- **13+** - heavy smoothing; fine structures may be lost

## Notes

In image processing, a _kernel_ (convolution matrix) is a small matrix applied to each pixel and its neighbours. A box blur kernel fills every element with 1/N, replacing each pixel with the neighbourhood mean.
