# Where names live: closures in every kind of statement, in
# comprehensions, defaults, deleting names.
def t(f, *a, **k):
    try:
        print(repr(f(*a, **k)))
    except Exception as e:
        print(type(e).__name__ + ':', e)


def everything(flag, items=(1, 2)):
    import math as m
    from math import floor as fl
    total: float = 0
    other: int
    log = []
    total += 1
    for i, (a, b) in enumerate([(1, 2), (3, 4)]):
        total += a * b
        if total > 100:
            break
    else:
        log.append('for-else')
    while total > 5:
        total -= 5
        if total < 0:
            continue
    else:
        log.append('while-else')
    try:
        if flag:
            raise ValueError('boom') from None
        assert total >= 0, f'negative {total}'
    except (ValueError, TypeError) as err:
        log.append(str(err))
    else:
        log.append('no error')
    finally:
        log.append('finally')
    text = f'{total:.{fl(2.5)}f} {i!r}'
    first, *others = items
    part = log[0:len(log)][::-1]
    cond = 'yes' if flag and not items == () or total < 0 else 'no'
    def inner(x, y=total, *args, key=cond, **kw):
        log.extend([x, m.sqrt(16), y, len(args), key, sorted(kw)])
        return lambda z: [v + z + len(others) for v in (a, b) if v != z]
    got = inner(5, 6, 7, key='k', extra=1)(1)
    return total, log, text, first, others, part, cond, got, -b, {k: v for k, v in zip('ab', items)}


print(everything(True))
print(everything(False, 'xyz'))


def all_captured():
    import math as mm
    from math import ceil
    n = 1
    words = ['a', 'b', 'c', 'd']
    n += 1
    words[0] = 'z'
    words[1:2] = ['q']
    del words[-1]
    ann: int = 4
    try:
        assert n == 2, n
        raise KeyError(words[0]) from ValueError(n)
    except KeyError as e:
        caught = e.args[0]
    finally:
        done = True
    if n == 2:
        branch = [x for x in words]
    elif n == 3:
        branch = None
    while n < 5:
        n += 1
    for q in words:
        last = q
    tmp = 5
    del tmp
    def show():
        return (mm.floor(2.5), ceil(1.2), n, words, ann, caught, done, branch, q, last,
                f'{n:>{ann}}', words[0:n], n if done else 0, not done, done and n, {n: ann, **{'x': n}}, {n}, [*words], (n,), n < ann < 9, (lambda d=n: d)())
    return show


print(all_captured()())


def counter():
    state = {'n': 0}
    def up(by=1):
        state['n'] += by
        return state
    def get():
        return state['n']
    return up, get


up, get = counter()
up()
up(5)
print(get(), counter()[1]())
adders = [lambda x, i=i: x + i for i in range(3)]
late = [lambda: i for i in range(3)]
print([f(10) for f in adders], [f() for f in late])


def unbound():
    print(zz)
    zz = 1


def unbound_free():
    def inner():
        return later
    inner()
    later = 1


def deleted():
    v = 1
    del v
    return v


def deleted_twice():
    v = 1
    del v
    del v


t(unbound)
t(unbound_free)
t(deleted)
t(deleted_twice)


def opts(a, b=2, *args, c, d=4, **kw):
    return a, b, args, c, d, kw


t(opts, 1, c=3)
t(opts, 1, 2, 3, 4, c=5, e=6)
t(opts)
t(opts, 1)
t(opts, 1, a=1, c=1)
t(opts, *[1, 2, 3], **{'c': 1, 'z': 2})


def plain(a, b):
    return a, b


def none():
    pass


t(plain, 1)
t(plain)
t(plain, 1, 2, 3)
t(plain, 1, c=2)
t(plain, b=1, a=2)
t(none, 1)
t(none)
t(lambda *, k: k)
t(lambda *, k: k, k=1)


def shared(x, acc=[]):
    acc.append(x)
    return acc


shared(1)
print(shared(2), shared(3, []))


def fact(n):
    return 1 if n < 2 else n * fact(n - 1)


def even(n):
    return n == 0 or odd(n - 1)


def odd(n):
    return n != 0 and even(n - 1)


print(fact(15), even(10), odd(7))
x = 'outer'
print([x for x in range(3)], x, {x: 1 for x in 'ab'}, x, [y for x in [[1, 2], [3]] for y in x], x)


def doc():
    """The docstring is ignored."""
    ...


print(doc())
try:
    try:
        raise ValueError('inner')
    except ValueError as e:
        raise RuntimeError('outer') from e
except RuntimeError as e:
    print(e)


def flow(kind):
    for i in range(5):
        try:
            if kind == 'return' and i == 2:
                return i
            if kind == 'break' and i == 3:
                break
            if kind == 'continue':
                continue
        finally:
            seen.append((kind, i))
    return 'end'


seen = []
print(flow('return'), flow('break'), flow('continue'), seen)


def override():
    try:
        return 'try'
    finally:
        return 'finally'


print(override())


def reraise():
    try:
        {}['k']
    except KeyError:
        raise


t(reraise)


def wrong_raise():
    raise 5


t(wrong_raise)


def bare_raise():
    raise


t(bare_raise)


def no_match():
    try:
        [][1]
    except (KeyError, ValueError):
        return 'wrong'


t(no_match)


def bad_class():
    try:
        [][1]
    except 5:
        pass


t(bad_class)


def asserting():
    assert 1 == 2


t(asserting)
if x == 'outer': print('one'); print('line')
