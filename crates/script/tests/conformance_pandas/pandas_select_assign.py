import pandas as pd


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        print(what, type(e).__name__)


df = pd.DataFrame(
    {"a": [1, 2, 3, 4], "b": [1.5, None, 2.5, 4.0], "c": ["x", "y", "x", None]},
    index=["r1", "r2", "r3", "r4"],
)
print(df.loc["r2":"r3"])
print(df.loc[:"r2", "a"])
print(df.loc[["r4", "r1"], ["c", "a"]])
print(df.loc[df["a"] > 2, "b"])
print(df.iloc[0])
print(df.iloc[[0, 2], 1])
print(df.iloc[:, 0:2])
print(df.iloc[::2])
print(df[1:3])
print(df["a"].iloc[1:3].tolist(), df["a"].iloc[-1], df["a"].loc["r2"], df["a"]["r3"])
print(df["a"].loc["r2":"r3"])
print(df["a"].loc[["r3", "r1"]])
print(df["a"][["r3", "r1"]])
print(df["a"][1:3])
df.loc["r1", "a"] = 10
df.loc[df["a"] == 2, "b"] = 9.5
df.loc["r3", "d"] = 7
df.iloc[1, 0] = 20
df.loc[["r3", "r4"], "a"] = [30, 40]
print(df)
df["e"] = pd.Series([1, 2], index=["r2", "r9"])
df["f"] = [True, False, True, False]
df["g"] = "same"
print(df)
df[["a", "b"]] = df[["b", "a"]].round(0)
print(df)
print("a" in df, "zz" in df, [c for c in df])
s = pd.Series([1, 2, 3], index=["x", "y", "z"], name="n")
s["y"] = 20
s[s > 10] = 5
print(s, "x" in s, 1 in s)
print(-s, +s, ~(s > 2), ~s)
print(len(s), s.size, s.shape, s.empty, s.name, s.dtype, s.is_unique)
print(list(s.items()), list(s.keys()))
attempt("label", lambda: s["nope"])
attempt("column", lambda: df["nope"])
attempt("columns", lambda: df[["a", "nope"]])
attempt("loc", lambda: df.loc["nope"])
attempt("iloc", lambda: df.iloc[17])
attempt("iloc list", lambda: df.iloc[[17]])
attempt("mask", lambda: df[[True, False]])
attempt("length", lambda: pd.DataFrame({"a": [1, 2], "b": [1]}))
attempt("scalars", lambda: pd.DataFrame({"a": 1}))
attempt("index length", lambda: pd.Series([1, 2], index=["a"]))
print(df.a.tolist(), df.size, df.empty, df.shape)
print(df.index, df.columns, pd.DataFrame({"a": [1]}).index)
print(df.index[0], df.index[-1], len(df.index), "r1" in df.index, df.index.tolist(), df.columns.name)
for name, col in df[["a", "g"]].items():
    print(name, col.tolist())
for i, row in df[["a", "g"]].iterrows():
    print(i, row["a"], row["g"])
