//! # builtin_docs
//!
//! Signature and one-line summary of each built-in function and type, for
//! the editor's command table, completion and hover. Exception classes are
//! left out (they are only raised and caught).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

/// A built-in's documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinDoc {
    pub name: &'static str,
    /// As Python shows it: `round(number, ndigits=None)`.
    pub signature: &'static str,
    pub summary: &'static str,
}

const fn doc(name: &'static str, signature: &'static str, summary: &'static str) -> BuiltinDoc {
    BuiltinDoc {
        name,
        signature,
        summary,
    }
}

/// Every documented built-in: the functions, then the types.
pub const BUILTIN_DOCS: &[BuiltinDoc] = &[
    doc(
        "print",
        "print(*values, sep=' ', end='\\n')",
        "Writes the values as text; in a pipeline script into the log.",
    ),
    doc(
        "len",
        "len(obj)",
        "The number of items of a list, tuple, dict, set, range or text.",
    ),
    doc("abs", "abs(x)", "The absolute value of a number."),
    doc(
        "min",
        "min(iterable, *, default=None, key=None)",
        "The smallest item (or the smallest of several arguments).",
    ),
    doc(
        "max",
        "max(iterable, *, default=None, key=None)",
        "The largest item (or the largest of several arguments).",
    ),
    doc(
        "sum",
        "sum(iterable, start=0)",
        "The sum of the numbers, plus start.",
    ),
    doc(
        "round",
        "round(number, ndigits=None)",
        "The number rounded to ndigits decimals; halves round to even.",
    ),
    doc(
        "sorted",
        "sorted(iterable, *, key=None, reverse=False)",
        "A new sorted list of the items.",
    ),
    doc("reversed", "reversed(seq)", "The items in reverse order."),
    doc(
        "enumerate",
        "enumerate(iterable, start=0)",
        "Pairs (index, item), counting from start.",
    ),
    doc(
        "zip",
        "zip(*iterables)",
        "Tuples of the items at the same position, up to the shortest input.",
    ),
    doc(
        "map",
        "map(function, *iterables)",
        "The function applied to each item.",
    ),
    doc(
        "filter",
        "filter(function, iterable)",
        "The items for which the function is true (or which are true).",
    ),
    doc("any", "any(iterable)", "True if at least one item is true."),
    doc(
        "all",
        "all(iterable)",
        "True if every item is true (also for no items).",
    ),
    doc(
        "isinstance",
        "isinstance(obj, classinfo)",
        "True if the value is of the type (or one of the types in a tuple).",
    ),
    doc("divmod", "divmod(a, b)", "The tuple (a // b, a % b)."),
    doc(
        "pow",
        "pow(base, exp, mod=None)",
        "base ** exp, optionally modulo mod.",
    ),
    doc(
        "hex",
        "hex(x)",
        "The whole number in hexadecimal, as '0x1f'.",
    ),
    doc("oct", "oct(x)", "The whole number in octal, as '0o17'."),
    doc("bin", "bin(x)", "The whole number in binary, as '0b101'."),
    doc(
        "chr",
        "chr(i)",
        "The character with that Unicode code point.",
    ),
    doc(
        "ord",
        "ord(c)",
        "The Unicode code point of a single character.",
    ),
    doc(
        "repr",
        "repr(obj)",
        "The value as Python source text, e.g. strings in quotes.",
    ),
    doc(
        "ascii",
        "ascii(obj)",
        "Like repr, with non-ASCII characters escaped.",
    ),
    doc("iter", "iter(obj)", "An iterator over the items."),
    doc(
        "next",
        "next(iterator, default)",
        "The iterator's next item, or default when it is exhausted.",
    ),
    doc(
        "format",
        "format(value, format_spec='')",
        "The value formatted as in an f-string field, e.g. format(x, '.2f').",
    ),
    doc(
        "callable",
        "callable(obj)",
        "True if the value can be called.",
    ),
    doc("hash", "hash(obj)", "The hash of an unchangeable value."),
    doc(
        "bool",
        "bool(x=False)",
        "True or False: the truth value of x.",
    ),
    doc(
        "int",
        "int(x=0, base=10)",
        "A whole number from a number (cut toward zero) or a text.",
    ),
    doc(
        "float",
        "float(x=0.0)",
        "A floating-point number from a number or a text ('nan', 'inf' too).",
    ),
    doc("str", "str(object='')", "The value as text."),
    doc("list", "list(iterable=())", "A new list of the items."),
    doc("tuple", "tuple(iterable=())", "A new tuple of the items."),
    doc(
        "dict",
        "dict(**kwargs)",
        "A new dictionary, from pairs or keyword arguments.",
    ),
    doc(
        "set",
        "set(iterable=())",
        "A new set of the distinct items.",
    ),
    doc(
        "range",
        "range(start, stop, step=1)",
        "The whole numbers from start up to (not including) stop.",
    ),
    doc("type", "type(obj)", "The type of a value."),
];

/// The documentation of built-in `name`.
pub fn builtin_doc(name: &str) -> Option<&'static BuiltinDoc> {
    BUILTIN_DOCS.iter().find(|d| d.name == name)
}
