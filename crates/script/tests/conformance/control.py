# Loops, branches, break/continue/else, while, conditional expressions.
total = 0
for i in range(10):
    if i % 2 == 0:
        continue
    if i > 7:
        break
    total += i
print(total)
for i in range(3):
    pass
else:
    print('for-else ran', i)
for i in range(3):
    if i == 1:
        break
else:
    print('not printed')
n = 0
while n < 5:
    n += 1
else:
    print('while-else', n)
while True:
    n -= 1
    if n == 2:
        break
print(n)
grade = 72
if grade >= 90:
    print('A')
elif grade >= 70:
    print('C')
else:
    print('F')
print('even' if grade % 2 == 0 else 'odd', 0 or 'default', 1 and 'second', None or 0 or [])
matrix = []
for r in range(3):
    row = []
    for c in range(3):
        row.append(r * c)
    matrix.append(row)
print(matrix)
found = None
for row in matrix:
    for v in row:
        if v == 4:
            found = v
            break
    if found:
        break
print(found)
x = 5
print(x is None, x is not None, not x, not None, [] == [], [] is [])
items = {'a': 1, 'b': 2}
for key in items:
    print(key, items[key])
for idx, (k, v) in enumerate(items.items()):
    print(idx, k, v)
for a, b in zip(range(3), 'xyz'):
    print(a, b, sep=':', end=' ')
print()
i = 0
while i < 10:
    i += 3
print(i)
if __name__ == '__main__':
    print('as a program')
