# Sets print in insertion order internally (CPython: hash order) - sorted here.
# Lists, tuples, dicts and sets.
xs = [3, 1, 4, 1, 5, 9, 2, 6]
print(len(xs), xs[2], xs[-1], xs[1:4], xs[::-2], sorted(xs), sorted(xs, reverse=True), xs)
xs.append(7)
xs.extend([8, 8])
xs.insert(0, 0)
xs.insert(-1, 99)
print(xs, xs.pop(), xs.pop(0), xs.index(4), xs.count(1))
xs.remove(1)
xs.sort()
print(xs)
xs.sort(key=lambda v: -v)
print(xs)
xs.reverse()
print(xs, list(reversed(xs))[:3], min(xs), max(xs))
ys = xs.copy()
ys[0] = 'changed'
print(xs[0], ys[0], xs == ys, [1, 2] == [1, 2], [1, 2] < [1, 3], [1, 2] < [1, 2, 0])
del ys[0]
del ys[1:3]
print(ys)
zs = list(range(10))
zs[2:5] = ['a', 'b']
zs[::3] = [0, 0, 0]
print(zs)
words = ['banana', 'Apple', 'cherry', 'apple']
print(sorted(words), sorted(words, key=str.lower) if False else sorted(words, key=lambda w: w.lower()))
print(sorted([(2, 'b'), (1, 'z'), (2, 'a')]), sorted([3, 1, 2], key=lambda v: 0))
t = (1, 'two', 3.0)
a, b, c = t
print(t, len(t), t[1], t[-1], a, b, c, t.index('two'), t.count(1), (1,), ())
first, *rest = [1, 2, 3]
*init, last = 'abc'
print(first, rest, init, last)
d = {'b': 2, 'a': 1}
d['c'] = 3
d['b'] = 20
print(d, len(d), d['a'], d.get('z'), d.get('z', 0), 'a' in d, 'z' not in d)
print(list(d.keys()), list(d.values()), list(d.items()), d.keys(), d.values())
for k, v in d.items():
    print(k, v, end='; ')
print()
print(d.pop('a'), d.pop('zz', 'dflt'), d.setdefault('n', []), d.setdefault('c', 0), d)
d.update({'x': 1}, y=2)
d.update([('z', 0)])
print(d, d.popitem(), d)
print(dict(a=1, b=2), dict([('k', 'v')]), dict(zip('ab', range(2))), {**d, 'new': 1} == d)
print({1: 'int', 1.0: 'float', True: 'bool'}, {(1, 2): 'tuple key'})
del d['x']
print(d, {k: v for k, v in sorted(d.items())})
s = {3, 1, 2}
s.add(4)
s.discard(10)
s.remove(1)
print(sorted(s), len(s), 2 in s, set(), set('abca') == {'a', 'b', 'c'})
a = {1, 2, 3}
b = {2, 3, 4}
print(sorted(a | b), sorted(a & b), sorted(a - b), sorted(a ^ b), a <= {1, 2, 3, 4}, a < a, sorted(a.union([9])))
print(sorted(a.difference(b)), sorted(a.symmetric_difference(b)), a.issubset(b), a.isdisjoint({7}))
nested = [[1, 2], [3, [4, 5]]]
print(nested[1][1][0], [x for row in nested for x in row if isinstance(x, int)])
grid = [[0] * 3 for _ in range(2)]
grid[0][0] = 1
print(grid)
print(list(range(5)), list(range(2, 10, 3)), list(range(5, 0, -2)), range(3), len(range(0, 10, 3)))
print(range(10)[2], range(10)[-1], list(range(10)[1:7:2]), 3 in range(5), 7 in range(0, 10, 2))
print(list(enumerate('ab')), list(enumerate('ab', 1)), list(zip([1, 2, 3], 'ab')))
print(list(map(str, [1, 2])), list(map(lambda x, y: x + y, [1, 2], [10, 20])), list(filter(None, [0, 1, '', 'a'])))
print(any([0, 0, 1]), all([1, 1, 0]), any([]), all([]))
it = iter([1, 2, 3])
print(next(it), next(it), next(it), next(it, 'done'))
print([1, [2, 3]] * 2, (1, 2) + (3,), [0] * 0)
