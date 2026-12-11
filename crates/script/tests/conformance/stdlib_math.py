import math

print(math.pi, math.e, math.tau)
print(math.inf, -math.inf, math.isnan(math.nan))
print(math.sqrt(2), math.sqrt(16), math.exp(1), math.exp(0.5))
print(math.log(10), math.log(8, 2), math.log10(1000), math.log2(1024))
print(math.log1p(1e-10), math.expm1(1e-10))
print(math.pow(2, 10), math.pow(2.5, 3), math.fabs(-3))
print(math.sin(1), math.cos(1), math.tan(1))
print(math.asin(0.5), math.acos(0.5), math.atan(1), math.atan2(1, -1))
print(math.sinh(1), math.cosh(1), math.tanh(0.5))
print(math.degrees(math.pi), math.radians(180))
print(math.floor(2.7), math.floor(-2.7), math.ceil(2.1), math.ceil(-2.1), math.trunc(-2.7))
print(math.floor(5), type(math.floor(2.5)).__name__)
print(math.modf(2.75), math.modf(-1.5))
print(math.copysign(3, -0.0), math.fmod(7, 3), math.fmod(-7, 3))
print(math.hypot(3, 4), math.hypot(1, 2, 2), math.dist((0, 0), (3, 4)))
print(math.isclose(1.0, 1.0 + 1e-10), math.isclose(1.0, 1.1), math.isclose(0.0, 1e-12, abs_tol=1e-9))
print(math.isinf(math.inf), math.isfinite(1.0), math.isfinite(math.nan))
print(math.fsum([0.1] * 10), sum([0.1] * 10), math.fsum([1e100, 1.0, -1e100, 1e-100]))
print(math.prod([1, 2, 3, 4]), math.prod([1.5, 2]), math.prod([], start=5))
print(math.gcd(12, 18), math.gcd(0, 5), math.gcd(-4, 6), math.gcd(), math.lcm(4, 6), math.lcm(3, 0))
print(math.factorial(0), math.factorial(10), math.factorial(20))
print(math.comb(10, 3), math.comb(5, 7), math.perm(5, 2), math.perm(4))
for bad in ["math.sqrt(-1)", "math.log(0)", "math.factorial(-1)", "math.floor(math.inf)", "math.floor(math.nan)", "math.exp(1000)"]:
    try:
        if bad == "math.sqrt(-1)":
            math.sqrt(-1)
        elif bad == "math.log(0)":
            math.log(0)
        elif bad == "math.factorial(-1)":
            math.factorial(-1)
        elif bad == "math.floor(math.inf)":
            math.floor(math.inf)
        elif bad == "math.floor(math.nan)":
            math.floor(math.nan)
        else:
            math.exp(1000)
    except (ValueError, OverflowError) as e:
        print(bad, type(e).__name__, e)
