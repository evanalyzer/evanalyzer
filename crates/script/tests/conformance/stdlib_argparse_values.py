# Command lines argparse reads.
import argparse


def parse(args, fill):
    p = argparse.ArgumentParser(prog="tool", description="A tool")
    fill(p)
    r = p.parse_args(args)
    print(args, "->", r)


def several(p):
    p.add_argument("path")
    p.add_argument("--n", type=int, default=3)
    p.add_argument("--scale", "-s", type=float, default=1.0)
    p.add_argument("--mode", choices=["a", "b"], default="a")
    p.add_argument("--quiet", action="store_true")
    p.add_argument("--no-plot", dest="plot", action="store_false")
    p.add_argument("--out-dir", default=None)


parse(["x.csv"], several)
parse(["x.csv", "--n", "5", "-s", "2.5"], several)
parse(["--n=7", "x.csv", "--mode", "b", "--quiet", "--no-plot"], several)
parse(["x.csv", "--out-dir", "results"], several)
parse(["--n", "1"], lambda p: p.add_argument("--n", required=True, type=int))
parse(["3"], lambda p: p.add_argument("n", type=lambda t: int(t) * 2))
