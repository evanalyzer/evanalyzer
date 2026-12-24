---
title: System Requirements
description: Minimum and recommended hardware and software requirements for running EVAnalyzer.
---

For everyday images (e.g. 2048 x 2048 px microscope images) an ordinary laptop is enough. More power is only needed for whole slides, very large batches or AI models.

## Hardware by Use Case

- **Everyday images** - single images up to ~4096 x 4096 px, batches of hundreds to thousands, classic analyses (threshold, objects, measurements, colocalization).
- **Large batches** - 10,000+ images or millions of objects.
- **Whole slides** - slide scans of several gigapixels.
- **AI models** - [Cellpose](/commands/ai-segmentation/cellpose/), [StarDist](/commands/ai-segmentation/stardist/), [U-Net](/commands/ai-segmentation/unet/), [SpotNet](/commands/ai-segmentation/spotnet/).

|                   | Everyday images   | Large batches           | Whole slides                           | AI models                                                              |
| ----------------- | ----------------- | ----------------------- | -------------------------------------- | ---------------------------------------------------------------------- |
| **Minimum**       | 2 cores, 4 GB RAM | 4 cores, 8 GB RAM       | 4 cores, 8 GB RAM                      | 4 cores, 8 GB RAM (runs on the CPU, slowly)                            |
| **Recommended**   | 4 cores, 8 GB RAM | 8 cores, 16 GB RAM, SSD | 8+ cores, 16-32 GB RAM, SSD            | 8+ cores, 16-32 GB RAM, discrete GPU                                   |
| **Disk**          | 2 GB + results    | 20 GB+ free, SSD        | 50-100 GB+ free, SSD (temporary files) | 5 GB+ (models)                                                         |
| **Graphics card** | Not needed        | Not needed              | Not needed                             | Not required; a discrete GPU recommended - see [below](#gpu-for-ai-models) |

The analysis of everyday images needs only 0.2-0.5 GB of RAM (about 230 MB with one core, about 500 MB with four); the program with its image viewer adds about 0.5 GB. So EVAnalyzer runs on a 4 GB laptop next to the operating system and a browser. On a current CPU it analyses several to around ten 2048 x 2048 images per second.

EVAnalyzer adapts to weaker computers by itself: it picks threads and cache sizes from the free RAM, so large datasets still run, just more slowly. It can also draw without a graphics card (`Settings > Viewport > Draw in software`).

Every analysis writes how much RAM it needs at least to its log (_"This job needs at least … of RAM (this computer: …)"_) and warns if that is more than the computer has - smaller images, fewer channels or a smaller AI model need less. The command picker shows each step's RAM too.

To keep the computer usable during a long analysis, limit the cores and RAM EVAnalyzer may use under `Settings > Viewport > Most CPU cores` and `Most RAM`, or on the command line with `--max-threads N` / `--max-ram MB`.

## Operating Systems

| Operating system | Supported                                                                                                                                                                                                                                                                                                                                                                                                                | AI models                                              |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------ |
| **Windows**      | Windows 10 and 11, 64-bit (x86-64 and ARM64)                                                                                                                                                                                                                                                                                                                                                                             | CPU or discrete GPU                                    |
| **Linux**        | Linux (x86-64 and ARM64) with glibc 2.39 or newer, for example:<ul><li>Ubuntu 24.04 LTS or newer (also Linux Mint 22+, Pop!_OS 24.04+, elementary OS 8+)</li><li>Debian 13 (trixie) or newer</li><li>Fedora 40 or newer</li><li>RHEL / Rocky Linux / AlmaLinux 10 or newer</li><li>openSUSE Leap 16 or Tumbleweed</li><li>Arch Linux, Manjaro (current)</li></ul>On X11 the package `libxkbcommon-x11-0` is also needed. | CPU or discrete GPU                                    |
| **macOS**        | macOS 11 or newer, Apple Silicon (M1 or newer) or Intel                                                                                                                                                                                                                                                                                                                                                                  | CPU (Apple GPU not used), Intel: or discrete GPU       |

Older versions - e.g. Ubuntu 22.04, Debian 12, RHEL/Rocky 8 or 9 - are not supported: please update to one of the versions above. On a server or compute cluster you can't update, run the command line from the [Docker image](/cli/cli/#docker-and-compute-clusters) (with Docker or Apptainer) instead. The [command-line packages](/getting-started/installation/#command-line-packages-and-docker) need no `libxkbcommon-x11-0`.

## GPU for AI models

There is one package per operating system and processor - the same package runs AI models on the CPU and on a GPU. No CUDA or other GPU download is needed.

- **Which GPUs are used** - every discrete GPU, i.e. a graphics card with its own memory (NVIDIA, AMD or Intel Arc), with a current graphics driver that supports **Vulkan** (Windows and Linux). With several, AI uses all of them.
- **Which are not** - integrated GPUs, which share the computer's RAM (e.g. Intel graphics in most laptops, the GPU part of AMD's laptop processors), and software renderers. On such a computer AI runs on the CPU.
- **macOS** - Apple Silicon's GPU shares the RAM and counts as integrated, so there AI models always run on the CPU. On an Intel Mac a discrete AMD GPU can be used, through Metal; this is not tested yet - if it causes problems, keep AI on the CPU with the setting **AI models only on the CPU**.
- **GPU memory** - an image the GPU has no room for is run on the CPU instead; the GPU stays in use for the others. The first model run on a GPU takes longer (about 28 s more for Cellpose-SAM), as EVAnalyzer tunes the model for that GPU once and keeps the result.

To see whether AI runs on the GPU, open **EVA › About › System**. The **GPU** row names the GPU AI runs on, or says why it runs on the CPU: _None found_, _Only discrete GPUs are used - AI runs on the CPU_ or _Not in the AI devices - AI runs on the CPU_ (the GPU was left out with `--ai-devices`). See [Checking the GPU](/getting-started/installation/#checking-the-gpu) and [Where AI models run](/ai-analysis/overview/#where-ai-models-run).

## AI assistant

The [AI assistant](/ai-assistant/overview/) needs no hardware of its own when
it asks Claude or another cloud service - only an internet connection. An
open model with Ollama needs a GPU with enough memory for it: 8 GB for
questions with a small model, 16 to 80 GB to build pipelines well. Run it
on a GPU server and connect to it rather than on a laptop - see
[Open Models with Ollama](/ai-assistant/ollama/). The GPU for the AI assistant
and the one for AI models in the pipeline are independent; Ollama doesn't
need Vulkan.

:::note[Good to know]

- **Temporary disk space for whole slides** - only used when RAM is short: up to width x height x channels x 4 bytes per image plane, e.g. about 29 GB for a 60,000 x 40,000 px RGB slide. The files are deleted automatically.
- **Results files** - about 0.5 GB per million objects.
  :::
