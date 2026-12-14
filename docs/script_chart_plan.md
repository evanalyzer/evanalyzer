# Plan: Script chart

A sixth chart type in Results › Charts, beside Histogram, Boxplot, Bar, Scatter and Over
time: the user picks the data in the side panel and draws it with Python (pandas and
matplotlib, run by our own engine). The other chart types stay as they are.

**Status (2026-12-14):** agreed. All steps are done. Design:
[canvas, page "Script chart"](https://claude.ai/artifact/L4kFsbF7Cm4BAH89UDgW7j).

## Requirements

### Data

- **R1** The panel has checkboxes instead of radio buttons: *Values* and *Class*, any
  number of each. *Rows* replaces *Look*: a row per object, image, group or folder.
- **R2** The script reads the table with `pd.read_csv("chart.csv")`. The app hands it over
  directly; no CSV is written or parsed.
- **R3** The table is the one the CSV export writes with the same choices: same column
  names (`area_px`, per image `area_px_avg`), same rows, same order, same values and types.
  One difference: `object_id` is in it only if ticked, as it is different in every row and
  needs the most RAM.
- **R4** A script is written for one kind of row. Changing *Rows* changes column names; the
  error then says what the column is called now.
- **R5** A ticked value shows its column name. Below the picture, a preview shows the first
  rows of the table and its size.
- **R6** Above a limit the app says how many rows and roughly how much RAM the table needs,
  and asks before it loads. The limit is set with the numbers from step 1.

### Code

- **R7** The existing code editor, with its check, completion and help. Its place is
  *Beside*, *Below* or *Hidden*.
- **R8** A new Script chart starts with a working example for the project's classes. The
  list of examples is above the code: histogram, scatter, box plot.
- **R9** The script reaches nothing but its table and the files below the project folder
  (step 6, read only): it writes nothing, there is no network. So there is no trust question.

### Running

- **R10** It runs when the chart is shown, when the data changes and 600 ms after typing
  stops. If a run took longer than 1 s, typing no longer starts one; Ctrl+Enter does. This
  is how the export editor's test run works.
- **R11** It runs in the background, with a Stop button. A newer run replaces an older one.
- **R12** Nothing runs for a chart that isn't shown. The table is freed after each run; only
  the preview's rows stay.
- **R13** With a server, the table comes from there and the script runs on the user's
  computer.

### Output

- **R14** `plt.show()` shows all open figures and closes them, as in matplotlib. Several
  figures stand below each other. Figures are white, also in dark mode, like the saved file.
- **R15** `print` output shows under the picture.
- **R16** After an error the message with its line shows, a hint where we know one, and the
  last picture, greyed out.
- **R17** `savefig` is refused in the app, with the hint to use "Save chart…".

### Saving

- **R18** Code, data choice and code place are saved in the view.
- **R19** "Save chart…" writes PNG, SVG, or the script with its data: `chart.py` and
  `chart.csv` in one folder. The script then runs unchanged in an installed Python, started
  in that folder.

## The direct table

The export writes every table through the trait `Sink` (`exports/local/table.rs`), with one
implementation for CSV and one for XLSX. A third one fills columns instead of a file. Names,
rows, order and units are then the export's by construction, and it works with a server,
because the rows come through `ResultsSource`.

What it has to get right to equal `read_csv` of the exported file:

| Case | In the CSV | In the column |
|---|---|---|
| Single-precision value | `85.7411` | 85.7411, not 85.74109649658203 (`as_printed` does this) |
| Only whole numbers, none missing | `12` | `int64` |
| Whole numbers with gaps | `12`, empty | `float64` with NaN |
| Nothing at all | empty | `float64`, all NaN |
| Class named `NA`, `null`, … | `NA` | missing, as pandas reads it |
| Class whose names are all numbers | `1` | `int64`, as pandas reads it |

Repeated texts (image, class) are stored once and shared by the rows.

`Host` gets a method that may answer a path with a finished table. `read_csv` asks it first
and reads a file only when there is none, so export scripts behave as before. `usecols`,
`nrows`, `index_col` and the other arguments work on both.

### Measured

5.5 million objects (`bench_script_table`, release), table with image, class, area; "with
ID": also the object ID, 345 MB as CSV:

| | Peak RAM | Time |
|---|---|---|
| `read_csv` of the CSV, before step 5 | 2618 MB | 5.6 s |
| `read_csv` of the CSV, now | 841 MB | 1.5 s |
| pandas 2.2.3, with ID (file of the same shape) | 831 MB | 2.9 s |
| Direct table, from the object list's pages | 1187 MB | 10.3 s |
| Direct table, column by column (as built) | 755 MB | 1.6-2.0 s |
| ... with 4 cores | 650 MB | 2.7 s |
| One image (2,870 objects), direct table | 141 MB | 0.07 s |

The table itself takes 296 MB, the database's own cache about 130 MB. The rest is working
memory of the database's threads: fewer cores, less of it. The size of a piece (50,000 to
1 million objects) hardly changes the peak, only the time.

**How it reads:** `ResultsSource::get_object_columns` gives the object list column by column,
only the columns asked for, 500,000 objects at a time. A column of other objects
(children, a parent) is read by a query of its own, one after the other: 5.5 million objects
with two values of their parent take 8 s and 1.5 GB (9 s and 1.1 GB with 4 cores). Only older
results without the objects' measurement lists still come from the object list's pages. The CSV and XLSX
exports read the same way.

## Steps

Each step is usable and committed on its own.

1. **Direct table.** The third `Sink`, the `Host` method, `read_csv` on top of it. No user
   interface.
   - Done when a test compares it with `read_csv` of the exported file, for every case
     above and every kind of row: equal names, types and values.
   - Measured on 849 rows and on 5.5 million: time and peak RAM, against the CSV way.
   - Stop and discuss if 5.5 million rows need more than 500 MB or more than 5 s.
   - **State: done 2026-12-14.** Equal to the CSV for rows per object, image, group and
     folder. 5.5 million rows: 2 s, within the limit; 755 MB (650 MB with 4 cores), above the
     500 MB, most of it not the table.
2. **Running a chart script.** `plt.show()` hands its figures to the host; a function in
   `app` takes code and data choice and returns figures, output, error and preview. `show()`
   keeps doing nothing in export scripts.
   - Done when a test runs each example and the same files give the same figures in real
     matplotlib (the existing conformance suite).
   - **State: done 2026-12-14.** `app::charts::script::run`; the examples are
     `charts/script/*.py`, the conformance suite runs the same code. A figure is an SVG. One
     `show()` draws at most 200,000 points: above that the error says how to draw fewer.
   - For R6: 5.5 million objects with two values take 4-5.5 s and 1.7 GB, about 4 times the
     table itself; one image about 0.1 s and 133 MB.
3. **The chart type.** Panel with checkboxes, picture, preview, editor in three places,
   errors, saved in the view.
   - Done when checked in the running app, with blur on and in light and dark, and when the
     other chart types, startup time and idle RAM are unchanged.
   - **State: done 2026-12-14.** GUI: `results_state_controller/chart_script.rs`,
     `ui/results/results_script.slint`; the editor is the code editor panel with the use
     `chart-script`. The question of R6 comes above an estimated 500 MiB; it is asked again
     after another chart or analysis was shown. The examples use the first ticked values; they
     never change code by themselves.
4. **Save chart.** PNG, SVG, script with data.
   - Done when the saved folder runs in real Python without a change.
   - **State: done 2026-12-14.** GUI: `results_state_controller/chart_script_save.rs`. PNG and
     SVG are the figures on screen at the size of the code (`figsize`), several numbered
     `chart.png`, `chart_2.png`. The script goes into a new folder, so nothing is overwritten.
     The saved folder ran unchanged with pandas 2.2.3 and matplotlib 3.10.9. 5.5 million
     objects with two values: 196 MB, 2.3 s, 430 MB of RAM while it is saved.
5. **Leaner `read_csv`. Done 2026-12-14.** It kept the whole file and a text per cell. Now
   column by column, with types decided while reading. Helps export scripts now and step 6 later.
   - Done when the 385 MB file needs no more RAM than pandas (831 MB), and small files are
     not slower.
6. **Own files.** Scripts may read files below the project folder, read only, e.g.
   `layout.csv` with the treatment per well. Saving the script with its data copies them too.
   - **State: done 2026-12-14.** `app::charts::script::ProjectFiles`. Paths start at the
     project folder, `..` and links don't lead out of it; with a server the folder is there.
     `chart.csv` is always the chart's table. The project has to be saved. A changed file is
     read by the next run (Draw or Ctrl+Enter); nothing watches it. Which files a script
     reads is known from its last run: saving it before a run has finished leaves them out,
     and says so.

## Later

- **"Edit as script"** on the five existing chart types: a button that copies the chart
  into a new Script chart as code; the original stays as it is. Needs a generator per
  chart type and additions to our matplotlib subset (box colours, `bxp`, weights for
  `hist`, grid colour).

## Not decided

- **"Add to exports"**: draw the chart as a file after every analysis. The script would need
  its table in the export's folder.

## Not planned

- Clicking on points or bars of a script's picture.
- Installed Python or R inside the Charts tab.
- More than one table per chart.
