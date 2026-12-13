import matplotlib
import matplotlib.pyplot as plt
import figdump


def attempt(what, f):
    try:
        f()
        print(what, "ok")
    except Exception as e:
        print(what, type(e).__name__)


# the array of axes
fig, axs = plt.subplots(2, 3)
print(axs.shape, axs.size, len(axs), len(axs[0]), axs[0].shape, len(axs.flat), axs.flatten().shape, axs.ravel().size)
print(len(axs.tolist()), len(axs[0].tolist()))
for i, ax in enumerate(axs.flat):
    ax.plot([0, i])
for row in axs:
    for ax in row:
        ax.set(xlabel="x", ylabel="y", title="t", xlim=(0, 1), ylim=(0, 5))
print(len(fig.axes), len(axs[0, 0].figure.axes), fig.dpi)
print(axs[0, 0].get_title(), axs[0, 0].get_xlabel(), axs[0, 0].get_ylabel(), [float(v) for v in axs[0, 0].get_xlim() + axs[0, 0].get_ylim()])
attempt("index", lambda: axs[5, 0])
figdump.dump(fig)
fig, axs = plt.subplots(1, 2, squeeze=False, sharex="all", sharey="row")
print(axs.shape)
axs[0, 0].plot([0, 1], [0, 1])
axs[0, 1].plot([0, 5], [0, 7])
figdump.dump(fig)
fig, axs = plt.subplots(2, 2, sharex="col", sharey=False)
axs[0, 0].plot([0, 10])
axs[1, 0].plot([0, 1, 2, 3])
figdump.dump(fig)

# limits, scales, ticks and grids
fig, axs = plt.subplots(2, 2)
a, b, c, d = axs.flat
a.plot([1, 2, 3])
a.set_xlim(2, 0)
a.set_ylim(bottom=-1)
a.set_ylim(top=10)
a.invert_xaxis()
a.grid(True, axis="y")
b.plot([1, 10, 100])
b.set_yscale("log")
b.set_xlim((0, 3))
b.set_xticks([0, 1, 2, 3])
b.set_xticklabels(["a", "b", "c", "d"], rotation=30, fontsize=8)
b.set_yticks([1, 10], ["one", "ten"])
c.plot([1, 2], [5, 5])
c.tick_params(axis="x", labelsize=6, labelrotation=90)
c.tick_params(labelsize="small")
c.invert_yaxis()
c.axis("off")
c.axis("on")
d.set_axis_off()
d.set_axis_on()
d.set_yscale("linear")
d.plot([1e6, 2e6], [1e-9, 3e-9])
figdump.dump(fig)
attempt("limits", lambda: a.set_xlim((1, 2, 3)))
attempt("tick labels", lambda: a.set_xticks([1, 2], ["only one"]))
attempt("grid axis", lambda: a.grid(True, axis="z"))

# figures made by hand
fig = plt.figure(num=7, figsize=(5, 4), dpi=80)
first = fig.add_subplot(2, 1, 1)
second = fig.add_subplot(212)
inset = fig.add_axes([0.6, 0.6, 0.2, 0.2])
first.plot([1, 2])
second.bar(["p", "q"], [1, 2])
inset.plot([2, 1])
fig.suptitle("by hand", fontsize=20)
fig.subplots_adjust(left=0.2, bottom=0.2, right=0.8, top=0.8, wspace=0.1, hspace=0.5)
fig.set_size_inches(6, 3)
print(fig.number)
figdump.dump(fig)
fig.set_size_inches((4, 4))
attempt("subplot", lambda: fig.add_subplot(2, 2, 5))

# the pyplot functions
plt.close("all")
plt.figure()
plt.subplot(1, 2, 1)
plt.plot([1, 2, 3], label="a")
plt.title("left")
plt.xlabel("x")
plt.ylabel("y")
plt.xlim(0, 4)
plt.ylim(0, 5)
plt.legend()
plt.grid()
plt.subplot(122)
plt.hist([1, 2, 2, 3], bins=3)
plt.xticks([1, 2, 3], ["i", "ii", "iii"])
plt.axhline(1)
plt.axvline(2)
plt.text(1, 1, "t")
plt.suptitle("both")
plt.tight_layout()
figdump.dump(plt.gcf())
print(plt.gca().get_title(), len(plt.gcf().axes))
plt.close()

# defaults
rc = matplotlib.rcParams
print(rc["figure.figsize"], rc["font.size"], rc["axes.grid"], rc["axes.titlesize"], rc["legend.fontsize"], "font.size" in rc, "nope" in rc)
print(rc.get("lines.markersize"), rc.get("nope", 3), rc["savefig.dpi"], rc["axes.spines.top"])
rc.update({"font.size": 12, "axes.grid": True})
plt.rcParams["figure.figsize"] = [3, 2]
plt.rcParams["figure.dpi"] = 50
plt.rcParams["lines.linewidth"] = 4
plt.rcParams["lines.markersize"] = 10
plt.rcParams["axes.titlesize"] = "small"
plt.rcParams["axes.labelsize"] = 9
plt.rcParams["xtick.labelsize"] = 7
plt.rcParams["ytick.labelsize"] = "x-large"
plt.rcParams["legend.fontsize"] = 5
plt.rcParams["axes.spines.right"] = False
plt.rcParams["font.family"] = "DejaVu Sans"
plt.rcParams["savefig.dpi"] = 200
print(rc["ytick.labelsize"], rc["xtick.labelsize"], rc["axes.titlesize"], rc["savefig.dpi"])
fig, ax = plt.subplots()
ax.plot([1, 2], marker="o")
figdump.dump(fig)
attempt("unknown", lambda: rc["nope"])
attempt("size", lambda: rc.update({"figure.figsize": (1, 2, 3)}))
attempt("number", lambda: rc.update({"font.size": "big"}))
attempt("name", lambda: rc.update({"axes.titlesize": "enormous"}))
