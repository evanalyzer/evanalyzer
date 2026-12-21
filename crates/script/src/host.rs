//! # host
//!
//! What the program embedding the interpreter provides: native modules
//! (their functions with signatures and docs - the static check and the
//! editor's command table read them), where `print` goes, cancelling,
//! the debugger's pauses, and the limits of a run.
//!
//! A script has no ambient authority: no files, clock, network or
//! processes unless a registered module offers them (the sandbox).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::interp::FatalKind;
use crate::value::{ExcKind, ExcValue, Value};
use indexmap::IndexMap;
use std::any::Any;
use std::fmt;
use std::rc::Rc;

/// An error raised by a native function, as a Python exception.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeError {
    pub kind: ExcKind,
    pub message: String,
    /// What a script function called back ([`CallCtx::call`]) raised or
    /// why it ended - passed on unchanged.
    pub(crate) raised: Option<Raised>,
}

/// An exception or the end of a run, from a callback.
#[derive(Debug, Clone)]
pub(crate) enum Raised {
    Exc(Rc<ExcValue>),
    Fatal(FatalKind),
}

impl PartialEq for Raised {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Raised::Exc(a), Raised::Exc(b)) => Rc::ptr_eq(a, b),
            (Raised::Fatal(a), Raised::Fatal(b)) => a == b,
            _ => false,
        }
    }
}

impl NativeError {
    pub fn new(kind: ExcKind, message: impl Into<String>) -> Self {
        NativeError {
            kind,
            message: message.into(),
            raised: None,
        }
    }

    pub fn key_error(message: impl Into<String>) -> Self {
        Self::new(ExcKind::KeyError, message)
    }

    /// A `KeyError` whose argument is `key` itself (`str(e)` is its
    /// repr, like CPython's).
    pub fn missing_key(key: Value) -> Self {
        let exc = Rc::new(ExcValue {
            kind: ExcKind::KeyError,
            args: vec![key],
        });
        NativeError {
            kind: ExcKind::KeyError,
            message: exc.message(),
            raised: Some(Raised::Exc(exc)),
        }
    }

    pub fn index_error(message: impl Into<String>) -> Self {
        Self::new(ExcKind::IndexError, message)
    }

    pub fn os_error(kind: ExcKind, message: impl Into<String>) -> Self {
        Self::new(kind, message)
    }

    pub fn type_error(message: impl Into<String>) -> Self {
        Self::new(ExcKind::TypeError, message)
    }

    pub fn value_error(message: impl Into<String>) -> Self {
        Self::new(ExcKind::ValueError, message)
    }

    pub fn runtime_error(message: impl Into<String>) -> Self {
        Self::new(ExcKind::RuntimeError, message)
    }
}

/// How a parameter is passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// By position or by name.
    Normal,
    /// Only by name (after `*`).
    KeywordOnly,
    /// `*args`
    VarArgs,
    /// `**kwargs`
    VarKw,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    pub name: Rc<str>,
    pub kind: ParamKind,
    /// The default as Python source (`"5"`, `"None"`); `None` = required.
    pub default: Option<String>,
    /// Type and meaning, for completion and docs ("odd, 3-49").
    pub doc: String,
}

impl ParamSpec {
    pub fn required(name: &str) -> Self {
        ParamSpec {
            name: Rc::from(name),
            kind: ParamKind::Normal,
            default: None,
            doc: String::new(),
        }
    }

    pub fn optional(name: &str, default: &str) -> Self {
        ParamSpec {
            name: Rc::from(name),
            kind: ParamKind::Normal,
            default: Some(default.to_string()),
            doc: String::new(),
        }
    }

    pub fn keyword(name: &str, default: &str) -> Self {
        ParamSpec {
            name: Rc::from(name),
            kind: ParamKind::KeywordOnly,
            default: Some(default.to_string()),
            doc: String::new(),
        }
    }

    pub fn with_doc(mut self, doc: &str) -> Self {
        self.doc = doc.to_string();
        self
    }
}

/// The parameters of a native function.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Signature {
    pub params: Vec<ParamSpec>,
}

impl Signature {
    pub fn new(params: Vec<ParamSpec>) -> Self {
        Signature { params }
    }

    /// Any number of positional and keyword arguments, unchecked.
    pub fn any() -> Self {
        Signature {
            params: vec![
                ParamSpec {
                    name: Rc::from("args"),
                    kind: ParamKind::VarArgs,
                    default: None,
                    doc: String::new(),
                },
                ParamSpec {
                    name: Rc::from("kwargs"),
                    kind: ParamKind::VarKw,
                    default: None,
                    doc: String::new(),
                },
            ],
        }
    }

    pub fn has_varargs(&self) -> bool {
        self.params.iter().any(|p| p.kind == ParamKind::VarArgs)
    }

    pub fn has_varkw(&self) -> bool {
        self.params.iter().any(|p| p.kind == ParamKind::VarKw)
    }

    /// `name(a, b=1, *, c=2)`
    pub fn render(&self, name: &str) -> String {
        let mut parts = Vec::new();
        let mut star = false;
        for p in &self.params {
            match p.kind {
                ParamKind::VarArgs => {
                    star = true;
                    parts.push(format!("*{}", p.name));
                }
                ParamKind::VarKw => parts.push(format!("**{}", p.name)),
                ParamKind::KeywordOnly => {
                    if !star {
                        star = true;
                        parts.push("*".to_string());
                    }
                    parts.push(param_text(p));
                }
                ParamKind::Normal => parts.push(param_text(p)),
            }
        }
        format!("{name}({})", parts.join(", "))
    }
}

fn param_text(p: &ParamSpec) -> String {
    match &p.default {
        Some(d) => format!("{}={d}", p.name),
        None => p.name.to_string(),
    }
}

/// What the command table and hover docs show.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Doc {
    pub summary: String,
    pub category: String,
    /// Inserted by "Insert at cursor"; default: the signature.
    pub snippet: Option<String>,
}

/// The arguments of a call.
#[derive(Debug, Clone, Default)]
pub struct Args {
    pub positional: Vec<Value>,
    pub keywords: Vec<(Rc<str>, Value)>,
}

impl Args {
    pub fn new(positional: Vec<Value>) -> Self {
        Args {
            positional,
            keywords: Vec::new(),
        }
    }

    /// The arguments in parameter order (`None`: not given, take the
    /// default). `*args` collects into a tuple, `**kwargs` into a dict.
    pub fn bind(self, sig: &Signature, fname: &str) -> Result<Vec<Option<Value>>, NativeError> {
        let mut out: Vec<Option<Value>> = vec![None; sig.params.len()];
        let normal: Vec<usize> = sig
            .params
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == ParamKind::Normal)
            .map(|(i, _)| i)
            .collect();
        let varargs = sig.params.iter().position(|p| p.kind == ParamKind::VarArgs);
        let varkw = sig.params.iter().position(|p| p.kind == ParamKind::VarKw);
        let n_given = self.positional.len();
        let mut extra = Vec::new();
        for (i, v) in self.positional.into_iter().enumerate() {
            if i < normal.len() {
                out[normal[i]] = Some(v);
            } else if varargs.is_some() {
                extra.push(v);
            } else {
                return Err(NativeError::type_error(format!(
                    "{fname}() takes {} positional argument{} but {n_given} {} given",
                    normal.len(),
                    if normal.len() == 1 { "" } else { "s" },
                    if n_given == 1 { "was" } else { "were" },
                )));
            }
        }
        if let Some(i) = varargs {
            out[i] = Some(Value::tuple(extra));
        }
        let mut kwextra = crate::value::Dict::default();
        for (k, v) in self.keywords {
            let idx = sig.params.iter().position(|p| {
                p.name == k && matches!(p.kind, ParamKind::Normal | ParamKind::KeywordOnly)
            });
            match idx {
                Some(i) => {
                    if out[i].is_some() {
                        return Err(NativeError::type_error(format!(
                            "{fname}() got multiple values for argument '{k}'"
                        )));
                    }
                    out[i] = Some(v);
                }
                None if varkw.is_some() => {
                    let key = Value::Str(k.clone());
                    kwextra.insert(crate::value::Key::Str(k), key, v);
                }
                None => {
                    return Err(NativeError::type_error(format!(
                        "{fname}() got an unexpected keyword argument '{k}'"
                    )));
                }
            }
        }
        if let Some(i) = varkw {
            out[i] = Some(Value::dict(kwextra));
        }
        for (i, p) in sig.params.iter().enumerate() {
            if out[i].is_none()
                && p.default.is_none()
                && matches!(p.kind, ParamKind::Normal | ParamKind::KeywordOnly)
            {
                return Err(NativeError::type_error(format!(
                    "{fname}() missing required argument: '{}'",
                    p.name
                )));
            }
        }
        Ok(out)
    }
}

/// The interpreter as a native function sees it.
pub(crate) trait Calls {
    fn host(&mut self) -> &mut dyn Host;
    fn call(&mut self, f: &Value, args: Args) -> Result<Value, NativeError>;
    fn collect(&mut self, v: &Value) -> Result<Vec<Value>, NativeError>;
    fn limits(&self) -> &Limits;
    fn frames(&self) -> &[CallFrame];
}

/// What a native function gets besides its arguments.
pub struct CallCtx<'a> {
    pub(crate) calls: &'a mut dyn Calls,
    /// Where the call is in the script.
    pub span: crate::span::Span,
}

impl CallCtx<'_> {
    /// The host as its concrete type.
    pub fn host<T: 'static>(&mut self) -> Option<&mut T> {
        self.calls.host().as_any_mut().downcast_mut::<T>()
    }

    /// The host.
    pub fn host_dyn(&mut self) -> &mut dyn Host {
        self.calls.host()
    }

    /// Calls a script value (a function, a lambda, a built-in) - what it
    /// raises comes back as the error, unchanged once passed on.
    pub fn call(&mut self, f: &Value, args: Args) -> Result<Value, NativeError> {
        self.calls.call(f, args)
    }

    /// The items of any iterable (a list, a generator expression's
    /// result, a dict's keys, an object).
    pub fn collect(&mut self, v: &Value) -> Result<Vec<Value>, NativeError> {
        self.calls.collect(v)
    }

    /// The run's limits (for size caps of what a function builds).
    pub fn limits(&self) -> &Limits {
        self.calls.limits()
    }

    /// The script's own functions running around the call, outermost first
    /// (empty at the top level).
    pub fn frames(&self) -> &[CallFrame] {
        self.calls.frames()
    }

    /// The script line of the call.
    pub fn line(&self) -> u32 {
        self.span.line
    }
}

pub type NativeFn = dyn Fn(&mut CallCtx<'_>, Args) -> Result<Value, NativeError>;

/// A function a module offers.
pub struct NativeFunction {
    pub name: Rc<str>,
    pub sig: Signature,
    pub doc: Doc,
    pub f: Box<NativeFn>,
}

impl fmt::Debug for NativeFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<built-in function {}>", self.name)
    }
}

/// A member of a native module.
#[derive(Clone)]
pub enum Member {
    Function(Rc<NativeFunction>),
    Value(Value),
}

/// A native module (`evanalyzer`, `math`, `matplotlib.pyplot`, ...).
pub struct ModuleDef {
    /// Full dotted name.
    pub name: Rc<str>,
    pub doc: String,
    pub members: IndexMap<Rc<str>, Member>,
}

impl fmt::Debug for ModuleDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<module '{}'>", self.name)
    }
}

impl ModuleDef {
    pub fn new(name: &str) -> Self {
        ModuleDef {
            name: Rc::from(name),
            doc: String::new(),
            members: IndexMap::new(),
        }
    }

    /// Adds a function.
    pub fn function(
        &mut self,
        name: &str,
        sig: Signature,
        doc: Doc,
        f: impl Fn(&mut CallCtx<'_>, Args) -> Result<Value, NativeError> + 'static,
    ) -> &mut Self {
        let nf = NativeFunction {
            name: Rc::from(name),
            sig,
            doc,
            f: Box::new(f),
        };
        self.members
            .insert(Rc::from(name), Member::Function(Rc::new(nf)));
        self
    }

    /// Adds a constant.
    pub fn constant(&mut self, name: &str, value: Value) -> &mut Self {
        self.members.insert(Rc::from(name), Member::Value(value));
        self
    }

    pub fn member_value(&self, name: &str) -> Option<Value> {
        self.members.get(name).map(|m| match m {
            Member::Function(f) => Value::Native(f.clone()),
            Member::Value(v) => v.clone(),
        })
    }
}

/// The native modules a use offers, by full dotted name.
#[derive(Default, Clone)]
pub struct Modules {
    map: IndexMap<Rc<str>, Rc<ModuleDef>>,
}

impl Modules {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, module: ModuleDef) {
        self.map.insert(module.name.clone(), Rc::new(module));
    }

    pub fn get(&self, name: &str) -> Option<&Rc<ModuleDef>> {
        self.map.get(name)
    }

    /// A registered module or the package of one (`matplotlib` for
    /// `matplotlib.pyplot`).
    pub fn exists(&self, name: &str) -> bool {
        self.map.contains_key(name)
            || self.map.keys().any(|k| {
                k.len() > name.len() && k.starts_with(name) && k.as_bytes()[name.len()] == b'.'
            })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(|k| &**k)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Rc<ModuleDef>> {
        self.map.values()
    }
}

/// What a script asks of a native object, see [`NativeObject::refused`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked<'a> {
    /// Whether it is true: `if x`, `not x`, `x and y`, `bool(x)`.
    Truth,
    /// `x.name`, also as a method.
    Attribute(&'a str),
    /// Whether it is (in) something else by value: `x in items`.
    Equality,
}

/// One call of a script's own function around a native call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFrame {
    /// The line the function was called from.
    pub line: u32,
    /// Which call it is: the calls of a run numbered from 1.
    pub call: u32,
    /// The function called.
    pub function: Rc<str>,
}

/// An object a native module hands to scripts (an image, a data frame).
#[allow(clippy::len_without_is_empty)]
pub trait NativeObject: Any {
    fn type_name(&self) -> &str;

    fn repr(&self) -> String {
        format!("<{} object>", self.type_name())
    }

    /// `str(obj)` (default: the repr).
    fn str(&self) -> String {
        self.repr()
    }

    fn truthy(&self) -> bool {
        true
    }

    /// `obj["a":"c"]` is a slice of labels, handed to [`Self::get_item`] and
    /// [`Self::set_item`] as a [`crate::value::SliceValue`].
    fn takes_slices(&self) -> bool {
        false
    }

    /// Why a script can't ask for `what` of this object (`None`: it can) -
    /// for an object that stands for something not known yet, where
    /// Python's own rule (every object is true) would give a wrong answer.
    fn refused(&self, _what: &Asked<'_>) -> Option<NativeError> {
        None
    }

    /// The dict key of an object that equals others by its value (two equal
    /// paths are one key); `None`: every object is its own key.
    fn hash_key(&self) -> Option<crate::value::Key> {
        None
    }

    /// `obj.name`; `None`: no such attribute.
    fn get_attr(&self, _name: &str) -> Option<Value> {
        None
    }

    /// `obj.name` for an attribute that is a view of the object itself, so
    /// that writing to it changes the object (`s.loc[k] = v`); asked when
    /// [`Self::get_attr`] has no such attribute. `None`: no such view.
    fn get_view(self: Rc<Self>, _name: &str) -> Option<Value> {
        None
    }

    /// Whether `obj.name` is a method, read without a call, when
    /// [`Self::get_attr`] has no such attribute: `false` makes reading it an
    /// AttributeError, as in Python. The default (every name may be one)
    /// leaves the answer to the call.
    fn has_method(&self, _name: &str) -> bool {
        true
    }

    /// `obj.name = value`; `None`: the attribute can't be set.
    fn set_attr(&self, _name: &str, _value: &Value) -> Option<Result<(), NativeError>> {
        None
    }

    /// `obj.name(args)`; `None`: no such method.
    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        _name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `self op other` (or `other op self` when `reflected`); `None`: not
    /// supported for these operands.
    fn binary_op(
        &self,
        _op: crate::ast::BinOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `self[key]`; `None`: not subscriptable.
    fn get_item(&self, _key: &Value) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `self[lower:upper:step]`; `None`: no slicing.
    fn get_slice(
        &self,
        _lower: Option<i64>,
        _upper: Option<i64>,
        _step: Option<i64>,
    ) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `self[key] = value`; `None`: no item assignment.
    fn set_item(&self, _key: Value, _value: Value) -> Option<Result<(), NativeError>> {
        None
    }

    /// The items `for x in self` goes through; `None`: not iterable.
    fn iter(&self) -> Option<Result<Vec<Value>, NativeError>> {
        None
    }

    /// `len(self)`; `None`: no length.
    fn len(&self) -> Option<usize> {
        None
    }

    /// `-self`, `+self`, `~self`; `None`: not supported.
    fn unary(&self, _op: crate::ast::UnaryOp) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `x in self`; `None`: by iterating.
    fn contains(&self, _x: &Value) -> Option<Result<bool, NativeError>> {
        None
    }

    /// `self op other` for `<`, `<=`, `>`, `>=`, `==`, `!=` (or
    /// `other op self` when `reflected`); `None`: the usual comparison.
    fn compare(
        &self,
        _op: crate::ast::CmpOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        None
    }

    fn as_any(&self) -> &dyn Any;
}

/// What the debugger does after a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugAction {
    /// Run to the next breakpoint.
    Continue,
    /// Pause at the next line of this function (or its caller).
    StepOver,
    /// Pause at the next line, inside a called function too.
    StepInto,
    /// Pause at the next line of the caller (at the top level: continue).
    StepOut,
    /// End the run.
    Stop,
}

/// Why the run paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    Breakpoint,
    Step,
}

/// A pause before a line: what the debugger shows.
pub struct Pause {
    pub line: u32,
    pub reason: PauseReason,
    /// The function paused in (`<script>` at the top level).
    pub function: Rc<str>,
    /// How many calls deep (0 at the top level).
    pub depth: usize,
    /// Which call of one of the script's functions it is
    /// ([`CallFrame::call`]; 0 at the top level).
    pub call: u32,
    /// The names bound where it paused, with their values.
    pub variables: Vec<(Rc<str>, Value)>,
}

/// The program running a script.
pub trait Host {
    /// The text of one `print` call (with its `end`).
    fn print(&mut self, text: &str, line: u32);

    /// Polled every few hundred operations; `true` ends the run.
    fn cancelled(&mut self) -> bool {
        false
    }

    /// The run created `created` bytes of values and reached its limit
    /// ([`Limits::memory_from_host`]): the next limit, or `None` to end it.
    fn more_memory(&mut self, _created: usize) -> Option<usize> {
        None
    }

    /// The run paused before a line (a breakpoint or a step).
    fn pause(&mut self, _pause: &Pause) -> DebugAction {
        DebugAction::Continue
    }

    /// After a pause: the lines to pause before from now on, when they
    /// changed meanwhile (`None`: the same).
    fn stop_lines(&mut self) -> Option<Vec<u32>> {
        None
    }

    /// `a op b` of two native objects, on `line` inside the script's
    /// functions `frames` - for a host that has to know of it; `None`:
    /// [`NativeObject::binary_op`] answers.
    fn binary_op(
        &mut self,
        _op: crate::ast::BinOp,
        _a: &Value,
        _b: &Value,
        _line: u32,
        _frames: &[CallFrame],
    ) -> Option<Result<Value, NativeError>> {
        None
    }

    /// `warnings.warn(text)` on `line` (CPython: to stderr).
    fn warn(&mut self, _text: &str, _line: u32) {}

    /// The bytes of the file at `path` - only where the use allows.
    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, NativeError> {
        Err(no_files(path))
    }

    /// The file at `path` to be read piece by piece (a large table).
    fn open_file<'a>(&'a mut self, path: &str) -> Result<Box<dyn std::io::Read + 'a>, NativeError> {
        Ok(Box::new(std::io::Cursor::new(self.read_file(path)?)))
    }

    /// The table `pd.read_csv(path)` gets without a file - one the host
    /// holds or makes; `None`: it reads the file.
    fn table(&mut self, _path: &str) -> Option<Result<crate::Table, NativeError>> {
        None
    }

    /// Writes (replaces) the file at `path` - only where the use allows.
    fn write_file(&mut self, path: &str, _data: &[u8]) -> Result<(), NativeError> {
        Err(no_files(path))
    }

    /// A plot (`savefig(".png")`): `svg` drawn as a PNG of `width` ×
    /// `height` pixels at `dpi` (the app draws it with resvg and DejaVu
    /// Sans).
    fn render_png(
        &mut self,
        _svg: &str,
        _width: u32,
        _height: u32,
        _dpi: f64,
    ) -> Result<Vec<u8>, NativeError> {
        Err(NativeError::new(
            ExcKind::NotImplementedError,
            "PNG pictures cannot be drawn here - save the figure as .svg",
        ))
    }

    /// Whether `plt.show()` gives its figures to [`Host::show_figure`] (a
    /// chart in the app); else it does nothing.
    fn shows_figures(&self) -> bool {
        false
    }

    /// A figure `plt.show()` shows; the script has closed it then.
    fn show_figure(&mut self, _figure: Figure) {}

    /// What is at `path`: `None` nothing (or not visible to the script).
    fn file_kind(&mut self, _path: &str) -> Option<FileKind> {
        None
    }

    /// The names in the folder at `path`, sorted.
    fn list_dir(&mut self, path: &str) -> Result<Vec<String>, NativeError> {
        Err(no_files(path))
    }

    /// Makes the folder at `path` (and its parents).
    fn make_dir(&mut self, path: &str) -> Result<(), NativeError> {
        Err(no_files(path))
    }

    /// The top-level names and their values when the run ended, with
    /// [`RunOptions::report_globals`] only.
    fn finished(&mut self, _globals: Vec<(Rc<str>, Value)>) {}

    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A drawn figure of `plt.show()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    /// As an SVG document, texts in DejaVu Sans.
    pub svg: String,
    /// In points (1/72 inch).
    pub width: f64,
    pub height: f64,
    /// The figure's own resolution, for a picture in pixels.
    pub dpi: f64,
}

/// A file or a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    File,
    Dir,
}

/// The error of a script without file access (a pipeline script).
pub fn no_files(path: &str) -> NativeError {
    NativeError::new(
        ExcKind::PermissionError,
        format!("no file access in this script: '{path}'"),
    )
}

/// Caps of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// `None`: no cap (export scripts, Q4) - cancelling still works.
    pub max_operations: Option<u64>,
    pub max_call_depth: usize,
    pub max_string_len: usize,
    pub max_collection_len: usize,
    /// Bytes of all the strings and collections the run creates, also those
    /// dropped again (`None`: no cap). The process needs no more for them.
    pub max_memory: Option<usize>,
    /// Past `max_memory` the run goes on as long as the host gives more
    /// ([`Host::more_memory`]).
    pub memory_from_host: bool,
    /// How often (in operations) [`Host::cancelled`] is asked.
    pub cancel_check_every: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_operations: Some(1_000_000),
            max_call_depth: 64,
            max_string_len: 1 << 20,
            max_collection_len: 1_000_000,
            max_memory: Some(64 << 20),
            memory_from_host: false,
            cancel_check_every: 256,
        }
    }
}

impl Limits {
    /// No operation cap; generous sizes (export scripts).
    pub fn unlimited_operations() -> Self {
        Limits {
            max_operations: None,
            max_call_depth: 200,
            max_string_len: 64 << 20,
            max_collection_len: 50_000_000,
            max_memory: None,
            memory_from_host: false,
            cancel_check_every: 256,
        }
    }
}

/// How to run a compiled script.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub limits: Limits,
    /// Lines to pause before (empty: no debugging, no cost).
    pub breakpoints: Vec<u32>,
    /// Pause before the first line (a debugger stepping into the script).
    pub step_first: bool,
    /// What `__name__` is (`"__main__"` only when the script is the
    /// program, never inside the app).
    pub dunder_name: Option<String>,
    /// At the end (also after an error) hand the top-level names to
    /// [`Host::finished`] - a test run's variables.
    pub report_globals: bool,
}
