# Corners of `re`: characters that mean something else in other engines,
# match attributes, templates and errors.
import re


def t(f, *a, **k):
    try:
        print(repr(f(*a, **k)))
    except (IndexError, TypeError, AttributeError) as e:
        print(type(e).__name__ + ':', e)
    except Exception:
        print('ERROR')


for pat, text in [
    (r'b$', 'ab\n'), (r'b$', 'ab\n\n'), (r'b\Z', 'ab\n'), (r'(?m)^b$', 'a\nb\nc'), (r'$', 'ab\n'),
    (r'[a&&b]+', 'x&ab&'), (r'[a-c--b]+', 'a-b'), (r'[[a]+', 'x[a['), (r'[]a]+', 'x]a'), (r'[^]a]+', ']axy'), (r'[a~~b]+', '~ab'),
    (r'[\w-]+', 'a-b c'), (r'[\]\\]+', ']\\x'), (r'[-a]+', 'a-b'), (r'[.]', 'a.b'), (r'[[:alpha:]]+', 'al:a]x'),
    (r'a{2}', 'aaa'), (r'a{,2}b', 'aaab'), (r'a{2,}', 'caaaa'), (r'a{1,2}?', 'aaa'), (r'a{x}', 'a{x}'), (r'{', 'a{'), (r'x{', 'x{'),
    (r'a*?b', 'aab'), (r'(a|ab)(c|bcd)', 'abcd'), (r'(?:ab)+', 'ababx'), (r'(?i:A)b', 'ab'), (r'(?i)ABC', 'xabc'), (r'(?s).+', 'a\nb'),
    (r'\bfoo\b', 'a foo b'), (r'\Boo', 'foo'), (r'\D+', '12ab'), (r'\W+', 'ab, c'), (r'\S+', ' ab '), (r'\s', 'a\tb'), (r'\Aa', 'ba'),
    (r'\x41B', 'AB'), (r'\t\n', 'a\t\n'), (r'\.\*', 'a.*'), (r'\-\ \#\/', '- #/'), (r'a|', 'b'), (r'', 'abc'), (r'()', 'abc'),
    (r'(\d+)(?:px|mm)?', '12mm'), (r'(a)?(b)', 'b'), (r'é', 'café'), (r'.', '😀x'),
]:
    m = re.search(pat, text)
    print(pat, m and (m.span(), m.group(), m.groups(), m.lastindex))
for pat in ['(', ')', '[a', '*a', 'a**', '\\', 'a{3,1}', '(?P<n>a)(?P<n>b)', '[z-a]', '(?P<1a>x)', '(?z)a']:
    t(re.compile, pat)
m = re.search(r'(?P<y>\d{4})-(?P<m>\d\d)?', 'on 2024- ok')
print(m.string, m.lastgroup, m.start(), m.end(), m.start('y'), m.end('y'), m.span('m'), m.span(1), m.groupdict(), m.groupdict('?'), m.groups(0), bool(m))
t(m.group, 'nope')
t(m.group, 7)
t(lambda: m[5])
t(lambda: m['zz'])
print(m.re.pattern, m.re.groups)
for rep in [r'[\1]', r'[\g<1>]', r'[\g<d>]', r'[\g<0>]', r'a\nb\tc\\d', '$1 ${d}', r'\.', r'\q', r'\9', r'\g<zz>', r'\g<1', r'\g1', '\\', r'\r']:
    t(re.sub, r'(?P<d>\d)', rep, 'x1y2')
t(re.sub, 'a', lambda m: m.group().upper() + str(m.start()), 'banana', 2)
t(re.sub, r'b*', '-', 'abc')
t(re.subn, r'(a)(x)?', r'<\1\2>', 'aab')
t(re.findall, r'a*', 'baac')
t(re.findall, r'(a)(b)?', 'abaa')
t(re.split, r'x*', 'axbc')
t(re.split, r'(-)|(,)', 'a-b,c')
t(re.split, r'\d', 'a1b2c3', 1)
t(re.search, 'a', 5)
t(re.search, 'a', None)
p = re.compile(r'(?P<k>\w+)=(\d+)')
print(p, p.groups)
print([x.groupdict() for x in p.finditer('a=1, b=2')], p.sub(r'\2=\g<k>', 'a=1, b=2'), p.subn('x', 'a=1, b=2', count=1), p.split('1 a=1 2'))
print(p.match('a=1'), p.match(' a=1'), p.fullmatch('a=1'), p.fullmatch('a=1 '), p.search('zz a=1').span())
t(p.search, 5)
t(re.compile, p)
t(re.compile, p, re.I)
print(re.compile('A', re.I | re.M), re.compile('a', re.S), re.compile('a', re.X))
print(re.findall(r'''
    (\d+)   # the number
    \s* mm  # the unit
''', '5 mm 7mm', re.VERBOSE))
print(re.match('a|ab', 'ab').group(), re.fullmatch('a|ab', 'ab').group(), re.match('^a', 'ba'), re.match('(?m)^b', 'a\nb'))
print(re.escape('a-b [c] {d} ^$?+|~#&\n\t"\'<>@é/:'))
print(re.IGNORECASE == re.I, re.MULTILINE == re.M, re.DOTALL == re.S)
