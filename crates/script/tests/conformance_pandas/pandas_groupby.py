import pandas as pd

df = pd.DataFrame({
    "image": ["a", "a", "b", "b", "b", "c", "c", "a"],
    "cls": ["n", "c", "n", "c", "c", "n", "n", "n"],
    "area": [10, 20, 30, 40, 51, 7, 9, 11],
    "mean": [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
})
g = df.groupby("image")
print(g.sum())
print(g.mean(numeric_only=True))
print(g["area"].mean())
print(g["area"].std())
print(g["mean"].var())
print(g.size())
print(g["area"].agg(["min", "max", "median"]))
print(g.agg({"area": "sum", "mean": "max"}))
print(df.groupby("image", as_index=False).agg(n=("area", "count"), total=("area", "sum")))
print(df.groupby(["image", "cls"]).size())
print(df.groupby(["image", "cls"])["area"].sum())
print(df.groupby("cls")["area"].transform("mean").tolist())
for key, sub in df.groupby("cls"):
    print(key, len(sub), sub["area"].sum())
print(df.pivot_table(values="area", index="image", columns="cls", aggfunc="mean"))
print(df.pivot_table(values="area", index="image", columns="cls", aggfunc="sum", fill_value=0))
print(df.pivot_table(values="area", index="image", aggfunc="count"))
left = pd.DataFrame({"image": ["a", "b", "c"], "well": ["A1", "A2", "B1"]})
print(pd.merge(df, left, on="image").head())
print(left.merge(pd.DataFrame({"image": ["b", "d"], "x": [1.5, 2.5]}), how="outer"))
print(left.merge(pd.DataFrame({"image": ["b", "d"], "x": [1, 2]}), how="left"))
tiny = pd.DataFrame({"g": [0] * 10, "x": [0.1] * 10})
print(tiny.groupby("g")["x"].sum().iloc[0], tiny["x"].sum(), tiny["x"].mean())
