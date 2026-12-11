# matplotlib conformance

Scripts for the matplotlib subset of internal scripts. Plots are compared by
their figure model, not by pixels: `figdump.dump(fig)` prints per axes the
title, labels, limits, scales, the visible ticks with their labels, the lines,
patches, collections, texts and the legend.

Internally `figdump` is a test module of the script crate; here
`figdump.py` prints the same from a real matplotlib figure. The `.out` next to
each script is what CPython with **matplotlib 3.10** prints for it (`-B -s -E`,
not `-I`, so the script folder stays on the path and `figdump.py` is found):

    MPLBACKEND=agg python3 -B -s -E mpl_basic.py > mpl_basic.out

The test `matplotlib_conformance_scripts_dump_what_matplotlib_draws` runs
every script and compares the text exactly where an `.out` exists, except
the `pos` lines (axes position as figure fractions): they may differ by 0.01,
because matplotlib measures text in hinted whole pixels and the script crate
in unhinted points. A script without an `.out` is only run.
