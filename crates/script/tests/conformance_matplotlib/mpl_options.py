import matplotlib.pyplot as plt
import pandas as pd
import figdump


def attempt(what, f):
    try:
        f()
        print(what, "ok")
    except Exception as e:
        print(what, type(e).__name__)


# plot: every way to name data, colours, styles and markers
df = pd.DataFrame({"x": [1, 2, 3], "y": [4.0, None, 6.0]})
fig, ax = plt.subplots()
ax.plot(df["x"], df["y"], label="series")
ax.plot(df["y"])
ax.plot([3, 1, 2], "r^--", lw=0.5)
ax.plot([1, 2], [1, 2], "C3s", [1, 2], [2, 1], "k:")
ax.plot([1, 2], [0, 0], "-.", color=(0.5, 0.25, 0.75), marker="D", ms=8, mfc="white", mec="b", mew=2, alpha=0.5)
ax.plot([1, 2], [1, 1], color="0.5", linestyle="dashed", marker="*")
ax.plot([1, 2], [1, 3], color="#1a2b3c80", linestyle="None", marker="x")
ax.plot([1, 2], [1, 3], color="#abc", zorder=3)
ax.plot((1, 2), (2, 2), c="skyblue")
figdump.dump(fig)
attempt("no data", lambda: ax.plot())
attempt("lengths", lambda: ax.plot([1, 2], [1]))
attempt("format", lambda: ax.plot([1, 2], "zz"))
attempt("colour", lambda: ax.plot([1, 2], color="nocolour"))
attempt("marker", lambda: ax.plot([1, 2], marker="nomarker"))
attempt("line style", lambda: ax.plot([1, 2], ls="wavy"))

# scatter
fig, ax = plt.subplots()
ax.scatter([1, 2, 3], [1, 2, 3], c=["r", "g", "b"], s=5, edgecolors="k", linewidths=0.5)
ax.scatter([1, 2], [3, 2], c="tab:pink", marker="s", alpha=0.3, label="one colour")
ax.scatter(2, 2, marker="+")
ax.legend(fontsize="small", frameon=False)
figdump.dump(fig)
attempt("scatter sizes", lambda: ax.scatter([1, 2], [1]))
attempt("scatter colours", lambda: ax.scatter([1, 2], [1, 2], c=["r", "g", "b"]))

# bars
fig, axs = plt.subplots(1, 3, figsize=(9, 3))
axs[0].bar([1, 2, 3], [1, 2, 3], width=0.5, bottom=[1, 1, 1], color=["r", "g", "b"], edgecolor="k", linewidth=2)
axs[0].bar([4], [2], align="edge", width=-0.4, yerr=1, label="edge")
axs[1].bar([1, 2], [3, 4], tick_label=["one", "two"], xerr=0.1, yerr=[[0.5, 1], [1, 0.5]], ecolor="gray")
axs[2].barh(["a", "b"], [2, 3], height=0.4, left=1, xerr=[0.5, 0.25], capsize=3, alpha=0.5)
figdump.dump(fig)
attempt("bar align", lambda: axs[0].bar([1], [1], align="middle"))
attempt("negative error", lambda: axs[0].bar([1], [1], yerr=[-1]))
attempt("bar labels", lambda: axs[0].bar([1, 2, 3], [1, 2, 3], tick_label=["a", "b"]))

# histograms
values = [1.2, 2.3, 2.1, 3.3, 3.1, 3.7, 4.2, 2.8, 2.9, 3.0, 3.4, 1.9]
fig, axs = plt.subplots(2, 3)
counts, edges, _ = axs[0, 0].hist(values, bins=4, density=True, color="tab:olive", edgecolor="w")
print([round(float(c), 6) for c in counts], [round(float(e), 6) for e in edges])
axs[0, 1].hist(values, bins=[1, 2, 4, 5], rwidth=0.8)
axs[0, 2].hist(values, range=(2, 4), bins=5)
axs[1, 0].hist(df["y"], bins=3)
axs[1, 2].hist([5, 5, 5])
figdump.dump(fig)
attempt("no bins", lambda: axs[0, 0].hist(values, bins=0))
attempt("bins order", lambda: axs[0, 0].hist(values, bins=[3, 2, 1]))
attempt("hist type", lambda: axs[0, 0].hist(values, histtype="round"))

# boxes
fig, axs = plt.subplots(1, 3)
axs[0].boxplot([1, 2, 3, 4, 20])
axs[1].boxplot([[1, 2, 3], [2, 3, 9, 1]], positions=[1, 3], widths=0.5, showfliers=False)
axs[2].boxplot([[1, 2, 3], [4, 5, 6]], whis=0.5)
figdump.dump(fig)

# error bars, areas, lines and texts
fig, ax = plt.subplots()
ax.errorbar([1, 2, 3], [1, 2, 3], xerr=0.1, yerr=[[0.1, 0.2, 0.3], [0.3, 0.2, 0.1]], color="g", ecolor="r", capsize=5, capthick=1)
ax.errorbar([1, 2], [3, 3], yerr=1, fmt="none", label="bars only")
ax.errorbar([1, 2], [2, 2], fmt="^")
ax.fill_between([1, 2, 3], [1, 2, 3], color="tab:cyan", label="area")
ax.fill_between([1, 2, 3], [1, 2, 3], 1.5, alpha=0.25)
ax.axhline(y=2, xmin=0.25, xmax=0.75, color="r", linestyle="--", label="h")
ax.axvline(1.5, ymin=0.5, lw=3)
ax.axhline(1)
ax.text(1, 1, "left\ntop", ha="left", va="top", fontsize="large", color="b", rotation=45)
ax.text(0.5, 0.5, "centre", ha="center", va="center", transform=ax.transAxes, fontsize=8)
ax.text(2, 2, "base", horizontalalignment="right", verticalalignment="baseline")
ax.legend(loc=3)
figdump.dump(fig)
attempt("error lengths", lambda: ax.errorbar([1, 2], [1]))
attempt("align", lambda: ax.text(1, 1, "t", ha="middle"))
attempt("valign", lambda: ax.text(1, 1, "t", va="middle"))
attempt("legend place", lambda: ax.legend(loc="somewhere"))
