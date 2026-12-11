import argparse
from pathlib import Path

import matplotlib.pyplot as plt
import pandas as pd

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()

objects = pd.read_csv(Path(args.input) / "objects.csv")

# A histogram of the objects' areas, as PNG.
column = "area_px"
fig, ax = plt.subplots()
ax.hist(objects[column], bins=30)
ax.set_xlabel(column)
ax.set_ylabel("Objects")
fig.savefig(Path(args.output) / "areas.png")
