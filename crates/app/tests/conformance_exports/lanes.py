# Lanes of a blot: numbered left to right by their centroid, each lane's
# intensity relative to lane 1 (the reference) of the same image.
import argparse
from pathlib import Path

import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

objects = pd.read_csv(Path(args.input) / "objects.csv")
lanes = objects[objects["class"] == "Lane"].sort_values(["image", "centroid_x_px"])

rows = []
for image, group in lanes.groupby("image"):
    reference = group["intensity_sum"].iloc[0]
    for lane, (_, row) in enumerate(group.iterrows(), start=1):
        relative = row["intensity_sum"] / reference if reference > 0 else float("nan")
        rows.append(
            {
                "image": image,
                "lane": lane,
                "centroid_x_px": row["centroid_x_px"],
                "intensity_sum": row["intensity_sum"],
                "relative": round(relative, 4),
            }
        )

table = pd.DataFrame(rows)
table.to_csv(Path(args.output) / "lanes.csv", index=False)

summary = table.groupby("image")["relative"].agg(["count", "mean", "max"])
print(summary.round(3))
empty = table[table["intensity_sum"] == 0]
print(f"empty lanes: {len(empty)}")
for _, row in empty.iterrows():
    print(f"  {row['image']} lane {row['lane']}")
