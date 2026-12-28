//! # args
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-26
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use clap::{Args, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum CliCommand {
    /// Run a project's pipelines over its images into a new results database
    Analyze(AnalyzeArgs),
    /// Create, inspect, check and cite project files
    #[command(subcommand)]
    Project(ProjectSubCommand),
    /// View and export results databases
    #[command(subcommand)]
    Results(ResultsSubCommand),
    /// Analyses on the --remote server
    #[command(subcommand)]
    Jobs(JobsSubCommand),
    /// A project's exports: the tables, images and scripts written from a
    /// run's results (docs/dev/exports.md)
    #[command(subcommand)]
    Export(ExportSubCommand),
    /// Train a classifier or a deep-learning network from a project's
    /// annotations
    ///
    /// The model is saved under the project's `models/` folder.
    #[command(subcommand)]
    Train(TrainSubCommand),
    /// Python scripts of exports and Script steps
    #[command(subcommand)]
    Script(ScriptSubCommand),
    /// Create or change a project's pipelines with an LLM: Claude, or a
    /// local model (docs/manual/ai-assistant/overview.md)
    #[command(subcommand)]
    Llm(LlmSubCommand),
}

#[derive(Subcommand)]
pub enum LlmSubCommand {
    /// A project built as the prompt asks: the --project changed (steps
    /// and pipelines may be added, removed or replaced), else a new one;
    /// written to --out
    Build(LlmRunArgs),
    /// An answer to a question about EVAnalyzer or image processing,
    /// printed; with --project the model sees it too. Nothing is changed
    Ask(LlmRunArgs),
    /// The AI connections, their settings and which have an API key
    List,
    /// The models an OpenAI-compatible connection's server offers (the
    /// saved one is marked with *), one per line
    Models(LlmModelsArgs),
    /// Store the API key of a connection, read from the input (not an
    /// argument: it would stay in the shell history)
    SetKey(LlmKeyArgs),
}

#[derive(Args)]
pub struct LlmRunArgs {
    /// What the model should do or answer, e.g. "count DAPI nuclei and
    /// measure their GFP intensity"
    #[arg(long)]
    pub prompt: String,
    /// The project as it is now: build changes it, ask answers about it
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// build: where the project is written (.evaproj); an existing file is
    /// not overwritten
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// The AI connection by its name or id (default: the one ask or build
    /// is set to ask, see `llm list`)
    #[arg(long)]
    pub connection: Option<String>,
    /// The model instead of the connection's saved one
    #[arg(long)]
    pub model: Option<String>,
    /// An example project shown to the model; its description is the
    /// example's prompt. Can be given several times
    #[arg(long = "example")]
    pub examples: Vec<PathBuf>,
    /// More to know, e.g. the pixel size or what was tried before
    #[arg(long, default_value = "")]
    pub context: String,
    /// Print the chat that would be sent instead of sending it (its size
    /// goes to stderr)
    #[arg(long)]
    pub print_prompt: bool,
}

#[derive(Args)]
pub struct LlmModelsArgs {
    /// The AI connection by its name or id (default: the one in use)
    #[arg(long)]
    pub connection: Option<String>,
    /// Ask this address instead of the connection's, up to its version,
    /// e.g. https://openrouter.ai/api/v1
    #[arg(long)]
    pub url: Option<String>,
}

#[derive(Args)]
pub struct LlmKeyArgs {
    /// The AI connection the key is for, by its name or id (see `llm list`)
    pub connection: String,
    /// Delete the stored key instead
    #[arg(long)]
    pub remove: bool,
}

#[derive(Subcommand)]
pub enum ScriptSubCommand {
    /// Check a script without running it: everything the app would refuse,
    /// with its line and column
    ///
    /// As an export script (pandas, matplotlib, files below --input and
    /// --output), or with --pipeline as a Script step's script.
    Check(ScriptCheckArgs),
}

#[derive(Args)]
pub struct ScriptCheckArgs {
    /// The Python file (.py)
    pub file: PathBuf,
    /// Check it as a Script step's script (the `evanalyzer` module)
    #[arg(long)]
    pub pipeline: bool,
}

#[derive(Subcommand)]
pub enum TrainSubCommand {
    /// A pixel or object classifier (Random Forest, KNN, MLP): `.evamodel`
    Classifier(TrainClassifierArgs),
    /// A deep-learning network (SpotNet) as the app's Deep-Learning tab
    /// trains it: `.safetensors`
    ///
    /// One line per epoch: the training loss and, when it checks itself, how
    /// many of the held-back objects the network found. Ctrl+C stops after
    /// the current epoch and keeps the best model so far; a second Ctrl+C
    /// cancels without a model.
    Network(TrainNetworkArgs),
}

#[derive(Subcommand)]
pub enum ProjectSubCommand {
    /// Create a new empty project
    New(ProjectNewArgs),
    /// Print a project's images, classes and pipelines
    Info(ProjectInfoArgs),
    /// Check a project as a run would, or templates as the app uses them
    ///
    /// A project (.evaproj): its images on disk, its pipelines and modules
    /// as the editor checks them, and the channels the pipelines read
    /// against the images'. Warnings are printed; errors and missing images
    /// fail.
    ///
    /// A project template (.evatemplate), a library module (.evamodule) or
    /// a folder of them: each made into a project as the app does (a module
    /// used twice and inside another module, with its default values),
    /// checked as the editor checks it, its run's job made - and with
    /// --image a preview run on that image. Fails if one isn't usable.
    Validate(ValidateArgs),
    /// Write a project as a document: its citations or its pipelines
    #[command(subcommand)]
    Export(ProjectExportSubCommand),
}

#[derive(Subcommand)]
pub enum ProjectExportSubCommand {
    /// Write a project's methods paragraph and citations (Markdown)
    Cite(CiteArgs),
    /// Write all pipelines as Python, one function each, for documentation
    ///
    /// Every setting is written out; the header has the project's details,
    /// its classes and the citations. The file can't be imported or run.
    Script(ProjectScriptArgs),
}

#[derive(Subcommand)]
pub enum ResultsSubCommand {
    /// Export a results database to CSV or XLSX
    Export(ExportArgs),
    /// Print a summary and a page of rows of a results database
    View(ViewArgs),
    /// List a results database's column ids (for --group-by)
    Columns(ColumnsArgs),
}

#[derive(Subcommand)]
pub enum ExportSubCommand {
    /// List the project's exports
    List(ExportListArgs),
    /// Show one export's settings
    View(ExportViewArgs),
    /// Run an export on a run's results
    ///
    /// The files go where the export says (--output: there, this once).
    /// Internal scripts (kept in the project, sandboxed) always run;
    /// script files someone else wrote need --allow-scripts - there is
    /// nobody to ask; --no-scripts leaves all scripts out.
    Run(ExportRunArgs),
    /// The folders and scripts exports may run without asking (the same
    /// list as the app's Settings › Trusted scripts)
    #[command(subcommand)]
    Trust(TrustSubCommand),
}

#[derive(Subcommand)]
pub enum TrustSubCommand {
    /// List the trusted folders and scripts and whether each script still
    /// matches what was allowed
    List,
    /// Trust every script in a folder (e.g. a project's), also after it
    /// changes
    Folder(TrustPathArgs),
    /// Allow a script as it is now - it asks again once it changes
    Allow(TrustPathArgs),
    /// Take the trust of a folder or script back
    Revoke(TrustRevokeArgs),
}

#[derive(Args)]
pub struct TrustPathArgs {
    /// The folder or script (absolute on a --remote server)
    pub path: PathBuf,
}

#[derive(Args)]
pub struct TrustRevokeArgs {
    /// The folder or script, as `trust list` shows it
    #[arg(required_unless_present = "all")]
    pub path: Option<PathBuf>,
    /// Every folder and script
    #[arg(long, conflicts_with = "path")]
    pub all: bool,
}

#[derive(Args)]
pub struct ExportRunArgs {
    /// The export: its id or its name
    pub export: String,
    /// The project (.evaproj)
    #[arg(long)]
    pub project: PathBuf,
    /// The results: a .evadb file or its folder (default: the project's
    /// newest analysis)
    #[arg(long)]
    pub results: Option<PathBuf>,
    /// Write into this folder instead of the export's own output, this once
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Run the export's scripts without asking
    #[arg(long, conflicts_with = "no_scripts")]
    pub allow_scripts: bool,
    /// Leave the export's scripts out
    #[arg(long)]
    pub no_scripts: bool,
}

#[derive(Args)]
pub struct ExportListArgs {
    /// The project (.evaproj)
    #[arg(long)]
    pub project: PathBuf,
    /// Print the exports as JSON, as the project file has them
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct ExportViewArgs {
    /// The export: its id or its name
    pub export: String,
    /// The project (.evaproj)
    #[arg(long)]
    pub project: PathBuf,
    /// Print the export as JSON, as the project file has it
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum JobsSubCommand {
    /// List the running and recently finished analyses
    List,
    /// Follow an analysis again, e.g. after the connection dropped
    Attach(AttachArgs),
}

#[derive(Args)]
pub struct AttachArgs {
    /// Id of the analysis, as `jobs list` shows it (default: the running one)
    #[arg(long)]
    pub job: Option<String>,
}

#[derive(Args)]
pub struct AnalyzeArgs {
    /// Project file (.evaproj) to analyze
    #[arg(long)]
    pub project: PathBuf,

    /// Image folder to scan and use as the project's image root
    ///
    /// If omitted, the project's saved image list is used as it is.
    #[arg(long)]
    pub images: Option<PathBuf>,

    /// Number of images to process in parallel (default: number of CPUs minus 1)
    #[arg(long)]
    pub threads: Option<usize>,

    /// Name of the run: its results folder and .evadb file
    ///
    /// If omitted, a random two-word name is generated.
    #[arg(long)]
    pub job_name: Option<String>,

    /// Change a step's setting for this run (repeatable)
    ///
    /// E.g. `--set "Varroa detection.9.minSize=100"`: the pipeline's name,
    /// the step's `id` in the project file, the setting's name there (or as
    /// in the editor, `min_size`) and the value. The project file stays as
    /// it is; the run's copy of it next to the results records the values
    /// it ran with.
    #[arg(long = "set", value_name = "SETTING=VALUE")]
    pub set: Vec<String>,

    /// Run this export afterwards instead of those set to run after every
    /// run (id or name, repeatable)
    #[arg(long = "export", value_name = "EXPORT", conflicts_with = "no_exports")]
    pub exports: Vec<String>,

    /// Run no export afterwards
    #[arg(long)]
    pub no_exports: bool,

    /// Let the exports run their scripts without asking
    #[arg(long)]
    pub allow_scripts: bool,
}

/// What every training takes.
#[derive(Args)]
pub struct TrainCommonArgs {
    /// Project file (.evaproj) to train from
    ///
    /// The images marked for training in the app's images list are the
    /// training data (a network also checks itself on the ones marked
    /// Validation; a classifier doesn't check itself). No image marked:
    /// nothing.
    #[arg(long)]
    pub project: PathBuf,

    /// Train on this one image instead of the marked ones
    ///
    /// As the project's image list has it (relative to its image folder).
    #[arg(long)]
    pub image: Option<PathBuf>,

    /// Name of the saved model file under <project-dir>/models/
    ///
    /// If omitted, the name from --settings's metadata.
    #[arg(long)]
    pub model_name: Option<String>,

    /// How the analyses using the model handle z-stacks
    ///
    /// Each annotation is trained on its own plane (single-/all-stacks) or
    /// on the projection of its time frame.
    #[arg(long, value_enum, default_value = "single-stack")]
    pub z_stack_handling: ZStackHandlingArg,
}

#[derive(Args)]
pub struct TrainClassifierArgs {
    #[command(flatten)]
    pub common: TrainCommonArgs,

    /// JSON file describing the model
    ///
    /// An `AiLearningSettings` document: metadata, backend hyperparameters
    /// (Random Forest / KNN / MLP), the features and the class labels to
    /// train.
    #[arg(long)]
    pub settings: PathBuf,

    /// Image channel to read (pixel classifiers only)
    #[arg(long, default_value_t = 0)]
    pub channel: i32,
}

#[derive(Args)]
pub struct TrainNetworkArgs {
    #[command(flatten)]
    pub common: TrainCommonArgs,

    /// JSON file describing the training
    ///
    /// A `DeepLearningSettings` document - what the Deep-Learning tab sets:
    /// the model, the classes (what it learns, the training and validation
    /// areas), the channels, the training values, the seed and the device.
    /// What it leaves out is the tab's default, e.g. a SpotNet of the spots
    /// of class 6 in channel 0 with channel 3 as reference:
    /// `{"classes": {"objects": {"GLOBAL": 6}}, "channels": [0, 3]}`.
    #[arg(long)]
    pub settings: PathBuf,

    /// Train this many epochs instead of the file's
    #[arg(long)]
    pub epochs: Option<usize>,

    /// Train on this device instead of the file's
    #[arg(long, value_enum)]
    pub device: Option<TrainDeviceArg>,

    /// Fine-tune this model file (`.safetensors`) instead of the file's
    /// start
    #[arg(long)]
    pub start_from: Option<PathBuf>,

    /// Also write every epoch's numbers into this CSV file
    #[arg(long)]
    pub log: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum TrainDeviceArg {
    /// The first GPU AI runs on - the CPU when there is none
    Gpu,
    Cpu,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum ZStackHandlingArg {
    SingleStack,
    AllStacks,
    MaxIntensity,
    MinIntensity,
    AvgIntensity,
    SumIntensity,
    TakeTheMiddle,
}

#[derive(Args)]
pub struct ProjectInfoArgs {
    /// Project file (.evaproj) to inspect
    #[arg(long)]
    pub project: PathBuf,

    /// Print machine-readable JSON instead of a human-readable summary
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct ProjectNewArgs {
    /// Project file (.evaproj) to create
    #[arg(long)]
    pub project: PathBuf,
}

#[derive(Args)]
pub struct ValidateArgs {
    /// Project file (.evaproj), template (.evatemplate), module
    /// (.evamodule) or a folder of templates and modules to validate
    #[arg(long)]
    pub project: PathBuf,

    /// Templates and modules: an image to run a preview of each on
    #[arg(long)]
    pub image: Option<PathBuf>,

    /// Check the project with a step's setting changed (repeatable)
    ///
    /// As `analyze --set`, e.g. `--set "Varroa detection.9.minSize=100"`:
    /// checks the project as `analyze` with these overrides would run it.
    /// The project file stays as it is.
    #[arg(long = "set", value_name = "SETTING=VALUE")]
    pub set: Vec<String>,
}

#[derive(Args)]
pub struct CiteArgs {
    /// Project file (.evaproj) to cite
    #[arg(long)]
    pub project: PathBuf,

    /// Markdown file to write (default: `citation.md` next to the project)
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Args)]
pub struct ProjectScriptArgs {
    /// Project file (.evaproj) whose pipelines to write
    #[arg(long)]
    pub project: PathBuf,

    /// Python file to write (default: `pipelines.py` next to the project)
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Args)]
pub struct ExportArgs {
    #[command(subcommand)]
    pub command: ExportCommand,
}

#[derive(Subcommand)]
pub enum ExportCommand {
    /// Export rows as a CSV file
    Csv(TableExportArgs),
    /// Export rows as an XLSX workbook
    Xlsx(TableExportArgs),
    /// Export the raw `objects` table as a Parquet file
    ///
    /// Unlike `csv`/`xlsx`, an unfiltered dump of every column of the
    /// results' `objects` table, as stored (lengths in nm). Results with
    /// measurements also get `<name>_measurements.parquet` next to it.
    Parquet(ParquetExportArgs),
    // Chart image export (histogram/scatter/heatmap PNGs) isn't wired up
    // yet: the current results backend (ResultCharts) only computes chart
    // *data* (bins/points/box stats) — actual pixel rendering only exists
    // in the GUI's Charts tab today, and the old "heatmap" here (a
    // cross-image object-centroid density map) has no equivalent in the
    // current API (ResultsGenerator::get_image_heatmap is per-image only).
    // Revisit once there's a real plotting path (`plotters` is already a
    // declared-but-unused dependency of evanalyzer_app) or a decision to
    // just export chart data as CSV/JSON instead of a rendered image.
}

#[derive(Args)]
pub struct TableExportArgs {
    /// Results database (.evadb) produced by `analyze`
    #[arg(long)]
    pub db: PathBuf,

    /// Output file path
    #[arg(long)]
    pub out: PathBuf,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub group: GroupArgs,

    #[command(flatten)]
    pub tracks: TrackArgs,

    /// The unit of lengths, areas and volumes (also in the column names:
    /// area_um2, area_nm2)
    #[arg(long, value_enum, default_value = "um")]
    pub length_unit: LengthUnitKind,

    /// End the intensity columns with their channel's name
    ///
    /// `intensity_mean_gray_ch0.dapi` instead of `intensity_mean_gray_ch0`,
    /// where the run recorded one name for the channel.
    #[arg(long)]
    pub channel_names: bool,

    /// One row per measurement value
    ///
    /// Image, plane, object or region, step, measurement, value - the
    /// measurement steps' values, like the results' `measurements` table.
    /// --columns picks measurements by key (`measurement:<key>`), none: all.
    #[arg(long, conflicts_with = "tracks")]
    pub measurements: bool,

    /// The project whose results view --view names (its .evaproj)
    #[arg(long, requires = "view")]
    pub project: Option<PathBuf>,

    /// Export as this List view of --project shows the results
    ///
    /// Its columns, classes, images and rows (a row per object, or per
    /// image with its aggregations). --images, --classes and --group-by win
    /// over it.
    #[arg(long, requires = "project", conflicts_with_all = ["tracks", "measurements"])]
    pub view: Option<String>,
}

#[derive(Copy, Clone, Default, ValueEnum)]
pub enum LengthUnitKind {
    #[default]
    Um,
    Nm,
}

/// `--tracks`: a row per track instead of per object.
#[derive(Args, Default)]
pub struct TrackArgs {
    /// A row per track instead of per object
    ///
    /// When it was seen, how far, fast and straight it moved, and the --agg
    /// statistics (default avg) of every numeric column over its time
    /// points.
    #[arg(long)]
    pub tracks: bool,

    /// --tracks: only tracks with at least this many time points
    #[arg(long, default_value_t = 1, requires = "tracks")]
    pub min_points: u32,

    /// --tracks: only tracks there from the first time point
    #[arg(long, requires = "tracks")]
    pub from_start: bool,

    /// --tracks: leave out tracks with an object touching the image edge
    #[arg(long, requires = "tracks")]
    pub no_edge: bool,

    /// --tracks: the speed's unit
    ///
    /// px-frame for results without a pixel size or frame interval.
    #[arg(long, value_enum, default_value = "um-min", requires = "tracks")]
    pub speed_unit: SpeedUnitKind,
}

#[derive(Copy, Clone, Default, ValueEnum)]
pub enum SpeedUnitKind {
    PxFrame,
    #[default]
    UmMin,
    UmS,
}

#[derive(Args)]
pub struct ParquetExportArgs {
    /// Results database (.evadb) produced by `analyze`
    #[arg(long)]
    pub db: PathBuf,

    /// Output file path
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args, Default)]
pub struct FilterArgs {
    /// Restrict to these image names (repeatable)
    #[arg(long = "image")]
    pub images: Vec<String>,

    /// Restrict to these class names (repeatable)
    #[arg(long = "class")]
    pub classes: Vec<String>,

    /// Transpose the output table
    #[arg(long)]
    pub transpond: Option<bool>,

    /// Only these time points: one ("3") or a range ("2-5"), 0-based
    ///
    /// Default: all.
    #[arg(long = "t", value_parser = parse_plane_range)]
    pub t_stacks: Option<std::range::Range<u32>>,

    /// Only these z-planes: one ("0") or a range ("0-4"), 0-based
    ///
    /// Default: all.
    #[arg(long = "z", value_parser = parse_plane_range)]
    pub z_stacks: Option<std::range::Range<u32>>,
}

/// `--t`/`--z`: "3" or "2-5" (both ends included) as a range.
pub(crate) fn parse_plane_range(text: &str) -> Result<std::range::Range<u32>, String> {
    let (start, end) = text.split_once('-').unwrap_or((text, text));
    let number = |value: &str| {
        value
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("\"{text}\" isn't a number or a range like 2-5"))
    };
    let (start, end) = (number(start)?, number(end)?);
    if end < start {
        return Err(format!("\"{text}\": the range ends before it starts"));
    }
    Ok(std::range::Range {
        start,
        end: end + 1,
    })
}

#[derive(Args, Default)]
pub struct GroupArgs {
    /// Aggregate rows instead of exporting one row per object
    #[arg(long, value_enum)]
    pub group_by: Option<GroupByKind>,

    /// Regex on the image name for --group-by group / regex
    ///
    /// Its first capture group is the group.
    #[arg(long)]
    pub group_regex: Option<String>,

    /// Statistics of every numeric column when grouping, e.g. avg,stdev
    ///
    /// Comma-separated. Default: avg; for a time course (class, well,
    /// group, folder, regex, track) avg,stdev. q1/q3 only for a time
    /// course.
    #[arg(long, value_enum, value_delimiter = ',')]
    pub agg: Vec<AggKind>,

    /// Time course values relative to each line's first time point
    ///
    /// t0: in % of it.
    #[arg(long, value_enum)]
    pub normalize: Option<NormalizeKind>,

    /// Time course table layout
    ///
    /// long: a row per time point × line. wide: per value and statistic, a
    /// row per time point and a column per line (CSV: one file each, next
    /// to --out as <name>_<value>.csv).
    #[arg(long, value_enum, default_value = "long")]
    pub layout: LayoutKind,

    /// Time course per track, with each track's parents' history
    ///
    /// A daughter's line starts with its mother's track, a fused track has
    /// a line per parent (results with divisions or fusions).
    #[arg(long)]
    pub with_parents: bool,

    /// Additionally split each group by object class
    #[arg(long)]
    pub group_by_class: bool,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum GroupByKind {
    /// A row per image and class, per time point
    Image,
    /// Time course: a line per class, every image pooled
    Class,
    /// Time course: a line per well (from the image names)
    Well,
    /// Time course: a line per group - --group-regex's first capture group
    Group,
    /// Time course: a line per folder
    Folder,
    /// Time course: same as group
    Regex,
    /// Time course: a line per track
    Track,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum NormalizeKind {
    None,
    T0,
}

#[derive(Copy, Clone, Default, ValueEnum)]
pub enum LayoutKind {
    #[default]
    Long,
    Wide,
    Both,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum AggKind {
    Min,
    Max,
    Avg,
    Median,
    Stdev,
    Sum,
    Q1,
    Q3,
}

#[derive(Args)]
pub struct ViewArgs {
    /// Results database (.evadb) produced by `analyze`
    #[arg(long)]
    pub db: PathBuf,

    /// Zero-based page index
    #[arg(long, default_value_t = 0)]
    pub page: usize,

    /// Rows per page
    #[arg(long, default_value_t = 25)]
    pub limit: usize,

    /// Also show per-channel intensity columns
    #[arg(long)]
    pub channels: bool,

    /// Print machine-readable JSON instead of a human-readable table
    #[arg(long)]
    pub json: bool,

    #[command(flatten)]
    pub filter: FilterArgs,

    #[command(flatten)]
    pub tracks: TrackArgs,
}

#[derive(Args)]
pub struct ColumnsArgs {
    /// Results database (.evadb) produced by `analyze`
    #[arg(long)]
    pub db: PathBuf,

    /// Print machine-readable JSON instead of a human-readable table
    #[arg(long)]
    pub json: bool,
}
