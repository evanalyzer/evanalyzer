import argparse
from pathlib import Path

import matplotlib.pyplot as plt

# Run by the export: the table is the file the data export before this
# script writes (with the export's prefix in front, if it has one), the
# figures go into this script's output folder.
parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--output", required=True)
args = parser.parse_args()
# How many figures are saved so far.
saved = [0]


def save_figures():
    # Instead of plt.show(): the figure as chart.png, chart_2.png, ...
    saved[0] += 1
    name = "chart.png" if saved[0] == 1 else f"chart_{saved[0]}.png"
    plt.gcf().savefig(Path(args.output) / name, dpi=300)
    plt.close()


