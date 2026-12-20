# Documentation screenshots

`take.py` drives the real EVAnalyzer GUI and writes the screenshots of the
manual into `docs/manual/assets/screenshots/`, as lossless WebP. Re-run it
whenever the app's design changes, and commit the pictures with the change.

```sh
sh tools/screenshots/setup.sh            # once
cargo build-linux                        # the app it photographs
python3 tools/screenshots/take.py        # all scenes, ~10 min
python3 tools/screenshots/take.py --list # the scenes
python3 tools/screenshots/take.py pipeline compare   # only these
python3 tools/screenshots/take.py ai     # the AI assistant: no demo data, an Ollama
```

## What it does

1. **A private display.** EVAnalyzer runs on a virtual X display (Xvfb,
   `:99`, 1440 × 900) with a throw-away home folder in
   `.cache/screenshots/home` - your desktop, settings and recent projects are
   never touched. Wayland is switched off for it, so the window can't open on
   your screen.
2. **Demo data.** `make_plate.py` writes a synthetic single-EV plate to
   `/data/ev_plate`: wells A–D × 1–6, two fields each, four channels (CY7,
   CY5, FITC, Tetraspeck beads) as OME-TIFF with pixel size and emission
   wavelengths. EV density rises across the columns (a dilution series),
   CY5 + FITC colocalization rises down the rows - so the plate heatmap,
   charts and colocalization classes have something to show.
   `make_project.py` writes `ev_plate.evaproj` (three spot pipelines and a
   colocalization pipeline, display ranges per image), and the CLI runs one
   analysis, `dilution_series`. `make_tracks.py` writes a small time-lapse to
   `/data/ev_tracks` (two fields, 15 frames 30 s apart, moving vesicles) with
   a Track Nearest Neighbor and a Measure Track Motion step; its analysis
   `tracking` feeds the Tracks, Paths and Over time screenshots (an older
   project without Measure Track Motion is written again).
   `make_neurons.py` writes two fields of neurons to `/data/ev_neurons` (DAPI
   somata, MAP2 dendrites) with a project that skeletonizes the dendrites,
   traces each neuron (Trace Filaments) and measures the trees (Measure
   Filament Tree) and their Sholl profile; its analysis `neurons` feeds the
   Trees and Profile screenshots, and the ruler scene measures on it. `make_zstack.py` writes a z-stack to `/data/ev_zstack`
   (48 planes, nuclei, cytoplasm rims and a fibre crossing the stack) for the
   orthogonal views and the 3D view. `make_rgb.py` writes an H&E-like RGB section to
   `/data/ev_rgb` with a Color Filter pipeline, for the colour-image
   Image panel and the Color Filter range editor. `make_spots.py` writes six
   two-channel spot images to `/data/ev_spots` (Spots with touching pairs and
   look-alikes on serum aggregates, Serum as the reference channel) and a
   project annotated for training a SpotNet: classes "spot" and "training
   area", images 1-5 marked Training with two training areas each and every
   real spot inside marked, image 6 marked Validation. The `deep-learning`
   scene sets up the Deep-Learning tab on it and trains for ~75 s on the CPU;
   each run deletes the project's `models` folder first. The Measurements panel scene writes
   `ev_plate_measure.evaproj` beside the demo project: a copy with measure
   steps and an Exclude Image, so the demo project's own step counts stay. The
   script, sections and export-script scenes write copies of their own in the
   same way (`ev_plate_script`, `ev_plate_sections`, `ev_plate_export`); the
   scripts are those of the docs' *Your first script* - change both together.
3. **Scenes.** Each scene restarts the app, clicks to one screen and saves
   one or more pictures (taken as PNG, written as WebP). The scenes are plain
   Python functions in `take.py`. Run only scenes in `NO_DATA` (now `ai`)
   and no demo data is made.
4. **The AI assistant** (`ai`) needs no demo data, but an Ollama with
   `qwen3:8b` at `EVA_OLLAMA` (default `http://localhost:11434/v1`); without
   one the scene is skipped. It writes a `settings.json` with a connection
   "GPU server" to that address and asks a real question - the answer is the
   model's own and differs from run to run. The red context warning of
   `screenshot-ai-context-warning` shows only when the server reads less than
   the request: Ollama's default context on a GPU with less than 24 GB.

## The binary

`take.py` photographs the release build of this repository,
`target/x86_64-unknown-linux-gnu/release/evanalyzer` (`cargo build-linux`);
set `EVA_APP` for another one, e.g. a release download.

The binary is self-contained (the AI models run in it, on the CPU on the
virtual display). If it needs a newer glibc than the system has, `setup.sh`
unpacks Debian trixie's glibc and libstdc++ into `.cache/screenshots/glibc`
and `take.py` starts the app through that loader. The system's libraries
stay as they are.

## Options

| Variable | Default | |
| --- | --- | --- |
| `EVA_APP` | `target/x86_64-unknown-linux-gnu/release/evanalyzer` | The app to photograph |
| `EVA_DATA` | `/data/ev_plate` | Where the demo plate goes - its path shows in the screenshots |
| `EVA_TRACKS` | `/data/ev_tracks` | Where the time-lapse for the tracking screenshots goes |
| `EVA_ZSTACK` | `/data/ev_zstack` | Where the z-stack for the orthogonal and 3D views goes |
| `EVA_NEURONS` | `/data/ev_neurons` | Where the neurons for the Trees, Profile and ruler screenshots go |
| `EVA_SPOTS` | `/data/ev_spots` | Where the annotated spot images for the Deep-Learning tab screenshots go |
| `EVA_SERIES_IMAGE` | - | A file with several image series (the app repo's `tests/Slide1_distal_zoom_40x.vsi`) for `screenshot-series.webp`; without it that scene is skipped |
| `EVA_OLLAMA` | `http://localhost:11434/v1` | The Ollama the `ai` scene asks |
| `EVA_DISPLAY` | `:99` | The virtual display |

`--check` writes into `.cache/screenshots/check/` instead of the docs, to
look before replacing anything. `--steps` also saves an image after every
step of a scene into `.cache/screenshots/steps/`.

## When a scene breaks

The clicks are coordinates in the 1440 × 900 window. When the layout
changes, a scene clicks next to its target - a menu doesn't open, the shot
shows the wrong screen. Then:

1. `python3 tools/screenshots/take.py <scene> --check --steps`
2. Look at `.cache/screenshots/steps/` to see where it went wrong.
3. Fix the coordinates. Things clicked in several scenes have one name at the
   top of `take.py` (`EVA`, `RUN`, `STEP_Y`, `RESULTS_VIEW` …) - fix them once
   there.

Known quirks:

- The 3D view ignores drags until its volume is loaded (the scene waits 25 s).
- The app now and then can't reach the X server right after a start -
  `start_app` tries three times.
- Some views (Results with a wide table) make the window grow beyond
  1440 px once, and it keeps that width. `click()` and `shot()` size it back
  (`fit_window`).
- Track numbers differ from run to run (the images are tracked in
  parallel): the Tracks scene sorts by VCL and takes the first row rather
  than a track by its number.
- The training is seeded, but the training shot is taken after a fixed
  time, so the epoch it shows depends on the machine's speed (epoch ~20 on 4
  cores).
- Now and then `import` writes an empty PNG; `shot()` takes it again.
- A command line that contains the app's path is taken for a stray
  EVAnalyzer and closed - also the shell that runs `take.py`. Export
  `EVA_APP` beforehand rather than writing `EVA_APP=…` in front of the
  command, and don't start it from a script whose own arguments name the
  binary.

The app's log is in `.cache/screenshots/app.log`. A run first closes EVAnalyzer windows an aborted run left on the virtual display - a second window on top would take the clicks.

## Not scripted

- `screenshot-image-measure-points.webp` (a measurement marker) and
  `screenshot-results-coloc-details-view.webp`.
- **Parents and children** in `guide/results.md`: still a placeholder
  (`screenshot-results-children`). The neuron project has Relate Objects:
  skeletons in somata - CHILDREN "map2@skeleton in dapi@soma".
