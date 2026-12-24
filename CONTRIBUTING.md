# Contributing to EVAnalyzer

Thank you for helping to improve EVAnalyzer. Bug reports, ideas, fixes, new
pipeline commands, documentation and test data are all welcome. For larger
changes please open an issue first, so we can agree on the direction before
you spend time on it. Then fork the repository, work on a branch and open a
pull request.

## Contributor License Agreement

EVAnalyzer is published under the
[PolyForm Noncommercial License 1.0.0](LICENSE) and is also sold under
commercial licenses. To keep both possible, every contributor accepts the
[EVAnalyzer Contributor License Agreement](CLA.md) once. You keep the
copyright in your contribution; the CLA gives the maintainer a license to use
it and to license it under any terms.

To accept it, write this comment on your first pull request:

> I have read the EVAnalyzer CLA (version 2.0) and I agree to it.

It then covers all your contributions. Pull requests from contributors who
have not accepted the CLA cannot be merged.

## Development setup

### Prerequisites

- **Rust** 1.95 or later (2024 edition): `rustup update`
- **Native libraries** (DuckDB on Windows/macOS; Linux compiles it), downloaded
  once into `libs/`:

  ```sh
  libs/download.sh win            # or win-arm64 | mac
  ```

- **Linux system libraries** for the GUI:

  ```sh
  apt-get install libinput10 libxkbcommon0 libxkbcommon-x11-0 libfontconfig1 libgbm1
  ```

### Workspace

| Crate | What it does |
|---|---|
| `evanalyzer_core` | Image reading ([scopeio](https://github.com/evanalyzer/scopeio)), algorithms, objects, pipeline execution |
| `evanalyzer_cfg` | Project files and settings, generated pipeline command types |
| `evanalyzer_app` | Shared project state, local and remote backends |
| `evanalyzer_gui` | Slint desktop GUI |
| `evanalyzer_cli` | Headless command line (`evanalyzer cli ...`) |
| `evanalyzer_server` | Multi-user server (`evanalyzer server`, see [docs/manual/remote/remote-control.md](docs/manual/remote/remote-control.md)) |
| `evanalyzer_script` | The Python subset for scripts, see [docs/dev/script_engine.md](docs/dev/script_engine.md) |
| `evanalyzer_nn` | AI models (U-Net, StarDist, Cellpose-SAM on [burn](https://burn.dev)), trained classifiers, GPU/CPU runtime |
| `evanalyzer_bin` | The `evanalyzer` binary: GUI, CLI or server |

### Building

```sh
cargo build                          # the app
cargo build --no-default-features    # without the desktop app (command line, server, worker)
cargo run -p evanalyzer_bin -- --project my.evaproj   # start the GUI with a project
```

Release builds per platform (aliases in `.cargo/config.toml`):

| Target | Command | Notes |
|---|---|---|
| Linux x86-64 | `cargo build-linux` | |
| Linux ARM64 | `cargo build-linux-arm` | cross-compiling needs an arm64 sysroot with fontconfig - release builds run on an ARM runner |
| Windows x86-64 / ARM64 | `cargo build-win` / `cargo build-win-arm` | cross-compiled with [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) |
| macOS Apple Silicon / Intel | `cargo build-mac` / `cargo build-mac-intel` | native; set `DUCKDB_LIB_DIR`/`DUCKDB_INCLUDE_DIR` (see `libs/download.sh mac`) |

### AI models

The AI model steps (Cellpose-SAM, StarDist, U-Net) run on
[burn](https://burn.dev) in `evanalyzer_nn`, built into the program: on
discrete GPUs through wgpu (only the normal graphics driver, no CUDA), else
on the CPU (burn-flex). `--ai-devices` picks the devices, `--gpu-slots` the
parallel inferences per GPU. A GPU that fails an inference hands it to the
CPU.

Models are safetensors files (`.safetensors`) with EVAnalyzer's
architecture and settings in `__metadata__`, converted once by hand with the dev tools in `tools/`
(`convert_cellpose_sam.py`, `convert_stardist.py`,
`export_unet_weights.py` + the `convert_unet` example).

### Tools

```sh
rustup component add rustfmt
cargo install slint-lsp       # language server for .slint files
cargo install slint-viewer    # live preview of .slint files
```

To show the GUI from inside a dev container, allow X11 forwarding on the host
first: `xhost +local:docker`.

## Testing and linting

```sh
cargo test                           # all tests
cargo test -p evanalyzer_core --lib  # the tests of one crate
cargo clippy                         # lints (workspace settings in Cargo.toml)
cargo fmt --check                    # formatting, checked by CI
```

CI also builds `evanalyzer_cfg` before `cargo fmt --check`, because its
`build.rs` regenerates some source files: run `cargo check -p evanalyzer_cfg`
first if you changed pipeline commands.

The tests on real models (`#[ignore]`d, release build) need the model files
in `tests/` (see `.gitignore`). Changes to speed or memory use need
before/after numbers; how to measure them is in [BENCHMARK.md](BENCHMARK.md).

### Code coverage

```sh
cargo install cargo-llvm-cov
rustup component add llvm-tools-preview

cargo llvm-cov                                  # terminal report
cargo llvm-cov --html                           # HTML report in target/llvm-cov/
cargo llvm-cov --lcov --output-path lcov.info   # lcov (e.g. VS Code Coverage Gutters)
```

### UI speed targets

| Action | Target | Why |
|---|---|---|
| Pan / drag | < 10 ms | must feel attached to the cursor |
| Zoom | < 16 ms | one frame, no lag |
| Channel toggle | < 100 ms | perceived as instant |
| Auto-adjust | < 200 ms | acceptable for a computation |

### Before a release

A set of analysis pipelines is run on reference images: object counts and
exported CSV files must match the expected values, and segmentation must
not get worse. The reference images and expected outputs are kept in a
separate test repository. The release steps are in
[docs/dev/releasing.md](docs/dev/releasing.md).

## Adding a pipeline command

Pipeline commands (`Blur`, `Threshold`, `Cellpose`, ...) are declared once, in
`evanalyzer_core`, and generated everywhere else:

1. Write a plain struct in `crates/core/src/algos/<category>/<name>.rs`:

   ```rust
   #[derive(CommandsMeta)]
   #[cmdsmeta(category = "segment", display_name = "My Command")]
   pub struct MyCommand {
       #[cmdsmeta(min = 1, max = 100, step = 1, default = 10)]
       pub some_number: usize,

       /// Path to a trained model.
       #[cmdsmeta(file_extensions = NN_MODEL_EXTENSIONS)]
       pub model_path: PathBuf,
   }

   impl ImageAlgorithm for MyCommand {
       fn execute(&self, ctx: &mut PipelineContext, cache: &mut GlobalPipelineCache) -> Result<(), InternalErrors> {
           /* ... */
       }
       fn name(&self) -> &'static str { "My Command" }
       fn cite(&self) -> Vec<&'static CitationMetadata> { vec![/* the method's publication */] }
       fn execution_scope(&self) -> ExecutionScope { ExecutionScope::Tile }
   }
   ```

   `ExecutionScope::Tile` runs the command per tile; `WholeImage` gets the
   whole image at once. The optional trait methods (RAM per tile pixel,
   measurement outputs, ...) are documented on `ImageAlgorithm` in
   `crates/core/src/algos.rs`.

2. Build. `crates/cfg/build/pipeline_commands_generator.rs` finds every
   `#[derive(CommandsMeta)]` struct and regenerates
   `crates/cfg/src/settings/pipeline_command.rs`,
   `crates/cfg/src/settings/pipeline_command_settings.rs` and
   `crates/core/src/job/algos_from_config.rs` (all `// @generated`): the
   settings type, the `PipelineCommand` variant, the editor parameters and the
   conversion to `MyCommand`. Nothing to wire up by hand.

Field types bring their own UI and behavior:

- `PathBuf` - a file picker, stored relative to the project so projects can be
  moved. `file_extensions` only narrows the picker's filter: a string
  (`"csv,txt"`) or a constant of `crates/cfg/src/file_extensions.rs`
  (`NN_MODEL_EXTENSIONS`).
- `ObjectClass` / `SegmentationClass` (also in `Vec`/`Option`) - a class
  picker, and listed in `PipelineCommand::object_classes()`. A trained model's
  own class ids use `ModelClass` / `ModelSegmentationClass` instead.
- `SizeUnits` / `SizeUnitsRel` - a unit picker (nm, px). It must name the
  sizes it belongs to: `#[cmdsmeta(unit_of = "min_size, max_size")]`, else the
  build fails. A size in nm then stops an image without a pixel size with a
  clear error.
- `#[cmdsmeta(section = "Detection")]` groups settings under a header on the
  step card and on a page of their own in the step's settings dialog.

The field keys are `default`, `min`, `max`, `step`, `unit`, `unit_of`, `key`,
`display_name`, `summary`, `optional`, `visibility`, `section`, `read_only`,
`file_extensions`, `script`, `measurement` and `measurement_id`. They are listed
with a comment each in `commands_meta_derive` in
`crates/core/macros/src/lib.rs`.

`PipelineCommand` variants are numbered alphabetically, so a new command
shifts the numbers of the ones after it. Run
`cargo test -p evanalyzer_cfg --test pipeline_command_coverage` and update
any number the test reports as shifted.

## File headers

Every source file starts with a license header. For Rust:

```rust
//! # my_file
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-25
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
```

The VS Code snippet `comm-file-header-open` (`.vscode/comments.code-snippets`)
writes it. Files that `crates/cfg/build.rs` pulls in with `include!()` use
`//` instead of `//!`. Slint and Python files use a two-line comment:
`Copyright <year> Joachim Danmayr.` / `Licensed under the PolyForm
Noncommercial License 1.0.0.`

## Licensing rules for code, dependencies and data

EVAnalyzer is a clean-room implementation, and it must stay possible to
license it commercially. So:

- **No copyleft code.** Never copy, translate or read the code of GPL, LGPL,
  AGPL or other copyleft projects while writing code for EVAnalyzer, nor of
  software whose license forbids reverse engineering. ImageJ's
  `AutoThresholder` is Landini's GPL plugin, not public-domain ImageJ 1 code;
  Ultralytics YOLO is AGPL; ilastik, QuPath, TrackMate and Fiji plugins are
  GPL.
- **Algorithms come from papers.** Implement a method from its publication and
  cite it (`CitationMetadata`). Other tools may only serve as black boxes for
  reference values or as documentation of a file or model format.
- **Ports from permissive code** (BSD, MIT, Apache, public domain) are allowed:
  name the source in the file header and add its full license text to
  `crates/gui/src/third_party_notices.json` (then regenerate
  `THIRD-PARTY-NOTICES.txt` with `cargo update-licenses`).
- **Dependencies must use permissive licenses** (for example MIT,
  Apache-2.0, BSD, Zlib, ISC), including all their own dependencies.
  `about.toml` lists the accepted licenses, and CI rejects anything else. The
  few reviewed exceptions are listed per crate in `about.toml`; a new
  exception needs the maintainer's approval. After changing dependencies, run
  `cargo update-licenses` and commit the regenerated files (see
  [Coverage, audit, SBOM and licenses](#coverage-audit-sbom-and-licenses)).
- **Images, data and models** (test data, example images, trained models,
  model weights) need a license that allows redistribution and commercial use.
  Name the source and license; test data attribution goes into
  `crates/core/tests/README.md`. Not usable: BBBC035 and other Cell Tracking
  Challenge data (copying forbidden, commercial use needs permission).

## Coverage, audit, SBOM and licenses

| What | Locally | In CI |
|---|---|---|
| Coverage | `cargo llvm-cov --html` (`cargo install cargo-llvm-cov`, `rustup component add llvm-tools-preview`) | `ci.yml` on `main` publishes the HTML report and badge to [GitHub Pages](https://evanalyzer.github.io/evanalyzer/); `release.yml` attaches `evanalyzer-<version>-coverage.lcov`, `-coverage-summary.txt` and `-coverage-html.zip` to every release |
| Dependency audit | `cargo audit` (`cargo install cargo-audit`) | `ci.yml` shows the result in the job summary; `release.yml` attaches `evanalyzer-<version>-audit.txt` and `.json` to every release; informational, not a gate |
| SBOM | `cargo cyclonedx --format json` (`cargo install cargo-cyclonedx`) | `release.yml` attaches `evanalyzer-<version>-sbom.cdx.json` to every release |
| Third-party licenses | see below | `ci.yml` (`licenses`) regenerates the list and fails if it differs from the committed one or a license isn't accepted; the test run fails if `THIRD-PARTY-NOTICES.txt` is out of date; `release.yml` puts `LICENSE` and `THIRD-PARTY-NOTICES.txt` into every archive |

After changing dependencies (adding or updating a crate, `cargo update`),
regenerate the license list and commit both files:

```sh
# The About dialog's license list (all crates, via cargo-about) and
# THIRD-PARTY-NOTICES.txt, built from that list and
# crates/gui/src/third_party_notices.json
cargo update-licenses
```

cargo-about must be exactly 0.9.3 (`about.toml` works around a bug of that
version, and another version may format the output differently):
`cargo install cargo-about --locked --version 0.9.3 --features cli` - the
devcontainer image has it. What isn't a crate (code ported from other
projects, fonts, icons, native libraries such as DuckDB) is kept by hand in
`crates/gui/src/third_party_notices.json`; run `cargo update-licenses` after
editing it too.

`about.toml` lists the accepted licenses. Copyleft licenses are rejected unless
reviewed and listed per crate there.

## Commit messages

Commit messages and pull request titles follow
[Conventional Commits](https://www.conventionalcommits.org/). The
`conventional-commits` workflow checks every pull request:

```
type(scope): description
```

- `scope` is optional, lowercase (`a-z`, `0-9`, `-`).
- The description starts right after `": "`, is at most 100 characters and
  doesn't end with a period.
- A `!` before the colon (`feat(cfg)!: ...`) marks a breaking change; explain
  it in a `BREAKING CHANGE:` footer.

| Type | Use it for |
|---|---|
| `feat` | A new feature or a new user-visible capability |
| `fix` | A bug fix, including results that were computed wrongly |
| `perf` | A speed or memory improvement without changing behavior |
| `refactor` | Restructured code without changing behavior or performance |
| `test` | New or changed tests only |
| `docs` | Documentation and comments only |
| `build` | Build system, Cargo features, dependencies (`build(deps)`) |
| `ci` | GitHub workflows and other CI configuration |
| `style` | Formatting or visual polish without changing behavior |
| `chore` | Maintenance that fits none of the above |
| `revert` | Reverting an earlier commit |

Common scopes are the crate or area a change is in: `core`, `gui`, `app`,
`cfg`, `ai`, `cli`, `server`, `results`, `viewport`, `deps`, `release`.

## Reporting bugs

Open an issue at
[github.com/evanalyzer/evanalyzer/issues](https://github.com/evanalyzer/evanalyzer/issues)
with:

- the EVAnalyzer version and your operating system,
- what you did, what you expected and what happened instead,
- error messages, and the project or pipeline file if it helps to reproduce
  the problem.

Sample images make many bugs much easier to find. Attach only images you are
allowed to share. Issue attachments are public and, like other contributions,
covered by the CLA. If an image should only help to reproduce the bug and not
become part of EVAnalyzer (for example as test data), mark it as "Not a
Contribution". If you cannot share an image at all, describe its format
(file type, size, channels, bit depth, microscope software) instead.

Security vulnerabilities are not reported as public issues; see
[SECURITY.md](SECURITY.md).

## Questions and contact

For questions about contributing or about commercial licenses, please
[open an issue](https://github.com/evanalyzer/evanalyzer/issues).
