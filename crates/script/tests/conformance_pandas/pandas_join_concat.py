import pandas as pd


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        print(what, type(e).__name__)


left = pd.DataFrame({"k": ["a", "b", "b", "c"], "v": [1, 2, 3, 4], "n": [1.0, None, 3.0, 4.0]})
right = pd.DataFrame({"k": ["b", "c", "d"], "v": [10, 20, 30], "w": ["p", "q", "r"]})
for how in ["inner", "left", "right", "outer"]:
    print(how)
    print(pd.merge(left, right, on="k", how=how))
print(left.merge(right, on="k", suffixes=("_l", "_r")))
print(left.merge(right, left_on="k", right_on="w", how="left"))
print(left.merge(right.rename(columns={"k": "key"}), left_on="k", right_on="key"))
print(left.merge(right[["k", "w"]]))
print(left.merge(right, on=["k", "v"], how="outer"))
try:
    left[["n"]].merge(right[["w"]])
except ValueError:
    print("no common columns")
attempt("lengths", lambda: left.merge(right, left_on=["k", "v"], right_on=["k"]))
attempt("how", lambda: left.merge(right, on="k", how="sideways"))
print(pd.concat([left, right], ignore_index=True))
print(pd.concat([left.head(1), right.head(1)]))
print(pd.concat([left["v"], right["v"]]))
print(pd.concat([left["v"], right["v"]], ignore_index=True))
print(pd.concat([left["v"], left["n"]]))
print(pd.concat([left["v"], right["w"]], axis=1))
print(pd.concat([left[["v"]], right[["w"]].head(2)], axis=1))
a = pd.Series([1, 2], index=["x", "y"], name="a")
b = pd.Series([3, 4], index=["y", "z"], name="b")
print(pd.concat([a, b], axis="columns"))
print(a + b)
print(a.to_frame(), b.to_frame(name="other"))
print(pd.concat([a, pd.Series([5, 6], index=["x", "y"])], axis=1))
attempt("nothing", lambda: pd.concat([]))
attempt("a number", lambda: pd.concat([a, 1]))
print(pd.DataFrame({"p": a, "q": b}))
print(pd.DataFrame({"p": a, "q": 5}))
print(pd.DataFrame({"p": [1, 2], "q": "t"}, index=["i", "j"]))
print(pd.DataFrame({"p": {"x": 1, "y": 2}, "q": {"y": 3, "z": 4}}))
print(pd.DataFrame({"a": [1, 2], "b": [3, 4]}, columns=["b", "c"]))
print(pd.DataFrame(columns=["a", "b"]))
print(pd.DataFrame([(1, "x"), (2, "y")]))
print(pd.DataFrame([[1, 2, 3], [4, 5, 6]], columns=["a", "b", "c"], index=["one", "two"]))
attempt("columns", lambda: pd.DataFrame([[1, 2]], columns=["a"]))
attempt("constructor", lambda: pd.DataFrame(5))
