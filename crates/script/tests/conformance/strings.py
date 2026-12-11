# String methods, indexing, slicing and formatting.
s = 'Hello, World'
print(len(s), s[0], s[-1], s[7:], s[:5], s[::2], s[::-1], s[100:], s[-100:3])
print(s.upper(), s.lower(), s.swapcase(), s.title(), 'hello world'.capitalize())
print(s.find('o'), s.rfind('o'), s.find('z'), s.index('W'), s.count('l'), 'aaa'.count('aa'))
print(s.startswith('Hell'), s.endswith(('x', 'ld')), s.startswith('World', 7))
print(s.replace('l', 'L'), s.replace('l', 'L', 1), 'abc'.replace('', '-'))
print('  pad  '.strip() + '|', '  pad  '.lstrip() + '|', '  pad  '.rstrip() + '|', 'xxhixx'.strip('x'))
print('a,b,,c'.split(','), 'a b  c '.split(), 'a,b,c'.split(',', 1), 'a b c'.rsplit(None, 1))
print('l1\nl2\r\nl3'.splitlines(), 'l1\nl2\n'.splitlines(True))
print('-'.join(['a', 'b', 'c']), ''.join(reversed('abc')), ', '.join(str(i) for i in range(3)))
print('abc'.center(9, '*'), 'abc'.ljust(6, '.'), 'abc'.rjust(6), '42'.zfill(5), '-42'.zfill(5))
print('key=value=x'.partition('='), 'key=value=x'.rpartition('='), 'abc'.partition('z'))
print('prefix_name'.removeprefix('prefix_'), 'file.tif'.removesuffix('.tif'))
print('abc'.isalpha(), 'abc1'.isalnum(), '123'.isdigit(), '  '.isspace(), 'Abc'.istitle(), 'ABC'.isupper())
print('x' * 3, 3 * 'ab', 'a' + 'b', 'a' < 'b', 'abc' < 'abd', 'Z' < 'a', 'b' in 'abc', 'x' not in 'abc')
print(repr('it\'s'), repr("say \"hi\""), repr('tab\there'), repr('nl\n'), repr('back\\slash'), repr('é'))
print(str(1.0), str(None), str([1, 'a']), str((1,)), str({'a': 1}), str({1, 2}), str(()))
print('ünïcödé'.upper(), len('ünïcödé'), 'ünïcödé'[2], 'ünïcödé'[1:4], 'ß'.upper())
raw = r'C:\new\table'
print(raw, len(raw))
multi = """line one
line two"""
print(multi)
print('con' 'cat' "enated")
print('%s is %d years, %.2f%%' % ('Ann', 30, 99.5), '%5s|%-5s|' % ('a', 'b'), '%x %o %e' % (255, 8, 12345.678))
print('%(name)s=%(v)03d' % {'name': 'n', 'v': 7}, '%r' % 'q', '%c' % 65)
for ch in 'ab':
    print(ch, end=' ')
print()
