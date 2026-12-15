from pathlib import Path

import pandas as pd


def show(text, **options):
    Path("t.csv").write_text(text)
    table = pd.read_csv("t.csv", **options)
    print(table.dtypes)
    print(table.to_csv())


# Numbers first, then a text: the column keeps its texts as written.
show("a,b,c\n007,1.50,1\n8,2,\n,x,3\nz,4,4\n")
# Whole numbers, with a gap, with a fraction.
show("a,b,c\n1,1,1\n2,,2.5\n-3,3,+4\n")
# Nothing at all, bools, bools with a gap, names pandas takes for missing.
show("a,b,c,d\n,True,True,NA\n,False,,Spot\n,TRUE,false,null\n")
# Text columns whose values all are numbers, infinities, exponents.
show('a,b,c\n"1",inf,1e3\n"2",-Infinity,2E-2\n"3",,nan\n')
# Quotes, separators and line breaks in a field, blank lines, \r\n.
show('a,b\r\n"x, y","he said ""no"""\r\n\r\n"two\nlines",3\r\n')
# A short row, no line break at the end.
show("a,b,c\n1,2\n3,4,5")
# Repeated and empty names.
show("a,a,,a\n1,2,3,4\n")
show("a;b\n1,5;2\n", sep=";")
show("a\tb\n1\t2\n", sep="\t")
show("image,class,area\nA,Spot,1\nB,Spot,x\nC,Cell,2\n", usecols=["class", "area"])
show("image,class,area\nA,Spot,1\nB,Spot,x\nC,Cell,2\n", nrows=1)
show("# made by\n\nimage,area\nA,1\nB,2\n", skiprows=1)
show("image,area\nunit,px\nA,1\nB,2\n", skiprows=[1], index_col="image")
