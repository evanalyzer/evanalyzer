import pandas as pd

s = pd.Series([3.5, 1.25, None, 3.5, 10.0, -2.0], name="area")
print(s.rank())
print(s.rank(method="min", ascending=False))
print(s.diff())
print(s.shift(2))
print(s.cumsum())
print(s.isin([3.5, -2.0]))
print(s.between(0, 5))
print(s.quantile([0.1, 0.5, 0.9]))
print(s.describe())
print(s.value_counts())
print(s.nunique(), s.count(), len(s))

df = pd.DataFrame({
    "cls": ["a", "b", "a", "c", "b", "a"],
    "area": [10, 20, 30, 40, 50, 60],
    "mean": [0.5, 1.5, None, 2.25, 3.0, 0.125],
})
print(df["cls"].value_counts())
print(df.describe())
print(df[df["cls"].isin(["a", "c"])])
print(df.sort_values(["cls", "area"], ascending=[True, False]))
print(df["area"].rank(pct=True))
print(df.to_csv(index=False))
