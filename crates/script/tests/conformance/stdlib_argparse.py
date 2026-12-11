import argparse
import sys
import warnings

parser = argparse.ArgumentParser(description="Lane statistics")
parser.add_argument("--input", required=True, help="the export folder")
parser.add_argument("--output", default="out")
parser.add_argument("--threshold", type=float, default=0.5)
parser.add_argument("--count", type=int, default="3")
parser.add_argument("--verbose", action="store_true")
parser.add_argument("--mode", choices=["mean", "median"], default="mean")
parser.add_argument("name")
args = parser.parse_args(["--input", "in", "--threshold=0.25", "lanes", "--verbose", "--mode", "median"])
print(args)
print(args.input, args.output, args.threshold, args.count, args.verbose, args.mode, args.name)
print(type(args.count).__name__, type(args.threshold).__name__)
print(sys.argv[0] != None)
warnings.warn("not shown on stdout")
print("done")
