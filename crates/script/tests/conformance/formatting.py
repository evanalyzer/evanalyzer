# f-strings, str.format and format().
pi = 3.14159265
n = 42
name = 'Ann'
print(f'{pi:.2f} {pi:10.3f}| {pi:<10.1f}| {pi:e} {pi:.3g} {n:05d} {n:x} {n:#b} {n:,}')
print(f'{name!r} {name:>6} {name:^7}| {name:*<6} {n:+d} {-n: d} {1234567.891:,.2f}')
print(f'{n=} {n = } {pi=:.1f} {name=!s}')
print(f'{{literal}} {n * 2} {"nested"} {[1, 2][0]} {pi:{"8"}.{2}f}|')
print(f'{0.5:%} {0.125:.1%} {1e20:g} {1e-20:g} {100.0:g} {123456789:g}')
print(f'{1.0} {1e16} {1.5e-7} {float("inf")} {-0.0}')
print(f'{True} {None} {[1, "a"]} {(1,)} {3:>4}|{True:>6}|')
print('{} {} {}'.format(1, 'a', [2]), '{1}{0}{1}'.format('a', 'b'), '{x}-{y}'.format(x=1, y=2))
print('{:>8.3f}|{:<6}|{:^6}|'.format(pi, 'ab', 'cd'), '{0[1]} {d[k]}'.format([5, 6], d={'k': 'v'}))
print('{!r:>6} {:{w}}|'.format('q', 'z', w=4))
print(format(3.5, '08.3f'), format(255, '#x'), format(1234567, ','), format('s', '>3'), format(7))
print(format(0.1, '.20f'), format(2.5, '.0f'), format(3.5, '.0f'), format(1e100, '.3e'))
print(f'{12.0:g} {0.0001:g} {0.00001:g} {1234567.0:g} {12345678.0:g} {1.0:.3} {123.0:.3}')
w = 7
print(f'{"x":-^{w}}', f'{3:{w}d}|', f'{pi:.{2}}')
