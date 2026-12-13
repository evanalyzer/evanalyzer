//! # iter
//!
//! Iteration state. A list is iterated live (items appended while looping
//! are seen, as in Python); tuples, dict views and sets are iterated over a
//! snapshot. `map`, `filter`, `zip`, `enumerate` and generator expressions
//! are lazy and single-pass, like their Python counterparts - the
//! interpreter advances them, since `map` and `filter` call script code.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::value::Value;
use std::cell::RefCell;
use std::rc::Rc;

pub enum ValueIter {
    List {
        list: Rc<RefCell<Vec<Value>>>,
        i: usize,
    },
    Seq {
        items: Rc<[Value]>,
        i: usize,
        name: &'static str,
    },
    Str {
        s: Rc<str>,
        pos: usize,
    },
    Range {
        cur: i64,
        left: u64,
        step: i64,
    },
    Map {
        f: Value,
        inner: Vec<ValueIter>,
    },
    /// `f` = `None`: keep the truthy items.
    Filter {
        f: Value,
        inner: Box<ValueIter>,
    },
    Zip(Vec<ValueIter>),
    Enumerate {
        i: i64,
        inner: Box<ValueIter>,
    },
    /// An iterator value iterated again (`for x in it`): a
    /// `Value::Iterator`, which drops nested ones safely.
    Shared(Value),
    Done,
}

impl ValueIter {
    pub fn range(start: i64, stop: i64, step: i64) -> ValueIter {
        ValueIter::Range {
            cur: start,
            left: range_len(start, stop, step),
            step,
        }
    }

    pub fn seq(items: Vec<Value>, name: &'static str) -> ValueIter {
        crate::memory::items(items.len());
        ValueIter::Seq {
            items: Rc::from(items),
            i: 0,
            name,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            ValueIter::List { .. } => "list_iterator",
            ValueIter::Seq { name, .. } => name,
            ValueIter::Str { .. } => "str_iterator",
            ValueIter::Range { .. } => "range_iterator",
            ValueIter::Map { .. } => "map",
            ValueIter::Filter { .. } => "filter",
            ValueIter::Zip(_) => "zip",
            ValueIter::Enumerate { .. } => "enumerate",
            ValueIter::Shared(Value::Iterator(s)) => s.borrow().type_name(),
            ValueIter::Shared(_) => "iterator",
            ValueIter::Done => "iterator",
        }
    }

    /// The next item of the iterators that need no script code.
    pub fn next_simple(&mut self) -> Option<Option<Value>> {
        Some(match self {
            ValueIter::List { list, i } => {
                let l = list.borrow();
                let v = l.get(*i).cloned();
                *i += 1;
                v
            }
            ValueIter::Seq { items, i, .. } => {
                let v = items.get(*i).cloned();
                *i += 1;
                v
            }
            ValueIter::Str { s, pos } => {
                let rest = &s[*pos..];
                match rest.chars().next() {
                    Some(c) => {
                        *pos += c.len_utf8();
                        let mut buf = [0u8; 4];
                        Some(Value::str(c.encode_utf8(&mut buf)))
                    }
                    None => None,
                }
            }
            ValueIter::Range { cur, left, step } => {
                if *left == 0 {
                    None
                } else {
                    let v = *cur;
                    *left -= 1;
                    *cur = cur.wrapping_add(*step);
                    Some(Value::Int(v))
                }
            }
            ValueIter::Done => None,
            _ => return None,
        })
    }

    /// How many items are left, when known without iterating.
    pub fn size_hint(&self) -> usize {
        match self {
            ValueIter::List { list, i } => list.borrow().len().saturating_sub(*i),
            ValueIter::Seq { items, i, .. } => items.len().saturating_sub(*i),
            ValueIter::Range { left, .. } => (*left).min(1 << 20) as usize,
            _ => 0,
        }
    }
}

/// The number of items of `range(start, stop, step)`.
pub fn range_len(start: i64, stop: i64, step: i64) -> u64 {
    if step > 0 && start < stop {
        ((stop as i128 - start as i128 - 1) / step as i128 + 1) as u64
    } else if step < 0 && start > stop {
        ((start as i128 - stop as i128 - 1) / (-(step as i128)) + 1) as u64
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_len_matches_python() {
        assert_eq!(range_len(0, 10, 1), 10);
        assert_eq!(range_len(0, 10, 3), 4);
        assert_eq!(range_len(10, 0, -3), 4);
        assert_eq!(range_len(5, 5, 1), 0);
        assert_eq!(range_len(5, 0, 1), 0);
        assert_eq!(range_len(i64::MIN, i64::MAX, i64::MAX), 3);
    }
}
