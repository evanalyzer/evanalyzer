# EVAnalyzer
***Enhanced Visual Analyzer***

<div align="center">

[![Documentation](https://img.shields.io/badge/docs-evanalyzer.org-009933)](https://evanalyzer.org)
[![Image.sc forum](https://img.shields.io/badge/dynamic/json.svg?label=forum&url=https%3A%2F%2Fforum.image.sc%2Ftags%2Fevanalyzer.json&query=%24.topic_list.tags.0.topic_count&colorB=brightgreen&suffix=%20topics&logo=data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAA4AAAAOCAYAAAAfSC3RAAABPklEQVR42m3SyyqFURTA8Y2BER0TDyExZ+aSPIKUlPIITFzKeQWXwhBlQrmFgUzMMFLKZeguBu5y+//17dP3nc5vuPdee6299gohUYYaDGOyyACq4JmQVoFujOMR77hNfOAGM+hBOQqB9TjHD36xhAa04RCuuXeKOvwHVWIKL9jCK2bRiV284QgL8MwEjAneeo9VNOEaBhzALGtoRy02cIcWhE34jj5YxgW+E5Z4iTPkMYpPLCNY3hdOYEfNbKYdmNngZ1jyEzw7h7AIb3fRTQ95OAZ6yQpGYHMMtOTgouktYwxuXsHgWLLl+4x++Kx1FJrjLTagA77bTPvYgw1rRqY56e+w7GNYsqX6JfPwi7aR+Y5SA+BXtKIRfkfJAYgj14tpOF6+I46c4/cAM3UhM3JxyKsxiOIhH0IO6SH/A1Kb1WBeUjbkAAAAAElFTkSuQmCC&style=flat&color=009933)](https://forum.image.sc/tag/evanalyzer)
[![GitHub Release](https://img.shields.io/github/v/release/evanalyzer/evanalyzer?include_prereleases)](https://github.com/evanalyzer/evanalyzer/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/evanalyzer/evanalyzer/total)](https://github.com/evanalyzer/evanalyzer/releases)
[![CI](https://github.com/evanalyzer/evanalyzer/actions/workflows/ci.yml/badge.svg)](https://github.com/evanalyzer/evanalyzer/actions/workflows/ci.yml)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fevanalyzer.github.io%2Fevanalyzer%2Fcoverage-badge.json)](https://evanalyzer.github.io/evanalyzer/)
[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/license-PolyForm_Noncommercial-blue)](#license)
[![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey)](https://github.com/evanalyzer/evanalyzer/releases/latest)

<a href="https://slint.dev">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/MadeWithSlint-logo-dark.svg">
    <img src=".github/assets/MadeWithSlint-logo-light.svg" height="40" alt="Made with Slint">
  </picture>
</a>

**Find, classify and measure objects in microscopy images - reproducibly, on ordinary computers.**

![EVAnalyzer](.github/assets/screenshot.webp)

</div>

EVAnalyzer is a desktop application for bioimage analysis. You build a pipeline
of steps, tune it live on the image, and run it over thousands of images or
whole slides. Results go into one database you can explore, chart and export.

- **Reads microscopy and whole-slide formats directly** - CZI, ND2, LIF, VSI,
  OME-TIFF, SVS, NDPI, MRXS and more, with pyramids, z-stacks, time series and
  multi-well plates.
- **Pipelines you tune on the image** - filters, thresholds, watershed, AI
  segmentation (Cellpose-SAM, StarDist, U-Net), trained pixel and object
  classifiers; every change is previewed right away.
- **Measurements checked against CellProfiler and ImageJ** - intensity, shape,
  texture, colocalization, neighbors and parent/child relations.
- **Tracking and filaments** - follow objects over time (LAP, Kalman and
  overlap trackers) and trace filaments and neurite trees.
- **Python built in** - write a pipeline as a script with loops and conditions,
  or turn results into your own tables and plots. No Python installation needed.
- **Results in one place** - tables, plate heat maps and charts; export to CSV,
  Excel and Parquet.
- **Runs where your data is** - on your computer, from the command line, or on
  a shared workstation or server that others log in to.

Free for personal, academic, research and other non-commercial use. Commercial
use needs a separate license - see [License](#license).

## Download

Get the latest version from the
[releases page](https://github.com/evanalyzer/evanalyzer/releases/latest):

| System | File |
|---|---|
| Windows | `evanalyzer-windows-x86_64.zip`, for ARM PCs `evanalyzer-windows-arm64.zip` |
| macOS 11 or later | Apple Silicon: `evanalyzer-macos-arm64.tar.gz`, Intel: `evanalyzer-macos-x86_64.tar.gz` |
| Linux | `evanalyzer-linux-x86_64.tar.gz`, for ARM `evanalyzer-linux-arm64.tar.gz` |
| Linux without a desktop (command line and server) | `evanalyzer-cli-linux-x86_64.tar.gz`, `evanalyzer-cli-linux-arm64.tar.gz` |
| Docker, compute clusters | [`joda001/evanalyzer`](docker/README.md) (command line and server) |

Unpack the archive, keep its files together and start `evanalyzer`.

- **macOS** blocks the app at first, as it isn't notarized. Allow it once, in a
  terminal in the unpacked folder: `xattr -dr com.apple.quarantine evanalyzer`
- **Linux** needs glibc 2.39 or later (Ubuntu 24.04, Debian 13, Fedora 40,
  RHEL 10) and a few system libraries that most desktops already have:

  ```sh
  apt-get install libinput10 libxkbcommon0 libxkbcommon-x11-0 libfontconfig1 libgbm1
  ```

AI models run on a discrete GPU when there is one (only the normal graphics
driver is needed), else on the CPU.

**Checking a download.** Every file of a release comes with a provenance
attestation: proof that exactly this file was built by this repository's
release workflow from the tagged commit. With the
[GitHub CLI](https://cli.github.com/):

```sh
gh attestation verify evanalyzer-linux-x86_64.tar.gz -R evanalyzer/evanalyzer
gh attestation verify oci://joda001/evanalyzer:<version> -R evanalyzer/evanalyzer   # Docker image
```

Without it, compare the file's SHA-256 (`sha256sum`, on Windows
`certutil -hashfile <file> SHA256`) with `SHA256SUMS` on the release page.
The Windows programs are additionally signed (Authenticode).

## Quick start

1. **Select image folder…** on the start page opens your images in a new
   project.
2. In **Pipelines**, add steps with **Add step** (`Ctrl K`): for example load a
   channel, blur, threshold, then extract the objects. With *Auto preview* on,
   the image shows the effect of every change.
3. **Run** analyzes all images.
4. Explore tables and charts in **Results**, and write files in **Exports**.

The [user guide](https://evanalyzer.org) explains each step in detail.

## Where EVAnalyzer stores its data

Your settings and templates are in one folder in your home folder:

| System | Folder |
|---|---|
| Linux | `~/.evanalyzer/` |
| macOS | `~/evanalyzer/` |
| Windows | `C:\Users\<name>\evanalyzer\` |

```
evanalyzer/
├── settings.json      app settings, incl. the servers you trust
├── trust.json         the export scripts you allowed to run
├── llm_keys.json      API keys of the LLM providers (only you can read it)
├── templates/         your templates and modules
├── logs/crash.log     details of crashes, for bug reports
└── cache/gpu/         prepared AI code for your GPU; can be deleted
```

Copy `settings.json` and `templates/` to move your settings to another
computer. `trust.json`, `llm_keys.json` and `cache/` belong to this one: trust
is given to folders and scripts by their path, and API keys should not travel
with your settings ([docs/manual/ai-assistant/overview.md](docs/manual/ai-assistant/overview.md)). When you work on a server, the same folder
is in your home folder on the server. What a server itself stores is described in
[the server manual](docs/manual/remote/remote-control.md#server-data-folder).

## Documentation and help

- **User guide:** [evanalyzer.org](https://evanalyzer.org) - getting started,
  every pipeline step, the command line and running a server.
- **Running a server:** [docs/manual/remote/remote-control.md](docs/manual/remote/remote-control.md).
- **Export files and how results are grouped:** [docs/dev/exports.md](docs/dev/exports.md).
- **Creating pipelines with an LLM (Claude or a local model):** [docs/manual/ai-assistant/overview.md](docs/manual/ai-assistant/overview.md).
- **Known limitations:** [LIMITATIONS](LIMITATIONS) - worth reading before you
  rely on a result, above all for whole slides.
- **Questions:** ask on the [image.sc forum](https://forum.image.sc/tag/evanalyzer)
  with the tag `evanalyzer`.
- **Bugs and feature requests:** open an
  [issue](https://github.com/evanalyzer/evanalyzer/issues).
- **Security problems:** please report them privately, see
  [SECURITY.md](SECURITY.md).

## How to cite

If you use EVAnalyzer in your research, please cite the software and the
methods of the steps you used:

1. **Write the methods text:** *EVA › Export › Citations…* in the top bar (or
   `evanalyzer cli project export cite --project my.evaproj`) writes a Markdown file with a
   ready-to-paste methods paragraph - EVAnalyzer with its version, then each
   pipeline's steps with their citations - and the full reference list.
2. **Cite EVAnalyzer itself:**

   > Danmayr, J. (2026). *EVAnalyzer: Enhanced Visual Analyzer.*
   > https://github.com/evanalyzer/evanalyzer

   GitHub's "Cite this repository" button gives it as BibTeX or APA (from
   [`CITATION.cff`](CITATION.cff)). A paper is in preparation; this section
   will name it once it is published.

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to
build and test, how to add a pipeline command, the licensing rules and the
commit messages. Before your first pull request can be merged, you need to
accept the [Contributor License Agreement](CLA.md).

## License

EVAnalyzer is licensed under the
[PolyForm Noncommercial License 1.0.0](LICENSE): free for personal, academic,
research and other non-commercial use. Commercial use - in a company, in a
commercial product or service - needs a separate license; please
[open an issue](https://github.com/evanalyzer/evanalyzer/issues) or contact the
maintainer.

Contributions are accepted under the
[EVAnalyzer Contributor License Agreement](CLA.md): contributors keep their
copyright and grant the maintainer a license to publish their contributions
under any terms, including commercial licenses. See
[CONTRIBUTING.md](CONTRIBUTING.md).

Third-party components keep their own licenses (listed in the About dialog
and in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), which every release
archive carries next to `LICENSE`).
The image reader [scopeio](https://github.com/evanalyzer/scopeio) is by the same
author and also licensed under the PolyForm Noncommercial License 1.0.0.

## Acknowledgements

- [Slint](https://slint.dev/) - cross-platform UI toolkit
- [DuckDB](https://duckdb.org/) - in-process analytical database
- [ImageJ](https://imagej.net/) and [CellProfiler](https://cellprofiler.org/) - algorithms ported to EVAnalyzer and reference values for its tests
