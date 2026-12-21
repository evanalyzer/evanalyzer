---
title: Results
description: Viewing, exploring, and exporting analysis results - as a list, on a plate, in charts, or beside the image.
---

EVAnalyzer stores the results of each analysis in a DuckDB database file, in a folder of its own named by the start time and the job name:

```
<project folder>/results/<date>__<job_name>/<job_name>.evadb
```

The folder also holds `<job_name>.evaproj`, a copy of the exact settings that analysis used.

Results written by the current version use results format 2, which can hold [profiles](#profiles). Versions up to 1.1.0-alpha.3 can't open them (_"these results were saved by a newer version of EVAnalyzer … update EVAnalyzer to open them"_). Older results open as before; when an analysis adds to an older results file, the file is upgraded to format 2.

The results hold the objects of the project classes whose **Results** setting is **Objects** (the default), with their measurements. Not stored are:

- objects without a project class (**Unset**, or with their last class removed),
- [intermediate classes](/guide/classification/#what-goes-into-the-results) - an object with only intermediate classes is not stored, one that also has a stored class is stored without them; an intermediate class is not listed among the results' classes,
- parent and colocalization partner entries pointing to an object that is not stored.

Results are a mode of the main window: switch to **Results** in the bottom bar (`Ctrl+3`).

## The results bar

In Results, the top bar holds the results' controls:

- **Analysis ▾** - the analysis shown, picked from every analysis of the project's images (**ANALYSES · N**). With none open the chip says _Pick an analysis_; with none at all the menu says _"None yet - Run writes one"_. The same menu has **Refresh** (it keeps the open analysis), **Show the output folder** and, for the open analysis, **Delete “_name_”** - see [Deleting an analysis](#deleting-an-analysis).
- The project's [views](#views) as tabs - each a **List**, **Plate**, **Charts**, **Tracks**, [**Paths**](#paths) or [**Trees**](#trees) - and **+** (**New view**) to add one.
- On the right a **Z/T** stepper when the data has Z-stacks or time-lapse frames - it applies to whichever view is open -, **Full | Split with image** - the results alone, or [beside the image](#split-with-the-image) (of the charts only for [Profile](#profiles): _"Split view works with List, Plate, Tracks and the Profile chart"_ - another chart shows full width, and the split comes back with Profile) - and **Export…**, which writes the view shown - see [Exporting results](#exporting-results).

The bottom bar shows the number of images (_"81 images · 1 disabled"_).

### The view bar and the panel

Every view has the same layout:

- **The view bar** on top: the view's main choice first (the List's **A row per**, the Charts' **Chart**), on the right how many rows there are with the pages, and **⋯** with the rarely used settings.
- **The panel** on the left: what is shown, in parts picked at its top - for the List **Columns**, **Images** and **Values & classes**, for the Plate **Value**, **Class**, **Summary**, **Plate** and **Look**. **‹** (**Fold the panel away**) gives the view the whole width; the bar then starts with a button that brings it back and a grey line of what is shown (_"All images · all classes · 6 columns"_).

Numbers look the same in every view: whole numbers as they are, thousands set apart from five digits on, other values with three significant digits, and _–_ for no value. Lengths and areas are in µm where the images have a pixel size.

![Results mode, List: the results bar on top, the view bar with A row per, the panel on the left with Columns, Images and Values & classes, the table of objects beside it](../assets/screenshots/screenshot-results-list.webp)

With no analysis open, Results shows the **Analyses** card: every analysis of the project with when it was written and its size. Click one to open it. Its **⋯** (or a right-click) has **Open**, **Show in the folder** (its own folder) and **Delete from disk…**.

![The Analyses card with the analysis dilution_series, when it was written and its size; the menu of one open: Open, Show in the folder, Delete from disk…](../assets/screenshots/screenshot-results-analyses-menu.webp)

### Deleting an analysis

**Delete from disk…** in the Analyses card - or **Delete “_name_”** in the **Analysis ▾** menu for the open one - deletes an analysis you no longer need, to free its disk space. The dialog **Delete the analysis “_name_”?** shows what goes:

- the analysis' folder, relative to the project (e.g. `results/20261023T091000Z__serum/`),
- **Results** (the results database), **Control images (_N_ files)** from [Save Image](/commands/math/save-image/) steps, **Settings of the run** and **Other files**, each with its size,
- **Freed** - the total.

![The dialog Delete the analysis “dilution_series”?: its folder, Results 19.5 MB, Settings of the run 102 KB, Freed 19.6 MB, and the buttons Cancel and Delete 19.6 MB](../assets/screenshots/screenshot-results-delete-analysis.webp)

_"Its folder is deleted from the disk, with everything in it. This can't be undone - export what you still need first."_ The project, its images and its views stay. If the analysis is open, EVA closes it first.

**Delete _size_** (e.g. **Delete 860 MB**) deletes it; the list refreshes, and if the deleted analysis was open, Results goes back to the Analyses card. A file another program still has open can't be deleted: the dialog says so (_"Couldn't delete 1 file - close the program using it and try again"_) and its button becomes **Try again**. An analysis that is still running can't be deleted - stop it first.

Only analysis folders in the project's `results` folder can be deleted this way. Connected to a [server](/remote/remote-control/), it deletes the analysis on the server.

## Views

A **view** is one way of looking at the results, with all of its settings: a List with its classes, columns and aggregations, a Plate with its value and colors, a chart with its axes, and whether the image is shown beside it. The views belong to the **project**, not to one analysis: every analysis of the project opens with the same views, so a view set up once - say _"Spots per cell"_ or _"QC"_ - shows the next analysis the same way.

A new project has four views: **List**, **Plate**, **Charts** and **Tracks**. The tab of a view says its kind (**LIST**, **PLATE**, **CHART**, **TRACKS**, **PATHS**, **TREES**) unless its name starts with it already. A Tracks view is dimmed while the analysis has no [tracks](#tracks).

- Click a tab to show the view. The view shown saves itself: every change of its settings is written into the project (and the project has unsaved changes).
- **+** opens **NEW VIEW**: a **List**, **Plate**, **Charts** or **Tracks** view with the default settings, a [**Paths**](#paths) view (only when the analysis has tracks) or a [**Trees**](#trees) view (only when it has traced neurons), or **A copy of the view shown**. A new view is named after its kind (_"List 2"_), a copy _"… copy"_.
- Double-click a tab to rename it in place - `Enter` takes the name, `Esc` keeps the old one.
- Right-click a tab for its menu: **SHOW AS** **List**, **Plate**, **Charts**, **Tracks**, **Paths** or **Trees** (the view keeps the settings of each kind, for switching back), **Rename…**, **Duplicate**, **Save as export…** (keeps the view as a new [project export](/guide/exports/#export-this-view)), **Back to how it was saved**, **Move left**, **Move right** and **Delete** (not the last view).
- With more views than fit, the tabs scroll and **All views** lists them all (**VIEWS · N**).

Creating, renaming, moving and deleting views can be undone with **Undo** (`Ctrl+Z`).

Views name classes by their id and columns by their key, so they fit every analysis of the project. When a view names a column the analysis shown doesn't have - for example a measurement of a step it didn't run - a banner says so: _"Not in these results, left out of the view: … - the view keeps them for other results."_ The view keeps the column for the next analysis that has it.

The CLI can export a results database the way a view shows it - see [`results export --view`](/cli/cli/#exporting-as-a-view).

![The results bar with the default views List, Plate, Charts and Tracks, a copied view renamed "Wells by count" with its PLATE badge, and the + menu open: NEW VIEW List, Plate, Charts, Tracks, Paths, Trees or a copy of the view shown](../assets/screenshots/screenshot-results-views.webp)

## List View

The **List** view shows the results as a table. The default columns are **Image**, **Object ID**, **Class** (with the class's color), **Area** in px and in µm², and **Circularity**. Each column head has two lines: the name, and below it, small, the unit and how it is summed up (_"px · mean"_). Click a head to sort by it - **▲**, **▼**, then as it was.

The panel has three parts:

- **Columns** - **Find a column - area, mean, coloc…** searches all of them. **START FROM** sets a starting set of columns: **Basic** (image, class, area, circularity), **Shape** (area and every shape value), **Intensity** (the mean of every channel) or **Coloc** (overlap with each class). Below, the columns in foldable sections - **GENERAL**, **GEOMETRY**, **SHAPE**, the measurements, … -, each titled with how many are ticked (_"SHAPE · 1 of 12"_). While you search, every section is open.
  - **Intensity** is a grid: a row per channel, named by its number and the name the images give it (**0 · DAPI**, **1 · GFP**, …; **Ch 0** where the images name it differently or not at all - a long name shows whole on hover), a column per value - **Mean**, **Sum**, **Min**, **Max**, **SD**, **Med**, **Q1**, **Q3**, **MAD**. Click a cell for one value; a click on a channel or a value ticks its whole row or column.
  - **Centroid X** and **Centroid Y** <span class="evx-new">NEW</span>, each in px and nm - where the object lies in the image, from its top left corner.
  - **Measurements** <span class="evx-new">NEW</span> - the values of the pipeline's [measurement steps](/guide/pipelines/#measurement-steps), named _step ID · measurement_ (e.g. **coloc_01 · Pearson**). A measurement of the whole image shows the image's value in every row of that image. A measurement that points to another object - the nearest neighbour, the parent - has a second column **… · object**; click its cell to see that object.
  - The coloc columns ([Coloc columns](#coloc-columns)), and the **CHILDREN** and **LINKED OBJECTS** lists of [Parents and children](#parents-and-children).
- **Images** - **All**, **Included** or **Left out** (the images [left out](#leaving-images-out)), and the **IMAGES** check list with a search.
- **Values & classes** (with rows that group objects) or **Classes** (a row per object) - how each column is summed up, and the **CLASSES** to list. See [Grouping and aggregating rows](#grouping-and-aggregating-rows).

Above the table, the view bar has **A row per**, **N rows** and the page; use the arrows to page through the results rather than scrolling through everything at once.

Click a row to select it; it stays highlighted. **Show on image ↗** - or a double-click - opens the object on its image: the image opens in the editor with the object marked, and a bar over it, **RESULTS · Row 12 of 200 ‹ › Back to results**, steps to the previous or next row's object or takes you back.

![After Show on image ↗: the image with the object marked and the bar "RESULTS · Row 15 of 500 ‹ › Back to results ✕" at the top](../assets/screenshots/screenshot-results-on-image.webp)

### Grouping and Aggregating Rows

**A row per** in the view bar switches the table between:

- **Objects** - one row per object. There is no **Count** column then (it would be 1 in every row).
- **Images** - one row per image and class.
- **Groups** - one row per group of images and class: the wells of a plate, or groups by name. They come from the image names, by the project's [grouping](#grouping-images-into-wells); wells are listed in plate order. Images the pattern doesn't fit are in the row **No group**.
- **Folders** - one row per image folder and class. Images directly in the image folder are in the folder `(root)`.
- **Coloc pairs** - when the analysis has colocalization partners, see [Coloc pairs](#coloc-pairs).

With rows that group objects, the panel's **Values & classes** part has **OF THE OBJECTS IN EACH ROW** - _"Each column summed up over the objects of a row - a column per value."_: one or more of **Average**, **Minimum**, **Maximum**, **Std Dev**, **Sum**, **Median** and **Skewness**. Every numeric column is shown once per value picked (for example the area with **mean** and with **sum** below its name), so you can compare, say, average object size against total covered area per image. **Count** per group or folder is summed from the counts of its images.

Classes without objects in a row are left out; **Show classes without objects** gives them a row of zeros.

![A row per: Images, Values: Average and Sum - columns doubled per value](../assets/screenshots/screenshot-results-table-view-group-by-image.webp)

<a id="transpose"></a>

### Classes as columns

**⋯ › Classes as columns** places the classes next to each other instead of below each other - handy when you want to compare classes per image, or paste the table into a spreadsheet that expects one column block per class.

- With **A row per: Images** (or **Groups**, **Folders**), the table has **one row per image**, and for every class one block of columns (one column per measurement and value).
- With **A row per: Objects**, the n-th object of each class in an image shares row n, with one block of columns per class. A class with fewer objects in that image leaves its block empty in the extra rows. The image name is the first column, the class is given by the block.

The **CLASSES** list decides which classes become column blocks.

![Classes as columns, a row per image: one column block per class](../assets/screenshots/screenshot-results-side-by-side.webp)

### Coloc columns

When the analysis has [Colocalize Objects](/commands/object/coloc-objects/) partners, **Columns** has a **COLOC** box. Its columns tell for each object which of the partner classes it overlaps with:

| Column | An object counts when it has |
| --- | --- |
| **Coloc with B** | a partner of class B (others may be there too). |
| **Coloc at least B, C** | a partner of class B and one of class C (others may be there too). |
| **Coloc exactly B, C** | partners of class B and C and of no other class of the group. |
| **Coloc with no class** | no partner of a class picked under **Overlap with**. |

The box holds, as numbered steps:

1. **Overlap with** - **PARTNER CLASSES**: the classes the columns are made of. Default: all of them.
2. **Each cell counts** - **Yes / no** (_1 if the object overlaps, else 0_ - with rows per image the **Sum** is how many objects overlap, the **Average** their share; there called **Objects that overlap**) or **How many partners** (the number of partner objects of those classes; **Partner objects** with grouped rows).
3. **Columns for** - a block per Colocalize step, with its classes in the head: **EACH CLASS** (_"One column per partner class."_), **AT LEAST** (_"Overlaps all of these classes, maybe more."_) and **EXACTLY** (_"These classes and no other of the group - the columns add up to the count."_). Combinations are only made within a group: one Colocalize step's classes. Each combination is drawn as ● overlaps, ○ must not, · either, per class.
4. **Only combinations some object has** (on by default) - offers only the combinations that occur.

Example: with the partner classes `cy5@spot`, `cy7@spot` and `gfp@spot` from one Colocalize step and a `Cell` row per image, **Coloc exactly cy5@spot, cy7@spot** with **Yes / no** and **Sum** counts the cells that have a cy5 and a cy7 spot but no gfp spot.

The coloc settings are one setting for the List, the [Plate view](#plate-view) and the [Charts](#charts): their value pickers offer the same coloc columns.

<a id="colocalization-details"></a>

### Coloc pairs

**A row per: Coloc pairs** gives every object one row per partner it overlaps with: the object's own columns, then one set of measurement columns per partner class. A row built from a partner of one class shows a dash in the columns of every other partner class - those partners get rows of their own. Rows of the same object share a shading.

![A row per: Coloc pairs - each object once per partner, with the partner's columns per class and dashes in the other classes' columns](../assets/screenshots/screenshot-results-coloc-details-view.webp)

### Parents and children

When a pipeline links objects with [Relate Objects](/commands/object/relate-objects/) - spots to the cell they lie in, say - each child stores one parent per parent class. **Columns** then has two more lists, after the coloc box:

- **CHILDREN** - one entry per link, _"Spot in Cell"_. Ticked, every parent row gets the children's **Count** (**Spot · Count**) and, per aggregation picked under **Of the columns** (the same choice as the values of a row: **Average**, **Minimum**, **Maximum**, **Std Dev**, **Sum**, **Median**, **Skewness**), that aggregate of every ticked numeric column over its children (**Spot · Mean · Area [px]**). The default aggregation is the average.
- **LINKED OBJECTS** - one entry per parent class, _"Parent · Cell"_. Ticked, every child row gets its parent's ID (**Parent Cell**) and its parent's value of every ticked numeric column (**Parent Cell · Area [px]**).

The counts and IDs are links: click a children's count to list just those children, a **Coloc with …** count of one class (with **How many partners**) to list the partners, a parent's ID to show the parent. A bar above the table names what is shown (_"Spot of Cell 3f9a0c21d4e7"_); **← Back** goes back to the full list.

<div class="evx-shot-todo">
<strong>Parents and children</strong>
<span>List view with CHILDREN "Spot in Cell" ticked and Of the columns: Average - the cell rows with Spot · Count and Spot · Mean columns, one count cell hovered as a link.</span>
<code>src/assets/screenshots/screenshot-results-children.webp</code>
</div>

### Leaving images out from the list

Hover a row to see its eye: **Leave this image out of the results** (or **Take this image back into the results**). It applies to the row's whole image, see [Leaving images out](#leaving-images-out). The row of an image left out carries a badge - **Left out** when you left it out, **Excluded** when an [Exclude Image](/commands/measure/exclude-image/) step of the pipeline did; hovering **Excluded** shows the step's reason.

To leave several images out at once, tick their rows (the box at the start of each row, `Shift`-click for a range, the box in the head for the whole page). The bar above the table counts them (_"3 images ticked · 12 rows"_) and offers **Take back in**, **Leave out** and **Clear**.

## Charts

The **Charts** view plots the results instead of listing them. Pick the chart under **Chart** in the view bar: **Histogram**, **Boxplot**, **Bar**, **Scatter**, **Over time**, - when the analysis has profile measurements - [**Profile**](#profiles), or [**Script**](#script-chart): a chart your own Python code draws. The charts are drawn with axes and a legend.

The panel's parts depend on the chart:

- **Value** - the value to plot, with the same column picker as the List (**Find a value - area, mean, coloc…**): a click picks one. For a scatter, **X axis** / **Y axis** on top says which axis the pick is for.
- **Class** - **THE OBJECTS OF** one class.
- **Groups** - what a box, bar or line stands for.
- **Look** - how it is drawn.

The charts:

- **Histogram** bins the value and shows the object count per bin. Under **Look**: the number of **Bins**, **Counts on a log scale**, **Grid lines** and **Whole range**.
- **Scatter** plots two values (**X** and **Y**). Large datasets are downsampled for drawing - **Points drawn** sets how many (**500**, **2 000**, **10 000** or **All**; _"2000 of 41227 objects plotted"_). **X on a log scale**, **Y on a log scale**, **Grid lines**. Click a point to see its object on its image.
- **Boxplot** and **Bar** <span class="evx-new">NEW</span> draw a box (quartile box, median line, whiskers, outlier dots) or a bar (the mean with an error bar) per group. Under **Groups**: **A BOX PER** / **A BAR PER** **Class**, **Image**, **Group**, **Plate row** or **Plate column**; **A VALUE PER** **Object** or **Image - a dot each** (_"Each image one value: its objects' count, or the mean of the value over them - images compared, not objects."_); **BOXES SHOWN** / **BARS SHOWN** ticks which groups are drawn. A class without objects in an image counts as 0 there. Under **Look**: for bars the **ERROR BAR** **± SD**, **± SEM** or **95 % CI (Student's t)**; for boxes **Log scale**, **Mean (diamond)** and the **WHISKERS** **To 1.5 × IQR - the values beyond as dots** or **Min - max**; for both **Grid lines**, **A dot per image**, **n under each box** / **bar**, **% of control (the first box)** / **bar** and the **COLOURS** **A colour per group**, **One colour** or **Control dark, the others grey**. Below the chart, **NUMBERS** lists each box's n, median, quartiles, mean, SD and SEM; **Copy table** copies them. Click a box or bar for its numbers, its colour, **Reset its colour** and **Its objects in the List ›**.
- **Over time** <span class="evx-new">NEW</span> follows a value through the frames of a time-lapse. Under **Groups**, a line per **Class**, **Image**, **Group** or **Track** ([tracked objects](/commands/dataset/tracking/track-lap/)). Under **Look**: each line's spread as a band - **Summary** **Mean ± SD** or **Median + IQR** -, **Grid lines**, **Relative to the first time point** (the change instead of the value), **Individual tracks, faint** (every track behind the lines). For results with divisions or fusions, **History** picks **Own track** (default: each track its own line) or **With parents'** (a line per cell from its first ancestor: a daughter's line starts with its mother's track) - with lines per **Track** or individual tracks. **Export data…** above the chart writes the lines' values per time point - it opens [Export this view](/guide/exports/#export-this-view).

**Save chart…** in the view bar saves the chart: **Format** **PNG**, **SVG** or **CSV data** (the plotted numbers: a row per image, box, bin, point or position). For a picture, **Width** × **Height** or **Size** **One column**, **Two columns** or **As on screen**, for PNG the **Resolution** **150 dpi**, **300 dpi** or **600 dpi**, and **Transparent ground**. _"Exactly the chart on screen - the same look, light colours. Text is about 8 pt."_ **Save…** asks where.

![Charts › Boxplot: a box per class, the panel on Look, the NUMBERS table under the chart, and Save the chart open with PNG and 300 dpi](../assets/screenshots/screenshot-results-boxplot-save.webp)

![The Over time chart: the mean area of gfp@vesicle per time point with its standard deviation as a band, every track faint behind it](../assets/screenshots/screenshot-results-over-time.webp)

![Charts: results histogram](../assets/screenshots/screenshot-results-histogram.webp)

![Charts: results scatter](../assets/screenshots/screenshot-results-scatter.webp)

![Charts: results boxplot](../assets/screenshots/screenshot-results-boxplot.webp)

### Script chart

<span class="evx-new">NEW</span> **Script** draws whatever chart you write in Python - a violin plot, a chart per well, a statistics test in the title - on the values you tick. The code is the [Python subset](/scripting/language/#python-in-short) of the [export scripts](/guide/exports/#scripts-that-run-in-the-app), with `pandas` and `matplotlib.pyplot`.

The panel chooses the table the code gets:

- **Values** - tick the values to take, in the List's column picker; several at once.
- **Class** - tick the classes.
- **Rows** - **A ROW PER** **Object** (_"Each object one row with the ticked values."_), **Image**, **Group** or **Folder** (_"Each row the count of its objects and the mean of each ticked value."_).

The code reads this table as `chart.csv` and shows its figures with `plt.show()`:

```python
import matplotlib.pyplot as plt
import pandas as pd

df = pd.read_csv("chart.csv")
value = "area_px"

# One histogram per class, all over the same range.
limits = (df[value].min(), df[value].max())
fig, ax = plt.subplots()
for name, rows in df.groupby("class"):
    ax.hist(rows[value].dropna(), bins=50, range=limits, alpha=0.6, label=str(name))
ax.set_xlabel(value)
ax.legend()
plt.show()
```

A row per object has the columns `image`, `class` and the values ticked (`object_id` only when **Object ID** is ticked); a row per image, group or folder has the count and the mean of each value (`area_px_avg`). No file is written for `chart.csv` - the table is handed to the code directly.

The view shows the chart the code drew, under it **chart.csv** - the first rows of the table and its size (_"41093 rows · 2.19 MiB"_) - and **Output**, what the code printed.

![Charts › Script: the Area [px] ticked under Values, a box plot of the area per class drawn by the code beside it, chart.csv with its first rows under the chart](../assets/screenshots/screenshot-results-script.webp) **Code** in the view bar puts the code **Beside** or **Below** the chart, or **Hidden**. The code editor completes the members of `pandas`, `numpy` and `matplotlib` and, inside `df["…"]`, the table's column names; **Examples** gives a **Histogram**, a **Scatter** or a **Box plot** for the values ticked. An error shows its line and, where it can, what may help (_"The table has object_id only if “Object ID” is ticked."_).

The code runs only while the chart is shown, by itself after a pause in typing. A run that took a second or more waits for **Draw** (`Ctrl+Enter`); **Stop** ends one. The line under the code says how it went (_"Drawn in 0.3 s"_). A table that needs a lot of memory is asked about first (_"This is a lot of data: …"_ - **Load and draw**); fewer values, fewer classes or a row per image need less. The values and classes ticked and the code are kept in the view.

**Files of your own.** The code may read files below the project folder, e.g. a `layout.csv` with the treatment of each well: `pd.read_csv("layout.csv")`. It reads nothing else, writes no file and has no network. On a [server](/remote/remote-control/), the table and the project's files come from the server, and the code runs on your computer.

**Save chart…** saves:

- **PNG** or **SVG** - the figures as on screen, at the size the code gives them (_"plt.subplots(figsize=(6, 4)), in inches"_), a PNG at **150**, **300** or **600 dpi**; several figures are numbered `chart`, `chart_2`, …,
- **Script + data** - a new folder with `chart.py`, its table `chart.csv` and the project's files it reads. Started in that folder, it runs unchanged in Python with pandas and matplotlib - to go on with it in your own Python.

![Save the chart with Script + data: "A new folder with chart.py, its table chart.csv and the project's files it reads. Started in that folder, it runs in Python with pandas and matplotlib."](../assets/screenshots/screenshot-results-script-save.webp)

To draw the chart after every analysis, keep it as an export: the view's **⋯ › Save as export…**, or **Add to project exports** in [Export this view](/guide/exports/#export-this-view). The export writes the table and then runs the code, which saves the figures as `chart/chart.png`, `chart_2.png`, … at 300 dpi. Other scripts of the export can read the same table.

### Profiles

<span class="evx-new">NEW</span> A **profile** is a measurement with several values per object, each at a position - for example the number of intersections per radius of [Measure Object Sholl](/commands/measure/object-sholl/). The value pickers of the List, Plate and the other charts leave profiles out; the **Profile** chart draws them.

- **Value** › **PROFILE** picks the profile measurement, when there is more than one.
- **Groups**: a line per **Class**, **Image**, **Group** or **Plate**; each line's spread is drawn as a band - **Look** › **Summary** **Mean ± SD** or **Median + IQR**. An object without a value at a position its line has counts as 0 there (it doesn't reach that radius) - for the median and quartiles too.
- **Look** › **The selected object's curve** - select an object in the [List](#list-view) or in the [split view](#split-with-the-image) to draw its own profile on top. **Mark its highest value** marks where it peaks, and the cards below the chart show **SELECTED · MAX** (the highest value and its position), **REACHES** (its last position) and **MEAN UP TO THERE**.
- **Export data…** above the chart writes the profile - it opens [Export this view](/guide/exports/#export-this-view).

With **Split with image**, the Profile chart has the image beside it. Click an object on the image - or use **‹ ›** (or `↑` / `↓`) - to see its curve and its circles: **‹ ›** step through the objects with the profile on all images, the image's head showing which one (_n / total_). For [Measure Object Sholl](/commands/measure/object-sholl/) the circles are drawn on the image around the object it was measured around (its **Centre From** parent, e.g. the soma), else around the skeleton itself; the circle of the highest value is drawn stronger.

![Charts › Profile: the Sholl intersections per radius of the skeletons, mean ± SD as a line with its band; the selected skeleton's curve on top, its highest value marked, and the cards SELECTED · MAX, REACHES and MEAN UP TO THERE below](../assets/screenshots/screenshot-results-profile.webp)

## Plate View

**Plate** lays results out as a physical plate/well grid instead of a table or chart - useful for spotting spatial patterns across a multi-well high-content screening plate. It drills down through three levels: **Plate → Well → Image**.

The panel has the same parts on all three levels:

- **Value** - the value to color by, with the List's column picker (**Find a value - area, mean, coloc…**).
- **Class** - **THE OBJECTS OF** one class.
- **Summary** - how a well's value is made of its images' values (_"A well's value: its images' values summed up so."_): **Average**, **Median**, **Sum**, …. A value with one number per image has nothing to sum up.
- **Plate** - **Plate size** (on the plate), **Well layout** with **Rows** and **Columns** (in a well), **Group by** and **Regex** / **Regex in use** - see [Grouping images into wells](#grouping-images-into-wells).
- **Look** - **Colors** (Excel, Viridis, Plasma, Inferno, Cividis, Coolwarm, Red-Blue, YlGnBu, Haline, Algae, or Thermal), the color range, and in an image the **Square size**.

The legend shows the active color range - click it to switch between **Auto** and a **Manual** min/max.

Click a tile to select it: the card on the right shows its value - for a well, its images with their own values (**N IMAGES**), each with an eye to leave it out; for an image in a well, its **NOTE & MARKER** (see [Leaving images out](#leaving-images-out)). **Open well ›** / **Open image ›** drill in, or simply double-click the tile. Inside a well or an image, the plate's head shows where you are - **‹ Plate › Well C3 › image** - click a part to go back there, or **‹** to go one level up.

### Grouping images into wells

**Group by** decides how images are assigned to wells, or to groups with any other name:

| Mode             | How the well is found                                                                                                                                  |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Auto**         | Detected from the image name: a well, e.g. `A01_01.tif` or `Exp_B3_s2.tif`, else the name before the image number (`control_01.tif`). |
| **Custom regex** | Your own regular expression on the image name. Group 1 is the well (`B03`), group 2 the plate row (`B`), group 3 the plate column (`03`), group 4 the image number inside the well (`01`) - e.g. `^(([A-H])([0-9]+))_([0-9]+)`. |
| **Folder**       | One well per image folder, placed on the plate when the folder is named like a well (`B03/image_01.tif`).                                               |

**Regex in use** shows the regex - for **Auto** and **Folder** read-only, so you can see what was detected.

Grouping, plate size and well layout are **project settings**: they are stored in the project file, are the same values as in **EVA › [Settings…](/guide/settings/) › Plate & grouping** and the [Images panel's groups](/guide/images/#folders-or-groups), and are used by every [export](/guide/exports/). Changing them in one place changes them everywhere. Groups that aren't wells have no place on the plate; compare them in the List and the Charts.

### Plate

Each tile is one well, colored by the aggregated metric across everything grouped into it. Wells are placed by decoding their group label into a row/column coordinate (e.g. `A14`). Pick a **Plate size** - **Auto** (the smallest standard layout that fits your data) or a fixed layout from 1 to 3456 wells (e.g. **96 Well (8 x 12)**, **384 Well (16 x 24)**).

![A plate heatmap with a cell per well, one well selected - its card on the right with the value and the well's images](../assets/screenshots/screenshot-results-matrix-plate-view.webp)

### Well

Drill into a well to see its individual images (fields) laid out as their own grid. **Well layout** sets that grid:

- **Auto** - the smallest square-ish grid that holds the highest image number in the well, images placed in number order.
- **Rows** × **Columns** - a fixed grid, with a free choice of which image goes where.

**Rearranging images by drag and drop.** If the images were not acquired in the order the grid shows them (e.g. a meander scan), drag an image tile onto another position - the two images swap places. The new order is stored in the project's plate settings and applies to every well of the plate. If the layout was **Auto**, the grid shown becomes a fixed grid of the same size first. The same order can also be edited number by number under **Images in well** in [Settings](/guide/settings/).

![Inside a well: its images side by side, the breadcrumb "Plate › Well C03" above them, and the card of the image picked with its value, Open image, its note and marker and Leave out of the results](../assets/screenshots/screenshot-matrix-well-view.webp)

### Leaving images out

An image can be excluded from the statistics, for example because it is out of focus or contains an artifact. Click its eye in the well's card, select its tile inside the well and switch on **Leave out of the results** in its **NOTE & MARKER** card, or use the eye of its row in the [List](#leaving-images-out-from-the-list). The card also takes a reason - **Out of focus**, **Artefact**, **Empty**, **Staining** or **Other** -, a note and a color marker. These are the results' own: changing them here doesn't change the project's [notes and markers](/guide/images/#notes-markers-and-leaving-out). An image left out in the Images list before the analysis is analysed, but stored as left out, with its note, marker and reason.

An [Exclude Image](/commands/measure/exclude-image/) step in the pipeline does the same during the analysis: the images it rejects are stored as left out, with its reason, and can be taken back in by hand like any other.

An image left out:

- is left out of every aggregated value - the well's value in the plate view, and the plate and well exports;
- is shown crossed out in the well view, and the well containing it gets a small corner badge in the plate view;
- is shown struck through and dimmed in the [List view](#list-view), with a **Left out** or **Excluded** badge - and listed alone with **Images: Left out**;
- is skipped by [exports](/guide/exports/) of the **Included** images (the default); **All** or **Left out** export it.

The setting is stored in the results database, so it is kept when the results are opened again.

### Failed images and incomplete runs

An image whose analysis stopped with an error only holds the objects found before the error. Such an image is marked with a warning badge in the plate and well views (and in its well), drawn in the warning color in the List view, and - like an image left out - left out of aggregated well values.

If the whole analysis did not finish (cancelled, failed or interrupted, e.g. by a crash), Results shows a warning banner at the top: the results are incomplete.

### Image Heatmap

The innermost level bins a single image's objects into square tiles - the **Square size** (36, 48, 64, 128, 256, or 1024 px) - colored by the same metric and aggregate as the levels above. Click a tile to select it; **Show on image ↗** shows that region of the image in the editor, marked with a rectangle.

![One image binned into tiles, one tile selected with Show on image ↗ in its card](../assets/screenshots/screenshot-results-heatmap.webp)

## Tracks

When an analysis has tracked objects - from a tracking step such as [Track LAP](/commands/dataset/tracking/track-lap/), [Track Kalman](/commands/dataset/tracking/track-kalman/), [Track Overlap](/commands/dataset/tracking/track-overlap/) or [Track Nearest Neighbor](/commands/dataset/tracking/track-nearest-neighbor/) - the results bar offers a fourth view, **Tracks**: one row per track instead of one per object.

One row per track. The table's columns:

| Column | What it is |
| --- | --- |
| **Track** | The track's number (_#12_), with a dot in its track color - the color of its trail on the image when trails are colored by track. |
| **Class** | The class of the tracked objects. |
| **Image** | The image the track is on. |
| **Time points** | The first and last time point and, in brackets, at how many time points the track has an object: _3–41 (37)_ - fewer than the span when it has gaps. |
| _the motion columns_ | The values of [Measure Track Motion](/commands/dataset/tracking/measure-track-motion/), see below - by default **Moved**, **VCL**, **LIN**, **Turning**, **Max distance** and **MSD alpha**. |
| **Area px** | The track's mean object area over its time points, in pixels. |
| **Area over time** | A small curve of the object's area from the first to the last time point, scaled to the track's own smallest and largest area - a cell that grows, divides or shrinks shows at a glance. |

Click **Track**, **Time points** or a motion column's head to sort by it - the time points and values largest first, tracks without a value last; **Track** sorts by image and track number.

<span class="evx-new">NEW</span> The panel's **Columns** part picks the motion columns (**COLUMNS · 6 of 16**), any of the 16 values of the Measure Track Motion step after the tracking. Without that step they show _–_. The columns picked are kept with the view; with many of them the table scrolls sideways and the track's details stay in view. Each head names its unit, e.g. **VCL µm/min**:

| Column | Unit | What it is |
| --- | --- | --- |
| **Path length** | length | The length of the whole path: every step from time point to time point added up. |
| **Moved** | length | The displacement: the straight distance from the first to the last position. |
| **Max distance** | length | The farthest the track ever got from its first position - high for a track that went out and came back, unlike **Moved**. |
| **VCL** | speed | Curvilinear speed: the path length over the track's duration. This is the track's **Speed**. |
| **VSL** | speed | Straight-line speed: **Moved** over the duration. |
| **VAP** | speed | Average-path speed: the length of the smoothed path (each position averaged with its neighbours) over the duration. |
| **LIN** | - | Linearity, VSL / VCL: 1 a straight line, near 0 an object that wandered around. This is the track's **Straightness**. |
| **STR** | - | Straightness of the smoothed path, VSL / VAP. |
| **WOB** | - | Wobble, VAP / VCL: how much the path swings around its smoothed course (1: not at all). |
| **ALH** | length | Lateral head amplitude: twice the mean distance of the positions from the smoothed path - how wide the track zig-zags. |
| **BCF** | /time | Beat-cross frequency: how often the track crosses its smoothed path, per time. |
| **Turning** | ° | The mean turning angle from one step to the next, + counter-clockwise: near 0 for random turns, one sign for a track circling one way. |
| **Turning abs** | ° | The mean turning angle without its sign (0-180°): how much the track turns, whichever way. |
| **Angular speed** | °/time | The turning angles added up, per time. |
| **MSD alpha** | - | The exponent of the mean squared displacement over the lag: about 1 a random walk, 2 a straight line, below 1 a track that stays in a bounded area. |
| **MSD D** | length²/time | The coefficient of the mean squared displacement - how fast the track spreads out. |

Lengths (**Moved**, **Path length**, **Max distance**, **ALH**) are in µm when every image listed has a pixel size and a [frame interval](/guide/images/#frame-interval), otherwise in px. **Look** › **SPEED IN** picks **px/frame**, **µm/min** or **µm/s** for the speeds, and the time of **BCF**, **Angular speed** and **MSD D** (per frame, minute or second; MSD D in px² with px/frame, else µm²). Without a pixel size and frame interval, the table stays in px and px/frame. Measure Track Motion leaves out a value a track can't have - with too few positions for the MSD, say - and the cell shows _–_. How each value is computed is on the [Measure Track Motion](/commands/dataset/tracking/measure-track-motion/#measurements) page.

The bar above the table also sums up what is listed: _"412 tracks · 9864 objects · median 31 time points"_.

The panel's parts **Class** (**TRACKS OF**) and **Image** (**TRACKS IN**) pick which tracks to list, **Filters** the other filters (**SHOW ONLY TRACKS**):

- **At least** _N_ **time points** - leave out short tracks.
- **From the first time point** - only tracks that are there from the start.
- **Not touching the edge** - leave out tracks that touch the image's edge, which may have left or entered the field of view.
- **Reset filters** - back to all tracks.

With [Track LAP](/commands/dataset/tracking/track-lap/), [Track Kalman](/commands/dataset/tracking/track-kalman/) or [Track Overlap](/commands/dataset/tracking/track-overlap/) and merges or splits switched on, tracks have a **lineage**: a division ends a track and starts two, a fusion ends two and starts one. The summary then also counts them (_"· 3 divisions · 1 fusion"_), and a selected track's card names where it came **From** and what it goes **Into** (_"#3 (division)"_, _"#7 (fusion)"_). On the image, a line joins a track to its parent's last point, with a ring where the division or fusion happened; a selected track is drawn together with its parents and children.

Click a track to see it on the right: its numbers - **Time points**, **Moved**, **Speed**, **Straightness** and, with Measure Track Motion, **Max distance**, **MSD α** and **Turning** -, its **Path from its start** (drawn from the origin, with the drift the step corrected taken away), with Measure Track Motion its **MSD over lag (log–log)**, its **Area over time**, and **The track's time points** with the position (**X px**, **Y px**) and area at each. **Show in image** opens the split layout at that track.

![Results, Tracks: the panel with Class, Image, Filters, Columns and Look on the left, a row per track sorted by VCL with its time points and motion columns; the selected track's numbers, path from its start, MSD over lag, area over time and time points on the right](../assets/screenshots/screenshot-results-tracks.webp)

### Tracks beside the image

With **Split with image**, the tracks of one image are listed beside it, and the image draws each track as a trail through its time points. The table there is shorter: **Track**, **Time points**, **Speed** (VCL, in the speed unit picked - _–_ without Measure Track Motion) and **Area over time**, sortable by the first three. Click a row to select its track on the image - or an object to select its track (_Click an object to select its track_). **‹ ›** step to the previous or next image with tracks; **T** under the image steps through the time points or plays them.

The panel at the top right of the image sets the trails: **Trail** **Off**, the last **10 time points** or the **Whole track**; **All tracks** or **Selected only**; **Color** by **Track** or **Class**. With a trail of _N_ time points, **−** / **+** make it shorter or longer (by 1, or by 5 above 20); the length is remembered.

![Results, Tracks split with the image: one image's tracks as a table, their trails on the image, the selected track highlighted](../assets/screenshots/screenshot-results-tracks-split.webp)

To follow a property of the tracks over time, use the [Over time](#charts) chart with **A line per: Track**.

## Paths

<span class="evx-new">NEW</span> A **Paths** view (**+** › **Paths**, offered when the analysis has tracks) compares how the tracks move, side by side:

- **Paths from their start** - every track drawn from the same origin, so straight movers point outwards and wandering ones stay in a tangle near the centre. At most 2000 paths are drawn (an even sample); the header says how many there are.
- **Motion map** - a dot per track: its straightness (**LIN**, 0 to 1) against its **Turning** angle or its **MSD α**, picked under **Look** › **MOTION MAP, Y AXIS**. Directed movers sit at the right, confined or randomly moving ones to the left; an MSD α above 1 means directed, below 1 confined motion. At most 5000 dots are shown. The map needs a [Measure Track Motion](/commands/dataset/tracking/measure-track-motion/) step after the tracking - without one, it says so.

Click a dot to select its track: its path is highlighted, and the caption names it with its values (_"#12 · A01_01 · LIN 0.91 · turning +2.3° · MSD α 1.84"_).

The panel's parts: **Class** (**TRACKS OF**) and **Image** (**TRACKS IN**); **Filters** with **At least** _N_ **time points** (10 in a new view), **From the first time point** and **Not touching the edge** (on in a new view) - as in [Tracks](#tracks); **Look** with **Colour by** **Track**, **Group** or **Class**, and **MOTION MAP, Y AXIS** **Turning** or **MSD α**. The view doesn't sort tracks into motion types or apply thresholds - it shows the values to judge by.

![Results › Paths: every track drawn from its start on the left, the motion map (LIN against turning) beside it - the straight movers bunched at LIN 1 on the right -, the panel with Class, Image, Filters and Look on the left](../assets/screenshots/screenshot-results-paths.webp)

## Trees

<span class="evx-new">NEW</span> A **Trees** view (**+** › **Trees**, offered when the analysis has traced neurons from [Trace Filaments](/commands/object/trace-filaments/)) shows each neuron's branching:

- **NEURONS** - the head counts them (_"12 in 3 images"_). Each image is a group row, its neurons below it by number (_#1_, _#2_ …) with their **Length px**, **Primary** branches, **Branch points** and **Tips**, the values of [Measure Filament Tree](/commands/measure/object-filament-tree/). Click a column's head to sort by it (▾ marks the column; **Length px** at first) - the neurons are sorted within their image. With only Trace Filaments, the list says _"Add Measure Filament Tree for branch levels and lengths."_
- **The dendrogram** of the selected neuron, its totals in the header (_"Length 1374.85 · Primary 6 · Branch points 19 · Tips 25 · Highest level 4 · Longest path 156.58"_): left to right the path distance from the soma, a row per tip, each branch point between its children. The panel's **Look** › **Colour by** **Branch level** or **Strahler order**. Zoom with the mouse wheel, pan by dragging.

Click a branch to select its segment: the cards show its **BRANCH LEVEL**, **STRAHLER ORDER**, **PATH DISTANCE**, **LENGTH** and **STRAIGHTNESS**, and with **Split with image** the segment is selected on the image. A click on the image selects the neuron and segment under it.

![Results › Trees: the traced neurons with length, primary branches, branch points and tips; the selected neuron's dendrogram colored by branch level, its totals in the header](../assets/screenshots/screenshot-results-trees.webp)

## Split with the image

**Split with image** in the results bar puts the results on the left and the image on the right, with a divider between them that you can drag. It works with **List**, **Plate**, [**Tracks**](#tracks-beside-the-image) and the [**Profile**](#profiles) chart.

The analysis' objects are drawn on the image, in their class colors, with their real outlines - the results keep each object's mask. (With **Keep object outlines in the results** switched off in [Settings › Objects](/guide/settings/#objects), the results file is smaller and the objects are drawn as ellipses.) Select a row in the List and the image **flies to its object** - a yellow crosshair and a card (class, ID, area, the mean of a channel, position, and for [related objects](#parents-and-children) its **Parent** and **Children**) mark it. Click an object on the image to select its row.

- `↑` / `↓` (or **‹ ›**) step to the previous or next object; `Esc` lets go of it.
- **Follow selection** switches the flying off - the image then stays where it is.
- **Color by** **Class** or **Value** - with Value, the objects take the heatmap's colors for the plate's value. **Value** needs a value each object has - not **Count**.
- In **Plate**, a well shows its images in a filmstrip under the image.
- **Image** opens a drawer over the image with the **Classes** of the analysis and the [image panel](/guide/images/#image-panel). In the Classes list, the eye shows or hides a class's objects on the image (kept with the view), and a click on a class draws its objects on top of the others; the classes can't be edited here.
- **Open in Images ↗** opens the image in the editor.

An image that is no longer among the project's images - its folder moved, say - says so over the image: _"This image is not among the project's images"_, _"Its folder may have moved: select the folder the images are in now (Images › folder)."_

The width of the results, whether the split is on, and **Follow selection** are remembered. With **Reduce motion** on (**EVA › Settings… › Viewport**), the image jumps to the object instead of flying there.

![The list on the left, one row selected; the image on the right with the object ringed and its card](../assets/screenshots/screenshot-results-split-list.webp)

![The plate heatmap on the left, a well selected; its images as a filmstrip under the image](../assets/screenshots/screenshot-results-split-plate.webp)

## Exporting Results

Results are written to files by [exports](/guide/exports/):

- **Export…** in the results bar writes the view shown, as it is shown, once - a List as a table, a Plate as a plate heatmap, Tracks and Paths as a table of tracks, a chart as the table behind it, Trees as the measurements. **Add to project exports** keeps it as an export of the project instead. See [Export this view](/guide/exports/#export-this-view).
- A view's menu (right-click its tab) has **Save as export…**: the view as a new project export, opened in the **Exports** tab.
- The **Exports** tab (`Ctrl+4`) holds the project's exports: several tables, heatmaps, images with objects drawn and R or Python scripts, written by hand on any analysis or after every analysis. See [Exports](/guide/exports/).

The files are written in [table format 2](/guide/exports/#table-format-2): column names such as `area_um2` or `intensity_mean_gray_ch1`, lengths in µm (or nm), and in XLSX an **About** sheet with each column's label and unit.

A chart's picture is saved with **Save chart…** in the [Charts](#charts) view. The raw objects table as Parquet is written by [`cli results export parquet`](/cli/cli/#results-export-parquet).
