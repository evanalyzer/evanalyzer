from pathlib import Path

import pandas as pd


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        print(what, type(e).__name__)


df = pd.DataFrame(
    {
        "g": ["b", "a", "b", "a", None, "c"],
        "h": [1, 1, 2, 2, 1, 1],
        "v": [1.0, 2.5, None, 4.0, 5.0, None],
        "n": [3, 1, 2, 5, 4, 3],
        "ok": [True, False, True, True, False, True],
        "t": ["x", "y", "y", None, "x", "z"],
    }
)
g = df.groupby("g")
for how in ["sum", "mean", "median", "min", "max", "count", "std", "var", "nunique", "first", "last", "prod"]:
    print(how)
    print(g[["v", "n"]].agg(how))
print(g.size(), g["n"].size(), g.count(), g["ok"].sum(), g["ok"].mean())
print(g["t"].first(), g["t"].nunique(), g["t"].count())
print(g["n"].quantile(0.5), g["v"].quantile(0.25))
print(g["n"].agg(["min", "max", "mean"]))
print(g["n"].agg(lambda s: s.max() - s.min()))
print(g.agg({"v": "mean", "n": "sum"}))
print(g.agg(total=("n", "sum"), top=("v", "max")))
print(g["n"].agg(low="min", high="max"))
print(g["n"].transform("sum").tolist(), g["n"].transform(lambda s: s - s.mean()).tolist())
print(g.get_group("a"))
attempt("group", lambda: g.get_group("zz"))
attempt("aggregation", lambda: g["n"].agg("nope"))
attempt("text mean", lambda: g["t"].mean())
print(len(g))
for key, part in g:
    print(key, part["n"].tolist())
for key, part in df.groupby(["g", "h"]):
    print(key[0], int(key[1]), len(part))
for key, part in g["n"]:
    print(key, part.tolist())
print(df.groupby(["g", "h"])["n"].sum())
print(df.groupby(["g", "h"])["n"].sum().reset_index())
print(df.groupby(["g", "h"], as_index=False)["n"].mean())
print(df.groupby("g", as_index=False).size())
print(df.groupby("g", sort=False)["n"].sum())
print(df.groupby("g", dropna=False)["n"].sum())
print(df.groupby("g").n.sum())
print(g["n"].nunique())
print(df.pivot_table(index="g", columns="h", values="n"))
print(pd.pivot_table(df, index="g", columns="h", values="n", aggfunc="sum", fill_value=0))
print(df.pivot_table(index="g", values="n", aggfunc="count"))
print(df.pivot_table(index=["g", "h"], values="n", aggfunc="max"))
print(df.pivot_table(index="g", values=["n", "v"]))

df.to_csv("groups.csv", index=False)
print(pd.read_csv("groups.csv"))
print(pd.read_csv("groups.csv").dtypes)
print(pd.read_csv("groups.csv", usecols=["n", "g"]))
print(pd.read_csv("groups.csv", index_col="n"))
print(pd.read_csv("groups.csv", index_col=0))
print(pd.read_csv("groups.csv", nrows=2))
print(pd.read_csv("groups.csv", skiprows=[1, 2]))
df.to_csv("tab.csv", sep="\t", na_rep="NA", float_format="%.2f", columns=["v", "t"])
print(Path("tab.csv").read_text())
print(pd.read_csv("tab.csv", sep="\t"))
attempt("usecols", lambda: pd.read_csv("groups.csv", usecols=["nope"]))
attempt("missing file", lambda: pd.read_csv("nope.csv"))
Path("odd.csv").write_text('name,name,"a ""b""",\n"x, y",1,"two\nlines",True\n-inf,inf,,False\n\n')
print(pd.read_csv("odd.csv"))
print(pd.read_csv("odd.csv").columns.tolist())
Path("wide.csv").write_text("a,b\n1,2\n3,4,5\n")
try:
    pd.read_csv("wide.csv")
except ValueError:
    print("too wide")
Path("empty.csv").write_text("")
try:
    pd.read_csv("empty.csv")
except ValueError:
    print("empty")
print(pd.DataFrame({"q": ['say "hi"', "a,b", "two\nlines"]}).to_csv(index=False))
print(df.set_index(["g", "h"])[["n"]].to_csv())
