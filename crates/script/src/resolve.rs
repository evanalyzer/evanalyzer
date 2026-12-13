//! # resolve
//!
//! The static check and name resolution, before anything runs (R3):
//!
//! - every name is resolved to a slot (local, shared cell, captured cell,
//!   global or built-in) by Python's scoping rules - a name that exists
//!   nowhere is an error with a "did you mean";
//! - imports must name a registered module, attributes of a module must
//!   exist, calls of a module's functions must fit their signatures;
//! - `return` / `break` / `continue` must be where Python allows them;
//! - every use of a module member is recorded ([`Reference`]), so the host
//!   knows statically which commands a script calls.
//!
//! Comprehension variables get slots of their own in the enclosing frame,
//! so they don't leak, as in Python 3.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::*;
use crate::builtins;
use crate::diagnostic::{Diagnostic, DiagnosticKind, closest};
use crate::host::{Member, Modules, ParamKind, Signature};
use crate::span::Span;
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// A use of a module's member found by the static check.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub module: Rc<str>,
    pub member: Rc<str>,
    pub span: Span,
    /// When the use is called: what the call passes, as far as it is
    /// known without running the script.
    pub call: Option<Box<CallSite>>,
}

/// A call of a module member, as written.
#[derive(Debug, Clone, PartialEq)]
pub struct CallSite {
    pub args: Vec<Lit>,
    /// `(name, value, span of the name)`.
    pub keywords: Vec<(Rc<str>, Lit, Span)>,
    /// `*args` or `**kwargs`: the arguments aren't all known.
    pub has_splat: bool,
    /// `name = member(...)`: the name assigned.
    pub target: Option<Rc<str>>,
    /// Inside a function or lambda (not at the module's top level).
    pub in_function: bool,
    /// The whole call.
    pub span: Span,
}

/// An argument's value when it is written as a literal.
#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    List(Vec<Lit>),
    Tuple(Vec<Lit>),
    /// Keys and values; `**x` entries make it [`Lit::Other`].
    Dict(Vec<(Lit, Lit)>),
    /// A plain variable name.
    Name(Rc<str>),
    /// Anything else (computed at run time).
    Other,
}

impl Lit {
    fn of(e: &Expr) -> Lit {
        match &e.kind {
            ExprKind::Const(c) => match c {
                Const::None => Lit::None,
                Const::Bool(b) => Lit::Bool(*b),
                Const::Int(i) => Lit::Int(*i),
                Const::Float(x) => Lit::Float(*x),
                Const::Str(s) => Lit::Str(s.clone()),
                Const::Ellipsis => Lit::Other,
            },
            ExprKind::UnaryOp {
                op: UnaryOp::Neg,
                operand,
            } => match Lit::of(operand) {
                Lit::Int(i) => i.checked_neg().map_or(Lit::Other, Lit::Int),
                Lit::Float(x) => Lit::Float(-x),
                _ => Lit::Other,
            },
            ExprKind::UnaryOp {
                op: UnaryOp::Pos,
                operand,
            } => match Lit::of(operand) {
                l @ (Lit::Int(_) | Lit::Float(_)) => l,
                _ => Lit::Other,
            },
            ExprKind::List(items) => Lit::List(items.iter().map(Lit::of).collect()),
            ExprKind::Tuple(items) => Lit::Tuple(items.iter().map(Lit::of).collect()),
            ExprKind::Dict(items) => {
                let mut out = Vec::with_capacity(items.len());
                for (k, v) in items {
                    let Some(k) = k else { return Lit::Other };
                    out.push((Lit::of(k), Lit::of(v)));
                }
                Lit::Dict(out)
            }
            ExprKind::Name(n) => Lit::Name(n.id.clone()),
            _ => Lit::Other,
        }
    }

    /// Whether the value is fully known (no names, nothing computed).
    pub fn is_known(&self) -> bool {
        match self {
            Lit::Name(_) | Lit::Other => false,
            Lit::List(v) | Lit::Tuple(v) => v.iter().all(Lit::is_known),
            Lit::Dict(v) => v.iter().all(|(k, v)| k.is_known() && v.is_known()),
            _ => true,
        }
    }
}

/// What a global name statically is, when it is bound exactly once by an
/// import.
#[derive(Debug, Clone, PartialEq)]
enum Alias {
    Module(Rc<str>),
    Member(Rc<str>, Rc<str>),
    /// Bound more than once, or not by an import.
    Unknown,
}

#[derive(Default)]
struct Frame {
    is_module: bool,
    locals: HashMap<Rc<str>, u32>,
    blocks: Vec<HashMap<Rc<str>, u32>>,
    slot_names: Vec<Rc<str>>,
    cells: BTreeSet<u32>,
    free: Vec<(Rc<str>, Res)>,
    loop_depth: usize,
    /// `try` blocks around the statement being resolved.
    try_depth: usize,
}

impl Frame {
    fn new_slot(&mut self, name: &Rc<str>) -> u32 {
        self.slot_names.push(name.clone());
        (self.slot_names.len() - 1) as u32
    }

    fn find(&self, name: &str) -> Option<u32> {
        for b in self.blocks.iter().rev() {
            if let Some(s) = b.get(name) {
                return Some(*s);
            }
        }
        self.locals.get(name).copied()
    }
}

struct Resolver<'m> {
    modules: &'m Modules,
    frames: Vec<Frame>,
    globals: IndexMap<Rc<str>, u32>,
    aliases: HashMap<Rc<str>, Alias>,
    diags: Vec<Diagnostic>,
    refs: Vec<Reference>,
}

/// The resolved script and the module members it uses.
pub struct Resolved {
    pub code: ModuleCode,
    pub references: Vec<Reference>,
    /// See [`crate::Program::constants`].
    pub constants: HashMap<Rc<str>, Lit>,
}

/// The names `body` assigns a fully known value at its top level and
/// nothing else binds at module level (`binds`: every binding).
fn constants(body: &[Stmt], binds: &[(Rc<str>, Alias)]) -> HashMap<Rc<str>, Lit> {
    let mut out = HashMap::new();
    for stmt in body {
        if let StmtKind::Assign { targets, value } = &stmt.kind
            && let [target] = targets.as_slice()
            && let ExprKind::Name(name) = &target.kind
            && binds.iter().filter(|(n, _)| *n == name.id).count() == 1
        {
            let value = Lit::of(value);
            if value.is_known() {
                out.insert(name.id.clone(), value);
            }
        }
    }
    out
}

/// Resolves `body`; all problems found, in source order.
pub fn resolve(mut body: Vec<Stmt>, modules: &Modules) -> Result<Resolved, Vec<Diagnostic>> {
    let mut r = Resolver {
        modules,
        frames: vec![Frame {
            is_module: true,
            ..Frame::default()
        }],
        globals: IndexMap::new(),
        aliases: HashMap::new(),
        diags: Vec::new(),
        refs: Vec::new(),
    };
    r.globals.insert(Rc::from("__name__"), 0);
    let mut binds = Vec::new();
    collect_bindings(&body, modules, &mut binds);
    let constants = constants(&body, &binds);
    for (name, alias) in binds {
        let n = r.globals.len() as u32;
        r.globals.entry(name.clone()).or_insert(n);
        match r.aliases.get(&name) {
            None => {
                r.aliases.insert(name, alias);
            }
            Some(_) => {
                r.aliases.insert(name, Alias::Unknown);
            }
        }
    }
    r.block(&mut body);
    let frame = r.frames.pop().unwrap();
    if !frame.cells.is_empty() {
        let cells = frame.cells.clone();
        for s in body.iter_mut() {
            fix_cells_stmt(s, &cells);
        }
    }
    if !r.diags.is_empty() {
        let mut d = r.diags;
        d.sort_by_key(|d| (d.span.line, d.span.col));
        d.dedup_by(|a, b| a.span == b.span && a.message == b.message);
        return Err(d);
    }
    Ok(Resolved {
        code: ModuleCode {
            body,
            scope: Scope {
                slot_names: frame.slot_names,
                cells: frame.cells.into_iter().collect(),
                free: Vec::new(),
                free_names: Vec::new(),
            },
            globals: r.globals.keys().cloned().collect(),
        },
        references: r.refs,
        constants,
    })
}

/// The names a block binds (not inside nested functions), with what an
/// import binds them to.
fn collect_bindings(stmts: &[Stmt], modules: &Modules, out: &mut Vec<(Rc<str>, Alias)>) {
    for s in stmts {
        match &s.kind {
            StmtKind::Assign { targets, .. } => {
                for t in targets {
                    target_names(t, out);
                }
            }
            StmtKind::AugAssign { target, .. } | StmtKind::AnnAssign { target, .. } => {
                if let ExprKind::Name(n) = &target.kind {
                    out.push((n.id.clone(), Alias::Unknown));
                }
            }
            StmtKind::Del(targets) => {
                for t in targets {
                    target_names(t, out);
                }
            }
            StmtKind::Import(aliases) => {
                for a in aliases {
                    match (&a.asname, &a.bind) {
                        (Some(n), _) => out.push((n.id.clone(), Alias::Module(a.name.clone()))),
                        (None, Some(n)) => out.push((n.id.clone(), Alias::Module(n.id.clone()))),
                        _ => {}
                    }
                }
            }
            StmtKind::ImportFrom {
                module,
                names,
                star,
            } => {
                if *star && let Some(m) = modules.get(module) {
                    for k in m.members.keys() {
                        if !k.starts_with('_') {
                            out.push((k.clone(), Alias::Member(module.clone(), k.clone())));
                        }
                    }
                }
                for a in names {
                    let bound = a.asname.as_ref().or(a.bind.as_ref()).unwrap();
                    let full = format!("{module}.{}", a.name);
                    let alias = if modules.get(&full).is_some() {
                        Alias::Module(Rc::from(full.as_str()))
                    } else {
                        Alias::Member(module.clone(), a.name.clone())
                    };
                    out.push((bound.id.clone(), alias));
                }
            }
            StmtKind::If { body, orelse, .. } | StmtKind::While { body, orelse, .. } => {
                collect_bindings(body, modules, out);
                collect_bindings(orelse, modules, out);
            }
            StmtKind::For {
                target,
                body,
                orelse,
                ..
            } => {
                target_names(target, out);
                collect_bindings(body, modules, out);
                collect_bindings(orelse, modules, out);
            }
            StmtKind::Try {
                body,
                handlers,
                orelse,
                finalbody,
            } => {
                collect_bindings(body, modules, out);
                for h in handlers {
                    if let Some(n) = &h.name {
                        out.push((n.id.clone(), Alias::Unknown));
                    }
                    collect_bindings(&h.body, modules, out);
                }
                collect_bindings(orelse, modules, out);
                collect_bindings(finalbody, modules, out);
            }
            StmtKind::With { items, body } => {
                for (_, v) in items {
                    if let Some(t) = v {
                        target_names(t, out);
                    }
                }
                collect_bindings(body, modules, out);
            }
            StmtKind::FunctionDef { name, .. } => out.push((name.id.clone(), Alias::Unknown)),
            _ => {}
        }
    }
}

fn target_names(t: &Expr, out: &mut Vec<(Rc<str>, Alias)>) {
    match &t.kind {
        ExprKind::Name(n) => out.push((n.id.clone(), Alias::Unknown)),
        ExprKind::Tuple(items) | ExprKind::List(items) => {
            for i in items {
                target_names(i, out);
            }
        }
        ExprKind::Starred(inner) => target_names(inner, out),
        _ => {}
    }
}

impl Resolver<'_> {
    fn top(&mut self) -> &mut Frame {
        self.frames.last_mut().unwrap()
    }

    fn error(&mut self, kind: DiagnosticKind, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(kind, span, msg));
    }

    fn visible_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for f in &self.frames {
            names.extend(f.locals.keys().map(|k| k.to_string()));
            for b in &f.blocks {
                names.extend(b.keys().map(|k| k.to_string()));
            }
        }
        names.extend(self.globals.keys().map(|k| k.to_string()));
        names.extend(builtins::NAMES.iter().map(|s| s.to_string()));
        names
    }

    fn lookup(&mut self, name: &Rc<str>, span: Span) -> Res {
        let top = self.frames.len() - 1;
        if let Some(s) = self.frames[top].find(name) {
            return Res::Local(s);
        }
        for f in (0..top).rev() {
            if let Some(slot) = self.frames[f].find(name) {
                self.frames[f].cells.insert(slot);
                let mut src = Res::Cell(slot);
                for g in f + 1..=top {
                    let frame = &mut self.frames[g];
                    let idx = match frame.free.iter().position(|(n, _)| n == name) {
                        Some(i) => i,
                        None => {
                            frame.free.push((name.clone(), src));
                            frame.free.len() - 1
                        }
                    };
                    src = Res::Free(idx as u32);
                }
                return src;
            }
        }
        if let Some(g) = self.globals.get(name) {
            return Res::Global(*g);
        }
        if let Some(b) = builtins::index(name) {
            return Res::Builtin(b);
        }
        let suggestion = closest(name, self.visible_names().iter().map(|s| s.as_str()));
        self.diags.push(
            Diagnostic::new(
                DiagnosticKind::Name,
                span,
                format!("name '{name}' is not defined"),
            )
            .with_suggestion(suggestion),
        );
        Res::Unresolved
    }

    /// Where storing to `name` goes.
    fn store(&mut self, name: &Rc<str>) -> Res {
        let f = self.top();
        if let Some(s) = f.find(name) {
            return Res::Local(s);
        }
        if f.is_module {
            return Res::Global(
                *self
                    .globals
                    .get(name)
                    .expect("module bindings are collected"),
            );
        }
        // Collected with the function's locals; a binding missed there is
        // a local of its own.
        let s = f.new_slot(name);
        f.locals.insert(name.clone(), s);
        Res::Local(s)
    }

    fn block(&mut self, stmts: &mut [Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let span = s.span;
        match &mut s.kind {
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Assign { targets, value } => {
                let refs_before = self.refs.len();
                self.expr(value);
                for t in targets.iter_mut() {
                    self.target(t);
                }
                if let [t] = &targets[..]
                    && let ExprKind::Name(n) = &t.kind
                {
                    let (id, res) = (n.id.clone(), n.res);
                    if let Some(r) = self.refs[refs_before..]
                        .iter_mut()
                        .rev()
                        .find(|r| r.call.as_ref().is_some_and(|c| c.span == value.span))
                    {
                        r.call.as_mut().unwrap().target = Some(id.clone());
                    }
                    self.mark_take(&id, res, value);
                }
            }
            StmtKind::AugAssign { target, value, .. } => {
                self.expr(value);
                match &mut target.kind {
                    ExprKind::Name(n) => {
                        let id = n.id.clone();
                        self.check_dunder(&id, target.span);
                        n.res = self.store(&id);
                        if self.top().is_module {
                            // Reading it must find it too.
                        }
                    }
                    _ => self.expr(target),
                }
            }
            StmtKind::AnnAssign { target, value } => {
                if let Some(v) = value {
                    self.expr(v);
                }
                self.target(target);
            }
            StmtKind::Pass => {}
            StmtKind::Break | StmtKind::Continue => {
                if self.top().loop_depth == 0 {
                    let what = if matches!(s.kind, StmtKind::Break) {
                        "break"
                    } else {
                        "continue"
                    };
                    self.error(
                        DiagnosticKind::Syntax,
                        span,
                        format!("'{what}' outside loop"),
                    );
                }
            }
            StmtKind::Return(v) => {
                if self.top().is_module {
                    self.error(DiagnosticKind::Syntax, span, "'return' outside function");
                }
                if let Some(v) = v {
                    self.expr(v);
                }
            }
            StmtKind::Raise { exc, cause } => {
                if let Some(e) = exc {
                    self.expr(e);
                }
                if let Some(c) = cause {
                    self.expr(c);
                }
            }
            StmtKind::Del(targets) => {
                for t in targets {
                    self.target(t);
                }
            }
            StmtKind::Assert { test, msg } => {
                self.expr(test);
                if let Some(m) = msg {
                    self.expr(m);
                }
            }
            StmtKind::Import(aliases) => {
                for a in aliases.iter_mut() {
                    if !self.modules.exists(&a.name) {
                        self.unknown_module(&a.name.clone(), a.span);
                    }
                    let n = a.asname.as_mut().or(a.bind.as_mut()).unwrap();
                    let id = n.id.clone();
                    n.res = self.store(&id);
                }
            }
            StmtKind::ImportFrom {
                module,
                names,
                star,
            } => {
                let module = module.clone();
                let known = self.modules.get(&module).cloned();
                if known.is_none() && !self.modules.exists(&module) {
                    self.unknown_module(&module, span);
                }
                if *star && !self.top().is_module {
                    self.error(
                        DiagnosticKind::Syntax,
                        span,
                        "import * only allowed at module level",
                    );
                }
                for a in names.iter_mut() {
                    let full = format!("{module}.{}", a.name);
                    let is_sub = self.modules.get(&full).is_some();
                    if !is_sub && (known.is_some() || self.modules.exists(&module)) {
                        let has = known
                            .as_ref()
                            .is_some_and(|m| m.members.contains_key(&a.name));
                        if !has {
                            let suggestion = known
                                .as_ref()
                                .and_then(|m| closest(&a.name, m.members.keys().map(|k| &**k)));
                            self.diags.push(
                                Diagnostic::new(
                                    DiagnosticKind::Name,
                                    a.span,
                                    format!("cannot import name '{}' from '{module}'", a.name),
                                )
                                .with_suggestion(suggestion),
                            );
                        } else {
                            self.refs.push(Reference {
                                module: module.clone(),
                                member: a.name.clone(),
                                span: a.span,
                                call: None,
                            });
                        }
                    }
                    let n = a.asname.as_mut().or(a.bind.as_mut()).unwrap();
                    let id = n.id.clone();
                    n.res = self.store(&id);
                }
            }
            StmtKind::If { test, body, orelse } => {
                self.expr(test);
                self.block(body);
                self.block(orelse);
            }
            StmtKind::While { test, body, orelse } => {
                self.expr(test);
                self.top().loop_depth += 1;
                self.block(body);
                self.top().loop_depth -= 1;
                self.block(orelse);
            }
            StmtKind::For {
                target,
                iter,
                body,
                orelse,
            } => {
                self.expr(iter);
                self.target(target);
                self.top().loop_depth += 1;
                self.block(body);
                self.top().loop_depth -= 1;
                self.block(orelse);
            }
            StmtKind::Try {
                body,
                handlers,
                orelse,
                finalbody,
            } => {
                self.top().try_depth += 1;
                self.block(body);
                self.top().try_depth -= 1;
                for h in handlers.iter_mut() {
                    if let Some(k) = &mut h.kind {
                        self.expr(k);
                    }
                    if let Some(n) = &mut h.name {
                        let id = n.id.clone();
                        n.res = self.store(&id);
                    }
                    self.block(&mut h.body);
                }
                self.block(orelse);
                self.block(finalbody);
            }
            StmtKind::With { items, body } => {
                for (ctx, var) in items.iter_mut() {
                    self.expr(ctx);
                    if let Some(v) = var {
                        self.target(v);
                    }
                }
                self.block(body);
            }
            StmtKind::FunctionDef { name, def } => {
                let def = Rc::get_mut(def).expect("a fresh function definition");
                self.defaults(&mut def.params);
                let id = name.id.clone();
                self.check_dunder(&id, span);
                name.res = self.store(&id);
                self.function(def);
            }
        }
    }

    fn unknown_module(&mut self, name: &str, span: Span) {
        let suggestion = closest(name, self.modules.names());
        self.diags.push(
            Diagnostic::new(
                DiagnosticKind::Unsupported,
                span,
                format!("module '{name}' is not supported internally"),
            )
            .with_suggestion(suggestion),
        );
    }

    fn check_dunder(&mut self, name: &str, span: Span) {
        if name.starts_with("__") && name.ends_with("__") && name.len() > 4 && name != "__name__" {
            self.diags
                .push(Diagnostic::unsupported(span, &format!("the name '{name}'")));
        }
    }

    fn defaults(&mut self, params: &mut Params) {
        for p in params.args.iter_mut().chain(params.kwonly.iter_mut()) {
            if let Some(d) = &mut p.default {
                self.expr(d);
            }
        }
    }

    fn function(&mut self, def: &mut FuncDef) {
        let mut frame = Frame::default();
        let params = &mut def.params;
        for p in params
            .args
            .iter_mut()
            .chain(params.vararg.iter_mut())
            .chain(params.kwonly.iter_mut())
            .chain(params.kwarg.iter_mut())
        {
            let s = frame.new_slot(&p.name.id);
            frame.locals.insert(p.name.id.clone(), s);
            p.name.res = Res::Local(s);
        }
        let mut binds = Vec::new();
        collect_bindings(&def.body, self.modules, &mut binds);
        for (n, _) in binds {
            if !frame.locals.contains_key(&n) {
                let s = frame.new_slot(&n);
                frame.locals.insert(n, s);
            }
        }
        self.frames.push(frame);
        self.block(&mut def.body);
        let frame = self.frames.pop().unwrap();
        if !frame.cells.is_empty() {
            let cells = &frame.cells;
            let params = &mut def.params;
            for p in params
                .args
                .iter_mut()
                .chain(params.vararg.iter_mut())
                .chain(params.kwonly.iter_mut())
                .chain(params.kwarg.iter_mut())
            {
                fix_name(&mut p.name, cells);
            }
            for s in def.body.iter_mut() {
                fix_cells_stmt(s, cells);
            }
        }
        def.scope = Scope {
            slot_names: frame.slot_names,
            cells: frame.cells.into_iter().collect(),
            free: frame.free.iter().map(|(_, r)| *r).collect(),
            free_names: frame.free.into_iter().map(|(n, _)| n).collect(),
        };
    }

    /// Binds an assignment target.
    fn target(&mut self, t: &mut Expr) {
        let span = t.span;
        match &mut t.kind {
            ExprKind::Name(n) => {
                let id = n.id.clone();
                self.check_dunder(&id, span);
                n.res = self.store(&id);
            }
            ExprKind::Tuple(items) | ExprKind::List(items) => {
                for i in items {
                    self.target(i);
                }
            }
            ExprKind::Starred(inner) => self.target(inner),
            _ => self.expr(t),
        }
    }

    /// Binds a comprehension target into the innermost block.
    fn comp_target(&mut self, t: &mut Expr) {
        match &mut t.kind {
            ExprKind::Name(n) => {
                let id = n.id.clone();
                let f = self.top();
                let existing = f.blocks.last().unwrap().get(&id).copied();
                let slot = match existing {
                    Some(s) => s,
                    None => {
                        let s = f.new_slot(&id);
                        f.blocks.last_mut().unwrap().insert(id, s);
                        s
                    }
                };
                n.res = Res::Local(slot);
            }
            ExprKind::Tuple(items) | ExprKind::List(items) => {
                for i in items {
                    self.comp_target(i);
                }
            }
            ExprKind::Starred(inner) => self.comp_target(inner),
            _ => self.expr(t),
        }
    }

    fn comprehension(&mut self, gens: &mut [Comprehension], elts: &mut [&mut Expr]) {
        if let Some(first) = gens.first_mut() {
            self.expr(&mut first.iter);
        }
        self.top().blocks.push(HashMap::new());
        for (i, g) in gens.iter_mut().enumerate() {
            if i > 0 {
                self.expr(&mut g.iter);
            }
            self.comp_target(&mut g.target);
            for c in g.ifs.iter_mut() {
                self.expr(c);
            }
        }
        for e in elts.iter_mut() {
            self.expr(e);
        }
        self.top().blocks.pop();
    }

    /// The module an expression statically is (`eva`, `matplotlib.pyplot`).
    fn static_module(&self, e: &Expr) -> Option<Rc<str>> {
        match &e.kind {
            ExprKind::Name(n) => match n.res {
                Res::Global(_) => match self.aliases.get(&n.id) {
                    Some(Alias::Module(m)) => Some(m.clone()),
                    _ => None,
                },
                _ => None,
            },
            ExprKind::Attribute { value, attr } => {
                let base = self.static_module(value)?;
                let full = format!("{base}.{attr}");
                self.modules.get(&full).map(|_| Rc::from(full.as_str()))
            }
            _ => None,
        }
    }

    /// Records what a call of a module member passes.
    fn record_call(&mut self, func: &Expr, args: &[Arg], span: Span) {
        let site = || {
            Box::new(CallSite {
                args: args
                    .iter()
                    .filter_map(|a| match a {
                        Arg::Pos(x) => Some(Lit::of(x)),
                        _ => None,
                    })
                    .collect(),
                keywords: args
                    .iter()
                    .filter_map(|a| match a {
                        Arg::Kw(k, x, s) => Some((k.clone(), Lit::of(x), *s)),
                        _ => None,
                    })
                    .collect(),
                has_splat: args
                    .iter()
                    .any(|a| matches!(a, Arg::Star(_) | Arg::StarStar(_))),
                target: None,
                in_function: self.frames.len() > 1,
                span,
            })
        };
        match &func.kind {
            ExprKind::Attribute { .. } => {
                // The attribute's reference, recorded before the
                // arguments' own (`eva.blur(eva.channel(0))`).
                if let Some(r) = self
                    .refs
                    .iter_mut()
                    .rev()
                    .find(|r| r.span == func.span && r.call.is_none())
                {
                    r.call = Some(site());
                }
            }
            ExprKind::Name(n) => {
                if let (Res::Global(_), Some(Alias::Member(m, k))) =
                    (n.res, self.aliases.get(&n.id))
                {
                    let (module, member) = (m.clone(), k.clone());
                    self.refs.push(Reference {
                        module,
                        member,
                        span: func.span,
                        call: Some(site()),
                    });
                }
            }
            _ => {}
        }
    }

    /// `x = f(..., x, ...)`: marks the argument `x` as its last use, so the
    /// value moves into the call instead of being shared (R19). Only when
    /// nothing else can see the name until the assignment rebinds it: the
    /// only use in the value, no `try` around it (a caught error would see
    /// the name unbound), and for a global only at the top level, called on
    /// a module member with no other call in the arguments.
    fn mark_take(&mut self, id: &Rc<str>, res: Res, value: &mut Expr) {
        let ExprKind::Call { func, args } = &mut value.kind else {
            return;
        };
        let frame = self.frames.last().unwrap();
        if frame.try_depth > 0 {
            return;
        }
        // Only a native function: a script function could look at the
        // name (a global, or a local shown by the debugger) meanwhile.
        match res {
            Res::Local(_) => {}
            Res::Global(_) if frame.is_module => {}
            _ => return,
        }
        if self.static_function(func).is_none() {
            return;
        }
        let mut uses = Uses {
            id,
            names: 0,
            calls: 0,
            opaque: false,
        };
        uses.expr(func);
        let mut arg_at = None;
        for (i, a) in args.iter().enumerate() {
            match a {
                Arg::Pos(x) | Arg::Kw(_, x, _) => {
                    if let ExprKind::Name(n) = &x.kind
                        && n.id == *id
                    {
                        arg_at = Some(i);
                    }
                    uses.expr(x);
                }
                Arg::Star(x) | Arg::StarStar(x) => uses.expr(x),
            }
        }
        let global = matches!(res, Res::Global(_));
        if uses.names != 1 || uses.opaque || (global && uses.calls > 0) {
            return;
        }
        let Some(i) = arg_at else { return };
        if let Arg::Pos(x) | Arg::Kw(_, x, _) = &mut args[i]
            && let ExprKind::Name(n) = &mut x.kind
            && n.res == res
        {
            n.take = true;
        }
    }

    /// The native function a call target statically is.
    fn static_function(&self, e: &Expr) -> Option<(Rc<str>, Signature)> {
        let (module, member) = match &e.kind {
            ExprKind::Attribute { value, attr } => (self.static_module(value)?, attr.clone()),
            ExprKind::Name(n) => match (n.res, self.aliases.get(&n.id)) {
                (Res::Global(_), Some(Alias::Member(m, k))) => (m.clone(), k.clone()),
                _ => return None,
            },
            _ => return None,
        };
        let m = self.modules.get(&module)?;
        match m.members.get(&member)? {
            Member::Function(f) => Some((f.name.clone(), f.sig.clone())),
            Member::Value(_) => None,
        }
    }

    fn check_call(&mut self, fname: &str, sig: &Signature, args: &[Arg], span: Span) {
        let splat = args
            .iter()
            .any(|a| matches!(a, Arg::Star(_) | Arg::StarStar(_)));
        let n_pos = args.iter().filter(|a| matches!(a, Arg::Pos(_))).count();
        let normal: Vec<&Rc<str>> = sig
            .params
            .iter()
            .filter(|p| p.kind == ParamKind::Normal)
            .map(|p| &p.name)
            .collect();
        if !splat && n_pos > normal.len() && !sig.has_varargs() {
            self.error(
                DiagnosticKind::Call,
                span,
                format!(
                    "{fname}() takes {} positional argument{} but {n_pos} {} given",
                    normal.len(),
                    if normal.len() == 1 { "" } else { "s" },
                    if n_pos == 1 { "was" } else { "were" }
                ),
            );
        }
        let mut given: Vec<Rc<str>> = normal.iter().take(n_pos).map(|n| (*n).clone()).collect();
        for a in args {
            let Arg::Kw(k, _, kspan) = a else { continue };
            let param = sig.params.iter().find(|p| {
                p.name == *k && matches!(p.kind, ParamKind::Normal | ParamKind::KeywordOnly)
            });
            match param {
                Some(_) if given.contains(k) => self.error(
                    DiagnosticKind::Call,
                    *kspan,
                    format!("{fname}() got multiple values for argument '{k}'"),
                ),
                Some(_) => given.push(k.clone()),
                None if sig.has_varkw() => {}
                None => {
                    let names = sig
                        .params
                        .iter()
                        .filter(|p| matches!(p.kind, ParamKind::Normal | ParamKind::KeywordOnly))
                        .map(|p| &*p.name);
                    let suggestion = closest(k, names);
                    self.diags.push(
                        Diagnostic::new(
                            DiagnosticKind::Call,
                            *kspan,
                            format!("{fname}() got an unexpected keyword argument '{k}'"),
                        )
                        .with_suggestion(suggestion),
                    );
                }
            }
        }
        if !splat {
            for p in &sig.params {
                if matches!(p.kind, ParamKind::Normal | ParamKind::KeywordOnly)
                    && p.default.is_none()
                    && !given.contains(&p.name)
                {
                    self.error(
                        DiagnosticKind::Call,
                        span,
                        format!("{fname}() missing required argument: '{}'", p.name),
                    );
                }
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let span = e.span;
        match &mut e.kind {
            ExprKind::Const(_) => {}
            ExprKind::Name(n) => {
                let id = n.id.clone();
                self.check_dunder(&id, span);
                n.res = self.lookup(&id, span);
            }
            ExprKind::FString(parts) => self.fparts(parts),
            ExprKind::List(items) | ExprKind::Tuple(items) | ExprKind::Set(items) => {
                for i in items {
                    self.expr(i);
                }
            }
            ExprKind::Dict(items) => {
                for (k, v) in items {
                    if let Some(k) = k {
                        self.expr(k);
                    }
                    self.expr(v);
                }
            }
            ExprKind::Starred(inner) => self.expr(inner),
            ExprKind::Attribute { value, attr } => {
                self.expr(value);
                if let Some(m) = self.static_module(value) {
                    let module = self.modules.get(&m).cloned();
                    let full = format!("{m}.{attr}");
                    let sub = self.modules.get(&full).is_some();
                    let has = module
                        .as_ref()
                        .is_some_and(|d| d.members.contains_key(&**attr));
                    if has {
                        self.refs.push(Reference {
                            module: m.clone(),
                            member: attr.clone(),
                            span,
                            call: None,
                        });
                    } else if !sub {
                        let suggestion = module
                            .as_ref()
                            .and_then(|d| closest(attr, d.members.keys().map(|k| &**k)));
                        self.diags.push(
                            Diagnostic::new(
                                DiagnosticKind::Name,
                                span,
                                format!("module '{m}' has no attribute '{attr}'"),
                            )
                            .with_suggestion(suggestion),
                        );
                    }
                }
            }
            ExprKind::Subscript { value, index } => {
                self.expr(value);
                self.expr(index);
            }
            ExprKind::Slice { lower, upper, step } => {
                for p in [lower, upper, step].into_iter().flatten() {
                    self.expr(p);
                }
            }
            ExprKind::Call { func, args } => {
                self.expr(func);
                for a in args.iter_mut() {
                    match a {
                        Arg::Pos(x) | Arg::Star(x) | Arg::Kw(_, x, _) | Arg::StarStar(x) => {
                            self.expr(x)
                        }
                    }
                }
                if let Some((fname, sig)) = self.static_function(func) {
                    self.check_call(&fname, &sig, args, span);
                }
                self.record_call(func, args, span);
            }
            ExprKind::BinOp { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::UnaryOp { operand, .. } => self.expr(operand),
            ExprKind::BoolOp { values, .. } => {
                for v in values {
                    self.expr(v);
                }
            }
            ExprKind::Compare { left, ops } => {
                self.expr(left);
                for (_, r) in ops {
                    self.expr(r);
                }
            }
            ExprKind::IfExp { test, body, orelse } => {
                self.expr(test);
                self.expr(body);
                self.expr(orelse);
            }
            ExprKind::Lambda(def) => {
                let def = Rc::get_mut(def).expect("a fresh lambda");
                self.defaults(&mut def.params);
                self.function(def);
            }
            ExprKind::ListComp { elt, gens }
            | ExprKind::SetComp { elt, gens }
            | ExprKind::GenExp { elt, gens } => {
                self.comprehension(gens, &mut [&mut **elt]);
            }
            ExprKind::DictComp { key, value, gens } => {
                self.comprehension(gens, &mut [&mut **key, &mut **value]);
            }
        }
    }

    fn fparts(&mut self, parts: &mut [FStrPart]) {
        for p in parts {
            if let FStrPart::Field { expr, spec, .. } = p {
                self.expr(expr);
                if let Some(s) = spec {
                    self.fparts(s);
                }
            }
        }
    }
}

// ------------------------------------------------------------ last use

/// Counts the uses of a name and the calls in an expression (for
/// [`Resolver::mark_take`]); nested scopes make it opaque.
struct Uses<'a> {
    id: &'a str,
    names: usize,
    calls: usize,
    opaque: bool,
}

impl Uses<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Const(_) => {}
            ExprKind::Name(n) => {
                if &*n.id == self.id {
                    self.names += 1;
                }
            }
            ExprKind::FString(parts) => self.fparts(parts),
            ExprKind::List(items) | ExprKind::Tuple(items) | ExprKind::Set(items) => {
                items.iter().for_each(|i| self.expr(i));
            }
            ExprKind::Dict(items) => {
                for (k, v) in items {
                    if let Some(k) = k {
                        self.expr(k);
                    }
                    self.expr(v);
                }
            }
            ExprKind::Starred(x)
            | ExprKind::Attribute { value: x, .. }
            | ExprKind::UnaryOp { operand: x, .. } => self.expr(x),
            ExprKind::Subscript { value, index } => {
                self.expr(value);
                self.expr(index);
            }
            ExprKind::Slice { lower, upper, step } => {
                [lower, upper, step]
                    .into_iter()
                    .flatten()
                    .for_each(|p| self.expr(p));
            }
            ExprKind::Call { func, args } => {
                self.calls += 1;
                self.expr(func);
                for a in args {
                    match a {
                        Arg::Pos(x) | Arg::Star(x) | Arg::Kw(_, x, _) | Arg::StarStar(x) => {
                            self.expr(x)
                        }
                    }
                }
            }
            ExprKind::BinOp { left, right, .. } => {
                // An operator on a script object may run its own code.
                self.calls += 1;
                self.expr(left);
                self.expr(right);
            }
            ExprKind::BoolOp { values, .. } => values.iter().for_each(|v| self.expr(v)),
            ExprKind::Compare { left, ops } => {
                self.calls += 1;
                self.expr(left);
                ops.iter().for_each(|(_, r)| self.expr(r));
            }
            ExprKind::IfExp { test, body, orelse } => {
                self.expr(test);
                self.expr(body);
                self.expr(orelse);
            }
            ExprKind::Lambda(_)
            | ExprKind::ListComp { .. }
            | ExprKind::SetComp { .. }
            | ExprKind::DictComp { .. }
            | ExprKind::GenExp { .. } => self.opaque = true,
        }
    }

    fn fparts(&mut self, parts: &[FStrPart]) {
        for p in parts {
            if let FStrPart::Field { expr, spec, .. } = p {
                self.expr(expr);
                if let Some(s) = spec {
                    self.fparts(s);
                }
            }
        }
    }
}

// ------------------------------------------------------------ cell fix-up

fn fix_name(n: &mut Name, cells: &BTreeSet<u32>) {
    if let Res::Local(s) = n.res
        && cells.contains(&s)
    {
        n.res = Res::Cell(s);
    }
}

fn fix_cells_stmt(s: &mut Stmt, cells: &BTreeSet<u32>) {
    match &mut s.kind {
        StmtKind::Expr(e) => fix_cells_expr(e, cells),
        StmtKind::Assign { targets, value } => {
            for t in targets {
                fix_cells_expr(t, cells);
            }
            fix_cells_expr(value, cells);
        }
        StmtKind::AugAssign { target, value, .. } => {
            fix_cells_expr(target, cells);
            fix_cells_expr(value, cells);
        }
        StmtKind::AnnAssign { target, value } => {
            fix_cells_expr(target, cells);
            if let Some(v) = value {
                fix_cells_expr(v, cells);
            }
        }
        StmtKind::Return(Some(e)) => fix_cells_expr(e, cells),
        StmtKind::Raise { exc, cause } => {
            for e in [exc, cause].into_iter().flatten() {
                fix_cells_expr(e, cells);
            }
        }
        StmtKind::Del(ts) => {
            for t in ts {
                fix_cells_expr(t, cells);
            }
        }
        StmtKind::Assert { test, msg } => {
            fix_cells_expr(test, cells);
            if let Some(m) = msg {
                fix_cells_expr(m, cells);
            }
        }
        StmtKind::Import(aliases) | StmtKind::ImportFrom { names: aliases, .. } => {
            for a in aliases {
                if let Some(n) = a.asname.as_mut().or(a.bind.as_mut()) {
                    fix_name(n, cells);
                }
            }
        }
        StmtKind::If { test, body, orelse } | StmtKind::While { test, body, orelse } => {
            fix_cells_expr(test, cells);
            for s in body.iter_mut().chain(orelse.iter_mut()) {
                fix_cells_stmt(s, cells);
            }
        }
        StmtKind::For {
            target,
            iter,
            body,
            orelse,
        } => {
            fix_cells_expr(target, cells);
            fix_cells_expr(iter, cells);
            for s in body.iter_mut().chain(orelse.iter_mut()) {
                fix_cells_stmt(s, cells);
            }
        }
        StmtKind::Try {
            body,
            handlers,
            orelse,
            finalbody,
        } => {
            for s in body.iter_mut() {
                fix_cells_stmt(s, cells);
            }
            for h in handlers {
                if let Some(k) = &mut h.kind {
                    fix_cells_expr(k, cells);
                }
                if let Some(n) = &mut h.name {
                    fix_name(n, cells);
                }
                for s in h.body.iter_mut() {
                    fix_cells_stmt(s, cells);
                }
            }
            for s in orelse.iter_mut().chain(finalbody.iter_mut()) {
                fix_cells_stmt(s, cells);
            }
        }
        StmtKind::With { items, body } => {
            for (c, v) in items {
                fix_cells_expr(c, cells);
                if let Some(v) = v {
                    fix_cells_expr(v, cells);
                }
            }
            for s in body.iter_mut() {
                fix_cells_stmt(s, cells);
            }
        }
        StmtKind::FunctionDef { name, def } => {
            fix_name(name, cells);
            // Only the defaults run in this frame.
            let def = Rc::get_mut(def).expect("a fresh function definition");
            for p in def
                .params
                .args
                .iter_mut()
                .chain(def.params.kwonly.iter_mut())
            {
                if let Some(d) = &mut p.default {
                    fix_cells_expr(d, cells);
                }
            }
        }
        StmtKind::Return(None) | StmtKind::Pass | StmtKind::Break | StmtKind::Continue => {}
    }
}

fn fix_cells_expr(e: &mut Expr, cells: &BTreeSet<u32>) {
    match &mut e.kind {
        ExprKind::Name(n) => fix_name(n, cells),
        ExprKind::Const(_) => {}
        ExprKind::FString(parts) => fix_cells_fparts(parts, cells),
        ExprKind::List(items) | ExprKind::Tuple(items) | ExprKind::Set(items) => {
            for i in items {
                fix_cells_expr(i, cells);
            }
        }
        ExprKind::Dict(items) => {
            for (k, v) in items {
                if let Some(k) = k {
                    fix_cells_expr(k, cells);
                }
                fix_cells_expr(v, cells);
            }
        }
        ExprKind::Starred(x) => fix_cells_expr(x, cells),
        ExprKind::Attribute { value, .. } => fix_cells_expr(value, cells),
        ExprKind::Subscript { value, index } => {
            fix_cells_expr(value, cells);
            fix_cells_expr(index, cells);
        }
        ExprKind::Slice { lower, upper, step } => {
            for p in [lower, upper, step].into_iter().flatten() {
                fix_cells_expr(p, cells);
            }
        }
        ExprKind::Call { func, args } => {
            fix_cells_expr(func, cells);
            for a in args {
                match a {
                    Arg::Pos(x) | Arg::Star(x) | Arg::Kw(_, x, _) | Arg::StarStar(x) => {
                        fix_cells_expr(x, cells)
                    }
                }
            }
        }
        ExprKind::BinOp { left, right, .. } => {
            fix_cells_expr(left, cells);
            fix_cells_expr(right, cells);
        }
        ExprKind::UnaryOp { operand, .. } => fix_cells_expr(operand, cells),
        ExprKind::BoolOp { values, .. } => {
            for v in values {
                fix_cells_expr(v, cells);
            }
        }
        ExprKind::Compare { left, ops } => {
            fix_cells_expr(left, cells);
            for (_, r) in ops {
                fix_cells_expr(r, cells);
            }
        }
        ExprKind::IfExp { test, body, orelse } => {
            fix_cells_expr(test, cells);
            fix_cells_expr(body, cells);
            fix_cells_expr(orelse, cells);
        }
        ExprKind::Lambda(def) => {
            let def = Rc::get_mut(def).expect("a fresh lambda");
            for p in def
                .params
                .args
                .iter_mut()
                .chain(def.params.kwonly.iter_mut())
            {
                if let Some(d) = &mut p.default {
                    fix_cells_expr(d, cells);
                }
            }
        }
        ExprKind::ListComp { elt, gens }
        | ExprKind::SetComp { elt, gens }
        | ExprKind::GenExp { elt, gens } => {
            fix_cells_expr(elt, cells);
            fix_cells_gens(gens, cells);
        }
        ExprKind::DictComp { key, value, gens } => {
            fix_cells_expr(key, cells);
            fix_cells_expr(value, cells);
            fix_cells_gens(gens, cells);
        }
    }
}

fn fix_cells_gens(gens: &mut [Comprehension], cells: &BTreeSet<u32>) {
    for g in gens {
        fix_cells_expr(&mut g.target, cells);
        fix_cells_expr(&mut g.iter, cells);
        for c in g.ifs.iter_mut() {
            fix_cells_expr(c, cells);
        }
    }
}

fn fix_cells_fparts(parts: &mut [FStrPart], cells: &BTreeSet<u32>) {
    for p in parts {
        if let FStrPart::Field { expr, spec, .. } = p {
            fix_cells_expr(expr, cells);
            if let Some(s) = spec {
                fix_cells_fparts(s, cells);
            }
        }
    }
}
