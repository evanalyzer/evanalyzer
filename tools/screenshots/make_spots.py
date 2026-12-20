# Copyright 2026 Joachim Danmayr.
# Licensed under the PolyForm Noncommercial License 1.0.0.
"""Synthetic spot images, annotated for training a SpotNet, for the
Deep-Learning tab screenshots.

Six 2-channel images (16 bit, 512 x 512 px of 0.108 µm):

- **Spots** - ~140 diffraction-limited spots each, a fifth of them in touching
  pairs (3-4 px apart), plus bright look-alikes on serum aggregates;
- **Serum** - the aggregates alone, the reference channel that tells the
  look-alikes apart.

And a project of that folder, ready to train on:

- classes "spot" (1) and "training area" (2);
- images 1-5 marked **Training**, each with two training areas in which every
  real spot is marked with a one-pixel annotation (the look-alikes on the
  serum are not: they are learned as background); image 6 marked
  **Validation**, every real spot marked.

    python3 make_spots.py /data/ev_spots
"""
import json
import os
import sys
import uuid

import numpy as np
import tifffile

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
W = H = 512
N_IMAGES = 6
SIGMA = 1.3
yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
MAX_U16 = 65535.0


def blob_layer(pts, amps, sigma):
    img = np.zeros((H, W), np.float32)
    r = int(4 * sigma) + 1
    for (x, y), a in zip(pts, amps):
        x0, x1 = max(0, int(x) - r), min(W, int(x) + r + 1)
        y0, y1 = max(0, int(y) - r), min(H, int(y) + r + 1)
        dx, dy = xx[y0:y1, x0:x1] - x, yy[y0:y1, x0:x1] - y
        img[y0:y1, x0:x1] += a * np.exp(-(dx * dx + dy * dy) / (2 * sigma * sigma))
    return img


def object_id():
    """A UUIDv7-shaped id, as the app writes them."""
    b = bytearray(uuid.uuid4().bytes)
    b[6] = (b[6] & 0x0F) | 0x70
    return str(uuid.UUID(bytes=bytes(b)))


def mask_bits(n):
    """n set bits as the project stores a mask: bitvec's serde form
    (u64 words, least significant bit first)."""
    words = [(1 << 64) - 1] * (n // 64) + ([(1 << (n % 64)) - 1] if n % 64 else [])
    return {"order": "bitvec::order::Lsb0", "head": {"width": 64, "index": 0}, "bits": n, "data": words}


def annotation(cls, x0, y0, x1, y1):
    """A hand-drawn object filling the box (x1, y1 inclusive)."""
    xs, ys = np.arange(x0, x1 + 1), np.arange(y0, y1 + 1)
    gx, gy = np.meshgrid(xs, ys)
    n = int(gx.size)
    return {
        "id": object_id(), "segmentationClass": 0, "objectClass": [{"GLOBAL": cls}],
        "excludeFromTraining": False, "colocalizedWith": {}, "parents": {},
        "track": {"id": 0, "objectIds": [], "parentTrack": None},
        "area": n, "bbox": [int(x0), int(y0), int(x1), int(y1)], "maskData": mask_bits(n),
        "touchesEdge": bool(x0 == 0 or y0 == 0 or x1 == W - 1 or y1 == H - 1),
        "sumX": int(gx.sum()), "sumY": int(gy.sum()), "sumX2": int((gx * gx).sum()),
        "sumY2": int((gy * gy).sum()), "sumXy": int((gx * gy).sum()),
        "intensities": {}, "perimeter": float(2 * (x1 - x0 + 1) + 2 * (y1 - y0 + 1)),
        "zStack": 0, "cStack": 0, "tStack": 0,
    }


def inside(p, box):
    return box[0] <= p[0] <= box[2] and box[1] <= p[1] <= box[3]


images = {}
for i in range(N_IMAGES):
    rng = np.random.default_rng(100 + i)
    # Serum aggregates: soft blobs in the reference channel.
    aggregates = [(rng.uniform(60, W - 60), rng.uniform(60, H - 60), rng.uniform(18, 30)) for _ in range(4)]

    def on_serum(p):
        return any((p[0] - ax) ** 2 + (p[1] - ay) ** 2 < (ar * 1.3) ** 2 for ax, ay, ar in aggregates)

    # Real spots, a fifth of them with a touching partner.
    spots = []
    while len(spots) < 140:
        p = (rng.uniform(6, W - 6), rng.uniform(6, H - 6))
        if on_serum(p) or any((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2 < 36 for q in spots):
            continue
        spots.append(p)
        if rng.random() < 0.2:
            a = rng.uniform(0, np.pi)
            d = rng.uniform(3.0, 4.0)
            q = (p[0] + d * np.cos(a), p[1] + d * np.sin(a))
            if 6 < q[0] < W - 6 and 6 < q[1] < H - 6 and not on_serum(q):
                spots.append(q)
    amps = rng.uniform(500, 1600, len(spots))

    # Look-alikes: spot-sized bright dots on the aggregates.
    fakes = []
    for ax, ay, ar in aggregates:
        for _ in range(rng.integers(5, 9)):
            a, r = rng.uniform(0, 2 * np.pi), rng.uniform(0, ar)
            fakes.append((ax + r * np.cos(a), ay + r * np.sin(a)))

    serum = np.zeros((H, W), np.float32)
    for ax, ay, ar in aggregates:
        d2 = (xx - ax) ** 2 + (yy - ay) ** 2
        serum += 1400 * np.exp(-d2 / (2 * (ar * 0.7) ** 2))

    spot_ch = 300 + blob_layer(spots, amps, SIGMA) + blob_layer(fakes, rng.uniform(700, 1500, len(fakes)), SIGMA)
    spot_ch += 0.25 * serum                   # a little bleed-through of the serum
    ref_ch = 260 + serum
    chans = []
    for img in (spot_ch, ref_ch):
        img = rng.poisson(np.maximum(img, 0)).astype(np.float32) + rng.normal(0, 14, img.shape)
        chans.append(np.clip(img, 0, 65535).astype(np.uint16))
    name = f"spots_{i + 1:02d}.ome.tif"
    path = os.path.join(out, name)
    tifffile.imwrite(path, np.stack(chans), photometric="minisblack", metadata={
        "axes": "CYX", "PhysicalSizeX": 0.108, "PhysicalSizeXUnit": "µm",
        "PhysicalSizeY": 0.108, "PhysicalSizeYUnit": "µm",
        "Channel": {"Name": ["Spots", "Serum"], "EmissionWavelength": [670.0, 520.0]}})

    objects = []
    validation = i == N_IMAGES - 1
    if validation:
        marked = spots
    else:
        # Two training areas, one of them over an aggregate.
        ax, ay, _ = aggregates[0]
        a1 = [int(max(0, ax - 90)), int(max(0, ay - 90))]
        a1 += [min(W - 1, a1[0] + 179), min(H - 1, a1[1] + 179)]
        a2 = None
        for _ in range(50):
            x0, y0 = int(rng.uniform(0, W - 180)), int(rng.uniform(0, H - 180))
            box = [x0, y0, x0 + 179, y0 + 179]
            if box[0] > a1[2] or box[2] < a1[0] or box[1] > a1[3] or box[3] < a1[1]:
                a2 = box
                break
        areas = [a1] + ([a2] if a2 else [])
        objects += [annotation(2, *a) for a in areas]
        marked = [p for p in spots if any(inside(p, a) for a in areas)]
    objects += [annotation(1, int(p[0]), int(p[1]), int(p[0]), int(p[1])) for p in marked]

    channels = {
        "0": {"name": "Spots", "emissionWaveLength": 670.0, "visible": True,
              "histogram": {"min": 280 / MAX_U16, "max": 1500 / MAX_U16, "minLimit": 0.0, "maxLimit": 3000 / MAX_U16}},
        "1": {"name": "Serum", "emissionWaveLength": 520.0, "visible": False,
              "histogram": {"min": 240 / MAX_U16, "max": 1800 / MAX_U16, "minLimit": 0.0, "maxLimit": 3000 / MAX_U16}},
    }
    images[name] = {
        "relPath": name, "fileSize": os.path.getsize(path), "selectedSeries": 0,
        "review": {"training": "VALIDATION" if validation else "TRAINING"},
        "series": {"0": {"selectedChannel": None, "channels": channels, "imageWidth": W, "imageHeight": H,
                         "pixelSizes": {"x": 108.0, "y": 108.0, "z": 0.0}, "zStack": None, "tStack": None,
                         "objects": objects}},
    }
    print(path, len(spots), "spots,", len(marked), "marked,", len(fakes), "look-alikes")

project = {
    "schemaVersion": 4,
    "meta": {"name": "Spots", "shortDescription": "", "description": "",
             "authors": [{"fullName": "EVAnalyzer Team", "organization": "evanalyzer.org"}],
             "creationTime": "2026-11-30T00:00:00Z", "category": "", "tags": [], "appVersion": "0.1.0"},
    "classification": {"classes": [{"id": 0, "color": "#97978f", "name": "Background", "notes": ""},
                                   {"id": 1, "color": "#ff922b", "name": "spot", "notes": ""},
                                   {"id": 2, "color": "#51cf66", "name": "training area", "notes": ""}]},
    "plate": {"groupingMode": "AUTO", "groupingRegex": "", "plateSize": "AUTO", "wellLayout": "AUTO",
              "wellImageOrder": []},
    "tileMerge": {"enabled": True, "classesToNotMerge": [], "connectivity": "EIGHT_CONNECTED",
                  "maxFragmentsPerGroup": 10000},
    "images": {"root": out, "list": images,
               "settings": {"selectedSeries": None, "grayscale": False, "selectedChannel": None, "channels": {},
                            "pixelSizes": None, "zStack": None, "tStack": None}},
    "pipelines": [],
    "modules": [],
}
with open(os.path.join(out, "ev_spots.evaproj"), "w") as f:
    json.dump(project, f, indent=2)
print(os.path.join(out, "ev_spots.evaproj"))
