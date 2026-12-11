# Names: globals, locals, closures and comprehension scopes.
x = 'global'


def read_global():
    return x


def shadow():
    x = 'local'
    return x


print(read_global(), shadow(), x)
counter = 0


def bump(c):
    return c + 1


counter = bump(counter)
print(counter)
y = 'outer'
squares = [y for y in range(3)]
print(y, squares)
print([[i * j for j in range(3)] for i in range(3)])
print({i: [j for j in range(i)] for i in range(3)})
fns = [lambda: k for k in range(3)]
print([f() for f in fns])


def make():
    items = []
    for i in range(3):
        items.append(lambda: i)
    return [f() for f in items]


print(make())


def later():
    return helper() * 2


def helper():
    return 21


print(later())
data = {'k': [1, 2, 3]}
total = sum(v for v in data['k'] if v > 1)
print(total, __name__ == '__main__')
