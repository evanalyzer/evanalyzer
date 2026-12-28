# Exports: project file and table format 2

Status: built. Agreed 2026-11-24, table format 2 since 2026-12-10.

An **export** is a named recipe kept in the project file: which tables,
images and scripts to produce from a run's results, where to write them and
whether to do it after every analysis. Whoever gets the project gets the same
files after their run, so an R or Python script written against them keeps
working.

This document is the contract for two audiences:

- **The project file** (`exports` in `ProjectSettings`, project schema 6):
  what the app reads and writes, and must keep reading.
- **The files written** (table format 2): what a script can rely on.

Anything not listed here (how the exporter works inside, the UI) may change
freely.

---

## 1. In the project file

`exports` is a list at the top level of the project file, next to
`resultsViews`. Missing means no exports. Keys are camelCase and values
SCREAMING_SNAKE_CASE, like the rest of the project file.

```json
"exports": [
  {
    "id": 3,
    "name": "Per image for R",
    "prefix": "exp1",
    "lengthUnit": "UM",
    "channelNames": false,
    "output": { "location": "RESULTS_FOLDER", "folder": "", "ifExists": "OVERWRITE" },
    "runAfterAnalysis": true,
    "tableFormat": 2,
    "entries": [
      { "kind": "DATA", "outputs": ["OBJECTS", "IMAGES", "PLATE"],
        "format": "CSV", "classes": [3, 5],
        "columns": ["count", "area_nm2", "intensity_mean_gray_ch1"],
        "aggregations": ["AVG", "MEDIAN"], "heatmap": { "colors": "VIRIDIS" } },
      { "kind": "DRAWN_IMAGES", "classes": [3], "style": "OUTLINE" },
      { "kind": "SCRIPT", "runner": "R", "file": "scripts/uptake_stats.R", "output": "stats" }
    ]
  }
]
```

### 1.1 Export

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `id` | integer | required | Stable while the export exists, unique among the exports. |
| `name` | text | required | Shown in the app; `--export <name>` in the CLI. Not empty, unique ignoring case. |
| `prefix` | text | none | Put in front of every file and folder the export writes: `{prefix}_{name}`. Sanitized like every name part (§2.1). |
| `lengthUnit` | `"UM"` \| `"NM"` | `"UM"` | Unit of lengths, areas and volumes in the tables. Shows in the column names (§3.3). |
| `channelNames` | bool | `false` | Intensity columns end with their channel's name (§3.3) - in every table of the export. |
| `output` | object | see 1.2 | Where the files go. |
| `runAfterAnalysis` | bool | `false` | Run the export as the last step of every analysis ("Run after analysis" in the app). The run dialog can switch it off for one run. |
| `tableFormat` | integer | `2` | The table format the files are written in (§3). Pinned: a newer app keeps writing this format until the user changes it. |
| `entries` | list | `[]` | What to write, in this order. A script entry sees everything written by the entries before it. |

### 1.2 `output`

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `location` | `"RESULTS_FOLDER"` \| `"FIXED_FOLDER"` | `"RESULTS_FOLDER"` | `resultsFolder`: the folder of the results database (`.evadb`) the export runs for. `fixedFolder`: the same folder for every run. |
| `folder` | text | `""` | `resultsFolder`: a subfolder inside it, `""` = the results folder itself. `fixedFolder`: a path relative to the project folder, e.g. `exports`. Absolute paths are allowed but warned about (not portable). Never `..`. `/` as separator. |
| `ifExists` | `"OVERWRITE"` \| `"RENAME"` | `"OVERWRITE"` | Per file: replace it, or keep it and write the new one as `name_2.csv`, `name_3.csv`, … |

### 1.3 Entries

Every entry has a `kind`. Entries that write files have an optional `name`
that replaces their automatic name (§2.2) - needed when two entries of the
same kind would write the same name.

#### `data`

Data of the results - tables and heatmaps - with **one filter**: each
output in `outputs` is written with the same columns, values, classes,
planes and images. An output that can't take one of them leaves it out
and says so once in the run's report (never an error). Different filters
for different outputs: a second `data` entry.

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `outputs` | list, see below | none | What it writes - at least one, each once. |
| `name` | text | none | A name part in front of the automatic file names (`ctrl` → `ctrl_objects.csv`). Two data entries with the same outputs need different names. |
| `format` | `"CSV"` \| `"XLSX"` | `"CSV"` | The tables' format; heatmaps are always `xlsx`. |
| `classes` | list of class ids | all classes | |
| `columns` | list of column keys | each output's default columns | The value columns, by the column keys the results views use (`count`, `area_nm2`, `intensity_mean_gray_ch1`, `measurement:<key>`, `coloc:…`). The keys name the value; the unit in the written file follows `lengthUnit`. Measurements take only measurement columns, the time course only values (not the count). |
| `aggregations` | list of `"AVG"`, `"MEDIAN"`, `"STDDEV"`, `"SUM"`, `"MIN"`, `"MAX"`, `"SKEWNESS"`, `"Q1"`, `"Q3"` | `["AVG"]` | Where rows group objects: per image, group, folder, track, time point, heatmap cell (a sheet each). The time course and tracks have no skewness; the quartiles are for them only. |
| `images` | `"ALL"` \| `"INCLUDED"` \| `"LEFT_OUT"` | `"INCLUDED"` | Which images of the run. |
| `onlyImages` | list of relative paths (`/`) | all of `images` | Of `images`, only these (the command line's `--image`). |
| `groupRegex` | regex | the project's grouping (`grouping`) | The groups by this regex's first capture group on the image name - rows per group, a time course's and a profile's group lines, the tracks' group. Left out, the export groups as the project does. |
| `planes` | `{ "z": { "from": 0, "to": 4 }, "t": { "from": 0, "to": 10 } }` | all | Which z-planes and time points (both ends included, from 0). Not for tracks and profiles (they span them). |
| `emptyClasses` | bool | `false` | Per image, group, folder: a row also for classes without objects. |
| `transposed` | bool | `false` | Objects, images, groups and folders: the classes side by side (§3.2). |
| `children` | list of `{ "parent": <class id>, "child": <class id> }` | none | The children linked to each object (Relate Objects), as the Results List shows them: per link their count and each `childAggregations` value of each column. Objects, per image, group, folder, coloc pairs. |
| `childAggregations` | list of aggregations | none | How the children's values are summed up, besides their count. |
| `parents` | list of class ids | none | The linked objects (parents): their id and each column. |
| `split` | `"NONE"` \| `"IMAGE"` \| `"GROUP"` \| `"FOLDER"` \| `"CLASS"` | `"NONE"` | One file (or sheet) per image, group, folder or class - for the tables. |
| `splitInto` | `"FILES"` \| `"SHEETS"` | `"FILES"` | `sheets`: one workbook, a sheet each. `xlsx` only. |
| `tracks` | object | see below | The `TRACKS` output. |
| `timeCourse` | object | see below | The `TIME_COURSE` output. |
| `profile` | object | see below | The `PROFILE` output (needed there). |
| `heatmap` | object | see below | The heatmap outputs. |

`outputs` (the old export dialog's ticks):

| Value | Writes |
|---|---|
| `OBJECTS` | `objects`: a row per object |
| `IMAGES` | `images`: a row per image and class |
| `GROUPS` | `groups`: a row per group of images and class (wells of a plate, or groups by name) |
| `FOLDERS` | `folders`: a row per image folder and class |
| `COLOC_PAIRS` | `coloc_pairs`: a row per pair of overlapping objects (Colocalize Objects' partners) |
| `MEASUREMENTS` | `measurements`: a row per measurement value (image, plane, object or region, step, measurement, value, unit) |
| `TRACKS` | `tracks`: a row per track |
| `TIME_COURSE` | `time_course`: a row per time point and line, its values summed up over the line's objects there |
| `PROFILE` | `profile`: a row per position of a profile (e.g. a Sholl ring's radius), of a line or of an object |
| `PLATE` | `plate.xlsx`: the plate as a heatmap, a cell per well |
| `WELL_GRID` | `well.xlsx`: the wells as a heatmap, a cell per image position |
| `WELL_LIST` | `well_list.xlsx`: the wells as a list, a row per image position |
| `IMAGE_HEATMAP` | `heatmap_<image>.xlsx`: a workbook per image, its area as a grid of squares |

`tracks`: `minPoints` (integer, default `1`), `fromStart` (bool, `false`),
`noEdge` (bool, `false`), `speedUnit` (`"PX_FRAME"` \| `"UM_MIN"` \| `"UM_S"`,
default `"UM_MIN"`).

`timeCourse`: `lines` (`"CLASS"` \| `"IMAGE"` \| `"GROUP"` \| `"FOLDER"` \| `"TRACK"`,
default `"CLASS"`), `layout` (`"LONG"` \| `"WIDE"` \| `"BOTH"`, default
`"LONG"`; wide: a table per value - a row per time point, a column per line
- in `<name>_wide.xlsx` or `<name>_wide_<value>.csv`; not per track, not
split), `relative` (bool, `false`: the values in % of the line's first time
point with objects), `withParents` (bool, `false`: track lines with their
parents' history).

`profile`: `key` (the profile measurement, e.g.
`"sholl_01/intersections"`), `lines` (`"CLASS"` \| `"IMAGE"` \| `"GROUP"` \|
`"ALL"`, default `"CLASS"`), `content` (`"LINES"` \| `"OBJECTS"`, default
`"LINES"`: per line and position n, mean, SD, median, Q1, Q3 - an object
without a value at a position counts 0; objects: each object's value per
position).

`heatmap`: `colors` (`"EXCEL"` \| `"VIRIDIS"` \| `"PLASMA"` \| `"INFERNO"` \|
`"CIVIDIS"` \| `"COOLWARM"` \| `"RED_BLUE"` \| `"YL_GN_BU"` \| `"HALINE"` \|
`"ALGAE"` \| `"THERMAL"`, default `"EXCEL"`), `squareSize` (the image
heatmap's square side in px, default `64`). Heatmaps write a sheet per
class, column and aggregation; without `columns` the count.

#### `drawnImages`

A PNG per image (and plane) with the objects drawn on it.

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `classes` | list of class ids | all classes | The classes drawn. |
| `style` | `"OUTLINE"` \| `"FILLED"` \| `"BOX"` | `"OUTLINE"` | |
| `brightness` | `"VIEWER"` \| `"AUTO"` | `"VIEWER"` | Each channel's display range: as set in the viewer, or automatic per image. |
| `maxSide` | integer (px) | `2048` | The longer side at most. |
| `images` | as in `data` | `"INCLUDED"` | |
| `planes` | as in `data` | all | |

Channel colours and display settings are the project's when the export runs.

#### `labelImages`

A label image (instance map) per image, plane and class: a TIFF in the
image's full size, 0 the background, each object's pixels its label - and
one table, `<name>.csv`, of which label is which object. Made from the
objects' stored masks; results without them fail the entry.

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `name` | text | none | Replaces `label_images`. |
| `classes` | list of class ids | every class with objects in the results | |
| `files` | `"PER_CLASS"` \| `"TOGETHER"` | `"PER_CLASS"` | A file per class, or all classes in one. |
| `colorPicture` | bool | `false` | Also a PNG per label image, each object in its own colour, at most 4096 px. |
| `images` | as in `data` | `"INCLUDED"` | |
| `planes` | as in `data` | all | |

- Labels count from 1 per file, by the objects' boxes: from the top, then
  from the left. Results with volumes count over all z-planes of an image
  and time point: an object has the same label on each of its planes, and
  a plane's labels can have gaps.
- Where objects overlap the smaller one (its pixels on that plane) is on
  top. Objects left without a pixel are counted in the report.
- 16-bit unsigned, 32-bit above 65 535 objects; deflate. Up to 8192 px a
  side in strips, above in 512 px tiles; BigTIFF above 3.9 GB of
  uncompressed pixels. Always one file, never one per tile.
- The table (UTF-8 CSV as in §3.1): `image`, `class` (all in one file: the
  object's first class of those written), `object_id`, `t` and `z` where
  the results have several, `label`, `file`.

#### `script`

| Key | Type | Default | Meaning and rules |
|---|---|---|---|
| `runner` | `"INTERNAL"` \| `"PYTHON"` \| `"R"` | required | Where it runs: `INTERNAL` in the app itself, `PYTHON` / `R` by the installed interpreter. Where an interpreter is installed is a setting of the computer (or server), never of the project. |
| `code` | text | - | The Python code an `INTERNAL` script runs, kept in the project file. `PYTHON` / `R` ignore it: it stays for switching back. |
| `file` | text | - | The file a `PYTHON` / `R` script runs: path relative to the project folder, inside `scripts/`. `INTERNAL` ignores it: it stays for switching back. |
| `output` | text | `script`, `script_2`, … (internal); the file name without extension | Subfolder of the export's output folder the script writes into. |

Every script gets the same call:

```
<script> --input <output folder> --output <output folder>/<output>
```

`<output folder>` is the export's output folder (§1.2) - where the tables
of this export were just written. Nothing else is passed.

**Internal scripts** run in the app, in a subset of Python 3 with
`pandas`, `matplotlib.pyplot`, `scipy.stats` (`ttest_ind`, `ttest_rel`,
`mannwhitneyu`, `wilcoxon`, `f_oneway`, `kruskal`, `pearsonr`,
`spearmanr`, `linregress`) and the standard library's `math`,
`statistics`, `re`, `json`, `csv`, `pathlib`, `os.path`, `argparse`, `sys`
and `warnings` (what the subset has is listed in the script editor). What
runs in the app gives the same result in Python, so the code can be saved
as a `.py` file and run there unchanged; anything else is refused before
the script runs. They are sandboxed: they read only below `--input`, write
only below `--output`, and have no network, processes or environment - so
they never need the user's OK, also not on a server that doesn't run
script files. `sys.argv` is `[<output>.py, --input, …, --output, …]` and
`__name__` is `"__main__"`. Relative paths are relative to the project
folder. `export run --no-scripts` skips them like every script.

They are edited in the script editor (*Edit script* in the entry's
settings): checked while typing, with the functions of the subset in its
table and templates to start from. **Test run:** Ctrl+Enter runs the
script on the project's newest analysis - the export's entries before it
run once into a temporary folder, which is the script's `--input`, and it
writes into a temporary `--output`. Under the code it shows what the
script printed, the files it wrote and its top-level variables (a table
with its first rows). After that every edit that passes the check runs it
again after a short pause in typing, as long as a run takes less than a
second; slower ones run again only on Ctrl+Enter. Nothing is written into
the analysis' folder, and the temporary folder is deleted when the editor
closes. Test runs are local only: with `--remote` the results are on the
server.

**File scripts** run in the project folder as their working folder.

**Trust.** A script file from a project someone else made never runs without the
user's OK. Before it runs, the app asks: don't run, run once, allow this
script, or trust the project's folder. An allowed script is kept by its path
and its content (a hash): once it changes it asks again, and allowing it
again replaces the old entry. A trusted folder runs every script below it,
also after changes. Both are kept in `trust.json` in the user folder (not in
the settings, which get copied to other computers, and never in the project
- a project can't declare itself trusted). Settings › Trusted scripts lists
them, with whether each script still matches, and takes them back. Tables
and images are written either way.

**Remote.** With `--remote` the export runs on the server, next to the
results. Internal scripts always run there; script files only if the server's administrator allows it in
the server configuration, with the interpreters' paths there; off by
default. The user's trusted folders and scripts are kept in their user folder
on the server.

### 1.4 Checks (`project validate`, and when the project is loaded)

Errors:

- `id` or `name` missing, duplicate (`name` ignoring case) or empty.
- An unknown `kind`, output, `format`, `split`, `location`, … value.
- `folder` with `..`; a `name`, `prefix` or script `output` that isn't a
  single safe name.
- A `data` entry without outputs, or with an output twice. A problem of
  several outputs is said once, naming them.
- Outputs that sum values up without any `aggregations`; `splitInto:
  "SHEETS"` with `"CSV"`; a `split` finer than an output's rows
  (`"IMAGE"` for groups or folders, `"GROUP"` for folders and back,
  `"CLASS"` for measurements).
- `PROFILE` without `profile.key`; a wide time course per track or split;
  a plane range whose `from` is after its `to`.
- `classes` given but empty (it would write nothing; left out it means
  all classes).
- Two entries of one export, or two exports writing into the same folder,
  that would write the same file name.
- A script outside `scripts/`, or missing.

Warnings:

- An absolute `folder` (not portable).
- `transposed` with `split: "CLASS"` (each file has a single class).
- Settings an output can't use are left out for it and said in the
  report - never an error, so ticking one more output never breaks an
  export.
- Class ids or column keys the project doesn't have (a class may be absent
  from some runs; the table then has no such column or rows).

### 1.5 Command line

`evanalyzer cli export` works with a project's exports:

| Command | Does |
|---|---|
| `export list --project <file.evaproj>` | Lists the exports: id, name, entries, output, run after analysis. |
| `export view <id or name> --project <file.evaproj>` | Shows one export's settings. |
| `export run <id or name> --project <file.evaproj> [--results <.evadb or its folder>] [--output <folder>] [--allow-scripts \| --no-scripts]` | Runs the export on a run's results - the newest run of the project without `--results`. `--output` writes into that folder for this once instead of the export's `output`. Internal scripts run; trusted script files run; any other script file needs `--allow-scripts` (there is nobody to ask); `--no-scripts` leaves all scripts out. |
| `export trust list` | Lists the trusted folders and scripts and whether each script still matches what was allowed. |
| `export trust folder <folder>` | Trusts every script in the folder, also after it changes. |
| `export trust allow <script>` | Allows the script as it is now - it asks again once it changes. |
| `export trust revoke <folder or script> \| --all` | Takes the trust back. |

`evanalyzer cli script check <file.py>` checks a script without running
it, as an internal export script: every problem with its line and column
(`4:8: error: …`), or "No problems". `--pipeline` checks it as a Script
step's script instead. It fails when there is a problem, for use in
scripts and CI.

`analyze` runs the exports with `runAfterAnalysis` when it is done, into
its results folder; `--export <id or name>` (repeatable) runs those
instead, `--no-exports` none, `--allow-scripts` lets their scripts run
without asking. The analysis is kept even where an export fails; the
command then fails, naming the export.

### 1.6 In the app

- **Exports tab** (Ctrl+4): the project's exports, the one picked and the
  settings of its entry. The list's rows are like every list's: the eye
  is `runAfterAnalysis` (crossed: only by hand), ⋯ (also on the picked
  export's head) has Run, Run on…, Duplicate, Move up / down (the order
  they run in) and Delete export… (asked first). Run runs it on the
  project's newest analysis, the ▾ beside it on the analyses ticked there
  (the Results list's, newest first), one after the other, each into its
  own results folder. "Last run" then has a row per analysis - what it
  wrote, a folder button (not for results on a server), its report lines
  folded while all went well.
- **Run after analysis**: the run dialog lists the exports with
  `runAfterAnalysis` under "Afterwards"; one switched off there stays off
  for that run only. They are the analysis' last step: its progress in the
  top bar says "Exporting" while they run (its Stop stops them), its note
  comes once they are done and says what they wrote - "Open in Exports"
  on a problem. They run on this computer, into its results folder (also
  in remote mode: the results stay on the server, the export runs where
  they are).
- **One at a time**: no analysis starts while an export runs, no export
  while an analysis (with its exports) runs. An export run by hand shows
  its progress in the top bar ("Exporting", Stop) on every tab; the
  export's settings are locked meanwhile, its Run is Stop, and its run is
  docked below its settings (progress, then the last run - foldable). Its
  note says how it went, with "Open folder" and "Open in Exports".
- **Scripts**: before an export runs a script the user hasn't allowed yet,
  the app shows it and asks: don't run it, run it once, or always allow
  this version (its content's SHA-256, kept in the user's settings - a
  changed file asks again). Its tables and images are written either way.
- **Results › Export…** on any view: "Export this view" writes the view as
  it is shown into a folder, once: a List as a table, a Plate as a plate
  layout, Tracks and Paths as a table of tracks, a chart as the table behind
  it (over time: a time course; a profile; a histogram, scatter or boxplot:
  its values), Trees as the measurements - a file of that name stays, the new one gets
  `_2`; then it says what it wrote, with "Open exported folder". "Add to
  project exports" (in the dialog, or after Export) keeps it as a new
  export of the project, named like the view - nothing written then. A
  view's ⋯ › "Save as export…" keeps it without writing and opens it in
  the Exports tab (the shown view's tab has the ⋯ too, next to its name).
  A chart's picture is Charts › "Save chart…".
- A **Script chart** kept as export ("Save as export…", or "Add to
  project exports" - the dialog's name, prefix and format are not used
  then) is two entries:
  a `data` entry named `chart` writing the table its code reads
  (`chart_objects.csv`, `chart_images.csv`, …), then an internal `script`
  with its code writing into `chart/`. In the code, `"chart.csv"` becomes
  `Path(args.input) / "chart_objects.csv"` and `plt.show()` becomes
  `save_figures()`, which saves the figure as `chart.png`, `chart_2.png`,
  … at 300 dpi; the `--input` / `--output` lines and `save_figures` come
  first. Scripts after it read the same table. An export prefix set later
  changes the table's file name: the script's `read_csv` needs it too.

### 1.7 Versions

Exports come with project schema 5. The step from 4 to 5 changes nothing
in the file; it exists so that an app that doesn't know exports refuses the
file instead of saving it back without them.

What a later version may add without a new schema version, and what an
older version (from schema 5 on) does with it:

| Added later | In an older version |
|---|---|
| A new optional key (with a default) | Ignored; dropped when that version saves the project. |
| A new entry `kind` | The entry is kept exactly as it is in the file and saved back unchanged. The tab shows it as "Unknown entry"; its export can't run there ("needs a newer version of EVAnalyzer") - never half an export. The project and its other exports work as ever. |
| A new value inside an entry (an output, an aggregation, a colour scale, a unit ...) | The same: that entry is kept as an unknown one. |
| A new value of an export's own settings (`lengthUnit`, `output.location`, `output.ifExists`) | Not tolerated - this takes a schema version. |

Renaming or removing a key or value needs a schema version and a migration
step.

---

## 2. Files and folders written

### 2.1 Name parts

Every part of a file name made from user text (prefix, class name, image
name, entry name) is sanitized: letters, digits, `-` and `_` stay, anything
else becomes `_`.

### 2.2 Automatic names

| Entry | Name |
|---|---|
| `data` | per output: `objects`, `images`, `groups`, `folders`, `coloc_pairs`, `measurements`, `tracks`, `time_course`, `profile`, `plate`, `well`, `well_list`, `heatmap_<image>` |
| `drawnImages` | `drawn_images` |
| `labelImages` | `label_images` (the table), `label_images_<image>_<class>` |
| `script` | (its `output` folder) |

With a `prefix`: `{prefix}_{name}`. A `data` entry's `name` goes in front
of its automatic names (`{prefix}_{name}_objects`); drawn images' `name`
replaces theirs. The extension follows the format: `.csv`, `.xlsx`, `.png`.

### 2.3 One file per image, group, folder or class

Flat, in the output folder: `{name}_{part}.{ext}`, e.g.
`exp1_objects_A1_img.csv`.

- **Image** - the shortest unique name: the image's file name without its
  extension. Where two images of the run share it, their folders are added
  from the inside out until each name is unique (`A1/img.tif`, `B1/img.tif`
  → `A1_img`, `B1_img`; `C1/other.tif` → `other`). If that still clashes
  (e.g. `A1/img.tif` and a file `A1_img.tif`), 6 characters derived from the
  image's relative path are added. The names depend only on which images
  are in the run, not on their order. Every per-image file also has the
  `image` column with the full relative path.
- **Group** - the group, e.g. `A01` or `sample`.
- **Folder** - the image folder, sanitized; `_root_` for the images directly
  in the image root (the folder `(root)` in the tables - see §3.6).
- **Class** - the class name, sanitized; the class id is added only where
  two classes would get the same name.
- **Planes** - where the results have several z-planes or time points,
  `_z0002` and `_t0013` (4 digits, counted from 0) are added.

`drawnImages` always writes one file per image (and plane), named the same
way: `{name}_{image}.png`. `labelImages` likewise: `{name}_{image}_{class}.tif`,
without the class where all are in one file.

With `splitInto: "SHEETS"` the workbook is `{name}.xlsx` and the sheets are
named by the same parts, shortened and made unique to Excel's limits.

---

## 3. Table format 2

What a script can rely on. Written by every table of a `data` entry with
`tableFormat: 2`. There is no separate metadata file: the column names say
what a column is and in which unit.

### 3.1 CSV

UTF-8 without BOM, `,` as separator, `.` as decimal point, `"` quoting
where needed, `\n` line ends, one header line. Empty cell = no value (a
class without objects, a value not measured). Numbers without thousands
separators.

### 3.2 Columns, in this order

1. Where the row belongs: `image` (relative path; not in `group` and
   `folder` rows), `group` and `folder` where the rows are grouped by them,
   `class` (the class name; left out in a file split by class), `object_id`
   for objects, `track_id` for tracks - and for objects too when the column
   `track_id` is picked. `image`, `class` and `object_id` are always
   written, picked or not (the Exports tab shows them ticked and greyed).
2. `t` and `z` (counted from 0), only where the results have several.
3. The value columns, in the format's fixed order of column types (not the
   order they were ticked in).
4. Rows per image only: `marker` (the image's marker colour: `red`,
   `orange`, `yellow`, `green`, `blue`, `purple`) and `note` - empty where
   the image has none.

`transposed`: no `class` column - the classes are side by side, in the
order of their ids, each with all value columns. The classes are those
picked, else every class but Background - a class without objects
included (`emptyClasses` doesn't take it out), so every file has the same
columns. An `image` (`group`, `folder`) row holds an image's (group's,
folder's) values of every class; an `object` row the n-th object of each
class of an image (`object_id` per class; a class with fewer objects is
empty in the rows past its last).

### 3.3 Column names

Made for scripts: lower case, only `a-z`, `0-9` and `_` - and one dot in
front of a channel's name (see below).

- The column key with every other character turned into `_`:
  `measurement:threshold_dapi_nucleus` → `measurement_threshold_dapi_nucleus`.
- Lengths, areas and volumes carry the unit chosen by `lengthUnit`:
  `area_um2`, `perimeter_um`, `volume_um3`, `feret_diameter_um`
  (`…_nm2`, `…_nm` with `"NM"`). Pixel values end in `_px`, intensities in
  `_gray`.
- Grouped rows add the aggregation: `area_um2_avg`, `area_um2_median`.
  The count of objects is `count`.
- Intensities say the channel's number (from 0): `intensity_mean_gray_ch0`.
  The channel's name is in the `About` sheet of a workbook.
- With `channelNames` they say at the very end, after a dot, its name too:
  `intensity_mean_gray_ch0.dapi`, `intensity_mean_gray_ch0_avg.dapi`, transposed
  `intensity_mean_gray_ch0_avg_nucleus.dapi`. Only the number is fixed: the
  name is the images' (or the project's), so it can differ between runs of
  the same pipeline. It is left out where the images of the run name the
  channel differently, where it has no name or none of its letters is in
  `a-z0-9`, and for results from before the run recorded the names. A wide
  time course's file and sheet names never have it.
  No other name has a dot, so a script for any run cuts the names there
  first - before it combines tables of several runs:

  ```python
  df.columns = [c.split(".")[0] for c in df.columns]
  ```

  ```r
  names(df) <- sub("\\..*$", "", names(df))
  ```

  (MATLAB's `readtable` needs `VariableNamingRule = "preserve"` to keep the
  dot.) This goes for the app's own scripts too: they read the same files.
- A time course: `class`, the line (`image`, `group`, or `track_id` and
  `image`), `t`, `z` (several planes), `time_s` (empty without a frame
  interval), `n_images`, `n_objects`, `n_tracks`, then per column and
  aggregation `area_um2_avg`, … (`…_pct` with `relative`). Always the same
  columns, so a script needn't check for them.
- A profile: the line (`class`, `image` or `group`), `position`,
  `n_objects`, `mean`, `sd`, `median`, `q1`, `q3`; of objects: `image`,
  `class`, `object_id`, `position`, `value`.
- Colocalization by its classes' names (name parts as above, with the
  class id where two classes give the same): `coloc_with_nucleus` (the
  number of partner objects of the class), `coloc_at_least_nucleus_spot`
  and `coloc_exactly_nucleus_spot` with `_objects` (1 for an object that
  matches, else 0 - its sum the number of objects) or `_partners` (its
  partner objects counted), `coloc_with_no_class_objects`.
- Children and linked objects are named by their key, class ids
  included: `children_1_2_count`, `children_1_2_max_area_um2`,
  `parent_1_id`, `parent_1_area_um2`.
- `transposed` adds the class at the end (in front of a channel's name), its
  name made a name part
  (with its id where two classes would give the same): `count_nucleus`,
  `area_um2_avg_nucleus`, `object_id_cell`.
- Measurement columns have no unit in their name (it isn't stored per
  column); the `MEASUREMENTS` table has the unit as a column.

### 3.4 XLSX

The same table on the first sheet (or a sheet per split part): the same
column names and the same numbers as in the CSV, so a script loads either the
same way. Plus a sheet `About` in the same file: each column's name, label
(with the channel's full name) and unit.

### 3.5 Stability

Within table format 2 the column names, their order rules and the file
names above don't change. New columns appear only for values that are new
to the app (a new measurement type) and only where an export asks for them;
existing columns keep their names and order - a script reading columns by
name keeps working. Anything else becomes table format 3.

Table format 2 differs from 1 only in the names for a group of images:
the file `groups` (was `wells`), the column `group` (was `well`) in rows
per group, a time course's and a profile's group lines and the tracks.
Project schema 6 moves existing exports to it (the project's grouping
moved out of `plate` into `grouping` at the same time).

### 3.6 Groups, folders and statistics

The same rules apply to the results in the app.

- **Groups** (for example the wells of a plate) come from the image name: the
  first capture group of the project's grouping, or of the export's
  `groupRegex`. An image the pattern doesn't fit has no group: it is left out
  of group lines (time course, profile, charts) and is in the row "No group"
  of the rows per group.
- **Folders** come from the image's path below the image root. An image
  directly in the image root is in the folder `(root)`: its own row, time
  course line and split file part (`_root_`).
- **Statistics** (mean, SD, median, quartiles, min, max, sum, skewness)
  are taken over the objects that have the value. A value that can't be
  computed is stored empty, never as NaN or infinity. Results files
  analysed before 2026-11-25 can hold NaN in `minor_axis` and `min_feret`
  (and eccentricity 0 instead of 1) for objects that are a line of pixels:
  statistics over those columns fail there until the images are analysed
  again.
