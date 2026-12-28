//! # evanalyzer_script
//!
//! The internal script language: a strict subset of Python 3, interpreted
//! in Rust (docs/dev/script_engine.md). What it runs, CPython runs the
//! same; what it doesn't support is refused before the run with its line
//! and a reason, never run differently.
//!
//! ```text
//! let program = compile(source, &modules)?;   // parse + static check
//! program.run(&mut host, &modules, &RunOptions::default())?;
//! ```
//!
//! Scripts only orchestrate what native modules offer: loops,
//! branches and conditions around the commands; no files, clock or
//! network unless a registered module offers them.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod ast;
mod builtin_docs;
mod builtins;
mod diagnostic;
mod format;
mod host;
mod interp;
mod iter;
mod lexer;
mod matplotlib;
mod members;
mod memory;
mod methods;
mod ops;
mod pandas;
mod parser;
mod resolve;
mod scipy;
mod span;
mod stdlib;
mod value;

pub use ast::{BinOp, CmpOp, UnaryOp};
pub use builtin_docs::{BUILTIN_DOCS, BuiltinDoc, builtin_doc};
pub use diagnostic::{Diagnostic, DiagnosticKind};
pub use format::bounded_repr as repr;
pub use host::{
    Args, Asked, CallCtx, CallFrame, DebugAction, Doc, Figure, FileKind, Host, Limits, Member,
    ModuleDef, Modules, NativeError, NativeFn, NativeFunction, NativeObject, ParamKind, ParamSpec,
    Pause, PauseReason, RunOptions, Signature, no_files,
};
pub use interp::{FatalKind, ScriptError, ScriptErrorKind};
pub use matplotlib::register_matplotlib;
pub use members::{ScriptType, TypeMember, function_gives, type_members};
pub use memory::charge_memory;
pub use pandas::{Table, TableBuilder, register_pandas};
pub use resolve::{CallSite, Lit, Reference};
pub use scipy::register_scipy;
pub use span::Span;
pub use stdlib::{StdlibOptions, register_math_statistics, register_stdlib};
pub use value::{Dict, ExcKind, Key, Set, Ty, Value};

/// The built-in names (for completion and highlighting).
pub fn builtin_names() -> &'static [&'static str] {
    builtins::NAMES
}

/// A statement at a script's top level, see [`Program::top_level`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopLevel {
    /// `import ...` or `from ... import ...`.
    Import,
    /// A call on its own (`eva.gaussian_blur(...)`), its span as the call's
    /// [`CallSite`] records it.
    Call(Span),
    /// Anything else: an assignment, a loop, a branch, a function.
    Other(Span),
}

/// A checked script, ready to run (any number of times).
pub struct Program {
    code: ast::ModuleCode,
    references: Vec<Reference>,
    constants: std::collections::HashMap<std::rc::Rc<str>, Lit>,
}

impl Program {
    /// Every use of a module member (`eva.gaussian_blur`), in source order.
    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    /// The value of the constant `name` (`NUCLEI = 1`): assigned once, at
    /// the top level, a value written as a literal. A function's own variable
    /// of the same name isn't told apart.
    pub fn constant(&self, name: &str) -> Option<&Lit> {
        self.constants.get(name)
    }

    /// What each statement at the script's top level is, in order - to
    /// tell a straight-line script (imports and calls) from one with logic.
    pub fn top_level(&self) -> Vec<TopLevel> {
        self.code
            .body
            .iter()
            .map(|stmt| match &stmt.kind {
                ast::StmtKind::Import(_) | ast::StmtKind::ImportFrom { .. } => TopLevel::Import,
                ast::StmtKind::Expr(e) if matches!(e.kind, ast::ExprKind::Call { .. }) => {
                    TopLevel::Call(e.span)
                }
                _ => TopLevel::Other(stmt.span),
            })
            .collect()
    }

    /// Runs the script. `modules` must be the ones it was compiled with.
    pub fn run(
        &self,
        host: &mut dyn Host,
        modules: &Modules,
        options: &RunOptions,
    ) -> Result<(), ScriptError> {
        interp::run(&self.code, host, modules, options)
    }
}

/// The 1-based lines of `source` that start inside a string: indenting one
/// would change the string. None if `source` can't be read.
pub fn lines_inside_strings(source: &str) -> std::collections::BTreeSet<usize> {
    let mut lines = std::collections::BTreeSet::new();
    for token in lexer::tokenize(source).unwrap_or_default() {
        if matches!(token.tok, lexer::Tok::Str(_) | lexer::Tok::FStr(_)) {
            let text = &source[token.span.start as usize..token.span.end as usize];
            let first = token.span.line as usize;
            lines.extend(first + 1..=first + text.matches('\n').count());
        }
    }
    lines
}

/// Parses and statically checks `source`: all problems found, or the
/// program.
pub fn compile(source: &str, modules: &Modules) -> Result<Program, Vec<Diagnostic>> {
    let body = parser::parse_module(source).map_err(|d| vec![d])?;
    let r = resolve::resolve(body, modules)?;
    Ok(Program {
        code: r.code,
        references: r.references,
        constants: r.constants,
    })
}

/// The problems in `source` (empty: it is fine) - for the editor.
pub fn check(source: &str, modules: &Modules) -> Vec<Diagnostic> {
    match compile(source, modules) {
        Ok(_) => Vec::new(),
        Err(d) => d,
    }
}

#[cfg(test)]
mod tests;
