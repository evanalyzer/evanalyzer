import os
import os.path
from pathlib import Path

print(os.path.join("a", "b", "c.csv"), os.path.join("a/", "b"), os.path.join("a", "/abs", "x"))
print(os.path.basename("a/b/c.csv"), os.path.basename("a/b/"), os.path.dirname("a/b/c.csv"), os.path.dirname("c.csv"))
print(os.path.split("a/b/c"), os.path.split("/x"), os.path.split("c"))
print(os.path.splitext("a/b.tar.gz"), os.path.splitext(".bashrc"), os.path.splitext("a.b/c"), os.path.splitext("x."))
print(os.sep)
p = Path("results") / "lanes" / "blot_1.tif"
print(p, repr(p), p.name, p.stem, p.suffix, p.parent, p.parent.parent, p.parts)
print(Path("a//b/./c/"), Path(""), Path("/"), Path("/x/y").parent, Path("x").parent)
print(Path("a.tar.gz").suffixes, Path("a.tar.gz").stem, Path(".bashrc").suffix, Path(".bashrc").stem)
print(p.with_suffix(".csv"), p.with_name("other.png"), p.with_stem("blot_2"), Path("a").joinpath("b", "c"))
print(Path("/data/x/y.csv").relative_to("/data"), Path("a/b").relative_to("a"))
print("out" / Path("x.csv"), Path("a") / Path("/b"), str(Path("a") / "b"))
print(Path("a") == Path("a/"), Path("a") < Path("b"), sorted([Path("b"), Path("a")]))
print(p.as_posix(), p.is_absolute(), Path("/a").is_absolute())
