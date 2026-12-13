import pandas as pd


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        print(what, type(e).__name__)


df = pd.DataFrame(
    {
        "g": ["a", "b", "a", "b", "a", "a"],
        "h": [1, 1, 2, 2, 1, 1],
        "v": [1.0, 2.0, None, 4.0, 5.0, 1.0],
        "n": [3, 1, 2, 5, 4, 3],
    }
)
print(df.reset_index())
print(df.set_index("g"))
print(df.set_index("g").reset_index())
print(df.set_index("g").sort_index())
print(df.set_index("n").sort_index(ascending=False))
print(df.set_index(["g", "h"]))
print(df.sort_values("n").reset_index(drop=True))
print(df.sort_values(by="v", ascending=False, na_position="first"))
print(df.sort_values("n", ignore_index=True))
print(df.drop_duplicates())
print(df.drop_duplicates(subset="g"))
print(df.drop_duplicates(subset=["g", "h"], keep="last"))
print(df.drop_duplicates("h", ignore_index=True))
print(df.drop([0, 2]))
print(df.drop("h", axis=1))
print(df.drop(index=[1], columns=["g"]))
print(df.drop(columns="nope", errors="ignore").shape)
attempt("drop", lambda: df.drop(columns="nope"))
attempt("drop row", lambda: df.drop(99))
print(df.dropna(subset=["v"]))
print(df.dropna(how="all").shape)
print(df.isna())
print(df.notna().sum())
print(df.fillna(0))
print(df["v"].fillna(df["v"].mean()))
print(df.assign(x=df["n"] * 2, y=lambda d: d["x"] + 1))
print(df[["v", "n"]] * 2)
print(df[["v", "n"]] - 1)
print(10 - df[["n"]])
print(df[["v", "n"]] > 2)
print(df[["v", "n"]].sum(), df[["v", "n"]].mean(), df[["v", "n"]].std())
print(df[["v", "n"]].min(), df[["v", "n"]].max(), df[["v", "n"]].median(), df.count(), df.nunique())
print(df.mean(numeric_only=True), df[["n"]].var(ddof=0))
attempt("mean of text", lambda: df.mean())
print(df.round(1), df.round({"v": 0}))
print(df.astype({"n": float}).dtypes)
print(df[["n", "h"]].astype(str).dtypes)
print(df[["n", "h"]].astype("float64"))
print(df.rename(index={0: "first"}).index.tolist())
print(df.copy().shape)
print(df.to_dict())
print(df.to_dict(orient="list"))
print(df.head(2).to_dict("records"))
attempt("orient", lambda: df.to_dict("sideways"))
print(df.to_string())
print(df.head(0))
print(df.tail(-4))
print(df.head(-4))
print(df.describe())
print(df["g"].describe())
print(df["n"].describe())
