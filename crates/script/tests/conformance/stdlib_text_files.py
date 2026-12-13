# json and csv: escapes, keys, separators, quoting; statistics and math corners.
import csv
import json
import math
import statistics


def t(f, *a, **k):
    try:
        print(repr(f(*a, **k)))
    except Exception as e:
        print(type(e).__name__ + ':', e)


print(json.dumps('a\\b/"c"\n\r\t\b\f\x01\x7f é 😀'), json.dumps('é 😀\x01', ensure_ascii=False))
print(json.dumps({1: 1, 2.5: 2, None: 3, True: 4, False: 5, float('inf'): 6}))
print(json.dumps([float('inf'), float('-inf'), float('nan'), 1e16, 1e-7, -0.0, 10 ** 15]))
t(json.dumps, {(1, 2): 3})
t(json.dumps, len)
t(json.dumps, {'b': {'d': 1, 'c': 2}, 'a': [3]}, sort_keys=True, indent=1)
t(json.dumps, {'a': [], 'b': {}, 'c': [[]]}, indent=2)
t(json.dumps, [1, {'a': 2}], indent=0)
t(json.dumps, [1, {'a': 2}], separators=(', ', '='))
t(json.dumps, [1, 2], indent='--')
t(json.loads, ' [1 , -2.5e3, 0.1E-2, "\\u00e9\\ud83d\\ude00\\n\\/", true] ')
t(json.loads, '"x"')
t(json.loads, '{"NaN": NaN, "a\\\\\\" Infinity": [-Infinity]}')
t(json.loads, '{"a": 1, "a": 2}')
t(json.loads, '[NaN, Infinity, -Infinity]')
t(json.loads, 5)
for bad in ['', '[1,]', '[1 2]', '{"a" 1}', '{a: 1}', "{'a': 1}", '"abc', 'nul', '01', '[1', '{"a": 1', '{"a": 1,}', '1 2', '"\\x"', '+1', '.5', '"a\nb"']:
    try:
        print(repr(json.loads(bad)))
    except ValueError as e:
        print('bad', repr(bad))

print(list(csv.reader(['a,"b ""q"" c",d', '"x', 'y",2', '', ' s , t ', '"a"b,c', ',', '"",1'])))
print(list(csv.reader(['a\tb', '1\t2'], delimiter='\t')))
print(list(csv.DictReader(['a,b', '1,2,3,4', '5', '', '6,7'])))
r = csv.DictReader(['x,y', '1,2'])
print([row['y'] for row in r])
t(lambda: list(csv.reader(['a'], delimiter='ab')))
t(lambda: list(csv.reader(5)))

for name, fn in [('sqrt', math.sqrt), ('log', math.log), ('log2', math.log2), ('log10', math.log10), ('exp', math.exp), ('sin', math.sin),
                 ('asin', math.asin), ('acos', math.acos), ('atan', math.atan), ('floor', math.floor), ('ceil', math.ceil), ('trunc', math.trunc),
                 ('fabs', math.fabs), ('degrees', math.degrees), ('isnan', math.isnan), ('isinf', math.isinf), ('isfinite', math.isfinite), ('modf', math.modf)]:
    for v in [0, 1, -1, 2.5, -0.5, math.inf, -math.inf, math.nan]:
        try:
            got = fn(v)
            print(name, v, f'{got:.12g}' if isinstance(got, float) else got)
        except (ValueError, OverflowError) as e:
            print(name, v, type(e).__name__, e)
t(math.sqrt, 'a')
t(math.floor, 'a')
t(math.log, 8, 2)
t(math.log, 8, 1)
t(math.log, 0)
t(math.log, 8, 0)
t(math.pow, 0, -1)
t(math.pow, -8, 1 / 3)
t(math.pow, 10, 400)
t(math.pow, 2, 3)
t(math.fmod, -7, 3)
t(math.fmod, 1, 0)
t(math.hypot, 3, 4)
t(math.hypot, 1, 2, 2)
t(math.hypot, math.inf, math.nan)
t(math.dist, (0, 0), (3, 4))
t(math.dist, (0, 0), (3, 4, 5))
t(math.gcd, 12, 18, 27)
t(math.gcd, 0, 0)
t(math.lcm, 4, 6)
t(math.lcm, 0, 5)
t(math.gcd, 1.5, 2)
t(math.comb, 5, 2)
t(math.comb, 2, 5)
t(math.comb, -1, 2)
t(math.perm, 5, 2)
t(math.perm, 5)
t(math.factorial, 10)
t(math.factorial, -1)
t(math.factorial, 2.5)
t(math.copysign, 3, -0.0)
t(math.isclose, 1.0, 1.0 + 1e-10)
t(math.isclose, 1.0, 1.1, rel_tol=0.2)
t(math.isclose, 0.0, 1e-5, abs_tol=1e-3)
t(math.isclose, 1, 1, rel_tol=-1)
t(math.isclose, math.inf, 1)
t(math.fsum, [0.1] * 10)
t(math.fsum, [1e100, 1.0, -1e100, 1e-30])
t(math.fsum, [math.inf, 1])
t(math.fsum, [math.inf, -math.inf])
t(math.fsum, [])
t(math.prod, [2, 3, 4])
t(math.prod, [], start=5)
t(math.prod, [1.5, 2])
t(math.radians, 180)
t(math.atan2, 1, -1)
print(math.pi, math.e, math.tau, math.inf, math.nan)

data = [3, 1.5, 2, 2, 8]
for f in [statistics.mean, statistics.fmean, statistics.median, statistics.median_low, statistics.median_high, statistics.mode, statistics.multimode, statistics.stdev, statistics.variance, statistics.pstdev, statistics.pvariance]:
    for d in [data, [], [4], [1, 2, 3, 4]]:
        try:
            print(f(d))
        except ValueError:
            print('StatisticsError')
t(statistics.median, ['b', 'a', 'c'])
t(statistics.mean, ['a'])
t(statistics.mode, 'aabbb')
t(statistics.quantiles, [1, 2, 3, 4, 5])
t(statistics.quantiles, [1, 2, 3, 4, 5], n=10, method='inclusive')
t(statistics.quantiles, [1, 2, 3, 4, 5], method='foo')
