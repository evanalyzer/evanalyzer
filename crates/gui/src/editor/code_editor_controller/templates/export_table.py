import argparse
from pathlib import Path

import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

# The tables the export wrote before this script.
objects = pd.read_csv(Path(args.input) / "objects.csv")

# One row per image: how many objects, their mean area (any column of
# the table above works the same).
column = "area_px"
summary = objects.groupby("image")[column].agg(["count", "mean"])
summary.to_csv(Path(args.output) / "summary.csv")
print(summary)
