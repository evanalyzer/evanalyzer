//! # value
//!
//! The values a script works with. Lists, dicts and sets are shared and
//! mutable like in Python (`b = a; b.append(1)` changes `a`); strings,
//! numbers and tuples are immutable. Dicts and sets keep insertion order.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::FuncDef;
use crate::host::{ModuleDef, NativeFunction, NativeObject};
use crate::memory;
use indexmap::IndexMap;
use rustc_hash::FxBuildHasher;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// A built-in exception class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExcKind {
    Exception,
    ArithmeticError,
    ZeroDivisionError,
    OverflowError,
    LookupError,
    IndexError,
    KeyError,
    ValueError,
    TypeError,
    NameError,
    UnboundLocalError,
    AttributeError,
    RuntimeError,
    NotImplementedError,
    RecursionError,
    AssertionError,
    StopIteration,
    OSError,
    FileNotFoundError,
    PermissionError,
    ImportError,
    ModuleNotFoundError,
}

impl ExcKind {
    pub const ALL: &'static [ExcKind] = &[
        ExcKind::Exception,
        ExcKind::ArithmeticError,
        ExcKind::ZeroDivisionError,
        ExcKind::OverflowError,
        ExcKind::LookupError,
        ExcKind::IndexError,
        ExcKind::KeyError,
        ExcKind::ValueError,
        ExcKind::TypeError,
        ExcKind::NameError,
        ExcKind::UnboundLocalError,
        ExcKind::AttributeError,
        ExcKind::RuntimeError,
        ExcKind::NotImplementedError,
        ExcKind::RecursionError,
        ExcKind::AssertionError,
        ExcKind::StopIteration,
        ExcKind::OSError,
        ExcKind::FileNotFoundError,
        ExcKind::PermissionError,
        ExcKind::ImportError,
        ExcKind::ModuleNotFoundError,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ExcKind::Exception => "Exception",
            ExcKind::ArithmeticError => "ArithmeticError",
            ExcKind::ZeroDivisionError => "ZeroDivisionError",
            ExcKind::OverflowError => "OverflowError",
            ExcKind::LookupError => "LookupError",
            ExcKind::IndexError => "IndexError",
            ExcKind::KeyError => "KeyError",
            ExcKind::ValueError => "ValueError",
            ExcKind::TypeError => "TypeError",
            ExcKind::NameError => "NameError",
            ExcKind::UnboundLocalError => "UnboundLocalError",
            ExcKind::AttributeError => "AttributeError",
            ExcKind::RuntimeError => "RuntimeError",
            ExcKind::NotImplementedError => "NotImplementedError",
            ExcKind::RecursionError => "RecursionError",
            ExcKind::AssertionError => "AssertionError",
            ExcKind::StopIteration => "StopIteration",
            ExcKind::OSError => "OSError",
            ExcKind::FileNotFoundError => "FileNotFoundError",
            ExcKind::PermissionError => "PermissionError",
            ExcKind::ImportError => "ImportError",
            ExcKind::ModuleNotFoundError => "ModuleNotFoundError",
        }
    }

    pub fn parent(self) -> Option<ExcKind> {
        use ExcKind::*;
        Some(match self {
            Exception => return None,
            ZeroDivisionError | OverflowError => ArithmeticError,
            IndexError | KeyError => LookupError,
            UnboundLocalError => NameError,
            NotImplementedError | RecursionError => RuntimeError,
            FileNotFoundError | PermissionError => OSError,
            ModuleNotFoundError => ImportError,
            _ => Exception,
        })
    }

    /// `self` is `other` or derives from it.
    pub fn is_subclass(self, other: ExcKind) -> bool {
        let mut k = Some(self);
        while let Some(c) = k {
            if c == other {
                return true;
            }
            k = c.parent();
        }
        false
    }
}

/// A type, as `type(x)` returns it and `isinstance` takes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    NoneType,
    Bool,
    Int,
    Float,
    Str,
    List,
    Tuple,
    Dict,
    Set,
    Range,
    Function,
    BuiltinFunction,
    Module,
    Type,
    Iterator,
    DictView,
    Ellipsis,
    Exc(ExcKind),
    /// A host object's type, by its name.
    Native(Rc<str>),
}

impl Ty {
    pub fn name(&self) -> &str {
        match self {
            Ty::NoneType => "NoneType",
            Ty::Bool => "bool",
            Ty::Int => "int",
            Ty::Float => "float",
            Ty::Str => "str",
            Ty::List => "list",
            Ty::Tuple => "tuple",
            Ty::Dict => "dict",
            Ty::Set => "set",
            Ty::Range => "range",
            Ty::Function => "function",
            Ty::BuiltinFunction => "builtin_function_or_method",
            Ty::Module => "module",
            Ty::Type => "type",
            Ty::Iterator => "iterator",
            Ty::DictView => "dict_view",
            Ty::Ellipsis => "ellipsis",
            Ty::Exc(k) => k.name(),
            Ty::Native(n) => n,
        }
    }
}

/// A user function with its defaults and captured cells.
pub struct Function {
    pub def: Rc<FuncDef>,
    /// Defaults of the positional parameters, aligned to the last ones.
    pub defaults: Vec<Value>,
    /// Defaults of the keyword-only parameters (`None` = required).
    pub kwdefaults: Vec<Option<Value>>,
    pub closure: Vec<Rc<RefCell<Value>>>,
}

/// A raised exception.
#[derive(Debug)]
pub struct ExcValue {
    pub kind: ExcKind,
    pub args: Vec<Value>,
}

impl ExcValue {
    /// `str(e)`, as CPython prints it after the type name.
    pub fn message(&self) -> String {
        match self.args.as_slice() {
            [] => String::new(),
            [one] => {
                if self.kind == ExcKind::KeyError {
                    crate::format::repr(one)
                } else {
                    crate::format::to_str(one)
                }
            }
            many => crate::format::repr(&Value::Tuple(Rc::from(many.to_vec()))),
        }
    }
}

/// What a dict view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    Keys,
    Values,
    Items,
}

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    List(Rc<RefCell<Vec<Value>>>),
    Tuple(Rc<[Value]>),
    Dict(Rc<RefCell<Dict>>),
    Set(Rc<RefCell<Set>>),
    Range(Rc<(i64, i64, i64)>),
    Function(Rc<Function>),
    Builtin(u32),
    Native(Rc<NativeFunction>),
    /// A method looked up but not called yet (`f = xs.append`).
    BoundMethod(Rc<(Value, Rc<str>)>),
    Type(Rc<Ty>),
    Exception(Rc<ExcValue>),
    Module(Rc<ModuleDef>),
    Iterator(Rc<RefCell<crate::iter::ValueIter>>),
    DictView(Rc<(ViewKind, Rc<RefCell<Dict>>)>),
    Object(Rc<dyn NativeObject>),
    Ellipsis,
    /// A frame slot shared with inner functions (internal).
    Cell(Rc<RefCell<Value>>),
    /// A slot not assigned yet (internal).
    Unbound,
}

impl Value {
    /// The last reference to something that holds other values.
    fn holds_values_alone(&self) -> bool {
        match self {
            Value::List(x) => Rc::strong_count(x) == 1,
            Value::Tuple(x) => Rc::strong_count(x) == 1,
            Value::Dict(x) => Rc::strong_count(x) == 1,
            Value::Set(x) => Rc::strong_count(x) == 1,
            Value::Function(x) => Rc::strong_count(x) == 1,
            Value::BoundMethod(x) => Rc::strong_count(x) == 1,
            Value::Exception(x) => Rc::strong_count(x) == 1,
            Value::Iterator(x) => Rc::strong_count(x) == 1,
            Value::DictView(x) => Rc::strong_count(x) == 1,
            Value::Object(x) => Rc::strong_count(x) == 1,
            Value::Cell(x) => Rc::strong_count(x) == 1,
            _ => false,
        }
    }
}

/// Values nested thousands deep would overflow the stack when dropped one
/// inside the other.
impl Drop for Value {
    #[inline(always)]
    fn drop(&mut self) {
        // Numbers and texts are most of what is dropped: one comparison.
        if !matches!(
            self,
            Value::None | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Str(_)
        ) && self.holds_values_alone()
        {
            memory::drop_nested(self);
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::format::repr(self))
    }
}

impl Value {
    pub fn str(s: &str) -> Value {
        memory::text(s.len());
        Value::Str(Rc::from(s))
    }

    pub fn list(items: Vec<Value>) -> Value {
        memory::items(items.len());
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn tuple(items: Vec<Value>) -> Value {
        memory::items(items.len());
        Value::Tuple(Rc::from(items))
    }

    pub fn dict(d: Dict) -> Value {
        memory::entries(d.len());
        Value::Dict(Rc::new(RefCell::new(d)))
    }

    pub fn set(s: Set) -> Value {
        memory::entries(s.len());
        Value::Set(Rc::new(RefCell::new(s)))
    }

    pub fn ty(&self) -> Ty {
        match self {
            Value::None => Ty::NoneType,
            Value::Bool(_) => Ty::Bool,
            Value::Int(_) => Ty::Int,
            Value::Float(_) => Ty::Float,
            Value::Str(_) => Ty::Str,
            Value::List(_) => Ty::List,
            Value::Tuple(_) => Ty::Tuple,
            Value::Dict(_) => Ty::Dict,
            Value::Set(_) => Ty::Set,
            Value::Range(_) => Ty::Range,
            Value::Function(_) => Ty::Function,
            Value::Builtin(_) | Value::Native(_) | Value::BoundMethod(_) => Ty::BuiltinFunction,
            Value::Type(_) => Ty::Type,
            Value::Exception(e) => Ty::Exc(e.kind),
            Value::Module(_) => Ty::Module,
            Value::Iterator(_) => Ty::Iterator,
            Value::DictView(_) => Ty::DictView,
            Value::Object(o) => Ty::Native(Rc::from(o.type_name())),
            Value::Ellipsis => Ty::Ellipsis,
            Value::Cell(_) | Value::Unbound => Ty::NoneType,
        }
    }

    /// The type name as CPython's messages show it ("int", "list", ...).
    pub fn type_name(&self) -> String {
        match self {
            Value::DictView(v) => match v.0 {
                ViewKind::Keys => "dict_keys".into(),
                ViewKind::Values => "dict_values".into(),
                ViewKind::Items => "dict_items".into(),
            },
            Value::Iterator(it) => it.borrow().type_name().into(),
            Value::BoundMethod(_) => "builtin_function_or_method".into(),
            other => other.ty().name().to_string(),
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::None | Value::Unbound => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Tuple(t) => !t.is_empty(),
            Value::Dict(d) => !d.borrow().is_empty(),
            Value::Set(s) => !s.borrow().is_empty(),
            Value::Range(r) => crate::iter::range_len(r.0, r.1, r.2) > 0,
            Value::DictView(v) => !v.1.borrow().is_empty(),
            Value::Object(o) => o.truthy(),
            _ => true,
        }
    }

    /// [`Self::truthy`], or why it can't be asked
    /// ([`crate::NativeObject::refused`]).
    pub fn truth(&self) -> Result<bool, crate::NativeError> {
        if let Value::Object(o) = self
            && let Some(e) = o.refused(&crate::Asked::Truth)
        {
            return Err(e);
        }
        Ok(self.truthy())
    }

    /// The integer value of an int or bool.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    /// The value of an int, bool or float as f64.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Bool(b) => Some(*b as i64 as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The same object (`is`): identity for shared values, equality for
    /// the immutable scalars.
    pub fn is(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::None, Value::None) | (Value::Ellipsis, Value::Ellipsis) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
            (Value::Str(a), Value::Str(b)) => Rc::ptr_eq(a, b) || a == b,
            (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b),
            (Value::Tuple(a), Value::Tuple(b)) => {
                Rc::ptr_eq(a, b) || (a.is_empty() && b.is_empty())
            }
            (Value::Dict(a), Value::Dict(b)) => Rc::ptr_eq(a, b),
            (Value::Set(a), Value::Set(b)) => Rc::ptr_eq(a, b),
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            (Value::Builtin(a), Value::Builtin(b)) => a == b,
            (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
            (Value::Type(a), Value::Type(b)) => a == b,
            (Value::Exception(a), Value::Exception(b)) => Rc::ptr_eq(a, b),
            (Value::Module(a), Value::Module(b)) => Rc::ptr_eq(a, b),
            (Value::Iterator(a), Value::Iterator(b)) => Rc::ptr_eq(a, b),
            (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
            (Value::Range(a), Value::Range(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A dict / set key: equal numbers are one key (`1`, `1.0`, `True`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    None,
    Int(i64),
    Float(u64),
    Str(Rc<str>),
    Tuple(Rc<[Key]>),
    /// Hashed by identity (functions, modules, objects without a
    /// [`NativeObject::hash_key`](crate::host::NativeObject::hash_key)).
    Ptr(usize),
    Type(String),
    Ellipsis,
}

impl Key {
    /// The key of `v`, or `None` for an unhashable value.
    pub fn of(v: &Value) -> Option<Key> {
        Some(match v {
            Value::None => Key::None,
            Value::Bool(b) => Key::Int(*b as i64),
            Value::Int(i) => Key::Int(*i),
            Value::Float(f) => {
                let f = *f;
                if f.fract() == 0.0
                    && (-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&f)
                {
                    Key::Int(f as i64)
                } else if f.is_nan() {
                    Key::Float(f64::NAN.to_bits())
                } else {
                    Key::Float(f.to_bits())
                }
            }
            Value::Str(s) => Key::Str(s.clone()),
            Value::Tuple(t) => {
                let _nested = memory::nested()?;
                let mut keys = Vec::with_capacity(t.len());
                for item in t.iter() {
                    keys.push(Key::of(item)?);
                }
                memory::items(keys.len());
                Key::Tuple(Rc::from(keys))
            }
            Value::Function(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
            Value::Native(f) => Key::Ptr(Rc::as_ptr(f) as *const u8 as usize),
            Value::Module(m) => Key::Ptr(Rc::as_ptr(m) as *const u8 as usize),
            Value::Object(o) => o
                .hash_key()
                .unwrap_or(Key::Ptr(Rc::as_ptr(o) as *const u8 as usize)),
            Value::Exception(e) => Key::Ptr(Rc::as_ptr(e) as *const u8 as usize),
            Value::Builtin(i) => Key::Ptr(*i as usize),
            Value::Type(t) => Key::Type(t.name().to_string()),
            Value::Ellipsis => Key::Ellipsis,
            _ => return None,
        })
    }
}

/// An insertion-ordered dict: key → (the key as first inserted, value).
#[derive(Default, Clone)]
pub struct Dict {
    pub map: IndexMap<Key, (Value, Value), FxBuildHasher>,
}

impl Dict {
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&self, k: &Key) -> Option<&Value> {
        self.map.get(k).map(|(_, v)| v)
    }

    /// Sets `key`; an existing entry keeps its place and its original key.
    pub fn insert(&mut self, k: Key, key: Value, value: Value) {
        match self.map.get_mut(&k) {
            Some(entry) => entry.1 = value,
            None => {
                self.map.insert(k, (key, value));
            }
        }
    }

    pub fn remove(&mut self, k: &Key) -> Option<(Value, Value)> {
        self.map.shift_remove(k)
    }

    pub fn keys(&self) -> Vec<Value> {
        self.map.values().map(|(k, _)| k.clone()).collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.map.values().map(|(_, v)| v.clone()).collect()
    }

    pub fn items(&self) -> Vec<Value> {
        self.map
            .values()
            .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
            .collect()
    }
}

/// An insertion-ordered set: key → the element as first inserted.
#[derive(Default, Clone)]
pub struct Set {
    pub map: IndexMap<Key, Value, FxBuildHasher>,
}

impl Set {
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn contains(&self, k: &Key) -> bool {
        self.map.contains_key(k)
    }

    pub fn insert(&mut self, k: Key, v: Value) {
        self.map.entry(k).or_insert(v);
    }

    pub fn remove(&mut self, k: &Key) -> Option<Value> {
        self.map.shift_remove(k)
    }

    pub fn items(&self) -> Vec<Value> {
        self.map.values().cloned().collect()
    }
}

/// `a:b:c` inside a tuple subscript (`df.loc[:, "a"]`); a plain `x[a:b]`
/// goes to `get_slice`.
pub struct SliceValue {
    pub lower: Value,
    pub upper: Value,
    pub step: Value,
}

impl crate::host::NativeObject for SliceValue {
    fn type_name(&self) -> &str {
        "slice"
    }

    fn repr(&self) -> String {
        format!(
            "slice({}, {}, {})",
            crate::format::repr(&self.lower),
            crate::format::repr(&self.upper),
            crate::format::repr(&self.step)
        )
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
