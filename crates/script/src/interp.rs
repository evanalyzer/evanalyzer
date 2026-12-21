//! # interp
//!
//! The evaluator: walks the resolved syntax tree. Names are slots (no
//! lookup by text at run time), functions get a frame of slots, closures
//! share cells. Exceptions are `Err(Flow::Exc)`; the operation cap,
//! cancelling and the debugger's Stop are `Err(Flow::Fatal)`, which no
//! `try` catches.
//!
//! Every statement counts one operation and asks the host to cancel every
//! few hundred. The debugger's line hook is one `Option` check per
//! statement when no debugger is attached.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::*;
use crate::builtins;
use crate::format;
use crate::host::{
    Args, Asked, CallCtx, CallFrame, DebugAction, Host, Limits, Member, Modules, NativeError,
    Pause, PauseReason, RunOptions,
};
use crate::iter::{ValueIter, range_len};
use crate::memory;
use crate::methods;
use crate::ops;
use crate::span::Span;
use crate::value::{Dict, ExcKind, ExcValue, Function, Set, Ty, Value, ViewKind};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

/// Why a run ended without an exception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FatalKind {
    /// More operations than [`Limits::max_operations`].
    OperationLimit,
    /// More strings and collections than [`Limits::max_memory`].
    MemoryLimit,
    /// Values nested in each other too deeply to print, compare or hash.
    NestingLimit,
    /// [`Host::cancelled`] said so.
    Cancelled,
    /// The debugger's Stop.
    Stopped,
    /// `sys.exit(code)` - 0 is success.
    Exit(i32),
}

/// The error path of the evaluator.
pub(crate) enum Flow {
    /// A Python exception and the line it was raised on (0: not known yet).
    Exc(Rc<ExcValue>, u32),
    Fatal(FatalKind, u32),
}

pub(crate) type R<T> = Result<T, Flow>;

impl From<NativeError> for Flow {
    fn from(e: NativeError) -> Self {
        match e.raised {
            Some(crate::host::Raised::Exc(exc)) => Flow::Exc(exc, 0),
            Some(crate::host::Raised::Fatal(kind)) => Flow::Fatal(kind, 0),
            None => err(e.kind, e.message),
        }
    }
}

impl From<Flow> for NativeError {
    fn from(f: Flow) -> Self {
        match f {
            Flow::Exc(exc, _) => NativeError {
                kind: exc.kind,
                message: exc.message(),
                raised: Some(crate::host::Raised::Exc(exc)),
            },
            Flow::Fatal(kind, _) => NativeError {
                kind: ExcKind::RuntimeError,
                message: String::new(),
                raised: Some(crate::host::Raised::Fatal(kind)),
            },
        }
    }
}

impl crate::host::Calls for Interp<'_> {
    fn host(&mut self) -> &mut dyn Host {
        &mut *self.host
    }

    fn call(&mut self, f: &Value, args: Args) -> Result<Value, NativeError> {
        let span = self.call_span;
        let r = self.call_value(f, args);
        self.call_span = span;
        Ok(r?)
    }

    fn collect(&mut self, v: &Value) -> Result<Vec<Value>, NativeError> {
        Ok(Interp::collect(self, v)?)
    }

    fn limits(&self) -> &Limits {
        &self.limits
    }

    fn frames(&self) -> &[CallFrame] {
        &self.frames
    }
}

/// A Python exception with one message argument.
pub(crate) fn err(kind: ExcKind, message: impl Into<String>) -> Flow {
    let message = message.into();
    let args = if message.is_empty() && kind == ExcKind::StopIteration {
        Vec::new()
    } else {
        vec![Value::Str(Rc::from(message))]
    };
    Flow::Exc(Rc::new(ExcValue { kind, args }), 0)
}

pub(crate) fn type_error(message: impl Into<String>) -> Flow {
    err(ExcKind::TypeError, message)
}

pub(crate) fn value_error(message: impl Into<String>) -> Flow {
    err(ExcKind::ValueError, message)
}

/// A `KeyError` for `key` (its message is the key's repr).
pub(crate) fn key_error(key: Value) -> Flow {
    Flow::Exc(
        Rc::new(ExcValue {
            kind: ExcKind::KeyError,
            args: vec![key],
        }),
        0,
    )
}

/// How a script run failed.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptErrorKind {
    /// An exception nobody caught.
    Exception(ExcKind),
    Fatal(FatalKind),
}

/// A failed run: what, where and why.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptError {
    pub kind: ScriptErrorKind,
    /// The exception's message (`str(e)`).
    pub message: String,
    /// The line it happened on (1-based).
    pub line: u32,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ScriptErrorKind::Exception(k) => {
                if self.message.is_empty() {
                    write!(f, "{}", k.name())
                } else {
                    write!(f, "{}: {}", k.name(), self.message)
                }
            }
            ScriptErrorKind::Fatal(_) => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for ScriptError {}

enum Ctl {
    Normal,
    Break,
    Continue,
    Return(Value),
}

/// One function call's (or the script's) slots.
pub(crate) struct Frame {
    slots: Vec<Value>,
    free: Vec<Rc<RefCell<Value>>>,
    /// `None`: the script's top level.
    def: Option<Rc<FuncDef>>,
}

impl Frame {
    fn new(scope: &Scope, def: Option<Rc<FuncDef>>) -> Frame {
        let mut slots = vec![Value::Unbound; scope.slot_names.len()];
        for &c in &scope.cells {
            slots[c as usize] = Value::Cell(Rc::new(RefCell::new(Value::Unbound)));
        }
        Frame {
            slots,
            free: Vec::new(),
            def,
        }
    }

    fn is_unbound(&self, slot: u32) -> bool {
        match &self.slots[slot as usize] {
            Value::Cell(c) => matches!(*c.borrow(), Value::Unbound),
            v => matches!(v, Value::Unbound),
        }
    }

    fn set(&mut self, slot: u32, v: Value) {
        match &self.slots[slot as usize] {
            Value::Cell(c) => *c.borrow_mut() = v,
            _ => self.slots[slot as usize] = v,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    None,
    Into,
    /// Pause at the next line at this call depth or above.
    Over(usize),
}

struct Debugger {
    breakpoints: Vec<u32>,
    step: Step,
    /// The last statement hooked: (depth, line, statement address).
    last: (usize, u32, usize),
}

pub(crate) struct Interp<'a> {
    pub(crate) host: &'a mut dyn Host,
    modules: &'a Modules,
    code: &'a ModuleCode,
    pub(crate) limits: Limits,
    globals: Vec<Value>,
    ops: u64,
    next_cancel: u64,
    depth: usize,
    /// Exceptions being handled (innermost last), for a bare `raise`.
    handling: Vec<(Rc<ExcValue>, u32)>,
    debug: Option<Box<Debugger>>,
    /// The stack address where the run started (the stack grows down).
    stack_base: usize,
    /// Where the call being made is (for native functions and `print`).
    pub(crate) call_span: Span,
    /// The line of the statement running.
    line: u32,
    /// The script's functions running, outermost first.
    frames: Vec<CallFrame>,
    /// How many of its functions the script has called.
    calls: u32,
}

/// Stack an interpreter run may use for nested calls: a guard below the
/// call-depth limit, so a script never overflows a thread's stack (2 MB
/// on spawned threads, 1 MB on Windows' main thread).
const STACK_BUDGET: usize = 512 * 1024;

#[inline(always)]
fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

/// Runs a resolved script.
pub(crate) fn run(
    code: &ModuleCode,
    host: &mut dyn Host,
    modules: &Modules,
    options: &RunOptions,
) -> Result<(), ScriptError> {
    let _memory = memory::start(options.limits.max_memory, options.limits.memory_from_host);
    let mut globals = vec![Value::Unbound; code.globals.len()];
    globals[0] = Value::str(options.dunder_name.as_deref().unwrap_or("__script__"));
    let debug = (!options.breakpoints.is_empty() || options.step_first).then(|| {
        Box::new(Debugger {
            breakpoints: options.breakpoints.clone(),
            step: if options.step_first {
                Step::Into
            } else {
                Step::None
            },
            last: (usize::MAX, 0, 0),
        })
    });
    let mut it = Interp {
        host,
        modules,
        code,
        limits: options.limits.clone(),
        globals,
        ops: 0,
        next_cancel: options.limits.cancel_check_every.max(1),
        depth: 0,
        handling: Vec::new(),
        debug,
        stack_base: stack_address(),
        call_span: Span::default(),
        line: 0,
        frames: Vec::new(),
        calls: 0,
    };
    let mut frame = Frame::new(&code.scope, None);
    let result = it.exec_block(&mut frame, &code.body);
    if options.report_globals {
        let globals = it.variables(&frame);
        it.host.finished(globals);
    }
    match result {
        Ok(_) => Ok(()),
        Err(Flow::Exc(e, line)) => Err(ScriptError {
            kind: ScriptErrorKind::Exception(e.kind),
            message: e.message(),
            line,
        }),
        Err(Flow::Fatal(kind, line)) => Err(ScriptError {
            kind: ScriptErrorKind::Fatal(kind),
            message: match kind {
                FatalKind::OperationLimit => format!(
                    "the script did more than {} operations (an endless loop?)",
                    it.limits.max_operations.unwrap_or(0)
                ),
                FatalKind::NestingLimit => {
                    "the script's values are nested too deeply (lists in lists in lists ...)"
                        .to_string()
                }
                FatalKind::MemoryLimit if it.limits.memory_from_host => {
                    "the script needs more memory than the computer has left".to_string()
                }
                FatalKind::MemoryLimit => format!(
                    "the script's lists and texts need more than {} MB",
                    it.limits.max_memory.unwrap_or(0) >> 20
                ),
                FatalKind::Cancelled => "cancelled".to_string(),
                FatalKind::Stopped => "stopped in the debugger".to_string(),
                FatalKind::Exit(code) => format!("exit code {code}"),
            },
            line,
        }),
    }
}

fn with_line(e: Flow, line: u32) -> Flow {
    match e {
        Flow::Exc(x, 0) => Flow::Exc(x, line),
        Flow::Fatal(k, 0) => Flow::Fatal(k, line),
        other => other,
    }
}

fn not_iterable(v: &Value) -> Flow {
    type_error(format!("'{}' object is not iterable", v.type_name()))
}

/// The `(start, step, count)` of a slice over `len` items, as CPython
/// adjusts the indices.
pub(crate) fn slice_indices(
    len: usize,
    lower: Option<i64>,
    upper: Option<i64>,
    step: Option<i64>,
) -> R<(i64, i64, usize)> {
    let step = step.unwrap_or(1);
    if step == 0 {
        return Err(value_error("slice step cannot be zero"));
    }
    let len = len as i128;
    let step_i = step as i128;
    let adjust = |v: Option<i64>, default: i128| -> i128 {
        match v {
            None => default,
            Some(v) => {
                let mut v = v as i128;
                if v < 0 {
                    v += len;
                    if v < 0 {
                        v = if step_i < 0 { -1 } else { 0 };
                    }
                } else if v >= len {
                    v = if step_i < 0 { len - 1 } else { len };
                }
                v
            }
        }
    };
    let start = adjust(lower, if step_i < 0 { len - 1 } else { 0 });
    let stop = adjust(upper, if step_i < 0 { -1 } else { len });
    let count = if step_i < 0 {
        if stop < start {
            (start - stop - 1) / (-step_i) + 1
        } else {
            0
        }
    } else if start < stop {
        (stop - start - 1) / step_i + 1
    } else {
        0
    };
    Ok((start as i64, step, count as usize))
}

/// `items[i]` with a negative index counting from the end.
fn norm_index(i: i64, len: usize) -> Option<usize> {
    let i = if i < 0 { i + len as i64 } else { i };
    (i >= 0 && (i as usize) < len).then_some(i as usize)
}

fn index_of(v: &Value, what: &str) -> R<i64> {
    v.as_int().ok_or_else(|| {
        type_error(if what == "string" {
            format!("string indices must be integers, not '{}'", v.type_name())
        } else {
            format!(
                "{what} indices must be integers or slices, not {}",
                v.type_name()
            )
        })
    })
}

/// The `i`-th character of `s`.
fn char_at(s: &str, i: i64) -> Option<Value> {
    if s.is_ascii() {
        let idx = norm_index(i, s.len())?;
        return Some(Value::str(&s[idx..idx + 1]));
    }
    let n = s.chars().count();
    let idx = norm_index(i, n)?;
    s.chars()
        .nth(idx)
        .map(|c| Value::str(c.encode_utf8(&mut [0u8; 4])))
}

fn slice_items<T: Clone>(items: &[T], start: i64, step: i64, count: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(count);
    let mut i = start;
    for _ in 0..count {
        out.push(items[i as usize].clone());
        i += step;
    }
    out
}

/// `x` as a Python "ascii()" string: the repr with non-ASCII escaped.
pub(crate) fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let n = c as u32;
        if n < 128 {
            out.push(c);
        } else if n < 0x100 {
            out.push_str(&format!("\\x{n:02x}"));
        } else if n < 0x10000 {
            out.push_str(&format!("\\u{n:04x}"));
        } else {
            out.push_str(&format!("\\U{n:08x}"));
        }
    }
    out
}

/// `isinstance(v, t)` for one type.
pub(crate) fn is_instance(v: &Value, t: &Ty) -> bool {
    let vt = v.ty();
    match (t, &vt) {
        (Ty::Int, Ty::Bool) => true,
        (Ty::Exc(k), Ty::Exc(vk)) => vk.is_subclass(*k),
        _ => vt == *t,
    }
}

fn takes_slices(v: &Value) -> bool {
    matches!(v, Value::Object(o) if o.takes_slices())
}

impl Interp<'_> {
    // ------------------------------------------------------------ bookkeeping

    #[inline]
    fn tick(&mut self) -> R<()> {
        self.within_memory()?;
        self.count()
    }

    #[inline]
    fn count(&mut self) -> R<()> {
        self.ops += 1;
        if let Some(max) = self.limits.max_operations
            && self.ops > max
        {
            return Err(Flow::Fatal(FatalKind::OperationLimit, 0));
        }
        if self.ops >= self.next_cancel {
            self.next_cancel += self.limits.cancel_check_every.max(1);
            if self.host.cancelled() {
                return Err(Flow::Fatal(FatalKind::Cancelled, 0));
            }
        }
        Ok(())
    }

    /// One more call fits on the stack.
    #[inline]
    fn check_stack(&self) -> R<()> {
        if self.depth >= self.limits.max_call_depth
            || self.stack_base.saturating_sub(stack_address()) > STACK_BUDGET
        {
            return Err(err(
                ExcKind::RecursionError,
                "maximum recursion depth exceeded",
            ));
        }
        Ok(())
    }

    /// Ends the run once it created more than it may
    /// ([`Limits::max_memory`]).
    #[inline]
    fn within_memory(&mut self) -> R<()> {
        if memory::exceeded() {
            return self.over_memory();
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn over_memory(&mut self) -> R<()> {
        if memory::too_deep() {
            return Err(Flow::Fatal(FatalKind::NestingLimit, 0));
        }
        if self.limits.memory_from_host
            && let Some(created) = memory::created()
            && let Some(limit) = self.host.more_memory(created)
        {
            memory::raise_limit(limit.max(created));
            return Ok(());
        }
        Err(Flow::Fatal(FatalKind::MemoryLimit, 0))
    }

    /// The debugger's look at a line about to run.
    #[cold]
    #[inline(never)]
    fn debug_hook(&mut self, f: &Frame, line: u32, stmt: usize) -> R<()> {
        let depth = self.depth;
        let dbg = self.debug.as_mut().expect("only called with a debugger");
        // Several statements on one line pause once.
        let same_line = dbg.last.0 == depth && dbg.last.1 == line && dbg.last.2 != stmt;
        dbg.last = (depth, line, stmt);
        if same_line {
            return Ok(());
        }
        let reason = if match dbg.step {
            Step::Into => true,
            Step::Over(d) => depth <= d,
            Step::None => false,
        } {
            PauseReason::Step
        } else if dbg.breakpoints.contains(&line) {
            PauseReason::Breakpoint
        } else {
            return Ok(());
        };
        let pause = Pause {
            line,
            reason,
            function: f
                .def
                .as_ref()
                .map_or_else(|| Rc::from("<script>"), |d| d.name.clone()),
            depth,
            call: self.frames.last().map_or(0, |f| f.call),
            variables: self.variables(f),
        };
        let action = self.host.pause(&pause);
        let lines = self.host.stop_lines();
        let dbg = self.debug.as_mut().expect("only called with a debugger");
        if let Some(lines) = lines {
            dbg.breakpoints = lines;
        }
        dbg.step = match action {
            DebugAction::Continue => Step::None,
            DebugAction::StepOver => Step::Over(depth),
            DebugAction::StepInto => Step::Into,
            DebugAction::StepOut if depth == 0 => Step::None,
            DebugAction::StepOut => Step::Over(depth - 1),
            DebugAction::Stop => return Err(Flow::Fatal(FatalKind::Stopped, line)),
        };
        Ok(())
    }

    /// The names bound in `f` (and the globals at the top level).
    fn variables(&self, f: &Frame) -> Vec<(Rc<str>, Value)> {
        let shown = |v: &Value| match v {
            Value::Unbound | Value::Module(_) => None,
            Value::Cell(c) => {
                let v = c.borrow().clone();
                (!matches!(v, Value::Unbound)).then_some(v)
            }
            v => Some(v.clone()),
        };
        let mut out = Vec::new();
        let names = match &f.def {
            Some(d) => &d.scope.slot_names,
            None => &self.code.scope.slot_names,
        };
        for (n, v) in names.iter().zip(&f.slots) {
            if let Some(v) = shown(v) {
                out.push((n.clone(), v));
            }
        }
        if let Some(d) = &f.def {
            for (n, c) in d.scope.free_names.iter().zip(&f.free) {
                if let Some(v) = shown(&c.borrow()) {
                    out.push((n.clone(), v));
                }
            }
        } else {
            for (n, v) in self.code.globals.iter().zip(&self.globals) {
                if &**n == "__name__" || matches!(v, Value::Function(_) | Value::Native(_)) {
                    continue;
                }
                if let Some(v) = shown(v) {
                    out.push((n.clone(), v));
                }
            }
        }
        out
    }

    // ------------------------------------------------------------ statements

    fn exec_block(&mut self, f: &mut Frame, body: &[Stmt]) -> R<Ctl> {
        for s in body {
            match self.exec_stmt(f, s)? {
                Ctl::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Ctl::Normal)
    }

    fn exec_stmt(&mut self, f: &mut Frame, s: &Stmt) -> R<Ctl> {
        let line = s.span.line;
        self.line = line;
        // (The statement before this one ended within its memory.)
        self.count().map_err(|e| with_line(e, line))?;
        if self.debug.is_some() {
            self.debug_hook(f, line, s as *const Stmt as usize)?;
        }
        // Its last operation may have been one too many: an error of this
        // line, not of the next one.
        self.stmt(f, s)
            .and_then(|ctl| self.within_memory().map(|()| ctl))
            .map_err(|e| {
                let e = if memory::too_deep() {
                    // Whatever the value nested too deeply led to.
                    Flow::Fatal(FatalKind::NestingLimit, 0)
                } else {
                    e
                };
                with_line(e, line)
            })
    }

    // The dispatchers stay small: every arm with temporaries is a function
    // of its own, so a nested call costs little stack (debug builds give
    // each arm's temporaries their own slots).
    fn stmt(&mut self, f: &mut Frame, s: &Stmt) -> R<Ctl> {
        match &s.kind {
            StmtKind::Expr(e) => self.expr_stmt(f, e),
            StmtKind::Assign { targets, value } => self.assign_stmt(f, targets, value),
            StmtKind::AugAssign { target, op, value } => self.aug_assign(f, target, *op, value),
            StmtKind::AnnAssign { target, value } => match value {
                Some(v) => self.assign_stmt(f, std::slice::from_ref(target), v),
                None => Ok(Ctl::Normal),
            },
            StmtKind::Pass => Ok(Ctl::Normal),
            StmtKind::Break => Ok(Ctl::Break),
            StmtKind::Continue => Ok(Ctl::Continue),
            StmtKind::Return(v) => self.return_stmt(f, v.as_ref()),
            StmtKind::Raise { exc, cause } => self.raise(f, exc.as_ref(), cause.as_ref()),
            StmtKind::Del(targets) => self.del_stmt(f, targets),
            StmtKind::Assert { test, msg } => self.assert_stmt(f, test, msg.as_ref()),
            StmtKind::Import(aliases) => self.import(f, aliases),
            StmtKind::ImportFrom {
                module,
                names,
                star,
            } => self.import_from(f, module, names, *star),
            StmtKind::If { test, body, orelse } => self.if_stmt(f, test, body, orelse),
            StmtKind::While { test, body, orelse } => self.while_stmt(f, s, test, body, orelse),
            StmtKind::For {
                target,
                iter,
                body,
                orelse,
            } => self.for_stmt(f, s, target, iter, body, orelse),
            StmtKind::Try {
                body,
                handlers,
                orelse,
                finalbody,
            } => self.try_stmt(f, body, handlers, orelse, finalbody),
            StmtKind::With { items, .. } => self.with_stmt(f, items),
            StmtKind::FunctionDef { name, def } => self.def_stmt(f, name, def),
        }
    }

    fn expr_stmt(&mut self, f: &mut Frame, e: &Expr) -> R<Ctl> {
        self.eval(f, e)?;
        Ok(Ctl::Normal)
    }

    fn del_stmt(&mut self, f: &mut Frame, targets: &[Expr]) -> R<Ctl> {
        for t in targets {
            self.delete(f, t)?;
        }
        Ok(Ctl::Normal)
    }

    fn def_stmt(&mut self, f: &mut Frame, name: &Name, def: &Rc<FuncDef>) -> R<Ctl> {
        let v = self.make_function(f, def)?;
        self.store(f, name, v);
        Ok(Ctl::Normal)
    }

    fn assign_stmt(&mut self, f: &mut Frame, targets: &[Expr], value: &Expr) -> R<Ctl> {
        let v = self.eval(f, value)?;
        if let [t] = targets {
            self.assign(f, t, v)?;
        } else {
            for t in targets {
                self.assign(f, t, v.clone())?;
            }
        }
        Ok(Ctl::Normal)
    }

    fn return_stmt(&mut self, f: &mut Frame, v: Option<&Expr>) -> R<Ctl> {
        Ok(Ctl::Return(match v {
            Some(e) => self.eval(f, e)?,
            None => Value::None,
        }))
    }

    fn assert_stmt(&mut self, f: &mut Frame, test: &Expr, msg: Option<&Expr>) -> R<Ctl> {
        if self.eval(f, test)?.truth()? {
            return Ok(Ctl::Normal);
        }
        let args = match msg {
            Some(m) => vec![self.eval(f, m)?],
            None => Vec::new(),
        };
        Err(Flow::Exc(
            Rc::new(ExcValue {
                kind: ExcKind::AssertionError,
                args,
            }),
            0,
        ))
    }

    fn import(&mut self, f: &mut Frame, aliases: &[Alias]) -> R<Ctl> {
        for a in aliases {
            let (name, module) = match (&a.asname, &a.bind) {
                (Some(n), _) => (n, self.module_value(&a.name)?),
                (None, Some(n)) => (n, self.module_value(&n.id)?),
                (None, None) => continue,
            };
            self.store(f, name, module);
        }
        Ok(Ctl::Normal)
    }

    fn if_stmt(&mut self, f: &mut Frame, test: &Expr, body: &[Stmt], orelse: &[Stmt]) -> R<Ctl> {
        if self.eval(f, test)?.truth()? {
            self.exec_block(f, body)
        } else {
            self.exec_block(f, orelse)
        }
    }

    fn while_stmt(
        &mut self,
        f: &mut Frame,
        s: &Stmt,
        test: &Expr,
        body: &[Stmt],
        orelse: &[Stmt],
    ) -> R<Ctl> {
        let mut first = true;
        loop {
            if !first && self.debug.is_some() {
                self.debug_hook(f, s.span.line, s as *const Stmt as usize)?;
            }
            first = false;
            if !self.eval(f, test)?.truth()? {
                return self.exec_block(f, orelse);
            }
            match self.exec_block(f, body)? {
                Ctl::Break => return Ok(Ctl::Normal),
                Ctl::Return(v) => return Ok(Ctl::Return(v)),
                Ctl::Normal | Ctl::Continue => {}
            }
        }
    }

    fn for_stmt(
        &mut self,
        f: &mut Frame,
        s: &Stmt,
        target: &Expr,
        iter: &Expr,
        body: &[Stmt],
        orelse: &[Stmt],
    ) -> R<Ctl> {
        let v = self.eval(f, iter)?;
        let mut it = self.iter_of(&v)?;
        let mut first = true;
        loop {
            let Some(item) = self.next(&mut it)? else {
                return self.exec_block(f, orelse);
            };
            if !first {
                if self.debug.is_some() {
                    self.debug_hook(f, s.span.line, s as *const Stmt as usize)?;
                }
                self.tick()?;
            }
            first = false;
            self.assign(f, target, item)?;
            match self.exec_block(f, body)? {
                Ctl::Break => return Ok(Ctl::Normal),
                Ctl::Return(v) => return Ok(Ctl::Return(v)),
                Ctl::Normal | Ctl::Continue => {}
            }
        }
    }

    fn with_stmt(&mut self, f: &mut Frame, items: &[(Expr, Option<Expr>)]) -> R<Ctl> {
        let v = self.eval(f, &items[0].0)?;
        Err(type_error(format!(
            "'{}' object does not support the context manager protocol",
            v.type_name()
        )))
    }

    fn raise(&mut self, f: &mut Frame, exc: Option<&Expr>, cause: Option<&Expr>) -> R<Ctl> {
        let Some(e) = exc else {
            return match self.handling.last() {
                Some((e, line)) => Err(Flow::Exc(e.clone(), *line)),
                None => Err(err(ExcKind::RuntimeError, "No active exception to reraise")),
            };
        };
        let v = self.eval(f, e)?;
        if let Some(c) = cause {
            self.eval(f, c)?;
        }
        let ev = match &v {
            Value::Exception(e) => e.clone(),
            Value::Type(t) => match &**t {
                Ty::Exc(k) => Rc::new(ExcValue {
                    kind: *k,
                    args: Vec::new(),
                }),
                _ => return Err(type_error("exceptions must derive from BaseException")),
            },
            _ => return Err(type_error("exceptions must derive from BaseException")),
        };
        Err(Flow::Exc(ev, 0))
    }

    fn exc_matches(&self, e: &ExcValue, class: &Value) -> R<bool> {
        match class {
            Value::Type(t) => match &**t {
                Ty::Exc(k) => Ok(e.kind.is_subclass(*k)),
                _ => Err(type_error(
                    "catching classes that do not inherit from BaseException is not allowed",
                )),
            },
            Value::Tuple(items) => {
                for c in items.iter() {
                    if self.exc_matches(e, c)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            _ => Err(type_error(
                "catching classes that do not inherit from BaseException is not allowed",
            )),
        }
    }

    fn try_stmt(
        &mut self,
        f: &mut Frame,
        body: &[Stmt],
        handlers: &[Handler],
        orelse: &[Stmt],
        finalbody: &[Stmt],
    ) -> R<Ctl> {
        let r = match self.exec_block(f, body) {
            Err(Flow::Exc(e, line)) => self.handle(f, e, line, handlers),
            Ok(Ctl::Normal) => self.exec_block(f, orelse),
            other => other,
        };
        if finalbody.is_empty() || matches!(r, Err(Flow::Fatal(..))) {
            return r;
        }
        match self.exec_block(f, finalbody)? {
            Ctl::Normal => r,
            other => Ok(other),
        }
    }

    fn handle(
        &mut self,
        f: &mut Frame,
        e: Rc<ExcValue>,
        line: u32,
        handlers: &[Handler],
    ) -> R<Ctl> {
        for h in handlers {
            if let Some(k) = &h.kind {
                // An error in the except clause is one of its own line.
                let matches = self
                    .eval(f, k)
                    .and_then(|class| self.exc_matches(&e, &class))
                    .map_err(|x| with_line(x, h.span.line))?;
                if !matches {
                    continue;
                }
            }
            if let Some(n) = &h.name {
                self.store(f, n, Value::Exception(e.clone()));
            }
            self.handling.push((e.clone(), line));
            let r = self.exec_block(f, &h.body);
            self.handling.pop();
            if let Some(n) = &h.name {
                self.store(f, n, Value::Unbound);
            }
            return r;
        }
        Err(Flow::Exc(e, line))
    }

    fn module_value(&self, name: &str) -> R<Value> {
        if let Some(m) = self.modules.get(name) {
            return Ok(Value::Module(m.clone()));
        }
        if self.modules.exists(name) {
            return Ok(Value::Module(Rc::new(crate::host::ModuleDef::new(name))));
        }
        Err(err(
            ExcKind::ModuleNotFoundError,
            format!("No module named '{name}'"),
        ))
    }

    fn import_from(
        &mut self,
        f: &mut Frame,
        module: &Rc<str>,
        names: &[Alias],
        star: bool,
    ) -> R<Ctl> {
        let m = self.module_value(module)?;
        let Value::Module(def) = &m else {
            unreachable!()
        };
        if star {
            for (k, member) in def.members.iter() {
                if k.starts_with('_') {
                    continue;
                }
                if let Some(g) = self.code.globals.iter().position(|n| n == k) {
                    self.globals[g] = match member {
                        Member::Function(nf) => Value::Native(nf.clone()),
                        Member::Value(v) => v.clone(),
                    };
                }
            }
        }
        for a in names {
            let full = format!("{module}.{}", a.name);
            let v = if let Some(sub) = self.modules.get(&full) {
                Value::Module(sub.clone())
            } else {
                def.member_value(&a.name).ok_or_else(|| {
                    err(
                        ExcKind::ImportError,
                        format!("cannot import name '{}' from '{module}'", a.name),
                    )
                })?
            };
            let n = a
                .asname
                .as_ref()
                .or(a.bind.as_ref())
                .expect("parser binds every name");
            self.store(f, n, v);
        }
        Ok(Ctl::Normal)
    }

    fn make_function(&mut self, f: &mut Frame, def: &Rc<FuncDef>) -> R<Value> {
        let mut defaults = Vec::new();
        for p in &def.params.args {
            if let Some(d) = &p.default {
                defaults.push(self.eval(f, d)?);
            }
        }
        let mut kwdefaults = Vec::with_capacity(def.params.kwonly.len());
        for p in &def.params.kwonly {
            kwdefaults.push(match &p.default {
                Some(d) => Some(self.eval(f, d)?),
                None => None,
            });
        }
        let closure = def
            .scope
            .free
            .iter()
            .map(|r| match *r {
                Res::Cell(s) => match &f.slots[s as usize] {
                    Value::Cell(c) => c.clone(),
                    _ => unreachable!("the resolver made slot {s} a cell"),
                },
                Res::Free(i) => f.free[i as usize].clone(),
                _ => unreachable!("free variables come from cells"),
            })
            .collect();
        Ok(Value::Function(Rc::new(Function {
            def: def.clone(),
            defaults,
            kwdefaults,
            closure,
        })))
    }

    // ------------------------------------------------------------ names

    fn store(&mut self, f: &mut Frame, n: &Name, v: Value) {
        match n.res {
            Res::Local(s) => f.slots[s as usize] = v,
            Res::Cell(s) => f.set(s, v),
            Res::Free(i) => *f.free[i as usize].borrow_mut() = v,
            Res::Global(g) => self.globals[g as usize] = v,
            Res::Builtin(_) | Res::Unresolved => unreachable!("not a store target: {}", n.id),
        }
    }

    /// A value's last use: moved out of its slot, so the callee holds the
    /// only reference (the assignment rebinds the name right after).
    fn take(&mut self, f: &mut Frame, n: &Name) -> R<Value> {
        let slot = match n.res {
            Res::Local(s) => &mut f.slots[s as usize],
            Res::Global(g) => &mut self.globals[g as usize],
            _ => return self.load(f, n),
        };
        if matches!(slot, Value::Unbound) {
            return self.load(f, n);
        }
        Ok(std::mem::replace(slot, Value::Unbound))
    }

    fn load(&self, f: &Frame, n: &Name) -> R<Value> {
        let v = match n.res {
            Res::Local(s) => f.slots[s as usize].clone(),
            Res::Cell(s) => match &f.slots[s as usize] {
                Value::Cell(c) => c.borrow().clone(),
                other => other.clone(),
            },
            Res::Free(i) => {
                let v = f.free[i as usize].borrow().clone();
                if matches!(v, Value::Unbound) {
                    return Err(err(
                        ExcKind::NameError,
                        format!(
                            "cannot access free variable '{}' where it is not associated with a value in enclosing scope",
                            n.id
                        ),
                    ));
                }
                return Ok(v);
            }
            Res::Global(g) => {
                let v = self.globals[g as usize].clone();
                if matches!(v, Value::Unbound) {
                    return Err(err(
                        ExcKind::NameError,
                        format!("name '{}' is not defined", n.id),
                    ));
                }
                return Ok(v);
            }
            Res::Builtin(b) => return Ok(builtins::value(b)),
            Res::Unresolved => {
                return Err(err(
                    ExcKind::NameError,
                    format!("name '{}' is not defined", n.id),
                ));
            }
        };
        if matches!(v, Value::Unbound) {
            return Err(if f.def.is_some() {
                err(
                    ExcKind::UnboundLocalError,
                    format!(
                        "cannot access local variable '{}' where it is not associated with a value",
                        n.id
                    ),
                )
            } else {
                err(
                    ExcKind::NameError,
                    format!("name '{}' is not defined", n.id),
                )
            });
        }
        Ok(v)
    }

    // ------------------------------------------------------------ targets

    fn assign(&mut self, f: &mut Frame, t: &Expr, v: Value) -> R<()> {
        match &t.kind {
            ExprKind::Name(n) => {
                self.store(f, n, v);
                Ok(())
            }
            ExprKind::Tuple(items) | ExprKind::List(items) => self.unpack(f, items, v),
            ExprKind::Subscript { value, index } => {
                let c = self.eval(f, value)?;
                if let ExprKind::Slice { lower, upper, step } = &index.kind
                    && !takes_slices(&c)
                {
                    let (l, u, s) = self.slice_bounds(f, lower, upper, step)?;
                    return self.set_slice(&c, l, u, s, v);
                }
                let i = self.eval(f, index)?;
                self.set_item(&c, i, v)
            }
            ExprKind::Attribute { value, attr } => {
                let o = self.eval(f, value)?;
                if let Value::Object(object) = &o
                    && let Some(set) = object.set_attr(attr, &v)
                {
                    return set.map_err(Into::into);
                }
                Err(err(
                    ExcKind::AttributeError,
                    format!(
                        "'{}' object has no attribute '{attr}' and no __dict__ for setting new attributes",
                        o.type_name()
                    ),
                ))
            }
            _ => Err(type_error("cannot assign to this expression")),
        }
    }

    fn unpack(&mut self, f: &mut Frame, targets: &[Expr], v: Value) -> R<()> {
        let items: Vec<Value> = match &v {
            Value::Tuple(t) => t.to_vec(),
            Value::List(l) => l.borrow().clone(),
            Value::Str(_)
            | Value::Dict(_)
            | Value::Set(_)
            | Value::Range(_)
            | Value::DictView(_)
            | Value::Iterator(_) => self.collect(&v)?,
            // A result like SciPy's (`t, p = stats.ttest_ind(a, b)`).
            Value::Object(o) if o.len().is_some() => self.collect(&v)?,
            other => {
                return Err(type_error(format!(
                    "cannot unpack non-iterable {} object",
                    other.type_name()
                )));
            }
        };
        let n = targets.len();
        match targets
            .iter()
            .position(|t| matches!(t.kind, ExprKind::Starred(_)))
        {
            None => {
                if items.len() > n {
                    return Err(value_error(format!(
                        "too many values to unpack (expected {n})"
                    )));
                }
                if items.len() < n {
                    return Err(value_error(format!(
                        "not enough values to unpack (expected {n}, got {})",
                        items.len()
                    )));
                }
                for (t, v) in targets.iter().zip(items) {
                    self.assign(f, t, v)?;
                }
            }
            Some(si) => {
                let after = n - si - 1;
                if items.len() < si + after {
                    return Err(value_error(format!(
                        "not enough values to unpack (expected at least {}, got {})",
                        si + after,
                        items.len()
                    )));
                }
                let mut items = items;
                let tail = items.split_off(items.len() - after);
                let middle = items.split_off(si);
                for (t, v) in targets[..si].iter().zip(items) {
                    self.assign(f, t, v)?;
                }
                let ExprKind::Starred(inner) = &targets[si].kind else {
                    unreachable!()
                };
                self.assign(f, inner, Value::list(middle))?;
                for (t, v) in targets[si + 1..].iter().zip(tail) {
                    self.assign(f, t, v)?;
                }
            }
        }
        Ok(())
    }

    fn delete(&mut self, f: &mut Frame, t: &Expr) -> R<()> {
        match &t.kind {
            ExprKind::Name(n) => {
                self.load(f, n)?;
                self.store(f, n, Value::Unbound);
                Ok(())
            }
            ExprKind::Tuple(items) | ExprKind::List(items) => {
                for i in items {
                    self.delete(f, i)?;
                }
                Ok(())
            }
            ExprKind::Subscript { value, index } => {
                let c = self.eval(f, value)?;
                if let ExprKind::Slice { lower, upper, step } = &index.kind
                    && !takes_slices(&c)
                {
                    let (l, u, s) = self.slice_bounds(f, lower, upper, step)?;
                    return match &c {
                        Value::List(list) => {
                            let mut list = list.borrow_mut();
                            let (start, step, count) = slice_indices(list.len(), l, u, s)?;
                            let mut idx: Vec<usize> = (0..count)
                                .map(|k| (start + k as i64 * step) as usize)
                                .collect();
                            idx.sort_unstable();
                            for i in idx.into_iter().rev() {
                                list.remove(i);
                            }
                            Ok(())
                        }
                        other => Err(no_deletion(other)),
                    };
                }
                let i = self.eval(f, index)?;
                match &c {
                    Value::List(list) => {
                        let idx = index_of(&i, "list")?;
                        let mut list = list.borrow_mut();
                        let len = list.len();
                        let k = norm_index(idx, len).ok_or_else(|| {
                            err(ExcKind::IndexError, "list assignment index out of range")
                        })?;
                        list.remove(k);
                        Ok(())
                    }
                    Value::Dict(d) => {
                        let k = ops::key_of(&i)?;
                        let removed = d.borrow_mut().remove(&k);
                        match removed {
                            Some(_) => Ok(()),
                            None => Err(key_error(i)),
                        }
                    }
                    other => Err(no_deletion(other)),
                }
            }
            _ => Err(type_error("cannot delete this expression")),
        }
    }

    fn aug_assign(&mut self, f: &mut Frame, target: &Expr, op: BinOp, value: &Expr) -> R<Ctl> {
        match &target.kind {
            ExprKind::Name(n) => {
                let old = self.load(f, n)?;
                let rhs = self.eval(f, value)?;
                let new = match self.inplace(op, &old, &rhs)? {
                    Some(v) => v,
                    None => self.binop(op, &old, &rhs)?,
                };
                self.store(f, n, new);
                Ok(Ctl::Normal)
            }
            ExprKind::Subscript { value: cont, index } => {
                let c = self.eval(f, cont)?;
                if let ExprKind::Slice { lower, upper, step } = &index.kind
                    && !takes_slices(&c)
                {
                    let (l, u, s) = self.slice_bounds(f, lower, upper, step)?;
                    let old = self.get_slice(&c, l, u, s)?;
                    let rhs = self.eval(f, value)?;
                    let new = self.binop(op, &old, &rhs)?;
                    self.set_slice(&c, l, u, s, new)?;
                    return Ok(Ctl::Normal);
                }
                let i = self.eval(f, index)?;
                let old = self.get_item(&c, &i)?;
                let rhs = self.eval(f, value)?;
                let new = match self.inplace(op, &old, &rhs)? {
                    Some(v) => v,
                    None => self.binop(op, &old, &rhs)?,
                };
                self.set_item(&c, i, new)?;
                Ok(Ctl::Normal)
            }
            ExprKind::Attribute { value: obj, attr } => {
                let o = self.eval(f, obj)?;
                Err(err(
                    ExcKind::AttributeError,
                    format!("'{}' object attribute '{attr}' is read-only", o.type_name()),
                ))
            }
            _ => Err(type_error("illegal expression for augmented assignment")),
        }
    }

    /// `a op= b` that changes `a` itself (lists, sets, dicts).
    fn inplace(&mut self, op: BinOp, a: &Value, b: &Value) -> R<Option<Value>> {
        match (op, a) {
            (BinOp::Add, Value::List(l)) => {
                let items = self.collect(b)?;
                let mut l = l.borrow_mut();
                ops::check_len(l.len() + items.len(), &self.limits)?;
                memory::items(items.len());
                l.extend(items);
                Ok(Some(a.clone()))
            }
            (BinOp::Mul, Value::List(l)) => {
                let Some(n) = b.as_int() else { return Ok(None) };
                let mut l = l.borrow_mut();
                if n <= 0 {
                    l.clear();
                } else {
                    ops::check_len(l.len().saturating_mul(n as usize), &self.limits)?;
                    memory::items(l.len() * (n as usize - 1));
                    let orig = l.clone();
                    for _ in 1..n {
                        l.extend(orig.iter().cloned());
                    }
                }
                Ok(Some(a.clone()))
            }
            (BinOp::BitOr | BinOp::BitAnd | BinOp::Sub | BinOp::BitXor, Value::Set(s)) => {
                let Some(other) = ops::set_of(b) else {
                    return Ok(None);
                };
                let r = ops::set_op(op, &s.borrow(), &other);
                memory::entries(r.len().saturating_sub(s.borrow().len()));
                *s.borrow_mut() = r;
                Ok(Some(a.clone()))
            }
            (BinOp::BitOr, Value::Dict(d)) => {
                let Value::Dict(other) = b else {
                    return Ok(None);
                };
                let entries: Vec<_> = other
                    .borrow()
                    .map
                    .iter()
                    .map(|(k, e)| (k.clone(), e.clone()))
                    .collect();
                let mut d = d.borrow_mut();
                let before = d.len();
                for (k, (key, v)) in entries {
                    d.insert(k, key, v);
                }
                memory::entries(d.len() - before);
                Ok(Some(a.clone()))
            }
            _ => Ok(None),
        }
    }

    // ------------------------------------------------------------ items

    fn slice_bounds(
        &mut self,
        f: &mut Frame,
        lower: &Option<Box<Expr>>,
        upper: &Option<Box<Expr>>,
        step: &Option<Box<Expr>>,
    ) -> R<(Option<i64>, Option<i64>, Option<i64>)> {
        let mut bound = |this: &mut Self, e: &Option<Box<Expr>>| -> R<Option<i64>> {
            match e {
                None => Ok(None),
                Some(e) => match this.eval(f, e)? {
                    Value::None => Ok(None),
                    v => v.as_int().map(Some).ok_or_else(|| {
                        type_error(
                            "slice indices must be integers or None or have an __index__ method",
                        )
                    }),
                },
            }
        };
        let l = bound(self, lower)?;
        let u = bound(self, upper)?;
        let s = bound(self, step)?;
        Ok((l, u, s))
    }

    pub(crate) fn get_slice(
        &self,
        v: &Value,
        l: Option<i64>,
        u: Option<i64>,
        s: Option<i64>,
    ) -> R<Value> {
        if let Value::Object(o) = v
            && let Some(r) = o.get_slice(l, u, s)
        {
            return Ok(r?);
        }
        match v {
            Value::List(list) => {
                let list = list.borrow();
                let (start, step, count) = slice_indices(list.len(), l, u, s)?;
                Ok(Value::list(slice_items(&list, start, step, count)))
            }
            Value::Tuple(t) => {
                let (start, step, count) = slice_indices(t.len(), l, u, s)?;
                Ok(Value::tuple(slice_items(t, start, step, count)))
            }
            Value::Str(text) => {
                if text.is_ascii() {
                    let (start, step, count) = slice_indices(text.len(), l, u, s)?;
                    if step == 1 {
                        let a = start as usize;
                        return Ok(Value::str(&text[a..a + count]));
                    }
                    let bytes = slice_items(text.as_bytes(), start, step, count);
                    return Ok(Value::str(&String::from_utf8(bytes).expect("ascii")));
                }
                let chars: Vec<char> = text.chars().collect();
                let (start, step, count) = slice_indices(chars.len(), l, u, s)?;
                Ok(Value::str(
                    &slice_items(&chars, start, step, count)
                        .into_iter()
                        .collect::<String>(),
                ))
            }
            Value::Range(r) => {
                let (a, _, c) = **r;
                let len = range_len(r.0, r.1, r.2) as usize;
                let (start, step, count) = slice_indices(len, l, u, s)?;
                let new_start = a + start * c;
                let new_step = c * step;
                let new_stop = new_start + count as i64 * new_step;
                Ok(Value::Range(Rc::new((new_start, new_stop, new_step))))
            }
            other => Err(type_error(format!(
                "'{}' object is not subscriptable",
                other.type_name()
            ))),
        }
    }

    pub(crate) fn get_item(&self, v: &Value, i: &Value) -> R<Value> {
        match v {
            Value::List(list) => {
                let idx = index_of(i, "list")?;
                let list = list.borrow();
                norm_index(idx, list.len())
                    .map(|k| list[k].clone())
                    .ok_or_else(|| err(ExcKind::IndexError, "list index out of range"))
            }
            Value::Tuple(t) => {
                let idx = index_of(i, "tuple")?;
                norm_index(idx, t.len())
                    .map(|k| t[k].clone())
                    .ok_or_else(|| err(ExcKind::IndexError, "tuple index out of range"))
            }
            Value::Str(s) => {
                let idx = index_of(i, "string")?;
                char_at(s, idx).ok_or_else(|| err(ExcKind::IndexError, "string index out of range"))
            }
            Value::Range(r) => {
                let idx = index_of(i, "range")?;
                let len = range_len(r.0, r.1, r.2) as usize;
                norm_index(idx, len)
                    .map(|k| Value::Int(r.0 + k as i64 * r.2))
                    .ok_or_else(|| err(ExcKind::IndexError, "range object index out of range"))
            }
            Value::Dict(d) => {
                let k = ops::key_of(i)?;
                d.borrow()
                    .get(&k)
                    .cloned()
                    .ok_or_else(|| key_error(i.clone()))
            }
            Value::Object(o) if let Some(r) = o.get_item(i) => Ok(r?),
            other => Err(type_error(format!(
                "'{}' object is not subscriptable",
                other.type_name()
            ))),
        }
    }

    fn set_item(&mut self, c: &Value, i: Value, v: Value) -> R<()> {
        match c {
            Value::List(list) => {
                let idx = index_of(&i, "list")?;
                let mut list = list.borrow_mut();
                let len = list.len();
                let k = norm_index(idx, len).ok_or_else(|| {
                    err(ExcKind::IndexError, "list assignment index out of range")
                })?;
                list[k] = v;
                Ok(())
            }
            Value::Dict(d) => {
                let k = ops::key_of(&i)?;
                let mut d = d.borrow_mut();
                d.insert(k, i, v);
                ops::check_len(d.len(), &self.limits)?;
                Ok(())
            }
            Value::Object(o) if let Some(r) = o.set_item(i.clone(), v.clone()) => Ok(r?),
            other => Err(type_error(format!(
                "'{}' object does not support item assignment",
                other.type_name()
            ))),
        }
    }

    fn set_slice(
        &mut self,
        c: &Value,
        l: Option<i64>,
        u: Option<i64>,
        s: Option<i64>,
        v: Value,
    ) -> R<()> {
        let Value::List(list) = c else {
            return Err(type_error(format!(
                "'{}' object does not support item assignment",
                c.type_name()
            )));
        };
        let items = self
            .collect(&v)
            .map_err(|_| type_error("must assign iterable to extended slice"))?;
        let mut list = list.borrow_mut();
        let len = list.len();
        let (start, step, count) = slice_indices(len, l, u, s)?;
        if s.unwrap_or(1) == 1 {
            let a = start as usize;
            let b = (a + count).max(a);
            ops::check_len(len - (b - a) + items.len(), &self.limits)?;
            memory::items(items.len().saturating_sub(b - a));
            list.splice(a..b, items);
            return Ok(());
        }
        if items.len() != count {
            return Err(value_error(format!(
                "attempt to assign sequence of size {} to extended slice of size {count}",
                items.len()
            )));
        }
        let mut i = start;
        for item in items {
            list[i as usize] = item;
            i += step;
        }
        Ok(())
    }

    // ------------------------------------------------------------ iteration

    pub(crate) fn iter_of(&mut self, v: &Value) -> R<ValueIter> {
        Ok(match v {
            Value::List(l) => ValueIter::List {
                list: l.clone(),
                i: 0,
            },
            Value::Tuple(t) => ValueIter::Seq {
                items: t.clone(),
                i: 0,
                name: "tuple_iterator",
            },
            Value::Str(s) => ValueIter::Str {
                s: s.clone(),
                pos: 0,
            },
            Value::Range(r) => ValueIter::range(r.0, r.1, r.2),
            Value::Dict(d) => ValueIter::seq(d.borrow().keys(), "dict_keyiterator"),
            Value::Set(s) => ValueIter::seq(s.borrow().items(), "set_iterator"),
            Value::DictView(view) => {
                let d = view.1.borrow();
                match view.0 {
                    ViewKind::Keys => ValueIter::seq(d.keys(), "dict_keyiterator"),
                    ViewKind::Values => ValueIter::seq(d.values(), "dict_valueiterator"),
                    ViewKind::Items => ValueIter::seq(d.items(), "dict_itemiterator"),
                }
            }
            Value::Iterator(_) => ValueIter::Shared(v.clone()),
            Value::Object(o) if let Some(items) = o.iter() => ValueIter::seq(items?, "iterator"),
            other => return Err(not_iterable(other)),
        })
    }

    /// The next item; `None` at the end.
    pub(crate) fn next(&mut self, it: &mut ValueIter) -> R<Option<Value>> {
        if let Some(v) = it.next_simple() {
            return Ok(v);
        }
        match it {
            ValueIter::Map { f, inner } => {
                let mut args = Vec::with_capacity(inner.len());
                for i in inner.iter_mut() {
                    match self.next(i)? {
                        Some(v) => args.push(v),
                        None => return Ok(None),
                    }
                }
                let f = f.clone();
                Ok(Some(self.call_value(&f, Args::new(args))?))
            }
            ValueIter::Filter { f, inner } => loop {
                let Some(v) = self.next(inner)? else {
                    return Ok(None);
                };
                let keep = if matches!(f, Value::None) {
                    v.truth()?
                } else {
                    let f = f.clone();
                    self.call_value(&f, Args::new(vec![v.clone()]))?.truth()?
                };
                if keep {
                    return Ok(Some(v));
                }
            },
            ValueIter::Zip(inner) => {
                if inner.is_empty() {
                    return Ok(None);
                }
                let mut items = Vec::with_capacity(inner.len());
                for i in inner.iter_mut() {
                    match self.next(i)? {
                        Some(v) => items.push(v),
                        None => return Ok(None),
                    }
                }
                Ok(Some(Value::tuple(items)))
            }
            ValueIter::Enumerate { i, inner } => match self.next(inner)? {
                Some(v) => {
                    let n = *i;
                    *i += 1;
                    Ok(Some(Value::tuple(vec![Value::Int(n), v])))
                }
                None => Ok(None),
            },
            ValueIter::Shared(shared) => {
                let Value::Iterator(rc) = shared else {
                    return Ok(None);
                };
                // `map` over `map` over ...: one call inside the other.
                self.check_stack()?;
                let rc = rc.clone();
                // Taken out while it runs, so a re-entrant use sees it
                // exhausted instead of a borrow panic.
                let mut inner = std::mem::replace(&mut *rc.borrow_mut(), ValueIter::Done);
                let r = self.next(&mut inner);
                *rc.borrow_mut() = inner;
                r
            }
            _ => unreachable!("next_simple handles the rest"),
        }
    }

    /// All items of an iterable.
    pub(crate) fn collect(&mut self, v: &Value) -> R<Vec<Value>> {
        match v {
            Value::List(l) => Ok(l.borrow().clone()),
            Value::Tuple(t) => Ok(t.to_vec()),
            Value::Dict(d) => Ok(d.borrow().keys()),
            Value::Set(s) => Ok(s.borrow().items()),
            _ => {
                let mut it = self.iter_of(v)?;
                let mut out = Vec::with_capacity(it.size_hint());
                while let Some(x) = self.next(&mut it)? {
                    out.push(x);
                    if out.len() > self.limits.max_collection_len {
                        ops::check_len(out.len(), &self.limits)?;
                    }
                }
                Ok(out)
            }
        }
    }

    fn contains(&mut self, container: &Value, x: &Value) -> R<bool> {
        for v in [container, x] {
            if let Value::Object(o) = v
                && let Some(e) = o.refused(&Asked::Equality)
            {
                return Err(e.into());
            }
        }
        match container {
            Value::Iterator(_) => {
                let mut it = self.iter_of(container)?;
                while let Some(v) = self.next(&mut it)? {
                    if v.is(x) || ops::eq(&v, x) {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Value::Object(o) => match o.contains(x) {
                Some(r) => Ok(r?),
                None => {
                    let items = self.collect(container)?;
                    Ok(items.iter().any(|v| v.is(x) || ops::eq(v, x)))
                }
            },
            _ => Ok(ops::contains(container, x)?),
        }
    }

    // ------------------------------------------------------------ calls

    pub(crate) fn call_value(&mut self, f: &Value, args: Args) -> R<Value> {
        match f {
            Value::Function(func) => self.call_function(func, args),
            Value::Builtin(i) => builtins::call(self, *i, args),
            Value::Type(t) => builtins::construct(self, t, args),
            Value::Native(nf) => self.call_native(nf, args),
            Value::BoundMethod(m) => {
                let (recv, name) = (&m.0, &m.1);
                self.call_method(recv, name, args)
            }
            other => Err(type_error(format!(
                "'{}' object is not callable",
                other.type_name()
            ))),
        }
    }

    fn call_native(&mut self, nf: &crate::host::NativeFunction, args: Args) -> R<Value> {
        self.tick()?;
        let span = self.call_span;
        let mut ctx = CallCtx { calls: self, span };
        Ok((nf.f)(&mut ctx, args)?)
    }

    pub(crate) fn call_method(&mut self, recv: &Value, name: &str, args: Args) -> R<Value> {
        match recv {
            Value::Object(o) => {
                if let Some(e) = o.refused(&Asked::Attribute(name)) {
                    return Err(e.into());
                }
                let o = o.clone();
                let span = self.call_span;
                let mut ctx = CallCtx { calls: self, span };
                match o.call_method(&mut ctx, name, args.clone()) {
                    Some(r) => Ok(r?),
                    None => {
                        let attr = self.get_attr(recv, name)?;
                        if matches!(attr, Value::BoundMethod(_)) {
                            return Err(self.no_attr(recv, name));
                        }
                        self.call_value(&attr, args)
                    }
                }
            }
            Value::Module(_) | Value::Exception(_) | Value::Type(_) => {
                let attr = self.get_attr(recv, name)?;
                self.call_value(&attr, args)
            }
            _ => methods::call(self, recv, name, args),
        }
    }

    fn no_attr(&self, v: &Value, name: &str) -> Flow {
        let msg = match v {
            Value::Module(m) => format!("module '{}' has no attribute '{name}'", m.name),
            Value::Type(t) => format!("type object '{}' has no attribute '{name}'", t.name()),
            other => format!("'{}' object has no attribute '{name}'", other.type_name()),
        };
        err(ExcKind::AttributeError, msg)
    }

    pub(crate) fn get_attr(&self, v: &Value, name: &str) -> R<Value> {
        match v {
            Value::Module(m) => {
                if let Some(x) = m.member_value(name) {
                    return Ok(x);
                }
                let full = format!("{}.{name}", m.name);
                if let Some(sub) = self.modules.get(&full) {
                    return Ok(Value::Module(sub.clone()));
                }
                Err(self.no_attr(v, name))
            }
            Value::Object(o) if let Some(e) = o.refused(&Asked::Attribute(name)) => Err(e.into()),
            Value::Object(o) => match o.get_attr(name).or_else(|| o.clone().get_view(name)) {
                Some(x) => Ok(x),
                None if o.has_method(name) => {
                    Ok(Value::BoundMethod(Rc::new((v.clone(), Rc::from(name)))))
                }
                None => Err(self.no_attr(v, name)),
            },
            Value::Exception(e) if name == "args" => Ok(Value::tuple(e.args.clone())),
            Value::Type(t) if name == "__name__" => Ok(Value::str(t.name())),
            Value::Function(func) if name == "__name__" => Ok(Value::Str(func.def.name.clone())),
            Value::Native(nf) if name == "__name__" => Ok(Value::Str(nf.name.clone())),
            Value::Builtin(i) if name == "__name__" => Ok(Value::str(builtins::NAMES[*i as usize])),
            _ if methods::has(v, name) => {
                Ok(Value::BoundMethod(Rc::new((v.clone(), Rc::from(name)))))
            }
            _ => Err(self.no_attr(v, name)),
        }
    }

    fn call_function(&mut self, func: &Rc<Function>, args: Args) -> R<Value> {
        self.check_stack()?;
        #[cfg(test)]
        STACK_PEAK.with(|p| p.set(p.get().max(self.stack_base.saturating_sub(stack_address()))));
        self.tick()?;
        let def = func.def.clone();
        let mut frame = Frame::new(&def.scope, Some(def.clone()));
        frame.free = func.closure.clone();
        bind_params(&mut frame, func, args)?;
        self.depth += 1;
        self.calls = self.calls.wrapping_add(1);
        self.frames.push(CallFrame {
            line: self.call_span.line,
            call: self.calls,
            function: def.name.clone(),
        });
        let line = self.line;
        let r = self.exec_block(&mut frame, &def.body);
        self.line = line;
        self.frames.pop();
        self.depth -= 1;
        Ok(match r? {
            Ctl::Return(v) => v,
            _ => Value::None,
        })
    }

    fn eval_args(&mut self, f: &mut Frame, args: &[Arg]) -> R<Args> {
        let mut out = Args {
            positional: Vec::with_capacity(args.len()),
            keywords: Vec::new(),
        };
        for a in args {
            self.within_memory()?;
            match a {
                Arg::Pos(e) => out.positional.push(self.eval(f, e)?),
                Arg::Star(e) => {
                    let v = self.eval(f, e)?;
                    let items = self.collect(&v).map_err(|_| {
                        type_error(format!(
                            "argument after * must be an iterable, not {}",
                            v.type_name()
                        ))
                    })?;
                    out.positional.extend(items);
                    ops::check_len(out.positional.len(), &self.limits)?;
                }
                Arg::Kw(name, e, _) => {
                    let v = self.eval(f, e)?;
                    out.keywords.push((name.clone(), v));
                }
                Arg::StarStar(e) => {
                    let v = self.eval(f, e)?;
                    let Value::Dict(d) = &v else {
                        return Err(type_error(format!(
                            "argument after ** must be a mapping, not {}",
                            v.type_name()
                        )));
                    };
                    for (k, val) in d.borrow().map.values() {
                        let Value::Str(k) = k else {
                            return Err(type_error("keywords must be strings"));
                        };
                        if out.keywords.iter().any(|(n, _)| n == k) {
                            return Err(type_error(format!(
                                "got multiple values for keyword argument '{k}'"
                            )));
                        }
                        out.keywords.push((k.clone(), val.clone()));
                    }
                }
            }
        }
        Ok(out)
    }

    fn call_expr(&mut self, f: &mut Frame, func: &Expr, args: &[Arg]) -> R<Value> {
        if let ExprKind::Attribute { value, attr } = &func.kind {
            let recv = self.eval(f, value)?;
            let a = self.eval_args(f, args)?;
            self.call_span = func.span;
            return self.call_method(&recv, attr, a);
        }
        let fv = self.eval(f, func)?;
        let a = self.eval_args(f, args)?;
        self.call_span = func.span;
        self.call_value(&fv, a)
    }

    // ------------------------------------------------------------ expressions

    fn eval(&mut self, f: &mut Frame, e: &Expr) -> R<Value> {
        match &e.kind {
            ExprKind::Const(c) => Ok(match c {
                Const::None => Value::None,
                Const::Bool(b) => Value::Bool(*b),
                Const::Int(i) => Value::Int(*i),
                Const::Float(x) => Value::Float(*x),
                Const::Str(s) => Value::Str(s.clone()),
                Const::Ellipsis => Value::Ellipsis,
            }),
            ExprKind::Name(n) if n.take => self.take(f, n),
            ExprKind::Name(n) => self.load(f, n),
            ExprKind::BinOp { left, op, right } => self.eval_binop(f, left, *op, right),
            ExprKind::Compare { left, ops } => self.compare_chain(f, left, ops),
            ExprKind::Call { func, args } => self.call_expr(f, func, args),
            ExprKind::Attribute { value, attr } => self.eval_attr(f, value, attr),
            ExprKind::Subscript { value, index } => self.eval_subscript(f, value, index),
            ExprKind::BoolOp { and, values } => self.eval_boolop(f, *and, values),
            ExprKind::UnaryOp { op, operand } => self.eval_unary(f, *op, operand),
            ExprKind::IfExp { test, body, orelse } => self.eval_ifexp(f, test, body, orelse),
            ExprKind::Lambda(def) => self.make_function(f, def),
            _ => self.eval_rare(f, e),
        }
    }

    fn eval_binop(&mut self, f: &mut Frame, left: &Expr, op: BinOp, right: &Expr) -> R<Value> {
        let a = self.eval(f, left)?;
        let b = self.eval(f, right)?;
        self.binop(op, &a, &b)
    }

    fn eval_attr(&mut self, f: &mut Frame, value: &Expr, attr: &str) -> R<Value> {
        let v = self.eval(f, value)?;
        self.get_attr(&v, attr)
    }

    fn eval_subscript(&mut self, f: &mut Frame, value: &Expr, index: &Expr) -> R<Value> {
        let v = self.eval(f, value)?;
        if let ExprKind::Slice { lower, upper, step } = &index.kind
            && !takes_slices(&v)
        {
            let (l, u, s) = self.slice_bounds(f, lower, upper, step)?;
            return self.get_slice(&v, l, u, s);
        }
        let i = self.eval(f, index)?;
        self.get_item(&v, &i)
    }

    fn eval_boolop(&mut self, f: &mut Frame, and: bool, values: &[Expr]) -> R<Value> {
        let mut v = Value::None;
        for x in values {
            v = self.eval(f, x)?;
            if v.truth()? != and {
                return Ok(v);
            }
        }
        Ok(v)
    }

    fn eval_unary(&mut self, f: &mut Frame, op: UnaryOp, operand: &Expr) -> R<Value> {
        let v = self.eval(f, operand)?;
        if let Value::Object(o) = &v
            && op != UnaryOp::Not
            && let Some(r) = o.unary(op)
        {
            return Ok(r?);
        }
        unary(op, &v)
    }

    fn eval_ifexp(&mut self, f: &mut Frame, test: &Expr, body: &Expr, orelse: &Expr) -> R<Value> {
        if self.eval(f, test)?.truth()? {
            self.eval(f, body)
        } else {
            self.eval(f, orelse)
        }
    }

    /// Displays, f-strings and comprehensions.
    #[inline(never)]
    fn eval_rare(&mut self, f: &mut Frame, e: &Expr) -> R<Value> {
        match &e.kind {
            ExprKind::FString(parts) => {
                let s = self.fstring(f, parts)?;
                Ok(Value::str(&s))
            }
            ExprKind::List(items) => Ok(Value::list(self.display(f, items)?)),
            ExprKind::Tuple(items) => Ok(Value::tuple(self.display(f, items)?)),
            ExprKind::Set(items) => {
                let items = self.display(f, items)?;
                let mut s = Set::default();
                for v in items {
                    s.insert(ops::key_of(&v)?, v);
                }
                Ok(Value::set(s))
            }
            ExprKind::Dict(items) => self.dict_display(f, items),
            ExprKind::Starred(_) => Err(type_error("can't use starred expression here")),
            // In a tuple subscript (`df.loc[:, "a"]`): a slice value.
            ExprKind::Slice { lower, upper, step } => {
                let mut part = |e: &Option<Box<Expr>>| -> R<Value> {
                    match e {
                        Some(e) => self.eval(f, e),
                        None => Ok(Value::None),
                    }
                };
                let (lower, upper, step) = (part(lower)?, part(upper)?, part(step)?);
                Ok(Value::Object(Rc::new(crate::value::SliceValue {
                    lower,
                    upper,
                    step,
                })))
            }
            ExprKind::ListComp { elt, gens } => {
                let mut acc = Acc::List(Vec::new());
                self.comp(f, gens, 0, (elt, None), &mut acc)?;
                let Acc::List(v) = acc else { unreachable!() };
                Ok(Value::list(v))
            }
            ExprKind::GenExp { elt, gens } => {
                let mut acc = Acc::List(Vec::new());
                self.comp(f, gens, 0, (elt, None), &mut acc)?;
                let Acc::List(v) = acc else { unreachable!() };
                Ok(Value::Iterator(Rc::new(RefCell::new(ValueIter::seq(
                    v,
                    "generator",
                )))))
            }
            ExprKind::SetComp { elt, gens } => {
                let mut acc = Acc::Set(Set::default());
                self.comp(f, gens, 0, (elt, None), &mut acc)?;
                let Acc::Set(s) = acc else { unreachable!() };
                Ok(Value::set(s))
            }
            ExprKind::DictComp { key, value, gens } => {
                let mut acc = Acc::Dict(Dict::default());
                self.comp(f, gens, 0, (key, Some(value)), &mut acc)?;
                let Acc::Dict(d) = acc else { unreachable!() };
                Ok(Value::dict(d))
            }
            _ => unreachable!("eval handles the common expressions"),
        }
    }

    pub(crate) fn binop(&mut self, op: BinOp, a: &Value, b: &Value) -> R<Value> {
        if let (Value::Int(x), Value::Int(y)) = (a, b) {
            match op {
                BinOp::Add => {
                    if let Some(r) = x.checked_add(*y) {
                        return Ok(Value::Int(r));
                    }
                }
                BinOp::Sub => {
                    if let Some(r) = x.checked_sub(*y) {
                        return Ok(Value::Int(r));
                    }
                }
                _ => {}
            }
        }
        if let (Value::Object(_), Value::Object(_)) = (a, b)
            && let Some(r) = self.host.binary_op(op, a, b, self.line, &self.frames)
        {
            return Ok(r?);
        }
        if let Value::Object(o) = a
            && let Some(r) = o.binary_op(op, b, false)
        {
            return Ok(r?);
        }
        if let Value::Object(o) = b
            && let Some(r) = o.binary_op(op, a, true)
        {
            return Ok(r?);
        }
        Ok(ops::binary(op, a, b, &self.limits)?)
    }

    fn compare_chain(&mut self, f: &mut Frame, left: &Expr, cmps: &[(CmpOp, Expr)]) -> R<Value> {
        let mut a = self.eval(f, left)?;
        let mut last = Value::Bool(true);
        for (i, (op, right)) in cmps.iter().enumerate() {
            let b = self.eval(f, right)?;
            last = self.compare_value(*op, &a, &b)?;
            // Only `a < b < c` asks: `series > 2` has no truth of its own.
            if i + 1 == cmps.len() || !last.truth()? {
                return Ok(last);
            }
            a = b;
        }
        Ok(last)
    }

    /// One comparison; a native object may answer with any value (an image
    /// compared with a number gives a mask image).
    fn compare_value(&mut self, op: CmpOp, a: &Value, b: &Value) -> R<Value> {
        if !matches!(op, CmpOp::Is | CmpOp::IsNot | CmpOp::In | CmpOp::NotIn) {
            if let Value::Object(o) = a
                && let Some(r) = o.compare(op, b, false)
            {
                return Ok(r?);
            }
            if let Value::Object(o) = b
                && let Some(r) = o.compare(op, a, true)
            {
                return Ok(r?);
            }
        }
        Ok(Value::Bool(self.compare(op, a, b)?))
    }

    pub(crate) fn compare(&mut self, op: CmpOp, a: &Value, b: &Value) -> R<bool> {
        Ok(match op {
            CmpOp::Eq => ops::eq(a, b),
            CmpOp::NotEq => !ops::eq(a, b),
            CmpOp::Is => a.is(b),
            CmpOp::IsNot => !a.is(b),
            CmpOp::In => self.contains(b, a)?,
            CmpOp::NotIn => !self.contains(b, a)?,
            CmpOp::Lt => ops::partial_cmp(a, b, op)? == Some(Ordering::Less),
            CmpOp::LtE => matches!(
                ops::partial_cmp(a, b, op)?,
                Some(Ordering::Less | Ordering::Equal)
            ),
            CmpOp::Gt => ops::partial_cmp(a, b, op)? == Some(Ordering::Greater),
            CmpOp::GtE => matches!(
                ops::partial_cmp(a, b, op)?,
                Some(Ordering::Greater | Ordering::Equal)
            ),
        })
    }

    fn display(&mut self, f: &mut Frame, items: &[Expr]) -> R<Vec<Value>> {
        let mut out = Vec::with_capacity(items.len());
        for i in items {
            self.within_memory()?;
            if let ExprKind::Starred(inner) = &i.kind {
                let v = self.eval(f, inner)?;
                out.extend(self.collect(&v)?);
                ops::check_len(out.len(), &self.limits)?;
            } else {
                out.push(self.eval(f, i)?);
            }
        }
        Ok(out)
    }

    fn dict_display(&mut self, f: &mut Frame, items: &[(Option<Expr>, Expr)]) -> R<Value> {
        let mut d = Dict::default();
        for (k, v) in items {
            self.within_memory()?;
            match k {
                Some(k) => {
                    let k = self.eval(f, k)?;
                    let v = self.eval(f, v)?;
                    d.insert(ops::key_of(&k)?, k, v);
                }
                None => {
                    let other = self.eval(f, v)?;
                    let Value::Dict(o) = &other else {
                        return Err(type_error(format!(
                            "'{}' object is not a mapping",
                            other.type_name()
                        )));
                    };
                    for (key, (kv, vv)) in o.borrow().map.iter() {
                        d.insert(key.clone(), kv.clone(), vv.clone());
                    }
                }
            }
        }
        Ok(Value::dict(d))
    }

    fn comp(
        &mut self,
        f: &mut Frame,
        gens: &[Comprehension],
        i: usize,
        elt: (&Expr, Option<&Expr>),
        acc: &mut Acc,
    ) -> R<()> {
        let Some(g) = gens.get(i) else {
            match acc {
                Acc::List(v) => {
                    let x = self.eval(f, elt.0)?;
                    v.push(x);
                    if v.len() > self.limits.max_collection_len {
                        ops::check_len(v.len(), &self.limits)?;
                    }
                }
                Acc::Set(s) => {
                    let x = self.eval(f, elt.0)?;
                    s.insert(ops::key_of(&x)?, x);
                }
                Acc::Dict(d) => {
                    let k = self.eval(f, elt.0)?;
                    let v = self.eval(f, elt.1.expect("dict comprehension value"))?;
                    d.insert(ops::key_of(&k)?, k, v);
                }
            }
            return Ok(());
        };
        let src = self.eval(f, &g.iter)?;
        let mut it = self.iter_of(&src)?;
        'items: while let Some(x) = self.next(&mut it)? {
            self.tick()?;
            self.assign(f, &g.target, x)?;
            for c in &g.ifs {
                if !self.eval(f, c)?.truth()? {
                    continue 'items;
                }
            }
            self.comp(f, gens, i + 1, elt, acc)?;
        }
        Ok(())
    }

    fn fstring(&mut self, f: &mut Frame, parts: &[FStrPart]) -> R<String> {
        let mut out = String::new();
        for p in parts {
            match p {
                FStrPart::Lit(s) => out.push_str(s),
                FStrPart::Field {
                    expr,
                    conversion,
                    spec,
                    debug,
                } => {
                    if let Some(d) = debug {
                        out.push_str(d);
                    }
                    let v = self.eval(f, expr)?;
                    let conv = conversion.or(if debug.is_some() && spec.is_none() {
                        Some('r')
                    } else {
                        None
                    });
                    let v = match conv {
                        Some('r') => Value::str(&format::repr(&v)),
                        Some('s') => Value::str(&format::to_str(&v)),
                        Some('a') => Value::str(&ascii(&format::repr(&v))),
                        _ => v,
                    };
                    let spec = match spec {
                        Some(sp) => self.fstring(f, sp)?,
                        None => String::new(),
                    };
                    out.push_str(&format_with(&v, &spec)?);
                    ops::check_str_len(out.len(), &self.limits)?;
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
thread_local! {
    /// The deepest stack use seen by a call (tests measure frame sizes).
    pub(crate) static STACK_PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

enum Acc {
    List(Vec<Value>),
    Set(Set),
    Dict(Dict),
}

/// `format(v, spec)` with CPython's error types.
pub(crate) fn format_with(v: &Value, spec: &str) -> R<String> {
    format::format_value(v, spec).map_err(|m| {
        if m.starts_with("unsupported format string") {
            type_error(m)
        } else {
            value_error(m)
        }
    })
}

fn unary(op: UnaryOp, v: &Value) -> R<Value> {
    let bad = |sym: &str| {
        type_error(format!(
            "bad operand type for unary {sym}: '{}'",
            v.type_name()
        ))
    };
    Ok(match op {
        UnaryOp::Not => Value::Bool(!v.truth()?),
        UnaryOp::Neg => match v {
            Value::Int(i) => Value::Int(i.checked_neg().ok_or_else(|| {
                err(
                    ExcKind::OverflowError,
                    "integer overflow (internal scripts use 64-bit integers)",
                )
            })?),
            Value::Bool(b) => Value::Int(-(*b as i64)),
            Value::Float(x) => Value::Float(-x),
            _ => return Err(bad("-")),
        },
        UnaryOp::Pos => match v {
            Value::Int(_) | Value::Float(_) => v.clone(),
            Value::Bool(b) => Value::Int(*b as i64),
            _ => return Err(bad("+")),
        },
        UnaryOp::Invert => match v {
            Value::Int(i) => Value::Int(!i),
            Value::Bool(b) => Value::Int(!(*b as i64)),
            _ => return Err(bad("~")),
        },
    })
}

/// "'a', 'b', and 'c'" as CPython lists missing arguments.
fn name_list(names: &[Rc<str>]) -> String {
    let q: Vec<String> = names.iter().map(|n| format!("'{n}'")).collect();
    match q.len() {
        0 => String::new(),
        1 => q[0].clone(),
        2 => format!("{} and {}", q[0], q[1]),
        n => format!("{}, and {}", q[..n - 1].join(", "), q[n - 1]),
    }
}

fn param_slot(p: &Param) -> u32 {
    match p.name.res {
        Res::Local(s) | Res::Cell(s) => s,
        other => unreachable!("parameter {} resolved to {other:?}", p.name.id),
    }
}

/// Puts a call's arguments straight into the slots of their parameters.
fn bind_params(frame: &mut Frame, func: &Function, args: Args) -> R<()> {
    let def = &func.def;
    let p = &def.params;
    let fname = &def.name;
    let n_args = p.args.len();
    let n_pos = args.positional.len();
    let mut extra = Vec::new();
    for (i, v) in args.positional.into_iter().enumerate() {
        match p.args.get(i) {
            Some(param) => frame.set(param_slot(param), v),
            None => extra.push(v),
        }
    }
    if !extra.is_empty() && p.vararg.is_none() {
        let n_def = func.defaults.len();
        let (takes, plural) = if n_def > 0 {
            (format!("from {} to {n_args}", n_args - n_def), true)
        } else {
            (n_args.to_string(), n_args != 1)
        };
        return Err(type_error(format!(
            "{fname}() takes {takes} positional argument{} but {n_pos} {} given",
            if plural { "s" } else { "" },
            if n_pos == 1 { "was" } else { "were" }
        )));
    }
    let mut kwextra = Dict::default();
    for (k, v) in args.keywords {
        if let Some(param) = p.args.iter().find(|a| a.name.id == k) {
            if !frame.is_unbound(param_slot(param)) {
                return Err(type_error(format!(
                    "{fname}() got multiple values for argument '{k}'"
                )));
            }
            frame.set(param_slot(param), v);
        } else if let Some(param) = p.kwonly.iter().find(|a| a.name.id == k) {
            frame.set(param_slot(param), v);
        } else if p.kwarg.is_some() {
            kwextra.insert(crate::value::Key::Str(k.clone()), Value::Str(k), v);
        } else {
            return Err(type_error(format!(
                "{fname}() got an unexpected keyword argument '{k}'"
            )));
        }
    }
    let first_default = n_args - func.defaults.len();
    let mut missing = Vec::new();
    for (i, param) in p.args.iter().enumerate().skip(n_pos) {
        if frame.is_unbound(param_slot(param)) {
            if i >= first_default {
                frame.set(param_slot(param), func.defaults[i - first_default].clone());
            } else {
                missing.push(param.name.id.clone());
            }
        }
    }
    if !missing.is_empty() {
        return Err(type_error(format!(
            "{fname}() missing {} required positional argument{}: {}",
            missing.len(),
            if missing.len() == 1 { "" } else { "s" },
            name_list(&missing)
        )));
    }
    for (param, default) in p.kwonly.iter().zip(&func.kwdefaults) {
        if frame.is_unbound(param_slot(param)) {
            match default {
                Some(d) => frame.set(param_slot(param), d.clone()),
                None => missing.push(param.name.id.clone()),
            }
        }
    }
    if !missing.is_empty() {
        return Err(type_error(format!(
            "{fname}() missing {} required keyword-only argument{}: {}",
            missing.len(),
            if missing.len() == 1 { "" } else { "s" },
            name_list(&missing)
        )));
    }
    if let Some(va) = &p.vararg {
        frame.set(param_slot(va), Value::tuple(extra));
    }
    if let Some(kw) = &p.kwarg {
        frame.set(param_slot(kw), Value::dict(kwextra));
    }
    Ok(())
}

/// `del x[i]` on something without items to delete - CPython words it
/// differently for the types that have items.
fn no_deletion(v: &Value) -> Flow {
    let does_not = match v {
        Value::Str(_) | Value::Tuple(_) | Value::Range(_) => "doesn't",
        _ => "does not",
    };
    type_error(format!(
        "'{}' object {does_not} support item deletion",
        v.type_name()
    ))
}
