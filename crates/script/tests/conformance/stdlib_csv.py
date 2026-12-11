import csv

text = 'name,area,label\nlane 1,12.5,"a, b"\nlane 2,7,"say ""hi"""\n\nlane 3,,x\n'
for row in csv.reader(text.splitlines()):
    print(row)
for row in csv.DictReader(text.splitlines()):
    print(row)
print(list(csv.reader(["a;b;c", "1;2;3"], delimiter=";")))
print(list(csv.DictReader(["1,2", "3,4,5"], fieldnames=["x", "y"])))
print(list(csv.reader(["'a,b',c"], quotechar="'")))
