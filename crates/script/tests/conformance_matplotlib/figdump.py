# The figure model as text, in the format of the script crate's figdump test
# module (see README.md). Only for producing the .out files with matplotlib.
import matplotlib.colors as mcolors
from matplotlib.collections import LineCollection, PathCollection, PolyCollection
from matplotlib.container import BarContainer, ErrorbarContainer
from matplotlib.legend import _get_legend_handles_labels
from matplotlib.lines import Line2D
from matplotlib.patches import Polygon, Rectangle


def g(v):
    return "%.6g" % v


def lst(vs):
    return "[" + ", ".join(g(v) for v in vs) + "]"


def label(lab):
    return "None" if lab is None or lab.startswith("_") else repr(lab)


def hexc(c):
    return mcolors.to_hex(c)


def visible(locs, lim):
    a, b = sorted(lim)
    tol = abs(b - a) * 1e-10
    return [i for i, v in enumerate(locs) if a - tol <= v <= b + tol]


def ticks(axis, lim):
    locs = axis.get_majorticklocs()
    texts = [t.label1.get_text() for t in axis.get_major_ticks(len(locs))]
    return " ".join(f"{g(locs[i])}:{texts[i]!r}" for i in visible(locs, lim))


def dump(fig):
    fig.canvas.draw()
    w, h = fig.get_size_inches()
    print(f"figure {g(w)}x{g(h)} dpi={g(fig.dpi)} axes={len(fig.axes)}")
    if fig._suptitle is not None:
        print(f"suptitle {fig._suptitle.get_text()!r}")
    for i, ax in enumerate(fig.axes):
        print(f"axes {i}")
        p = ax.get_position()
        print(f"  pos {p.x0:.3f} {p.y0:.3f} {p.width:.3f} {p.height:.3f}")
        print(f"  title {ax.get_title()!r}")
        print(f"  xlabel {ax.get_xlabel()!r} ylabel {ax.get_ylabel()!r}")
        x0, x1 = ax.get_xlim()
        y0, y1 = ax.get_ylim()
        print(f"  xlim {g(x0)} {g(x1)} {ax.get_xscale()}")
        print(f"  ylim {g(y0)} {g(y1)} {ax.get_yscale()}")
        print(f"  xticks {ticks(ax.xaxis, (x0, x1))}")
        print(f"  yticks {ticks(ax.yaxis, (y0, y1))}")
        for ln in ax.lines:
            # A line drawn only as markers shows its marker edge colour.
            ls = ln.get_linestyle()
            color = ln.get_markeredgecolor() if ls == "None" else ln.get_color()
            marker = ln.get_marker() or "None"
            print(
                f"  line color={hexc(color)} ls={ls} marker={marker}"
                f" lw={g(ln.get_linewidth())} label={label(ln.get_label())}"
                f" x={lst(ln.get_xdata(orig=False))} y={lst(ln.get_ydata(orig=False))}"
            )
        for p in ax.patches:
            if isinstance(p, Rectangle):
                print(f"  rect color={hexc(p.get_facecolor())} x={g(p.get_x())} y={g(p.get_y())} w={g(p.get_width())} h={g(p.get_height())}")
            elif isinstance(p, Polygon):
                print(f"  polygon color={hexc(p.get_facecolor())} n={len(p.get_xy())}")
        for c in ax.collections:
            if isinstance(c, PathCollection):
                pts = ", ".join(f"({g(x)}, {g(y)})" for x, y in c.get_offsets())
                print(f"  scatter color={hexc(c.get_facecolor()[0])} label={label(c.get_label())} offsets=[{pts}]")
            elif isinstance(c, LineCollection):
                print(f"  segments color={hexc(c.get_color()[0])} n={len(c.get_segments())}")
            elif isinstance(c, PolyCollection):
                print(f"  fill color={hexc(c.get_facecolor()[0])} label={label(c.get_label())} n={len(c.get_paths()[0].vertices)}")
        for t in ax.texts:
            x, y = t.get_position()
            print(f"  text {t.get_text()!r} at {g(x)} {g(y)}")
        if ax.get_legend() is not None:
            handles, labels = _get_legend_handles_labels([ax])
            parts = []
            for hnd, lab in zip(handles, labels):
                if isinstance(hnd, ErrorbarContainer):
                    kind = "errorbar"
                elif isinstance(hnd, (BarContainer, Rectangle)):
                    kind = "patch"
                elif isinstance(hnd, PathCollection):
                    kind = "scatter"
                elif isinstance(hnd, Line2D):
                    kind = "line"
                else:
                    kind = "patch"
                parts.append(f"{lab!r}:{kind}")
            print(f"  legend {' '.join(parts)}")
