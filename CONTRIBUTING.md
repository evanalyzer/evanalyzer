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

## Building, testing and linting

Prerequisites (Rust version, native and system libraries) are listed in the
README under [Development Setup](README.md#development-setup).

```sh
cargo build                          # the app
cargo build --no-default-features    # without the desktop app (command line, server, worker)
cargo run -p evanalyzer_bin -- --project my.evaproj   # start the GUI with a project

cargo test                           # all tests
cargo test -p evanalyzer_core --lib  # the tests of one crate
cargo clippy                         # lints (workspace settings in Cargo.toml)
cargo fmt --check                    # formatting, checked by CI
```

CI also builds `evanalyzer_cfg` before `cargo fmt --check`, because its
`build.rs` regenerates some source files: run `cargo check -p evanalyzer_cfg`
first if you changed pipeline commands. How to add a pipeline command is
described in the README under
[Adding a pipeline command](README.md#adding-a-pipeline-command). Changes to
speed or memory use need before/after numbers; how to measure them is in
[BENCHMARK.md](BENCHMARK.md).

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
  `cargo update-licenses` and commit the regenerated files (see the README
  under [Coverage, audit, SBOM and licenses](README.md#coverage-audit-sbom-and-licenses)).
- **Images, data and models** (test data, example images, trained models,
  model weights) need a license that allows redistribution and commercial use.
  Name the source and license; test data attribution goes into
  `crates/core/tests/README.md`. Not usable: BBBC035 and other Cell Tracking
  Challenge data (copying forbidden, commercial use needs permission).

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
