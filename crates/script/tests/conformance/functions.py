# Functions: defaults, keywords, *args/**kwargs, closures, recursion, lambdas.
def greet(name, greeting='Hello', *, punct='!'):
    return f'{greeting}, {name}{punct}'


print(greet('Ann'), greet('Bob', 'Hi'), greet(name='Cy', punct='?'), greet('Di', greeting='Yo'))


def collect(*args, **kwargs):
    return args, kwargs


print(collect(), collect(1, 2, a=3), collect(*[1, 2], **{'k': 'v'}))


def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)


print([fib(i) for i in range(15)])


def make_adder(n):
    def add(x):
        return x + n
    return add


add5 = make_adder(5)
print(add5(10), make_adder(-1)(1))


def counter():
    count = [0]

    def inc():
        count[0] += 1
        return count[0]
    return inc


c = counter()
c()
c()
print(c())


def defaults_are_shared(x, acc=[]):
    acc.append(x)
    return acc


defaults_are_shared(1)
print(defaults_are_shared(2))
square = lambda x: x * x
print(square(7), (lambda *a: sum(a))(1, 2, 3), sorted(['bb', 'a', 'ccc'], key=len))


def outer():
    x = 'outer'

    def middle():
        def inner():
            return x
        return inner()
    return middle()


print(outer())


def no_return():
    pass


print(no_return())
funcs = []
for i in range(3):
    funcs.append(lambda i=i: i * 10)
print([f() for f in funcs])


def apply(f, *args, **kwargs):
    return f(*args, **kwargs)


print(apply(greet, 'Eve', punct='.'), apply(max, 3, 9, 4))


def early(xs):
    for x in xs:
        if x > 2:
            return x
    return None


print(early([1, 2, 3, 4]), early([]))


def typed(a: int, b: float = 1.0) -> float:
    total: float = a + b
    return total


print(typed(2))
