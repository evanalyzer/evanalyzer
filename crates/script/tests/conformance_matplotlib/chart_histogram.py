import figdump
import matplotlib.pyplot as plt
import pandas as pd

# Files of your own are read from the project folder: pd.read_csv("layout.csv")
df = pd.read_csv("chart.csv")
value = "area_px"

# One histogram per class, all over the same range.
limits = (df[value].min(), df[value].max())
fig, ax = plt.subplots()
for name, rows in df.groupby("class"):
    ax.hist(rows[value].dropna(), bins=50, range=limits, alpha=0.6, label=str(name))
ax.set_xlabel(value)
ax.set_ylabel("Count")
ax.legend()
fig.tight_layout()
figdump.dump(fig)
plt.show()
