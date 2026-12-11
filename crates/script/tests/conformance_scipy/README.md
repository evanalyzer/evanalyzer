# scipy.stats conformance

Scripts for the `scipy.stats` subset of internal scripts. The `.out` next
to each script is what CPython with **SciPy 1.18** (and pandas 2.2) prints
for it:

    python3 -I scipy_ttests.py > scipy_ttests.out

The test `scipy_conformance_scripts_print_what_scipy_prints` runs every
script that has an `.out` and compares the text exactly; a script without
one is listed as not yet checked. The scripts print with 10 significant
digits, so the comparison has that tolerance.
