# Parts of a text or of a split one: the well in an image's name.
import pandas as pd

df = pd.DataFrame({"image": ["A1_01.tif", "B12_02.tif", None, "C3"], "n": [1, 2, 3, 4]})
parts = df["image"].str.split("_")
print(parts.tolist())
print(parts.str[0].tolist(), parts.str[1].tolist(), parts.str[-1].tolist())
print(parts.str.get(0).tolist(), parts.str.get(5).tolist())
print(parts.str[:1].tolist(), parts.str[::-1].tolist())
print(df["image"].str[0].tolist(), df["image"].str[-3].tolist(), df["image"].str[7].tolist())
print(df["image"].str[:2].tolist(), df["image"].str[1:].tolist(), df["image"].str[::2].tolist())
df["well"] = parts.str[0]
layout = pd.DataFrame({"well": ["A1", "B12", "C3"], "treatment": ["control", "drug", "drug"]})
print(df.merge(layout, on="well"))
print(df.merge(layout, on="well").groupby("treatment")["n"].sum())
