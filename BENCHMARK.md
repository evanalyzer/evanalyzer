# Benchmarks - GUI speed and RAM

Measured 2026-10-17 on the dev container: 22 cores, 64 GB RAM, release
build. The analysis itself (running pipelines, writing results) has its
own benchmarks: core's `bench_pipeline` and `bench_export` examples (see
"Not covered").

## How to run them

All in release mode. Only tests that run AI models need libtorch on the
library path:

```sh
export LD_LIBRARY_PATH=$PWD/libs/libtorch/lib
```

**Image viewer** - opens a slide in a 1920 × 1080 viewport, zooms to 5 %,
25 % and 100 %, pans 8 steps right and back. Each step is one settled
re-render; time, cache size and the process's RAM per step.

```sh
# A whole slide image: 60000 x 40000 px, 7 pyramid levels, 745 MB
cargo run --release -p evanalyzer_gui --example make_test_slide -- /tmp/slide.tif

EVANALYZER_BENCH_SLIDE=/tmp/slide.tif BENCH_TRIM=1 \
  cargo test --release -p evanalyzer_gui --lib bench_viewport_whole_slide -- --ignored --nocapture

# A weak computer: 2 threads, small caches
RAYON_NUM_THREADS=2 BENCH_TILE_CACHE_MB=256 BENCH_OVERVIEW_CACHE_MB=64 \
EVANALYZER_BENCH_SLIDE=/tmp/slide.tif BENCH_TRIM=1 \
  cargo test --release -p evanalyzer_gui --lib bench_viewport_whole_slide -- --ignored --nocapture
```

Other settings: `BENCH_COMPARE=1` (a 4096 × 4096 breakpoint tile at the
centre, compared), `BENCH_VIEWPORT=WxH`, `BENCH_PAN_STEPS`, `BENCH_SERIES`.

**Results views and split view** - opens a results file, shows List,
Plate and Charts, then the split view's work: one image's objects read
and drawn as ellipses (1920 × 1080 plus the overlay's margin). Time and
RAM (now / peak) per step.

```sh
EVADB=tests/20260831_Uptake1_Exp0706_PH1.evadb \
  cargo test --release -p evanalyzer_gui --lib bench_results_views -- --ignored --nocapture
```

(`bench_real_database` toggles an image in the file - give it a copy.)

**Screen repaints** - a full repaint of a screen with Slint's software
renderer: the scratchpad screenshot harness (`shot`, not in the repo) with
`bench=30`. The software renderer is the slowest one; it is what runs
without a usable GPU.

## Results

### Image viewer - whole slide (60000 × 40000, 7 levels)

| Step | 22 cores, default caches | 2 threads, 256 / 64 MB caches |
|---|---|---|
| Open (fit to screen) | 125 ms | 212 ms |
| Zoom 5 % / 25 % / 100 % | 125 / 97 / 104 ms | 217 / 166 / 164 ms |
| Pan to a new area | 24-46 ms | 47-72 ms |
| Pan back over seen tiles | 8-10 ms | 22-26 ms |
| RAM (peak, above start) | ~280 MB | ~190 MB |

Between re-renders the image follows the mouse right away (the last render
is moved and scaled); the times above are when it is sharp again.

### Breakpoint compare (2026-10-18)

`BENCH_COMPARE=1`: a 4096 × 4096 breakpoint tile at the centre, compared.
Before, the whole tile was rendered again after every pan or zoom; now
only when it changes.

| Step | Before | After | Compare off |
|---|---|---|---|
| Zoom 100 % / 25 % | 222 / 244 ms | 104 / 105 ms | 106 / 104 ms |
| Pan to a new area | 65-114 ms | 28-52 ms | 25-45 ms |
| Pan back | 32-38 ms | 9-12 ms | 8-10 ms |
| Whole tour | 1944 ms | 918 ms | 858 ms |
| RAM (peak) | ~460 MB | ~400 MB | ~265 MB |

### Results - real analysis (1.7 GB, 1776 images)

| Step | Time | RAM now / peak |
|---|---|---|
| Test process at start | - | 130 MB |
| Open, List first page (500 rows) | 72-80 ms | 276 MB |
| Plate | 9 ms | 292 MB |
| Charts (histogram) | 20 ms | 304 MB |
| Split: one image's objects (4500) | 6-9 ms | 308 MB |
| Split: draw the ellipses, fitted | 17 ms | 323 MB |
| Split: draw the ellipses, zoom 1 | 37 ms | 323 MB |

The ellipses were 36 / 73 ms before a fast path for pixels with nothing
under them yet (same pixels, checked by a test). Since 2026-10-23 the
split view draws masks with the editor's code, no ellipses - see "One
drawing code for the editor and the split view". They are drawn on the
viewer's worker thread, not the UI thread.

### Screen repaints, 1920 × 1080, software renderer

| Screen | Full repaint |
|---|---|
| Start page | 2.7 ms |
| Pipelines (steps open) | 3.0 ms |
| Images (image, objects) | 2.6 ms |
| Results › List / Plate | 1.8 / 2.1 ms |
| Results split - List / Plate | 8.9 / 7.7 ms |
| Settings dialog / Add step | 2.3 / 3.2 ms |

All well inside a 60 fps frame (16.7 ms). The start page's drifting cells
repaint 10 times a second: about 2 % of one core while it shows, none with
Settings › Viewport › Reduce motion.

## The real app: startup, idle RAM and CPU (2026-10-18)

Measured on the release binary under a virtual X server (Xvfb, no
graphics card - frames are drawn by Mesa's software OpenGL/Vulkan, as on
a computer without a working graphics driver). Script: start, poll for
the window every 10 ms (`xdotool search`), read `/proc/<pid>/status`
4 s later. (`xdotool search --sync` polls only every 0.5 s - the
"window ~1.0 s" first noted here was that, not the app.)

### libtorch as a plugin (2026-10-19)

libtorch is now loaded on the first AI step (`ai/cpu`, `ai/cuda` next
to the program) instead of being linked in. Same machine, same day, 5
warm and 3 cold runs each (cold: page cache dropped before every run):

| | Before (libtorch linked) | After (plugin) |
|---|---|---|
| Window on screen, warm | 347-369 ms | 154-174 ms |
| Window on screen, cold | 1064-1094 ms | 483-491 ms |
| RAM after startup, idle | 517 MB | 207 MB |

The first AI step pays the loading instead: a whole CLI run of a
one-image StarDist pipeline (start, load the plugin, set it up, run) is
~390 ms warm.

Before the split (2026-10-18 breakdown, release binary):

| | Warm | Cold |
|---|---|---|
| Before `main` (loading libtorch, its start-up code) | 530 ms | 1600 ms |
| `main` → controllers ready (logged, `--log-level debug`) | 25 ms | - |

An empty program starts in 3 ms; the dynamic loader itself needs ~7 ms.
The half second before `main` was libtorch registering its operators and
CUDA kernels - in every session, AI used or not.

RAM after startup, idle, before the split: ~510 MB.

| Part | RSS |
|---|---|
| libtorch / CUDA libraries (cublasLt 60, torch_cpu 52, torch_cuda 23, …) | ~137 MB mapped - now only once AI runs |
| libtorch's registrations on the heap | ~50 MB - now only once AI runs |
| The program's code | 53 MB |
| Software OpenGL/Vulkan of the test machine (LLVM, lavapipe) | ~150 MB (a real GPU driver instead) |
| The app's own heap | a few MB |

Idle CPU: 0 % with a project open. The start page's drifting cells cost
~370 % CPU with software rendering (2.7 ms a frame with Slint's own
software renderer, next to nothing with a graphics card) - Settings ›
Viewport › Reduce motion stops them.

Renderer (Settings › Viewport › Draw in software, read at startup): with
Slint's own software renderer the idle app takes ~135 MB less (500 → 365
MB release, 582 → 444 MB debug, measured before the libtorch split) - no OpenGL/Vulkan stack is loaded.

### Startup again (2026-11-09)

Same method (release binary, Xvfb, window polled every 10 ms, RSS 4 s
later), today's `filamant` branch, 5 warm and 3 cold runs (page cache
dropped before each):

| | 2026-10-19 (plugin split) | 2026-11-09 |
|---|---|---|
| Window on screen, warm | 154-174 ms | 36-50 ms |
| Window on screen, cold | 483-491 ms | 113-116 ms |
| `main` → controllers ready (log) | - | 28-31 ms warm, 75-77 ms cold |
| RAM after startup, idle | 207 MB | 204-223 MB |

CPU in the first 4 s: 6.6-7.4 s - the start page's drifting cells with
software rendering (no graphics card here), as noted above; Reduce motion
stops them.

### Leak checks (soak tests)

- Viewer, 400 renders (zoom, pan, compare on/off with a breakpoint tile):
  RAM rises while the tile cache fills (+296 → +346 MB in the first 150),
  then stays flat. No leak.
  `EVANALYZER_BENCH_SLIDE=… cargo test --release -p evanalyzer_gui --lib bench_soak_viewport -- --ignored --nocapture`
- Results, the 1.7 GB analysis opened again and again with List, Plate,
  Charts and 20 split selections each round: +0.2-0.4 MB a round, slowly
  flattening (`BENCH_ROUNDS`, `BENCH_PART=open|views`). heaptrack (60 vs
  10 rounds) puts the difference in DuckDB's buffer pool, not in our code.
  DuckDB may keep 80 % of the RAM by default, per open results file (they
  stay open for the session) - now capped at a quarter of the RAM
  (1-8 GB); beyond that it spills to a temporary file. Same speed with
  and without the cap.
  `EVADB=… cargo test --release -p evanalyzer_gui --lib bench_soak_results -- --ignored --nocapture`

## AI models: Cellpose through the plugin (2026-10-19)

Is Cellpose slower now that libtorch runs in a plugin? No. Stand-in
models (`cargo run --release -p evanalyzer_ai --features test-support
--example make_bench_models -- <dir>`: "light" = next to no compute, the
cost around the model; "heavy" = 6 convolution layers) and the real
Cellpose-SAM (`tests/cpsam_v2.pt`, 1.2 GB), CPU only, 22 shared cores
(other load on the host: expect ±10 %).

**The plugin boundary** - one Cellpose request on libtorch linked in vs.
through the plugin, same process (~16 s):

```sh
cargo test --release -p evanalyzer_ai --features torch-plugin,test-support \
  --lib bench_plugin_against_in_process -- --ignored --nocapture
# + BENCH_CELLPOSE_MODEL=$PWD/tests/cpsam_v2.pt for the real model (~1 min more)
```

| Model, image | Linked in | Plugin | Difference |
|---|---|---|---|
| light, 512² / 1024² / 2048² | 4 / 14 / 77 ms | 5 / 18 / 106-121 ms | +1 / +4 / +30-44 ms |
| heavy, 512² / 1024² / 2048² | 0.19 / 0.6 / 2.3 s | same within ±6 % | noise |
| real Cellpose-SAM, 512² / 1024² | 25 / 63 s | 23 / 67 s | noise |

The only cost is handing the three result planes back (48 MB at 2048²).
They cross as raw bytes (`api::floats`); with postcard's float-by-float
encoding it was +65 ms at 2048². Next to a real model's seconds per tile
it does not show.

**End to end** - a Cellpose pipeline (`bench_cellpose` example) with the
real model, one 1024² image, old build vs. new, alternated:

```sh
cargo run --release -p evanalyzer_core --features libtorch --example bench_cellpose -- \
  <workdir> --model tests/cpsam_v2.pt --channels 3 --images 1 --size 1024 --repeat 2
# with --plugin target/release/libevanalyzer_ai.so (then EVANALYZER_AI_PLUGIN) and libtorch on LD_LIBRARY_PATH
```

| Build | Time per image | Peak RAM |
|---|---|---|
| Before (HEAD, libtorch linked into the program) | 123-137 s | ~1.7 GB |
| New code, libtorch linked in (`libtorch-in-process`) | 137-152 s | ~1.7 GB |
| New code, plugin (what ships) | 65-67 s | ~1.9 GB |

The same Cellpose code runs **twice as fast** with libtorch as a plugin
than linked into the program - in both old and new code, so it is how
libtorch is loaded, not the code. Not explained yet (likely threads or
libraries libtorch shares with the program when linked in, e.g. its
OpenMP runtime). The stand-in models show no such gap, so it may be
specific to the ViT model. The plugin's ~0.2 GB more peak RAM is not
explained yet either.

## Time course: "Over time" chart and its export (2026-10-21)

A synthetic time series: 48 wells × 2 fields, 48 time points, 1500
tracked objects per image and time point - 6.6M objects, 144,000 tracks,
1.3 GB (`tests/timeseries_96img_48t_tracked.evadb`, not in git). Each case
runs in its own process, so the peak RAM is that case's alone (the process
starts at 27 MB with the file open); chart times are the median of 5 runs.

```sh
# Make the dataset (~70 s, ~2.4 GB RAM)
cargo run --release -p evanalyzer_core --example make_time_series -- tests/timeseries_96img_48t_tracked.evadb

# One case (0-6 chart queries, 7-10 exports); without --case all in one process
cargo build --release -p evanalyzer_app --example bench_time_course
./target/release/examples/bench_time_course tests/timeseries_96img_48t_tracked.evadb --iters 5 --case 10
```

Exports write 3 values (area, two intensities) as mean + SD.

| Case | Before | After RAM work | After speed work |
|---|---|---|---|
| Chart: a line per class, mean ± SD | 186 ms / 684 MB | 92 ms / 187 MB | 91 ms / 183 MB |
| Chart: a line per class, median + IQR | 254 ms / 1153 MB | 126 ms / 462 MB | 117 ms / 467 MB |
| Chart: a line per class, relative to start | 191 ms / 685 MB | 90 ms / 182 MB | 88 ms / 181 MB |
| Chart: a line per image (13,824 points) | 221 ms / 709 MB | 102 ms / 194 MB | 97 ms / 195 MB |
| Chart: a line per well (6,912 points) | 207 ms / 696 MB | 101 ms / 194 MB | 93 ms / 186 MB |
| Chart: faint tracks (400 sampled) | 53 ms / 232 MB | 47 ms / 183 MB | 47 ms / 188 MB |
| Every track held in memory (6.8M points) | 5274 ms / 5055 MB | 2736 ms / 2440 MB | 2058 ms / 2137 MB |
| Export CSV long + wide, per class | 245 ms / 700 MB | 137 ms / 245 MB | 137 ms / 247 MB |
| Export CSV long + wide, per well | 274 ms / 717 MB | 180 ms / 253 MB | 160 ms / 252 MB |
| Export XLSX long + wide, per image | 502 ms / 757 MB | 387 ms / 263 MB | 384 ms / 262 MB |
| Export CSV long, per track (6.8M rows, 610 MB) | 15.7 s / 6205 MB | 11.7 s / 428 MB | 3.6 s / 411 MB |

Before these the per-track export did not finish at all (stopped after
12 minutes at 4.9 GB): the time unit was looked up over every point for
every row.

What brought the RAM down:

- Tracks counted without `COUNT(DISTINCT track_id)`: a track has at most
  one object per plane and class (the tracker links each object once), so
  its objects there are its tracks. The distinct count held every
  (plane, track) pair: ~470 MB of the chart's 684 MB.
- Rows streamed from DuckDB (Arrow chunks) and each point built once.
- Every track: one query per time point - grouping and sorting 6.8M rows
  in one go took ~1.6 GB inside DuckDB. Four time points per query would
  be ~10 % faster for ~100 MB more.
- Median, Q1 and Q3 in one aggregate (each kept its own copy of the
  values: 730 → 390 MB for the query alone).
- The export writes the long table as the rows come; points are kept only
  for the wide tables (never per track - refused).

What made the export faster: fields written straight into one reused line
(no vectors and strings per row), one point reused for every row, whole
numbers written as integers and fractions through `zmij`. `zmij` writes
the shortest text that reads back as the same number, like before; where
17 digits are needed it may pick a different last digit (same value).
`zmij` instead of `ryu`: 3.70-3.82 vs 3.84-4.19 s for the per-track
export, alternated (~5 %; both crates were already dependencies). Rust's
own `{}` formatting instead: 4.45-4.75 s (`zmij` saves ~0.75 s, ~17 %).

Every track held in memory (2.1 GB) is only the benchmark's: the chart
draws a sample of 400 tracks, the export streams.

### List export - a row per object (2026-10-21)

Same dataset, the List (area and two intensities per object, T column),
cases 11 and 12 of `bench_time_course`. It already wrote page by page
(20,000 rows), so its RAM was fine; the time was not.

| Case | Before | After |
|---|---|---|
| List CSV, 6.6M rows (163 MB) | 39.1 s / 827 MB | 13.4-13.9 s / 772-789 MB |
| List XLSX (over the sheet's row limit) | fails after 7.7 s: "Row or column exceeds Excel's allowed limits" | fails after 4.2 s: "more than an XLSX sheet holds: export it as CSV, or one file per image" |

- Each page fetched its rows with `object_id IN (...)` - 20,000 ids
  DuckDB parsed and planned for every page (~330 pages). Now the page's
  first and last id: the same rows (the page is the first 20,000 matching
  ids in order).
- CSV rows written straight into one line (no string per cell), floats
  through `zmij` as in the time course.
- Pages of 50,000 / 100,000 / 200,000 rows: 13.6 / 12.8 / 12.7 s for
  +130-190 MB - kept at 20,000. The object ids are random, so each page's
  query still scans the time point; what's left is spread over DuckDB,
  reading rows through `duckdb`'s row API and building cells - a
  dedicated Arrow-based List export would be the next step.

The GUI's List uses the same query: open + first page of the 1.7 GB
analysis 65-75 ms (was 75-79 ms, alternated), RAM unchanged (~200 MB).

### Results › Tracks (2026-10-21)

One image's tracks for the table and the trails: one query per image,
read once (stepping through time only reads that time point's objects).
Same dataset (1500 tracks per image, 48 time points).

```sh
./target/release/examples/bench_time_course tests/timeseries_96img_48t_tracked.evadb --iters 5 --case 13
cargo test --release -p evanalyzer_gui --lib bench_trails -- --ignored --nocapture
```

| Step | Time | RAM |
|---|---|---|
| An image's tracks (1500 tracks, 68,511 points) | 15-17 ms | 57-63 MB peak (query process); ~1 MB kept |
| Trails of 10 time points, 1500 tracks, 1920 × 1080 | 1.4 ms | - |
| Whole tracks up to the time point | 5.3 ms | - |
| The selected track only | 0.01 ms | - |
| Export: a row per track, 144,000 tracks, 3 values (CSV, 25.6 MB) | 1.27-1.50 s | 406-410 MB peak (query process) |
| Tracks, Full: every track's row kept, 144,000 tracks | 1.05 s | 291-300 MB peak (query process) |

The track export (case 14 of `bench_time_course`) reads one image at a
time - a track never leaves its image - and writes each track's row as it
comes, so its RAM doesn't grow with the number of tracks.

At most 1,000,000 points of an image are read (~16 MB): beyond, a
repeatable sample of whole tracks, and the table says "N of M tracks (a
sample)". The table's rows are made only when shown (`ListView`), so
100,000 tracks cost no more there than 100. The trails are drawn with the
objects on the viewer's worker thread (the ellipses take 17-37 ms there).

The window's generated UI code grew 52.49 → 53.33 MB (+1.6 %) with the
Tracks view.

### Help texts as markdown (2026-10-22)

The step and setting help is drawn as markdown (`InkMarkdownText`, Slint
`StyledText`; `crates/gui/src/helper/markdown.rs`). Measured over all 235
help texts (46 KB, the longest 1.2 KB) in release, outside the app with a
counting allocator; the code is not in the repo:

| | Time | RAM |
|---|---|---|
| Markdown -> styled text, one help text | ~1 µs on average, 4.3 µs the longest | ~350 bytes (1.8× the text), 1.6 KB the longest |
| Plain text without the marks (picker rows) | ~1.5 µs | a copy of the text |
| All 235 at once (never happens: one is shown at a time, a picker row each) | ~0.25 ms | ~82 KB |
| Generated UI code | | +21.5 KB |

A text is converted once when its element is made (a card opened, a step's
dialog shown, a module or command picked in Add step), not per frame. Drawing
was not measured separately - styled and plain text both go through the same
text layout.

### Propagation - cells grown from nuclei (2026-10-22)

`BENCH_SIZE=<n> cargo test --release -p evanalyzer_core --lib bench_propagation -- --ignored --nocapture`
(one size per process for its own peak): a synthetic n² cell stain with a
nucleus (7 × 7 px) every 40 px, λ 0.05, no mask, 22 cores. CellProfiler's
code (centrosome 1.3.4, `propagate()` on the same image and seeds, script
in the session scratchpad) for comparison; its regions are identical
(`regions_match_reference`).

| Image | Nuclei | EVA | Peak RAM (before) | CellProfiler | Its peak RAM |
|---|---|---|---|---|---|
| 2048² (4.2 MP) | 2,601 | 1.9 s | 120 MB (32) | 8.9 s | 297 MB |
| 4096² (16.8 MP) | 10,404 | 11.3 s | 438 MB (87) | 55.0 s | 1,117 MB |
| 8192² (67 MP) | 42,025 | 64 s | 1,714 MB (310) | - | - |

About 21 bytes per pixel on top of the image (values, read and mask flags,
seed labels, labels, costs) plus the queue; the whole image is held at once,
like Voronoi - not for whole-slide images. Single-threaded; time grows a
little faster than the pixels (the queue's log n).

After the speed/RAM step (same day; flags as bits, seeds as a list instead of
a label per pixel, 16-byte queue entries, no border clamping away from the
border) - old and new alternated with 10 s pauses, results still identical
to CellProfiler's:

| Image | Before | After |
|---|---|---|
| 4096² | 13.3 / 14.3 s, 438 MB | 10.1 / 10.7 s, 397 MB |
| 8192² | 65.8 / 70.7 s, 1,714 MB | 58.4 / 57.5 s, 1,551 MB |

The seed labels hardly counted before (an all-zero buffer's pages are never
touched), so the RAM saved is the two flag arrays and the smaller queue:
now ~18.5 bytes per pixel on top of the image at 8192²; the costs (`f64`,
8 bytes) stay - `f32` would change sums and ties against CellProfiler.

### Relate Objects - spots linked to cells (2026-10-23)

`BENCH_SIZE=8192 BENCH_RULE=centre|overlap cargo test --release -p evanalyzer_core --lib bench_relate_objects -- --ignored --nocapture`
(one rule per process): a cell (40 × 40 px) every 40 px on an 8192² image,
10 spots (3 × 3 px) per cell along its diagonal, the last one across the
border. "It overlaps the parent most" gives the same parents as
CellProfiler's RelateObjects (`largest_overlap_matches_reference`).

| Rule | Cells | Spots | Time | Peak RAM (objects before) |
|---|---|---|---|---|
| Its centre is in the parent | 41,616 | 416,160 | 0.42 s | 577 MB (475) |
| It overlaps the parent most | 41,616 | 416,160 | 0.31 s | 577 MB (475) |

Single-threaded; a grid over the parents' boxes, so each spot is tested
against a handful of cells. The ~100 MB on top of the objects are the
grid, the id lists and the links before they are written.

### Centroid as centre of mass, bbox centre and parent ids stored (2026-10-23)

`get_centroid()` is now the mean pixel position (was the bounding box's
centre, now `get_bbox_center()` and its own columns); `parent_ids` replaces
`parent_id`/`children`. Last commit vs. this change, alternated with 10 s
pauses, 22 cores:

| Benchmark | Before | After |
|---|---|---|
| `bench_pipeline` 200 × 2048², 8 threads (4 runs each) | 6.05 / 5.53 / 5.35 / 5.44 s (mean 5.59) | 5.97 / 5.60 / 5.46 / 5.72 s (mean 5.69) |
| `bench_export` 3.8M objects (2 runs each) | 33.0 / 32.7 s, 2.28-2.39 GB | 34.9 / 34.2 s, 2.40-2.43 GB |

A first version walked every mask pixel for the centroid: +0.25 s in
`bench_pipeline`. Now it is computed a 64-bit word at a time (six popcounts
per word for the bit positions, a count per row for y) - the same result,
no measurable cost (a build without any centroid: mean 5.60 s). The writer's
~5 % are the four `bbox_center_*` columns and the `parent_ids` map; the file
is 1,317 MB instead of 1,309 MB.

## Object masks in the results (2026-10-23)

Each object's mask as run lengths (`objects.mask BLOB`, LEB128 varints of
alternating unset/set runs, row by row in its box -
`storage/mask_codec.rs`), switch `resultsStorage.storeObjectMasks`
(Settings › Objects). Three builds alternated, 10 s pauses, 22 cores:
**base** = the last build without the column, **off** / **on** = this one
with the switch off / on.

| Benchmark | base | off | on |
|---|---|---|---|
| `bench_pipeline` 200 × 2048², 8 threads, 208,002 objects (2 runs each) | 5.63 / 5.31 s, 982-1040 MB | 5.20 / 5.33 s, 993-1009 MB | 5.34 / 5.43 s, 1028-1053 MB |
| Results file of that run | 54.0 MB | 54.0 MB | 112-114 MB (+~290 bytes per object) |
| `bench_export --object-size 24`, 3.8M objects, 4 masks repeated (1 run each) | 47.1 s, 2509 MB, 1473 MB | 46.3 s, 2505 MB, 1474 MB | 47.3 s, 2511 MB, 1476 MB |
| `bench_export --object-size 24`, 3.8M objects, every mask its own (2 runs each) | - | 51.4 / 50.4 s, 2509-2561 MB, 1489 MB | 53.2 / 53.3 s, 2527-2557 MB, 1576-1580 MB |

- **Switched off, the same as before**: the column holds NULLs - same
  speed, RAM and file size as the build without it (both benchmarks).
- **On**: no measurable cost in a pipeline run (the image work dominates);
  writing alone ~5 % slower (+2.4 s for 3.8M objects); RAM unchanged. The
  file grows by the masks: ~290 bytes per object for the pipeline's
  segmented spots (the file doubles - those results are small otherwise),
  ~24 bytes for the 24 px objects of `bench_export` (+6 %). Big objects
  cost more: about two varints per row of the object.
- The first `bench_export` generator made only 4 different masks - DuckDB
  stores repeated BLOBs once, so that row understates the size. Its
  objects now each get their own outline (`bench_export`'s area/centroid
  columns compress a little worse with it: 1489 instead of 1473 MB, and
  writing is slower - base isn't comparable on that row).
- Split view: the masks are decoded per shown image (one image's objects);
  drawing them see "One drawing code for the editor and the split view".

## One drawing code for the editor and the split view, old vs new (2026-10-23)

Results' split view draws and picks its objects with the editor's code
(`editor/object_render.rs`), from the stored masks (switched off: their
boxes, filled); no ellipses. The compositor fills each mask row's runs of
set pixels at once instead of pixel by pixel (both views gain). **Old** =
95d79ded (before masks), **new** = this change; release builds, alternated,
10 s pauses, 22 cores. Time per step; RAM peak of the test process.

Results views (`bench_results_views`), 2 runs each:

| File | Step | Old | New |
|---|---|---|---|
| Real analysis, 1.7 GB, 4500 objects an image (no masks: boxes) | Open, List first page | 71-74 ms | 73-76 ms |
| | Plate / Charts | 8-9 / 18-19 ms | 9-10 / 17 ms |
| | Split: one image's objects | 7-9 ms | 6-9 ms |
| | Split: draw, fitted | 16-17 ms | 19-20 ms |
| | Split: draw, zoom 1 | 32 ms | 38-39 ms |
| | RAM peak | 221-224 MB | 227-231 MB |
| Real segmentation with masks (`bench_pipeline`), 1045 objects an image | Split: one image's objects | 3.3-3.5 ms | 2.8-2.9 ms |
| | Split: draw, fitted | 9.7-9.8 ms | 8.1-8.7 ms |
| | Split: draw, zoom 1 | 17.3-17.4 ms | 10.4-10.8 ms |
| | RAM peak | 112-115 MB | 116-120 MB |
| Synthetic, 3.8M objects with masks, 1.58 GB | Open, List first page | 169-173 ms | 166-180 ms |
| | Plate / Charts | 7-10 / 14-17 ms | 6-7 / 12-13 ms |
| | Split: one image's objects (2150) | 6.5-7.9 ms | 6.4-6.9 ms |
| | Split: draw (24 px objects, mostly beside the view) | 0-0.4 ms | 0.6-2.0 ms |
| | RAM peak | 169-172 MB | 171-175 MB |

- With masks the split view draws faster than the old ellipses. Without
  them (old results, or the switch off) its filled boxes take ~20 % longer
  than the ellipses did: a box has 27 % more pixels.
- Reading one image's objects: the check whether the file keeps masks is
  made once per open file (an `information_schema` query each time cost
  3 ms).
- Leak check (`bench_soak_results`, the 3.8M file opened 15 times): old
  and new alike, +88 / +91 / +93 MB after 5 / 10 / 15 rounds - levelling
  off.

The compositor alone (`object_render::bench_draw_objects`, 1045 round
objects on a 2048² image, best of 20) - the editor's drawing too:

| Objects | Before (column runs zoomed out) | After (runs of set pixels) |
|---|---|---|
| 20 px, fitted (zoom 0.47) / zoom 1 | 2.2 / 2.5 ms | 1.8 / 2.7 ms |
| 60 px, fitted / zoom 1 | 12.7 / 11.7 ms | 6.8 / 12.3 ms |
| 120 px, fitted / zoom 1 | 50.7 / 57.2 ms | 24.5 / 58.8 ms |

At zoom 1 the time is the blending (every covered screen pixel once per
object); the first new version without the runs was 87-90 ms at zoom 1 on
the real analysis.

Writing and running, same session (2 runs each):

| Benchmark | Old | New, masks off | New, masks on |
|---|---|---|---|
| `bench_export --object-size 24`, 3.8M objects (old built with the same generator) | 52.7 / 51.3 s, 2.54-2.55 GB, 1489 MB | 51.4 / 51.3 s, 2.49-2.60 GB, 1489 MB | 53.0 / 52.9 s, 2.55-2.58 GB, 1577-1578 MB |
| `bench_pipeline` 200 × 2048², 8 threads, 208,002 objects | 5.45 / 5.54 s, 1.00-1.11 GB, 54.0 MB | 5.24 / 5.36 s, 1.00-1.02 GB, 54.3 MB | 5.34 / 5.65 s, 1.04-1.13 GB, 111.4-111.7 MB |

## Measurement storage and object intensity spread (2026-10-24)

22 cores, release. "base" = the commit before (4f167d47, a worktree with
its own target dir), alternated with "new", 10 s pauses.

### Writing per-object measurement values

`measurements` rows went in row by row (prepared `INSERT`); now through
the Arrow appender like `objects`. Temporary test calling
`write_measurements` on one image's values (peak RSS of the test process):

| Values per object measurement | row by row | Arrow appender |
|---|---|---|
| 20,000 | 10.1-11.6 s, 3.6 GB | 52-56 ms, 90 MB |
| 200,000 | out of memory (DuckDB: 7.6 GB of 7.6 GB) | 0.53-0.75 s, 400 MB |

### Reading them: `objects.measurement_values` (+ `measurement_info.object_index`)

`bench_measurements` (app example) on a copy of the 1.7 GB reference
analysis (5.6M objects) with 10 per-object measurements added (56M
`measurements` rows); one query per process, median of 3, peak RSS.
Before: each object's value by a subquery on `measurements` (DuckDB turns
it into a join over every value of the key); now a list on the object,
the position looked up once.

| Query | Area (`objects` column) | measurement, before | measurement, now |
|---|---|---|---|
| Plate, mean | 29 ms, 109 MB | 359 ms, 1225 MB | 41 ms, 205 MB |
| Per image, first page (500) | 29 ms, 132 MB | 205 ms, 1054 MB | 41 ms, 228 MB |
| Object list, first page (500) | 15 ms, 96 MB | 22 ms, 110 MB | 23 ms, 113 MB |
| Histogram | 17 ms, 69 MB | 460 ms, 1047 MB | 44 ms, 174 MB |

Several measurement columns at once (per image, the query alone in
DuckDB 1.5.5): 3 columns 520 ms / 1.85 GB before, 10 columns 2.1 s /
4.2 GB; with the list 10 columns 56-77 ms / 275-285 MB. Also tried:
aggregating straight from `measurements` (10 columns 494 ms / 611 MB) and
a pivot joined to `objects` (10 columns 2.7 s / 8.4 GB). Size: the list
of 10 values adds 109 MB to `objects` (1719 → 1828 MB, written fresh);
`measurements` itself is 946 MB.

### Intensity spread (std, median, quartiles, MAD per channel)

CellProfiler's MeasureObjectIntensity numbers (fixture
`crates/core/tests/object_intensity.json`), computed for every
object; stored as `intensity_{std,median,lower_quartile,upper_quartile,mad}_gray`.

| Benchmark | base | new |
|---|---|---|
| `bench_pipeline` 200 × 2048², 8 threads, 208,002 objects (507M object pixels), 5 runs | 5.42-5.66 s (median 5.57), 1065-1104 MB | 6.23-7.32 s (median 6.62), 1107-1157 MB |
| `bench_export --object-size 24`, 3.8M objects × 6 channels, with spread (2 runs) | 53.8 / 54.3 s, 2.53-2.59 GB, file 1578 MB | 61.3 / 61.8 s, 3.12-3.27 GB, file 2375 MB |
| same, objects without spread (as stored annotations) | | 55.6 / 56.3 s, 2.50-2.54 GB, file 1576 MB |

- The spread is 30 more values per object here (6 channels × 5): +13 %
  writing time, +50 % file size (~210 bytes per object), +0.6 GB peak
  RAM while writing. Normalized copies as well (first version) made
  writing +30 %; only gray values are stored now.
- `bench_pipeline` is bound by the database writer (its objects are big;
  the per-image writes add up to ~6 s): ~0.5 s of the +1 s is writing the
  spread, ~0.5 s collecting and ordering 507M pixel values.
- Ordering the values: sorting each object's values made the pipeline
  ~+23 % (median 6.9 s); selecting the few values needed was no better on
  these big objects; a histogram over 65535 levels (exact for 8/16-bit,
  falls back to selecting otherwise): 9 → 3.7 ns per pixel after taking
  the variance from the levels too and rounding without `round()`.
- Per pixel (2M values, `bench_spread` in core, ignored): 3.6-4.2 ns.

### Transform Objects › Expand Without Overlap (2026-10-24)

`bench_expand_without_overlap` (core, ignored test, release): a 9 × 9
object every 40 px on 8192² (42,025 objects), worked out in blocks of
2048² plus the margin; single-threaded.

| Margin | Time | Peak RSS (test process) |
|---|---|---|
| 8 px (2 runs) | 2.37 / 2.66 s | 376 MB |
| 100 px (every pixel of the image ends up in an object) | 2.94 s | 861 MB |

Most of the RAM at 100 px is the list of added pixels (8 bytes each)
before the masks are built (67M pixels); the masks themselves are 1 bit
per pixel.

### Measure Colocalization (2026-10-24)

`bench_measure_colocalization` (core, ignored test, release): 2048²
16-bit image in 4 tiles, 2,601 objects (9 × 9), every value per image
and per object.

| Costes thresholds | Time | Peak RSS (test process, incl. the test images) |
|---|---|---|
| Off | 35 ms | 90 MB |
| Faster (default, 2 runs) | 211 / 212 ms | 92 MB |
| Fast | 749 ms | 92 MB |

Costes "Faster" is a few passes over the image per candidate (~15
candidates for 16 bit); "Fast"/"Accurate" walk down from the maximum one
gray level (or a few) at a time - on 16-bit images with little
correlation that can be thousands of passes (CellProfiler warns the same).

### Measure Object Neighbors (2026-10-24)

`bench_object_neighbors` (core, ignored test, release): a 9 × 9 object
every 40 px on 8192² (42,025 objects), same class as neighbours.

| Method | Time | Peak RSS (test process) |
|---|---|---|
| Adjacent | 221-267 ms | 93 MB |
| Within 35 px | 40.1 s → 5.5 s | 93 MB |
| Expand until adjacent (whole-image raster) | 4.0 s / 2.76 GB → 3.1 s / 925 MB | |

- Within a distance: dilating with each of the ~4,000 offsets of a 35 px
  disk was 40 s; dilations with more than 49 offsets now use the nearest
  source pixel (feature transform of the patch) - the same pixels.
- Expand: the feature transform stored (row, column) as two `i64` in an
  `Option` (24 bytes per pixel); now two `i32` (8 bytes). Expand
  Without Overlap gained the same: 2.4 s / 376 MB → 1.3 s / 255 MB
  (margin 8, same test as above). The whole-image raster was limited to
  128 MP (~2 GB) - gone since 2026-11-03, see "Neighbors: Expand until
  adjacent row by row".

### Shape: Feret, convex area, Euler number, radii (2026-10-24)

Per object (core, ignored tests `bench_small_shape` / `bench_shape`,
release): a disk of r = 11 (379 px, like `bench_export --object-size 24`)
and of r = 700 (1.5M px).

| Value | r = 11, first version | r = 11, now | r = 700, first → now |
|---|---|---|---|
| Feret (hull + calipers) | 2.8 µs | ~1.8 µs (O(h) calipers, no sort) | 16.5 → 0.2-0.5 ms |
| Convex area | 7.4 µs | 4.5-8 µs | 111 → 0.6-1.1 ms |
| Euler number | 1.5 µs | 0.5 µs | 14 → 3.5 ms |
| Radii (distance transform) | 9.2 µs | ~7 µs | 102 → 33 ms |

In every export they made writing 3.8M objects 180 s instead of 54 s,
and `bench_pipeline` 11-12 s instead of 5.7 s (its objects' boxes are
large). Now only Feret is computed at export (it was the bounding box's
diagonal and the ellipse's minor axis - wrong); convex area, Euler number
and radii are the step "Measure Object Shape":

| Benchmark | base | new (spread + Feret) |
|---|---|---|
| `bench_pipeline` 200 × 2048², 8 threads (3 runs) | 5.58 / 5.80 / 6.96 s, 1.02-1.15 GB | 6.46 / 6.60 / 6.95 s, 1.09-1.19 GB |
| `bench_export --object-size 24`, 3.8M objects (2 runs) | 53.8 / 54.3 s, 2.53-2.57 GB | 67.7 / 67.9 s, 3.22-3.24 GB |

### Measure Texture (2026-10-24)

`bench_measure_texture` (core, ignored test, release): a textured 16-bit
image in 4 tiles, a 21 × 21 object every 30 px, scale 3, the 4 directions
(the machine was busy: load ~14).

| Image | Gray levels | Image only | Image + objects | Peak RSS (test process, incl. the test image) |
|---|---|---|---|---|
| 2048², 4,624 objects | 256 | 25 ms | 55-77 ms | 74 MB |
| 8192², 74,529 objects | 256 | 366 ms | 823 ms | 603 MB |
| 8192², 74,529 objects | 8 | 382 ms | 506 ms | 603 MB |

~6 µs per 441 px object at 256 gray levels (~2 µs at 8). The counts are
kept per entry counted, not as dense 256 × 256 matrices summed in full;
the image's tiles are counted in parallel (1 byte per pixel per tile in
flight). Most of the 603 MB is the test's own image (256 MB of f32 plus
its copy while the tiles are built).

### Measure Image / Object split: texture and colocalization (2026-10-25)

Measure Texture and Measure Colocalization became Measure Image Texture
+ Measure Object Texture and Measure Image Colocalization + Measure
Object Colocalization (one target per command). `bench_measure_texture`
/ `bench_measure_colocalization` (release, 2048², 4,624 / 2,601
objects), the step before vs. the two new ones, alternated, 2 runs each
(the machine was busy: load ~14-19):

| Benchmark | before (one step, image + objects) | after: image | after: objects | Peak RSS before → after |
|---|---|---|---|---|
| Texture, 256 gray levels | 48.8 / 54.9 ms | 24.9 / 25.4 ms | 27.5 / 28.2 ms | 69-72 → 62-63 MB |
| Colocalization, Costes off | 31.7 / 38.2 ms | 17.1 / 20.4 ms | 13.2 / 15.1 ms | 88-89 MB |
| Colocalization, Costes Faster | 204 / 237 ms | 186 / 205 ms | 185 / 191 ms | 88-89 MB |

The same work, split - except Costes: the objects' Costes values use the
whole image's Costes thresholds, so Measure Object Colocalization
searches for them itself. Both commands with Costes on take ~1.8× the
step before; either alone about as long as it did.

### Intensities in gray values only - no `_normalized` lists (2026-10-24)

`intensity_{sum,mean,min,max}_normalized` dropped (nothing read them; 0..1
= gray / (2^image_bit_depth - 1)); the spread's lists are in the same
column group. `bench_export --object-size 24` (3.8M objects × 6
channels, with spread), alternated, 2 runs each (the machine was busy:
load ~11, so both are slower than in the section above):

| | before | after |
|---|---|---|
| Time | 72.8 / 75.6 s | 66.8 / 67.9 s (-8 %) |
| Peak RSS | 3.16-3.18 GB | 2.57-2.64 GB |
| File after checkpoint | 2425 MB | 1802-1805 MB (-26 %) |

## Reproducible runs and the whole slide's whole-image phase (2026-10-24)

The performance-check project (`tests/performance-check`, its own repo:
81 × 2048² `.vsi`, and one 5-channel whole slide in 21 tiles), run through
`evanalyzer cli analyze` + CSV export, objects compared row by row without
their ids (`cmp.py`-style: rows only in one run).

**Same input, same objects.** Ties were broken by `ObjectId` - UUID v7,
random below the millisecond - so each run picked differently:

| Run vs run | before | after |
|---|---|---|
| 81 images (Coloc "only the best partner") | 9-15 of 298,262 objects differ | 0 |
| Whole slide (Voronoi cells) | 1,657-1,711 of 99,473 differ | 0 |

Coloc, Voronoi and Relate now break ties by position
(`Object::position_cmp`: the first pixel in reading order - how
scipy/scikit-image number labels, so CellProfiler's "lower label" ties
fall the same way).

**Whole slide 131 s → 76 s.** With `--log-level
info,evanalyzer_core::algos=debug,evanalyzer_core::job::job_executor=debug`
(new: a line per step and per phase): 21 tiles 58-60 s (parallel), then
single-threaded Tile Merge 50 s and Voronoi 19 s. Tile Merge measured its
258 merged objects (188M px) one by one, each fetching its tiles from the
image cache - 1,821 loads of 64 MB from the spill files (Voronoi 568).
Now `Object::measure_intensities_of`: tile by tile, each channel tile
fetched once, objects in parallel (an object over several tiles keeps one
accumulator per channel until its last tile; from 65,536 values on gray
values are counted per level, 256 KB per channel however big). Also fixed:
the histogram path for median/quartiles expected values 0..1 - with raw
gray values it never ran (selection instead; same numbers, slower).

| Whole slide (old / new build alternated) | before | after |
|---|---|---|
| Wall | 139 / 154 / 118 / 135 s | 78 / 75 s |
| Peak RSS | 9.1-9.2 GB | 7.8-8.3 GB |
| Cores used (avg) | 6.3-7.5 | 11.5-12.0 |
| Tile Merge / Voronoi | 50 / 19 s | 7.0 / 6.5 s |
| Disk loads after the tiles | 2,389 | 210 |
| 81 images | 13.0-14.7 s, 3.0-3.1 GB | 13.6-13.7 s, 3.0-3.1 GB |

The exported values are the same as before (0 rows differ at the CSV's
precision). Left: the tiles' 58 s - the steps add up to ~15 s per tile
(Median Subtract 4.8 s per call), the rest is reading the slide (not
measured yet).

### Whole slide's tiles: reading and Median Subtract (2026-10-24)

Per tile (new debug line "tile (x, y): read … s, all … s"): a full 4096²
tile takes ~55 s with 21 tiles at once, 35-41 s of it reading. The 5-channel
series is 5 z-planes × 5 channels of JPEG 2000 tiles (512², 25,650 at full
resolution, max projection over z): ~1,600 decoded per 4096² tile, ~8 ms
each on one core (the image reader's JPEG 2000 decoder) - 13-14 s per tile
alone, 35-41 s when 21 tiles share this laptop CPU (Core Ultra 9 185H: 6 P +
10 E cores). Reading is the image reader's part (not changed here).

Median Subtract was the biggest step: 174-183 s CPU per run (42 calls,
4.8 s per 4096² tile, radius 3: 37 values ranked per pixel). Now a sliding
histogram (Huang) for gray values - raw or scaled to 0..1 (the pipeline's
images are scaled; 8-bit too) - when each level holds one value; bitmaps of
the used levels let the median jump; the same values bit for bit (checked
against ranking every window, NaN/ties/RGB/-0.0 fallback). Rows in parallel.

| | before | after |
|---|---|---|
| Median Subtract, whole slide (CPU, 42 calls) | 174-183 s | 33 s |
| 4096² random 200..3200, one P-core | 3.9-4.4 s | 2.8-3.0 s |
| Whole slide: 21 tiles / wall | 58-63 s / 76-78 s | 50 s / 67-69 s |
| 81 images | 13.6-13.7 s | 14.4 s (no median; machine busier) |

Exported objects: 0 rows differ from before, whole slide and 81 images.
(The machine had load 4-9 from outside during these runs.)

## One shared image reader (2026-10-25)

The image reader (scopeio) is thread-safe: one reader per image now serves
every tile of a pipeline run (before: a fresh reader per tile) and the viewer
(before: a pool of up to 8 readers, one per channel). Opening takes
0.2-1.2 ms (`.vsi`, `.nd2`, OME-TIFF in `tests/`), so the per-tile reopen
cost ~1 ms - the change is mostly simpler code. Old / new builds alternated,
10 s apart:

| | before | after |
|---|---|---|
| Pipeline, 6 images 12288² (9 tiles each), 8 threads | 3.87 / 3.94 / 4.23 s | 4.03 / 4.05 / 4.12 s |
| Its peak RSS | 3.9-4.6 GB | 4.5-4.6 GB |
| Viewer read, 3-channel ND2 2424², max of 23 z (3 readers / 1) | 610-760 ms | 660-940 ms |
| Its peak RSS | 285-398 MB | 375-386 MB |
| Opening for the viewer | 2.2-2.7 ms | 0.8-1.0 ms |

Same objects (112,941, same area sum). Within noise, no speed or RAM change.

## scopeio 0.0.0-alpha.2 and where the time goes (2026-10-25)

scopeio now normalizes to f32 in the same pass as the read
(`F32SignificantBits`, signed data `F32NormalizedShifted` like ImageJ), so the
native buffer and EVAnalyzer's own conversion pass are gone; the extension list
comes from scopeio's `FormatInfo`. Performance-check project (81 × 2048² `.vsi`;
the whole slide with its 5-channel series, now series 0), old / new build
alternated, 10 s apart:

| | before | after |
|---|---|---|
| 81 images: wall | 13.0 / 14.9 / 15.0 s | 13.1 / 13.9 / 14.1 s |
| 81 images: CPU / peak RSS | 230-234 s / 3.18-3.28 GB | 229-239 s / 3.15-3.36 GB |
| Whole slide: wall | 54.6 / 54.8 s | 54.1 / 58.9 s |
| Whole slide: CPU / peak RSS | 693-712 s / 8.25-8.29 GB | 699-715 s / 7.41-7.91 GB |

Same objects before and after (298,262 and 99,441, compared row by row without
ids). The whole slide had 99,473 objects with bioformats-rs (2026-10-24): 32
differ since the reader switch, not this update.

Against bioformats-rs (commit 2cf743ca, the last build before the switch),
same project, old / new alternated:

| | bioformats-rs | scopeio alpha.2 |
|---|---|---|
| 81 images: wall | 12.7 / 12.8 / 13.7 s | 12.4 / 12.5 / 12.5 s |
| 81 images: CPU / peak RSS | 217-225 s / 3.01-3.26 GB | 223-227 s / 3.30-3.33 GB |
| Whole slide: wall | 62.0 / 62.9 s | 55.2 / 55.7 s |
| Whole slide: CPU / peak RSS | 802-817 s / 7.50-7.77 GB | 693-697 s / 7.56-7.96 GB |

81 images: the same objects and intensities; physical sizes (nm) differ in the
7th digit (pixel size now in nm from the reader, before µm × 1000 in f32).
Whole slide: 99,473 → 99,441 objects.

Reading split RGB with one decode per tile (`ChannelSelect::Samples`) was tried
and dropped: on the uncompressed RGB fixture (4096 × 3000) the same time
(127-188 / 146-152 ms) but 157 → 286 MB peak, because the planar buffer has to
be copied into one image per channel.

Where the time goes (debug log, CPU seconds summed over tiles):

| | 81 images | whole slide |
|---|---|---|
| Reading (decoding) | 5.5 s | 380 s of 533 s in the tiles (JPEG 2000) |
| Rolling Ball (sliding paraboloid) | 210 s of 242 s | 68 s |
| Median Subtract | - | 29 s |
| Single-threaded after the tiles | - | Tile Merge 5.6 s, Voronoi 6.3 s, export 1.7 s |

Sliding paraboloid, 2048², radius 4, pre-smooth, one idle core: 570 ms - 3×3
max 69 ms and 3×3 mean 61 ms before the slide, x passes 49 ms each, y 78 ms,
diagonal half-passes 30-36 ms.

## Rolling Ball pre-filters (2026-10-25)

The sliding paraboloid's two 3×3 pre-filters (maximum and mean) worked
column by column; now row by row, the maximum's shift summed in the original
order, so the output is the same to the last bit (tested against the old code,
end to end). 2048² image, one core: 3×3 mean 38-58 → 7 ms, 3×3 max 38-61 →
18-25 ms, whole background 385-399 → 308-342 ms. Copying the columns into
lines for the parabola pass brought nothing and was dropped. Performance-check
project, old / new alternated:

| | before | after |
|---|---|---|
| 81 images: wall | 12.9 / 12.9 / 13.9 s | 10.7 / 11.1 / 11.9 s |
| 81 images: CPU / peak RSS | 227-235 s / 3.21-3.42 GB | 190-195 s / 3.17-3.40 GB |
| Whole slide: wall / CPU | 52.5 / 53.5 s, 687-706 s | 53.0 / 55.3 s, 694-702 s |

Identical objects (298,262 and 99,441), every column except the ids.

## 3D-ready results: z columns and the schema version (2026-10-25)

Phase 1 of 3D support: the `objects` table got its z columns (`ndim`,
`bbox_z*`, `centroid_z_*`, `bbox_center_z_*`, `volume_*`,
`surface_area_nm2`, `touches_z_edge` - for a plane's objects zmin = zmax =
its plane, the volume columns NULL), the readers filter planes by the z
extent, `run.schema_version` records the format. `bench_pipeline` 50 ×
2048², 8 threads, `--classify 2`, 52,103 objects; base = HEAD before,
alternated, 10 s pauses, 22 cores:

| | base | 3D-ready |
|---|---|---|
| Pipeline time (2 runs each) | 2.08 / 2.05 s | 1.95 / 2.01 s |
| Peak RAM | 885 / 935 MB | 860 / 963 MB |
| Results file | 26.2 MB | 26.8 MB (+~10 bytes per object) |

- No measurable cost: time and RAM within the run-to-run spread.
- **Same results**: all 60 earlier `objects` columns compared row by row
  (without the random ids; class lists sorted - their order varies between
  two runs of the same build too): no difference. `measurements` and
  `images` the same. Only `pixel_size_z_nm` changed on purpose: an unknown
  z spacing is NULL now (was a number).

## 3D viewer: volume objects on their plane, orthogonal views (2026-10-25)

**2D unchanged.** `bench_viewport_whole_slide` (generated 60000 × 40000
slide, 1920 × 1080, 22 cores, default caches), base = HEAD without these
changes, 20 runs alternated (ABBA, BAAB, ABBA ×3), 6-10 s pauses:

| | base | new |
|---|---|---|
| Total of the 20 steps (open, zoom, pan away and back) | mean 435 ms, median 432 ms (422-455) | mean 438 ms, median 438 ms (421-455) |
| Process peak | 261-275 MB | 260-270 MB |

The difference (0.6 %) is within the spread between runs (one round each
way had the other build ahead). On the 2D path only a flag check per sharp
render was added (the orthogonal views off); a plane's objects are drawn as
before (`mask_on_plane` hands back the whole mask).

**Orthogonal views** (real app, Fly Brain: 256 × 256 × 57 planes, RGB as
3 channels, zoom 308 %): moving the crosshair reads both views' lines on all
57 planes in parallel in **7-8 ms**; a new display range or colour only
renders again: **0.2-1 ms**. Kept: **66 KB** (the two strips, u8). Nothing
runs or is kept while the views are off.

## 3D view: maximum intensity projection, turned freely (2026-10-25)

`editor/viewport_volume.rs`: the stack read once, reduced to at most
256 × 256 × 256 (pyramid level + every n-th pixel / plane), kept u8/u16;
one ray per pixel (nearest voxel, a step per voxel), smaller renders while
turning. Nothing runs or is kept while the view is off.

| | 22 threads | 2 threads |
|---|---|---|
| 256³ volume (worst case), turning: 384² | 11 ms | 36 ms |
| 256³ volume, at rest: 1024² | 53 ms | 244 ms |
| Fly Brain 256 × 256 × 57, 3 channels, turning: 384 × 212 (real app) | 3.5-4.5 ms | - |
| Fly Brain, at rest: 1024 × 566 (real app) | 24 ms | - |

(`cargo test --release -p evanalyzer_gui bench_volume -- --ignored
--nocapture`, one channel; the Fly Brain from the app's debug log.) Kept:
the volume, 3.7 MB per 8-bit channel for the Fly Brain (11.2 MB), at most
16.8 MB per 8-bit / 33.6 MB per 16-bit channel; the renders are a few MB.

## Pixel classifier: class and certainty in one pass (2026-10-27)

The random forest's certainty ("Minimum certainty", later the prediction
overlay) ran smartcore's `predict` and then every tree again on the whole
tile, holding every tree's votes for every pixel. Now `predict_with_share`
runs each tree once on chunks of 4096 rows, counts the votes (the class is
exactly smartcore's - tested, ties included) and the chunks run in parallel;
plain predictions take the same path. `bench_predict_with_certainty`
(core, release): one 512² tile, 20 features, 50 trees, 3 classes, forest
trained on 5000 samples; median of 3, peak RSS of the test process above
its start (the pixel rows themselves ~27 MB).

| | before | 1 thread | 4 threads | 22 threads |
|---|---|---|---|---|
| Class + certainty | 1.58-1.60 s, +141 MB | 0.54 s, +62 MB | 0.16 s, +68 MB | 0.05-0.08 s, +102-104 MB |
| Class only (smartcore `predict`, before) | 1.05 s | | | |

Same classes everywhere; one thread is 3x faster than before with
certainty and 2x faster than smartcore's class-only `predict` (the chunks
fit the CPU cache). In an analysis the tiles already run in parallel, so
the per-tile thread gain there is smaller.

## Prediction overlay: drawing it (2026-10-27)

`bench_draw_prediction` (gui, release, one thread): the object layer of a
full-HD viewport with its 64 px margin (2048 × 1208) covered by 512²
prediction tiles of 3 classes, blended in the class colours; median of 5.

| Zoom | Time |
|---|---|
| 1 | 21.7 ms (20.1-24.3) |
| 4 | 19.7 ms |
| 0.25 (the tiles cover a quarter of the screen) | 4.0 ms |

Drawn with the objects (after a change, not per frame - a pan moves the
layer). Memory: 2 bytes per pixel of every preview tile (class +
probability), 512 KB per 512² tile, kept until the next preview.

## Undo history on a large project (2026-10-27)

Every undo step stored a full copy of the project's settings, including
every image entry and every hand-drawn object. Now the image list
(`ImageList`) shares the map and its entries between copies until an edit
changes them. `bench_undo_snapshots` (gui, release): 100,000 images (one
series, 4 named channels), 2,000 hand-drawn objects (40×40 masks); 3 runs
each.

| | before | after |
|---|---|---|
| One snapshot | 32-34 ms, ~240 MB | 0.0 ms, ~0 |
| 100 edits (each an undo step) | 10.9-11.4 s, +23,897 MB | <0.01 s, +0-1 MB |
| 100 edits of one image's objects (as drawing) | as above | 0.62-0.81 s, +960 MB |

An edit of an image still copies the map's pointers (~9.6 MB at 100,000
images) per undo step. That is bounded by the undo history's RAM budget
(Settings › Viewport › Undo history: Auto or MB; at least 10 steps, at most
100). Auto: 10 % of the RAM left after a full analysis on every core but
one, the viewport caches and 512 MB - 8 GB / 4 cores: 510 MB, 16 GB / 22
cores: 375 MB. Same benchmark, 100 edits of one image's objects:

| Budget | Steps kept | Time | RSS |
|---|---|---|---|
| 256 MB | 28 (~250 MB estimated) | 0.71-0.79 s | +288 MB |
| 2 GB | 100 (~917 MB estimated) | 0.79-0.80 s | +960 MB |

## Results views: queries off the UI thread (2026-10-27)

The list, charts, plate, well and image heatmap queried the database on the
UI thread - the window froze for every filter tick, page or chart change.
Now they run on the database thread; a refresh replaced by a newer one
before it starts is skipped (quick clicks query once; page clicks all run,
in order); "Loading" shows only after 400 ms and then for at least 400 ms.
The image selection uses sets, and all images ticked is no image filter.

`bench_results_actions` (gui, release): each action through its Slint
callback as a click, on a copy of the 1.7 GB results file (1,776 images);
UI blocked = the callback, shown after = the database thread idle and the UI
queue drained. Median of 3 per run; three runs each, alternating (one per
build, 10 s apart). RSS after the action.

| Action | UI blocked before | after | Shown after before | after | RSS before | after |
|---|---|---|---|---|---|---|
| t changed | 25-31 ms | 0.0 ms | 26-31 ms | 28-30 ms | 215-219 MB | 213-221 MB |
| class off + on | 50-56 ms | 0.0-0.1 ms | 51-57 ms | 25-31 ms | 228-236 MB | 226-228 MB |
| group by images + back | 98-101 ms | 0.1 ms | 99-101 ms | 26-30 ms | 350-353 MB | 232-234 MB |
| next page | 25-29 ms | 0.0-0.1 ms | 25-29 ms | 23-34 ms | | |
| previous page | 27-32 ms | 0.0-0.1 ms | 27-32 ms | 29-32 ms | | |
| all images + none | 51-63 ms | 0.0-0.1 ms | 52-64 ms | 24-27 ms | | |
| chart: scatter + histogram | 32-35 ms | 0.1 ms | 32-35 ms | 21-23 ms | 381-384 MB | 246-248 MB |
| plate: class off + on | 8 ms | 0.0-0.1 ms | 8 ms | 9-10 ms | | |
| 10 × next page (quick) | 270-315 ms | 0.0 ms | 273-316 ms | 269-299 ms | 392-394 MB | 266-270 MB |
| 100k images: select all | 15-17 ms | 14-21 ms | 19-21 ms | 18-23 ms | | |
| 100k images: a keystroke in the search | 7-8 ms | 7 ms | | | | |
| 20k images all ticked: clear the search | 8,261-8,597 ms | 2.9-3.5 ms | | 4.0-4.7 ms | | |

The UI thread is free during every query now. Two-step actions (off + on,
there + back) query once instead of twice, so they show sooner and the
process stays ~100 MB lower (the skipped "group by images" query is the
biggest). Quick page clicks still read every page (each starts where the
one before ended). "Select all" of 100,000 images still builds the
selector's rows on the UI thread (14-21 ms).

## Prediction overlay: its cost in the step (2026-10-27)

`bench_prediction_overlay_in_the_step` (core, release): the AI Pixel
Classifier step on one 512² tile, the panel's "Recommended" features (10),
a forest of 50 trees (depth 20, 3 classes); 5 runs per case, the cases
alternating, peak RSS above the start.

| Threads | Overlay off | Overlay on | Extra RAM |
|---|---|---|---|
| 1 | 0.243-0.279 s | 0.243-0.245 s | ~0-2 MB |
| 4 | 0.181-0.184 s | 0.180-0.217 s | ~1-3 MB |

No measurable time: a forest's plain prediction already counts the votes
the certainty comes from. The overlay adds a copy of 2 bytes per pixel
(512 KB per 512² tile), kept by the editor until the next preview, and
drawing it (~20 ms full HD, "Prediction overlay: drawing it").

## Trained models in a pipeline run (2026-10-27)

A random forest or MLP from the AI training panel made a run's RAM jump by
GBs. Four causes, fixed one by one:

1. The forest kept smartcore's out-of-bag samples (per tree, which samples
   it used - on by default, read by nothing): 57 MB of JSON for 200,000
   samples. Now never kept; old models load without them, the panel's
   checkbox is gone.
2. The certainty read the trees by turning the whole forest into a
   `serde_json::Value` (every stored bool a ~32-byte value): a ~600 MB peak
   per model copy. Now the forest keeps the trees themselves.
3. Every worker thread loaded and kept its own copy of the model. Now one
   copy per run, shared; dropped when the last running job ends.
4. The MLP predicted with the training backend (`Autodiff`, which keeps
   every layer's output) on the whole tile at once: ~230 MB per 512² tile
   and thread. Now the plain backend in blocks of 4096 rows, in parallel
   (identical results - tested).

`bench_trained_model_in_a_run` (core, release): the model saved to disk,
then 8 worker threads load it through the cache and predict 16 tiles of
512² with certainty (20 features, 3 classes). Forest: 50 trees, depth 20,
200,000 samples, out-of-bag on (the old default); MLP: 64, 32. Three runs
each, alternating; peak RSS of the test process above its start.

| | Model file | 16 tiles, 8 threads | Peak RAM |
|---|---|---|---|
| Forest, before | 57.2 MB | 1.87-1.89 s | +5,881 MB |
| Forest, after 1 + 2 | 6.0 MB | 1.33-1.35 s | +78-79 MB |
| Forest, after 3 | 6.0 MB | 1.28-1.31 s | +42-56 MB |
| MLP, before | 14 KB | 0.72-0.74 s | +3,838-3,930 MB |
| MLP, after 3 | 14 KB | 0.73-0.76 s | +3,805-4,009 MB |
| MLP, after 4 | 14 KB | 0.22-0.25 s | +41-52 MB |

With 22 threads (a typical analysis) the "before" numbers grow with the
threads; the "after" ones hardly. Still open: freed memory isn't handed
back to the system after a run (`malloc_trim`), and the AI plugin keeps
every deep-learning model loaded until the app ends (TODO).

## Whole slide: the cache budget in the tile merge - baseline (2026-10-28)

`bench_whole_slide` (app example, release): `tests/haut` (9343 × 27143,
5 channels, 5 z, series 0) through the same path as `cli analyze` - load
channel 0 with a max projection, Gaussian blur, Otsu, objects, Voronoi cells
(max radius 50 px). Peak RSS of the process, the spill folder's peak size
(TMPDIR), 10 s apart. 212,413 objects every run.

| Threads | Wall | Peak RSS | Spill peak |
|---|---|---|---|
| 21 | 26.3 / 27.2 / 33.9 s | 7.38-7.56 GB | 6.09 GB |
| 4 | 50.1 / 54.9 s | 7.42-7.44 GB | 0 |
| 4, only 6.0 GB available | 54.8 s | 6.07 GB, then the kernel's OOM killer | 6.09 GB |

Over time (`BENCH_TRACE=1`, 21 threads): in the tile phase RSS climbs to
~7.1 GB with nothing spilled - every merge accumulator stays under its own
cap (available RAM / workers), so all channel tiles stay in RAM (5 channels
× 253 MPx × f32 = 5.1 GB). Only the final merge puts them into one
accumulator: 6.1 GB spilled in ~3 s, RSS down to 3.2 GB. The peak grows
with the slide, not with the budget.

Low RAM: another process held memory until 6.0 GB were available. The run
(4 threads) went to 6.07 GB in the tile phase and the kernel killed the
largest other process (the memory holder) - on an 8 GB PC it would have
been EVAnalyzer. Spilling started only at the final merge (t ≈ 31 s).

## Whole slide: one cache budget for the merged tiles - (a) vs (b) (2026-10-28)

Both variants give the merged channel tiles of a tiled image one cap:
available RAM minus every worker's full tile estimate
(`recommended_merged_cache_bytes`).

- (a) Tiles run in parallel, each finished tile is merged into one cache,
  one at a time (instead of `try_reduce`, whose partial results each had
  the full per-worker cap).
- (b) The channel tiles go to one store shared by all tile caches
  (`ImageCache::share_channels`, each copy sees only its own keys); the
  merge stays a `try_reduce`.

`bench_whole_slide` on `tests/haut` as above, today / (a) / (b) alternated,
10 s apart. Same 212,413 objects and area in every run.

| | today | (a) | (b) |
|---|---|---|---|
| 21 threads: wall | 22.9 / 24.0 s | 18.6 / 20.1 s | 18.3 / 19.9 s |
| 21 threads: CPU (user + sys) | 225-238 s | 218-222 s | 220 s |
| 21 threads: peak RSS / spill | 7.50-7.66 GB / 6.09 GB | 7.56-7.57 GB / 0 | 7.62-7.87 GB / 0 |
| 4 threads: wall | 42.1 / 42.4 s | 40.3 / 46.4 s | 43.3 / 44.3 s |
| 4 threads: peak RSS | 7.35-7.49 GB | 7.26-7.31 GB | 7.36-7.40 GB |
| 4 threads, ~6 GB available: peak RSS | 5.86 / 6.07 / 6.28 GB | 5.27 / 5.42 / 5.43 GB | 4.24 / 5.51 / 5.55 GB |
| 4 threads, ~6 GB available: wall / CPU | 49-51 s / 156-160 s | 50-54 s / 156-162 s | 52-56 s / 156-158 s |
| 4 threads, ~4 GB available: peak RSS | 5.44 / 5.49 GB | 3.47 / 3.57 GB | 3.17 / 3.26 GB |
| 4 threads, ~4 GB available: wall / CPU | 47.8 / 48.9 s, 156 s | 50.3 / 51.7 s, 157-159 s | 51.9 / 57.5 s, 156 s |

With plenty of RAM today's run spilled 6 GB at 21 threads (one accumulator
over its per-worker cap at the end); both variants keep it in RAM - 15-20 %
faster. With little RAM today's peak doesn't follow the RAM at all (5.4 GB
with 4 GB available - into swap); both variants stay under it, spilling
while the tiles run. (b) is ~0.3 GB lower (the running tiles' channels count
toward the one cap) but a little slower under pressure (every channel read
and every spill write goes through the one shared lock). Same CPU.
"Available" is MemAvailable after another process held the rest; the
container has swap, so the numbers above it are noisy.

## Whole slide: one unnamed spill file (2026-10-28)

The image cache spilled every evicted image into its own named file in a
temp folder, deleted only when the cache was dropped normally - a killed
process (OOM killer, End task, power cut) left them. Now one unnamed file
per cache (`tempfile::tempfile`; Linux: unlinked, Windows: delete on close),
images at offsets with positional reads/writes, freed ranges reused - the OS
deletes it however the process ends, and it is one handle per cache.

`bench_whole_slide` on `tests/haut`, 4 threads, ~4 GB available (another
process holds the rest), named / unnamed alternated, 10-15 s apart. Spill
6.09 GB in every run (the benchmark counts unnamed files through
`/proc/self/fd`), same objects.

| | named files (before) | one unnamed file |
|---|---|---|
| Wall | 58.1 / 53.8 / 54.2 / 53.8 / 54.3 / 56.2 s (mean 55.1) | 51.7 / 58.8 / 58.1 / 54.8 / 55.0 / 50.8 s (mean 54.9) |
| CPU (user + sys) | 168-171 s | 166-172 s |
| Peak RSS | 3.38-3.77 GB | 3.36-3.62 GB |
| Left after `kill -9` mid-spill | 1.2 GB in 27 files | nothing |

A first round (load average 11-12 from other work) was left out: 81.9 /
69.1 s.

Parallel writes into one file: the OS serialises them (one inode lock).
Micro-benchmark, 64 MB writes into the page cache (overlay fs), 8 threads:
one file per write 16-20 GB/s, one shared file 4.8-5.1 GB/s, 2 / 4 / 8
shared files 9.2 / 13.2 / 17.7 GB/s; reads the same (~25 GB/s). It doesn't
show in the run: a cache's spills already happen one at a time, under its
lock (TODO: once they leave the lock, a few files per cache).

Temp disk space - for the system requirements: the spill is only used when
RAM is short; worst case per z/t plane width × height × channels × 4 bytes
(+ 4 bytes per pixel for each channel variant a Load Image Channel step
reads), independent of the file size - `tests/haut` 9343 × 27143 × 5
channels: 5.1 GB (6.1 GB measured), an RGB slide 60000 × 40000: ~29 GB.

## Exports of a 4,000-image batch (2026-10-28)

Synthetic results like today's largest batch: core `bench_export
--images 4000 --objects-per-image 1000 --object-size 12` (4M objects, 1.8 GB
file). `bench_results_export` (app example): every image, columns Count,
Area, Intensity avg (channel 0), Circularity, aggregations Avg + Median; one
export per process.

| Export | Wall | Peak RSS | Output |
|---|---|---|---|
| Grouped by image, CSV | 1.0 s | 654 MB | 6 MB |
| Grouped by image, XLSX | 1.8 s | 726 MB | 5 MB |
| List of all objects, CSV | 17.5 s | 1,124 MB | 100 MB |
| List of all objects, XLSX | refused after 7.1 s ("more than an XLSX sheet holds: export it as CSV, or one file per image") | 617 MB | - |

The audit's export items (2026-10-27: all-images list "minutes per page",
grouped export "4+ GB") were estimated for 100k images - at 4k images
neither shows.

## Measure Object Colocalization: one object at a time (2026-10-28)

The step collected every object's (A, B) pixel pairs before computing
anything (8 bytes per object pixel). Now two passes, one object's pixels
at a time per thread: pass 1 computes each object's values and collects the
different values for the RWC ranks (which rank over all objects' pixels),
pass 2 reads the pixels of the objects with pixels above both thresholds
again for RWC. Objects are processed tile by tile (in parallel within a
tile): a first version spread the threads over the slide, and with the
channel tiles spilled the cache reloaded tiles again and again (low RAM:
72-75 → 89-106 s, system CPU 17 → 73-102 s).

`bench_whole_slide --coloc 1` on `tests/haut` (Measure Object
Colocalization of the Voronoi cells, channels 0/1, 15 %, Costes "Faster"),
before / after alternated, 10-15 s apart. The hash over every measurement
value (`bit_xor(hash(key, value))`) is the same in every run - the values
are bit-identical.

| | before | after |
|---|---|---|
| Cells within 50 px, 21 threads: wall | 28.7 / 30.0 s | 27.7 / 28.6 s |
| CPU (user + sys) | 290-291 s | 299 s |
| Peak RSS (tile phase) | 7.76-7.84 GB | 7.74-7.81 GB |
| Cells covering the slide (no radius limit, 276M object pixels), 21 threads: wall | 62.0 / 64.0 s | 56.3 / 57.9 s |
| CPU | 612-613 s | 625-626 s |
| Peak RSS | 11.03-11.04 GB | **8.04-8.22 GB** |
| Cells within 50 px, 4 threads, ~4 GB available: wall | 73.6 / 70.0 s | 72.2 / 70.0 s |
| CPU | 211-213 s | 225-226 s |
| Peak RSS | 3.58-3.77 GB | 3.52-3.60 GB |

CPU +2-6 %: the pixels are read twice (pass 2). Wall is shorter with RAM to
spare (the pixels are now read in parallel).

## Results files closed when unused, DuckDB's memory in the budget (2026-10-28)

Every results file opened in a session kept its DuckDB instance, buffer
pool and file handle until the app ended. Now the connection cache counts
each file's users and closes it with the last one; `finish_run`
checkpoints.

`bench_results_sessions` (app example): four copies of the 4M-object file
(`bench_export --images 4000 --objects-per-image 1000`) opened one after
another, each read (grouped-by-image export) and closed; old / new
alternated.

| | before | after |
|---|---|---|
| RSS after closing file 1 / 2 / 3 / 4 | 276 / 520 / 763 / 1,009 MB | 47-55 MB, flat |
| Open file handles | 5 → 8 | 4 |
| Peak RSS | 1,286-1,294 MB | 572-578 MB |
| Reopening the same file (open + read) | 0.7 s | 0.7 s |

DuckDB itself during a whole-slide run (`bench_whole_slide --coloc 1`,
`duckdb_memory()` sampled): 1.3-1.6 GB, limit 8 GB here; the WAL is 0 MB at
the end (large appends go straight into the file). The merged cache now
leaves it its memory - at most a quarter of the free RAM, never below the
tiles in work. Reserving the whole limit (from the total RAM: 8 GB with 4 GB
free) starved the cache: 73 → 307-326 s, system CPU 32 → 800-839 s.

| `tests/haut` + coloc | before | after |
|---|---|---|
| 21 threads: wall | 28.2 / 29.3 s | 26.9 / 27.6 s |
| 21 threads: peak RSS | 7.61-7.63 GB | 7.57-7.59 GB |
| 4 threads, ~4 GB free: wall | 72.8 / 72.9 / 74.7 / 99.0 s (once over the RAM) | 79.0 / 79.0 s |
| 4 threads, ~3 GB free: wall | 130.2 / 198.9 s | 129.4 / 334.6 s |

At ~3 GB free both are erratic: four threads leave the merged cache ~0.6 GB
either way and it reloads tiles from disk (the thread count, not the
reservation - TODO, RAM rework step 2).

## RAM rework step 2: threads that keep the merged cache, RAM per plane, containers (2026-10-28)

The automatic thread count only asked whether each worker's tile fits the
free RAM; on one tiled image every worker more also took a tile's worth from
the merged cache. With little RAM free the cache got too small and reloaded
tiles from disk again and again (a cliff, not a slope). Now, for one image of
several tiles, the most threads at which the merged cache still holds
`MERGED_CACHE_MIN_TILES` = 2 tiles of every channel
(`memory::analysis::tiled_image_parallelism`, through
`JobExecutor::recommended_parallelism`; a thread count set by hand is kept).
Also: the merged cache's cap measured again at every plane (after
`malloc_trim`, so what the planes before freed counts as free), and a
container's memory limit (cgroup) or the user's RAM limit (`--max-ram`; then `EVANALYZER_RAM_LIMIT_MB`) caps the RAM
EVAnalyzer plans with.

Where the threshold comes from - `tests/haut` + coloc, ~2.9 GB free, threads
set by hand (the merged cache with them):

| Threads | Merged cache | Wall | CPU (user + sys) |
|---|---|---|---|
| 4 | ~0.4 GB (~1 tile) | 307.2 s (the kernel killed the memory holder) | 206 + 763 s |
| 3 | ~1.0 GB (~2.7 tiles) | **88.6 s** | 196 + 32 s |
| 2 | | 120.3 s | 186 + 28 s |
| 1 | | 190.4 s | 171 + 20 s |

`bench_whole_slide --coloc 1` with the thread count chosen automatically
(as the app does), before / after alternated:

| | before | after |
|---|---|---|
| ~3 GB free: threads / wall | 4 / 225.5, 278.7 s | 3 / **95.1, 85.4 s** |
| ~3 GB free: CPU | 199 + 511, 193 + 732 s | 195 + 32, 185 + 31 s |
| ~3 GB free: peak RSS | 2.91-3.03 GB | 2.74-2.76 GB |
| ~4 GB free: threads / wall | 6 / 270.8, 250.6 s | 5 / **69.1, 70.2 s** |
| ~4 GB free: CPU | 199 + 992, 202 + 897 s | 192 + 59, 193 + 60 s |
| ~4 GB free: peak RSS | 4.31-4.41 GB | 2.97-3.22 GB |
| plenty of RAM: threads / wall | 21 / 27.2, 27.8 s | 21 / 26.9, 27.9 s |
| plenty of RAM: peak RSS | 7.62-7.64 GB | 7.57-7.68 GB |

With ~4 GB free the app picked 6 threads before - 3.6-3.9 × slower than
with the 5 it picks now; nothing changes with RAM to spare.

## RAM rework step 3: one DuckDB limit for all open results files (2026-10-28)

Each open results file got DuckDB's whole limit (a quarter of the RAM,
1-8 GB) - the results window and a running analysis twice. Now one limit for
all of them together, shared out when a file opens or closes
(`results_memory_limit_per_file_mb`, at least 512 MB each).

`bench_results_sessions --together` (app example): copies of the 4M-object
file open at once, each read in full (the list as CSV), on a simulated 8 GB
computer (`--max-ram 8192`, then `EVANALYZER_RAM_LIMIT_MB=8192`: DuckDB 2 GB in all); before = the
same build with every file getting the whole limit, alternated.

| | before | after |
|---|---|---|
| 2 files: DuckDB per file / peak RSS | 743 MB / 1.91-1.94 GB | 743 MB / 1.93-1.96 GB |
| 3 files: DuckDB per file / peak RSS | 743 MB / 2.68-2.71 GB | 614-621 MB / 2.43-2.45 GB |
| 3 files: wall / CPU | 45.8-46.4 s / 120-121 s | 46.2-47.0 s / 120-121 s |

Two files stay under their share (1 GB each) with this reading; from three on
the share caps DuckDB at no measurable cost in time. The total is now at most
the one limit (2 GB here), not 2 GB per open file.

## RAM rework step 5a: AI models released after an analysis (2026-10-28)

Deep-learning models stayed loaded on every device until the app ended.
Now released after every analysis (not after a preview, which runs again and
again): `evanalyzer_ai::release_models` → the plugin's
`eva_ai_release_models` (interface version 2 → 3). No real Cellpose model on
this machine - a synthetic TorchScript model with ~400 MB of weights (a
constant traced into it), loaded on two devices (`bench_released_models_free_their_ram`,
evanalyzer_ai with `test-support`):

| | RSS |
|---|---|
| before loading | 115 MB |
| loaded on two devices | 879 MB (+764) |
| released (+ `malloc_trim`) | 116 MB (+1) |

The next analysis loads the model again - how long that takes for a real
Cellpose-SAM model is not measured here (no model file on this machine).

## RAM rework step 4: viewer caches held small during an analysis (2026-10-28)

When a local analysis started, the viewer's tile and overview caches were
emptied - and grew back to their full size (1 GB + 256 MB automatic) while
the user looked at images during the analysis. Now they are held at their
smallest size (64 MB each, the most recently used tiles) until it ends.

`bench_viewport_whole_slide` (gui, release, `BENCH_TRIM=1`) on `tests/haut`:
open, zoom, 8 pans right, 8 back; with `BENCH_DURING_ANALYSIS=1` the
analysis starts after the open. Without it the caches behave as they did
during an analysis before (after the start's emptying). Two rounds each:

| | before | after |
|---|---|---|
| Cache (tiles + overviews) after the walk | 184 + 29 MB, still growing | 62 + 29 MB, flat |
| Peak RSS (process) | 552-571 MB | 484-492 MB |
| Pan right (new tiles) | 66-112 ms | 68-85 ms |
| Pan back (seen before) | 9-17 ms | 9-91 ms |

The cost: panning back during an analysis reads tiles again that no longer
fit. This slide fills the tile cache to only ~184 MB; a bigger one or a
longer look grew it to the full 1 GB + 256 MB during an analysis before.

## Most CPU cores and most RAM: --max-threads, --max-ram (2026-10-29)

New global options of every mode (and Settings › Performance, read at
startup; the command line wins): `--max-threads N` - the analysis, its
thread pool, the general pool (viewer, exports), the AI engine and DuckDB;
`--max-ram MB` - EVAnalyzer plans as if the computer had no more (a
planning limit, not enforced on every allocation). A server passes
`[workers] max_threads / max_ram_mb` to each worker. Replaces the
environment variables `EVANALYZER_RAM_LIMIT_MB` and `EVANALYZER_AI_PLUGIN`
(now `--ai-plugin`).

The real program, `evanalyzer [options] cli analyze` on `tests/haut` + coloc
(project saved by `bench_whole_slide`), 22 cores, 62 GB:

| Options | Threads | Image cache per worker / merged | Wall | CPU (user + sys) | Cores busy (CPU / wall) | Peak RSS |
|---|---|---|---|---|---|---|
| none | 21 | 2.00 / 26.0 GiB | 27.3-28.4 s | 285 + 9 s | 10.7 | 7.67 GB |
| `--max-threads 4` | 4 | 11.6 / 36.7 GiB | 53.9 s | 177 + 6 s | 3.4 | |
| `--max-ram 8192` | 11 | 0.47 / 1.08 GiB | 44.5-47.0 s | 220 + 70 s | 6.5 | 5.30 GB |
| `--max-ram 4096` | | | 59.4 s | | | 3.47 GB |
| both | 4 | 1.75 / 3.48 GiB | 64.5 s | 186 + 23 s | 3.2 | |

## Everyday images on a small computer (2026-10-29)

For the system requirements' smallest case (students' laptops): core
`bench_pipeline --images 50 --size 2048 --threads N` (Gaussian blur →
threshold → objects, 52,103 objects, results written), peak RSS sampled
from `/proc`. This container's desktop CPU - a laptop core is slower.

| Threads | Peak RSS | 50 images |
|---|---|---|
| 1 | 226 MB | 10.2 s (4.9 images/s) |
| 2 | 326 MB | 5.4 s (9.2 images/s) |
| 4 | 499 MB | 2.9 s (17.5 images/s) |

## Object layer: a selected object with 100,000 relatives (2026-10-29)

Selecting a region all cells are related to (Relate Objects) froze the
viewer: the family was a `Vec` looked up for every object drawn
(O(objects × children)), and a line was drawn to every child. Now the
family as `HashSet`s, objects culled to the view and its margin before
colouring and sorting (same pixels), and lines only to the family members
in view - the 1,000 closest to the selected object (the rest show by colour).

`bench_object_layer` (gui, release, ignored): `tests/haut` (9343 × 27143),
100,000 objects of 12 px over the slide, all related to one 64 px parent;
1920 × 1080 view; median of 5 redraws of the object layer.

| | before | `HashSet` + culling | + lines in view, at most 1,000 |
|---|---|---|---|
| zoomed in (zoom 1), nothing selected | 9.0 ms | 4.7 ms | 5.3 ms |
| zoomed in, the parent selected | 13,181 ms | 10,411 ms | **82 ms** |
| fitted, nothing selected | 7.5 ms | 7.8 ms | 8.4 ms |
| fitted, the parent selected | 6,430 ms | 3,892 ms | **19 ms** |

Without any lines (measured once): 12.9 / 17.3 ms with the parent
selected - a line costs 0.04 ms (fitted) to 0.1 ms (zoomed in, longer on
screen).

## Tracking: Track LAP, Track Kalman, Track Overlap (2026-10-29)

Core `bench_tracking <copy.evadb> --class 1 --distance 10 --tracker ...` on
a `make_time_series --wells 8 --fields 2` file (16 images × 48 time
points, 1,500 tracks per image; class 1: 432,575 objects). Links found: of
the 423,071 links of the file's own tracks. Peak RSS with `--no-truth 1`
(the tracker alone).

| Tracker | Time | Peak RSS | Links found (wrong) |
|---|---|---|---|
| Nearest Neighbor (before / after the store change) | 0.82-0.98 / 0.85-0.95 s | 384 MB | 423,006 (65) |
| LAP | 1.00-1.18 s | 203 MB | 423,038 (33) |
| Kalman | 1.00-1.17 s | 219 MB | 423,032 (39) |
| Overlap (masks read) | 1.28-1.29 s | 219 MB | 423,031 (40) |
| LAP / Overlap with merges and splits | 1.30-1.46 / 1.40-1.53 s | 356 / 385 MB | 423,013 (32) / 423,028 (38) |

The LAP trackers read one image at a time; the nearest neighbour tracker
still reads all objects of the class at once. Their first version wrote
the tracks per image: 7.4-7.8 s and 1.3-1.7 GB (with the benchmark's
links check), as every `UPDATE` rewrites the table - now one write at the
end. Writing `parent_track_ids` on every row made Nearest Neighbor 2.5 ×
slower and +480 MB; it is updated only where parents are or were.

## Lineage in the results, Track Nearest Neighbor image by image (2026-10-29)

Before (`e1249f1d`) / after, alternating order with pauses. Datasets: the
`make_time_series --wells 8 --fields 2` file of the tracking section, and
a copy with lineage (`bench_tracking --tracker nn --no-truth 1
--mark-divisions 10`: every 10th track of class 1 a daughter - 2,400 of
24,000 tracks).

| What | Before | After |
|---|---|---|
| Track Nearest Neighbor, 432,575 objects (same tracks: 65 wrong links) | 0.80-0.88 s, 384 MB | 0.89-0.98 s, 199-229 MB |
| Track LAP / Kalman / Overlap (untouched) | 1.12-1.21 / 1.07-1.11 / 1.13-1.27 s | 1.17-1.18 / 0.99-1.05 / 1.13-1.24 s |
| `bench_pipeline` 50 images 2048², 8 threads (untouched) | 1.74-1.90 s, 885-951 MB | 1.76-1.93 s, 908-962 MB |
| Over time query / export (cases 0, 7), with and without lineage | 44-55 ms, 99-145 MB | 45-50 ms, 98-149 MB |
| One image's tracks (case 13), without / with lineage | 15.4-16.0 / 15.5-15.7 ms | 16.3-18.3 / 17.3-19.3 ms |
| Track export, a row per track (case 14), without lineage | 217-222 ms, 202-207 MB | 210-227 ms, 195-218 MB |
| Track export with lineage (+6 columns, 4.26 → 4.56 MB) | 226-243 ms, 204-218 MB | 232-255 ms, 215-224 MB |
| Tracks, Full (case 15), without / with lineage | 151-166 / 159-176 ms | 150-165 / 167-173 ms |
| Trails, 1500 tracks (`bench_trails`): 10 time points / whole | 1.27-2.84 / 4.32-7.17 ms | 1.27-1.52 / 4.57-5.48 ms |
| Trails, whole, with 149 divisions (lines + rings) | - | 4.44-5.19 ms |

Track Nearest Neighbor now reads one image at a time: -45 % RAM, +10-15 %
time (16 reads instead of one, ~6 ms each). The lineage of the track
export and Full table is read in one query for all images (few tracks
have parents) - read per image it cost +20 % (266-268 / 190-200 ms).
Generated UI code 57.32 → 57.37 MB (+0.08 %) with the card's From / Into.

## DuckDB: no extensions downloaded or loaded on their own (2026-10-29)

Every connection opens with `autoinstall_known_extensions`,
`autoload_known_extensions` and `allow_community_extensions` off (before:
downloaded from extensions.duckdb.org when a query needed one). The
built-in `parquet` is loaded right before a Parquet export (loading it
and `json` on every connection cost +10-13 MB per process - measured in
the next section). Before / after,
alternating, on the tracking section's time series file (163 MB):

| What | Before | After |
|---|---|---|
| Open + one image's tracks (`bench_time_course --case 13`, whole process) | 47-53 ms | 52-54 ms |
| Parquet export, whole objects table (`bench_results_export --mode parquet`, new mode) | 0.4 s, 1.72-1.81 GB | 0.4 s, 1.76-1.80 GB |
| List CSV export (`--mode list_csv`) | 2.2-2.5 s, 341-379 MB | 2.4-2.6 s, 358-366 MB |

`bench_open_results` fails on both builds (unrelated): on the synthetic
file it picks `track_id` for the plate (not aggregable), on
`tests/20260831_Uptake1_Exp0706_PH1.evadb` the images table lacks
`disabled_reason` (written before it existed).

## Over time: track lines with their parents' history (2026-10-29)

`bench_time_course --case N [--with-parents]` (new flag), one case per
process, before (`58f49884`) / after, alternating. Three files: the real
`tests/20260831_Uptake1_Exp0706_PH1.evadb` (no tracking), the tracking
section's time series (tracked, no lineage) and its copy with lineage
(every 10th track a daughter).

| Case | Before | After, own track | After, with parents |
|---|---|---|---|
| No tracking: class lines mean ± SD / median + IQR / relative (0-2) | 47-56 / 87 / 47-49 ms | 48-53 / 81-84 / 47-49 ms | (class lines: the same) |
| No tracking: image / well lines (3, 4) | 66-70 / 57-96 ms | 68-69 / 58-67 ms | - |
| No tracking: exports per class / well (7, 8) | 100-101 / 115-124 ms | 94-99 / 112-140 ms | - |
| No tracking: peak RSS, every case | 86-527 MB | the same ±3 MB | - |
| Tracked, no lineage: faint tracks (5) | 22-23 ms, 140-148 MB | 20 ms, 135-141 MB | 21-23 ms, 144-145 MB |
| Tracked, no lineage: all tracks (6) | 502-515 ms, 482-487 MB | 505-537 ms, 479-481 MB | 498-522 ms, 476-490 MB |
| Tracked, no lineage: track export (10) | 804-830 ms | 773-808 ms | 766-790 ms |
| Lineage: faint tracks (5) | 23-28 ms, 146-149 MB | 25 ms, 148 MB | 32-33 ms, 153-157 MB |
| Lineage: all tracks (6) | 594-619 ms, 491-500 MB | 594-600 ms, 493-495 MB | 663-668 ms, 491-495 MB |
| Lineage: track export (10) | 895-938 ms, 217-218 MB | 935-954 ms, 217-220 MB | 996-1034 ms, 220-225 MB |

Results without tracking or without lineage run the same code as before
(the history needs track lines and parents). Fixed on the way: the
sample of lines first left out tracks with children in SQL (`NOT IN` a
list of 2,400: 152 ms) - now in Rust (32 ms); every point of a plane was
copied and sorted (all tracks +30 %) - now only the families' (+10 %);
and loading Parquet and JSON on every connection (the DuckDB change
above) cost +10-13 MB on every query - Parquet is now loaded only for a
Parquet export, JSON never. Generated UI code 57.37 → 57.43 MB (+0.11 %).

## Whole-image commands without RAM per pixel of the slide (2026-10-29)

A user's liver slides (`tests/20261029_KC_Liver_MS_TP_.evaproj`: 15 VSI
slides of 350-990 megapixels, 6 channels) closed the app without a crash
log: Propagation grew over the whole slide at once - the growth channel
copied (4 bytes per pixel), labels (4), costs (8), two bit masks and the
queue: ~15-20 GB for a 1-gigapixel slide, outside the RAM budget (an
out-of-memory abort, no panic: no crash log). An audit of every
whole-image command found the same in Voronoi (a label per pixel, 4
bytes), Measure Image / Object Colocalization (every tile of both channels
held at once - the cache's spill undone - and, for float images, every
pixel's value collected for the ranks) and Measure Image Texture (every
tile held).

- Propagation grows block by block (1024², a window 128 px larger): a
  pixel is final when its seed's cost is below the least a path from
  outside the window can cost (a second growth from the window's edge,
  started at the octile distance from the nearest seed); the pixels left
  (mostly background without a mask) grow together afterwards, from the
  final pixels next to them with their exact cost and label - the order
  the whole image takes them in. Images up to 16 MP grow in one piece as
  before. The seeds are now in image order (`position_cmp`): before, their
  order was the object cache's (the tiles' finishing order), so equally
  cheap pixels could go to a different cell from run to run.
- Voronoi assigns pixels in bands of 64 rows and keeps rows of pixels per
  region (`algos/libs/row_runs.rs`); the mask is painted per band instead
  of asking every mask object per pixel.
- Image / Object Colocalization read each tile while a pass uses it;
  float values' ranks are merged tile by tile. Image Texture counts per
  tile, the neighbours across tile borders from the tiles' border strips.

Same results: Propagation is compared with a frozen copy of the old
growth on 720 random cases (masks, NaNs, weights 0-0.5, windows of 8-32
px) - not one pixel differs; `tests/haut` and the small images below give
the same objects, masks and intensities (hash) old / new. Old and new
build alternated, 10 s apart, two runs each (`bench_whole_slide`, new
`--cells propagation`, `--image-coloc 1`, `--image-texture 1`, hashes per
class); "old" for Propagation is the old code with the same seed order.

| `tests/haut` (9343 × 27143, 5 ch, 212,418 objects) | Old: wall / CPU / peak RSS | New |
|---|---|---|
| Propagation, 21 threads, 62 GB | 193-195 s / 309-320 s / 11.1-11.3 GB | 105-107 s / 386-388 s / 7.55-7.65 GB |
| Propagation, 4 threads, `--max-ram 6000` | 211-214 s / 277-281 s / **7.07 GB (over the limit)** | 150-153 s / 285 s / **3.9 GB** |
| Voronoi radius 50 | 18.8-19.0 s / 221-228 s / 7.29-7.36 GB | 17.7 s / 222-225 s / 7.24-7.27 GB |
| Voronoi without radius (cells over the whole slide) | 44.8-45.4 s / 528-535 s / 7.95-8.02 GB | 42.4-43.6 s / 529-534 s / 7.43-7.75 GB |
| Measure Image Colocalization | 21.9-22.4 s / 261-269 s / 7.38 GB | 21.4-21.8 s / 265-266 s / 7.21-7.22 GB |
| Measure Image Colocalization, 4 threads, `--max-ram 4000` | 51.7-53.3 s / 169-170 s / 3.42-3.47 GB | 67.8-69.3 s / 221-224 s / 3.51-3.54 GB |
| Measure Image Texture | 16.0 s / 194-197 s / 7.33-7.42 GB | 15.7-16.0 s / 195-196 s / 7.47-7.50 GB |
| Measure Image Texture, 4 threads, `--max-ram 4000` | 41.1-42.0 s / 135-137 s / 3.44-3.49 GB | 38.7-42.1 s / 134 s / 3.36-3.43 GB |

| Small images | Old: wall / CPU / peak RSS | New |
|---|---|---|
| 50 × 1024² (4 ch LIF), Voronoi radius 50 | 10.2-10.6 s / 67-68 s / 3.82-3.87 GB | 10.0-10.4 s / 66 s / 3.59-3.87 GB |
| 50 × 1024², Voronoi without radius | 10.1 s / 63-66 s / 3.57-3.63 GB | 10.1 s / 64-65 s / 3.87-3.93 GB |
| 50 × 1024², Propagation | 10.6-11.1 s / 85-87 s / 3.43-3.92 GB | 10.7-11.1 s / 86-89 s / 3.70-4.04 GB |
| 50 × 1024², Measure Image Colocalization | 9.4-9.5 s / 49-50 s / 3.93-4.11 GB | 9.6-9.8 s / 48-50 s / 3.91-4.03 GB |
| 50 × 1024², Measure Image Texture | 9.5 s / 49-50 s / 4.04-4.23 GB | 9.9-10.0 s / 50-51 s / 3.84-3.86 GB |
| 2424² (3 ch ND2, 57 cells, much background), Propagation | 2.3-2.5 s / 2.3-2.5 s / 252 MB | 2.4-2.5 s / 2.4-2.5 s / 252-253 MB |

The small images' peaks (3.4-4.2 GB) are 21 workers' caches and DuckDB,
± 0.3 GB from run to run in both builds - no difference from the
commands. Before the one-piece rule the ND2 took 321 MB and 4.5 s CPU in
windows (nine windows in parallel over a small image).

- Propagation: on the slide 45 % faster and ~3.6 GB less (old: ~4 GB
  above the cache, new: ~0.3 GB); CPU +25 % with all cores (the windows
  overlap, plus the bound growth) - the same with 4 threads. With a 6 GB
  limit the old build needed 7.07 GB: on a 1-gigapixel slide that is the
  crash.
- Image Colocalization, when the cache spills: +30 % time - every pass
  (5 plus Costes' bisection) reads the tiles from disk again instead of
  holding both channels. On `tests/haut` both channels (2 GB) still fit
  next to the 4 GB budget, so the old build's peak isn't higher there; on
  the liver slides 2 channels are 7.4 GB.
- With `--max-ram` (the cache spills), Image Colocalization, Image Texture
  and object intensities differ in the last digits from run to run - in
  the old build too (the same to 9 decimals): the order of the spilled
  tiles decides the order of the sums.

Test against regressions: `whole_image_ram` (core) runs every whole-image
command on a 1024² and a 2048² slide whose tiles spill, and fails if one
needs more than 1 byte more RAM per pixel of the larger one (a counting
allocator, in a process of its own). Old code: Propagation 18.8, Image
and Object Colocalization 7.7, Voronoi 4.4, Image Texture 4.0 bytes per
pixel; new: at most 0.8 (Colocalize Objects - its objects). A new
whole-image command fails it until it is added.

## Counting the large allocations: what it costs (2026-10-30)

The application now runs on `memory::accounting::AccountingAllocator`: the
system allocator, counting allocations of 1 MiB and more (in use, peak,
peak per whole-image step) - for a log line when a whole-image step takes
256 MiB or more at its peak, and a crash log line when an allocation fails.
Measured before it went in: the default allocator (A), counting the large
allocations (B, the one taken) and counting every allocation (C), in
`bench_pipeline` and `bench_whole_slide`, alternated, three runs each.

| Case | A: wall / CPU / peak | B (taken) | C (count all) |
|---|---|---|---|
| 400 × 1024², all threads | 3.90-4.07 s / 14.5-15.7 s / 972-989 MB | 3.97-4.27 s / 15.1-15.7 s / 980-1,008 MB | 3.99-4.11 s / 15.5-16.0 s / 976-1,007 MB |
| 200 × 2048², all threads | 4.09-4.57 s / 30.7-33.8 s / 1.89-2.02 GB | 4.11-4.20 s / 32.9-33.8 s / 1.93-2.05 GB | 4.13-4.31 s / 33.9-35.7 s / 1.96-2.03 GB |
| 200 × 2048², 2 threads | 12.5-13.6 s / 23.2-24.5 s / 541-565 MB | 12.2-13.5 s / 23.3-24.6 s / 533-566 MB | 13.1-13.6 s / 24.0-25.3 s / 552-577 MB |
| `tests/haut`, Voronoi | 19.4-20.4 s / 230-233 s / 7.23-7.45 GB | 18.9-20.4 s / 226-239 s / 7.19-7.30 GB | 19.4-21.4 s / 238-243 s / 7.21-7.26 GB |

B: within the run-to-run noise everywhere. C: +3-5 % CPU - not taken.

The step hook (each step marks its command on the thread; a whole-image
step measures its peak), old / new `algos.rs`, three runs each:

| Case | Old: wall / CPU / peak | New |
|---|---|---|
| 400 × 1024² | 4.08-4.60 s / 15.2-16.4 s / 949-997 MB | 4.03-4.18 s / 15.5-16.0 s / 978-1,004 MB |
| 200 × 2048² | 4.10-4.22 s / 32.7-34.8 s / 2.00-2.07 GB | 4.10-4.45 s / 32.8-33.3 s / 1.91-2.02 GB |
| 200 × 2048², 2 threads | 13.3-14.1 s / 24.0-25.6 s / 544-561 MB | 12.9-13.7 s / 23.6-24.6 s / 553-593 MB |
| 200 × 2048² + 5 Classify Objects (whole-image steps) | 4.44-4.77 s / 41.2-42.7 s / 1.90-2.05 GB | 4.49-4.60 s / 42.0-43.1 s / 1.93-2.11 GB |

### What the memory counter costs, in numbers (2026-11-02)

**Per allocation** (micro-benchmark: allocate + free in a loop, default
allocator vs the counting one, medians of 3-5 rounds alternated):

| Allocation + free | Default | Counting, first version | Counting, now |
|---|---|---|---|
| 16 B - 64 KB, 1 thread | 7.4-31.6 ns | +0.4 to +2.1 ns | -0.5 to +0.4 ns |
| 16 B - 64 KB, 22 threads | 15.9-72.8 ns | +0.8 to +6.9 ns | -3.1 to +0.5 ns |
| 1-16 MB, 1 thread | 33.8-41.2 ns | +10 to +23 ns | +7 to +13 ns |
| 1-16 MB, 22 threads at once | 85-101 ns | **+3,330 to +3,430 ns** | +1,800 to +1,970 ns |
| a vector grown to 100 / 1M values (reallocations), 1 thread | 169 ns / 0.60 ms | +17 ns / +5 µs | +1 ns / noise |

The first version raised both peaks with `fetch_max` on every large
allocation - with many threads a contended write loop on counters sharing
one cache line. Now: a peak is only written when it really rises (a read
otherwise), and each counter has a cache line of its own; one contended
operation per large allocation is left. The 22-thread row is the worst case
(threads doing nothing but allocating large blocks).

**How often a pipeline allocates** (a counting build of the benchmarks):

| Run | Small allocations + reallocations | Large (≥ 1 MiB) | CPU time |
|---|---|---|---|
| 400 × 1024² | 8.35 M | 2,000 | 14.9 s |
| 200 × 2048² | 16.1 M | 1,000 | 31.9 s |
| 200 × 2048² + 5 Classify Objects | 41.4 M | 1,000 | 40.7 s |
| `tests/haut`, Voronoi | 16.4 M | 31,305 | 227 s |
| `tests/haut`, Propagation | 15.8 M | 35,819 | 419 s |

**The overhead from it**, as an upper bound (+0.5 ns per small allocation,
+1.9 µs per large one - the 22-thread worst case): 400 × 1024² ≤ 8 ms of
14.9 s CPU (≤ 0.05 %), 200 × 2048² ≤ 10 ms (≤ 0.03 %), + 5 whole-image steps
≤ 23 ms (≤ 0.06 %), the slide with Voronoi ≤ 67 ms of 227 s (≤ 0.03 %), with
Propagation ≤ 76 ms of 419 s (≤ 0.02 %). Measured directly (5 runs
alternated, CPU median and range): 400 × 1024² 14.9 s (14.6-15.1) / 15.1 s
(14.9-15.2), 200 × 2048² 31.9 (31.1-33.0) / 32.6 (30.7-33.5), + 5
whole-image steps 40.7 (39.5-41.3) / 40.5 (39.1-41.4), 2 threads 22.7
(22.6-23.5) / 22.7 (22.6-23.5) - no difference beyond the noise.

**RAM**: the counter's data is under 1 KB (three counters on 128-byte cache
lines, the crash log's file handle, 16 bytes per thread). The real
application, started and printing its version: 20-21 MB either way; opening
a results file (`cli view`): 72-73 / 73-75 MB - the program is 3.3 MB (2 %)
larger with the counter (the allocator calls are inlined), which accounts
for the up to +2 MB. Pipeline peaks: the same within the noise (see above).

Seen on the way: the default Linux allocator (glibc) scales badly with
many threads - a small vector grown to 100 values takes ~0.17 µs on one
thread and ~70 µs per thread with 22 threads doing the same, with or without
the counter. The pipelines make 7-17 M such reallocations per run; a faster
allocator (e.g. mimalloc, MIT) could speed them up - not measured yet.

What the log shows - `tests/haut`, Propagation without a mask, the real
CLI: `step Propagation: 1.13 GiB more RAM in large blocks at its peak
(6.82 GiB in use)` (its windows in parallel and the background pass; the
6.8 GB are mostly the channel tiles in the cache). A failed allocation
(scratch program, `try_reserve` of 64 TB): `An allocation of 67108864 MB
failed, 64 MB in large blocks in use (peak 64 MB), command: Propagation`
in the crash log.

## Fewer allocations: shape, intensities, export (2026-11-03)

Where the allocations came from (heaptrack, call sites in our code): 200 ×
2048² + 5 Classify Objects: ~150 per object - the shape values (convex hull,
Feret) recomputed with 4-6 temporary vectors on every read, up to 6 × per
object (39 % + 14 %), the export's text per object (37 %); the slide
(`tests/haut`): ~30 per object - geometry (39 %), intensities' value lists
grown step by step (31 %). Changes, all without RAM kept per object or
thread:

1. Export: object ids (objects, parents, coloc partners, measurement rows)
   as Arrow UUIDs (16 bytes) instead of text DuckDB parsed back under the
   connection lock.
2. Classify Objects computes solidity and Feret only when their range is
   narrowed (every object passes the open defaults); hull and Feret into
   per-thread buffers, no boxed iterators; solidity finds each row's ends
   with `first_one`/`last_one` instead of bit by bit.
3. Intensities: the value list reserved once for the object's pixels.
4. Export: text per row written into one reused buffer (class names' JSON
   as before, character for character); measurement rows reference their
   classes instead of copying them.

Same results: every exported value identical (a hash over every row and
column but the random ids; with the Classify steps per column and the
classes as sorted sets - their order varies from run to run in the old build
too, see TODO); hull, Feret and solidity bit-identical to the old code on
500 random masks (test). Each change alone and all together, alternated per
case (the machine's clock jumps between runs, so the variants of a case run
back to back), 3 runs (medians):

| Case | Old: wall / CPU / peak | 2 (shape) | 3 (intensities) | 1 + 4 (export) | All |
|---|---|---|---|---|---|
| 400 × 1024² | 4.03 s / 14.3 s / 957 MB | -1 % / +3 % | 0 % / +4 % | -1 % / +3 % | +1 % / +1 % / 982 MB |
| 200 × 2048² | 4.03 s / 32.4 s / 2,013 MB | 0 % / -3 % | +3 % / -2 % | +3 % / 0 % | +2.5 % / -2 % / 2,009 MB |
| 200 × 2048² + 5 Classify Objects | 4.33 s / 40.0 s / 1,998 MB | +1 % / **-21 %** | +2 % / +4 % | 0 % / +1 % | **-5 % / -19 %** |
| 200 × 2048², 2 threads | 12.6 s / 23.0 s / 563 MB | -5 % / -4 % | -5 % / -2 % | -2 % / 0 % | **-8 % / -3.5 %** / 580 MB |
| `tests/haut`, Voronoi | 16.3 s / 213 s / 7,211 MB | +1 % / 0 % | -1 % / +1 % | +1 % / -1 % | -2 % / -1 % |

Peak RAM, 5 more runs old / all: + 5 Classify Objects 2,024-2,149 /
1,969-2,087 MB, the slide 7,150-7,378 / 7,154-7,270 MB - no difference
beyond the noise (± 60 MB between runs, either way).

The clear gain is where shape values were recomputed (Classify Objects: CPU
-19 to -21 %, wall -5 %); with all threads, wall time elsewhere is bound by
other work (the database append) - the 2-thread run shows the allocations'
share (-8 %). Changes within ± 3 % are run-to-run noise.

## Object classes as a sorted list (2026-11-03)

An object's classes were a `HashSet`: the exported `object_class_name` /
`object_class_id` listed the same classes in a random order per run, so the
results weren't byte-identical (200 × 2048² + 5 Classify Objects: 4 runs, 4
different row hashes). Now a sorted `Vec` (`object::ObjectClasses`; settings
a `BTreeSet`, same file format). Per object: 24 bytes + one small block for
the classes instead of 48 bytes + a hash table (~64 bytes) - about 55 bytes
less per object kept in RAM; `contains` compares 1-6 values instead of
hashing. Checked: all other columns identical, each object's class set
identical (322,244 objects, 245,522 with several classes); same row hash in
every run now. Old (HEAD 424c5617) / new alternated, 4 runs, medians:

| Case | Old: wall / CPU / peak | New |
|---|---|---|
| 400 × 1024² | 3.85 s / 14.2 s / 946 MB | 3.90 s / 14.1 s / 928 MB |
| 200 × 2048² | 4.03 s / 30.9 s / 2,017 MB | 3.96 s / 31.0 s / 1,978 MB |
| 200 × 2048² + 5 Classify Objects | 4.12 s / 32.0 s / 2,066 MB | 4.19 s / 30.9 s / 2,002 MB |
| 200 × 2048², 2 threads | 11.75 s / 21.7 s / 564 MB | 11.62 s / 21.8 s / 555 MB |
| `tests/haut`, Voronoi | 16.0 s / 206 s / 7,248 MB | 16.0 s / 203 s / 7,154 MB |

Time within the noise (± 2 %); peak RAM 1-3 % lower in every case, at the
edge of the run-to-run noise (± 60 MB) - consistent with ~55 bytes per object.

## Neighbors: Expand until adjacent row by row (2026-11-03)

Measure Object Neighbors' default method grew the objects over one raster
of the whole image (labels, feature transform, grown labels: 16 bytes per
pixel; refused above 128 MP). Now row by row: each column keeps its object
pixels as runs, the feature transform's row pass gets each row's
candidates from them - the same input as the whole-image transform, so the
same labels (randomized test against a frozen copy of the old code, ties
included); neighbours and percent touching are counted on three rows at a
time. RAM per slide: the runs (per object, like the masks) and a few rows -
`whole_image_ram`: 0.30 bytes per pixel (before: ~16).

`bench_object_neighbors` (a 9 × 9 object every 40 px, release, one
thread), old / new alternated, 3 runs (medians); peak RSS of the test
process (objects included):

| Image | Old | New |
|---|---|---|
| 1024², 676 objects | 37 ms / 32 MB | 18.7 ms / 21 MB |
| 2048², 2,601 objects | 179 ms / 75 MB | 71 ms / 24 MB |
| 8192², 42,025 objects | 3.40 s / 929 MB | 1.16 s / 99 MB |
| 16384², 168,100 objects | refused (> 128 MP) | 4.9 s / 345 MB |

## Measure Image Quality without copies (2026-11-03)

The power spectrum held its window three times (f64 values, complex
numbers, a transposed complex copy: 40 bytes per pixel, ~670 MB at the
4096² cap) and the tile statistics copied every tile to f64 - on every
thread at once (a slide's 4096² tiles: 134 MB each). Now one complex copy
filled straight from the tiles, the columns transformed 16 at a time and
summed into the radial spectrum at once (16 bytes per pixel, 268 MB at the
cap), the statistics read the tiles' pixels in place. Same values, bit for
bit (test against the old slope code; the step's values below identical).

The step on a gray image (release, 22 threads), old / new alternated, 3
runs (medians); peak = RSS added by the step:

| Image | Old: time / peak | New |
|---|---|---|
| 1024² | 44.0 ms / +52 MB | 27.9 ms / +21 MB |
| 2048² | 202.9 ms / +164 MB | 125.0 ms / +68 MB |
| 4096² | 828.9 ms / +644 MB | 526.1 ms / +262 MB |
| 16384² slide, 4096² tiles | 1,180.7 ms / +2,050 MB | 621.1 ms / +198-259 MB |

## Tissue-sized objects (2026-11-03)

One object over most of a slide (a thresholded organ, a Voronoi region
over glass) took RAM per pixel of its box: every channel's tiles under it
at once (Transform/Object Math/Colocalize/Load Annotated/Propagation via
`measure_intensities`, object texture and colocalization), its fractional
values for the median (4 bytes per pixel per channel), the shape's padded
mask and distances (17 bytes per pixel, kept by the thread), a byte grid for
the perimeter and the texture, the coloc's value pairs (8 bytes per pixel).
Now:

- intensities: one channel tile at a time; above 4M values per channel the
  list is dropped and the spread worked out exactly from the pixels read
  again (variance in the list's order, order statistics by 16-bit radix
  passes) - the same numbers;
- shape: Euler number and radii row by row (column runs + the row
  envelope; the median radius by counting per whole radius, then the d²
  of its bucket) - the same numbers; perimeter from the mask's bits;
- texture: only its channel, gray levels in bands of rows - the same counts
  and features;
- object coloc: only its two channels; above 4M pixels three passes over
  the pixels read tile by tile instead of a list - the sums in tile order,
  last bits can differ for these objects;
- Object Math: many partners painted into one mask first (each pixel asked
  every partner: 10¹² checks for a tissue cell and 16,000 nuclei).
- an object's tiles in reading order: the cache's order is a hash map's,
  new every run (sums and channel order of objects over several tiles
  changed from run to run).

`whole_image_ram` now has a tissue-sized cell: before Shape 17.1, Transform
16.6, Object Coloc 16.0, Texture 9.4, Object Math 8.6 bytes per slide pixel;
now all ≤ 0.82.

`bench_huge_object_*` (core, ignored: an 8192² slide in 2048² tiles, cache
256 MB, one tissue cell + 16,384 cells, one thread), old / new alternated,
2 runs; values hash identical (Transform, Shape, Texture):

| Command | Old: time / peak | New |
|---|---|---|
| Transform Objects | 3.6 s / 1,024 MB | 3.8 s / 302 MB |
| Object Math | > 10 min (stopped) | 17.4 s / 299 MB |
| Measure Object Shape | 2.0 s / 1,149 MB | 2.5 s / 9 MB |
| Measure Object Texture | 1.85 s / 540 MB | 2.5 s / 240 MB |
| Measure Object Colocalization | 17.9 s / 1,076 MB | 19.4 s / 272 MB |

Huge objects take 8-35 % longer (their pixels read several times instead
of held). Small objects take the old way: shape 15.1 → 13.5 µs, perimeter
1.18 → 1.10 µs per small object. Pipelines (old / new alternated, medians,
identical rows hashes):

| Case | Old: wall / CPU / peak | New |
|---|---|---|
| 400 × 1024² (4 + 6 runs) | 3.96 s / 14.9 s / 949-1,004 MB | 4.01 s / 14.9 s / 970-1,005 MB |
| 200 × 2048² (4) | 4.07 s / 32.7 s / 2,016 MB | 4.14 s / 32.2 s / 1,988 MB |
| + 5 Classify Objects (10) | 4.51 s / 34.2 s / 2,025 MB | 4.35 s / 34.2 s / 2,039 MB |
| 2 threads (4) | 12.25 s / 23.0 s / 541 MB | 11.86 s / 22.4 s / 555 MB |
| `tests/haut` (4) | 16.6 s / 214 s / 7,240 MB | 16.75 s / 216 s / 7,244 MB |

No difference beyond the noise. Also found: a list past 65,536 values
checked "all whole gray values?" over the whole list for every value -
quadratic when it started with whole values (a test: 18.5 → 0.1 s).

## Objects and commands in the RAM plan (2026-11-03)

**Objects.** A whole slide's objects stay in RAM until its export and no
budget counted them. Now, for one tiled image on every worker, what each
finished tile's objects take (`ObjectCache::entry_bytes`, within 3 % of the
measured RAM in `whole_image_ram`) comes off the merged image cache's cap -
the channel tiles spill instead, down to the cache's floor (2 tiles). The
objects are boxed in the cache now: a B-tree keeps its values in partly
empty nodes, with the 528-byte `Object` inline that was ~450 bytes more per
object - 3,073 small objects 4.9 → 3.6 MB (-27 %). Found on the way: clru
0.6.3's `resize` panics on a filled cache when the capacity stays the same
(it rebuilds its lookup over slots eviction left empty) - the cap is set by
building a new LRU now (test `the_same_cap_again_after_evictions...`).

**Commands.** Each tile command declares what it takes per tile pixel
beyond the worker's buffers (`ImageAlgorithm::ram_per_tile_pixel`); the
planner adds the job's largest to each worker (`estimate_ram_budget`), the
threads and caches follow. `tests/tile_ram.rs` measures every tile command
(512² vs 1024², defaults or valid settings) against its declaration
(+0.25 B tolerance): Canny, Hessian 28; Structure Tensor 24; Rolling Ball,
Sobel, Weighted Deviation 12; Fill Holes, Watershed 9; Blur, Laplacian,
Morphological Transform 8; Gaussian Blur, Median Subtract, Rank Filter,
Illumination Correction, Color Deconvolution, Color Filter, Color to Grayscale 4; Save Image 1;
the rest 0. Not measured: the AI models (need libtorch and a model). A
Hessian pipeline on 4096² tiles: +470 MB per worker the plan didn't know
(21 workers: ~10 GB).

Old / new alternated, 4 runs, medians - same rows hash everywhere:

| Case | Old: wall / CPU / peak | New |
|---|---|---|
| 400 × 1024² | 4.05 s / 14.9 s / 978 MB | 4.08 s / 14.8 s / 956 MB |
| 200 × 2048² | 4.28 s / 32.7 s / 2,005 MB | 4.25 s / 32.6 s / 1,997 MB |
| + 5 Classify Objects | 4.36 s / 32.9 s / 2,004 MB | 4.32 s / 32.5 s / 2,026 MB |
| 2 threads | 12.18 s / 22.7 s / 555 MB | 12.67 s / 23.1 s / 546 MB |
| `tests/haut` | 17.6 s / 225 s / 7,294 MB | 17.35 s / 222 s / 7,138 MB |
| `tests/haut`, `--max-ram 4096` | 37.4 s / 154.7 s / 3,134 MB | 37.9 s / 154.1 s / 3,039 MB |

No difference beyond the noise on small images; the slide -95 MB (212,413
objects boxed). The planning costs nothing at run time.

## Step 2: a RAM pool for the expensive commands - rejected (2026-11-03)

Idea: plan the workers with their own buffers only and let the commands
that declare RAM per tile pixel (Hessian 28, Rolling Ball 12, Gaussian
Blur 4, ...) take it from a pool while they run - fewer of them at once,
the cheap steps on all threads. Waiting inside rayon deadlocks (a worker
helping a holder's parallel loop picks up a tile and waits for the
holder's RAM - a test reproduced it 3 of 3 times), so the commands ran in a
command pool of their own, the worker waiting on a channel. A thread per
command first: +250-380 MB (each new thread its own malloc arena); with
persistent command threads, old (every worker planned for the hungriest
command) / new alternated, 4 runs, medians, identical results:

| Case | Old: wall / CPU / peak | New |
|---|---|---|
| 400 × 1024² (blur) | 4.18 s / 15.1 s / 958 MB | 4.10 s / 15.0 s / 908 MB |
| 400 × 1024², no blur | 3.98 s / 11.0 s / 820 MB | 3.87 s / 10.8 s / 848 MB |
| 200 × 2048² | 4.05 s / 32.5 s / 1,964 MB | 4.05 s / 31.0 s / 2,142 MB |
| 200 × 2048² + Hessian | 5.78 s / 70.2 s / 2,926 MB | 5.44 s / 66.3 s / 3,539 MB |
| + Hessian, `--max-ram 2048` (10 / 11 threads) | 6.68 s / 55.1 s / 1,814 MB | 6.18 s / 54.8 s / 2,138 MB |
| 2 threads | 12.23 s / 22.9 s / 542 MB | 11.47 s / 21.6 s / 570 MB |
| `tests/haut` | 16.95 s / 217 s / 7,212 MB | 17.05 s / 215 s / 7,339 MB |
| `tests/haut`, `--max-ram 4096` | 41.6 s / 155 s / 2,850 MB | 38.1 s / 155 s / 3,098 MB |

Up to 8 % faster, but more RAM in most cases (small images too) - not
taken. The gain is small anyway: an expensive command needs more per tile
than a worker's own buffers (Hessian 117 MB vs 81 MB at 2048²), so the pool
leaves little room for more threads. `bench_pipeline` gained `--hessian N`,
`--max-ram MB` and the images' sizes (the planner sized for 4096² tiles
without them); without `--threads` it now uses the app's planned threads.

## AI models: RAM per inference, U-Net and StarDist in pieces (2026-11-04)

`cargo run --release -p evanalyzer_ai --features test-support --example
bench_ai_ram -- <stardist|unet32|unet64> <side>`: stand-in networks with
the real layouts (`test_support`: StarDist `2D_versatile_fluo` - 32 filters
at full size, grid 2, U-Net depth 3, 128 features, 32 rays; bioimage.io
U-Nets of depth 4 from 32 or 64 filters), through `evanalyzer_ai::infer`
on the CPU (22 threads, one inference at a time). Peak RAM of one inference
above the loaded model.

Before - the whole tile through the network, RAM per pixel constant:

| Model | 512² | 1024² | 2048² | 4096² |
|---|---|---|---|---|
| StarDist | 168 MB | 441 MB | 1,571 MB | 6,288 MB |
| U-Net 32 | 235 MB | 706 MB | 2,702 MB | 10,605 MB |
| U-Net 64 | 490 MB | 1,375 MB | 5,373 MB | ~21 GB (not finished) |

Now (`crates/ai/src/torch/pieces.rs`): a tile beyond the piece side runs
in pieces plus a halo = the model's receptive field, measured once per model
(an empty image and one bright pixel, as StarDist); a model that sees the
whole image (InstanceNorm) gets 128 px. The piece side is the step's
setting (`piece_size`, default Auto: as large as the RAM allows for a model
seeing a limited neighbourhood - the same result up to rounding - and 1024
on every computer for one seeing the whole image); the bench's piece
argument sets it. On power, 22 threads, 2 runs each, alternated:

| Case | Before (whole tile) | 2048² pieces | 1024² pieces |
|---|---|---|---|
| StarDist 2048² | 2.9-3.1 s / 1,568 MB | (whole, unchanged) | 4.5-5.1 s / 672-684 MB |
| U-Net 32 2048² | 5.9-6.0 s / 2,655 MB | (whole, unchanged) | 9.4-11.5 s / 805-826 MB |
| StarDist 4096² | 9.0-9.5 s / 6,289 MB | 12.8-14.2 s / 2,349-2,357 MB | 19.3-22.3 s / 1,212-1,327 MB |
| U-Net 32 4096² | 20.2-20.8 s / 10,592 MB | 25.5-28.8 s / 3,022-3,076 MB | 37.2-40.3 s / 1,093-1,198 MB |
| `joyful-pig` (real) 4096² | 624-648 s / 25,164 MB | 74-80 s / 7,378-7,400 MB | - |
| U-Net 64 4096² (battery) | ~21 GB (not finished) | 101 s / 5,841 MB | - |

The stand-in networks get 30-45 % slower on a slide tile in 2048² pieces
(the halo, 80-112 px, is computed twice; libtorch uses 22 cores less well
on smaller inputs), the real `joyful-pig` 8x faster (libtorch on its 25 GB
of activations at once). Auto on a large computer runs a 2048² image whole
as before; on 8-16 GB (1024² pieces) it is 1.5-1.9x slower, at a third of
the RAM. The padding
fix (StarDist) and the request's piece side cost nothing: committed pieces
vs now, StarDist 2048² 2.6-2.9 / 2.8-2.9 s, 4096² 12.6-14.1 / 12.9-14.2 s,
U-Net 32 4096² 26.1-29.5 / 26.4-29.7 s, same RAM.

Results: in pieces equal to the whole tile up to float rounding - largest
difference 9.7e-8 of the range, no pixel on the other side of 0.5 (StarDist
halo 112 px, U-Net 80 px; `real_networks_in_pieces_give_the_whole_tile`, on
1024² pieces and a 2100 x 1100 tile). A too narrow halo (16 px) differs
~5e-5. The real bioimage.io `joyful-pig` (InstanceNorm in every layer) can't
be split exactly; with 1024² pieces a halo of 16 / 64 / 128 px flips 0.18 /
0.10 / 0.06 % of the foreground and 0.64 / 0.44 / 0.31 % of the boundary
pixels - run with 128 px (decided 2026-11-04). Its result depends on the
piece size - a step setting, so on the project, not the computer.

RAM plan: U-Net 1.6 KB, StarDist 0.4 KB per pixel of the network's largest
input, once per job (`ImageAlgorithm::shared_ram_bytes`); measured
`joyful-pig` 1,653 MB at 1024², 6,411 MB at 2048² (1.55 KB per pixel).

## AI steps per thread and StarDist's candidates (2026-11-04)

`tests::tile_ram` now measures the AI steps too (`--features
libtorch-in-process`, stand-in models): what each keeps of the answer per
analysis thread, beyond the network (planned once per job) -

| Step | Before | Now (declared) |
|---|---|---|
| U-Net | 8 B/px (not declared) | 8 B/px |
| YOLOv5 | 24 B/px (not declared) | 24 B/px |
| Cellpose | 42 B/px (not declared) | 42 B/px |
| StarDist | 386 B/px (not declared: 6.5 GB on a 4096² tile) | 100 B/px |

StarDist kept a byte mask per candidate (every grid cell above the
threshold), now one bit per pixel; its suppression compared each kept
candidate with all candidates, now only with those in the grid cells its box
touches (the same result: `suppression_with_the_grid_keeps_what_comparing_all_kept`,
400 random squares × 20 rounds × 4 thresholds). Post-processing of a 2048²
tile of 24 px cells, flat probability 0.9 (590,000 candidates, 8,188 kept;
`bench_stardist_postprocessing`, release, alternated):

| Variant | Time | Peak RAM |
|---|---|---|
| Byte masks, all pairs (before) | 19.6-20.4 s | 1,494 MB |
| Bit masks, all pairs | 20.0-23.6 s | 271 MB |
| Bit masks, grid (now) | 7.9-8.6 s | 280 MB |

The step picker's RAM line (one `DetailSection`): generated UI code 58.63 →
58.67 MB (+39 KB).

## Results files without file access from SQL (2026-11-08)

A shared results file could read local files through a view
(`read_text('~/.ssh/…')`). Now every results file is locked down right
after opening: no file access from SQL except its `<file>.export/` folder
(the Parquet export goes there first, then is moved). Release builds of the
same tree, alternated, 10 s apart, 3 rounds; the 1.7 GB results file
(`tests/20260831_Uptake1_Exp0706_PH1.evadb`, a copy), 22 cores:

| Variant | Open + close (×200) | CPU per open | Peak RAM |
|---|---|---|---|
| Before | 11.4-11.8 ms | 13.6-14.0 ms | 41-43 MB |
| Lock-down (now) | 11.3-12.0 ms | 13.5-14.4 ms | 42-43 MB |
| + refusing files with views (dropped) | 12.0-12.5 ms | 15.0-15.6 ms | 44-45 MB |
| + refusing files with views or macros (dropped) | 21.2-22.2 ms | 29.7-30.4 ms | 38-39 MB* |

\* That run's baseline was built in another folder (30-34 MB): peak RSS
counts the executable's pages, so builds from different folders differ by
~9 MB - compare builds of the same tree only.

| Parquet export, 1.6 GB written | Before | Now | CPU | Peak RAM |
|---|---|---|---|---|
| Into a folder on the same disk | 5.33-5.88 s | 5.25-5.84 s | 24-28 s both | 5.8-8.7 GB both |
| Onto another file system (`/dev/shm`) | 5.65-6.00 s | 6.10-6.32 s (+0.4 s: copied, not renamed) | 27-31 s both | 7.6-9.9 GB both |

The Parquet export's peak (DuckDB's own buffers, up to its share of the RAM)
was high before already - not changed here.

## Profile measurements: results format 2 (2026-11-08)

`measurements.position` and `measurement_info.profile` (for the Sholl
profile) - one more, almost always NULL, column per measurement row. A
throwaway example exporting 20 images × 5000 objects × 5 per-object values
(500k measurement rows plus the objects); the baseline built from the commit
before in a worktree, alternated, 10 s apart, 4 rounds:

| Variant | Export | CPU | Peak RAM |
|---|---|---|---|
| Format 1 (before) | 1.33-1.37 s (median 1.335) | 2.74-2.85 s | 457-461 MB |
| Format 2 (now) | 1.34-1.42 s (median 1.365) | 2.79-2.84 s | 452-459 MB |

CPU and peak RAM unchanged; the wall time within the runs' spread (~2 %).

## Charts › Profile (the Sholl profile chart, 2026-11-09)

Opening results: one more query (the profile measurements; whether the
file has the profile columns is checked once and cached). On the 1.7 GB
reference results (format 1, a copy), release, 7 runs: open 12-18 ms,
the columns 22-45 ms (both unchanged paths), `profile_columns` 1.0-2.0 ms
(median 1.45). Once per results opened - never during an analysis.

Generated UI code (`evanalyzer_gui_slint` `main.rs`, debug): 59 439 919
bytes before, 59 935 587 after (+496 KB, +0.83 %) - the Profile tile and
settings, the chart's curve / marker / cards layers and the export
dialog's Profile section. The pickers are plain ComboBoxes and the "A
line per" box is shared with Over time (an InkMultiSelect each cost
24 KB more).

## Measure Track Motion and the tracks it measured (2026-11-09)

Old = 853d8a9c (motion computed when the results are read: path, distance,
speed, straightness), new = the step stores 16 values per track and the
results only read them. Datasets from `make_time_series` (generated with
the new build): large = 96 images × 48 time points, 6.56M objects, 144,000
tracks (971 MB); small = 8 images × 48 time points, 73,000 objects, 1,600
tracks (13 MB). "+step" = Measure Track Motion run for all three classes.
22 cores, alternating order, 8-10 s pauses, median of 5-7.

```sh
cargo build --release -p evanalyzer_core --example make_time_series --example bench_track_motion
cargo build --release -p evanalyzer_app --example bench_time_course
./target/release/examples/bench_track_motion <copy.evadb> --class 1 [--id motion_02] [--no-write]
./target/release/examples/bench_time_course <db.evadb> --iters 5 --case 13|14|15
```

The step itself (one class; peak RSS mostly DuckDB's cache of the file):

| Dataset | Time | Rows | Peak RSS |
|---|---|---|---|
| small, class 1 | 70 ms | 10,256 | 49-64 MB |
| large, class 1 | 4.5-4.7 s | 921,149 | 730 MB |
| large, class 1, without the write (`--no-write`) | 3.5 s | - | 555 MB |
| for comparison: Track LAP, large, class 1 | 6.2 s | - | 848 MB |

Reading (ms / peak RSS of the query process):

| Case | Dataset | Old | New |
|---|---|---|---|
| 14 tracks CSV | large | 1,119-1,173 / 468 MB | 686-735 / 250 MB (no motion columns) |
| 14 tracks CSV | large+step | 1,138-1,160 / 476 MB | 1,111-1,143 / 314 MB (16 motion columns) |
| 15 Tracks, Full | large | 920-927 / 385 MB | 553-554 / 212 MB |
| 15 Tracks, Full | large+step | 925-933 / 392 MB | 843-866 / 234 MB |
| 14 tracks CSV | small | 45-46 / 93 MB | 23-25 / 45 MB |
| 14 tracks CSV | small+step | 45-53 / 91 MB | 33-37 / 48 MB |
| 15 Tracks, Full | small+step | 28 / 93 MB | 24-25 / 56 MB |
| 13 one image's tracks | small | 4.0-4.2 / 47 MB | 4.0 / 49 MB |
| 13 one image's tracks | small+step | 4.1-4.3 / 47 MB | 5.0-5.5 / 51 MB |
| 13 one image's tracks | large+step | 15.0-15.7 / 70 MB | 19.3-21.1 / 81 MB |

Without the step nothing is slower (the path isn't computed any more).
With it, one image's tracks cost about 1 ms (200 tracks) to 5 ms (1,500
tracks) more: their stored values and drift, read in one query
(`has_track_motion` is asked once per opened file).

## Results › Trees: opening results (2026-11-09)

Whether to offer Trees (traced neurons) is read off the relations the
column list reads anyway - now cached per opened file. Worst case: the
1.7 GB reference results (a copy) with a parent on each of its 5 576 165
objects, release, 7 runs: the columns 69-89 ms (as before, they read the
relations), has_tracks 0.8-1.1 ms, has_trees 1-2 µs. First tries: a grouped
query 29-41 ms, an EXISTS with list_has_any 45-67 ms - both dropped.

## Color to Grayscale (2026-11-11)

New command, one pass per pixel (rayon), output plane 4 B per tile pixel
(measured by `tests::tile_ram`). A 2048² colour tile, median of 15 (release,
22 cores), Color Deconvolution for comparison:

| | 22 threads | 1 thread |
|---|---|---|
| Color to Grayscale (Brightness) | 2.1 ms | 12.2 ms |
| Color Deconvolution (H-DAB) | 9.6 ms | 108.5 ms |

Nothing else in an analysis changed. The viewer shows a colour image's three
curves only while its colours are linked (one more path per curve on that
image; gray images unchanged).

## Morphological Transform: centred ellipse, label-aware, own padding (2026-11-11)

Fixes: the Ellipse kernel was centred half a pixel off (Open/Close shifted
objects), even kernel sizes are rejected, and on the label map every class is
transformed as its own mask (before: the window min/max let the class numbers
decide where two classes touch). With one class (the usual case after a
Threshold) the plain min/max run as before; the class check is fused into the
padding copy (own constant padding: no fill pass for a 0 constant, rows copied
on one thread - copying them in parallel was faster in wall time but cost
+7-19 % CPU, contended page faults).

Command alone on a synthetic Threshold map (disks every 24 px), release,
22 cores, old/new built in the same worktree and target dir, alternated, a
fresh process per case (temporary harness, not in the repo). Kernel 3:

| Case | 1 thread wall, old → new | 22 threads CPU, old → new | Peak RSS |
|---|---|---|---|
| 1024² Dilate Box, one class | 4.87 → 4.88 ms | 12.3 → 12.0 ms | 44 / 44 MB |
| 2048² Dilate Box, one class | 25.3 → 25.4 ms | 46.8 → 45.8 ms | 127 / 127 MB |
| 2048² Erode Cross, one class | 25.5 → 25.6 ms | 67.2 → 65.6 ms | 127 / 127 MB |
| 2048² Close Box, one class | - | 86.0 → 82.3 ms | 127 / 127 MB |
| 4096² Close Cross, one class (a slide tile) | - | 614 → 623 ms | 455 / 455 MB |
| 2048² Dilate Ellipse 3 | 80.8 → 26.1 ms | 154 → 53 ms | allocated 16.1 / 16.0 MB |
| 4096² Open Ellipse 7 | - | 8339 → 1365 ms | 327 / 326 MB |
| 2048² Close Box, two classes | 44.8 → 80.2 ms | 82 → 183 ms | allocated 48 → 20 MB |

Ellipse: 3-6× faster (the kernel's set pixels listed once instead of a
bounds-checked `get_pixel` per kernel pixel); its result differs on purpose
(the fixed kernel). Its process RSS was up to +16 MB at 2048² after 15
back-to-back runs, but one run allocates the same (counting allocator) - glibc
keeping freed blocks, not memory the command uses. Close with two or more
classes is ~2× the CPU (each class closed as its own 1-byte mask; correct per
class, before the class numbers decided) and needs less RAM.

## Grow Regions (2026-11-13)

New whole-image command: a region per seed, each seed flooded on its own
within its reach (`max_distance`), a stop level per seed. Release, 22 cores,
alternated, 10 s apart, results identical in every run (rows hash).

Spot pipeline, `bench_pipeline --images 200 --size 2048 --spots 5000
--spot-size circle|grow`: blur, Find Maxima (5 × noise), Extract Objects
(~12,300 maxima per image), then each spot's area from Draw Circle (10 px) or
Grow Regions (half maximum, reach 15 px, separate). 21 threads:

| Spot area from | Wall | CPU | Peak RSS |
|---|---|---|---|
| Draw Circle | 37.7-38.8 s | 177-183 s | 3.92-4.25 GB |
| Grow Regions, first version | 59.8-76.3 s | 559-676 s | 3.80-4.25 GB |
| Grow Regions, faster flood (packed queue, bordered grid, ring rows only) | 54.9-68.7 s | 471-574 s | 3.90-4.69 GB |
| Grow Regions, groups split at 1024² (taken) | 47.3-47.7 s | 391-404 s | 3.69-3.74 GB |
| Same, groups split at 512² | 48.1-48.7 s | 416-422 s | 3.82-3.99 GB |
| Grow Regions, reach 8 px (faster flood, one piece up to 4096²) | 57.6 s | 376 s | 4.38 GB |
| Grow Regions, reach 1 px (no growth: the step's own cost) | 40.1 s | 170 s | 4.00 GB |

The images' spots are flat disks far above the half maximum, overlapping into
blobs: nearly every flood fills its whole reach (~700 pixels) - a worst case;
a Gaussian spot stops at its half maximum after a few dozen. The cost grows
with the pixels grown (~reach²). One image alone (one thread): 0.7-0.85 s for
12,300 seeds; 21 images at once took twice that while each worker held its
image's 64 MB of arrays (one group over the whole image), hence the 1024²
split.

Whole slide, `bench_whole_slide tests/haut --cells voronoi|grow` (blur, Otsu,
106,209 objects, then cells from Voronoi radius 50 px or Grow Regions reach
50 px from the objects), 21 threads:

| Cells from | Wall | CPU | Peak RSS |
|---|---|---|---|
| Voronoi | 18.2-18.3 s | 220-223 s | 7.14-7.22 GB |
| Grow Regions, first version | 30.6-30.7 s | 276-278 s | 9.06-9.55 GB |
| Grow Regions, seeds 1024 px across or more kept as they are (taken) | 22.4-22.7 s | 178-182 s | 7.42 GB |

The first version grew Otsu's tissue-sized objects too: one seed's window
covered most of the slide. `tests::whole_image_ram` (now seeded from the
cells, the tissue-sized one among them): 0.57 bytes per pixel of a larger
slide (limit 1).

### Grow Regions - optional Gaussian smoothing (2026-11-13)

Setting `smoothing` (None / Gaussian σ): each window is read with a margin of
the kernel's radius and convolved there (identical to smoothing the whole
image first). Old build (HEAD) and new build (HEAD + this change only),
alternated, 10 s apart, 21 threads; other sessions were compiling at times,
so single runs scatter. Smoothing off gave the old rows hash in every run.

| Benchmark | Old | New, smoothing off | New, σ = 1 px |
|---|---|---|---|
| Spots 200 × 2048² (`--spots 5000 --spot-size grow`), wall | 28.6-35.6 s | 29.3-32.6 s | 29.5-34.8 s |
| same, CPU | 243-286 s | 241-266 s | 253-273 s |
| same, peak RSS | 4.38-4.62 GB | 4.39-4.63 GB | 4.40-4.57 GB |
| Spots 200 × 1024² (`--spots 1250`), wall | 7.63-7.76 s | 7.60-7.86 s | 7.64-9.82 s |
| same, CPU | 52.8-54.1 s | 54.0-54.9 s | 54.3-65.7 s |
| same, peak RSS | 2.34-2.53 GB | 2.49-2.54 GB | 2.41-2.60 GB |
| Whole slide `tests/haut --cells grow`, wall | 20.4-23.1 s | 20.2-21.0 s (one 28.7 s) | 21.0-21.9 s (one 30.5 s) |
| same, CPU | 162-190 s | 167-170 s (one 221 s) | 170-174 s (one 199 s) |
| same, peak RSS | 7.36-7.52 GB | 7.40-7.45 GB | 7.59-7.76 GB |

Smoothing on costs up to ~25 % on the small spot images (each seed group's
window is convolved, overlapping margins included) and ~0.25 GB more peak on
the slide (raw values + row pass per window, 16 bytes per window pixel, up to
1024² windows on 21 workers) - only when it is switched on.

### Grow Regions - growing through the pipeline's image or a memory slot (2026-11-16)

Setting `growth_channel`: the pipeline's image at the step (the default), an
image channel, or a memory slot. Grow Regions runs after every tile command
(regions cross tile borders), when the pipeline's image and the memory slots
are gone: for the step's image or a slot, the tile pass keeps it per tile at
the step's place (a reference, copied only if a later tile step changes the
image) until Grow Regions has read it. Old build (4d041b78) and new build
(c5ae0d47 + `--grow-source`), alternated, 10 s apart, two runs each, 21
threads. Image channel gave the old rows / object hashes in every run; step
and memory the same hashes as each other (the blurred image). The first
2048² round ran while other sessions loaded the computer (~52 s); the rows
below are the quiet re-run.

| Benchmark | Old | Channel | Pipeline step | Memory slot |
|---|---|---|---|---|
| Spots 200 × 2048² (`--spots 5000 --spot-size grow`), wall | 29.2-29.6 s | 29.3-30.4 s | 29.8 s | 28.8-29.0 s |
| same, CPU | 244-250 s | 238-244 s | 244-246 s | 229-235 s |
| same, peak RSS | 4.39-4.67 GB | 4.34-4.52 GB | 4.45-4.62 GB | 4.38-4.66 GB |
| Spots 200 × 1024² (`--spots 1250`), wall | 10.8-11.3 s | 10.5-11.6 s | 10.8-11.2 s | 11.6-13.2 s |
| same, CPU | 73-80 s | 72-73 s | 70-75 s | 75-86 s |
| same, peak RSS | 2.38-2.39 GB | 2.15-2.36 GB | 2.24-2.51 GB | 2.12-2.19 GB |
| Whole slide `tests/haut --cells grow`, wall | 31.1-32.7 s | 29.9-31.7 s | 31.2-32.0 s | 31.3-32.0 s |
| same, CPU | 290-328 s | 275-310 s | 302-312 s | 298-312 s |
| same, peak RSS | 7.38-7.43 GB | 7.38-7.41 GB | 7.68-7.71 GB | 7.64-7.71 GB |
| Same slide, `--max-threads 4 --max-ram 6000`, wall | 44.1-50.2 s | 43.9-45.4 s | 44.4-45.5 s | 44.2-45.1 s |
| same, CPU | 123-150 s | 121-124 s | 126 s | 125-126 s |
| same, peak RSS | 3.54-3.61 GB | 3.74-3.92 GB | 3.64-3.70 GB | 3.45-3.53 GB |
| same, spill peak | 6.09 GB | 6.09 GB | 7.10 GB | 7.10 GB |

The channel costs what it did. The step's image or a slot: no measurable
difference on the small images; on the slide every tile's kept image waits
for Grow Regions - ~0.3 GB more peak with 21 threads, with a RAM limit the
same peak and ~1 GB more spilled to disk.

### Wavelet Spots - first level, noise from the finest level, output (2026-11-16)

New settings `first_level`, `noise` (Per Level / Finest Level) and `output`
(Product / Intensity); the defaults are the paper's as before. Old build
(9ae558f9) and new build, both with `bench_pipeline --wavelet MODE --blurs 0`
(Wavelet Spots only, 3 levels, no objects after it), alternated, 10 s apart,
8 threads. With the spot pipeline after it (`--spot-size circle`, 5.49M
objects) old and new gave the same rows hash.

| Benchmark | Old | New: Per Level, Product | Finest Level | Intensity | First level 2 |
|---|---|---|---|---|---|
| 200 × 2048², wall | 4.44-4.69 s | 4.37-4.42 s | 3.08-3.16 s | 4.40-4.48 s | 3.59-3.86 s |
| same, CPU | 33.3-35.7 s | 33.4-33.8 s | 23.1-23.4 s | 34.0-34.2 s | 27.2-27.5 s |
| same, peak RSS | 943-949 MB | 927-934 MB | 929-946 MB | 925-944 MB | 909-921 MB |
| 3 × 12288² (4096 tiles), wall | 2.66-2.82 s | 2.65-2.83 s | 1.82-1.85 s | | |
| same, CPU | 18.3-19.5 s | 18.3-18.7 s | 12.1-12.2 s | | |
| same, peak RSS | 3.62-3.68 GB | 3.62-3.68 GB | 3.62 GB | | |

The defaults cost what they did. Finest Level computes one median instead of
one per level (-30 % CPU), first level 2 skips level 1's median; Intensity's
root per kept pixel doesn't show.

**Less RAM (same day):** 12 → 8 bytes per tile pixel (measured 8.03). The
convolution's column pass runs in place, keeping only the last `reach + 1`
rows of the row pass (`convolve_separable_rolling`); the noise's median and
MAD come from a radix select over the plane computed on the fly
(`median_and_mad_streamed`, 2 passes each, branchless) instead of a copy.
Bit-identical: the spot pipeline (`--spot-size circle`, 20 images, 550,708
objects) gave the old rows hash. Old build (9ae558f9) against the new one,
alternated, 10 s apart, 8 threads:

| Benchmark | Old | New: Per Level | New: Finest Level |
|---|---|---|---|
| 200 × 2048², wall | 4.64-4.78 s | 4.18-4.49 s | 3.09-3.31 s |
| same, CPU | 35.7-36.9 s | 32.3-33.8 s | 23.2-23.8 s |
| same, peak RSS | 935-974 MB | 819-842 MB | 826-857 MB |
| 3 × 12288² (4096 tiles), wall | 2.71-2.94 s | 2.41-2.52 s | 1.70-1.74 s |
| same, CPU | 19.1-20.2 s | 15.7-18.1 s | 11.3-11.8 s |
| same, peak RSS | 3.65-3.75 GB | 3.24-3.30 GB | 3.15-3.24 GB |

Two tries before were rejected: column strips of 16 (-15 % RAM but +17 %
time on 2048²: short loops, the mirrored rows found once per strip) and
the radix select with branches on the sign and on "below the bucket" (+20 %
time: mispredicted on a wavelet plane's random signs).

## Exports of 100,000 images: no path list per page, grouped export in blocks (2026-11-18)

The audit's export items (2026-10-27), now measured on 100,000 images.
Data: core `bench_export --object-size 12` with `--images 100000
--objects-per-image 40` (4M objects, 1.9 GB file), `--images 4000
--objects-per-image 1000` (4M objects, the 2026-10-28 file) and `--images
100 --objects-per-image 2000`. `bench_results_export` (app example) as on
2026-10-28: every image, columns Count, Area, Intensity avg (channel 0),
Circularity, aggregations Avg + Median, one export per process, old and new
alternated with 10 s between runs, 2 runs each (22 cores).

What changed:
- An export of all images put every enabled image's path into each
  20,000-row page's SQL (`image_rel_path IN (...)`, ~4 MB at 100,000
  images, parsed with every page) - now a condition on the `images` table
  (`ImageSelection::Enabled`); a picked list of images stays a list.
- Grouped by image collected every row in memory before writing (a
  non-constant-memory XLSX sheet on top), and each page aggregated every
  object from its cursor to the end (only a lower bound) - ~pages² / 2
  aggregations. Now blocks of images (≈ 20,000 rows: images × classes)
  by range (`image_rel_path BETWEEN first AND last`), each object
  aggregated once, each block written as it comes (CSV, constant-memory
  XLSX).

| Export | Images | Old: wall / CPU / peak RSS | New |
|---|---|---|---|
| List of all objects, CSV | 100,000 | 131-132 s / 162-163 s / 1.33 GB | **15.0 s / 45-46 s / 1.20-1.22 GB** |
| Grouped by image, CSV (2.2M rows) | 100,000 | 165-187 s / 633-696 s / 4.6 GB | **7.7-7.8 s / 20 s / 556-612 MB** |
| Grouped by image, XLSX (over the sheet's row limit) | 100,000 | refused after 167-187 s, 5.2 GB | refused after 7.9-8.0 s, 558-575 MB ("export it as CSV") |
| List of all objects, CSV | 4,000 | 16.5 s / 41-42 s / 1.15 GB | 12.0-12.4 s / 39-40 s / 1.14 GB |
| Grouped by image, CSV | 4,000 | 0.8 s / 5.6-5.7 s / 638-671 MB | 0.4 s / 2.4-2.5 s / 430-440 MB |
| Grouped by image, XLSX | 4,000 | 1.5-1.6 s / 6.3 s / 758-771 MB | 1.0 s / 3.0 s / 426-433 MB |

100 images (10 runs each, alternated; the old code built in the same tree -
a baseline built from a separate worktree had ~5 MB less RSS for the same
code, so the same-tree build is the fair comparison):

| Export, 100 images | Old: CPU / peak RSS (mean) | New |
|---|---|---|
| List of all objects, CSV | 630 ms / 183.5 MB | 632 ms / 181.5 MB |
| Grouped by image, CSV | 144 ms / 92.8 MB | 146 ms / 91.5 MB |
| Grouped by image, XLSX | 167 ms / 94.5 MB | 158 ms / 91.6 MB |

- The files are the same: CSVs byte-identical (100,000-image grouped CSV:
  2,200,001 lines), XLSX the same value and format in every cell (only the
  strings are written inline instead of in the shared-strings table).
- The 100,000-image file took 11 min to write with `bench_export` (4,000
  images, same objects: 1.5 min) - the results writer has a cost per image;
  not looked into.

## Viewer and startup: work done once, RAM given back (2026-11-18)

Twelve changes, old (`b5ccf044`) and new build alternated, 10 s pauses,
2 rounds each. The viewer numbers come from
`bench_viewer_interactions` (in `crates/gui/src/editor/viewport_worker.rs`):
the real dispatch with the workers simulated on one thread, so CPU time is
the sum of all workers. A drag frame takes its task, then the next move
arrives (as when dragging faster than the render). Every step prints a hash
of the sharp view and the overview: **identical in the old and the new build
in every step on every image**.

```bash
EVANALYZER_BENCH_IMAGE=<image> [RAYON_NUM_THREADS=2] \
  cargo test --target x86_64-unknown-linux-gnu --release -p evanalyzer_gui \
  --lib bench_viewer_interactions -- --ignored --nocapture
```

Wall time in ms, old → new (22 threads / 2 threads):

| Image | Open ×5 | Contrast drag ×40 | Select channel ×10 | z step ×10 | Overview re-render ×30 |
|---|---|---|---|---|---|
| 2048², 16-bit, 1 ch | 164 → 126 / 239 → 216 | 261 → 110 / 720 → 370 | - | - | 18 → 0.1 / 64 → 0.1 |
| 2048², RGB 8-bit | 314 → 235 / 510 → 444 | 351 → 154 / 1106 → 494 | 90 → 37 / 270 → 120 | - | 26 → 0.1 / 89 → 0.1 |
| ND2 2424², 3 ch, 23 z, no pyramid | 516 → 306 / 791 → 628 | 183 → 52 / 577 → 194 | 50 → 12 / 139 → 46 | 1093 → 596 / 1524 → 1110 | 29 → 0.1 / 98 → 0.1 |
| `tests/haut` 9343 × 27143, 7 levels | 1509 → 1505 (22 thr.) | 243 → 41 | 56 → 10 | 1521 → 1466 | 85 → 0.1 |

RAM (RSS after trim, MB above the start): after the drag 2048² RGB 296 → 138,
ND2 283 → 217; after another project is opened (viewer emptied) 2048² u16
93 → 74 (2 threads 70 → 44), RGB 255 → 87, ND2 363 → 215, `tests/haut`
606 → 302 (caches now 0 + 0 MB, before up to their limit).

What did it:

- **Overview of an image without a pyramid** (V1): taken from the sharp
  view's level-0 cells when the fitted view's subsample divides the
  overview's step (bit for bit the old samples) - the file is decoded once
  for both workers; concurrent readers of one cell wait for each other.
  Tiles are keyed by the image file now.
- **Display changes** (V2): the sharp view first, the overview once no newer
  sharp render waits. **Same cells again** (V4): the assembled view reused,
  one cell not copied, the copy built straight into the shared buffer.
  **Histograms** (V6) counted again only when their pixels or axis change;
  an unchanged curve isn't posted to Slint again. **Overview with the same
  look** (V5, the software renderer's pan) is not blended again.
- **Stroke ends** (V3) take only the view's position: before, every visible
  channel was expanded to f32 (2048² RGB: 3 ms per stroke, 2 threads 6 ms).
- **Another project** (S2): tile and overview caches, the opened image and
  the workers' frame buffers freed.
- **Split view** (V7, `bench_split_overlay_steps`, 1.7 GB results file,
  4,500 objects): a selection step 1.35 → 0.3 ms (masks decoded once per
  object list).

The real app under Xvfb (Mesa software GL; window seen with `xdotool`, CPU
from `/proc/<pid>/stat`, separate `HOME`):
the start page's CPU after its first 20 s 172 % → 0.0 % (S1: the drift
stops); licenses parsed when About opens, not at startup (S3: startup phase
2 → 0 ms, idle RSS 213 → 210 MB). The GPU check runs when About's System
tab is shown (S4 - not measurable here, no NVIDIA driver). The last
project's "still there?" check waits at most 1.5 s at startup (S5 -
unit-tested with a slow answer; a share that is gone blocked the start
before until the system gave up).

Whole slide `bench_viewport_whole_slide`, `tests/haut`: tour 1264 → 1178 ms,
peak 560 → 505 MB - no step slower.

"Image references ×20" (the old stroke-end call, kept only for the
benchmarks) reads slower in the new build (2048² RGB 60 → 110 ms): the new
process keeps less freed memory, so the call's 50 MB of f32 meet fresh
pages. The object layer after an open is ~1 ms slower for the same reason
(page faults of its new buffer).

## Split view: an object's row on another List page (2026-11-18)

A click on an object in the split view selects its row also when another
List page holds it (the List turns to that page), and ↑ ↓ go on across
page ends. New results query `object_list_page_starts` (protocol 44): the
page starts before the object, from one `row_number()` over the object ids
of the List's filter. `bench_list_jump_to_object` (results controller
tests), 1.7 GB results file (`tests/20260831_Uptake1_Exp0706_PH1.evadb`,
copy), old and new build alternated, 2 rounds, 22 / 2 threads:

| Step | Old | New |
|---|---|---|
| 10 × next page | 276-339 ms | 280-317 ms |
| 10 × previous page | 286-350 ms | 291-344 ms |
| Click on an object 12,755 rows down | 1.2-1.4 ms (row not found, nothing shown) | 41-47 ms (CPU 310-370 ms, DuckDB's threads); page 26, its row selected |
| RSS after the click (above start) | +60-67 MB | +58-64 MB |

Paging is unchanged (the List's filter is now built in one place,
`list_query`, for its pages and an object's page). The arrow steps of the
benchmark ran on different rows in the two builds (page 1 vs page 26, other
images to show), so their times aren't comparable; across a page end an
arrow step costs one page read (~30 ms).

## Classes side by side per well and per folder (2026-11-24)

New: `get_grouped_by_image` with `transpond_table` and a grouping (Results
List "Classes as columns" per well / folder, the data export's Wells /
Folders side by side) - the normal per-(well, class) query, its rows put
side by side per well (`get_grouped_by_group_transposed`). Before, that
filter returned the normal rows. App example `bench_empty_groups --only
per-` (cases per-well / per-folder added), old = `9251cfde`, new = the
change, same dependencies, both alternated (old, new, new, old) with 10 s
between runs, median of 5 per query (22 cores). Columns Count, Area,
aggregations Avg + Sum, every class.

| Query (ms) | 1776 images, 21 classes (1.7 GB) old / new | 2 images × 1.5M objects (1.2 GB) old / new |
|---|---|---|
| per well, normal, first page | 43.3, 41.2 / 44.9, 41.5 | 35.9, 35.7 / 35.0, 37.0 |
| per well, normal, every page | 45.3, 42.6 / 45.7, 45.2 | 35.3, 35.6 / 35.3, 34.9 |
| per well, side by side, every page | (normal rows) 45.9, 44.5 / 45.0, 44.8 | (normal rows) 35.7, 35.8 / 36.5, 35.4 |
| per folder, side by side, every page | (normal rows) 41.0, 40.1 / 41.0, 42.2 | (normal rows) 34.2, 34.5 / 36.8, 35.4 |
| per image, normal, every page | 85.3, 86.2 / 83.1, 88.0 | 24.6, 25.0 / 24.8, 23.9 |
| per image, side by side, every page | 48.5, 48.5 / 48.1, 50.7 | 28.2, 26.5 / 27.3, 26.6 |
| peak RSS of the process (all queries) | 358, 370 / 344, 355 MB | 259, 270 / 258, 266 MB |

- The unchanged queries (normal per well / folder / image, per image side
  by side) take the same time - differences within the run-to-run spread.
- Side by side per well costs what the normal per-well query costs (111
  wells instead of 2331 well-class rows; 2 instead of 44): the placing
  side by side is free next to the query.
- Not covered: the GUI's List and the export writer around the query
  (the query is their work); a weak computer.

## Project exports (`export run`) of 100,000 images: images by a condition, per-image rows in blocks (2026-11-25)

The new exporter (`exports/local/table.rs`) sent every image's path with
each 20,000-row page and paged the per-image rows by a cursor - what the
old exporter stopped doing on 2026-11-18. Now `ListFilter::images` /
`GroupedByImageFilter::images` are an `ImageSet` (all, enabled, listed, a
block of enabled images; protocol 59): all images of a scope go by a
condition, a row per image is read block of images by block. Data: core
`bench_export --images 100000 --objects-per-image 40 --object-size 12`
(4M objects, 1.9 GB) and the real `20260831_Uptake1` file (1776 images,
5.5M objects, 1.7 GB); release CLI `export run`, CSV, one export per
process, wall time and the process's peak RSS (22 cores; before = the
build of 34bb18e1, one run each).

| Export, 100,000 images | Before | After |
|---|---|---|
| Per image, all images (2.2M rows, Avg + Median) | 121 s / 1.55 GB | **10.3 s / 652 MB** |
| Per image, included images, with empty classes | 146 s / 1.49 GB | **4.9 s / 402 MB** |
| Objects, all images (4M rows) | 141 s / 720 MB | **11.8 s / 500 MB** |
| Objects, included images, 2 classes | 14.3 s / 536 MB | 1.8 s / 362 MB |
| Per well + per folder | 2.4 s / 859 MB | 0.9 s / 642 MB |
| Objects + per image + per well, classes side by side | 56.7 s / 790 MB | 7.9 s / 585 MB |

| Export, real file (1776 images) | Before | After |
|---|---|---|
| Objects, all images (5.5M rows) | 23.7 s | 18.8-20.0 s |
| Per image (37,000 rows) | 0.30 s | 0.29-0.30 s |
| Per image, included, empty classes | 0.27 s | 0.19-0.23 s |
| Objects + per image, one file per well (222 files) | 3.1 s | 2.8-3.3 s |
| Coloc pairs, measurements, tracks | 5.4 s | 4.6-5.1 s |
| Plate, well grid, well list | 1.3 s | 1.3-1.5 s |

- The files are the same: every CSV byte for byte before and after (9 on
  the 100,000 images, 234 on the real file), every XLSX sheet's content.
- The same values as the old exporter (`ResultsSource::export`) on both
  files, compared cell by cell with the throwaway app example
  `compare_exporters` (removed with the old exporter): objects 4M + 5.5M rows, per image 2.2M + 37,212
  rows - all equal.
- Small results stay as they were (the real file's per-image tables:
  0.2-0.3 s).
- Not covered: a weak computer; XLSX at this size (over a sheet's rows).

## libtorch removed, the AI engine's own RAM on burn (2026-11-25/26)

**The AI engine's own RAM** (`AI_ENGINE_BYTES`, what the planner reserves
once for a job with an AI step). `evanalyzer_nn` example
`measure_engine_ram cpu|gpu`: a tiny U-Net (2 levels, 4 filters) through
`evanalyzer_nn::infer` on 64², so the growth is the engine itself; one
process per device, three runs each, 22 cores:

| Device | RSS after the first run | after ten runs |
|---|---|---|
| CPU (burn-flex) | +7.5-7.9 MB | +9.4-10.0 MB |
| NVIDIA RTX 3000 Ada (wgpu/Vulkan) | +380-420 MB | +380-420 MB |

Was 320 MB for every job (libtorch's libraries, ~280 MB). Now 16 MB on the
CPU plus 512 MB per GPU used (`ai_engine_bytes`; first 448 MB, raised after
later runs of the same measurement gave +400-490 MB, peaks up to 506 MB): a
computer without a GPU plans 304 MB less, one with a GPU ~210 MB more. The GPU part is the graphics
driver in the process (host RAM), not the GPU's own memory.

**libtorch, crates/ai and the burn-dispatch patch removed** (b08f48ff;
HEAD 1273124c already ran every model on burn). Release builds,
alternated, 10 s pauses:

| Case | Before | After |
|---|---|---|
| Startup (`--version`) | 11 ms, 31 MB | 10 ms, 32 MB |
| `bench_pipeline` 200 x 2048², 8 threads, pinned to the P cores (8 runs) | 7.06 s wall, 51.5 s CPU, 1193 MB | 7.15 s, 52.6 s, 1193 MB |
| `bench_pipeline` one 16384² image (tiled) | 1.227 s, 2026 MB | 1.217 s, 2052 MB |
| Program size (`evanalyzer`) | 276.50 MB | 276.40 MB |

The small images are 1-2 % slower in every series (two copies of the same
binary: 0.03 %). The analysis code is unchanged: same features and versions,
the patch put back changes nothing, `crates/core/src` from before (only the
`gpus()` / plugin-field edits, none in that path) gives the old instruction
count (perf, P cores: 5.430e11 vs 5.441e11) - code placement by the
compiler, not more work. Packages lose libtorch (CPU ~0.5 GB, CUDA ~2 GB).

## Cellpose-SAM on the GPU: one GEMM per Linear, f16 (2026-11-26)

A user run: Cellpose-SAM on burn/wgpu 98 s per image vs ~35 s with libtorch
on CUDA, same computer (NVIDIA RTX 3000 Ada Laptop). The log showed every
kernel in F32 and the MLP/qkv/proj matrix products as `m: 32`: burn's
`Linear` on `[B, 32, 32, C]` ran 32 products of 32 rows each instead of one
of 1,024. Fixed: an own linear layer over all rows at once (one GEMM), and
on the GPU the matrix products and convolutions in f16 (weights converted
once; LayerNorm, softmax, GELU, biases, residuals in f32).

`evanalyzer_nn` example `bench_cellpose_sam` (real `CellposeSam::infer`,
tiles and blending; one process, images after the first = steady state;
`nvidia-smi` sampled every 200 ms):

| Case | Variant | First image | Later images | vs Cellpose's f32 network (flows / prob. / flips) |
|---|---|---|---|---|
| 300 x 200 (2 tiles), GPU | before (f32, `m: 32`) | 23.5 s | 1.59 s | 3.3e-5 / 2.3e-6 / 0 |
| | f32, one GEMM | 22.4 s | 0.67 s | 2.9e-5 / 2.4e-6 / 0 |
| | f16, one GEMM | 21.1 s | 0.32 s | 2.0e-2 / 1.8e-3 / 1 of 60,000 |
| 1024² (25 tiles), GPU | before | 32.7 s | 20.1 s | 4.5e-5 / 2.7e-6 / 0 |
| | f16, one GEMM | 16.8 s | 4.1 s | 3.7e-2 / 3.2e-3 / 23 of 1,048,576 |
| 300 x 200, CPU (burn-flex, f32) | before | | 12.4-12.6 s | |
| | one GEMM | | 10.1 s | same |

The shipped libtorch model (bf16-rounded weights) was 1.8e-2 / 5.4e-3 / 61
flips from the f32 network at 1024² - f16 is as close. GPU busy 99-100 %
during the later images (batching tiles would gain little); GPU memory peak
6.8 → 6.2 GB. The first image costs ~12-20 s more in every process
(autotune + shader compilation + loading the 1.2 GB model) - open.
Test: `real_cpsam_in_f16_on_the_gpu_stays_within_the_bf16_rounding`.

## GPU cache on disk: autotune results and compiled kernels (2026-11-26)

Each process tuned (autotune) and compiled every GPU kernel again: a user
run of Cellpose-SAM took 50.8 s for the first image, 23 s for the next in
the same process. burn's `persistence` (CubeCL's own store, turso/SQLite)
keeps both in `<user folder>/cache/gpu` (`evanalyzer_nn::configure_gpu`),
keyed by GPU, operation/shape and CubeCL version - not the weights.

`bench_cellpose_sam … cells300x200-replicate 3 dgpu f16 [cache]`, separate
processes:

| Run | First image | Later images |
|---|---|---|
| no cache | 20.65 s | 0.31 s |
| cache, first run (empty) | 11.50 s | 0.34 s |
| cache, second run | 0.32 s | 0.32 s |
| cache, third run | 0.35 s | 0.32 s |

Cache size after Cellpose-SAM: 1.2 MB. Cost of the feature (126 more
crates): program 276.5 → 295.1 MB (+18.5 MB), resident at start +1.5-2 MB;
startup 11 / 12 ms; AI engine on the CPU +10 MB both; small images
(`bench_pipeline` 200 x 2048², P cores, 8 runs) 7.90 → 7.87 s, 1181 /
1180 MB; one 16384² image 1.259 / 1.277 s, peak RAM within the run-to-run
spread (1939-2286 MB both).

## StarDist and U-Net on the GPU: f16 from input to output (2026-11-26)

Both already ran their convolutions in f16 on the GPU (since the wire-up),
but converted the weights to f16 on every forward pass and every result
back to f32. Now the weights are converted once and the activations stay
f16 through the network (U-Net: norm statistics in f32). `bench_gpu_cnn`
(real models, `infer` with 2048² pieces, RTX 3000 Ada Laptop, images after
the first):

| Case | f32 | f16 before | f16 now | f16 now vs reference |
|---|---|---|---|---|
| StarDist 1100 x 600 | 0.239 s | 0.032-0.035 s | 0.027-0.028 s | prob. 9.4e-4, dist. 3.4e-2, 10 of 165,000 flips |
| StarDist 2048² | 1.62 s | 0.232-0.237 s | 0.200-0.208 s | |
| U-Net (romantic-shark) 1024² | 17.5 s | 0.391-0.397 s | 0.339-0.346 s | max 1.2e-2, 99 of 1,048,576 flips (vs the libtorch engine) |
| U-Net 2048² | 69.6 s | 1.60 s | 1.38 s | |

f32 on the GPU runs burn's direct convolution (no tensor cores) - 7-45x
slower. **Found:** the U-Net's 2048² piece needs a 2.2 GB buffer and
sometimes runs out of the 8 GB GPU's memory ("out of device memory",
before and after) - the engine then runs the image on the CPU. 1024² pieces
never failed (1.75 s at 2048², 512²: 2.56 s). Pieces are sized from the
computer's RAM, not the GPU's memory. **Fixed (same day):** running out of
GPU memory sometimes even hung CubeCL (GPU idle, no error) instead of
failing. Now a model seeing a limited neighbourhood gets pieces that need
at most half the GPU's memory (`pieces::fit_gpu`, the GPU's figure from
CubeCL: 8 GB → 1024², 16 GB → 2048²; same result up to float rounding);
an out-of-memory error is retried in smaller pieces (`run_fitting`) and
otherwise runs that one image on the CPU with the GPU kept (it used to be
given up for the whole analysis). Romantic-shark's size without
InstanceNorm on 4096², 2048² and 4096² pieces asked: 4.8 s per image, no
failure (before: hung or out of memory). InstanceNorm models keep their
pieces (they are part of the result).
Tests: `real_stardist_in_f16_on_the_gpu_stays_within_f16_rounding`,
`real_romantic_shark_in_f16_on_the_gpu_stays_within_f16_rounding`.

## Peak RAM overview - for the system requirements

The highest peaks measured so far, per activity. "Test process" numbers
are without the window; add the idle app (~210 MB, plus ~150 MB without a
graphics driver).

| Activity | Peak RAM | Measured | Where |
|---|---|---|---|
| App idle after start (AI not loaded) | 207 MB | 2026-10-19 | The real app above |
| Analysis of 50 images 2048², 1 / 2 / 4 threads | 226 / 326 / 499 MB | 2026-10-29 | Everyday images on a small computer |
| Script reading a CSV of 5.5M objects (345 MB) | 841 MB | 2026-12-14 | `read_csv` column by column |
| Script chart of 5.5M objects, two values | 1690 MB | 2026-12-14 | Script chart |
| Script table of 5.5M objects without a file (not in the app yet) | 767 MB | 2026-12-14 | The object list column by column |
| AI engine itself (burn), CPU / per NVIDIA GPU (driver) | +10 MB / +380-506 MB | 2026-11-26 | libtorch removed, the AI engine's own RAM on burn |
| Image viewer, whole slide, default caches | ~280 MB above start | 2026-10-17 | Image viewer |
| Image viewer, 2 threads, small caches | ~190 MB above start | 2026-10-17 | Image viewer |
| Viewer with a breakpoint tile compared | ~400 MB | 2026-10-18 | Breakpoint compare |
| Results views, 1.7 GB analysis (List, Plate, Charts, split) | 323 MB (test process) | 2026-10-17 | Results |
| Results views, 3.8M objects with masks (List, Plate, Charts, split) | 175 MB (test process) | 2026-10-23 | One drawing code, old vs new |
| Over time chart, 6.6M objects | 180-470 MB (query process) | 2026-10-21 | Time course |
| Time course export, 6.6M objects | 250-410 MB (query process) | 2026-10-21 | Time course |
| List export (a row per object), 6.6M objects, CSV | ~790 MB (query process) | 2026-10-21 | List export |
| List export, all objects of 100,000 images (4M), CSV | 1.20-1.22 GB (query process) | 2026-11-18 | Exports of 100,000 images |
| Grouped-by-image export, 100,000 images (2.2M rows), CSV / XLSX | 556-612 MB (query process; was 4.6 / 5.2 GB) | 2026-11-18 | Exports of 100,000 images |
| Per well / folder / image, classes side by side (1776 images; 2 images × 1.5M objects) | 344-370 / 258-270 MB (query process) | 2026-11-24 | Classes side by side per well and per folder |
| Project export (`export run`), 100,000 images: per image / objects, CSV | 402-652 MB / 362-500 MB (was 1.5 GB / 720 MB) | 2026-11-25 | Project exports of 100,000 images |
| Label images export: 300 images 2048² (52,000 objects); one image 40,000² with 1M objects | 88 MB (as the CSV of the same objects); 181 MB (query process) | 2026-12-28 | Label images export |
| Tracks: one image's tracks (1500 tracks) | ~60 MB (query process), ~1 MB kept | 2026-10-21 | Results › Tracks |
| Track export, a row per track (144,000 tracks) | ~410 MB (query process) | 2026-10-21 | Results › Tracks |
| Tracks, Full: every track's row (144,000 tracks) | ~300 MB (query process) | 2026-10-21 | Results › Tracks |
| Measure Track Motion, 144,000 tracks (6.56M objects) | ~770 MB | 2026-11-09 | Measure Track Motion |
| Track LAP, 2.6M objects of a class | ~850 MB | 2026-11-09 | Measure Track Motion |
| Cellpose-SAM, one 1024² image, CPU | ~1.9 GB | 2026-10-19 | AI models |
| Running a pipeline: 200 images 2048², 8 threads | ~1 GB (1.05 GB with masks) | 2026-10-23 | Object masks in the results |
| Preview while debugging, one 2048² / 8192² image (Stops, stepping) | 143-168 MB / 1.33-1.39 GB (test process; as without breakpoints since label maps are shared, was +30-40 / +200-240 MB) | 2026-12-12 | Breakpoints for steps and script lines |
| Script editor, whole slide (9343×27143, 5 channels), Auto preview: 6 % / 18 % zoom | ~5.2-5.3 GB / ~2.7-2.8 GB (64 GB computer, up to 15 tiles; 350 / 590 MB with Auto preview off) | 2026-12-13 | Typing in the code editor |
| Running a pipeline: 50 images 2048², 8 threads, with the z columns | 860-963 MB | 2026-10-25 | 3D-ready results |
| Image viewer, whole slide, after the 3D viewer changes (2D) | 260-275 MB (test process) | 2026-10-25 | 3D viewer |
| Orthogonal views of a z-stack (57 planes, 256²) | +66 KB kept | 2026-10-25 | 3D viewer |
| 3D view of a z-stack | +16.8 MB per 8-bit / 33.6 MB per 16-bit channel at most (Fly Brain: 11.2 MB) | 2026-10-25 | 3D view |
| Propagation, one 67 MP image (8192²) | 1.55 GB (test process) | 2026-10-22 | Propagation |
| Relate Objects, 416,000 spots in 42,000 cells | 577 MB (test process, 475 MB of it the objects) | 2026-10-23 | Relate Objects |
| Writing results: 1776 images × 2150 objects | ~2.4 GB (2.56 GB with masks) | 2026-10-23 | Object masks in the results |
| App idle, project open: software / Skia / FemtoVG-wgpu renderer | 79 / 127 / 142 MB | 2026-11-19 | Renderers |
| App with a 5-ch z-stack zoomed and panned: software / Skia / FemtoVG-wgpu | 365 / 413 / 440 MB | 2026-11-19 | Renderers |
| Writing results: 1776 images × 2150 objects, 6 channels with intensity spread | 2.57-2.64 GB (gray values only; 3.12-3.27 GB with normalized copies) | 2026-10-24 | Intensities in gray values only |
| Running a pipeline with intensity spread: 200 images 2048², 8 threads | 1.1-1.16 GB | 2026-10-24 | Measurement storage and object intensity spread |
| Expand Without Overlap, 42,000 objects on 8192², margin 8 / 100 px | 255 / 861 MB (test process; 100 px measured before the smaller feature transform) | 2026-10-24 | Expand Without Overlap |
| Measure Object Neighbors, 42,000 objects on 8192², expand until adjacent | 925 MB (test process) | 2026-10-24 | Measure Object Neighbors |
| Whole slide (5 channels, 21 tiles, 99,473 objects), performance-check project | 7.8-8.3 GB (was 9.1-9.2 GB) | 2026-10-24 | Reproducible runs and the whole slide |
| Measure Texture, 8192² image + 74,529 objects | 603 MB (test process, ~520 MB of it the test image) | 2026-10-24 | Measure Texture |
| Results views, 5.6M objects, measurement columns (plate, per image, list, histogram) | 113-228 MB (query process) | 2026-10-24 | Measurement storage and object intensity spread |
| Making the time series dataset (6.6M objects) | 2.4 GB | 2026-10-21 | `make_time_series` |
| Running a pipeline: 6 images 12288² (54 tiles), 8 threads | 4.5-4.6 GB | 2026-10-25 | One shared image reader |
| Wavelet Spots only: 200 images 2048² / 3 images 12288², 8 threads | 819-842 MB / 3.24-3.30 GB (was 935-974 MB / 3.65-3.75 GB) | 2026-11-16 | Wavelet Spots |
| Reading a 3-channel ND2 2424² with a max projection of 23 z | ~390 MB (test process) | 2026-10-25 | One shared image reader |
| Whole slide (5 channels, 21 tiles, 99,441 objects), performance-check project | 7.41-7.91 GB (was 8.25-8.29 GB) | 2026-10-25 | scopeio 0.0.0-alpha.2 |
| Pixel classifier with certainty, one 512² tile (20 features, 50 trees) | +62 MB (1 thread) / +104 MB (22 threads) above the test process (was +141 MB) | 2026-10-27 | Pixel classifier: class and certainty in one pass |
| Prediction overlay tiles in the editor | 512 KB per 512² preview tile | 2026-10-27 | Prediction overlay: drawing it |
| Trained forest / MLP in a run, 16 tiles 512² on 8 threads | +42-56 MB / +41-52 MB above the test process (was +5.9 GB / +3.9 GB) | 2026-10-27 | Trained models in a pipeline run |
| Undo history, 100,000 images, 100 steps | +1 MB (other edits) / +960 MB (edits of an image) (was +23.9 GB) | 2026-10-27 | Undo history on a large project |
| Undo history with the budget, 100,000 images, drawing | budget (Auto: 32 MB-1 GB, e.g. 510 MB on 8 GB / 4 cores); 256 MB: +288 MB | 2026-10-27 | Undo history on a large project |
| Results actions, 1.7 GB results file | 213-270 MB (test process; was 215-394 MB) | 2026-10-27 | Results views: queries off the UI thread |
| Whole slide 9343 × 27143, 5 channels (`tests/haut`, 212,413 objects), 4 or 21 threads | 7.4-7.6 GB; with 6 GB available it overruns them (OOM) | 2026-10-28 | Whole slide: the cache budget in the tile merge |
| Same slide, one cache budget for the merged tiles (a), 4 threads with ~4 / ~6 GB available | 3.5-3.6 / 5.3-5.4 GB (was 5.4-5.5 / 5.9-6.3 GB) | 2026-10-28 | Whole slide: one cache budget for the merged tiles |
| Exports of 4,000 images / 4M objects: grouped by image, list CSV | 0.65-0.73 GB / 1.1 GB | 2026-10-28 | Exports of a 4,000-image batch |
| Parquet export of a 1.7 GB results file (1.6 GB written), 62 GB computer | 5.8-9.9 GB (DuckDB's buffers) | 2026-11-08 | Results files without file access from SQL |
| Whole slide `tests/haut` with Measure Object Colocalization, cells covering the slide, 21 threads | 8.0-8.2 GB (was 11.0 GB) | 2026-10-28 | Measure Object Colocalization: one object at a time |
| Results window, switching between 4M-object results files | ~50 MB after closing each (was +250 MB per file opened) | 2026-10-28 | Results files closed when unused |
| Whole slide `tests/haut` + coloc, automatic threads, ~4 GB free | 2.97-3.22 GB (was 4.31-4.41 GB, and 3.6-3.9 × slower) | 2026-10-28 | RAM rework step 2 |
| Classifier fit, 300,000 samples × 31 features, 1 thread: forest / k-NN | 254 MB / 193 MB (was 306 / 230 MB) | 2026-11-30 | Classifier training: the held-back check |
| Three 4M-object results files open at once, 8 GB computer (simulated) | 2.43-2.45 GB (was 2.68-2.71 GB); DuckDB at most 2 GB in all | 2026-10-28 | RAM rework step 3 |
| Whole slide `tests/haut` + coloc with `--max-ram 8192` / `--max-ram 4096` (real CLI) | 5.30 GB / 3.47 GB | 2026-10-29 | --max-threads, --max-ram |
| A deep-learning model after an analysis | released: +1 MB (was +764 MB for ~400 MB of weights on two devices, until the app ended) | 2026-10-28 | RAM rework step 5a |
| Track LAP / Kalman / Overlap, 432,575 objects (16 images × 48 frames) | 203 / 219 / 219 MB; with merges and splits 356-385 MB | 2026-10-29 | Tracking |
| Track Nearest Neighbor, same objects (image by image; was 384 MB all at once) | 199-229 MB | 2026-10-29 | Lineage in the results, Track Nearest Neighbor image by image |
| Whole slide `tests/haut` with Propagation, 21 threads / 4 threads and `--max-ram 6000` | 7.55-7.65 GB / 3.9 GB (was 11.1-11.3 / 7.07 GB) | 2026-10-29 | Whole-image commands without RAM per pixel |
| Whole slide `tests/haut`, cells from Grow Regions (reach 50 px), 21 threads | 7.42 GB (Voronoi 7.14-7.22 GB) | 2026-11-13 | Grow Regions |
| Spot pipeline with Grow Regions: 200 images 2048², 21 threads | 3.69-3.74 GB (Draw Circle 3.92-4.25 GB) | 2026-11-13 | Grow Regions |
| Whole slide `tests/haut`, Grow Regions through the pipeline's image or a memory slot, 21 threads / 4 threads and `--max-ram 6000` | 7.64-7.71 GB / 3.45-3.70 GB (+1 GB spill; channel 7.38-7.41 / 3.74-3.92 GB) | 2026-11-16 | Grow Regions - growing through the pipeline's image or a memory slot |
| Viewer, 2048² RGB after a contrast drag / after another project opened (test process, 22 threads) | 138 / 87 MB above start (was 296 / 255 MB) | 2026-11-18 | Viewer and startup: work done once, RAM given back |
| StarDist post-processing, 2048² tile, 590,000 candidates | 280 MB (was 1,494 MB) | 2026-11-04 | AI steps per thread and StarDist's candidates |
| One U-Net / StarDist inference on a 4096² slide tile, CPU (above the model) | 2048² pieces: StarDist 2.4 GB, U-Net 32 / 64 filters 3.1 / 5.8 GB, joyful-pig 7.4 GB (was 6.3 / 10.6 / ~21 / 25.2 GB); 1024² pieces (8-16 GB computers): 1.3 / 1.2 GB; up to 2048² whole: 1.6 / 2.7 / 5.4 / 6.4 GB | 2026-11-04 | AI models: RAM per inference |
| Script step (Python) in a pipeline, 1 thread: 32 images 1024² / one 8192² image | 120-147 MB / 520-521 MB (as Rhai) | 2026-12-11 | Script step: Python instead of Rhai |
| Real app, default settings (software renderer): start page / project open, idle | 82-83 / 90-91 MB (private 12 MB) | 2026-12-21 | The real app's RAM: idle and one image opened |
| Real app, one image opened: 768² / 2048² (4 ch) / whole slide 9343 x 27143 (5 ch) | 141-142 / 150-187 / 214-215 MB, peak 162 / 198 / 299 MB | 2026-12-21 | The real app's RAM: idle and one image opened |

Temp disk space for the image cache's spill: see "Whole slide: one unnamed spill
file" - up to width × height × channels × 4 bytes per plane when RAM is short.

DuckDB may use up to a quarter of the RAM per open results file (1-8 GB,
then it spills to a temporary file) - the queries above stay far below.

Not measured yet: the real app's total with a large results file open,
a run on a computer with little RAM.

## Not covered

- The RAM of the real app (window, fonts, GPU renderer): there is no
  display in the dev container. The numbers are the test process's;
  expect roughly 150-300 MB with an image open, plus what the caches may
  use (Settings › Viewport).
- Real weak hardware: "2 threads, small caches" runs on this machine -
  its disk and memory speed, no slow GPU.
- Running pipelines and analyses: not written up here yet - core's
  `bench_pipeline <workdir> --images 200 --size 2048 --threads 8`
  (~7 s, ~1 GB RSS) and `bench_export <out.evadb>` (~33 s, ~2.4 GB),
  measured 2026-10-21 (see the Peak RAM overview).

## Slint 1.18.1 → 1.19.0, and blur behind panels (2026-11-19)

### Repaints, software renderer (= the Windows build)

The UI of the last commit (before the panel redesign), built twice with
the same harness (scratch tool: the real `AppWindow`, `MinimalSoftwareWindow`,
1920 × 1080, the image moved every frame, 300 full frames), only the Slint
version differs. 5 rounds per mode, the order alternated, 10 s between runs.

| | 1.18.1 | 1.19.0 |
| --- | --- | --- |
| Full frame, Pipelines (median) | 5.06-5.36 ms | 7.15-7.52 ms (+40 %) |
| Full frame, Images (median) | 5.36-5.66 ms | 7.53-7.72 ms (+38 %) |
| Full frame, panels hidden (median) | 2.59-2.62 ms | 2.06-2.10 ms (−20 %) |
| Window created | 6-9 ms | 6-8 ms |
| Peak RSS | 51.2-53.9 MB | 52.8-54.9 MB (+1.2 MB) |
| Harness binary | 111.0 MB | 105.9 MB |

The slowdown with panels is new work, not a regression of the old: 1.19's
software renderer draws drop shadows (1.18 skipped them), and the floating
panels' 24 px shadows are blurred every full frame. Without panels 1.19 is
faster.

### Blur behind panels (`Ink.panel-blur`), Skia OpenGL

The redesigned UI in a real window: winit + Skia OpenGL under Xvfb with Mesa
llvmpipe (OpenGL computed on the CPU - a PC without a usable GPU), the image
moved every 8 ms, 5 s measured after 1 s warm-up; vsync caps at ~62 fps.
3 rounds, alternated.

| | blur off | blur on |
| --- | --- | --- |
| fps (22 threads) | 62.4 | 48.8-49.7 (−21 %) |
| CPU per frame (all threads) | 119-121 ms | 160-163 ms (+34 %) |
| fps, dialog open | 56.6 | 43.8 |
| fps, 2 render threads (`LP_NUM_THREADS=2`) | 31.3-31.5 | 24.7-25.0 (−20 %) |
| CPU per frame, 2 threads | 54 ms | 69-70 ms (+29 %) |
| RSS | 238 MB | 244-245 MB (+6.5 MB) |

Not measured: a real GPU (where the blur costs far less), the FemtoVG
renderer, Windows.

## Renderers: Skia vs FemtoVG-wgpu vs software (2026-11-19)

Which renderer to keep as the one GPU renderer (software stays the
fallback). One release build with all three compiled in (Linux), the
renderer picked per run with Slint's `SLINT_BACKEND=winit-<name>`. The real
app on headless sway (wlroots, GLES) on the **real Intel Arc iGPU (Meteor
Lake)**, 1920 × 1080, scale 1; input through a virtual pointer. Xvfb is no
use for this: there every "GPU" renderer silently runs on llvmpipe (the new
`Renderer:` log line showed it). Per run: first frame (window mapped), idle
after 6 s, a UI hover workload (rows of both panels, ~4 s), open a 5-channel
16-bit z-stack (9343 × 27143), wheel zoom 30 steps, drag-pan 4 × 60 moves.
3 rounds, order rotated, 10 s between runs; spread in brackets. Scratch
tools: `renderer_bench.py` + `vpointer.py` (scratchpad, not in the repo).

| | Skia (wgpu/Vulkan) | FemtoVG-wgpu (Vulkan) | Software |
| --- | --- | --- | --- |
| First frame | 82 ms | 106-116 ms | 28 ms |
| Idle RSS | 126-127 MB | 141-142 MB | 79 MB |
| Idle CPU | 0 % | 0 % | 0 % |
| CPU, UI hover | 0.12-0.15 s | 0.13 s | 0.09-0.11 s |
| CPU, wheel zoom | 0.14 s | 0.14 s | 0.40 s |
| CPU, drag-pan | 0.40-0.51 s | 0.35-0.39 s | 0.95-1.04 s |
| fps while panning (vsync 60) | 60-61 | 60-61 | 60-61 |
| Peak RSS | 409-413 MB | 439-440 MB | 362-365 MB |

2 cores (`taskset -c 0,1`, a cheap PC's CPU): the same picture - drag-pan
0.41-0.43 / 0.34-0.41 / 0.96-1.00 s, peak 324-327 / 349-359 / 277-278 MB,
all at 60 fps.

- Panning and zooming the image: both GPU renderers need less than half the
  CPU of software; FemtoVG-wgpu ~20 % less than Skia while panning.
- RAM: a GPU renderer costs ~50 MB (Skia) / ~60 MB (FemtoVG-wgpu) more at
  idle than software (driver + wgpu device), +25-30 MB FemtoVG-wgpu over Skia.
- UI-only redraws (hover) are cheapest in software - it redraws only the
  changed rows.
- Looks: Skia and FemtoVG-wgpu draw nearly the same pixels (31,665 differ
  out of 2 M, glyph edges), software only text antialiasing and ±1 colour
  steps. But Skia lays out the image chip in the top bar narrower: it cuts
  the file name at "Image_045_M5_M…" where FemtoVG-wgpu and software show
  "Image_045_M5_MEV_Sk3_Zstack_4…".

Not measured: Windows / macOS, a discrete or an old GPU, HiDPI (software's
cost grows with the pixel count), binary size per renderer (needs a build
with only one). The compositor here has no dmabuf (headless backend), so
GPU frames are copied through shared memory - on a real desktop the GPU
renderers' CPU numbers are probably lower still.

## Morphological Transform: own implementation, no kornia-derived code (2026-11-29)

The kornia-rs derived files (`ops.rs`, `kernels.rs`) are replaced by an own
implementation: the kernel as a union of centred rectangles (box 1, cross 2,
disk one per chord length), per rectangle a pass along the columns (running
minimum/maximum over blocks of rows from kernel size 7; the rows one by one
below that and for the disk) and one along the rows (windows of doubled
lengths). A few lines per task instead of a padded copy of the image plus one
or two image-sized buffers. Pixels outside the image are ignored now (before:
a border of 0) - away from the border (the kernel's radius; twice that for
Open/Close) every result is bit-identical to the old one (checked for all
shapes, sizes 1-41 (masks 1-21), gray, colour and masks with 1, 2 and 4 classes, before
the old code was removed). New operations: Gradient, White top-hat, Black
top-hat.

Command alone, synthetic disks every 24 px (the 2026-11-11 pattern; gray:
plus noise), release, 22 cores, old and new in the same binary (temporary
harness, not in the repo), a fresh process per case, median of 3-15 runs, the
order of old/new swapped between the two series. Other sessions were
compiling (load 12-18), so single values scatter. Peak = process peak RSS
including the test image and its output (15 MB at 1024², 38 MB at 2048²,
~135 MB at 4096² for both).

| Case | Wall, old → new | CPU, old → new | Peak RSS, old → new |
|---|---|---|---|
| 1024² mask Dilate Box 3, 1 thread | 6.13 → 0.67 ms | 6.0 → 0.7 ms | 23 → 15 MB |
| 2048² mask Dilate Box 3, 1 thread | 27.5 → 2.92 ms | 28.7 → 4.0 ms | 71 → 39 MB |
| 2048² mask Dilate Box 3, 22 threads | 11.0 → 0.35 ms | 52 → 8 ms | 70 → 38 MB |
| 2048² gray Erode Box 3, 1 thread | 23.7 → 2.06 ms | 24.0 → 3.3 ms | 71 → 39 MB |
| 2048² gray Erode Box 3, 22 threads | 9.5 → 0.35 ms | 43 → 7 ms | 70 → 40 MB |
| 2048² mask Erode Cross 3, 22 threads | 8.7 → 0.30 ms | 75 → 7 ms | 87 → 39 MB |
| 2048² mask Close Box 3, one class, 22 threads | 23.2 → 2.2 ms | 95 → 27 ms | 86 → 55 MB |
| 2048² mask Close Box 3, two classes, 22 threads | 18.6 → 5.2 ms | 189 → 44 ms | 59 → 51 MB |
| 2048² mask Dilate Box 3, two classes, 22 threads | 14.2 → 0.40 ms | 57 → 10 ms | 71 → 39 MB |
| 2048² colour Open Box 3, 22 threads | 81.0 → 9.8 ms | 320 → 96 ms | 246 → 152 MB |
| 2048² gray Dilate Ellipse 3, 1 thread | 23.0 → 1.94 ms | 24.4 → 3.3 ms | 71 → 39 MB |
| 2048² gray Dilate Box 5, 1 thread | 26.0 → 3.4 ms | 26.7 → 4.4 ms | 71 → 39 MB |
| 2048² gray Dilate Box 7, 1 thread | 31.3 → 3.1 ms | 32.2 → 4.4 ms | 71 → 39 MB |
| 2048² gray Dilate Box 21, 1 thread | 80.1 → 3.8 ms | 82 → 8 ms | 71 → 39 MB |
| 2048² gray Dilate Ellipse 21, 22 threads | 83.9 → 3.9 ms | 1640 → 43 ms | 54 → 39 MB |
| 1024² gray Dilate Ellipse 101, 22 threads (1 run) | 515 → 3.3 ms | 10010 → 50 ms | 18 → 15 MB |
| 4096² mask Close Cross 3, 22 threads (a slide tile) | 135 → 12.9 ms | 641 → 147 ms | 391 → 199 MB |
| 4096² mask Open Ellipse 7, 22 threads (a slide tile) | 155 → 15.9 ms | 1357 → 203 ms | 262 → 199 MB |

The CPU times of the short cases are coarse (10 ms clock ticks over the
runs). Kernel size 5 was measured with both column passes (3.4-3.7 vs
3.7-4.0 ms, within the scatter): the rows one by one are used, they need no
block of rows.

New operations, 2048², 22 threads: Gradient Box 3 2.9 ms (mask 2.5 ms), White
top-hat Box 3 2.9 ms, Black top-hat Box 3 2.3 ms, White top-hat Ellipse 15
5.2 ms; peak 54-55 MB (the image, its output and one intermediate plane).

RAM per tile pixel (`ram_per_tile_pixel`, was 8 for every setting): Dilate /
Erode 0, the other operations 4 (one intermediate plane). `tests::tile_ram`
passes with the default (Dilate Box 3) declared as 0. (The rayon version
measured here also held blocks of rows per task for a box or cross from size
7; gone with rayon, see the next section.)

Not measured: a whole analysis (the command's share of a pipeline is small)
and a quiet machine.

## One thread per image: Morphological Transform without rayon, Blur rewritten (2026-11-29)

An analysis runs one image per thread on every core, so parallelism inside a
command only adds overhead (CLAUDE.local.md). Both commands run on the
calling thread now. Command alone, release, one thread, a fresh process per
case, the synthetic disks of the section above (gray: plus noise), old/new
alternated (new, old, new); load 5-12 from other sessions, single values
scatter. Peak = process peak RSS with the test image and its output.

**Blur.** Same running sums, bit-identical results (test
`the_blur_equals_the_reference_bit_for_bit`: all kernel sizes, gray and
colour, against the previous code kept as the test's reference; the same
checksums here). Before: two image-sized buffers per run (the first pass
transposed, the second into a new image that replaced the scratch pad). Now:
the first pass eight rows at a time into a ring of rows (kernel size + 8), the
second pass one line of column sums moved down row by row (a loop across the
row, SIMD), written straight into the scratch pad.

| Case | Wall, old → new | CPU, old → new | Peak RSS, old → new |
|---|---|---|---|
| 1024² gray, kernel 3 | 4.8 → 1.3-1.6 ms | 4.3 → 1.4 ms | 26 → 15 MB |
| 2048² gray, kernel 3 | 14.3 → 5.0-7.6 ms | 16.0 → 5.3-8.0 ms | 87 → 39 MB |
| 2048² gray, kernel 27 | 16.7 → 5.2-5.9 ms | 18.0 → 5.3-6.7 ms | 86 → 39 MB |
| 2048² colour, kernel 3 | 67.1 → 13.9-17.1 ms | 66.7 → 15.6-18.9 ms | 198 → 103 MB |
| 4096² gray, kernel 3 (a slide tile) | 94.6 → 20.6-23.7 ms | 97 → 26-30 ms | 262 → 135 MB |
| 4096² gray, kernel 27 (a slide tile) | 93.6 → 23.0-23.1 ms | 94 → 26 ms | 262 → 135 MB |

`ram_per_tile_pixel` 8 → 0 (`tests::tile_ram` passes). An earlier series the
same day gave the old code 3.3-3.8 / 15.6-16.8 / 62.5-70.1 / 81.6-95.1 ms for
the kernel 3 rows.

**Morphological Transform without rayon** (same results, same checksums as
with it). One thread, with rayon (pool of 1, section above) → without:

| Case | Wall | CPU |
|---|---|---|
| 1024² mask Dilate Box 3 | 0.67 → 0.79 ms | 0.7 → 0.7 ms |
| 2048² mask Dilate Box 3 | 2.92 → 3.06 ms | 4.0 → 3.3 ms |
| 2048² gray Erode Box 3 | 2.06 → 2.27 ms | 3.3 → 2.7 ms |
| 2048² gray Dilate Ellipse 3 | 1.94 → 2.19 ms | 3.3 → 2.2 ms |
| 2048² gray Dilate Box 5 | 3.4 → 3.3 ms | 4.4 → 3.3 ms |
| 2048² gray Dilate Box 7 | 3.1 → 4.8 ms | 4.4 → 6.7 ms |
| 2048² gray Dilate Box 21 | 3.8 → 4.6 ms | 8.0 → 8.0 ms |

Measured at different times under different load, so these only show "about the
same" (the code per row is unchanged); the size 7 row was not repeated. What
rayon cost shows in the section above: 2048² mask Dilate Box 3 took 4.0 ms
of CPU on one thread and 8 ms spread over 22. Further single-thread values
without rayon: 2048² Dilate Box 101 5.3 ms (peak 40 MB, was 55 MB on 22
threads), Dilate Ellipse 21 18.8 ms, mask Close Box 3 6.8 ms; 4096² mask Close
Cross 3 48 ms, Open Ellipse 7 86 ms (old code on 22 threads: 135 / 155 ms
wall, 641 / 1357 ms CPU).

## Blur: every window summed on its own (2026-11-29)

The running sums (previous section) left rounding errors behind an object:
on a test image of 16-bit values on a background of 0, 69-82 % of the pixels
whose whole window is 0 came out as about ±1e-7 instead of 0 (kernel 3: 50,323
of 73,140). Now every pixel is the sum of its own window, divided once by the
number of pixels: the window from fixed pieces - sums of 2, 4, 8, 16
neighbours, each from two of half the length - first down the columns (rings
of a few rows per length), then along the row; every addition a loop over a
whole line (SIMD). A window of zeros gives exactly 0, a pixel depends on its
window only (tests `background_beside_an_object_stays_exactly_zero`,
`a_pixel_depends_on_its_window_only`). Results differ from before in the last
digits: largest error against the mean computed in f64 below 1e-7 (before
4e-7); 2 % (kernel 3) to 13 % (kernel 27) of the pixels are one last digit
off the correctly rounded mean (before 70-82 %). ImageJ for comparison (source
read, public domain): Smooth sums the 9 neighbours directly in float; Mean
keeps a running sum in double and starts it anew on every line.

Command alone, release, one thread, a fresh process per case, median of 9-31
runs, order old, new, new, old; load 8-12 from other sessions. Old = the
running sums of the previous section. Peak RSS (the test image and its
output included) is the same for both: 14-15 / 38-39 / 135 MB gray, 103 MB
colour.

| Case | Wall, old → new | CPU, old → new |
|---|---|---|
| 1024² gray, kernel 3 | 1.08-1.14 → 0.40 ms | 1.0 → 0.3 ms |
| 1024² gray, kernel 9 | 1.16-1.21 → 0.88-1.08 ms | 1.0 → 0.6-1.3 ms |
| 1024² gray, kernel 27 | 1.18-1.21 → 1.20-1.32 ms | 1.3 → 1.3 ms |
| 2048² gray, kernel 3 | 5.37-5.39 → 2.34-2.53 ms | 6.2-6.7 → 2.4-2.9 ms |
| 2048² gray, kernel 9 | 5.21-5.37 → 4.23-4.35 ms | 6.2 → 4.3-5.7 ms |
| 2048² gray, kernel 27 | 5.08-5.22 → 5.53-5.64 ms | 5.2-6.2 → 5.7-6.2 ms |
| 2048² colour, kernel 3 | 13.6-14.0 → 8.6 ms | 14.5-15.5 → 8.2 ms |
| 2048² colour, kernel 9 | 13.7-14.0 → 13.7-13.8 ms | 14.5-16.4 → 13.6-14.5 ms |
| 2048² colour, kernel 27 | 12.8-14.1 → 17.7-18.3 ms | 13.6 → 18.2 ms |
| 4096² gray, kernel 3 (a slide tile) | 21.4 → 11.3 ms | 25.6-26.7 → 12.2 ms |
| 4096² gray, kernel 9 (a slide tile) | 20.1-20.6 → 17.4-18.0 ms | 24.4-25.6 → 16.7-18.9 ms |
| 4096² gray, kernel 27 (a slide tile) | 21.4-21.6 → 23.6 ms | 24.4 → 23.3-24.4 ms |

The default kernel 3 is 1.6-2.7x faster, kernel 9 up to 1.3x; the largest
kernel 27 is slower: gray 0-10 %, colour ~35 % (seven additions per line and
direction instead of one running step). Taken for the exact zeros and the one
behaviour for all sizes; the alternative for large kernels - a running sum in
double, as ImageJ's Mean - was measured as a prototype before (2048² gray,
kernel 27: 5.7-5.9 ms against 7.0-7.2 ms for the pieces then; correctly
rounded on this data, zeros exact for values from integers, not guaranteed
for any floats). The rings hold only the rows in use (kernel 27: 3, 5, 9 and
12 rows for the lengths 2-16 instead of 28 each) - with 28 each the colour
case took 25 ms. `ram_per_tile_pixel` stays 0.

## Morphological Transform: kernel shapes and Radius | Kernel Size (2026-12-10)

New kernel settings (Radius or width x height, 12 shapes; diagonal lines on
their own shifted-row path, every other shape still a union of centred
rectangles through the same folds). Rect, cross and disk kernels run the same
loops as before. Release CLI `analyze`, 10 Morphological steps per image
(Dilate Square 3, Erode Ellipse 5, Open Square 7, Close Cross 3, Dilate
Square 21, Erode Ellipse 21, Open Ellipse 7, Close Square 3, Dilate Cross 9,
Gradient Square 5; old build: the same as Box/Ellipse/Cross `kernelSize`),
synthetic 16-bit noise TIFFs, old (HEAD 5cf6fdaa) and new build alternated
(new, old, old, new), 10 s pauses.

| Case | Wall, old / new | CPU, old / new | Peak RSS, old / new |
|---|---|---|---|
| 100 x 1024², 1 thread | 2.55, 2.38 / 2.66, 2.35 s | 2.38, 2.35 / 2.46, 2.31 s | 97-100 / 97-99 MB |
| 40 x 2048², 1 thread | 4.93, 4.71 / 5.00, 4.71 s | 4.63, 4.43 / 4.50, 4.41 s | 150-163 / 150-164 MB |
| Whole slide 60000 x 40000 RGB, default threads | 31.9, 34.7 / 32.1, 33.3 s | 553, 552 / 548, 563 s | 36.2-36.6 / 34.8-35.9 GB |

Same within the scatter. The slide's peak is the planned image cache on this
60 GB machine (50 GiB capacity), the same for both builds.

## Image folder scan: `.evaignore` and image formats (2026-11-30)

`cargo build-linux -p evanalyzer_app --example bench_scan`, then
`bench_scan <folder> --iters 5`. Folder: 40 subfolders × 100 TIFFs (copies of
`crates/core/tests/slice_Z0_C0_T0.tif`, 4000 images) plus 200 broken PNGs in
`exports/chart` (the old scan tries to open them; the new one leaves plain
images out next to TIFFs). Old (HEAD) and new alternated, 10 s pauses, 22
cores, warm page cache.

| | warm run, wall | CPU per run | peak RSS |
|---|---|---|---|
| old | 14-16 ms | 240-310 ms | 91-92 MB |
| new | 15-17 ms | 240-330 ms | 91-95 MB |

Same within noise: the new scan walks once and opens microscopy files as
found; plain images wait for the walk's end only under the default rule.

## Classifier training: the held-back check (2026-11-30)

A classifier training now holds back 20 % of each class's examples (whole
drawn objects / objects), trains on the rest and classifies the held-back
samples - at most 1000 per class, picked evenly - for the accuracy per
class. Only the fit changed (reading the features is the same), so this
measures the fit on made-up samples: `cargo build-linux -p evanalyzer_core
--example bench_classifier_fit`, then `RAYON_NUM_THREADS=1 bench_classifier_fit
--model rf|knn|mlp --rows N --features F [--held-back 0.2]`. Without
`--held-back` it is the fit as before (every row, no group per row). One
case per process (peak RSS its own), old and new alternated, 10 s pauses,
1 thread, 22 cores. Forest: 50 trees, depth 20; k-NN: k 5, cover tree,
distance-weighted; MLP: 64, 32, 50 epochs.

| Case | old: wall / peak RSS | new: wall / peak RSS |
|---|---|---|
| Forest, 50,000 samples × 10 (a few small images) | 3.78-4.43 s / 46-47 MB | 3.09-3.14 s / 41-42 MB |
| k-NN, 50,000 × 10 | 0.18-0.28 s / 35-36 MB | 1.99-2.41 s / 32 MB (7.6-7.9 s without the 1000 cap) |
| MLP, 50,000 × 10 | 6.04-6.49 s / 28-29 MB | 4.72-5.20 s / 30 MB |
| Forest, 300,000 × 31 (many annotations / a whole slide) | 56.7-62.3 s / 306 MB | 43.8-45.0 s / 254-255 MB |
| k-NN, 300,000 × 31 | 199 s / 230 MB | 257 s / 193 MB |

The forest and the MLP get faster and lighter (they train on 80 %); the
extra 4 bytes per sample (which example it is) are less than the 20 % saved.
A k-NN only stores the samples, so classifying the held-back ones is the
new cost: +1.8-2.2 s on small sets, +29 % on large ones (its cover tree
in 31 dimensions is slow to build and to search alike).


## Script step: Python instead of Rhai (2026-12-11)

`bench_pipeline --script FILE` puts a Script step with that source in place
of the blur (then threshold, connected components, extract objects as
always). Old = ab5a05c8 (Rhai), new = the internal Python subset
(`crates/script`). Release
(`cargo build-linux`), 1 thread, old and new alternated with 3 s pauses,
5 rounds (small) / 3 rounds (large) each; same objects and rows hash in
every run.

- **blur**: one command - `eva.gaussian_blur(kernel_size=5, sigma=1.0)` /
  `run("gaussian_blur", #{ kernel_size: 5, sigma: 1.0 })`.
- **loop**: 50,000 loop rounds of integer maths, then a blur of a kept
  image, `max()`/`mean()` and `set_image`.

| Case | old: wall / CPU / peak RSS | new: wall / CPU / peak RSS |
|---|---|---|
| blur, 32 images 1024² | 0.81-0.84 s / 0.86-0.90 s / 120-145 MB | 0.80-0.86 s / 0.84-0.91 s / 120-147 MB |
| loop, 32 images 1024² | 1.06-1.08 s / 1.09-1.17 s / 114-134 MB | 0.99-1.01 s / 1.03-1.05 s / 121-140 MB |
| blur, 1 image 8192² (tiles) | 1.09-1.10 s / 1.18-1.32 s / 521-522 MB | 1.08-1.10 s / 1.17-1.20 s / 520-521 MB |
| loop, 1 image 8192² (tiles) | 1.19-1.21 s / 1.28-1.29 s / 521 MB | 1.18-1.19 s / 1.27-1.28 s / 520-521 MB |

A command run from a script costs the same as before; the interpreter
itself is ~7 % faster on the loop (≈2 ms per tile for 50,000 rounds).
Peak RSS is within the run-to-run spread of the small images (±15 MB).

## Breakpoints for steps and script lines (plan C, 2026-12-12)

What the one breakpoint mechanism (b2ee947e) costs.
Release builds (`cargo build-linux`), 22 cores. Old = 2997b1ec (before plan C,
`/workspaces/target-baseline`).

### Without breakpoints (analysis, also a preview without any): no cost

`bench_pipeline` (blur, threshold, objects), 8 threads, 3 rounds, order
alternated, 10 s between runs. Same rows hash old and new (identical results).

| | Old: time / CPU / peak RAM | New: time / CPU / peak RAM |
|---|---|---|
| 100 images 2048² | 3.27, 2.98, 2.90 s / 19.2-22.0 s / 1002-1026 MB | 3.69, 3.03, 2.89 s / 19.1-24.9 s / 933-1042 MB |
| 1 image 16384² (whole slide size) | 0.88, 0.82, 0.86 s / 3.9-4.1 s / 2307-2401 MB | 0.92, 0.86, 0.87 s / 4.0-4.2 s / 2221-2403 MB |

The first round (right after making the images) was noisy for both; rounds 2-3
are equal within 1-5 %, RAM within run-to-run noise. Without breakpoints each
command does one check of an `Option`.

### While debugging: the preview with breakpoints

Scratch example `bench_debug` (core examples, temporary): the app's preview
job (viewport = the whole image), Gaussian blur → Script (6 lines, a loop of
200 rounds) → Threshold → Connected Components → Extract Objects. The debugger
answers each pause at once (no human waiting); the last pause is held as the
front end holds it. 5 runs per mode, 2 rounds in opposite order; median per
round, peak RSS of the process.

| Mode (pauses per run) | 2048²: time / CPU / peak RAM | 8192²: time / CPU / peak RAM |
|---|---|---|
| No breakpoints (0) | 145-147 ms / 152 ms / 136-142 MB | 1299-1311 ms / 3.2 s / 1344-1361 MB |
| Stop after every step, Continue (5) | 193-201 ms / 202-208 ms / 169-180 MB | 1560-1592 ms / 3.5-3.6 s / 1544-1573 MB |
| Step into through everything (409: 5 steps, 404 lines) | 177-188 ms / 190-198 ms / 167 MB | 1541-1553 ms / 3.5-3.6 s / 1543-1600 MB |
| Stop on every script line, Continue (404) | 147-152 ms / 156-158 ms / 109-111 MB | 1312-1335 ms / 3.2 s / 1414-1420 MB |
| Show after Threshold (0) | 164-166 ms / 172-180 ms / 125 MB | 1384-1390 ms / 3.3 s / 1466-1490 MB |

- A pause after a step copies the image and the label maps of the paused tile
  for the front end: ~10 ms at 2048², ~55 ms at 8192² per pause, and RAM for
  one such copy while it is held (+30-40 MB at 2048², +200-240 MB at 8192²).
  Only one tile pauses.
- A pause on a script line costs ~0.01 ms (variables and image names, the
  images are shared): 404 line pauses add 1-4 % to the run.
- A Show copies the image once: +13 % / +6 % time, RAM of one copy.
- Not in these numbers: the front end turning a paused image into the shown
  one, and the time a person spends at a pause.

### Label maps shared with a pause, not copied (2026-12-12)

The run's segmentation and instance maps are `Arc`-shared like the image
(copy on write): a pause or a Show hands them to the front end without a
copy, the Show event no longer copies the image either. A command writing to
a map the front end still holds copies it then. Before = 9a002ffe, after =
this change; same benchmarks as above, order alternated.

Analysis without breakpoints, 3 rounds (same rows hash, identical results):

| | Before: time / peak RAM | After: time / peak RAM |
|---|---|---|
| 100 images 2048², 8 threads | 3.13, 2.99, 3.00 s / 913-1026 MB | 2.90, 2.98, 2.93 s / 967-994 MB |
| 1 image 16384² | 0.84, 0.85, 0.84 s / 2234-2294 MB | 0.84, 0.85, 0.83 s / 2182-2364 MB |

Preview while debugging (median per round, 2 rounds):

| Mode (pauses per run) | 2048² before → after | 8192² before → after |
|---|---|---|
| No breakpoints (0) | 153-154 → 153-155 ms, 142-161 MB both | 1313-1325 → 1337-1359 ms, 1319-1368 MB both |
| Stop after every step (5) | 204-205 → 158-163 ms, 179-180 → 143-168 MB | 1552-1601 → 1304-1308 ms, 1515-1588 → 1363-1386 MB |
| Step into through everything (409) | 187-188 → 158-162 ms, 167-168 → 154-155 MB | 1501-1508 → 1259-1264 ms, 1504-1597 → 1334-1366 MB |
| Stop on every script line (404) | 153-154 → 156 ms, 109-124 MB both | 1250-1270 → 1253-1290 ms, 1400-1453 MB both |
| Show after Threshold (0) | 168-169 → 154-155 ms, 126-141 → 109 MB | 1362-1364 → 1270-1272 ms, 1461-1490 → 1331-1409 MB |

Pausing after steps now costs about as much as running without breakpoints
(was +35 % / +21 % time and +30-40 / +200-240 MB); the Show is free too.

## Script step records its commands (2026-12-13)

Old = c6405452 (the script's Python runs in every tile), new = it runs once when
the job is built and its commands run like steps. `bench_pipeline`, release
(`cargo build-linux`), 1 thread, old and new alternated with 3 s pauses, 5 rounds
(small) / 3 rounds (large); same objects and rows hash in every run, script and
steps alike.

- **steps**: one Blur step. **blur**: the same blur in a Script step.
- **loop**: 50,000 loop rounds of integer maths, then the blur.

| Case | old: wall / CPU / peak RSS | new: wall / CPU / peak RSS |
|---|---|---|
| steps, 32 images 1024² | 1.37-1.64 s / 1.39-1.89 s / 107-114 MB | 1.35-1.43 s / 1.36-1.47 s / 104-112 MB |
| blur, 32 images 1024² | 1.36-1.52 s / 1.37-1.56 s / 104-121 MB | 1.35-1.39 s / 1.37-1.44 s / 103-111 MB |
| loop, 32 images 1024² | 1.52-1.68 s / 1.52-1.71 s / 104-110 MB | 1.35-1.48 s / 1.38-1.53 s / 107-122 MB |
| steps, 1 image 8192² (tiles) | 1.12-1.15 s / 1.23-1.38 s / 518-519 MB | 1.09-1.13 s / 1.18-1.22 s / 519 MB |
| blur, 1 image 8192² (tiles) | 1.09-1.15 s / 1.18-1.28 s / 520-521 MB | 1.06-1.11 s / 1.18-1.22 s / 520-521 MB |
| loop, 1 image 8192² (tiles) | 1.11-1.14 s / 1.22-1.23 s / 520-521 MB | 1.09-1.16 s / 1.20-1.25 s / 520-521 MB |

Steps and scripts are as fast as before, a script as fast as its steps; a script
with real Python work is faster on many images. The first old round (1.5-1.7 s) was
the first run after the images were written. Building the job takes 17-32 ms as
before, 32-43 ms for the 50,000 rounds (19-31 ms), 36 ms for 1,000 recorded commands.

### A whole pipeline as one script

Thirteen commands (keep the raw image, 2 blurs in a loop, background blur 49 px,
subtract, Otsu threshold, connected components, extract, classify, shape and
neighbour measurements) as one Script step (`--script-only FILE`) and as the steps
it converts to (`--as-steps 1`). Same build, 1 thread, alternated with 3 s pauses,
5 / 4 / 3 rounds, medians:

| Images | steps: wall / CPU / peak RSS | script: wall / CPU / peak RSS |
|---|---|---|
| 32 images 1024² | 2.64 s / 2.77 s / 174 MB | 2.67 s / 2.80 s / 174 MB |
| 1 image 8192² (tiles) | 4.82 s / 5.07 s / 649 MB | 4.93 s / 5.18 s / 607 MB |
| 1 image 16384² (tiles) | 19.66 s / 20.39 s / 1867 MB | 19.60 s / 20.32 s / 1864 MB |

Building the job: 25-27 ms as steps, 28-30 ms as script, once per run. Object counts
are equal in every run. The rows hash is equal in every run on 1024²; on the tiled
images it took one of two values, for steps and script alike: Measure Object Neighbors
broke ties between equally near objects by their random ids. Since it goes by position
the hash is the same in every run (10 runs on 8192², 4.65-5.41 s, 605-612 MB).

A script's lists and texts may take 64 MB. Measured with 256 MB: 900 lists of 1,000,000
items end after 0.4 s at a peak of 319 MB (before: aborted at 11.5 GB). Counting them costs nothing
measurable: building the job of 50,000 loop rounds takes 29-38 ms (32-43 ms before).

## Scripts that can't crash the app (2026-12-13)

Limits on nesting, chains and memory in the script interpreter, old = 4853a43b. Release,
one core, old and new alternated, 7 rounds, median of each round's median of 9 runs:

| Script | old | new |
|---|---|---|
| 300,000 loop rounds of integer maths | 38.2 ms | 39.5 ms |
| 100,000 lists with a tuple, then read | 55.0 ms | 58.6 ms |
| 100,000 dicts in a dict | 76.5 ms | 78.0 ms |
| 150,000 function calls | 40.7 ms | 40.3 ms |
| 80,000 formatted texts | 59.8 ms | 58.2 ms |
| pandas: 5 × groupby + filter of 100,000 rows | 79.5 ms | 81.9 ms |
| checking a 24,000-line script | 458 ms | 459 ms |

About 4 ns per statement and 10 ns per list or tuple dropped. Peak RAM not measured: nothing is
kept in addition.

## Typing in the code editor (2026-12-13)

Release build, the real app on Xvfb with the software renderer, 1500×900 window, Core
Ultra 9 185H. `xdotool` types one key at a time; time = CPU of the UI thread per key
(one busy stretch, so about the delay until the key is drawn), median (max). One build,
no before/after.

| Script | in a comment | in code | RSS |
|---|---|---|---|
| 20 lines | 8-9 ms (11) | 8-10 ms (11) | 127 MB |
| 194 lines | 15-16 ms (28) | 17 ms (24) | 132-135 MB |
| 2,000 lines | 94-97 ms (104) | 99-101 ms (151) | 207-210 MB |

Up to a few hundred lines a key takes about a frame. At 2,000 lines typing lags: every
key highlights, checks and lays out the whole text.

A whole slide (`tests/haut`, VSI 9343×27143, 5 channels), script with 2 blurs and a
subtraction. CPU of the whole process; "after" = the 12 s after the last key. One round.

| | while typing | after | peak RSS |
|---|---|---|---|
| Auto preview off, 25 keys every 0.2 s | 3-4 % of a core | 0.1 s | 350-590 MB |
| 6 % zoom, 25 keys every 0.2 s | 3 % of a core | 39 s (one preview) | 5.2 GB |
| 6 % zoom, 10 keys every 1.2 s | 120 s in 12 s (10 cores) | 45 s | 5.3 GB |
| 18 % zoom, 25 keys every 0.2 s | 3 % of a core | 12 s (one preview) | 2.7 GB |
| 18 % zoom, 10 keys every 1.2 s | 48 s in 12 s (4 cores) | 15 s | 2.8 GB |

- Typing without a pause of 600 ms starts no preview, a change in a comment none at all;
  zoomed out beyond the tile limit Auto preview turns itself off.
- With pauses every change of the code starts a preview, also one that records the same
  commands (here `a = 0.12…`, used nowhere).

## Scripts faster, and everything else since the crash protection (2026-12-13)

Release builds, old = `41f89f8b` (before the crash protection and the script fixes), new =
all of that plus: text patterns compiled once per run, a faster hasher for dicts, sets and
groupby, number columns calculated and compared without a check per value, arguments
bound straight into a function's slots. Order alternated, medians.

Scripts alone (RAM equal):

| Script | new against old |
|---|---|
| `re` with the pattern given as text, in a loop | 2,742-2,900 → 142-153 ms |
| pandas: arithmetic on columns | -51 % |
| pandas: comparing / filtering | -25 % / -19 % |
| pandas: text columns | -21 % |
| pandas: apply / pivot / groupby | -14 % / -13 % / -10 % |
| function calls | -5 to -8 % |
| loops of integer maths | ±1 % |
| small pandas scripts (1-6 ms in total) | +2 to +5 % |

The app, 2-4 rounds, the last three 10-14:

| | time old → new | CPU old → new | peak RAM old → new |
|---|---|---|---|
| 64 images 1024², 8 threads | 1.06 → 1.04 s | 3.64 → 3.67 s | 360 → 362 MB |
| 64 images 2048², 8 threads | 2.69 → 2.63 s | 12.70 → 12.85 s | 901 → 900 MB |
| 1 image 8192², 1 thread | 1.27 → 1.26 s | 1.31 → 1.31 s | 517 → 519 MB |
| whole slide (`tests/haut`), 8 threads | 24.45 → 23.69 s | 150.3 → 150.2 s | 7123 → 7092 MB |
| export grouped, CSV | 0.29 → 0.27 s | 2.22 → 2.13 s | 455 → 455 MB |
| export plate | 0.61 → 0.61 s | 5.78 → 5.78 s | 398 → 404 MB |
| export list, CSV | 24.85 → 24.12 s | 115.0 → 114.2 s | 1023 → 1030 MB |
| viewer, whole slide | 2.75 → 2.71 s | 16.76 → 16.43 s | 626 → 584 MB |
| results views, 14 rounds | - | 2.09 → 2.03 s | 501 → 487 MB |
| 32 images 1024² with a script step, 1 thread, 10 rounds | - | 1.56 → 1.57 s | 110 → 110 MB |
| 24 box charts, 10 rounds | 1.67 → 1.71 s | 17.33 → 17.74 s | 824 → 815 MB |

- Results views: an earlier 10 rounds said +4 % CPU and +24 MB, the 14 after it the
  opposite: noise.
- Script step: +0.4 to +3.3 % CPU over four series of rounds, also without a loop in the
  script; not told apart from noise.
- A box chart takes about 1.2 ms longer (30 → 31 ms): its values per image are now sorted
  by image, before they came in a different order each time.
- Not measured: writing an analysis' exports (`bench_export`) and time courses.

## `read_csv` column by column, and a script's table without a file (2026-12-14)

`read_csv` kept the file and a text per cell in memory, then made the columns. Now it reads
record by record into typed columns; a text repeated in a column is stored once. Old and new
app alternated (`cli export run` of a script that reads the file), medians:

| File | time old → new | CPU old → new | peak RAM old → new |
|---|---|---|---|
| 5.5M objects, 345 MB (2 rounds) | 5.57 → 1.54 s | 5.53 → 1.55 s | 2618 → 841 MB |
| 15,103 rows, 660 KB (30 rounds) | 39 → 29 ms | 43 → 32 ms | 74-75 → 68 MB |
| 2,870 rows, 166 KB (30 rounds) | 28 → 26 ms | 31 → 30 ms | 69 → 68 MB |

Real pandas 2.2.3 on a file of the same shape: 2.9 s, 831 MB.

- Where the 2.6 GB were (a replica of the old reader): the file 0.4 GB, every cell its own
  text in a list per row 1.8 GB more, turned into columns 0.5 GB more.
- Peak RAM of a small run: compare only programs copied the same way - how much of the program
  file the system already holds changes it by 20 MB.

## The object list column by column: object tables and scripts (2026-12-14)

An export of object rows, and a script's table, read `get_object_columns` (only the columns
asked for, 500,000 objects per piece) instead of the object list's pages of 20,000 rows with
about 20 values each. `bench_script_table` (app example), 5.5M objects, image, class and area,
1-2 runs each; the CSV also has the object id and is byte for byte the same:

| | time old → new | peak RAM old → new |
|---|---|---|
| CSV export, 22 threads | 11.2-11.8 → 2.3-3.0 s | 873-960 → 633-682 MB |
| CSV export, 8 cores | 12.0 → 2.9 s | 709 → 458-470 MB |
| CSV export, 4 cores | 12.8 → 3.4 s | 630 → 400-405 MB |
| script's table, 22 threads | 10.3 → 1.6-1.9 s | 1187 → 748-767 MB |
| script's table, 4 cores | 12.7 → 2.7 s | 893 → 650 MB |
| CSV of 1 image (2,870 objects), 3 runs | 0.08-0.09 → 0.07-0.08 s | 144-147 → 138-140 MB |
| script's table of 1 image, 3 runs | 0.08-0.09 → 0.07 s | 146-149 → 141 MB |

Columns of other objects (the children's count, the parent's id and values; 5.5M objects with
made-up links, CSV byte for byte the same), pages → columns:

| | time | peak RAM |
|---|---|---|
| 2 values, CSV, 22 threads | 62-67 → 8.6-9.7 s | 735 → 995-1032 MB |
| 2 values, CSV, 4 cores | 80 → 10.2 s | 512 → 556 MB |
| 2 values, script's table, 22 threads | 63 → 7.8 s | 1348-1373 → 1476-1501 MB |
| 2 values, script's table, 4 cores | 79 → 8.9 s | 1133 → 1146 MB |
| 10 values, CSV, 22 threads | 110 → 27 s | 1343 → 1430 MB |
| 2 values, CSV, 1 image, 3 runs | 0.17-0.18 → 0.15-0.17 s | 215-217 → 207-208 MB |

Each of these columns is a query of its own: all in one query took 3.8 GB and 35 s for the 10
values.

Size of a piece, script's table: 50,000 6.9 s, 100,000 4.0 s, 200,000 2.8 s, 500,000 2.0 s,
1 million 1.7 s; peak 753-771 MB, 821 MB with 1 million.

## Script chart (2026-12-14)

`bench_chart_script` (app example): the three example scripts on objects with area and
circularity, 21 classes; "drawn": the figure's SVG as a picture of 640 x 480. New, so nothing to
compare with.

| | 1 image (2,870 objects) | 5.5M objects |
|---|---|---|
| histogram | 0.09-0.12 s, 133 MB | 4.6-5.5 s, 1.7 GB |
| scatter | 0.08-0.09 s, 133 MB | 3.8-4.3 s, 1.6 GB, drawn in 1.2 s |
| box plot | 0.06-0.09 s, 133 MB | 3.9-4.2 s, 1.7 GB |

Points of one scatter: 20,000 drawn in 0.2 s, 50,000 in 0.5 s, 200,000 in 2.0 s (49 MB SVG).

**In the app** (step 3, release build, before = `b3152424`, 6 alternated starts without a
project, software renderer): controllers ready after about 10 ms before and after; idle
anonymous RAM 10.96 MB before, 11.08 MB after. A histogram of 5.6 million objects is on screen
after 5.6 s, of 15,175 image rows after 0.1 s.

## The real app's RAM: idle and one image opened (2026-12-21)

Before merging `llm-integration`: `main` (`eee1aa1f`) against the branch (`9564f8d3`), both
release builds, the real app under Xvfb with the default settings of a new installation
(software renderer, window 1440 x 900, fresh `HOME`), 3 rounds alternated, 10 s pauses. RSS
read from `/proc/<pid>/status` 12 s after the start and 20 s after clicking the first image;
"private" = `RssAnon` (what the process really owns - the rest are pages of the program file
and libraries, shared with the page cache). Images: `/data/ev_plate` (768², 4 channels,
16-bit), the same upscaled to 2048², `tests/haut` (9343 x 27143, 5 channels, pyramid).

| | `main` | branch |
|---|---|---|
| Start page, idle | 77-78 MB (private 11 MB) | 82-83 MB (private 12 MB) |
| Project open, idle | 86-87 MB (11-12) | 90-91 MB (12) |
| 768² image open | 139 MB (57-58), peak 158 | 141-142 MB (57-58), peak 161-162 |
| 2048² image open | 148-169 MB (66-87), peak 183 | 150-187 MB (67-87), peak 185-198 |
| Whole slide open (3 % zoom) | 211-212 MB (130), peak 295-297 | 214-215 MB (130-131), peak 298-299 |
| Window on screen | 61-79 ms | 58-74 ms |

The branch costs +4-5 MB RSS, nearly all of it pages of the larger program (+6 MB code, +2 MB
manual and figures for the AI assistant, read only when used); private RAM +0.5-1 MB.

Where it goes (heaptrack, debug build; `/proc/<pid>/smaps`):

- **Idle (~80-90 MB):** 60-75 MB are pages of the program file (304 MB, 218 MB of it code),
  5 MB the window's frame (shared memory), ~3 MB the app's own heap. 7.5 MB private belong to
  the program file: the loader's relocations (`.rela.dyn` 12 MB) write all of `.data.rel.ro`
  (7 MB) at every start (position-independent executable).
- **768² image (heap ~39 MB):** object layer 10 MB (an RGBA buffer of the view plus 256 px
  margin - also when the image has no object to draw), overview 8 MB (4 x 1024² u16: the
  768² image scaled *up* to 1024), sharp view's cells 3.5 MB + the view assembled from them
  4.5 MB, the two rendered frames 6.5 MB, reader 2 MB. Peak +16 MB: the upscaled overview as f32.
- **2048² image (heap ~46 MB):** object layer 10 MB, overview 8 MB, cells 6 MB + assembled
  view 8 MB, frames 6 MB, reader 2.8 MB. Peak: 4 rows of cells read at once, each block
  decoded to full-resolution f32 before every 2nd pixel is kept (64 MB).
- **Whole slide (heap ~55 MB):** the overview 30 MB - 1024 px wide but 2975 px tall for this
  portrait slide (5 x 1024 x 2975 u16); frames 10 MB; reader 8 MB. Peak: the overview's level
  as f32 (79 MB) and scaled as f32 (61 MB) before it is compacted to u16.

**Freed but kept:** glibc keeps much of the freed peak. `malloc_trim(0)` on the running app
(gdb) 20 s after the image opened:

| | before | after trim |
|---|---|---|
| 768² | 141 MB (private 57) | 136 MB (52) |
| 2048², 4 runs | 161-173 MB (77-89) | 143-144 MB (59-60) |
| Whole slide, 2 runs | 214-217 MB (130-133) | 160-162 MB (77) |

That is also why the 2048² runs spread by ~20 MB in both builds: the same work, the freed
blocks kept or not. The app trims only when its caches are emptied (another project), not
after an image is opened.

### Preview and analysis of a 2048² image (2026-12-21)

Same images (2048², 4 channels, 16-bit, 32 MB in the file), the demo project's four pipelines
(three spot pipelines: Rolling Ball, Blur x2, Threshold, Connected Components, Watershed,
Extract, Classify; one Colocalize), release build of `9564f8d3`.

| | Time | RAM |
|---|---|---|
| App: preview of all four pipelines (Pipelines mode) | 1.8-1.9 s wall, 1.6-1.7 s CPU | 226-228 MB after (private 136), peak 315-317 MB; after `malloc_trim` 168-169 MB |
| CLI `analyze`, 1 image, 1 thread | 1.6-1.7 s | peak 234 MB (the program alone: 29 MB) |
| CLI `analyze`, 8 images, 1 thread | 13.1-13.2 s | peak 255-257 MB |
| CLI `analyze`, 8 images, 4 threads | 3.9-4.0 s | peak 711-741 MB (~160 MB per image in work) |
| numpy/scipy script of the same steps (reference, 1 thread) | 3.0 s per image | peak 314-324 MB (Python alone 58 MB) |
| Fiji (latest, own Java, default memory), headless macro of the same steps on the 3 spot channels, 1 image | 5.9 s wall, 9.9 s CPU (start included) | peak 593 MB |

Heap of one image in work (heaptrack, debug CLI; zeroed buffers count in full there, in RSS
only once written): the input as f32, all 4 channels 64 MB; the pipeline's context per
pipeline 48 MB (work image, segmentation and instance map, zeroed); Blur 16 MB; Watershed 16 MB
copy + maximum finder 56 MB (a `usize` list over all pixels 32 MB, heights 16 MB); DuckDB 4 MB.

### Watershed with less RAM (2026-12-21)

Same results bit for bit (new golden tests: every pixel of 2,304 command runs and 504 maximum
finder runs hashed, the hashes recorded before the change; the re-sorting, elimination and
next-level branches are all reached). What changed: the instance map is shared instead of
copied; the maximum finder's flood list is one `u32` list for both passes, reserved but not
zeroed (was two `usize` lists of every pixel, zeroed); the sub-pixel heights are freed after
the flood; the watershed's coordinates are `u32` up to 65536 px per side (`u64` beyond).

RAM per tile pixel (`tests::tile_ram`, counting allocator): **9.00 → 5.00 bytes**
(`ram_per_tile_pixel` 9 → 5).

The real CLI, 2048² 4-channel images, the demo project's 4 pipelines, old and new release
alternated, 3 rounds, 10 s pauses:

| | old | new |
|---|---|---|
| 1 image, 1 thread | 1.77-1.99 s, peak 231-232 MB | 1.77-1.84 s, peak 218-219 MB |
| 8 images, 1 thread | 13.86-14.33 s, peak 248-253 MB | 13.88-14.35 s, peak 239-258 MB |
| 8 images, 4 threads | 3.83-4.32 s, peak 681-713 MB | 3.85-4.05 s, peak 645-651 MB |

Watershed alone (the ignored `repro_*_watershed_timing` tests, release, one core, 8 rounds
alternated), best of 8, old → new: clumped discs 200 / 1,000 / 4,000 / 12,000 / 30,000:
68.3 → 62.1, 83.0 → 82.1, 160.3 → 159.2, 298.4 → 297.0, 377.3 → 375.3 ms; noise specks 200 /
1,000 / 4,000 / 12,000 / 30,000 / 80,000: 58.3 → 49.3, 53.8 → 51.0, 59.4 → 56.5, 71.1 → 68.5,
93.2 → 91.2, **149.8 → 153.2 ms (+2.2 %, median +4.7 %)**.

Tried first: a zeroed `u32` list of every pixel - 3-8 % slower (glibc serves 16 MB from its
heap, so `calloc` clears all of it; the old 32 MB list came fresh from the system, untouched
pages free); a list growing with the flood - a single image's peak +11 MB.

### Label images export (2026-12-28)

A new export entry; nothing else changed, so there is no "before". `bench_export` (new
`--image-side`) made the results, `bench_results_export --mode labels_together` wrote one label
image per image, release build, 40 px round objects:

| | time | CPU | peak RAM | files |
|---|---|---|---|---|
| 300 images 2048², 52,000 objects in the table | 1.3-1.4 s (~4.5 ms per image) | 1.9 s | 87-88 MB | 29 MB |
| the same objects as a CSV table (for comparison) | 0.1 s | 0.15 s | 87 MB | 9 MB |
| one image 40,000² (6.4 GB as raw 32-bit pixels), 1M objects | 7.3 s (one run) | 7.6 s | 181 MB | 443 MB |

The slide is one tiled BigTIFF, written band by band (2048 rows): only the objects of a band are
in RAM. Every file was read back with a separate parser: its labels are those of the table.
