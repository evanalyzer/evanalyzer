---
title: Object Transform
description: Reshape objects by scaling, snapping a circle around them, or replacing them with a fitted ellipse.
commands: [TRANSFORM_OBJECTS]
---

The **Object Transform** command applies a geometric transform to every object carrying **Input class**, keeping the object's bounding-box centre fixed. Depending on the **Output class**, the transformed shape either replaces the input object in place or is added as a new, separate object alongside the untouched original.

![The same nucleus reshaped by four different functions: scale/expand, snap-to-circle, and fitting ellipse](../../assets/figures/cmd-transform-objects.svg)

## Parameters

| Parameter        | Description                                                                                                                                                                                                                   |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Function**     | The geometric transform to apply - see below                                                                                                                                                                                  |
| **Input class**  | Objects carrying this class are the input to the transform                                                                                                                                                                    |
| **Output class** | If unset (or equal to **Input class**), the transformed shape replaces the input object in place. If set, a new object carrying this class is created for each transformed object instead, leaving the input object untouched |

## Functions

| Function            | Description                                                                                                                                             |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Scale**           | Scales the object by a unitless **factor**. Shape is preserved; the object is only shrunk or expanded around its centre                                 |
| **Snap area**       | Draws a circle around the object's bounding box, enlarged by **Extra size** (in the chosen **Unit**) on top of the bounding-box diameter                |
| **Min circle**      | Draws a circle around the object's bounding box, using **Min diameter** as a lower bound - the circle never shrinks below the object's own bounding box |
| **Draw circle**     | Draws a circle with exactly **Diameter** as its diameter. If **Diameter** is 0, the object's bounding box is used instead                               |
| **Fitting ellipse** | Replaces the object with the ellipse fitted to its mask, scaled by **Scale** (values ≤ 1.0 have no effect)                                              |
| **Expand**          | Grows the object outward by **Margin** (in the chosen **Unit**), following its actual contour uniformly. Unlike **Scale**, irregular shapes grow by a flat margin rather than proportionally. Neighbouring objects may grow into each other |
| **Expand Without Overlap** | Grows the objects outward by at most **Margin** (in the chosen **Unit**) without growing into each other - see [Expand Without Overlap](#expand-without-overlap) |
| **Shrink**          | Shrinks the object inward by **Margin**, following its actual contour. Objects that vanish after shrinking are removed                                   |
| **Bounding Box** <span class="evx-new">NEW</span> | Replaces the object with its filled bounding box, grown by **Margin** on every side |
| **Split** <span class="evx-new">NEW</span> | Cuts the object into equal parts side by side - see [Split](#split) |
| **Span** <span class="evx-new">NEW</span> | Draws the area from the object to the nearest objects of another class on both sides - see [Span](#span) |

`Snap area`, `Min circle`, `Draw circle`, `Expand`, `Expand Without Overlap`, `Shrink`, `Bounding Box` and `Span` express their size in a configurable **Unit**: **nm** (the default, uses the pixel size), **µm** or **px**.

## Expand Without Overlap

**Expand Without Overlap** grows all objects of **Input class** together, as CellProfiler's ExpandOrShrinkObjects ("Expand objects by a specified number of pixels") does:

- Every pixel that belongs to none of the input objects and lies within **Margin** of one (straight-line distance to its nearest object pixel) goes to the **nearest** object.
- Where two objects grow towards each other, they meet halfway and don't overlap. A pixel exactly as far from two objects goes to one of them, the same one as in CellProfiler.
- With a large **Margin**, the objects grow until they touch - every pixel in reach goes to its nearest object, much like [Voronoi](/commands/object/voronoi/), but measured from the object's outline instead of its centre.
- In **nm** or **µm**, the margin is converted to pixels with the mean of the x and y pixel size and may be fractional: 2.5 px also reaches the diagonal neighbour 2 px across and 1 px down.

Only the input objects block each other. Objects of other classes are ignored - the grown objects may cover them.

![Two nuclei grown by the same margin: with Expand their grown shapes overlap, with Expand Without Overlap every pixel goes to the nearer nucleus and the two meet along a line halfway between them](../../assets/figures/cmd-transform-objects-expand.svg)

## Split

**Split** divides an object into strips of the same size, for example the lane area of a blot into its lanes. Each part is the object's pixels in one strip; a strip without any gives no part.

| Setting | Description |
| --- | --- |
| **Direction** | **Columns** - parts side by side (default); **Rows** - one above the other |
| **Shape** | **Box** - straight cuts across the bounding box (default); **Four Corners** - cuts that lean with the sides of a tilted four-cornered object, such as one made by [Span](#span) |
| **Count** | **Manual** - always this many **Parts**; **Auto** - finds the number, between **Min Parts** and **Max Parts**, that fits the repeating pattern of a **Channel** best. Auto needs regular parts with visible gaps between them. |
| **Placement** | **Even** - from the object's edge (default); **Fit To Channel** - shifts the cuts by up to half a part, so they lie in the dark gaps of a channel |

To number the parts or link them to the area they came from, use [Relate Objects](/commands/object/relate-objects/).

## Span

**Span** replaces an object with the four-cornered area that reaches from it to the nearest object of **Reach Class** on either side - for example from a row of bands to the ladders left and right of it, also when the blot is tilted.

| Setting | Description |
| --- | --- |
| **Direction** | **Columns** - reaches left and right (default); **Rows** - up and down |
| **Reach Class** | The objects the area reaches to |
| **Missing Side** | Where there is no such object on a side: **Own Edge** - the area ends at the object's own edge (default); **Remove** - the object gives no area |
| **Gap** | Space left free in front of a reached object |
| **Margin** | Added to both long sides of the area |

## Behaviour Notes

- The transform keeps the object's bounding-box centre fixed - only the shape and/or size change. **Split** and **Span** give areas of their own. **Expand** and **Expand Without Overlap** grow along the outline instead, and the centre can move where a neighbour stops the growth.
- A transformed shape that would extend past the image border is clipped, and the resulting object is flagged as touching the edge (same as any other object at the image boundary).
- Only objects carrying **Input class** are processed; objects without that class are left untouched.

## Example: Approximating a cell area around each nucleus

```
Function:     Min circle
  Min diameter: 30000
  Unit:         nm
Input class:  dapi@nucleus
Output class: cell@area
```

This creates a new `cell@area` object around every detected nucleus, at least 30 µm (30000 nm) in diameter, without modifying the original nucleus objects - useful as a quick cell-area proxy when no cell-surface stain is available (compare with [Voronoi](/commands/object/voronoi/) for a partition-based alternative).

Where nuclei lie close together, these circles overlap. **Expand Without Overlap** gives each nucleus a cell area that stops at its neighbours; with a cell or membrane stain, [Propagation](/commands/object/propagation/) follows the stain instead. Neither links the new objects to their nucleus - use [Relate Objects](/commands/object/relate-objects/) for that.
