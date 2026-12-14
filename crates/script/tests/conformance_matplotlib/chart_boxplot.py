import figdump
import matplotlib.pyplot as plt
import pandas as pd

# Files of your own are read from the project folder: pd.read_csv("layout.csv")
df = pd.read_csv("chart.csv")
value = "area_px"

# One box per class; outliers as points only in a small table.
names = []
values = []
for name, rows in df.groupby("class"):
    names.append(str(name))
    values.append(rows[value].dropna())
fig, ax = plt.subplots()
ax.boxplot(values, tick_labels=names, showfliers=len(df) < 100000)
ax.set_ylabel(value)
if len(names) > 6:
    ax.tick_params(axis="x", rotation=90)
fig.tight_layout()
figdump.dump(fig)
plt.show()
