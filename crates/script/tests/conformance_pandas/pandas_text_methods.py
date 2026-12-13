import pandas as pd


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        print(what, type(e).__name__)


s = pd.Series(["img_001.tif", " Img_002.TIF ", None, "well A1", "x-y-z"])
print(s.str.lower().tolist(), s.str.upper().tolist(), s.str.strip().tolist(), s.str.title().tolist())
print(s.str.lstrip().tolist(), s.str.rstrip().tolist(), s.str.strip("xz").tolist())
print(s.str.len().tolist())
print(s.str.contains("img").tolist(), s.str.contains("img", case=False).tolist(), s.str.contains(r"\d+", na=False).tolist())
print(s.str.contains(".", regex=False).tolist(), s.str.contains("IMG", case=False, regex=False).tolist())
print(s.str.startswith("img").tolist(), s.str.endswith(("tif", "1")).tolist(), s.str.endswith("z").tolist())
print(s.str.replace("_", "-").tolist(), s.str.replace(r"(\d+)", r"<\1>", regex=True).tolist())
print(s.str.replace("-", "+", n=1).tolist(), s.str.replace(r"-", "+", n=1, regex=True).tolist())
print(s.str.split("-").tolist())
print(s.str.slice(0, 3).tolist())
attempt("numbers", lambda: pd.Series([1, 2]).str.upper())
attempt("startswith", lambda: s.str.startswith(1))
print(pd.DataFrame({"v": [0.1 + 0.2, 1 / 3, 1e10]}), pd.Series([1e-10, 1.0]), pd.Series([1e15, 1.5]))
print(pd.DataFrame({"a": [None, None], "b": [float("inf"), -1.0]}))
print(pd.Series(range(70)))
print(pd.DataFrame({"n": range(70), "m": [x * 0.5 for x in range(70)]}))
print(pd.Series([True, False]), pd.Series(["a", "b"], index=[10, 200]))
