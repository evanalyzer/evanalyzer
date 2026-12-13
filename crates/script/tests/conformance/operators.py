# Operators between all the kinds of values: the result or the error.
def t(f):
    try:
        print(repr(f()))
    except Exception as e:
        print(type(e).__name__ + ':', e)


vals = [2, -3, 0, 2.5, -0.5, True, 'ab', [1], (1,), {1}, {'a': 1}, None, range(2)]
for a in vals:
    for b in vals:
        row = []
        for f in (lambda: a + b, lambda: a - b, lambda: a * b, lambda: a / b, lambda: a // b, lambda: a % b, lambda: a & b, lambda: a | b, lambda: a ^ b):
            try:
                row.append(repr(f()))
            except Exception as e:
                row.append(type(e).__name__)
        print(repr(a), repr(b), ' '.join(row))
for a in vals:
    row = []
    for b in vals:
        row.append('T' if a == b else 'f')
        row.append('T' if a != b else 'f')
        try:
            row.append('T' if a < b else 'f')
            row.append('T' if a >= b else 'f')
        except TypeError as e:
            row.append('-')
    print(repr(a), ''.join(row))
t(lambda: 1 < 'a')
t(lambda: [1] < (1,))
t(lambda: 1 + 'a')
t(lambda: 'a' + 1)
t(lambda: [1] + (1,))
t(lambda: (1,) + [1])
t(lambda: None + 1)
t(lambda: 1 / 0)
t(lambda: 1 // 0)
t(lambda: 1 % 0)
t(lambda: 1.0 / 0)
t(lambda: 1.0 // 0)
t(lambda: 1.0 % 0)
t(lambda: 0 ** -1)
t(lambda: 0.0 ** -1)
t(lambda: 2 ** -2)
t(lambda: 2 ** 0.5)
t(lambda: (-8) ** 2)
t(lambda: 10.0 ** 400)
t(lambda: 1 << -1)
t(lambda: 1 >> -1)
t(lambda: 1 << 10)
t(lambda: -5 >> 1)
t(lambda: -5 >> 100)
t(lambda: 5 >> 100)
t(lambda: 1.5 << 1)
t(lambda: ~5)
t(lambda: -True)
t(lambda: +'a')
t(lambda: -[1])
t(lambda: ~1.5)
t(lambda: not [])
for a, b in [(7, 3), (-7, 3), (7, -3), (-7, -3), (7.5, 2), (-7.5, 2), (7.5, -2), (-0.0, 3.0), (6.0, -3.0), (0.3, 0.1)]:
    print(a // b, a % b, a / b)
print(1 == 1.0, 1 == True, 0 == False, 'a' == 1, None == None, float('nan') == float('nan'), 2 ** 53 == 2.0 ** 53, 2 ** 53 + 1 == 2.0 ** 53)
print(2 ** 62 < 1e19, 2 ** 62 > float('-inf'), 5 < float('nan'), 5 < 5.5, -5 > -5.5, 5 >= 5.0, 2 ** 53 + 1 > 2.0 ** 53)
print([1, 2] < [1, 2, 3], [2] > [1, 9], (1, 2) <= (1, 2), [1, 'a'] == [1, 'a'], [[1], 2] == [[1], 2], (1, 2) == [1, 2])
print({1, 2} <= {1, 2, 3}, {1, 2} < {1, 2}, {1} > set(), {1, 2} >= {3}, {1, 2} == {2, 1}, {1: [2]} == {1: [2]}, {1: 2} == {1: 3})
print({1, 2} | {3}, {1, 2, 3} & {2, 3, 4}, {1, 2, 3} - {2}, {1, 2} ^ {2, 3}, {'a': 1} | {'a': 2, 'b': 3})
d = {'a': 1, 'b': 2}
e = {'b': 3, 'c': 4}
print(sorted(d.keys() & e.keys()), sorted(d.keys() | e.keys()), sorted(d.keys() - e.keys()), sorted(d.keys() ^ e.keys()), sorted(d.items() & e.items()))
print(d.keys() == {'a', 'b'}, d.values() == d.values(), d.items() == {('a', 1), ('b', 2)})
print(range(3) == range(0, 3), range(0) == range(5, 5), range(0, 3, 2) == range(0, 4, 2), range(3) == range(4), range(1) == range(0, 1, 7))
print(2 in range(5), 5 in range(5), 4 in range(0, 10, 2), 3 in range(0, 10, 2), 3 in range(5, 0, -1), 0 in range(5, 0, -1), 2.0 in range(5), 2.5 in range(5), 'a' in range(5))
print('a' in d, 'z' in d, 'a' in d.keys(), 1 in d.values(), 9 in d.values(), ('a', 1) in d.items(), 2 in [1, 2], 2 in (1, 2), 2 in {1, 2}, None in [None])
t(lambda: 1 in 5)
t(lambda: [1] in {1})
t(lambda: {}[[1]])
t(lambda: d['zz'])
t(lambda: {1: 2}[3])
t(lambda: {[1]: 2})
t(lambda: {(1, [2])})
t(lambda: [1, 2]['a'])
t(lambda: [1, 2][5])
t(lambda: (1, 2)[-5])
t(lambda: range(3)[7])
t(lambda: range(10)[2:8:3])
t(lambda: range(10)[-1])
t(lambda: 5[0])
t(lambda: {1}[0])
t(lambda: [1, 2, 3][::0])
t(lambda: 5())
t(lambda: None.foo)
t(lambda: (5).foo)
t(lambda: [1].foo)
print(1 < 2 < 3, 1 < 3 < 2, 1 == 1 != 2, 3 > 2 >= 2, 1 < 2 > 1)
print(1 and 2, 0 and 2, 0 or 'x', '' or [] or None, not 1, 1 if [] else 2)
x = y = [1]
print(x is y, x is [1], x is not None, None is None, 5 is not None)
x += [2]
x *= 2
print(y)
n = 10
n += 1
n -= 2
n *= 3
n //= 2
n %= 8
n **= 3
n /= 5
print(n)
n = 12
n &= 10
n |= 1
n ^= 3
n <<= 2
n >>= 1
print(n)
st = {1, 2, 3}
su = st
st |= {4}
st &= {2, 3, 4}
st -= {2}
st ^= {9}
print(sorted(st), su is st)
dd = {'a': 1}
de = dd
dd |= {'b': 2}
print(dd, de is dd)
tt = (1,)
tt += (2,)
tt *= 2
print(tt)
xs = [1, 2, 3]
xs[0] += 5
xs[1:2] += [7, 8]
dd['a'] *= 10
print(xs, dd)
xs += 'ab'
xs += (c for c in 'cd')
print(xs)
def bad_aug():
    q = [1]
    q += 5
t(bad_aug)
def bad_item():
    (1, 2)[0] = 5
t(bad_item)
def bad_str():
    'abc'[0] = 'x'
t(bad_str)
def bad_attr():
    (5).x = 1
t(bad_attr)
