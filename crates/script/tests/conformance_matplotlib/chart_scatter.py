import figdump
import matplotlib.pyplot as plt
import pandas as pd

# Files of your own are read from the project folder: pd.read_csv("layout.csv")
df = pd.read_csv("chart.csv")
x = "area_px"
y = "circularity"

# At most 5000 points per class: more only hide each other.
fig, ax = plt.subplots()
for name, rows in df.groupby("class"):
    step = len(rows) // 5000 + 1
    rows = rows.iloc[::step]
    ax.scatter(rows[x], rows[y], s=8, alpha=0.5, label=str(name))
ax.set_xlabel(x)
ax.set_ylabel(y)
ax.legend()
fig.tight_layout()
figdump.dump(fig)
plt.show()
