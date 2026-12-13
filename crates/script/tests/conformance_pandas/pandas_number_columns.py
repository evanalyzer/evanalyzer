"""Arithmetic and comparisons of whole-number and float columns in every pairing."""
import pandas as pd

df = pd.DataFrame(
    {
        "i": [0, 1, -7, 3, 9007199254740993],
        "j": [0, 2, 2, -3, 9007199254740992],
        "f": [0.0, 1.0, float("nan"), -2.5, 9007199254740992.0],
        "g": [0.5, 1.0, 2.0, float("nan"), 1e308],
    }
)
for a in ["i", "j", "f", "g"]:
    for b in ["i", "j", "f", "g"]:
        x, y = df[a][:4], df[b][:4]
        for r in [x + y, x - y, x * y, x / y]:
            print(a, b, str(r.dtype), r.tolist())
        for r in [x == y, x != y, x < y, x <= y, x > y, x >= y]:
            print(a, b, str(r.dtype), r.tolist())

# Scalars on both sides.
for s in [2, 0, 0.5, float("nan")]:
    for a in ["i", "f"]:
        x = df[a][:4]
        print(s, a, (x + s).tolist(), (s - x).tolist(), (x * s).tolist(), (s / x).tolist())
        print(s, a, (x == s).tolist(), (x != s).tolist(), (x < s).tolist(), (s >= x).tolist())

# Whole numbers a float can't hold are compared as whole numbers.
print((df["i"] == df["j"]).tolist(), (df["i"] > df["j"]).tolist())
print((df["i"] + df["j"]).tolist(), (df["g"] * 10).tolist())
