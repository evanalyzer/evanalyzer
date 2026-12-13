# List, dict, set and tuple methods, slices and deleting.
def t(f, *a, **k):
    try:
        print(repr(f(*a, **k)))
    except Exception as e:
        print(type(e).__name__ + ':', e)


xs = [3, 1, 2]
t(xs.insert, 1)
t(xs.insert, 'a', 1)
xs.insert(-100, 'first')
xs.insert(100, 'last')
print(xs)
t(xs.pop, 10)
t(xs.pop, -1)
t(xs.pop, 0)
t([].pop)
t(xs.index, 9)
t(xs.index, 2, 1)
t(xs.index, 3, 1)
t(xs.index, 1, -2, 3)
t(xs.remove, 9)
t(xs.extend, 5)
t(xs.count, 1)
t([1, 'a'].sort)
t(xs.foo if False else xs.copy)
xs.clear()
print(xs, [1, 2] * 2, 2 * [1, 2], [[0] * 2] * 2)
ys = list(range(10))
del ys[2:5]
print(ys)
del ys[::2]
print(ys)
del ys[::-1]
print(ys)
ys = list(range(6))
ys[1:3] = []
ys[1:1] = [7, 8]
ys[-1:] = 'xy'
print(ys)
ys[::-2] = [1, 2, 3, 4]
print(ys)
def bad1():
    ys[::2] = [1]
t(bad1)
def bad2():
    ys[0:1] = 5
t(bad2)
def bad3():
    ys[99] = 5
t(bad3)
def bad4():
    del ys[99]
t(bad4)
def bad5():
    ys['a'] = 5
t(bad5)
def bad6():
    del (1, 2)[0]
t(bad6)
def bad7():
    a, b = [1]
t(bad7)
def bad8():
    a, b = [1, 2, 3]
t(bad8)
def bad9():
    a, b = 5
t(bad9)
def bad10():
    a, *b, c = [1]
t(bad10)
d = {'a': 1, 'b': 2, 'c': 3}
t(d.pop, 'a')
t(d.pop, 'a')
t(d.pop, 'a', None)
t(d.popitem)
t({}.popitem)
t(d.get, [1])
t(d.setdefault, 'b', 9)
t(d.setdefault, 'n')
t(d.setdefault, 'm', [])
d.update({'b': 5}, z=1)
d.update([('y', 0)])
d.update()
print(d, d.copy(), d.copy() is d)
t(d.update, 5)
del d['b']
print(d, list(d), [k for k in d], {v: k for k, v in d.items() if v == 0})
def bad11():
    del d['nope']
t(bad11)
print(d.keys(), d.values(), d.items(), len(d.keys()), list(reversed(list(d.items()))))
d.clear()
print(d, {1: 'int', 1.0: 'float', True: 'bool'})
s = {3, 1, 2}
s.add(4)
s.add(1)
s.discard(9)
s.discard(4)
print(sorted(s), len(s))
t(s.remove, 9)
t(s.add, [1])
t(set().pop)
print({5}.pop(), sorted(s.union([7], (8,))), sorted(s.intersection([1, 2], [2])), sorted(s.difference([1], [2])), sorted(s.symmetric_difference([1, 9])))
print(s.issubset([1, 2, 3, 4]), s.issuperset([1]), s.isdisjoint([7]), s.isdisjoint([1]), s.union() == s)
s.update([5, 6], {7})
s.intersection_update([1, 5, 6, 7])
s.difference_update([1])
s.symmetric_difference_update([5, 100])
print(sorted(s))
u = s.copy()
u.clear()
print(u, sorted(s), set(), {1})
t(s.union, 5)
t(s.issubset, 5)
t(s.update, a=1)
tt = (1, 2, 2, 3)
print(tt.count(2), tt.index(3), tt[1:], tt[::-1], tt + (4,), tt * 2, (1, 2) * 0)
t(tt.index, 9)
t(tt.index, 2, 2)
nested = {'l': [1, {'t': (2, 3)}], 's': {4}}
nested['l'][1]['t'] = 'new'
nested['l'].append(nested['l'][0])
print(nested)
loop = [1]
loop.append(loop)
ld = {}
ld['me'] = ld
print(loop, ld)
a, (b, c), *rest = 1, (2, 3), 4, 5
[p, q] = 'xy'
print(a, b, c, rest, p, q)
xs = [1, 2, 3]
xs[0], xs[2] = xs[2], xs[0]
print(xs, [*xs, *'ab'], (*xs, 0), sorted({*xs}), {**{'a': 1}, 'b': 2, **{'a': 3}})
for i, (k, v) in enumerate({'x': 1, 'y': 2}.items()):
    print(i, k, v)
print([i * j for i in range(3) for j in range(i) if i != 5], {i % 3 for i in range(9)}, {i: i * i for i in range(3)})
print([[c for c in w] for w in ['ab', 'c']], sum(i for i in range(5)), list(i for i, _ in [(1, 2)]))
