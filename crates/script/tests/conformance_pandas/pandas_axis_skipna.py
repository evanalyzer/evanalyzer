# Reductions along rows (axis=1), skipna=False, dropna(axis=1) and
# drop_duplicates(keep=False).
import pandas as pd

df = pd.DataFrame(
    {
        "a": [1, 2, 3, 4],
        "b": [10, 20, 30, 40],
        "c": [0.5, None, 2.5, None],
        "d": [float("nan")] * 4,
        "name": ["x", "y", "x", "z"],
    }
)
ints = df[["a", "b"]]
nums = df[["a", "b", "c"]]

print(ints.sum(axis=1))
print(ints.min(axis=1))
print(ints.max(axis="columns"))
print(ints.median(axis=1))
print(nums.sum(axis=1))
print(nums.mean(axis=1))
print(nums.std(axis=1))
print(nums.var(axis=1, ddof=0))
print(nums.count(axis=1))
print(df.count(axis=1))
print(df.mean(axis=1, numeric_only=True))
print(df[["c", "d"]].sum(axis=1))
print(df[["c", "d"]].mean(axis=1))
print(df[["name", "a"]].nunique(axis=1))
try:
    df.mean(axis=1)
except TypeError as e:
    print("TypeError")

print(nums.sum(axis=1, skipna=False))
print(nums.mean(axis=1, skipna=False))
print(nums.max(axis=1, skipna=False))
print(nums.sum(skipna=False))
print(nums.mean(skipna=False))
print(nums.min(skipna=False))
print(df["c"].sum(skipna=False))
print(df["c"].mean(skipna=False))
print(df["c"].median(skipna=False))
print(df["c"].max(skipna=False))
print(df["c"].std(skipna=False))
print(df["a"].sum(skipna=False))
print(df["c"].sum())

print(df.dropna(axis=1))
print(df.dropna(axis=1, how="all"))
print(df.dropna(axis="columns", how="all").columns.tolist())

dup = pd.DataFrame({"k": [1, 1, 2, 3, 3, 3], "v": ["a", "a", "b", "c", "d", "c"]})
print(dup.drop_duplicates(keep=False))
print(dup.drop_duplicates(subset=["k"], keep=False))
print(dup.drop_duplicates(keep=False, ignore_index=True))
print(dup.drop_duplicates(keep="last"))
