---
title: Images
description: Browse images by folder or by group, note and mark them, view their channels, adjust the histogram, and annotate them.
---

In **Images** mode (`Ctrl+1`) the **Images** panel on the left lists every image file found in the project's image folder. Without images it says _"No images yet"_, with **Select folder**.
Open a folder with **EVA › Select image folder…** (`Ctrl+Shift+O`) or the folder button in the panel's head; the refresh button reads the folder again.

## Images panel

The panel's head shows **Images** with their number, the folder on a line of its own, and **List settings** ([below](#list-settings)). Click the folder to select another one; the button at its end reads it again. **Folders | Groups** (**List the images by**) switches between two ways of listing them.

Each image is one line: its name, ✎ when it has hand-drawn objects, a grey brain when it is [used for training](#notes-markers-and-leaving-out) (with a ✓ for validation), its [note and marker](#notes-markers-and-leaving-out), and its state as a dot - the legend above the list says what the dots mean:

- **analysed** (filled) - part of the analysis open in [Results](/guide/results/),
- **preview** (an amber ring) - previewed in this session,
- **new** (a faint ring) - not looked at yet.

Size and channels are in [Image info](#image-info). Type into **Search files and notes… (Ctrl F)** to filter by file name or note. Click a row to show the image - it is also the image the [live preview](/guide/pipelines/#live-preview) runs on.

### When the images have moved

A project keeps its image folder and the images' paths in it. When it opens and the images aren't found there - the folder was moved or renamed, the project was copied to another computer, or a drive isn't connected - **Images missing** says so, names the folder it looked in and asks: _"Search for them there, or select the folder they're in now?"_

- **Search** - pick the folder the images are in now. The project keeps its list of images, their notes and markers and everything else; only the folder changes. If they aren't there either, the dialog asks again.
- **Select folder** - pick an image folder as with a click on the folder line: the list is read anew from it.
- **Cancel** - the project stays open without its images.

Connect the drive first if that was the reason, then open the project again - nothing needs to change.

<a id="plate"></a>

### Folders or groups

- **Folders** - images in more than one folder get a head per folder with its path, its number of images and how many are analysed (_"✓ 12"_, _"✓ all"_). The head of the folder in view stays pinned at the top of the list while its images scroll by.
- **Groups** - the groups the project's [grouping](#grouping) finds in the image names - the wells of a plate in plate order, or any groups by name - then **No group**. With **Auto** grouping, each folder gets the name pattern that fits its images. A group with images from several folders stays one group; its head says so (_"2 folders"_).

Click a head to fold it. The buttons above the list fold or unfold every head (**Fold all folders** / **Fold all groups**, **Unfold all**) and tick or untick them all. Folded folders are kept in the project (an unsaved change, no undo step).

The box on each head decides what **Run** analyses:

- **Folders** - an unticked folder is **skipped**: the images right in it (not those in its subfolders) are left out of every analysis - in the app, on the command line and on a server. They can still be viewed and previewed. The folders skipped are saved with the project; ticking or unticking is a step for **Undo**.
- **Groups** - an unticked group stays out of the next runs. These ticks are for this session only: not saved, no undo step, kept until another project opens.

The tab that is open decides which ticks count: in **Groups** only the group ticks, in **Folders** only the saved folder boxes. The **Run analysis** dialog says how many images it analyses (_"1 pipeline · 120 of 480 images"_).

### List settings

**List settings** <span class="evx-new">NEW</span> in the panel's head decides which files are listed and how they are grouped. Both are saved in the project.

**Filter** lists the file formats found in the folder with their number of files. Only ticked formats are added. A folder that holds a file named `.evaignore` is never scanned; EVAnalyzer puts one into its own results and exports, so the images it wrote don't end up in the list.

<a id="grouping"></a>

**Grouping** says how an image's group is found:

| Mode | The group |
| --- | --- |
| **Auto** | Detected from the file name: a well (`A01_01.tif`, `Exp_B3_s2.tif`), else the name before the image number (`control_01.tif`). |
| **Custom regex** | Your own regular expression on the file name. Group 1 is the group, 4 the image number. |
| **Folder** | One group per image folder. |

![List settings › Grouping: Auto, Custom regex or Folder, patterns to start from, and the preview of the groups found](../assets/screenshots/screenshot-images-grouping.webp)

For a regex of your own, **START FROM** offers patterns with the number of images each one groups. The regex is checked while you type, and **PREVIEW** shows the groups it gives. **All grouping settings…** opens the [plate settings](/guide/settings/#plate--grouping). For images without a group, **Set grouping…** in the **⋯** of **No group** opens the same settings.

The whole project uses this one grouping: the images list, the pipelines that [run on some groups only](/guide/pipelines/#runs-on), the [results](/guide/results/#grouping-images-into-wells) and the [exports](/guide/exports/).

![Images panel: images list](../assets/screenshots/screenshot-images-list.webp)

![Images panel, Groups: images by group](../assets/screenshots/screenshot-images-plate.webp)

### Notes, markers and leaving out

Every image can carry a note, a colour marker, a mark to leave it out of the results and a training role:

- **Marker** - none or one of six colours (red, orange, yellow, green, blue, purple), to find the image again.
- **Note** - free text, _"What to remember about this image…"_, e.g. _"bubble in the lower left"_.
- **Leave out of the results** - the image is still analysed, but not counted in the results. Optionally with a reason: **Out of focus**, **Artefact**, **Empty**, **Staining** or **Other**.
- **Use for training** - **No** (default), **Training** (every training learns from it) or **Validation** (networks check themselves on it, never learn from it; classifiers leave it out). The [classifier](/ai-analysis/training/) and [network](/ai-analysis/training-networks/) trainings use the images marked here.

Set them in **Note & marker** of [Image info](#image-info), in the popover of a row's **⋯** (or of its note mark), or in the image chip's **Note** in the top bar. With the image shown, `Alt+1` … `Alt+6` set a marker, `Alt+0` removes it and `N` opens the note and marker. A folder's or group's head row has a **⋯** too: its popover sets **Use for training** for all of its images at once (one undo step). Every change is saved into the project at once.

Reading the folder again keeps an unchanged image's whole entry - annotations, channel and display settings, note and marker. An image whose file changed (another size, channels, series or file size) gets a fresh entry and keeps only its note, marker and training role.

The list shows the marks, and the search finds notes. Once an image has a marker, a training role or hand-drawn objects, a filter row appears under the search - and in the image chip's picker: the six colours, then **Training** (_"Only images used for training or validation"_) and **Annotated** (_"Only images with hand-drawn objects"_). Colours combine with OR - an image with any of the chosen colours is listed; **Training** and **Annotated** each narrow the list further. The ✕ (**Show all images**) lists all again.

An analysis copies the notes, markers and left-out images into its results, where the [results' own copy](/guide/results/#leaving-images-out) can be changed without touching the project. Exports write them as the `marker` and `note` columns of the [rows per image](/guide/exports/#table-format-1).

![A row's ⋯ clicked: the popover with the image's name, the markers with green picked, a note, Leave out of the results on with the reasons to pick from, and Use for training](../assets/screenshots/screenshot-images-note-marker.webp)

### Go to image

To switch images without the panel, click the **image chip** in the top bar. **Go to image** opens below it: type parts of the file name or folder - every word must appear in the image's path, in any order and case. The list shows up to 50 matches with their size (_"50 of 812 - type to narrow down"_), the open image ticked and, before you type, scrolled into the middle. `↑` / `↓` (or `Page Up` / `Page Down`) move, `Enter` opens the highlighted image, `Esc` closes. **Show all images** switches to Images mode.

![Go to image under the image chip: "C0" typed, the matching images with their size, Show all images at the bottom](../assets/screenshots/screenshot-go-to-image.webp)

## Image info

**Image info** shows the selected image, read from its file. Click its head to fold it to a one-line summary. Its parts:

| Part | Shows |
| --- | --- |
| **Image** | **Name**, **Series** (the series shown and how many the file has), **Size**, **C · Z · T** (channels, Z planes, time frames), **Pixel type**, **Levels** (pyramid levels), **Acquired**, **Data size**. |
| **Note & marker** | The image's [note, marker, leave out and training role](#notes-markers-and-leaving-out). Starts folded. |
| **Channels** | A tile per channel with its name and emission wavelength. The picked channel shows what the file says about its acquisition - **Fluorophore**, **Excitation**, **Exposure**, **Gain**, **Binning**, **Pinhole**, **Zoom**, **Detector**, **Light**, **Ex. filter**, **Em. filter**, **Dichroic** - and its **Emission** and colour, editable (see [Channel color](#channel-color)). |
| **Calibration** | **Pixel size** **X · Y · Z** in nm and the frame **Interval** in seconds - editable, see below. |
| **Objective** | **Model**, **Magnification**, **NA**, **Immersion**, **Correction**, **Working dist.**, **Refr. index**. |
| **Microscope** | The stand - **Model**, **Type**, **Serial no.** - and for electron microscopes **Mode** (TEM, STEM, Diffraction or SEM), **Voltage**, **Magnification**, **Camera length**, **Convergence**, **Spot size**, **Defocus**, **Electrons/count**, **Working dist.** and **Probe current**, as far as the file says. Folded, it shows stand · mode · voltage, e.g. _"JEOL ARM200F · STEM · 200 kV"_. |
| **Experiment** | What the file says about the experiment and its owner. |
| **Position**, **Description** | The stage position and the file's description. |

A part the file says nothing about is left out. **Format metadata ↗** opens everything else the file holds as a list of keys and values, with **Search keys and values**.

The values come from the file. Change a wrong pixel size, interval or channel colour; **Reset** brings back the file's value. Changed values apply to the whole project.

![The Image info card: Image, Note & marker, Channels with one picked and its acquisition, Calibration with pixel size and interval](../assets/screenshots/screenshot-image-meta.webp)

### Pixel size

Correct the pixel size if it was not stored correctly in the file - it sets the scale bar and every physical-unit measurement (area, distance) of an analysis.

The Z value is the spacing between two planes of a z-stack. EVAnalyzer never guesses it: if the file doesn't give it, it stays unknown (shown as 0) until you enter it. The [orthogonal views and the 3D view](#orthogonal-views-and-3d-view) draw the planes by it; with an unknown spacing they draw each plane as thick as a pixel is wide, and say so. Enter 0 to make it unknown again.

### Frame interval

The time between two frames of a time-lapse, in seconds, as read from the file (**-** if the file has none). Only a positive number is accepted.

### Channel color

EVAnalyzer colors every channel by its emission wavelength, read from the file. If the file has none or you prefer another color, pick the channel's tile under **Channels** in Image info:

- Pick one of the color tiles below it - each tile is an emission wavelength between 420 nm and 635 nm (pure blue, green and red are at 450, 532 and 635 nm), shown in exactly the color the viewer will use. Or type any wavelength into **Emission** (nm) and press Enter.
- **Reset** goes back to the wavelength stored in the file.

The chosen wavelength is saved in the project and applies to that channel in every image of the project. Classes created with **Add classes from image** in the [Classes](/guide/classification/#add-classes-from-the-image) panel take over the channel colors shown in the viewer.

Channels the file gives no wavelength are shown white. To give them distinct colors instead, switch on **Color channels without a wavelength** in **EVA › Settings… › Viewport** - the colors are then kept in the project as their wavelength.

Colour (RGB) images keep their fixed red, green and blue channel colors - see [Colour images](#colour-images).

![A channel picked in Image info › Channels: its acquisition, the wavelength tiles, Emission and Reset](../assets/screenshots/screenshot-image-channel-color.webp)

## Image panel

The **Image** section at the top of the right-hand panel holds the controls of the viewer.

### Channels

Each channel of the image with its color, its number (**ch 0**, **ch 1**, …) and an eye that shows or hides it. Click a channel to select it - the histogram shows the selected channel.

- **Grayscale** (in the section's head) shows the channels in white instead of their colors. Because overlaid gray channels can't be told apart, only one channel is visible at a time: switching grayscale on keeps the selected channel (or the first visible one), and showing another channel hides the previous one. This holds in [focus mode](/guide/pipelines/#focus-mode) too, also when the focused pipeline reads several channels. The setting is saved in the project.

The bar at the bottom of the image holds the objects: its button shows or hides them (`O`), the slider sets their opacity in percent - see [The image bar](#the-image-bar).

### Histogram

The histogram of the selected channel, with its black and white points as two lines you can drag. The values are in the image's own units (0 to 2<sup>bits</sup>); a grid at round values has its numbers under the axis, black and white in bold - a point off the axis is shown at the edge (_"‹ 185"_).

- **Auto** at the top right auto-scales the channel: black and white from the histogram. A double-click on the histogram does the same.
- **⋯** (**Histogram actions**) has **Auto-scale this channel**, **Auto-scale all channels**, **Log counts** (the counts on a log scale) and **Apply to all images** (these settings for every image of the project).
- The mouse wheel zooms around the pointer, dragging pans; black and white stay where they are. While zoomed, a chip (_"×2.5"_) goes back to the axis before zooming.
- **▾** (**Larger histogram, scale and values**) makes it larger, with **Black point** and **White point** to type, and the **Histogram scale**: **Fit data** (the lowest to the highest value), **Range** (black to white, a quarter more on each side), **Full** (every possible value) or **Axis min** / **Axis max** typed.
- With a [breakpoint](/guide/pipelines/#breakpoints), **Histogram of** **Original** or **Breakpoint** picks which image it shows.

An image opened for the first time is auto-scaled, every channel. To start with the full value range instead, switch off **Auto-scale new images** in **EVA › Settings… › Viewport**. The scaling of each image is kept in the project either way. A [colour image](#colour-images) opens in true colour, with the full range 0-255.

![The Image section: channels with their eyes, Grayscale, the histogram of CY5 with its black and white lines, made larger with Black point, White point and the Histogram scale](../assets/screenshots/screenshot-image-panel.webp)

### Colour images

A colour (RGB) image - a brightfield or H&E slide, a camera picture - shows **RGB · 3 channels** in the panel's head and lists its **Red**, **Green** and **Blue** as channels.

- **Colours linked** (on by default) gives red, green and blue one black and white point, so the colours stay true: the histogram (**HISTOGRAM · RGB**) shows the three curves together, and dragging a line or **Auto-scale** moves all three. Switch it off to give each colour its own range - the histogram then shows the selected colour. Switching it on again gives all three the selected colour's range. The setting is saved in the project.
- To look at one colour alone, hide the other two with their eyes.

An analysis reads a colour image as **one** channel, channel 0 - not as three. In a step's channel picker it is listed as **Image** (_RGB · brightness_); channels 1 and up show _not in this image_, and the checks before a run report a step that reads one of them. Steps that measure intensity use the pixel's brightness. To analyse one colour or another gray value, start the pipeline with [Color to Grayscale](/commands/filters/color-to-grayscale/); to keep only pixels of a certain colour, use [Color Filter](/commands/filters/color-filter/). [AI training](/ai-analysis/training/) lists a colour image as one channel, **Image (RGB)**, and learns from all three colours.

![An H&E section open: the Image section shows the channels Red, Green and Blue, Colours linked on, and the histogram with the three curves](../assets/screenshots/screenshot-image-rgb.webp)

### The image bar

The bar at the bottom of the image holds, from left to right:

- the objects - shown or hidden (`O`) and their opacity,
- for a z-stack **Z**, for a time-lapse **T** (see below),
- the values under the pointer - see [Position and pixel value](#position-and-pixel-value),
- at the far right the button that folds the bar to a small pill. Folded, it still shows the objects toggle, the planes and the values' dots; **Unfold the bar** opens it again.

Where Z / T and the values don't both fit, one of them shrinks to a chip (_"Z 3/12 ▸"_); a click opens it. The scale bar moves up when the bar needs its line.

### Z-stack

For images with several Z planes, the bar at the bottom of the image has a **Z** part: the plane shown (_3 / 12_), **‹ ›** to step through the planes (also `Page Up` / `Page Down`, or the mouse wheel over it), and a menu that picks how the z-stack is shown.

The menu's choices:

| Choice | Shows |
| --- | --- |
| **Slice** | One plane. |
| **Max**, **Min**, **Avg**, **Sum** | A projection of all planes: their maximum, minimum, mean or sum. |
| **Mid** | The middle plane. |
| **3D** <span class="evx-new">NEW</span> | One plane at a time, as **Slice** - the z-stack is treated as one volume. |

The choice is the project's z-stack setting: the live preview and an analysis use it too. **3D** is a preparation for analysing volumes - no command works on volumes yet, so with **3D** the pipeline editor marks every step with an error (_"… works on planes (2D) only, but the project analyzes the z-stacks as volumes (3D) - choose another z-stack setting"_), and neither an analysis nor [AI training](/ai-analysis/training/) starts. Switching between **3D** and the other choices shows **Check the size settings** when steps have size limits set, since a size is an area for planes and a volume for volumes.

### Orthogonal views and 3D view

With **Slice** or **3D**, the Z part of the bar has two more buttons <span class="evx-new">NEW</span>: **3D view** and **Orthogonal views**. Only one of the two views is on at a time.

**Orthogonal views** shows the z-stack from the side, through a yellow crosshair:

- the **XZ** view below the image - the image row at the crosshair, through every plane,
- the **YZ** view right of the image - the image column at the crosshair, through every plane.

The two views follow the image's pan and zoom, and a yellow line marks the plane shown. With the **Move** tool, click (without dragging) into the image to put the crosshair there. Click or drag in the XZ or YZ view to move the crosshair and go to the plane under the mouse. The planes are drawn in their true proportions - as thick as the z spacing over the pixel size; the corner between the views says by how much (_"z spacing × 3.2"_). With an unknown [z spacing](#pixel-size) they are drawn as square pixels, with a note. A stack thicker than its band shows the planes around the current one.

**3D view** covers the image with the whole z-stack, seen from any side: each screen pixel shows the brightest voxel along its line of sight (a maximum intensity projection), in the channels' colors and with their black and white points, as in the image. Drag to turn it, use the mouse wheel to zoom, double-click to go back to the start. For speed the volume is reduced to at most 256 pixels across and 256 planes, and drawn coarser while you turn it. The scale bar and the navigator are hidden in the 3D view.

![A z-stack with Orthogonal views on: plane 24 of 48 with the yellow crosshair, the XZ view below it, the YZ view to its right, "XZ below · YZ right, z spacing × 2" in the corner](../assets/screenshots/screenshot-image-ortho.webp)

![The same z-stack in the 3D view, turned a little: the nuclei and the fibre crossing the stack as a maximum intensity projection](../assets/screenshots/screenshot-image-3d.webp)

### Time-lapse

For images with several frames, **T** steps through the frames (**‹ ›**, `,` and `.`, or the mouse wheel over it). **▶** plays the sequence, at the speed set next to it in frames per second.

### Navigator

A mini-map in the corner shows the whole image with the visible part marked. Click or drag in it to move there. **EVA › View › Navigator** shows it **Auto** (only when zoomed in), **Always** or **Never**.

## Series selection

Some formats (e.g. LIF, CZI, VSI) store several image series in one file - often a full-resolution image and downscaled overviews or labels. The image chip in the top bar shows **Series N of M ▾**; its menu lists every series with its size.

The series is a **project-wide setting**: it applies to every image of the project - viewer, live preview, AI training and analysis all use the same series. When you open an image with several series and none is chosen for the project yet, EVAnalyzer asks once which one to use - **Decide later** keeps asking in this session.

An image that lacks the project's series shows its first series, but an analysis refuses to start rather than measuring it on a different series.

!["Which series" over the image - the series with their sizes, Decide later](../assets/screenshots/screenshot-series.webp)

## Viewing large images

Panning and zooming move the image that is already on screen right away; the sharp version is rendered once the movement stops. For whole slide images, EVAnalyzer can keep earlier high-resolution renders, so panning back or zooming out shows them instead of a blurry overview. How much memory the viewer uses for this - and for its tile and overview caches - is set in [Settings](/guide/settings/#viewport).

Large images that come with pyramid levels (SVS, NDPI, MRXS, CZI, OME-TIFF) are read at the level that fits the zoom. Large images without pyramid levels are read in blocks and subsampled, so they don't need more memory than the screen shows - but every zoom step reads the image again, which can take a few seconds.

### Scale bar

A physical scale bar is drawn at the bottom right of the image, in nm, µm or mm depending on the zoom. If the file has no pixel size, set it in the [image info](#pixel-size).

### Position and pixel value

As you move the mouse over the image, the [image bar](#the-image-bar) shows the pointer's **position** (in µm) and the **value** of every channel - each with a dot in the channel's color, its name as the tip. A colour image shows red, green and blue. Off the image, the last values stay, dimmed. Click the values to fold them to their dots; a click on the dots opens them again - this is kept.

To keep a measurement, use the **Marker** tool (`K`) in [annotate mode](#annotating-the-image) and click the position: a marker with the values of all channels stays on the image. Right-click it to remove it.

![A marker on a spot with the values of all four channels; the image bar shows the position and values under the pointer](../assets/screenshots/screenshot-image-measure-points.webp)

## Annotating the image

Click **Annotate** in the top bar (or press `A`) to draw on the image. The annotate bar appears over the image:

| Tool | Key | What it does |
| --- | --- | --- |
| **Move** | `M` / `Esc` | Pan the image. |
| **Select** | `S` | Select an object. |
| **Marker** | `K` | A [measurement marker](#position-and-pixel-value). |
| **Ruler** <span class="evx-new">NEW</span> | `L` | Drag a line to see its length. |
| **Spot** <span class="evx-new">NEW</span> | `X` | Click to mark a spot - a one-pixel object of the chosen class; right-click removes it. |
| **Rectangle** | `R` | Drag a rectangular region. |
| **Ellipse** | `E` | Drag an elliptical region. |
| **Polygon** | `P` | Click the corners, double-click to close. |
| **Brush** <span class="evx-new">NEW</span> | | Paint a region - a stroke as wide as the brush. |
| **Wand** <span class="evx-new">NEW</span> | `W` | Paint like the brush, but keep to edges. |
| **Eraser** <span class="evx-new">NEW</span> | | Cut away from hand-drawn objects. |

**Paint as** picks the class of what you draw - **+ New class…** creates one and picks it at once. The paint tools and the Spot tool stay off until a class is picked. **Size** sets the width of the brush, the wand and the eraser in pixels. The bar sits centred between the panels; when space is short it drops the **Paint as** and **Size** labels, and beside a wide panel it turns into a column with the class as a colour square.

The brush paints into the selected hand-drawn object, or makes a new one of the chosen class.

The **Spot** tool marks spot centres, e.g. to [train a SpotNet](/ai-analysis/training-networks/#2-mark-the-spots): each click places a one-pixel object of the class painted as - clicking the same pixel again in the same class keeps one spot. A right-click removes the hand-drawn spot under the cursor (the top one if several) and leaves other objects alone - removing those is the eraser's job. Every spot placed or removed is a step of its own for **Undo**.

The **ruler** measures a distance on the image: drag a line, and its length shows beside its end - in pixels and, when the image has a [pixel size](#pixel-size), in nm, µm or mm (the pixel size of each axis is taken into account). Hold `Shift` to keep the line horizontal or vertical. The line isn't saved: the next drag, another tool or another image ends it. The ruler needs no class.

![The annotate bar with the Ruler active; a line dragged from a neuron's soma to the tip of a dendrite, its length beside it: 118 px · 38.2 µm](../assets/screenshots/screenshot-image-ruler.webp)

The **wand** paints the same way, but stops at edges - a stroke inside a nucleus stays inside it. When you let go, it goes along the stroke circle by circle (each as wide as **Size**) and takes only the pixels that look like the pixel at the centre of the circle and are connected to it. "Look like" is decided on what the viewer shows: the visible channels, each scaled to its 1-99 % range in view and smoothed over 3 × 3 pixels, and the color distance of each pixel to the centre pixel, split in two with Otsu's threshold. A circle without a clear edge is taken whole, as the brush does. The wand works on the pixels shown, so zoom in for finer edges. The eraser cuts hand-drawn objects: an object it empties is deleted, the others are measured again. Every stroke and every drawn shape is a step of its own for **Undo**.

Annotations are saved per image in the project, with the plane and frame they were drawn on. One drawn on a plane shows on that plane and on the z-projections of its frame; one drawn while a [z-projection](#z-stack) is shown belongs to the projections of its frame only - it shows there, and only analyses and [AI training](/ai-analysis/training/#z-stacks-and-time-lapses) on a z-projection use it. To measure them and use them in an analysis - for example to count spots inside a hand-drawn region - add [Load Annotated Objects](/commands/object/load-annotated-objects/) to a pipeline. Annotations can also be exported and imported as GeoJSON - for example to and from QuPath - from the Objects panel's ⋯ menu, see [Classes & Objects](/guide/classification/#managing-objects).

![The annotate bar with the Brush active, Paint as tetraspeck@bead, Size 12 px - a painted region on the image](../assets/screenshots/screenshot-annotate-brush.webp)

## Supported formats

See [Image Formats](/fundamentals/image-formats/) for the full list of supported file types.
