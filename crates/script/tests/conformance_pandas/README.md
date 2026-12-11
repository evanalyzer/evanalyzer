# pandas conformance

Scripts for the pandas subset of internal scripts. The `.out` next to
each script is what CPython with **pandas 2.2** prints for it:

    python3 -I pandas_frames.py > pandas_frames.out

The test `pandas_conformance_scripts_print_what_pandas_prints` runs every
script that has an `.out` and compares the text exactly; a script without
one is listed as not yet checked.
