# The format mini-language and the % operator, right and wrong.
def t(f, *a):
    try:
        print(repr(f(*a)))
    except Exception as e:
        print(type(e).__name__ + ':', e)


ints = ['', 'd', 'b', 'o', 'x', 'X', '#x', '#b', '#o', 'c', 'n', 'e', '.2f', 'g', '%', '05d', '+d', ' d', '-d', '<8', '>8', '^8', '*^9d', '=+8d', '08,d', ',', '_', '_x', ',x', '.3d', 's', 'q', '+c', '010,.2f', 'E', 'G']
for spec in ints:
    for v in (65, -1234567) if 'c' not in spec else (65, 8364):
        t(format, v, spec)
floats = ['', 'f', '.0f', '.3f', 'F', 'e', '.2e', 'E', 'g', '.3g', 'G', '#.3g', '%', '.1%', ',', ',.2f', '_.1f', '010.2f', '+.1f', ' .1f', '>12', '^12.3f', '*<12', '=12.1f', '.3', '.10', 'd', 's', 'n', '#.0f']
for spec in floats:
    for v in (3.14159, -1234567.891, 0.00001234, 1e20, 0.0, 100.0):
        t(format, v, spec)
for v in (float('nan'), float('inf'), float('-inf')):
    for spec in ('', 'f', 'F', 'e', 'g', '+', '08.1f', '%', '>6', ',.1f'):
        t(format, v, spec)
for spec in ['', 's', '5', '>5', '^5', '*<5', '.1', '>5.1', 'd', '#', '=5', '+', ',', '05', '.1f']:
    t(format, 'ab', spec)
for v in [None, [1], (1, 2), {'a': 1}]:
    for spec in ['', '>10', 'd', '.2f']:
        t(format, v, spec)
for v in [True, False]:
    for spec in ['', 'd', '>6', 's', '.1f']:
        t(format, v, spec)
for spec in ['.', '5.', 'z5z', '>>>5', '.f', '10000x2']:
    t(format, 5, spec)
for f, a in [('%d', 5), ('%d', 5.9), ('%d', 'a'), ('%i', -5), ('%5d|%-5d|%05d', (1, 2, 3)), ('%+d % d', (5, 5)), ('%x %X %o', (255, 255, 8)), ('%#x %#o', (255, 8)), ('%f', 1.5), ('%.2f', 2.675), ('%8.3f|%-8.1f|', (3.14159, 2.5)), ('%e %E %g %G', (1234.5, 1234.5, 1e-10, 1e-10)), ('%s %r %a', ('é', 'é', 'é')), ('%.2s|%5s|%-5s|', ('abc', 'a', 'b')), ('%c%c', ('a', 98)), ('%c', 'ab'), ('%c', 1.5), ('%%', ()), ('100%% %s', 'x'), ('%(a)s %(b)03d', {'a': 1, 'b': 2}), ('%(z)s', {'a': 1}), ('%(a)s', 5), ('%s', ()), ('%s %s', (1,)), ('%s', (1, 2)), ('abc', 5), ('abc', ()), ('abc', {'a': 1}), ('%', 5), ('%z', 5), ('%*d', (5, 3)), ('%.*f', (2, 3.14159)), ('%-*d|', (5, 3)), ('%s', None), ('%s', [1, 2]), ('%s', {'a': 1}), ('%f', 'a'), ('%f', True), ('%d%%', 50), ('%5.1f%%', 12.34), ('%.3d', 5), ('%x', 1.5), ('%(a', {'a': 1})]:
    t(lambda: f % a)
x, w, p, name = 3.14159, 10, 2, 'ab'
print(f'{x:.2f}|{x:{w}.{p}f}|{name!r:>8}|{name!a}|{name!s}|{x=}|{x = :.1f}|{name=!s}|{{}}|{x!r}')
print(f'{1+1}{"a" + name}{[i for i in range(3)]}{ {"k": 1}["k"] }{(lambda: 5)()}{x if w > 5 else 0:.1f}')
print(f"{'nested ' + f'{w:>{p + 3}}'}" f' joined {w}' ' plain', rf'\d{w}', f'''multi
{w}''', f'{w:,}', f'{name:*^{w}}', f'\x41{w}\n'.strip())
for v in [1e16, 1e15, 123456789012345678.0, 1e-4, 1e-5, 0.1, 1 / 3, 5e-324, 1.7976931348623157e308, -0.0, 1e22, 100.0, 2.5e-7]:
    print(v, repr(v), str(v), [v], f'{v}', f'{v:g}', f'{v:.3e}', round(v, 3))
print(0x1F, 0b101, 0o17, 1_000_000, 1e3, 1.5e-3, .5, 5., 1_0.0_1, 0xdead_beef)
