# pathlib and os.path as pure text: odd names, errors and comparisons.
import os.path
from pathlib import Path


def t(f, *a, **k):
    try:
        print(repr(f(*a, **k)))
    except Exception as e:
        print(type(e).__name__ + ':', e)


for text in ['a/b.c', '/', '.', '..', '../x', 'a/..', 'a/./b', 'a b/c d.e f', '.hidden', 'a.', 'a.b.', '/a', 'x/.y.z']:
    p = Path(text)
    print(repr(p), str(p), p.name, p.stem, p.suffix, p.suffixes, p.parent, p.parts, p.is_absolute(), p.as_posix())
    print(os.path.split(text), os.path.splitext(text), os.path.basename(text), os.path.dirname(text))
p = Path('a/b/c.txt')
t(p.with_suffix, '')
t(p.with_suffix, 'csv')
t(p.with_suffix, '.')
t(p.with_name, '')
t(p.with_name, 'x/y')
t(Path('/').with_name, 'x')
t(p.relative_to, 'a')
t(p.relative_to, 'x')
t(p.relative_to, Path('a/b/c.txt'))
t(p.joinpath)
t(p.joinpath, 'd', Path('e'))
t(p.joinpath, '/abs')
t(lambda: p / 5)
t(lambda: 5 / p)
t(Path, 'a', 'b', 'c')
t(Path)
t(os.path.join, 'a', '', 'b')
t(os.path.join, '', 'b')
t(os.path.join, 'a', '')
t(os.path.basename, 5)
t(os.path.join, Path('a'), 'b')
t(os.path.basename, Path('a/b'))
print(p == Path('a/b/c.txt'), p != Path('x'), p == 'a/b/c.txt', p != 'a', Path('a') <= Path('a'), Path('b') > Path('a'), Path('b') >= Path('c'), bool(Path('')))
t(lambda: Path('a') < 'b')
print({Path('a'): 1}[Path('a')], len({Path('a'), Path('a/')}), sorted([Path('b/a'), Path('a/z'), Path('a')]), f'{p}', f'{p.name:>8}', '%s' % p)
