---
title: Project File Schema
description: The JSON Schema describing EVAnalyzer's .evaproj project file format, including pipelines and commands.
---

EVAnalyzer project files (`.evaproj`) are JSON documents following a published [JSON Schema](https://json-schema.org/) (draft 2020-12). The schema is generated directly from the application's own Rust types, so it always matches what a given release actually reads and writes.

It's published at a stable URL on this site, refreshed from a pinned release of the [main EVAnalyzer repository](https://github.com/evanalyzer/evanalyzer) on every docs build:

```
https://evanalyzer.org/schema/project.schema.json
```

:::note[Machine-readable]
Because it's a real JSON Schema with a `oneOf` discriminated union for every pipeline command, this file is enough on its own to validate an existing `.evaproj` file or generate a new one programmatically - for example, from a script or an LLM - without needing to read prose documentation first.
:::

## Top-Level Structure

A project file's root object (`ProjectSettings`) has these top-level fields:

| Field | Description |
| --- | --- |
| `schemaVersion` | On-disk format version, used to migrate older project files forward. |
| `meta` | Descriptive info: name, description, author, creation time. |
| `images` | The collection of images in the project and their processing state. |
| `grouping` | How images are grouped - see [Grouping and Plate Layout](#grouping-and-plate-layout). |
| `plate` | Multi-well plate layout, for high-content screening projects. |
| `classification` | The project's object class definitions - see [Classification](/guide/classification/). |
| `pipelines` | The array of analysis pipelines - see below. |
| `modules` | The [modules](/guide/modules/) of the project - see [Modules](#modules). |
| `tileMerge` | The [cross-tile merging](/fundamentals/cross-tile-merging/) settings. |
| `editor` | What the editor keeps with the project: pinned settings, the images previewed and analysed, and the classes hidden in the viewer (`hiddenClasses`, `showUnclassifiedObjects`). |
| `resultsViews` | The project's [Results views](/guide/results/#views). |
| `exports` | The project's [exports](/guide/exports/) - see [Exports](#exports). |

In `images`, each image's `review` holds its [note, marker, leave out and training role](/guide/images/#notes-markers-and-leaving-out) (`note`, `marker`, `leaveOut`, `training`: `TRAINING` or `VALIDATION`), `skippedFolders` the folders an analysis leaves out and `collapsedFolders` the folders folded in the images list.

## Pipelines and Steps

Each entry in `pipelines` (`PipelineSettings`) has:

- `id` - a unique pipeline ID.
- `name` - a display name.
- `imageSource` - which image this pipeline reads: a channel index (`{"CHANNEL": 0}`), a named in-memory buffer (`{"MEMORY": "..."}`), or `"SCRATCHPAD"` for object-only pipelines that don't start from a raw image.
- `enabled` - disabled pipelines are skipped during analysis.
- `steps` - an ordered array of `PipelineStepSettings`. Each step has a stable `id`, `enabled`, an optional `note`, and either a `command` (a single command) or a `module` (a use of a [module](#modules)).
- `sections` - the pipeline's [sections](/guide/pipelines/#sections): each has a `title`, a `note` and the ids of its `steps`, which follow each other in the pipeline.

`command` is a `PipelineCommand` - a discriminated union keyed by a `type` string, with one variant per pipeline command (`"blur"`, `"threshold"`, `"connectedComponents"`, `"stardist"`, `"colocalizeObjects"`, and so on for [every command](/commands/overview/)). Each `type` value corresponds directly to a command documented in the [Commands reference](/commands/overview/), and the matching schema `$defs` entry (for example `BlurSettings`) lists that command's exact parameters, types, defaults, and limits.

A minimal single-step pipeline looks like:

```json
{
  "id": "pipeline-1",
  "name": "Nuclei",
  "imageSource": { "CHANNEL": 0 },
  "enabled": true,
  "steps": [
    {
      "id": 1,
      "enabled": true,
      "command": {
        "type": "blur",
        "kernelSize": 5
      }
    }
  ]
}
```

## Project Classes

Each entry of `classification.classes` has an `id`, `name`, `color` and `notes`, and `results` - what the results keep of the class's objects: `"objects"` (the default, also for files written before the setting existed) or `"intermediate"` (a class only for later steps, nothing of it is stored - see [What goes into the results](/guide/classification/#what-goes-into-the-results)).

## Object Classes in Steps

A class setting is written as `"UNSET"`, `{"GLOBAL": 5}` (project class 5) or `{"LOCAL": 1}` (class 1 of the enclosing module - only valid inside a module). Files written before modules existed use `{"VALID": 5}`, which is still read as `GLOBAL`.

<a id="command-groups"></a>

## Modules

`modules` is an array of module definitions (`ModuleDefinition`):

- `key` - unique key of the module in the project, e.g. `"CELL_RECONSTRUCTION"`.
- `meta` - name, short description, description, author, version.
- `steps` - the module's steps, in the same format as a pipeline's steps (modules can contain modules).
- `classes` - the module's own (internal) classes, referred to as `{"LOCAL": n}`.
- `parameters` - the parameters shown on the module card. Each has a `key`, a label, a description, a `default` value and `bindings`: the inner settings it sets, each as `{ "step": <step id>, "param": "<setting name>" }` (e.g. `"thresholds.0.min_threshold"`).
- `origin` - the library file (`.evamodule`) and version the module was inserted from, if any.

A step using a module refers to it by key and holds its own parameter values:

```json
{
  "id": 7,
  "enabled": true,
  "module": {
    "key": "CELL_RECONSTRUCTION",
    "values": { "cell_class": 3, "method": "PARABOLOID", "radius": 4.5 }
  }
}
```

Values are plain JSON (`4`, `4.5`, `true`, `"PARABOLOID"`, `[1, 2]`), keyed by the parameter's key; their meaning comes from the settings the parameter is bound to. A parameter missing from `values` has the definition's default.

Module files (`.evamodule`) hold a module definition plus the modules it uses.

<a id="plate-layout"></a>

## Grouping and Plate Layout

`grouping` says how images are grouped, for the images list, the results and the exports:

- `mode` - `"AUTO"` (detected from the image name), `"CUSTOM"` (`regex` on the image name) or `"FOLDER"` (one group per image folder).
- `regex` - the regex for `"CUSTOM"`. Its groups are the group (`B03`, `control`), the plate row (`B`), the plate column (`03`) - both empty for a group that isn't a well - and the image number (`01`).

The `plate` object (`PlateSettings`) holds the layout of the [Plate view](/guide/results/#plate-view) and the plate and well heatmaps:

- `plateSize` - `"AUTO"` or a fixed size such as `"PLATE8X12"` (96 wells).
- `wellLayout` - `"AUTO"` or a fixed grid `{"FIXED": {"rows": 2, "cols": 3}}`.
- `wellImageOrder` - for a fixed well grid: the image number shown at each grid position, row by row (`[1, 2, 3, 4]` = number order). Rearranging images by drag and drop in the well view writes this list.

Project files of older versions are migrated when opened. See [Schema version](#schema-version).

## Exports

`exports` is a list of [exports](/guide/exports/), each a recipe for the files written from an analysis' results. Missing means no exports. Keys are camelCase and values SCREAMING_SNAKE_CASE, like the rest of the file:

```json
"exports": [
  {
    "id": 3,
    "name": "Per image for R",
    "prefix": "exp1",
    "lengthUnit": "UM",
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

| Key | Default | Meaning |
| --- | --- | --- |
| `id` | required | Unique among the exports, stable while the export exists. |
| `name` | required | Not empty, unique ignoring case. The command line's `--export <name>`. |
| `prefix` | none | Put in front of every file name: `{prefix}_{name}`. |
| `lengthUnit` | `"UM"` | `"UM"` or `"NM"`: the unit of lengths, areas and volumes in the tables and their column names. |
| `output` | results folder | `location` `"RESULTS_FOLDER"` (the analysis' folder; `folder` a subfolder in it, `""` the folder itself) or `"FIXED_FOLDER"` (`folder` relative to the project's folder, never `..`); `ifExists` `"OVERWRITE"` or `"RENAME"` (`name_2.csv`, …). |
| `runAfterAnalysis` | `false` | Run as the last step of every analysis. |
| `tableFormat` | `2` | The [table format](/guide/exports/#table-format-2) the files are written in. Kept as it is by newer versions. |
| `entries` | `[]` | What to write, in this order: `DATA` (tables and heatmaps), `DRAWN_IMAGES` (PNGs with the objects drawn), `LABEL_IMAGES` (TIFFs with a number per object) or `SCRIPT` (`runner` `"INTERNAL"`: the Python `code` in the entry, run by the app; `"PYTHON"` or `"R"`: a `file` inside `scripts/`). |

A `DATA` entry's `columns` are the column keys the Results views use (`count`, `area_nm2`, `intensity_mean_gray_ch1`, `measurement:<key>`, `coloc:…`); the unit in the written file follows `lengthUnit`. Its other keys - `outputs`, `aggregations`, `images`, `planes`, `split`, `splitInto`, `transposed`, `emptyClasses`, `children`, `parents`, `tracks`, `timeCourse`, `profile`, `heatmap`, … - are listed in the [schema](#versioning) under `ExportEntry`.

`project validate` and opening the project check the exports: a missing or duplicate name, an unknown value, a `folder` with `..`, a data entry without outputs, two entries writing the same file, a script outside `scripts/`. An absolute fixed folder is only warned about - it isn't portable.

An entry a newer version wrote - a new `kind`, or a new value inside an entry - is kept exactly as it is and saved back unchanged; its export can't run until EVAnalyzer is updated. A new value of an export's own settings (`lengthUnit`, `output.*`) comes with a new schema version.

## Schema version

The current project schema version is 7. Older files are migrated when opened; a version of EVAnalyzer that doesn't know a file's schema refuses it instead of losing a part of it.

| Version | What changed |
| --- | --- |
| 7 | An export's script has a `runner` (`INTERNAL`, `PYTHON`, `R`) instead of a `language`. |
| 6 | `grouping` is no longer part of `plate`. Exports and results views say `GROUPS` / `GROUP` instead of `WELLS` / `WELL`, with [table format 2](/guide/exports/#table-format-2). Morphological Transform has a `size` instead of a `kernelSize`. |
| 5 | Adds `exports`. |

## Versioning

The schema is fetched from a fixed commit of the app repository, not from a floating branch, so it matches the version this site describes. If the fetch fails during a docs build (for example, a GitHub outage), the previously published copy is kept rather than the build failing.
