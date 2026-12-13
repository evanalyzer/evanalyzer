# What goes wrong, and what is said about it.
import math
import json


def attempt(name, f):
    try:
        print(name, "->", f())
    except Exception as e:
        print(name, "!", type(e).__name__ + ":", e)


def one(a):
    return a


def several(a, b, c=3, *, d, e=5):
    return (a, b, c, d, e)


def rest(a, *args, **kw):
    return (a, args, sorted(kw.items()))


attempt("missing one", lambda: one())
attempt("too many", lambda: one(1, 2))
attempt("unexpected", lambda: one(1, b=2))
attempt("twice", lambda: one(1, a=2))
attempt("missing two", lambda: several())
attempt("missing keyword", lambda: several(1, 2))
attempt("positional keyword", lambda: several(1, 2, 3, 4))
attempt("fine", lambda: several(1, 2, d=4))
attempt("rest", lambda: rest(1, 2, 3, x=4, y=5))
attempt("rest missing", lambda: rest(x=4))
attempt("star call", lambda: several(*[1, 2], **{"d": 4, "e": 6}))
attempt("star not iterable", lambda: len(*[1, 2]))


def assign_item():
    t = (1, 2)
    t[0] = 5


def assign_text():
    s = "abc"
    s[0] = "x"


def delete_number():
    n = 5
    del n[0]


def delete_text():
    s = "abc"
    del s[0]


def delete_several():
    a = [1, 2, 3, 4]
    d = {"x": 1, "y": 2}
    del a[0], d["x"]
    del (a[0], a[0])
    return a, d


def delete_missing():
    d = {}
    del d["x"]


def use_before():
    print(later)
    later = 1


def use_deleted():
    x = 1
    del x
    return x


attempt("assign tuple item", assign_item)
attempt("assign text item", assign_text)
attempt("delete number item", delete_number)
attempt("delete text item", delete_text)
attempt("delete several", delete_several)
attempt("delete missing", delete_missing)
attempt("use before", use_before)
attempt("use deleted", use_deleted)
attempt("index number", lambda: (5)[0])
attempt("index none", lambda: None[0])
attempt("call number", lambda: (5)())
attempt("iterate number", lambda: [x for x in 5])
attempt("iterate none", lambda: list(None))
attempt("in number", lambda: 1 in 5)
attempt("add text number", lambda: "a" + 1)
attempt("add number text", lambda: 1 + "a")
attempt("subtract lists", lambda: [1] - [1])
attempt("negate text", lambda: -"a")
attempt("invert float", lambda: ~1.5)
attempt("compare", lambda: 1 < "a")
attempt("compare none", lambda: None < None)
attempt("divide", lambda: 1 / 0)
attempt("floor divide", lambda: 1 // 0)
attempt("modulo", lambda: 1 % 0)
attempt("float modulo", lambda: 1.5 % 0)
attempt("power", lambda: 0 ** -1)
attempt("list index", lambda: [1][5])
attempt("tuple index", lambda: (1,)[5])
attempt("text index", lambda: "a"[5])
attempt("list text index", lambda: [1]["a"])
attempt("key", lambda: {"a": 1}["b"])
attempt("slice step", lambda: [1, 2][::0])
attempt("slice text", lambda: [1, 2]["a":])
attempt("number attribute", lambda: (5).name)
attempt("int text", lambda: int("x"))
attempt("int float text", lambda: int("1.5"))
attempt("int nan", lambda: int(math.nan))
attempt("int inf", lambda: int(math.inf))
attempt("int none", lambda: int(None))
attempt("float text", lambda: float("x"))
attempt("float none", lambda: float(None))
attempt("sqrt", lambda: math.sqrt(-1))
attempt("log", lambda: math.log(0))
attempt("json object", lambda: json.dumps({1, 2}))
attempt("max empty", lambda: max([]))
attempt("sum text", lambda: sum(["a"]))
attempt("sorted mixed", lambda: sorted([1, "a"]))
attempt("range float", lambda: range(1.5))
attempt("range step", lambda: range(1, 5, 0))
attempt("chr", lambda: chr(-1))
attempt("ord", lambda: ord("ab"))
attempt("round", lambda: round("a"))
attempt("len", lambda: len(5))
attempt("abs", lambda: abs("a"))
attempt("unhashable", lambda: {[1]: 2})
attempt("unhashable set", lambda: {(1, [2])})


def unpack_few():
    a, b = [1]


def unpack_many():
    a, b = [1, 2, 3]


def unpack_star():
    a, *b, c = [1]


def unpack_number():
    a, b = 5


attempt("unpack few", unpack_few)
attempt("unpack many", unpack_many)
attempt("unpack star", unpack_star)
attempt("unpack number", unpack_number)


def raise_class():
    raise ValueError


def raise_text():
    raise "text"


def raise_again():
    raise


def raise_from():
    try:
        {}["a"]
    except KeyError as e:
        raise ValueError("no a") from e


def catch_number():
    try:
        raise ValueError("x")
    except 5:
        pass


def with_number():
    with 5 as x:
        pass


def augmented():
    a = [1, 2, 3]
    b = a
    a += (4, 5)
    a[0] += 10
    a[1:3] = [9]
    d = {"n": 1}
    d["n"] *= 7
    d["n"] -= 1
    return a, b is a, d


def augmented_missing():
    d = {}
    d["n"] += 1


attempt("raise class", raise_class)
attempt("raise text", raise_text)
attempt("raise again", raise_again)
attempt("raise from", raise_from)
attempt("catch number", catch_number)
attempt("augmented", augmented)
attempt("augmented missing", augmented_missing)


def finally_returns():
    for i in range(3):
        try:
            if i == 1:
                return "first"
        finally:
            print("cleaned", i)


def finally_continues():
    out = []
    for i in range(4):
        try:
            if i % 2:
                continue
            out.append(i)
        finally:
            out.append(-i)
    else:
        out.append("end")
    return out


attempt("finally returns", finally_returns)
attempt("finally continues", finally_continues)
print(isinstance(KeyError("a"), LookupError), repr(KeyError("a")), str(KeyError("a")), repr(ValueError()))
