import pandas as pd

df = pd.DataFrame({
    "image": ["a.tif", "a.tif", "b.tif", "b.tif", "c.tif", "c.tif"],
    "cls": ["nucleus", "cell", "nucleus", "cell", "nucleus", "cell"],
    "area": [120, 480, 95, 512, 130, 455],
    "intensity": [0.31, 0.125, 0.5, 0.0625, None, 0.75],
    "ok": [True, False, True, True, False, True],
})
print(df)
print(df.dtypes)
print(df.shape, len(df), list(df.columns))
print(df["area"])
print(df["intensity"].mean(), df["intensity"].sum(), df["intensity"].std())
print(df["area"].min(), df["area"].max(), df["area"].median(), df["area"].count())
print(df["area"].quantile(0.25), df["area"].quantile(0.9))
print(df[df["area"] > 200])
print(df[(df["cls"] == "nucleus") & df["ok"]])
print(df.loc[2, "area"], df.loc[3])
print(df.iloc[1:3])
print(df.iloc[-1]["image"])
print(df.sort_values(["cls", "area"], ascending=[True, False]))
print(df.sort_values("intensity"))
df["ratio"] = df["area"] / 100
df["big"] = df["area"] > 400
print(df.head(3))
print(df.drop(columns=["ok", "big"]).tail(2))
print(df.dropna())
print(df.fillna({"intensity": 0}))
print(df.rename(columns={"area": "Area"}).columns.tolist())
print(df.describe())
print(df["cls"].value_counts())
print(df["cls"].unique())
print(df["cls"].nunique())
print(df["area"].round(-1).tolist())
print(df["intensity"].isna().sum())
print(df.to_csv(index=False))
print(df.to_csv())
s = pd.Series([1.5, 2.25, None, 4.0], index=["w", "x", "y", "z"], name="v")
print(s)
print(s * 2 + 1)
print(s.cumsum())
print(s.dropna().astype(int))
print(s.to_dict())
print(pd.Series(["  Ab ", "cd", None]).str.strip().str.upper())
print(pd.concat([df.head(1), df.tail(1)]))
print(pd.DataFrame([{"a": 1, "b": 2.5}, {"a": 3}]))
print(pd.DataFrame([[1, 2], [3, 4]], columns=["p", "q"]))
print(pd.DataFrame({"v": range(100)}))
print(pd.DataFrame({"v": [1e-7, 1.0, 12345.678]}))
print(pd.DataFrame({"v": [1e20, 1.0]}))
print(pd.Series([], dtype="float64"))
print(pd.DataFrame({"a": []}))
print(df.to_dict("records")[0])
