# New names for a table's columns.
import pandas as pd


def attempt(name, columns):
    d = df.copy()
    try:
        d.columns = columns
        print(name, list(d.columns), d.shape)
    except (ValueError, TypeError) as e:
        print(name, "!", type(e).__name__ + ":", e)


df = pd.DataFrame({"image": ["a", "b"], "mean_ch0.dapi": [1.5, 2.5], "mean_ch1.488": [3, 4]})
before = df.copy()
df.columns = [c.split(".")[0] for c in df.columns]
print(df)
print(df["mean_ch0"].mean(), df["mean_ch1"].tolist(), "mean_ch0.dapi" in df)
print(list(before.columns))
attempt("tuple", ("x", "y", "z"))
attempt("index", before.columns)
attempt("series", pd.Series(["p", "q", "r"]))
attempt("numbers", [0, 1, 2])
attempt("short", ["x", "y"])
attempt("long", ["x", "y", "z", "w"])
attempt("text", "xyz")
both = pd.concat([df, df], ignore_index=True)
print(both)
