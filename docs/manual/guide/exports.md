---
title: Exports
description: Project exports - the tables, heatmaps, images with objects drawn and R or Python scripts written from every analysis, in the app, on the command line and on a server.
---

An **export** is a recipe kept in the project: which tables, images and scripts to write from an analysis' results, where to write them, and whether to do it after every analysis. Whoever gets the project gets the same files after their run, so an R or Python script written against them keeps working.

An export can write:

- **Data** - tables (CSV or XLSX) and heatmaps (XLSX): a row per object, image, group, folder, coloc pair, measurement value or track, a time course, a profile, the plate and its wells.
- **Drawn images** - a PNG per image with the objects drawn on it.
- **Label images** <span class="evx-new">NEW</span> - a TIFF per image in which every object has its own number (an instance map), for Fiji, QuPath, napari or Python.
- **Scripts** - a Python script kept in the project and run by EVAnalyzer itself, or an R or Python file, run on the tables just written.

The app, the [command line](#on-the-command-line) and a [server](#on-a-server) all write exports with the same code, so the same settings always give the same files.

## The Exports tab

Switch to **Exports** in the bottom bar (`Ctrl+4`). The tab has three parts:

- **Exports** on the left - the project's exports, in the order they run. The head says how many run after analysis (_"2 of 3 after analysis"_); **New** adds one.
- The export picked, in the middle: its **Name**, **Run**, its entries under **What it writes** and where the files go.
- The settings of the entry picked, on the right.

![The Exports tab: two exports on the left, one with the After analysis chip; the selected export's data entry in the middle and its Outputs on the right](../assets/screenshots/screenshot-exports-list.webp)

Each row of the list shows its place, the name, what it writes (_"2 tables · drawn images · script"_), how its last run went (_"✓ 09:14"_) and the **After analysis** chip. Its **⋯** (or a right-click) - the same as **⋯** next to **Run** - has **Run**, **Run on…**, **Duplicate**, **Move up**, **Move down** (the order they run in) and **Delete export…** (asked first).

### Making an export

1. **New** adds an export named _"Export"_ with one **Data** entry that writes a row per image.
2. Give it a **Name**. It must be unique (ignoring case); the command line finds the export by it.
3. Under **What it writes**, **Add** **Data export**, **Drawn images**, **Label images** or **Script** adds an entry. The entries run top to bottom - a script sees everything the entries above it wrote. Hover an entry for **Earlier**, **Later** and **Remove this entry**.
4. Click an entry to set it up on the right.
5. Set where the files go (see [Where the files go](#where-the-files-go)).

Every change is saved into the project (the project has unsaved changes). Something wrong with the export - no output ticked, two entries writing the same file name, a missing script - is shown in a banner above the entries, and **Run** stays off until it is fixed.

### Data export

A data export writes all its outputs with **one filter**: the same columns, values, classes, planes and images. An output that can't take a setting leaves it out and says so once in the run's report - never an error. For different filters, add a second data export.

Its settings have three parts, picked on top of the panel:

**Outputs** - what it writes, any number of them:

| Group | Output | Writes |
| --- | --- | --- |
| **A ROW PER** | **Objects** | `objects` - a row per object |
| | **Images** | `images` - a row per image and class |
| | **Groups** | `groups` - a row per group of images and class: the wells of a plate, or groups by name, from the project's [grouping](/guide/images/#grouping) |
| | **Folders** | `folders` - a row per image folder and class |
| | **Coloc pairs** | `coloc_pairs` - a row per pair of overlapping objects ([Colocalize Objects](/commands/object/coloc-objects/)) |
| | **Measurements** | `measurements` - a row per value of the [measurement steps](/guide/pipelines/#measurement-steps), with its unit |
| | **Tracks** | `tracks` - a row per [track](/guide/results/#tracks) |
| **OVER TIME AND RADIUS** | **Time course - per time point** | `time_course` - a row per time point and line, its values summed up over the line's objects there |
| | **Profile - per radius (e.g. Sholl)** | `profile` - a row per position of a [profile](/guide/results/#profiles) |
| **PLATE AND WELLS (XLSX)** | **Plate heatmap** | `plate.xlsx` - a cell per well |
| | **Wells as heatmap** | `well.xlsx` - a cell per image position in the well |
| | **Wells as list (a row per image position)** | `well_list.xlsx` |
| | **Image heatmap** | `heatmap_<image>.xlsx` - each image's area as a grid of squares |

Some outputs have settings of their own, shown under them once ticked:

- **Tracks** - **At least (time points)**, **Speed in** **px/frame**, **µm/min** or **µm/s**, **Only tracks from the first time point**, **Leave out tracks touching the image edge**.
- **Time course** - **A line per** **Class**, **Image**, **Group** or **Track**; **Tables** **Long (scripts)**, **Wide** or **Both**; **Relative to the first time point (%)**; with **Track** also **Each track with its parents' history**.
- **Profile** - **Profile** picks the profile measurement of the newest analysis; **Rows** **Lines (statistics)** (with **A line per** **Class**, **Image**, **Group** or **All**) or **Each object**.
- **Image heatmap** - **Square size** **32**, **64**, **128** or **256 px**.
- With a heatmap ticked, **Colors (every heatmap)**: **Excel**, **Viridis**, **Plasma**, **Inferno**, **Cividis**, **Coolwarm**, **Red - blue**, **Yellow - green - blue**, **Haline**, **Algae** or **Thermal**.

Below them, **FOR ALL OUTPUTS**:

- **Format (tables)** - **CSV** or **XLSX**. Heatmaps are always XLSX.
- **One file per** - **(one file)**, **Image**, **Group**, **Folder** or **Class**. With XLSX, **Split into** **Files** or **Sheets** (one workbook, a sheet each).
- **Classes side by side (objects, images, wells, folders)** - the classes as column blocks instead of below each other, as **Classes as columns** in the [List](/guide/results/#transpose).
- **Images of the run** - **All**, **Included** (default) or **Left out**.
- **Z-planes** and **Time points** - **All** or a **Range** (from - to, counted from 0). Not for tracks and profiles, which span them.

**Columns** - the value columns, with the same column picker as the [Results List](/guide/results/#list-view): a search, **START FROM** sets, the sections, the intensity grid and the coloc columns. The picker lists the columns of the project's newest analysis. Until you pick, the table writes its default columns (_"The table's default columns - a pick makes them its own."_); **Default columns** goes back to them. **Take the columns of a view** copies the columns of one of the project's [Results views](/guide/results/#views). **Image**, **Class** and **Object ID** are always written - they show ticked and greyed (_always written_). The **CHILDREN** and **LINKED OBJECTS** lists of [Parents and children](/guide/results/#parents-and-children) are here too.

![The Columns part of a data export: search, START FROM presets and the column sections, with Image, Class and Object ID always written](../assets/screenshots/screenshot-exports-columns.webp)

**Values & classes** (with rows that sum up objects - per image, group, folder, a time course, a heatmap) or **Classes** (a row per object):

- **VALUES · OF EACH ROW** - how the objects of a row are summed up: **Mean** (default), **Median**, **Standard deviation**, **Sum**, **Minimum**, **Maximum**, **Skewness** - a column per value and choice. For a time course and tracks also the quartiles **Q1** and **Q3**.
- **CLASSES** - which classes are written. All ticked means every class, also a class new in a later run.
- **Rows for classes without objects** - per image, group and folder also a row for a class without objects there.

### Drawn images

A PNG per image (and plane) with the objects drawn on it, the channels in their colors:

- **Objects drawn as** - **Outline**, **Filled** or **Box**.
- **Brightness** - **As in the viewer** (each channel's display range from the viewer) or **Automatic** (per image).
- **Size (longer side)** - at most **1024**, **2048** (default), **4096** or **8192 px**.
- **Z-planes**, **Time points**, **Images of the run** and **CLASSES** - as for a data export.

Channel colors and display settings are the project's when the export runs.

![A drawn-images entry: objects as outlines, brightness as in the viewer, 2048 px, and the classes to draw](../assets/screenshots/screenshot-exports-drawn-images.webp)

### Label images

<span class="evx-new">NEW</span> A label image (instance map) per image, plane and class: a TIFF in the image's full size where 0 is the background and every object's pixels have its number, 1, 2, … from the top. It is made from the objects' masks in the results; the images themselves aren't needed.

- **Files** - **One per class** (default), or **All classes in one**. One number fits a pixel, so where objects overlap in a file the smaller one is on top: with all classes in one file, a nucleus takes its pixels from its cell. Objects left without any pixel are counted in the run's report.
- **Also a colour picture** - a PNG next to each TIFF with every object in its own colour, to look at - at most 4096 px on the longer side.
- **Z-planes**, **Time points**, **Images of the run** and **CLASSES** - as for a data export. All classes means every class that has objects in the results; an image without objects of a class gets an empty label image.

`label_images.csv` has a row per object and label image: `image`, `class`, `object_id` (the same as in the objects table), `t` and `z` where the results have several, `label` and `file`.

The TIFFs are 16-bit, or 32-bit with more than 65 535 objects, and compressed. A whole slide is one file too: above 8192 px it is stored in tiles, so viewers read only the part shown (as BigTIFF where it could pass 4 GB). Fiji opens those with Bio-Formats. An object of a 3D analysis has the same number on each of its planes.

The results have to hold the objects' masks (**Project settings**, on by default); without them this entry fails and says so.

### Script

**Runs** says where the script runs:

| | The script | Needs |
| --- | --- | --- |
| **In the app** <span class="evx-new">NEW</span> | Python code kept in the project | nothing - works on every computer and server |
| **Python file** | a `.py` file in the project's `scripts` folder | Python and the packages it uses |
| **R file** | an `.R` file in the project's `scripts` folder | R and the packages it uses |

**Its output folder** is the subfolder of the export's folder the script writes into; empty, it is named after the script (`script`, `script_2`, … for scripts in the app).

Switching between the three keeps both the code and the file.

#### Scripts that run in the app

Click the code to open the [script editor](/scripting/editor/). Its **Templates…** read a table, sum it up per image or draw a histogram:

```python
import argparse
from pathlib import Path

import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

objects = pd.read_csv(Path(args.input) / "objects.csv")
summary = objects.groupby("image")["area_px"].agg(["count", "mean"])
summary.to_csv(Path(args.output) / "summary.csv")
print(summary)
```

`--input` is the folder with the tables of this export, `--output` the script's own folder.

**Test run** (`Ctrl+Enter`) runs the entries above the script and then the script on the project's newest analysis, into a temporary folder. Below the code you see what it printed, the **Files** it wrote and its **Variables**. Scripts that take less than a second run again after each change. Test runs aren't available for results on a server.

![The script editor with an export script after a test run: the code, and below it the output, the files and the variables](../assets/screenshots/screenshot-export-script.webp)

The [language](/scripting/language/#python-in-short) is the same subset of Python as in a Script step, with other modules:

- `pandas`, `matplotlib.pyplot` - the common parts,
- `scipy.stats` - `ttest_ind`, `ttest_rel`, `mannwhitneyu`, `wilcoxon`, `f_oneway`, `kruskal`, `pearsonr`, `spearmanr`, `linregress`,
- `math`, `statistics`, `re`, `json`, `csv`, `pathlib`, `os.path`, `argparse`, `sys`, `warnings`.

What the app doesn't have is refused before the script runs, with the line. A script that runs in the app gives the same result in Python, so **⋯ › Save as .py…** makes a file you can go on with in your own Python.

These scripts can read only the export's tables and write only into their own folder. They never need your OK.

#### Script files

A file is called always in the same way:

```
<interpreter> <script> --input <export folder> --output <export folder>/<output>
```

It runs in the project's folder. `<export folder>` is where the tables of this export were just written. Nothing else is passed. The interpreters are `Rscript` and `python3` (`python` on Windows) from the `PATH`; other ones are set in this computer's `settings.json` (`scriptInterpreters`: `r`, `python`). A script's output is shown under the last run.

A script file only runs when you trust it - see [Trusted scripts](#trusted-scripts).

## Where the files go

Under the entries:

- **Where** - **Results folder** (default): the folder of the analysis the export runs for, `<project folder>/results/<date>__<job name>/`. **Folder** is a subfolder in it; empty is the results folder itself. **Fixed folder**: the same folder for every run, relative to the project's folder (e.g. `exports`).
- **A file already there** - **Overwrite** it, or **Keep, new _2** (writes `name_2.csv`, `name_3.csv`, …).
- **Lengths in** - **µm** (default) or **nm**: the unit of lengths, areas and volumes in the tables, also in their column names (`area_um2`, `area_nm2`).
- **Prefix of every file (optional)** - put in front of every file name: `{prefix}_{name}`, e.g. `exp1_images.csv`.
- **Channel names in column headers** <span class="evx-new">NEW</span> - intensity columns end with their channel's name: `intensity_mean_gray_ch0.dapi` instead of `intensity_mean_gray_ch0`, in every table of the export (see [Table format 2](#table-format-2)).
- **Run after analysis** - the same as the chip in the list.

The files are named for what they hold: `objects.csv`, `images.csv`, `groups.csv`, `folders.csv`, `coloc_pairs.csv`, `measurements.csv`, `tracks.csv`, `time_course.csv`, `profile.csv`, `plate.xlsx`, `well.xlsx`, `well_list.xlsx`, `heatmap_<image>.xlsx`, `drawn_images_<image>.png`, and `label_images_<image>_<class>.tif` with `label_images.csv`. With **One file per**, the part is added: `images_A01.csv`, `objects_img_03.csv`. An image is named by its file name without the extension - with its folders added where two images share a name (`A1_img`, `B1_img`). With several Z planes or time points, `_z0002` and `_t0013` are added. In every name, characters other than letters, digits, `-` and `_` become `_`.

## Running an export

- **Run** runs the export on the project's newest analysis.
- **▾** next to it (**Run on…** in **⋯**) lists the analyses of the Results list, newest first, each with its date and number of images (_"24 Nov 2026 07:30 · newest"_, _"96 images"_). Tick the ones to run it on (**All**, **Newest only**), then **Run on 3 analyses**. Each is written into its own results folder, one after the other.

![The Run ▾ menu of an export: the project's analyses with date and image count, the newest ticked](../assets/screenshots/screenshot-exports-run-on.webp)

While it runs, the top bar shows **Exporting** with its progress and **Stop** on every tab, **Run** turns into **Stop**, and the export's settings are locked (_"Running - the settings can be changed again once it is done."_). Only one thing runs at a time: no export starts while an analysis runs, and no analysis while an export runs.

When it is done, **Last run** below the settings says what it wrote, with **Open exported folder** (not for results on a server). Run on several analyses, it has a row per analysis with its files and report, folded while all went well. A note under the top bar says how it went, with **Open folder** and **Open in Exports**. The last run is kept for the session only.

### After every analysis

An export with **After analysis** on runs as the last step of every analysis, into that analysis' results folder. The **Run analysis** dialog lists these exports under **Afterwards** (**Open the Exports tab** opens the tab); one switched off there stays off for that run only. While they run, the analysis' progress in the top bar says **Exporting**, and its **Stop** stops them. The note at the end of the analysis waits for them and says what they wrote - with **Open in Exports** on a problem.

## Export this view

**Export…** in the [results bar](/guide/results/#the-results-bar) writes the [view](/guide/results/#views) shown, as it is now, once:

- a **List** as a table, as its rows show (a row per object, image, group, folder or coloc pair),
- a **Plate** as a plate heatmap,
- **Tracks** and **Paths** as a table of tracks,
- a chart as the table behind it - **Over time** as a time course, **Profile** as a profile, a histogram, boxplot, bar chart or scatter as its values, a [Script chart](/guide/results/#script-chart) as the table its code reads,
- **Trees** as the measurements of the traced neurons.

The dialog **Export this view** names the view and what it shows (_"a row per image · 22 columns · 3 classes · mean"_), and has:

- **Format** - **CSV** or **XLSX** (a plate is XLSX only),
- **Folder** - next to the analysis at first; **Choose…** picks another,
- **Prefix** - put in front of the file name, e.g. `ctrl` → `ctrl_images.csv`,
- **Writes** - the files it writes.

**Export** writes them. A file of the same name already there stays; the new one gets `_2`. Then it says what it wrote (_"Written: images.csv"_), with **Open exported folder** and **Done**.

**Add to project exports** - in the dialog, or after **Export** - keeps the view as a new export of the project, named like the view. Nothing is written then. A view's own menu (right-click its tab, or **⋯** next to the shown view's name) has **Save as export…**, which does the same and opens the new export in the Exports tab. Later changes to the view don't change the export.

A [Script chart](/guide/results/#script-chart) kept as export becomes two entries: a data export `chart` that writes the table its code reads (`chart_objects.csv`, `chart_images.csv`, …), and a script that runs in the app with the chart's code, writing the figures into `chart/` (`chart.png`, `chart_2.png`, … at 300 dpi). In the code, `"chart.csv"` becomes that table and `plt.show()` saves the figures. A prefix set later for the export changes the table's file name - change the script's `read_csv` too.

![The Export this view dialog from Results: format, folder, prefix, and the buttons Add to project exports and Export](../assets/screenshots/screenshot-exports-this-view.webp)

A chart's picture is saved with **Save chart…** in the [Charts](/guide/results/#charts) view instead.

## Trusted scripts

A script can do anything on the computer that you can, so a script **file** that came with a project never runs without your OK. (Scripts that run in the app can only read and write the files of the export, so they never ask.) Before an export runs a script you haven't allowed, EVAnalyzer shows it (**Run the script _name_?**, with **Open in editor**) and asks:

- **Don't run** - leave it out this time,
- **Run once** - run it now, ask again next time,
- **Allow and run** with **Allow this script** - run it without asking while it stays unchanged,
- **Allow and run** with **Trust the folder “_name_”** - run every script in that folder without asking, also after it changes. On a shared folder, other people's changes run too.

The tables and images of the export are written either way. An allowed script is kept by its path and its content: once the file changes, it asks again.

The trusted folders and scripts are kept in `trust.json` in [EVAnalyzer's folder](/guide/settings/#where-evanalyzer-stores-its-data) - never in the project, so a project can't trust itself, and not in `settings.json`, which gets copied to other computers. **EVA › Settings… › Trusted scripts** lists them, marks a script whose file has changed since (_changed_), and takes them back: **Revoke**, **Remove missing**, **Revoke all**. See [Settings](/guide/settings/#trusted-scripts).

<a id="table-format-1"></a>

## Table format 2

The tables are written in **table format 2** - what a script can rely on. An export keeps the format it was made with (`tableFormat` in the project); a newer EVAnalyzer keeps writing it.

**CSV** - UTF-8 without BOM, `,` between values, `.` as decimal point, `"` quotes where needed, one header line. An empty cell means no value (a class without objects, a value not measured). Numbers are written without thousands separators.

**XLSX** - the same table on the first sheet (or a sheet per part), plus a sheet **About**: each column's name, its label as the app shows it, and its unit.

**Columns, in this order:**

1. Where the row belongs: `image` (the image's path relative to the image folder; not in group and folder rows), `group` and `folder` where rows are grouped by them, `class` (left out in a file per class), `object_id` for objects, `track_id` for tracks (and for objects when the column is picked).
2. `t` and `z` (counted from 0) - only where the results have several.
3. The value columns, in a fixed order of column types (not the order they were ticked in).
4. Rows per image only: `marker` (`red`, `orange`, `yellow`, `green`, `blue`, `purple`) and `note` - the image's [note and marker](/guide/images/#notes-markers-and-leaving-out), empty where it has none.

Object rows have no `count` column (it would be 1 in every row).

**Column names** are made for scripts: lower case, only `a-z`, `0-9` and `_`.

- Lengths, areas and volumes carry the unit picked under **Lengths in**: `area_um2`, `perimeter_um`, `feret_diameter_um` (`area_nm2`, … with nm). Pixel values end in `_px`, intensities in `_gray` (`intensity_mean_gray_ch1`).
- Intensities say the channel's number, from 0: `intensity_mean_gray_ch0`. Its name is in the **About** sheet of a workbook. With **Channel names in column headers**, the name follows at the very end, after a dot: `intensity_mean_gray_ch0.dapi`, `intensity_mean_gray_ch0_avg.dapi`. Only the number is fixed - the name is the images' (or the project's) and can differ between runs of the same pipeline. It is left out where the images of a run name the channel differently, where it has none, and for results from before the run recorded the names. No other column name has a dot, so a script for several runs cuts the names there first, before it combines their tables:

  ```python
  df.columns = [c.split(".")[0] for c in df.columns]
  ```
- Grouped rows add the aggregation: `area_um2_avg`, `area_um2_median`. The count of objects is `count`.
- Coloc columns are named by their classes: `coloc_with_nucleus`, `coloc_at_least_nucleus_spot_objects`, `coloc_exactly_nucleus_spot_partners`, `coloc_with_no_class_objects`.
- Children and linked objects by their class ids: `children_1_2_count`, `children_1_2_max_area_um2`, `parent_1_id`, `parent_1_area_um2`.
- With the classes side by side, the class is added at the end: `count_nucleus`, `area_um2_avg_nucleus`.
- A measurement column is named by its key (`measurement_threshold_dapi_nucleus`), without a unit. The **Measurements** table has the unit as a column: `image`, `t`, `z`, `region`, `object_id`, `related_object_id`, `class`, `step`, `measurement`, `key`, `value`, `unit`, and `position` for profiles.
- A time course: `class`, the line (`image`, `group`, or `track_id`), `t`, `time_s` (empty without a frame interval), `n_images`, `n_objects`, `n_tracks`, then the values (`area_um2_avg`, … - `…_pct` when relative).
- A profile: the line, `position`, `n_objects`, `mean`, `sd`, `median`, `q1`, `q3`; per object `image`, `class`, `object_id`, `position`, `value`.

Within table format 2, column names, their order and the file names don't change. New columns appear only for values new to the app, and only where an export asks for them - a script that reads columns by name keeps working. Anything else becomes a new table format, which an export only uses when you switch it.

Images directly in the image folder are in the folder `(root)` in the tables (`_root_` in file names). An image whose name the grouping doesn't fit is in the row **No group** of the rows per group.

**From format 1 to 2**, only the names for a group of images changed: the file `wells.csv` is now `groups.csv` and the column `well` is now `group`. Exports of older projects are moved to format 2 when the project is opened - scripts that read these names have to be adapted.

## On the command line

The same exports run with [`evanalyzer cli export`](/cli/cli/#export):

```sh
# The project's exports
./evanalyzer cli export list --project experiment.evaproj

# Run one on the newest analysis, or on given results
./evanalyzer cli export run "Per image for R" --project experiment.evaproj
./evanalyzer cli export run 3 --project experiment.evaproj \
  --results results/20261124T073000Z__run1/ --output /tmp/out
```

`analyze` runs the exports set to run after analysis when it is done; `--export <name>` runs others instead, `--no-exports` none. On the command line there is nobody to ask: a script file that isn't trusted needs `--allow-scripts`, and `--no-scripts` leaves scripts out. `cli export trust` manages the same trusted folders and scripts as the app.

`cli results export csv | xlsx` runs on the same code and writes table format 2 too.

## On a server

Connected to a [server](/remote/remote-control/), an export runs where the results are - on the server - and writes there; **Open exported folder** isn't offered then. Scripts that [run in the app](#scripts-that-run-in-the-app) always run there too. Script files run on a server only if its administrator allows it (`allow_scripts` in the server's `[workers]` settings, with the paths of `rscript` and `python`); it is off by default. Without it, the tables and images are written and the script files are skipped. Your trusted folders and scripts are kept in your user folder on the server.

## In the project file

The exports are the `exports` section of the project file, next to `resultsViews` - see [Project File Schema](/fundamentals/project-schema/#exports). Older versions refuse to open a project saved by this one rather than losing a part of it.

An entry a newer EVAnalyzer wrote (a new kind, a new output) is kept as it is and saved back unchanged. The tab shows it as **Unknown entry** (_"This entry was made with a newer version of EVAnalyzer …"_); its export can't run until EVAnalyzer is updated.
