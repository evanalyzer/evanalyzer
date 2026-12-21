#!/usr/bin/env python3
# Copyright 2026 Joachim Danmayr.
# Licensed under the PolyForm Noncommercial License 1.0.0.
"""Takes the documentation screenshots by driving the real EVAnalyzer GUI.

EVAnalyzer runs on its own virtual X display (Xvfb, 1440 x 900) with a
throw-away home folder, so nothing touches your desktop or your settings.
Every scene restarts the app, clicks its way to one screen and saves a WebP
into docs/manual/assets/screenshots/ as WebP.

    python3 tools/screenshots/take.py              # every scene
    python3 tools/screenshots/take.py pipeline compare   # only these
    python3 tools/screenshots/take.py --list
    python3 tools/screenshots/take.py --check      # shots go to .cache only

Set up once with tools/screenshots/setup.sh (see README.md there).

The clicks are screen coordinates of the 1440 x 900 window. When the UI's
layout changes, a scene clicks into the wrong place: run it alone with
--check, look at .cache/screenshots/check/<name>.webp and the step images
(--steps), and fix the coordinates in SCENES below.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / ".cache" / "screenshots"
OUT = ROOT / "docs" / "manual" / "assets" / "screenshots"
DISPLAY = os.environ.get("EVA_DISPLAY", ":99")
# The release build of this repo (`cargo build-linux`).
APP = Path(os.environ.get("EVA_APP", ROOT / "target" / "x86_64-unknown-linux-gnu" / "release" / "evanalyzer"))
DATA = Path(os.environ.get("EVA_DATA", "/data/ev_plate"))
PROJECT = DATA / "ev_plate.evaproj"
# The time-lapse for the Tracks screenshots (make_tracks.py).
TRACKS = Path(os.environ.get("EVA_TRACKS", "/data/ev_tracks"))
TRACKS_PROJECT = TRACKS / "ev_tracks.evaproj"
# The z-stack for the orthogonal views and the 3D view (make_zstack.py).
ZSTACK = Path(os.environ.get("EVA_ZSTACK", "/data/ev_zstack"))
ZSTACK_PROJECT = ZSTACK / "ev_zstack.evaproj"
# The H&E-like colour image for the RGB screenshots (make_rgb.py).
RGB = Path(os.environ.get("EVA_RGB", "/data/ev_rgb"))
RGB_PROJECT = RGB / "ev_rgb.evaproj"
# The neurons for the Trees view and the Sholl profile (make_neurons.py).
NEURONS = Path(os.environ.get("EVA_NEURONS", "/data/ev_neurons"))
NEURONS_PROJECT = NEURONS / "ev_neurons.evaproj"
# Spot images annotated for training a SpotNet (make_spots.py).
SPOTS = Path(os.environ.get("EVA_SPOTS", "/data/ev_spots"))
SPOTS_PROJECT = SPOTS / "ev_spots.evaproj"
# A file with several image series, for the "Which series" question
# (the app repo's tests/Slide1_distal_zoom_40x.vsi). Optional.
SERIES_IMAGE = os.environ.get("EVA_SERIES_IMAGE", "")
# The Ollama the AI assistant scene asks (its OpenAI-compatible address).
OLLAMA = os.environ.get("EVA_OLLAMA", "http://localhost:11434/v1")
W, H = 1440, 900

env = dict(os.environ, DISPLAY=DISPLAY, HOME=str(CACHE / "home"), SLINT_BACKEND="winit-software")
env.pop("WAYLAND_DISPLAY", None)  # else the window opens on the desktop's Wayland session


# -- Low level --------------------------------------------------------------

def sh(*args, **kw):
    return subprocess.run(args, env=env, check=False, capture_output=True, text=True, **kw)


def sleep(s):
    time.sleep(s)


def app_command():
    """The app, through the newer glibc of setup.sh when the system's is too old."""
    loader = CACHE / "glibc" / "usr" / "lib" / "x86_64-linux-gnu" / "ld-linux-x86-64.so.2"
    if loader.exists():
        lib = loader.parent
        return [str(loader), "--library-path", f"{lib}:/lib/x86_64-linux-gnu:/usr/lib/x86_64-linux-gnu", str(APP)]
    return [str(APP)]


def ensure_display():
    if sh("xdotool", "getdisplaygeometry").returncode == 0:
        return
    subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", f"{W}x{H}x24", "-nolisten", "tcp"],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(50):
        if sh("xdotool", "getdisplaygeometry").returncode == 0:
            return
        sleep(0.1)
    sys.exit("Xvfb didn't start")


_proc = None


def stop_app():
    global _proc
    if _proc and _proc.poll() is None:
        _proc.terminate()
        try:
            _proc.wait(10)
        except subprocess.TimeoutExpired:
            _proc.kill()
    _proc = None


def start_app(*args):
    """Starts the app (args go to it, e.g. --project) and sizes its window.
    Tries three times: now and then the app can't reach the X server at once."""
    global _proc
    for attempt in range(3):
        stop_app()
        log = open(CACHE / "app.log", "w")
        _proc = subprocess.Popen(app_command() + list(args), env=env, stdout=log, stderr=subprocess.STDOUT,
                                 stdin=subprocess.DEVNULL)
        for _ in range(160):
            if _proc.poll() is not None:
                break                  # it exited - try again
            win = sh("xdotool", "search", "--onlyvisible", "--name", "EVAnalyzer").stdout.split()
            if win:
                sh("xdotool", "windowsize", win[0], str(W), str(H))
                geo = sh("xdotool", "getwindowgeometry", win[0]).stdout
                if f"{W}x{H}" in geo:
                    sh("xdotool", "windowfocus", win[0])
                    sleep(3)
                    return
            sleep(0.25)
        ensure_display()
        sleep(2)
    sys.exit("EVAnalyzer's window didn't appear - see .cache/screenshots/app.log")


def fit_window():
    """Back to W x H when the window grew: some views (Results with a wide
    table) ask for more width once and the window keeps it - the right edge
    then falls off the screen and every right-aligned button moves."""
    win = sh("xdotool", "search", "--onlyvisible", "--name", "EVAnalyzer").stdout.split()
    if win and f"{W}x{H}" not in sh("xdotool", "getwindowgeometry", win[0]).stdout:
        sh("xdotool", "windowsize", win[0], str(W), str(H))
        sleep(1.5)


def click(x, y, wait=0.8):
    sh("xdotool", "mousemove", str(x), str(y), "click", "1")
    sleep(wait)
    fit_window()


def right_click(x, y, wait=0.8):
    sh("xdotool", "mousemove", str(x), str(y), "click", "3")
    sleep(wait)


def hover(x, y, wait=0.8):
    sh("xdotool", "mousemove", str(x), str(y))
    sleep(wait)


def away():
    """The pointer off every button, so no hover state or tooltip shows."""
    sh("xdotool", "mousemove", str(W - 1), str(H - 1))
    sleep(0.3)


def type_text(text, wait=0.8):
    sh("xdotool", "type", "--delay", "60", text)
    sleep(wait)


def key(*keys, wait=0.6):
    sh("xdotool", "key", *keys)
    sleep(wait)


def scroll(x, y, clicks):
    """Mouse wheel at x, y: positive clicks scroll up (zoom in on the image)."""
    button = "4" if clicks > 0 else "5"
    sh("xdotool", "mousemove", str(x), str(y))
    for _ in range(abs(clicks)):
        sh("xdotool", "click", button)
        sleep(0.25)
    sleep(0.8)


def drag_steps(start, delta, steps=12, wait=2.5):
    """A drag in small steps - the 3D view turns by the motion it sees."""
    x, y = start
    sh("xdotool", "mousemove", str(x), str(y), "mousedown", "1")
    for i in range(1, steps + 1):
        sh("xdotool", "mousemove", str(x + delta[0] * i // steps), str(y + delta[1] * i // steps))
        sleep(0.05)
    sh("xdotool", "mouseup", "1")
    sleep(wait)


def drag(points, wait=1.5):
    x, y = points[0]
    sh("xdotool", "mousemove", str(x), str(y), "mousedown", "1")
    for x, y in points[1:]:
        sh("xdotool", "mousemove", str(x), str(y))
        sleep(0.06)
    sh("xdotool", "mouseup", "1")
    sleep(wait)


_target = OUT
_steps = False
_step_n = 0


def shot(name, wait=1.0, crop=None):
    """The screen as docs/…/<name>.webp; `crop` (x, y, w, h) keeps only that part."""
    sleep(wait)
    fit_window()
    _target.mkdir(parents=True, exist_ok=True)
    png = CACHE / "last.png"
    path = _target / f"{name}.webp"
    for _ in range(3):             # now and then import writes an empty file
        png.unlink(missing_ok=True)
        sh("import", "-window", "root", str(png))
        if png.exists() and png.stat().st_size > 0:
            break
        sleep(1)
    # Lossless WebP, as the manual keeps them: about half a PNG's size.
    cut = ["-crop", "{2}x{3}+{0}+{1}".format(*crop), "+repage"] if crop else []
    sh("magick", str(png), *cut, "-define", "webp:lossless=true", "-define", "webp:method=6", str(path))
    print(f"  -> {path.relative_to(ROOT)}")


def step_shot(label):
    """With --steps, an image after each helper - to find where a scene goes wrong."""
    global _step_n
    if _steps:
        _step_n += 1
        d = CACHE / "steps"
        d.mkdir(parents=True, exist_ok=True)
        sh("import", "-window", "root", str(d / f"{_step_n:03d}-{label}.png"))


# -- Places in the window ------------------------------------------------------
# One name per thing clicked more than once, so a moved button is fixed once.

EVA = (36, 20)
ANNOTATE = (195, 20)
REFRESH_PREVIEW = (1139, 20)     # in the preview group left of "Auto preview"
COMPARE = (1110, 20)            # only with a breakpoint image, left of the preview group
RUN = (1343, 20)
MODE_IMAGES, MODE_PIPELINES, MODE_RESULTS = (34, 885), (104, 885), (175, 885)
IMAGE_ROW = (200, 367)           # 7th image of the list: A04_01
FIRST_IMAGE = (200, 187)
REFRESH_LIST = (375, 103)        # at the end of the folder line
LIST_GROUPS, LIST_SETTINGS = (318, 72), (372, 72)
PICK_CY5 = (92, 142)             # the Pipelines area's 2nd row: CY5 spots
PIPELINES_TITLE = (62, 72)       # the Pipelines area's title: folds it
NEW_PIPELINE = (352, 72)         # + at the end of that line
PIPELINE_MENU_X = 311            # a hovered pipeline row's ⋯ (Pipelines area), before its eye
STEP_Y = {n: 255 + 42 * (n - 1) for n in range(1, 13)}   # below the Pipelines area with its four rows
STEP_GUTTER_X, STEP_EXPAND_X, STEP_MENU_X, STEP_EYE_X = 40, 305, 327, 349   # hover buttons: note, ⤢, ⋯, eye last
ADD_STEP = (68, 838)             # "+ Add step" at the steps panel's foot
IMAGE_CENTER = (745, 450)
OVERLAY_KNOB = (503, 838)
EVA_VIEW = (70, 387)
VIEW_COLORS = {"light": (425, 652), "dark": (490, 652), "dim": (554, 652)}
# The views sit in the top bar after the analysis' name ("dilution_series ▾").
RESULTS_VIEW = {"list": (460, 20), "plate": (506, 20), "charts": (561, 20)}
NEW_VIEW = (662, 20)             # + after the views
ROWS_IMAGES = (584, 72)          # "A row per" Images
CHART = {"boxplot": (577, 72), "scatter": (672, 72), "over time": (737, 72), "profile": (800, 72),
         "script": (798, 72)}   # without profiles Script sits where Profile would
# The views follow the analysis' name - with a shorter one ("tracking", "neurons") they shift.
SHORT_LIST, SHORT_CHARTS, SHORT_TRACKS, SHORT_NEW_VIEW = (420, 20), (522, 20), (581, 20), (624, 20)
RESULTS_FULL, RESULTS_SPLIT = (1161, 20), (1260, 20)
EXPORT = (1383, 20)
CARD_BUTTON = (1277, 151)        # "Open well ›" / "Open image ›" on the right-hand card


# -- Steps used by several scenes --------------------------------------------

def open_project():
    start_app("--project", str(PROJECT))
    step_shot("project")


def open_image():
    click(*IMAGE_ROW, wait=3)
    step_shot("image")


def preview():
    click(*REFRESH_PREVIEW, wait=7)
    step_shot("preview")


def pipeline_cy5(with_preview=True):
    """Pipelines mode, CY5 spots shown, previewed, zoomed to ~200 %, overlay 34 %."""
    open_project()
    open_image()
    click(*MODE_PIPELINES, wait=1.5)
    click(*PICK_CY5, wait=1)
    if with_preview:
        preview()
        scroll(*IMAGE_CENTER, 11)
        drag([OVERLAY_KNOB, (490, 838), (478, 838)], wait=1)
    away()
    step_shot("pipeline")


def eva_view_menu():
    click(*EVA)
    hover(60, 380, wait=0.1)
    hover(*EVA_VIEW)


def set_colors(scheme):
    eva_view_menu()
    hover(400, 520, wait=0.1)
    click(*VIEW_COLORS[scheme])
    key("Escape")


def results(view="list"):
    open_project()
    click(*MODE_RESULTS, wait=2)
    click(595, 148, wait=5)        # the analysis in the "Analyses" list
    if view != "list":
        click(*RESULTS_VIEW[view], wait=4)
    away()
    step_shot(f"results-{view}")


# -- The scenes ---------------------------------------------------------------
# name -> function. A scene starts the app itself and saves one or more shots.

def sc_start_page():
    open_project()                 # so the recent projects list holds it
    start_app()
    shot("screenshot-start-page", 2)


def sc_series():
    if not SERIES_IMAGE:
        print("  (skipped - set EVA_SERIES_IMAGE to a file with several series)")
        return
    folder = DATA.parent / "slide"
    folder.mkdir(parents=True, exist_ok=True)
    dst = folder / Path(SERIES_IMAGE).name
    if not dst.exists():
        shutil.copy(SERIES_IMAGE, dst)
    # A project of just that folder (the folder dialog isn't scripted).
    project = json.loads(PROJECT.read_text())
    project["images"] = {"root": str(folder), "list": {}, "settings": project["images"]["settings"]}
    project["pipelines"], project["meta"]["name"] = [], "Slide"
    (folder / "slide.evaproj").write_text(json.dumps(project, indent=2))
    start_app("--project", str(folder / "slide.evaproj"))
    click(*REFRESH_LIST, wait=3)   # read the folder
    click(*FIRST_IMAGE, wait=5)        # the slide: asks which series
    away()
    shot("screenshot-series")


def sc_images():
    open_project()
    open_image()
    away()
    shot("screenshot-images-list")
    click(*LIST_GROUPS, wait=1.5)
    away()
    shot("screenshot-images-plate")
    click(*LIST_SETTINGS, wait=1.5)
    away()
    shot("screenshot-images-grouping")


def sc_image_note():
    open_project()
    open_image()
    hover(*IMAGE_ROW)
    click(370, 367, wait=1.5)      # the row's ⋯
    click(520, 440)
    type_text("bubble in the lower left")
    click(422, 502, wait=1.5)      # Leave out of the results
    click(534, 400, wait=1.5)      # green
    away()
    shot("screenshot-images-note-marker")


def sc_image_marker():
    """The Marker tool's values on a spot."""
    open_project()
    open_image()
    click(*ANNOTATE, wait=1.5)
    key("k")
    scroll(*IMAGE_CENTER, 8)
    click(679, 477, wait=1.5)      # a spot
    shot("screenshot-image-measure-points")


def sc_image_ortho():
    start_app("--project", str(ZSTACK_PROJECT))
    click(*FIRST_IMAGE, wait=5)        # the z-stack
    for _ in range(23):            # Z › up to plane 24 of 48
        click(773, 838, wait=0.15)
    sleep(2)
    click(828, 838, wait=3)        # Orthogonal views
    hover(1300, 880)
    shot("screenshot-image-ortho")
    click(800, 838, wait=25)       # 3D view; it
    drag_steps((700, 450), (16, -24))   # turns only once the volume is loaded - in software
    drag_steps((700, 450), (16, -24))   # rendering that takes a while
    hover(1300, 880)
    shot("screenshot-image-3d")


def sc_image_rgb():
    start_app("--project", str(RGB_PROJECT))
    click(*REFRESH_LIST, wait=3)   # read the folder
    click(*FIRST_IMAGE, wait=5)        # the H&E section
    away()
    shot("screenshot-image-rgb")
    click(*MODE_PIPELINES, wait=1.5)
    click(92, 112, wait=1)         # the Pipelines area's only row: Nuclei
    click(80, 165, wait=1.5)       # Color Filter opens on the line: its colour range editor
    away()
    shot("screenshot-color-filter-editor")


def sc_file_dialog():
    open_project()
    key("ctrl+o", wait=2)          # EVA › Open…
    click(566, 196, wait=1.5)      # "data" in the path
    click(328, 662, wait=1.5)      # Add this folder: a place of its own
    click(300, 220, wait=1.5)      # back to the place Project
    hover(320, 368)                # the new place shows its ×
    shot("screenshot-file-dialog", 0.5)
    key("Escape")


def sc_go_to_image():
    open_project()
    open_image()
    click(365, 20, wait=1.5)       # the image chip: Go to image
    type_text("C0")
    hover(1000, 600)
    shot("screenshot-go-to-image")


def sc_image_panel():
    open_project()
    open_image()
    click(1212, 145, wait=1.5)     # CY5 in the Image section
    click(1400, 235, wait=1.5)     # the histogram's ⌄: larger, with its values
    away()
    shot("screenshot-image-panel")
    click(60, 845, wait=1.5)       # Image info
    click(80, 702, wait=1.5)       # Note & marker
    away()
    shot("screenshot-image-meta")
    click(80, 533, wait=1)         # fold it again
    click(48, 760, wait=1.5)       # CY7 in Channels: its color and emission
    away()
    shot("screenshot-image-channel-color")


def sc_workspace():
    pipeline_cy5()
    shot("screenshot-workspace")


def sc_pipeline():
    pipeline_cy5()
    click(89, STEP_Y[4])           # Threshold opens on the line
    away()
    shot("screenshot-pipeline")
    click(STEP_EXPAND_X, STEP_Y[4], wait=1.5)
    away()
    shot("screenshot-step-settings")



def sc_pipeline_cursor():
    """The steps panel: the cursor after step 3, and the light line with
    + Add step here under the pointer between steps 5 and 6."""
    pipeline_cy5()
    click(200, STEP_Y[3] + 21)     # between Blur and Threshold: the cursor goes there
    hover(200, STEP_Y[5] + 21)     # between ConnectedComponents and Watershed
    shot("screenshot-pipeline-cursor", crop=(0, 50, 380, 820))


def sc_pick_pipeline():
    open_project()
    open_image()
    click(*MODE_PIPELINES, wait=1.5)
    away()
    shot("screenshot-pipeline-pick")


def sc_add_step():
    pipeline_cy5()
    click(*ADD_STEP, wait=1.5)
    click(520, 354, wait=1)        # Colocalization
    away()
    shot("screenshot-add-pipeline-step")


def sc_add_step_trackers():
    pipeline_cy5(with_preview=False)
    click(*ADD_STEP, wait=1.5)
    click(855, 181)                # Object chip off
    click(952, 181, wait=1.5)      # Measure chip off: Dataset's four trackers are left
    click(600, 346, wait=1)        # Track LAP
    hover(700, 600, wait=1.5)
    shot("screenshot-add-step-trackers")


def sc_step_menu():
    pipeline_cy5(with_preview=False)
    hover(200, STEP_Y[1])
    click(STEP_MENU_X, STEP_Y[1])
    shot("screenshot-step-menu")


def sc_eva_menu():
    pipeline_cy5()
    click(*EVA)
    shot("screenshot-eva-menu")
    hover(60, 380, wait=0.1)
    hover(*EVA_VIEW)
    shot("screenshot-eva-view")


def sc_colors():
    pipeline_cy5()
    shot("screenshot-colors-light")
    for scheme in ("dark", "dim"):
        set_colors(scheme)
        click(*IMAGE_CENTER)
        away()
        shot(f"screenshot-colors-{scheme}")
    set_colors("light")            # the scheme is a user setting: leave it light


def sc_palette():
    pipeline_cy5(with_preview=False)
    click(135, 838, wait=1.5)      # "Ctrl K" at the steps panel's foot
    type_text("min")
    away()
    shot("screenshot-command-palette")
    key("Escape")


def sc_tuning():
    pipeline_cy5()
    hover(200, STEP_Y[8])
    click(STEP_MENU_X, STEP_Y[8], wait=1.5)
    click(183, 622, wait=1.5)      # ⋯ › Pin settings to Tuning: all settings of ClassifyObjects
    away()
    shot("screenshot-tuning")


def sc_compare():
    pipeline_cy5()
    click(STEP_GUTTER_X, STEP_Y[4])          # breakpoint: stop
    preview()
    click(*COMPARE, wait=8)
    away()
    shot("screenshot-compare")


def sc_switcher():
    pipeline_cy5(with_preview=False)
    click(*PIPELINES_TITLE, wait=1.2)        # fold the Pipelines area to the pipeline shown
    away()
    shot("screenshot-pipeline-switcher")
    click(*PIPELINES_TITLE, wait=1.2)
    click(*NEW_PIPELINE, wait=1.5)
    away()
    shot("screenshot-add-pipeline-dialog")
    key("Escape", wait=1)          # Cancel - a pipeline is only made on Add
    hover(150, PICK_CY5[1])
    hover(PIPELINE_MENU_X, PICK_CY5[1])
    click(PIPELINE_MENU_X, PICK_CY5[1], wait=1.2)   # CY5's ⋯
    click(214, 227, wait=2)        # Focus on this pipeline (2nd item)
    away()
    shot("screenshot-pipeline-focus")


def sc_classes():
    pipeline_cy5(with_preview=False)
    click(1410, 325, wait=1.2)     # Classes ⋯
    shot("screenshot-classification")
    key("Escape")
    hover(1250, 424)
    hover(1386, 424)               # the ⋯ takes a click only once the pointer rests on it
    click(1386, 424, wait=1.2)     # cy5@spot's ⋯
    click(1298, 481, wait=1.5)     # Edit name, color, …
    away()
    shot("screenshot-class-settings")
    click(826, 580, wait=1)        # Results: Intermediate - not applied, Cancel follows
    away()
    shot("screenshot-class-results")
    key("Escape")


def sc_annotate():
    pipeline_cy5()
    click(*ANNOTATE)
    click(965, 73, wait=1.2)       # Paint as
    click(985, 247, wait=1.2)      # 05 tetraspeck@bead
    click(731, 73)                 # Brush (the bar re-lays out once a class is picked)
    path = [(600, 420), (620, 430), (650, 445), (680, 455), (710, 470), (740, 480), (770, 500),
            (790, 520), (800, 545), (795, 570), (775, 590), (745, 600), (715, 598), (690, 585),
            (670, 565), (655, 540), (640, 515), (625, 490), (612, 465), (604, 440)]
    drag(path, wait=2)
    hover(1000, 760)
    shot("screenshot-annotate-brush")


def sc_objects():
    open_project()
    open_image()
    preview()
    click(1250, 640, wait=1.5)     # 2nd object of the list
    click(1178, 726, wait=1.5)     # Details ›
    away()
    shot("screenshot-roi-list")
    key("Escape")
    click(1410, 554, wait=1.2)     # Objects ⋯
    shot("screenshot-objects-menu")
    click(1240, 710, wait=1.5)     # Show as a table
    click(915, 557)
    type_text("area > 40", wait=1.5)
    away()
    shot("screenshot-objects-table")


def sc_settings():
    open_project()
    open_image()
    click(*EVA)
    click(93, 322, wait=1.5)       # Project settings…
    hover(700, 899)
    shot("screenshot-project-settings")
    click(1230, 72)
    type_text("merge", wait=1.5)   # searched: Merge objects across tiles
    hover(700, 899)
    shot("screenshot-project-settings-cross-tile-merging")


def sc_dialogs():
    open_project()
    open_image()
    click(*EVA)
    click(80, 448, wait=1.5)       # AI training…
    hover(700, 899)
    shot("screenshot-ai-training")
    key("Escape")                  # Close
    click(*EVA)
    click(98, 285, wait=1.5)       # Save as template…
    hover(700, 899)
    shot("screenshot-save-as-template")


def sc_deep_learning():
    """Set up and train a SpotNet on the spot project: the tab ready to
    train, then training - progress, and the best epoch's spots as rings on
    the image (not on the serum aggregates)."""
    start_app("--project", str(SPOTS_PROJECT))
    click(200, 211, wait=4)        # spots_01 (the list has a marker row: its images start lower)
    click(*EVA)
    click(80, 448, wait=2)         # AI training…
    click(1368, 118, wait=2)       # Deep-Learning
    click(1070, 630, wait=1.5)     # LEARN FROM: Class (spots)
    click(1028, 690, wait=1.5)     # spot
    click(1254, 392, wait=1.5)     # IMAGES: Train in
    click(1166, 505, wait=1.5)     # training area
    click(994, 669, wait=1.5)      # With a reference channel
    click(1270, 588, wait=1.5)     # Reference
    click(1270, 648, wait=1.5)     # Serum
    hover(700, 899)
    shot("screenshot-ai-deep-learning")
    click(1180, 828)               # Save as
    type_text("spots")
    click(1376, 828)               # Train
    sleep(75)                      # ~30 epochs on 4 CPU cores
    hover(700, 899)
    shot("screenshot-ai-deep-learning-training")


def sc_modules():
    pipeline_cy5(with_preview=False)
    hover(200, STEP_Y[1])
    click(STEP_MENU_X, STEP_Y[1], wait=1.2)
    click(183, 555, wait=2)        # Create module
    click(670, 158)                # Name
    type_text("Spot detection")
    click(670, 226, wait=1.5)      # To
    click(640, 444, wait=1.5)      # #8 ClassifyObjects
    hover(700, 899)
    shot("screenshot-create-module")
    click(790, 376, wait=3)        # Create module
    hover(200, STEP_Y[1])
    click(STEP_MENU_X, STEP_Y[1], wait=1.5)
    click(170, 396, wait=2)        # Edit this module
    click(324, 294, wait=2)        # Settings
    click(985, 72, wait=1.5)       # Parameters
    hover(700, 899)
    shot("screenshot-module-settings")


def sc_measurements():
    """A copy of the project whose CY5 pipeline ends with two measure steps
    and an Exclude Image that leaves the image out - the demo project
    itself stays as it is (its step counts show in other shots)."""
    project = json.loads(PROJECT.read_text())
    steps = project["pipelines"][1]["steps"]
    extra = [{"type": "MEASURE_OBJECT_SHAPE", "id": "shape_01", "objects": {"GLOBAL": 2}},
             {"type": "MEASURE_IMAGE_INTENSITY", "id": "intensity_01", "channel": 1},
             {"type": "EXCLUDE_IMAGE", "excludeWhen": "ANY_RULE",
              "rules": [{"measurement": "intensity_01/mean", "comparison": "ABOVE", "value": 250.0}]}]
    steps += [{"id": len(steps) + i + 1, "enabled": True, "command": c} for i, c in enumerate(extra)]
    measure_project = DATA / "ev_plate_measure.evaproj"
    measure_project.write_text(json.dumps(project, indent=2))
    start_app("--project", str(measure_project))
    open_image()
    click(*MODE_PIPELINES, wait=1.5)
    click(*PICK_CY5, wait=1)
    preview()
    click(1175, 838, wait=1.5)     # open Measurements,
    click(1175, 72, wait=1)        # fold Image,
    click(1175, 114, wait=1)       # Classes
    click(1175, 156, wait=1.5)     # and Objects: room for it
    away()
    shot("screenshot-measurements-panel")


def sc_results_list():
    results("list")
    click(600, 227, wait=1)
    away()
    shot("screenshot-results-list")
    click(*ROWS_IMAGES, wait=3)
    click(312, 74, wait=1.5)       # Values & classes
    click(40, 288, wait=2)         # + Sum
    away()
    shot("screenshot-results-table-view-group-by-image")
    click(1416, 72, wait=1.5)      # ⋯ of the table
    click(1214, 108, wait=3)       # Classes as columns
    away()
    shot("screenshot-results-side-by-side")
    stop_app()
    results("list")
    click(768, 72, wait=4)         # A row per: Coloc pairs
    click(350, 210, wait=4)        # START FROM Coloc
    click(312, 74, wait=1.5)       # Classes
    click(40, 171, wait=4)         # without cy7@spot: it overlaps with nothing
    away()
    shot("screenshot-results-coloc-details-view")


def sc_results_plate():
    results("plate")
    click(750, 490, wait=2)        # well C4
    away()
    shot("screenshot-results-matrix-plate-view")
    click(*CARD_BUTTON, wait=0)    # Open well ›
    sleep(3)
    # The vanished button's tooltip stays (app quirk): hover the button now
    # there and leave it, that clears it.
    hover(*CARD_BUTTON, wait=1.2)
    hover(900, 760, wait=1)
    click(516, 470, wait=1.5)      # its first image
    click(1277, 600, wait=1.5)     # the card's empty part - drops a stale tooltip
    away()
    shot("screenshot-matrix-well-view")
    click(*CARD_BUTTON, wait=0)    # Open image ›
    sleep(3)
    hover(*CARD_BUTTON, wait=1.2)
    hover(900, 760, wait=1)
    click(760, 480, wait=1.5)      # the tile in the middle
    hover(900, 600, wait=0.2)
    away()
    shot("screenshot-results-heatmap")


def sc_results_charts():
    results("charts")
    shot("screenshot-results-histogram")
    click(*CHART["boxplot"], wait=4)
    away()
    shot("screenshot-results-boxplot")
    click(314, 74, wait=1.5)       # Look
    click(1376, 72, wait=2)        # Save chart…
    away()
    shot("screenshot-results-boxplot-save")
    key("Escape")
    click(82, 74, wait=1)          # Value
    click(*CHART["scatter"], wait=4)
    click(315, 124, wait=1.5)      # Y axis
    click(40, 290, wait=4)         # Perimeter [px]
    away()
    shot("screenshot-results-scatter")



def sc_results_script():
    """Charts › Script: the Box plot example on the area per class, then
    Save chart… with Script + data."""
    results("charts")
    click(*CHART["script"], wait=5)
    click(1350, 124, wait=1.5)     # Examples
    click(1247, 218, wait=6)       # Box plot
    away()
    shot("screenshot-results-script")
    click(1376, 72, wait=2)        # Save chart…
    click(1332, 153, wait=1.5)     # Script + data
    away()
    shot("screenshot-results-script-save")

def sc_results_split():
    results("list")
    click(*RESULTS_SPLIT, wait=5)
    click(300, 557, wait=4)        # a row whose object sits mid-image
    away()
    shot("screenshot-results-split-list")
    click(*RESULTS_VIEW["plate"], wait=5)
    click(*RESULTS_SPLIT, wait=5)  # every view keeps its own Full / Split
    click(440, 490, wait=4)        # a well in the middle
    away()
    shot("screenshot-results-split-plate")
    click(*RESULTS_FULL, wait=2)   # "split" is saved with the view: leave it off


def sc_results_on_image():
    results("list")
    click(600, 580, wait=1)        # a row whose object sits mid-image: "Show on image ↗" at its end
    click(1399, 580, wait=5)       # Show on image ↗
    away()
    shot("screenshot-results-on-image")


def sc_results_views():
    results("plate")
    click(*NEW_VIEW, wait=1.5)     # + : NEW VIEW
    click(760, 253, wait=3)        # A copy of the view shown (below List … Trees)
    sh("xdotool", "mousemove", "692", "20", "click", "--repeat", "2", "--delay", "80", "1")
    sleep(1)                       # double-click: rename it
    key("ctrl+a")
    type_text("Wells by count")
    key("Return", wait=1.5)
    click(815, 20, wait=1.5)       # + again, now after the renamed view
    hover(820, 300)
    shot("screenshot-results-views")


def sc_results_delete():
    open_project()
    click(*MODE_RESULTS, wait=2)
    right_click(700, 149, wait=1.5)  # the analysis in the "Analyses" list
    shot("screenshot-results-analyses-menu")
    click(785, 260, wait=1.5)      # Delete from disk…
    hover(1000, 760, wait=0.5)
    shot("screenshot-results-delete-analysis")
    click(788, 570, wait=1)        # Cancel - the analysis stays


def sc_results_tracks():
    start_app("--project", str(TRACKS_PROJECT))
    click(*REFRESH_LIST, wait=3)   # read the folder: the viewer needs the image list
    click(*FIRST_IMAGE, wait=4)
    click(*MODE_RESULTS, wait=2)
    click(595, 148, wait=5)        # the analysis "tracking"
    # The views follow the analysis' name, "tracking" is shorter: they shift.
    click(*SHORT_TRACKS, wait=4)
    # The track numbers differ from run to run: sort by speed, take the fastest.
    click(1012, 112, wait=2)       # the head of VCL
    click(600, 143, wait=4)        # the first row - a fast, straight mover
    away()
    shot("screenshot-results-tracks")
    click(1119, 828, wait=8)       # Show in image
    click(1314, 128, wait=1.5)     # Trail: Whole track
    away()
    shot("screenshot-results-tracks-split")
    click(*RESULTS_FULL, wait=2)
    click(*SHORT_CHARTS, wait=4)
    click(*CHART["over time"], wait=5)
    click(314, 74, wait=1.5)       # Look
    click(381, 223, wait=4)        # Individual tracks, faint
    away()
    shot("screenshot-results-over-time")


def neuron_results():
    """The neurons' analysis in Results (Trace Filaments, Filament Tree, Sholl)."""
    start_app("--project", str(NEURONS_PROJECT))
    click(*MODE_RESULTS, wait=2)
    click(595, 148, wait=5)        # the analysis "neurons"


def sc_image_ruler():
    start_app("--project", str(NEURONS_PROJECT))
    click(*FIRST_IMAGE, wait=6)        # A01_01: four neurons
    click(*ANNOTATE)
    click(566, 74)                 # Ruler (L)
    drag([(520, 267), (408, 222)])  # from the soma of the top-left neuron to a tip
    hover(760, 790)
    shot("screenshot-image-ruler")


def sc_results_trees():
    neuron_results()
    click(*SHORT_NEW_VIEW, wait=2) # + New view
    click(700, 216, wait=5)        # Trees
    hover(60, 240)
    click(60, 240, wait=4)         # the second neuron of the list
    hover(1300, 880)
    shot("screenshot-results-trees")


def sc_results_profile():
    neuron_results()
    click(*RESULTS_SPLIT, wait=8)  # List beside the image: select a skeleton
    click(210, 72, wait=2)         # Classes
    click(212, 106, wait=1.5)      # None (leaves Background ticked - it has no objects)
    click(173, 223, wait=2)        # map2@skeleton
    click(400, 600, wait=1.5)      # close the list
    click(100, 167, wait=5)        # a skeleton of A01_01
    click(*SHORT_CHARTS, wait=5)  # (the layout goes back to Full)
    click(*CHART["profile"], wait=4)   # sholl_01 - the class's band, the selected curve
    hover(1300, 880)
    shot("screenshot-results-profile")


def sc_results_paths():
    start_app("--project", str(TRACKS_PROJECT))
    click(*REFRESH_LIST, wait=3)   # read the folder: the viewer needs the image list
    click(*FIRST_IMAGE, wait=4)
    click(*MODE_RESULTS, wait=2)
    click(595, 148, wait=5)        # the analysis "tracking"
    click(*SHORT_NEW_VIEW, wait=2) # + New view
    click(700, 188, wait=6)        # Paths
    hover(1300, 880)
    shot("screenshot-results-paths")


def sc_run():
    open_project()
    open_image()
    click(*RUN, wait=1.5)
    hover(1000, 760)
    shot("screenshot-start-analysis")
    click(1247, 134)
    type_text("replicate_2", wait=0.2)
    click(1381, 260, wait=0.4)     # Run - the demo plate takes ~2 s
    away()                         # else the eye under the pointer shows its "Hide" tip
    shot("screenshot-analysis-running", 0)
    wait_for_run_button()
    shot("screenshot-analysis-finished", 2)


def pixel_luma(x, y):
    out = subprocess.run(["sh", "-c", f"import -window root -crop 1x1+{x}+{y} -depth 8 txt:- | tail -1"],
                         env=env, capture_output=True, text=True).stdout
    try:
        r, g, b = (int(v) for v in out.split("(")[1].split(")")[0].split(",")[:3])
    except (IndexError, ValueError):
        return 255
    return (r * 299 + g * 587 + b * 114) // 1000


def wait_for_run_button(timeout=120):
    """Until the analysis is done: the black Run button is back in the top bar
    (while it runs, the bar shows the light progress pill there)."""
    end = time.time() + timeout
    while time.time() < end:
        if pixel_luma(RUN[0] - 35, RUN[1]) < 80:
            return
        sleep(0.3)
    print("  (the analysis didn't finish in time)")


def sc_about_system():
    """EVA › About › System: the GPU row (on the virtual display: no GPU, AI on the CPU)."""
    open_project()
    click(*EVA)
    click(60, 569, wait=2)         # About
    click(703, 176, wait=6)        # System - the GPU check takes a moment
    away()
    shot("screenshot-about-system")


# The Exports mode (Ctrl+4): the list left, the export's entries in the
# middle, the selected entry's settings right.
EXPORTS_NEW = (270, 74)
EXPORT_NAME = (510, 78)
EXPORT_RUN_MENU = (780, 78)


def sc_exports():
    open_project()
    key("ctrl+4", wait=2)
    click(*EXPORTS_NEW, wait=1.5)  # a data export: images.csv
    click(*EXPORT_NAME)
    key("ctrl+a")
    type_text("Spot counts")
    key("Return")
    click(877, 151)                # Outputs: A row per Objects
    click(877, 427)                # and Plate heatmap
    click(816, 508, wait=1)        # Run after analysis
    click(*EXPORTS_NEW, wait=1.5)
    click(*EXPORT_NAME)
    key("ctrl+a")
    type_text("Overlays for the paper")
    key("Return")
    click(506, 234, wait=1.5)      # Add: Drawn images (selected)
    click(884, 480)                # CLASSES: untick cy7@spot,
    click(884, 552)                # coloc@cy5_fitc
    click(884, 576, wait=1)        # and tetraspeck@bead - cy5 and fitc stay
    click(1100, 760)               # off the name field: no caret
    away()
    shot("screenshot-exports-drawn-images")
    click(160, 121, wait=1.5)      # the first export
    click(530, 178, wait=1.5)      # its data entry: Outputs
    away()
    shot("screenshot-exports-list")
    click(1054, 74, wait=1.5)      # Columns
    away()
    shot("screenshot-exports-columns")
    click(*EXPORT_RUN_MENU, wait=1.5)
    click(494, 184, wait=1)        # tick the older analysis too: "Run on 2 analyses"
    away()
    shot("screenshot-exports-run-on")


def sc_exports_this_view():
    results("list")
    click(*EXPORT, wait=2)         # Export… : Export this view
    hover(1000, 899)
    shot("screenshot-exports-this-view")


# The two scripts of the docs' "Your first script" (scripting/first-script.md).
SCRIPT_PARAMS = """\
# Finds bright spots.
import evanalyzer as eva

blur = eva.param(5, name="Blur size")
method = eva.param_choice(
    "otsu", ["otsu", "li", "triangle"], name="Method")
min_size = eva.param(5, name="Smallest object")

eva.gaussian_blur(kernel_size=blur)
eva.threshold(thresholds=[
    {"method": method, "segmentation_class": 1},
])
eva.connected_components(min_size=min_size)
eva.extract_objects(class_mapping=[
    {"segmentation_class": 1, "object_class": 1},
])
"""
SCRIPT_LOOP = """\
# Sorts bright areas into classes, one per threshold.
import evanalyzer as eva

channel = eva.param_channel(0, name="Channel")
first = eva.param(400, name="First threshold")
distance = eva.param(400, name="Distance")
count = eva.param(3, name="Number of thresholds")

for i in range(count):
    number = i + 1
    eva.load_channel(channel=channel)
    eva.threshold(thresholds=[{
        "method": "manual",
        "min_threshold": first + i * distance,
        "segmentation_class": number,
    }])
    eva.connected_components(min_size=5)
    eva.extract_objects(class_mapping=[{
        "segmentation_class": number,
        "object_class": number,
    }])

print(f"{count} thresholds, the last one at {first + (count - 1) * distance}")
"""
SCRIPT_STEP = (120, 165)         # the only step of the only pipeline


def script_project(source):
    """A copy of the demo project with one pipeline of one Script step, the
    image open and only its channel (CY7) shown."""
    project = json.loads(PROJECT.read_text())
    project["pipelines"] = [{
        "id": 1, "name": "Spots", "description": "", "imageSource": {"channel": 0}, "enabled": True,
        "steps": [{"id": 1, "enabled": True, "command": {"type": "SCRIPT", "source": source}}]}]
    for image in project["images"]["list"].values():
        for number, channel in image["series"]["0"]["channels"].items():
            channel["visible"] = number == "0"
    path = DATA / "ev_plate_script.evaproj"
    path.write_text(json.dumps(project, indent=2))
    start_app("--project", str(path))
    open_image()
    click(*MODE_PIPELINES, wait=1.5)
    click(92, 112, wait=1)         # the pipeline Spots
    click(*SCRIPT_STEP, wait=1.5)  # its Script step opens on the line


def sc_script():
    """The Script step's card with three settings, and its code editor."""
    script_project(SCRIPT_PARAMS)
    preview()
    away()
    shot("screenshot-script-params")
    click(334, 370, wait=2)        # Edit
    away()
    shot("screenshot-script-editor")


def sc_script_debugger():
    """Paused in the second round of a loop, with the variables open."""
    script_project(SCRIPT_LOOP)
    click(334, 395, wait=2)        # Edit
    click(60, 279, wait=1)         # line 12, eva.threshold: a stop
    click(411, 835, wait=7)        # Preview: pauses in the first round
    click(35, 803, wait=6)         # Continue: the second one
    click(225, 803, wait=1.5)      # Variables
    click(*COMPARE, wait=6)        # the line's image beside the original
    away()
    shot("screenshot-script-debugger")


def sc_breakpoint():
    """Paused at a stop on Threshold, its mask compared with the original."""
    pipeline_cy5()
    key("o")                       # objects off: they'd cover the mask
    click(STEP_GUTTER_X, STEP_Y[4])
    preview()
    click(300, 808, wait=1.5)      # Breakpoint image
    click(274, 858, wait=1.5)      # Segmentation
    click(*COMPARE, wait=8)
    away()
    shot("screenshot-breakpoint")


def sc_sections():
    """A copy of the project whose CY5 pipeline has sections and notes."""
    project = json.loads(PROJECT.read_text())
    pipeline = project["pipelines"][1]
    ids = [s["id"] for s in pipeline["steps"]]
    pipeline["steps"][3]["note"] = "250 keeps the faint EVs of the dilution series."
    pipeline["sections"] = [
        {"title": "Even out the image", "note": "Removes the background, then smooths twice.", "steps": ids[:3]},
        {"title": "Find the spots", "note": "", "steps": ids[3:6]},
        {"title": "Make objects", "note": "", "steps": ids[6:]}]
    path = DATA / "ev_plate_sections.evaproj"
    path.write_text(json.dumps(project, indent=2))
    start_app("--project", str(path))
    open_image()
    click(*MODE_PIPELINES, wait=1.5)
    click(*PICK_CY5, wait=1)
    preview()
    click(58, 638, wait=1.5)       # fold the last section
    away()
    shot("screenshot-sections")


def sc_export_script():
    """An export whose script runs in the app, after a test run."""
    code = """\
import argparse
from pathlib import Path

import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

objects = pd.read_csv(Path(args.input) / "objects.csv")
summary = objects.groupby("image")["area_px"].agg(["count", "mean"])
summary.to_csv(Path(args.output) / "summary.csv")
print(summary)
"""
    project = json.loads(PROJECT.read_text())
    project["exports"] = [{"id": 1, "name": "Spot summary", "entries": [
        {"kind": "DATA", "outputs": ["OBJECTS"]},
        {"kind": "SCRIPT", "runner": "INTERNAL", "code": code}]}]
    path = DATA / "ev_plate_export.evaproj"
    path.write_text(json.dumps(project, indent=2))
    start_app("--project", str(path))
    key("ctrl+4", wait=2)
    click(150, 114, wait=1.5)      # the export
    click(500, 250, wait=1.5)      # its script
    click(1262, 361, wait=2)       # Edit
    key("ctrl+Return", wait=6)     # Test run
    away()
    shot("screenshot-export-script")


# -- AI assistant ---------------------------------------------------------------

EMPTY_PROJECT = (390, 572)       # the start page's "Empty project"
AI_PANEL = (259, 20)             # the sparkle in the top bar
AI_CHIP = (468, 826)             # the model chip under the prompt
AI_PROMPT = (530, 780)


def ollama_models():
    """The models of the Ollama at OLLAMA, None when there is none."""
    import urllib.request
    try:
        with urllib.request.urlopen(OLLAMA.rstrip("/") + "/models", timeout=3) as r:
            return [m["id"] for m in json.load(r).get("data", [])]
    except (OSError, ValueError):
        return None


def seed_ai_settings():
    """Two connections: Claude (no key) and "GPU server", the Ollama at
    OLLAMA with qwen3:8b and 32k, asked by Ask and Build."""
    folder = CACHE / "home" / ".evanalyzer"
    folder.mkdir(parents=True, exist_ok=True)
    gpu = {"connection": "gpu", "model": "qwen3:8b"}
    (folder / "settings.json").write_text(json.dumps({"llm": {
        "ask": gpu, "build": gpu,
        "connections": [
            {"id": "claude", "name": "Claude", "provider": "claude"},
            {"id": "gpu", "name": "GPU server", "provider": "openAiCompatible", "baseUrl": OLLAMA,
             "model": "qwen3:8b", "jsonMode": True, "timeoutSecs": 3600, "contextSize": 32768},
        ]}}, indent=2))


def sc_ai():
    """Settings › AI assistant and the AI panel, asking a real Ollama
    (EVA_OLLAMA, with qwen3:8b pulled). The answer is the model's own; the
    red context warning shows when the server reads less than the request -
    Ollama's default context below 24 GB of graphics memory."""
    models = ollama_models()
    if models is None or "qwen3:8b" not in models:
        print(f"  skipped: no Ollama with qwen3:8b at {OLLAMA} (ollama pull qwen3:8b)")
        return
    # The default connections, Add connection open on its presets.
    start_app()
    click(*EVA)
    click(70, 322, wait=1.5)       # Settings…
    click(1060, 638, wait=1.5)     # AI assistant
    scroll(1200, 500, -10)
    click(1065, 706)               # Add connection
    hover(1060, 714)               # on Ollama
    shot("screenshot-ai-add-connection")

    stop_app()
    fresh_home()
    seed_ai_settings()
    start_app()
    click(*EMPTY_PROJECT, wait=3)
    click(*MODE_PIPELINES, wait=1.5)
    click(*AI_PANEL, wait=1.5)
    click(*AI_CHIP, wait=2)
    shot("screenshot-ai-model-chip")
    key("Escape")
    click(*AI_PROMPT)
    type_text("How do I separate touching nuclei?")
    key("Return")
    sleep(100)                     # ~40 s on an 8 GB laptop GPU, once loaded
    scroll(530, 450, -10)          # down to the answer's end: the warning
    away()
    shot("screenshot-ai-context-warning")
    click(*AI_CHIP, wait=1.5)
    click(477, 785, wait=2)        # AI settings…
    click(1150, 580, wait=1.5)     # the GPU server's row
    scroll(1200, 500, -4)
    click(1360, 423, wait=2)       # Models
    hover(1100, 520)
    shot("screenshot-ai-connection")


SCENES = {
    "images": sc_images, "image-panel": sc_image_panel, "image-note": sc_image_note, "image-marker": sc_image_marker, "image-ortho": sc_image_ortho, "image-rgb": sc_image_rgb, "go-to-image": sc_go_to_image, "file-dialog": sc_file_dialog, "workspace": sc_workspace, "pipeline": sc_pipeline, "pipeline-cursor": sc_pipeline_cursor,
    "pick-pipeline": sc_pick_pipeline, "add-step": sc_add_step,
    "add-step-trackers": sc_add_step_trackers, "step-menu": sc_step_menu,
    "eva-menu": sc_eva_menu, "colors": sc_colors, "palette": sc_palette, "tuning": sc_tuning,
    "compare": sc_compare, "switcher": sc_switcher, "classes": sc_classes, "annotate": sc_annotate,
    "objects": sc_objects, "script": sc_script, "script-debugger": sc_script_debugger,
    "breakpoint": sc_breakpoint, "sections": sc_sections, "measurements": sc_measurements, "settings": sc_settings, "dialogs": sc_dialogs, "deep-learning": sc_deep_learning, "modules": sc_modules,
    "results-list": sc_results_list, "results-plate": sc_results_plate, "results-charts": sc_results_charts, "results-script": sc_results_script,
    "results-split": sc_results_split, "results-on-image": sc_results_on_image,
    "results-views": sc_results_views, "results-delete": sc_results_delete,
    "results-tracks": sc_results_tracks, "results-paths": sc_results_paths,
    "results-trees": sc_results_trees, "results-profile": sc_results_profile,
    "image-ruler": sc_image_ruler,
    "run": sc_run,                 # writes a second analysis: after the results scenes
    "exports": sc_exports,         # Run ▾ lists both analyses: after "run"
    "exports-this-view": sc_exports_this_view, "export-script": sc_export_script, "about-system": sc_about_system,
    "series": sc_series,
    "start-page": sc_start_page,
    "ai": sc_ai,                   # needs no demo data, but an Ollama (EVA_OLLAMA)
}


def fresh_home():
    """No settings, no recent projects: the app remembers panels, the open
    pipeline list, colors and more per user - a scene mustn't inherit them."""
    shutil.rmtree(CACHE / "home", ignore_errors=True)
    (CACHE / "home").mkdir(parents=True)


def prepare_data():
    """The synthetic plate, its project and one analysis (job "dilution_series")."""
    here = Path(__file__).parent
    if not list(DATA.glob("*.ome.tif")):
        subprocess.run([sys.executable, str(here / "make_plate.py"), str(DATA)], check=True)
    subprocess.run([sys.executable, str(here / "make_project.py"), str(DATA)], check=True)
    shutil.rmtree(DATA / "results", ignore_errors=True)
    analyze(PROJECT, "dilution_series")
    # An older project (without Measure Track Motion) is made again.
    if (not list(TRACKS.glob("*.ome.tif")) or not TRACKS_PROJECT.exists()
            or "MEASURE_TRACK_MOTION" not in TRACKS_PROJECT.read_text()):
        subprocess.run([sys.executable, str(here / "make_tracks.py"), str(TRACKS)], check=True)
    shutil.rmtree(TRACKS / "results", ignore_errors=True)
    analyze(TRACKS_PROJECT, "tracking", "--images", str(TRACKS))
    if not NEURONS_PROJECT.exists():
        subprocess.run([sys.executable, str(here / "make_neurons.py"), str(NEURONS)], check=True)
    shutil.rmtree(NEURONS / "results", ignore_errors=True)
    analyze(NEURONS_PROJECT, "neurons")
    if not RGB_PROJECT.exists():
        subprocess.run([sys.executable, str(here / "make_rgb.py"), str(RGB)], check=True)
    if not SPOTS_PROJECT.exists() or '"training"' not in SPOTS_PROJECT.read_text():
        subprocess.run([sys.executable, str(here / "make_spots.py"), str(SPOTS)], check=True)
    shutil.rmtree(SPOTS / "models", ignore_errors=True)
    if not ZSTACK_PROJECT.exists():
        subprocess.run([sys.executable, str(here / "make_zstack.py"), str(ZSTACK)], check=True)


def analyze(project, job, *extra):
    r = subprocess.run(app_command() + ["cli", "analyze", "--project", str(project), *extra,
                                        "--job-name", job, "--threads", "4"],
                       env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("cli analyze failed:\n" + r.stdout + r.stderr)


def stop_strays():
    """Closes EVAnalyzer windows left on the display by an aborted run - a
    second window on top of the first takes the clicks."""
    me = str(APP)
    for line in subprocess.run(["ps", "-eo", "pid=,args="], capture_output=True, text=True).stdout.splitlines():
        pid, _, args = line.strip().partition(" ")
        if me in args and "take.py" not in args and not args.startswith(("bash", "/bin/sh", "sh ")):
            try:
                os.kill(int(pid), 15)
            except (ProcessLookupError, PermissionError):
                pass
    time.sleep(1)


# Scenes that need none of the demo data: run alone, prepare_data is skipped.
NO_DATA = {"ai"}


def main():
    global _target, _steps
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("scenes", nargs="*", help="scenes to run (default: all)")
    p.add_argument("--list", action="store_true", help="list the scenes")
    p.add_argument("--check", action="store_true", help="write to .cache/screenshots/check, not the docs")
    p.add_argument("--steps", action="store_true", help="also an image after each step, in .cache/screenshots/steps")
    a = p.parse_args()
    if a.list:
        print("\n".join(SCENES))
        return
    unknown = [s for s in a.scenes if s not in SCENES]
    if unknown:
        sys.exit(f"unknown scene(s): {', '.join(unknown)} - see --list")
    if not APP.exists():
        sys.exit(f"no EVAnalyzer at {APP} - set EVA_APP")
    _target = CACHE / "check" if a.check else OUT
    _steps = a.steps
    CACHE.mkdir(parents=True, exist_ok=True)
    fresh_home()
    ensure_display()
    stop_strays()
    scenes = a.scenes or list(SCENES)
    if set(scenes) - NO_DATA:
        prepare_data()
    try:
        for name in scenes:
            print(name)
            stop_app()
            fresh_home()
            SCENES[name]()
    finally:
        stop_app()


if __name__ == "__main__":
    main()
