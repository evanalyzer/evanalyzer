# Integer and float arithmetic, comparisons and conversions.
print(1 + 2, 7 - 10, 6 * 7, 7 / 2, 7 // 2, 7 % 3, 2 ** 10)
print(-7 // 2, -7 % 2, 7 // -2, 7 % -2, -7.5 // 2, -7.5 % 2)
print(2 ** -1, 2.0 ** 3, (-8) ** 2, 10 ** 18, 1e300 * 10)
print(1 / 3, 2 / 3, 0.1 + 0.2, 1e16, 1e-5, 123456789.0, 1.5e-7, 1e22, -0.0)
print(3 == 3.0, 1 == True, 0.5 < 1, 2 > 1.9999, 1 < 2 < 3, 1 < 3 < 2, 3 != 3.0)
print(int(3.9), int(-3.9), int('  42 '), int('-1_000'), int('ff', 16), int('0b101', 0))
print(float('1.5'), float(' -2e3 '), float('inf'), float(7), float('1_0.5'))
print(round(2.5), round(3.5), round(-2.5), round(2.675, 2), round(1234.5678, -2), round(15, -1))
print(abs(-3), abs(-2.5), divmod(17, 5), divmod(-17, 5), divmod(7.5, 2), pow(2, 10, 1000), pow(3, 4))
print(hex(255), hex(-255), oct(8), bin(10), bin(-3), chr(65), ord('z'))
print(max(3, 1, 2), min([4, 2, 8]), sum([1, 2, 3]), sum([0.1] * 10), sum([1, 2.5], 10))
print(True + True, True * 3, -True, ~5, 5 & 3, 5 | 3, 5 ^ 3, 1 << 10, 1024 >> 3)
print(bool(0), bool(0.0), bool(''), bool([]), bool({}), bool(None), bool(1), bool('x'))
print(isinstance(True, int), isinstance(1, float), isinstance(1.0, (int, float)), type(1) == int)
print(type(1.0).__name__ if False else 'skip', 7 .bit_length(), (2.0).is_integer(), (2.5).is_integer())
x = 10
x += 5
x -= 3
x *= 2
x //= 5
x **= 3
x %= 7
print(x)
print(float('nan') == float('nan'), float('inf') > 1e308, -float('inf') < -1e308)
print(1_000_000, 0x_ff, 0o17, 0b1010, 1e3, 1.5E-3, .5, 5.)
