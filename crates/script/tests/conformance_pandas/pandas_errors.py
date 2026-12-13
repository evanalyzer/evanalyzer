# What pandas refuses, and how it says it.
import pandas as pd


def attempt(name, f):
    try:
        r = f()
        print(name, "->")
        print(r)
    except Exception as e:
        print(name, "!", type(e).__name__ + ":", e)


def refused(name, f):
    try:
        print(name, "->", f())
    except (ValueError, TypeError) as e:
        print(name, "refused", isinstance(e, ValueError))


df = pd.DataFrame({"a": [1, 2, 3], "b": [1.5, 2.5, None], "c": ["x", "y", "x"]})


def set_short():
    d = df.copy()
    d["n"] = [1, 2]


def set_two_columns():
    d = df.copy()
    d[["p", "q"]] = [1, 2]
    return d


def set_two_columns_per_row():
    d = df.copy()
    d[["p", "q"]] = [[1, "u"], [2, "v"], [3, "w"]]
    return d


def set_two_columns_wrong():
    d = df.copy()
    d[["p", "q"]] = [1, 2, 3]


def set_square():
    # As many rows as columns: still one value per column.
    d = pd.DataFrame({"a": [1, 2], "b": [3, 4]})
    d[["a", "b"]] = [10, 20]
    d.loc[d["a"] == 10, ["b", "a"]] = [5, 6]
    d.loc[0] = [7, 8]
    d.loc[:, ["a", "b"]] = [[1, 2], [3, 4]]
    d.loc[[0, 1], "a"] = [8, 9]
    return d


def set_rows():
    d = df.copy()
    d.loc[d["a"] > 1, "b"] = 0
    d.loc[d["a"] == 1, ["a", "b"]] = [7, 8.5]
    return d


attempt("no column", lambda: df["z"])
attempt("no columns", lambda: df[["a", "z"]])
attempt("no row", lambda: df.loc[9])
attempt("position", lambda: df.iloc[9])
attempt("lengths", lambda: pd.DataFrame({"a": [1, 2], "b": [1]}))
attempt("set short", set_short)
attempt("set two columns", set_two_columns)
attempt("set per row", set_two_columns_per_row)
attempt("set wrong", set_two_columns_wrong)
attempt("set square", set_square)
attempt("set rows", set_rows)
attempt("drop column", lambda: df.drop(columns=["z"]))
attempt("sort by", lambda: df.sort_values("z"))
attempt("group by", lambda: df.groupby("z"))
attempt("merge on", lambda: df.merge(df, on="z"))
refused("merge how", lambda: df.merge(pd.DataFrame({"z": [1]})))
refused("truth", lambda: bool(df["a"] > 1))
attempt("add text", lambda: df["c"] + 1)
attempt("text less", lambda: df["c"] < 1)
attempt("astype", lambda: df["c"].astype(int))
refused("astype nan", lambda: df["b"].astype(int))
attempt("to_numeric", lambda: pd.to_numeric(df["c"]))
attempt("to_numeric coerce", lambda: pd.to_numeric(pd.Series(["1", "x", "2.5"]), errors="coerce"))
attempt("empty idxmax", lambda: pd.Series([], dtype=float).idxmax())
attempt("sum texts", lambda: df["c"].sum())
attempt("max texts", lambda: df["c"].max())
attempt("abs", lambda: pd.Series([-1.5, 2]).abs())
attempt("cumsum", lambda: df["b"].cumsum())
attempt("diff", lambda: df["a"].diff())
attempt("shift", lambda: df["c"].shift(1))
attempt("divide by zero", lambda: pd.Series([1, 0, -1]) / 0)
attempt("floor divide", lambda: pd.Series([5, -5]) // 2)
attempt("modulo", lambda: pd.Series([5, -5]) % 3)
attempt("power", lambda: pd.Series([2, 3]) ** 2)
attempt("and", lambda: (df["a"] > 1) & (df["c"] == "x"))
attempt("not", lambda: ~(df["a"] > 1))
attempt("negative", lambda: -df["b"])
attempt("int plus float", lambda: df["a"] + df["b"])
attempt("other index", lambda: pd.Series([1, 2], index=["x", "y"]) + pd.Series([10, 20], index=["y", "z"]))
attempt("mixed column", lambda: pd.Series([1, "a", None]))
attempt("booleans", lambda: pd.Series([True, False]).sum())
refused("concat wrong", lambda: pd.concat([1, 2]))
attempt("concat none", lambda: pd.concat([]))
attempt("merge series", lambda: pd.DataFrame({"k": [1, 2]}).merge(pd.Series([2, 3], name="k")))
attempt("from rows", lambda: pd.DataFrame([[1, "a"], [2, "b"]], columns=["n", "t"]))
attempt("from rows wrong", lambda: pd.DataFrame([[1, "a"], [2, "b"]], columns=["n"]))
attempt("from dicts", lambda: pd.DataFrame([{"a": 1}, {"b": 2.5, "a": 3}]))
attempt("assign", lambda: df.assign(d=lambda t: t["a"] * 2, e=1))
attempt("rename function", lambda: df.rename(columns={"a": "A"}).columns.tolist())
