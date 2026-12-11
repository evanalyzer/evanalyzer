import pandas as pd
s = pd.Series(["a", None, float("nan"), 3])
for r in [s.str.upper(), s.str.contains("a"), s.str.len(), s.str.split("a"), s.str.startswith("a"), s.str.replace("a", "b")]:
    print(r.tolist())
    print(r)
print(pd.Series([["a", "b"], [1.5, None], ("x", 2), ("y",), {"k": "v"}, [[1, "q"]]]))
print(pd.DataFrame({"a": [["a", "b"]], "b": [("x",)]}))
