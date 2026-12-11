# Raising and catching exceptions; their messages match CPython.
def check(f):
    try:
        f()
    except Exception as e:
        print(type(e).__name__ + ':', e)


check(lambda: 1 / 0)
check(lambda: 1 // 0)
check(lambda: 1 % 0)
check(lambda: 1.0 / 0)
check(lambda: [1][5])
check(lambda: (1,)[-2])
check(lambda: 'abc'[3])
check(lambda: {'a': 1}['b'])
check(lambda: {}[(1, 2)])
check(lambda: int('x1'))
check(lambda: int('12', 2))
check(lambda: float('abc'))
check(lambda: 'a' + 1)
check(lambda: 1 + 'a')
check(lambda: [1] + (1,))
check(lambda: 1 < 'a')
check(lambda: [1, 'a'].sort())
check(lambda: len(5))
check(lambda: None())
check(lambda: 5[0])
check(lambda: {[]: 1})
check(lambda: [].pop())
check(lambda: [].remove(1))
check(lambda: [1, 2].index(3))
check(lambda: {}.pop('k'))
check(lambda: set().pop())
check(lambda: max([]))
check(lambda: next(iter([])))
check(lambda: 'abc'.index('z'))
check(lambda: ''.join([1]))
check(lambda: '{}'.format())
check(lambda: '{a}'.format())
check(lambda: '%d' % 'a')
check(lambda: '%s %s' % ('a',))
check(lambda: '%s' % ('a', 'b'))
check(lambda: chr(-1))
check(lambda: ord('ab'))
check(lambda: range(1, 2, 0))
check(lambda: range(1.5))
check(lambda: abs('a'))
check(lambda: -'a')
check(lambda: 0.0 ** -1)
check(lambda: [].x)
check(lambda: f'{None:.2f}')
check(lambda: f'{1.5:d}')
check(lambda: sum(['a'], ''))
check(lambda: round(float('inf')))
check(lambda: int(float('nan')))


def unpack2(v):
    a, b = v
    return a, b


check(lambda: unpack2([1, 2, 3]))
check(lambda: unpack2([1]))
check(lambda: unpack2(5))


def two(a, b):
    return a + b


check(lambda: two(1))
check(lambda: two(1, 2, 3))
check(lambda: two(1, a=2))
check(lambda: two(1, c=2))
try:
    raise ValueError('custom', 42)
except ValueError as e:
    print('args', e.args, e)
try:
    try:
        raise KeyError('inner')
    except KeyError:
        raise
except LookupError as e:
    print('re-raised', repr(e), e)
try:
    raise TypeError
except TypeError as e:
    print('bare class', repr(e), '[' + str(e) + ']')
try:
    assert 1 > 2, 'math is broken'
except AssertionError as e:
    print('assert', e)


def cleanup():
    try:
        return 'try'
    finally:
        print('finally runs before return')


print(cleanup())


def finally_wins():
    try:
        return 1
    finally:
        return 2


print(finally_wins())
for i in range(3):
    try:
        if i == 1:
            continue
        print('loop', i)
    finally:
        print('finally', i)
try:
    pass
except Exception:
    print('no')
else:
    print('else branch')
errors = 0
for v in ['1', 'x', '3']:
    try:
        int(v)
    except ValueError:
        errors += 1
print('errors', errors)
print(isinstance(ValueError('x'), Exception), isinstance(KeyError(), LookupError), repr(ZeroDivisionError('z')))
