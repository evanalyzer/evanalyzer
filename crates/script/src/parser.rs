//! # parser
//!
//! Tokens to the syntax tree, by recursive descent along Python's grammar.
//! Constructs outside the internal subset (`class`, `global`, `yield`,
//! decorators, ...) are refused here with their place, before anything runs.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::lexer::{FPart, Tok, Token, tokenize, tokenize_expression};
use crate::span::Span;
use std::rc::Rc;

type PResult<T> = Result<T, Diagnostic>;

/// Parses a whole script.
pub fn parse_module(source: &str) -> PResult<Vec<Stmt>> {
    let tokens = tokenize(source)?;
    let mut p = Parser {
        tokens,
        pos: 0,
        depth: 0,
        tall: 0,
    };
    let mut body = Vec::new();
    while !p.at(&Tok::Eof) {
        if p.eat(&Tok::Newline) {
            continue;
        }
        p.statement(&mut body)?;
    }
    Ok(body)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    /// Nesting of expressions and blocks, against a stack overflow.
    depth: u32,
    /// At most how many levels the tree parsed so far in this construct has
    /// (see [`MAX_HEIGHT`]).
    tall: u32,
}

/// How deep expressions and blocks may nest. CPython allows 200
/// parentheses and 100 indentation levels; real scripts stay far below
/// 50, and recursive descent needs ~19 KB of stack per level in a debug
/// build (a few KB optimised), so 50 stays well inside a 2 MB thread.
const MAX_NESTING: u32 = 50;

/// How many levels the syntax tree may have. A chain (`a + b + c`, `a.b.c`,
/// `elif`) nests in the tree without any bracket - resolving, running and
/// freeing the tree need stack for each of its levels.
const MAX_HEIGHT: u32 = 250;

fn name(id: Rc<str>) -> Name {
    Name {
        id,
        res: Res::Unresolved,
        take: false,
    }
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.tokens[self.pos].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        let i = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[i].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn at(&self, t: &Tok) -> bool {
        self.peek() == t
    }

    fn at_op(&self, op: &str) -> bool {
        matches!(self.peek(), Tok::Op(o) if *o == op)
    }

    fn at_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Kw(k) if *k == kw)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.at(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if self.at_op(op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.at_kw(kw) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn unexpected(&self) -> Diagnostic {
        let msg = match self.peek() {
            Tok::Eof => "unexpected end of the script".to_string(),
            Tok::Newline => "invalid syntax: the line ends too early".to_string(),
            Tok::Indent => "unexpected indent".to_string(),
            Tok::Dedent => "unindent does not match the code before".to_string(),
            _ => "invalid syntax".to_string(),
        };
        Diagnostic::syntax(self.span(), msg)
    }

    fn enter(&mut self) -> PResult<()> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            self.depth -= 1;
            return Err(Diagnostic::syntax(
                self.span(),
                format!("too deeply nested (at most {MAX_NESTING} levels)"),
            ));
        }
        Ok(())
    }

    /// Parses one construct: its height counts from 0, not on top of what
    /// was parsed before it.
    fn scoped<T>(&mut self, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        let before = std::mem::take(&mut self.tall);
        let r = parse(self);
        self.tall = self.tall.max(before);
        r
    }

    /// One level further in: a bracket, a block, a sign.
    fn level<T>(&mut self, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        self.enter()?;
        let r = self.scoped(|p| {
            let v = parse(p)?;
            p.grow()?;
            Ok(v)
        });
        self.depth -= 1;
        r
    }

    /// The tree gets a level above what this construct has so far.
    fn grow(&mut self) -> PResult<()> {
        self.tall += 1;
        if self.tall > MAX_HEIGHT {
            return Err(Diagnostic::syntax(
                self.prev_span(),
                format!(
                    "too long a chain (at most {MAX_HEIGHT} operators, calls or 'elif' in a row)"
                ),
            ));
        }
        Ok(())
    }

    fn expect_op(&mut self, op: &str) -> PResult<()> {
        if self.eat_op(op) {
            Ok(())
        } else if matches!(self.peek(), Tok::Newline | Tok::Eof) || op == ":" {
            Err(Diagnostic::syntax(self.span(), format!("expected '{op}'")))
        } else {
            Err(self.unexpected())
        }
    }

    fn expect_kw(&mut self, kw: &str) -> PResult<()> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            Err(Diagnostic::syntax(self.span(), format!("expected '{kw}'")))
        }
    }

    fn expect_name(&mut self) -> PResult<Rc<str>> {
        match self.peek().clone() {
            Tok::Name(n) => {
                self.pos += 1;
                Ok(n)
            }
            Tok::Kw(k) => Err(Diagnostic::syntax(
                self.span(),
                format!("'{k}' is a keyword and cannot be used as a name"),
            )),
            _ => Err(Diagnostic::syntax(self.span(), "expected a name")),
        }
    }

    // ---------------------------------------------------------------- statements

    fn statement(&mut self, out: &mut Vec<Stmt>) -> PResult<()> {
        let start = self.span();
        match self.peek().clone() {
            Tok::Indent => return Err(Diagnostic::syntax(start, "unexpected indent")),
            Tok::Kw("if") => out.push(self.if_stmt()?),
            Tok::Kw("while") => {
                self.pos += 1;
                let test = self.named_test()?;
                let body = self.block()?;
                let orelse = self.else_block()?;
                out.push(Stmt {
                    kind: StmtKind::While { test, body, orelse },
                    span: start,
                });
            }
            Tok::Kw("for") => {
                self.pos += 1;
                let target = self.target_list()?;
                self.expect_kw("in")?;
                let iter = self.testlist_star()?;
                let body = self.block()?;
                let orelse = self.else_block()?;
                out.push(Stmt {
                    kind: StmtKind::For {
                        target,
                        iter,
                        body,
                        orelse,
                    },
                    span: start,
                });
            }
            Tok::Kw("try") => out.push(self.try_stmt()?),
            Tok::Kw("with") => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    let ctx = self.test()?;
                    let var = if self.eat_kw("as") {
                        let t = self.unary_target()?;
                        check_target(&t)?;
                        Some(t)
                    } else {
                        None
                    };
                    items.push((ctx, var));
                    if !self.eat_op(",") {
                        break;
                    }
                }
                let body = self.block()?;
                out.push(Stmt {
                    kind: StmtKind::With { items, body },
                    span: start,
                });
            }
            Tok::Kw("def") => out.push(self.funcdef()?),
            Tok::Kw("class") => return Err(Diagnostic::unsupported(start, "'class'")),
            Tok::Kw("async") => return Err(Diagnostic::unsupported(start, "'async'")),
            Tok::Op("@") => return Err(Diagnostic::unsupported(start, "a decorator")),
            Tok::Name(n) if &*n == "match" && self.line_ends_with_colon() => {
                return Err(Diagnostic::unsupported(start, "the 'match' statement"));
            }
            _ => self.simple_statements(out)?,
        }
        Ok(())
    }

    fn line_ends_with_colon(&self) -> bool {
        let mut i = self.pos;
        while i < self.tokens.len() && !matches!(self.tokens[i].tok, Tok::Newline | Tok::Eof) {
            i += 1;
        }
        i > self.pos && matches!(self.tokens[i - 1].tok, Tok::Op(":"))
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        self.scoped(Self::if_stmt_inner)
    }

    fn if_stmt_inner(&mut self) -> PResult<Stmt> {
        let mut branches = Vec::new();
        loop {
            let start = self.span();
            self.pos += 1; // if / elif
            let test = self.named_test()?;
            let body = self.block()?;
            branches.push((start, test, body));
            self.grow()?;
            if !self.at_kw("elif") {
                break;
            }
        }
        let mut orelse = self.else_block()?;
        // An `elif` is an `if` in the `else` of the one before it.
        let (first, rest) = {
            let mut branches = branches.into_iter();
            (branches.next().expect("one 'if'"), branches)
        };
        for (span, test, body) in rest.rev() {
            orelse = vec![Stmt {
                kind: StmtKind::If { test, body, orelse },
                span,
            }];
        }
        let (span, test, body) = first;
        Ok(Stmt {
            kind: StmtKind::If { test, body, orelse },
            span,
        })
    }

    fn else_block(&mut self) -> PResult<Vec<Stmt>> {
        if self.eat_kw("else") {
            self.block()
        } else {
            Ok(Vec::new())
        }
    }

    fn try_stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        self.pos += 1;
        let body = self.block()?;
        let mut handlers = Vec::new();
        while self.at_kw("except") {
            let hspan = self.span();
            self.pos += 1;
            if self.at_op("*") {
                return Err(Diagnostic::unsupported(hspan, "'except*'"));
            }
            let mut kind = None;
            let mut hname = None;
            if !self.at_op(":") {
                kind = Some(self.test()?);
                if self.eat_kw("as") {
                    hname = Some(name(self.expect_name()?));
                }
            }
            let hbody = self.block()?;
            handlers.push(Handler {
                kind,
                name: hname,
                body: hbody,
                span: hspan,
            });
        }
        let orelse = if !handlers.is_empty() {
            self.else_block()?
        } else {
            Vec::new()
        };
        let finalbody = if self.eat_kw("finally") {
            self.block()?
        } else {
            Vec::new()
        };
        if handlers.is_empty() && finalbody.is_empty() {
            return Err(Diagnostic::syntax(
                self.span(),
                "expected 'except' or 'finally' block",
            ));
        }
        Ok(Stmt {
            kind: StmtKind::Try {
                body,
                handlers,
                orelse,
                finalbody,
            },
            span: start,
        })
    }

    fn funcdef(&mut self) -> PResult<Stmt> {
        let start = self.span();
        self.pos += 1;
        let fname = self.expect_name()?;
        self.expect_op("(")?;
        let params = self.params(")", true)?;
        self.expect_op(")")?;
        if self.eat_op("->") {
            self.test()?;
        }
        let body = self.block()?;
        let def = Rc::new(FuncDef {
            name: fname.clone(),
            params,
            body,
            span: start,
            is_lambda: false,
            scope: Scope::default(),
        });
        Ok(Stmt {
            kind: StmtKind::FunctionDef {
                name: name(fname),
                def,
            },
            span: start,
        })
    }

    /// Parameters up to `close` (`)` for def, `:` for lambda).
    fn params(&mut self, close: &str, annotations: bool) -> PResult<Params> {
        let mut p = Params::default();
        let mut bare_star = None;
        let mut star_seen = false;
        let mut default_seen = false;
        while !self.at_op(close) {
            let pspan = self.span();
            if self.eat_op("/") {
                return Err(Diagnostic::unsupported(
                    pspan,
                    "a positional-only parameter marker '/'",
                ));
            }
            if self.eat_op("**") {
                let n = self.expect_name()?;
                if annotations && self.eat_op(":") {
                    self.test()?;
                }
                p.kwarg = Some(Param {
                    name: name(n),
                    default: None,
                    span: pspan,
                });
                self.eat_op(",");
                if !self.at_op(close) {
                    return Err(Diagnostic::syntax(
                        self.span(),
                        "arguments cannot follow var-keyword argument",
                    ));
                }
                break;
            }
            if self.eat_op("*") {
                if star_seen {
                    return Err(Diagnostic::syntax(pspan, "* argument may appear only once"));
                }
                star_seen = true;
                if let Tok::Name(_) = self.peek() {
                    let n = self.expect_name()?;
                    if annotations && self.eat_op(":") {
                        self.test()?;
                    }
                    p.vararg = Some(Param {
                        name: name(n),
                        default: None,
                        span: pspan,
                    });
                } else {
                    bare_star = Some(pspan);
                }
            } else {
                let n = self.expect_name()?;
                if annotations && self.eat_op(":") {
                    self.test()?;
                }
                let default = if self.eat_op("=") {
                    Some(self.test()?)
                } else {
                    None
                };
                let param = Param {
                    name: name(n),
                    default,
                    span: pspan,
                };
                if star_seen {
                    p.kwonly.push(param);
                } else {
                    if param.default.is_some() {
                        default_seen = true;
                    } else if default_seen {
                        return Err(Diagnostic::syntax(
                            pspan,
                            "parameter without a default follows parameter with a default",
                        ));
                    }
                    p.args.push(param);
                }
            }
            if !self.eat_op(",") {
                break;
            }
        }
        if let Some(span) = bare_star.filter(|_| p.kwonly.is_empty()) {
            return Err(Diagnostic::syntax(
                span,
                "named arguments must follow bare *",
            ));
        }
        let mut seen: Vec<&str> = Vec::new();
        let all = p
            .args
            .iter()
            .chain(p.vararg.iter())
            .chain(p.kwonly.iter())
            .chain(p.kwarg.iter());
        for param in all {
            if seen.contains(&&*param.name.id) {
                return Err(Diagnostic::syntax(
                    param.span,
                    format!(
                        "duplicate argument '{}' in function definition",
                        param.name.id
                    ),
                ));
            }
            seen.push(&param.name.id);
        }
        Ok(p)
    }

    /// `:` then the statements of a block (on the same line or indented).
    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.level(Self::block_inner)
    }

    fn block_inner(&mut self) -> PResult<Vec<Stmt>> {
        self.expect_op(":")?;
        let mut body = Vec::new();
        if self.eat(&Tok::Newline) {
            if !self.eat(&Tok::Indent) {
                return Err(Diagnostic::syntax(
                    self.span(),
                    "expected an indented block",
                ));
            }
            while !self.eat(&Tok::Dedent) {
                if self.at(&Tok::Eof) {
                    break;
                }
                self.statement(&mut body)?;
            }
        } else {
            self.simple_statements(&mut body)?;
        }
        Ok(body)
    }

    fn simple_statements(&mut self, out: &mut Vec<Stmt>) -> PResult<()> {
        loop {
            out.push(self.small_statement()?);
            if !self.eat_op(";") {
                break;
            }
            if matches!(self.peek(), Tok::Newline | Tok::Eof) {
                break;
            }
        }
        if !self.eat(&Tok::Newline) && !self.at(&Tok::Eof) {
            return Err(self.unexpected());
        }
        Ok(())
    }

    fn small_statement(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let kind = match self.peek().clone() {
            Tok::Kw("pass") => {
                self.pos += 1;
                StmtKind::Pass
            }
            Tok::Kw("break") => {
                self.pos += 1;
                StmtKind::Break
            }
            Tok::Kw("continue") => {
                self.pos += 1;
                StmtKind::Continue
            }
            Tok::Kw("return") => {
                self.pos += 1;
                if matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::Op(";")) {
                    StmtKind::Return(None)
                } else {
                    StmtKind::Return(Some(self.testlist_star()?))
                }
            }
            Tok::Kw("raise") => {
                self.pos += 1;
                if matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::Op(";")) {
                    StmtKind::Raise {
                        exc: None,
                        cause: None,
                    }
                } else {
                    let exc = Some(self.test()?);
                    let cause = if self.eat_kw("from") {
                        Some(self.test()?)
                    } else {
                        None
                    };
                    StmtKind::Raise { exc, cause }
                }
            }
            Tok::Kw("global") => return Err(Diagnostic::unsupported(start, "'global'")),
            Tok::Kw("nonlocal") => return Err(Diagnostic::unsupported(start, "'nonlocal'")),
            Tok::Kw("del") => {
                self.pos += 1;
                let mut targets = Vec::new();
                loop {
                    let t = self.bitor()?;
                    check_del_target(&t)?;
                    targets.push(t);
                    if !self.eat_op(",") || matches!(self.peek(), Tok::Newline | Tok::Eof) {
                        break;
                    }
                }
                StmtKind::Del(targets)
            }
            Tok::Kw("assert") => {
                self.pos += 1;
                let test = self.test()?;
                let msg = if self.eat_op(",") {
                    Some(self.test()?)
                } else {
                    None
                };
                StmtKind::Assert { test, msg }
            }
            Tok::Kw("import") => {
                self.pos += 1;
                let mut names = Vec::new();
                loop {
                    let aspan = self.span();
                    let dotted = self.dotted_name()?;
                    let first: Rc<str> = Rc::from(dotted.split('.').next().unwrap());
                    let asname = if self.eat_kw("as") {
                        Some(name(self.expect_name()?))
                    } else {
                        None
                    };
                    let bind = if asname.is_none() {
                        Some(name(first))
                    } else {
                        None
                    };
                    names.push(Alias {
                        name: Rc::from(dotted.as_str()),
                        asname,
                        bind,
                        span: aspan.to(self.prev_span()),
                    });
                    if !self.eat_op(",") {
                        break;
                    }
                }
                StmtKind::Import(names)
            }
            Tok::Kw("from") => {
                self.pos += 1;
                if self.at_op(".") || self.at_op("...") {
                    return Err(Diagnostic::unsupported(self.span(), "a relative import"));
                }
                let module = self.dotted_name()?;
                self.expect_kw("import")?;
                let mut names = Vec::new();
                let mut star = false;
                if self.eat_op("*") {
                    star = true;
                } else {
                    let paren = self.eat_op("(");
                    loop {
                        let aspan = self.span();
                        let n = self.expect_name()?;
                        let asname = if self.eat_kw("as") {
                            Some(name(self.expect_name()?))
                        } else {
                            None
                        };
                        let bind = if asname.is_none() {
                            Some(name(n.clone()))
                        } else {
                            None
                        };
                        names.push(Alias {
                            name: n,
                            asname,
                            bind,
                            span: aspan.to(self.prev_span()),
                        });
                        if !self.eat_op(",") {
                            break;
                        }
                        if paren && self.at_op(")") {
                            break;
                        }
                    }
                    if paren {
                        self.expect_op(")")?;
                    }
                }
                StmtKind::ImportFrom {
                    module: Rc::from(module.as_str()),
                    names,
                    star,
                }
            }
            Tok::Kw("yield") => return Err(Diagnostic::unsupported(start, "'yield'")),
            _ => return self.expr_statement(),
        };
        Ok(Stmt {
            kind,
            span: start.to(self.prev_span()),
        })
    }

    fn dotted_name(&mut self) -> PResult<String> {
        let mut s = self.expect_name()?.to_string();
        while self.eat_op(".") {
            s.push('.');
            s.push_str(&self.expect_name()?);
        }
        Ok(s)
    }

    fn expr_statement(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let first = self.testlist_star()?;
        if self.eat_op(":") {
            // Annotated assignment: the annotation is read and ignored.
            if !matches!(
                first.kind,
                ExprKind::Name(_) | ExprKind::Attribute { .. } | ExprKind::Subscript { .. }
            ) {
                return Err(Diagnostic::syntax(
                    first.span,
                    "only single target (not tuple) can be annotated",
                ));
            }
            self.test()?;
            let value = if self.eat_op("=") {
                Some(self.testlist_star()?)
            } else {
                None
            };
            return Ok(Stmt {
                kind: StmtKind::AnnAssign {
                    target: first,
                    value,
                },
                span: start.to(self.prev_span()),
            });
        }
        if let Tok::Op(op) = self.peek() {
            let aug = match *op {
                "+=" => Some(BinOp::Add),
                "-=" => Some(BinOp::Sub),
                "*=" => Some(BinOp::Mul),
                "/=" => Some(BinOp::Div),
                "//=" => Some(BinOp::FloorDiv),
                "%=" => Some(BinOp::Mod),
                "**=" => Some(BinOp::Pow),
                "<<=" => Some(BinOp::LShift),
                ">>=" => Some(BinOp::RShift),
                "|=" => Some(BinOp::BitOr),
                "^=" => Some(BinOp::BitXor),
                "&=" => Some(BinOp::BitAnd),
                "@=" => return Err(Diagnostic::unsupported(self.span(), "the '@' operator")),
                _ => None,
            };
            if let Some(op) = aug {
                self.pos += 1;
                if !matches!(
                    first.kind,
                    ExprKind::Name(_) | ExprKind::Attribute { .. } | ExprKind::Subscript { .. }
                ) {
                    return Err(Diagnostic::syntax(
                        first.span,
                        format!(
                            "'{}' is an illegal expression for augmented assignment",
                            describe(&first)
                        ),
                    ));
                }
                if self.at_kw("yield") {
                    return Err(Diagnostic::unsupported(self.span(), "'yield'"));
                }
                let value = self.testlist_star()?;
                return Ok(Stmt {
                    kind: StmtKind::AugAssign {
                        target: first,
                        op,
                        value,
                    },
                    span: start.to(self.prev_span()),
                });
            }
        }
        if self.at_op("=") {
            let mut targets = vec![first];
            let mut value;
            loop {
                self.expect_op("=")?;
                if self.at_kw("yield") {
                    return Err(Diagnostic::unsupported(self.span(), "'yield'"));
                }
                value = self.testlist_star()?;
                if self.at_op("=") {
                    targets.push(value);
                } else {
                    break;
                }
            }
            for t in &targets {
                check_target(t)?;
            }
            if let ExprKind::Starred(_) = value.kind {
                return Err(Diagnostic::syntax(
                    value.span,
                    "can't use starred expression here",
                ));
            }
            return Ok(Stmt {
                kind: StmtKind::Assign { targets, value },
                span: start.to(self.prev_span()),
            });
        }
        if let ExprKind::Starred(_) = first.kind {
            return Err(Diagnostic::syntax(
                first.span,
                "can't use starred expression here",
            ));
        }
        Ok(Stmt {
            span: start.to(self.prev_span()),
            kind: StmtKind::Expr(first),
        })
    }

    // ---------------------------------------------------------------- expressions

    /// `for` targets: expressions up to `in` (no comparison operators).
    fn target_list(&mut self) -> PResult<Expr> {
        let start = self.span();
        let first = self.unary_target()?;
        if !self.at_op(",") {
            check_target(&first)?;
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_op(",") {
            if self.at_kw("in") || self.at_op("=") {
                break;
            }
            items.push(self.unary_target()?);
        }
        let t = Expr::new(ExprKind::Tuple(items), start.to(self.prev_span()));
        check_target(&t)?;
        Ok(t)
    }

    fn unary_target(&mut self) -> PResult<Expr> {
        let start = self.span();
        if self.eat_op("*") {
            let inner = self.bitor()?;
            return Ok(Expr::new(
                ExprKind::Starred(Box::new(inner)),
                start.to(self.prev_span()),
            ));
        }
        self.bitor()
    }

    /// Expressions separated by commas: a tuple if there is a comma.
    fn testlist_star(&mut self) -> PResult<Expr> {
        let start = self.span();
        let first = self.test_or_star()?;
        if !self.at_op(",") {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_op(",") {
            if self.ends_list() {
                break;
            }
            items.push(self.test_or_star()?);
        }
        Ok(Expr::new(
            ExprKind::Tuple(items),
            start.to(self.prev_span()),
        ))
    }

    fn ends_list(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Newline
                | Tok::Eof
                | Tok::Op("=")
                | Tok::Op(")")
                | Tok::Op("]")
                | Tok::Op("}")
                | Tok::Op(";")
                | Tok::Op(":")
        ) || matches!(self.peek(), Tok::Op(o) if o.ends_with('=') && o.len() >= 2 && !matches!(*o, "==" | "<=" | ">=" | "!="))
    }

    fn test_or_star(&mut self) -> PResult<Expr> {
        let start = self.span();
        if self.eat_op("*") {
            let inner = self.bitor()?;
            return Ok(Expr::new(
                ExprKind::Starred(Box::new(inner)),
                start.to(self.prev_span()),
            ));
        }
        self.test()
    }

    fn named_test(&mut self) -> PResult<Expr> {
        let e = self.test()?;
        if self.at_op(":=") {
            return Err(Diagnostic::unsupported(
                self.span(),
                "the walrus operator ':='",
            ));
        }
        Ok(e)
    }

    fn test(&mut self) -> PResult<Expr> {
        self.level(Self::test_inner)
    }

    fn test_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        if self.at_kw("lambda") {
            return self.lambda();
        }
        if self.at_kw("yield") {
            return Err(Diagnostic::unsupported(start, "'yield'"));
        }
        if self.at_kw("await") {
            return Err(Diagnostic::unsupported(start, "'await'"));
        }
        let body = self.or_test()?;
        if self.at_op(":=") {
            return Err(Diagnostic::unsupported(
                self.span(),
                "the walrus operator ':='",
            ));
        }
        if self.eat_kw("if") {
            let cond = self.or_test()?;
            if !self.eat_kw("else") {
                return Err(Diagnostic::syntax(
                    self.span(),
                    "expected 'else' after 'if' expression",
                ));
            }
            let orelse = self.test()?;
            return Ok(Expr::new(
                ExprKind::IfExp {
                    test: Box::new(cond),
                    body: Box::new(body),
                    orelse: Box::new(orelse),
                },
                start.to(self.prev_span()),
            ));
        }
        Ok(body)
    }

    fn test_no_cond(&mut self) -> PResult<Expr> {
        if self.at_kw("lambda") {
            return self.lambda();
        }
        self.or_test()
    }

    fn lambda(&mut self) -> PResult<Expr> {
        let start = self.span();
        self.pos += 1;
        let params = self.params(":", false)?;
        self.expect_op(":")?;
        let body = self.test()?;
        let bspan = body.span;
        let def = Rc::new(FuncDef {
            name: Rc::from("<lambda>"),
            params,
            body: vec![Stmt {
                kind: StmtKind::Return(Some(body)),
                span: bspan,
            }],
            span: start,
            is_lambda: true,
            scope: Scope::default(),
        });
        Ok(Expr::new(ExprKind::Lambda(def), start.to(self.prev_span())))
    }

    fn or_test(&mut self) -> PResult<Expr> {
        let start = self.span();
        let first = self.and_test()?;
        if !self.at_kw("or") {
            return Ok(first);
        }
        let mut values = vec![first];
        while self.eat_kw("or") {
            values.push(self.and_test()?);
        }
        Ok(Expr::new(
            ExprKind::BoolOp { and: false, values },
            start.to(self.prev_span()),
        ))
    }

    fn and_test(&mut self) -> PResult<Expr> {
        let start = self.span();
        let first = self.not_test()?;
        if !self.at_kw("and") {
            return Ok(first);
        }
        let mut values = vec![first];
        while self.eat_kw("and") {
            values.push(self.not_test()?);
        }
        Ok(Expr::new(
            ExprKind::BoolOp { and: true, values },
            start.to(self.prev_span()),
        ))
    }

    fn not_test(&mut self) -> PResult<Expr> {
        if !self.at_kw("not") {
            return self.not_test_inner();
        }
        self.level(Self::not_test_inner)
    }

    fn not_test_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        if self.eat_kw("not") {
            let operand = self.not_test()?;
            return Ok(Expr::new(
                ExprKind::UnaryOp {
                    op: UnaryOp::Not,
                    operand: Box::new(operand),
                },
                start.to(self.prev_span()),
            ));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> PResult<Expr> {
        let start = self.span();
        let left = self.bitor()?;
        let mut ops = Vec::new();
        loop {
            let op = match self.peek() {
                Tok::Op("==") => CmpOp::Eq,
                Tok::Op("!=") => CmpOp::NotEq,
                Tok::Op("<") => CmpOp::Lt,
                Tok::Op("<=") => CmpOp::LtE,
                Tok::Op(">") => CmpOp::Gt,
                Tok::Op(">=") => CmpOp::GtE,
                Tok::Kw("in") => CmpOp::In,
                Tok::Kw("is") => {
                    if matches!(self.peek_at(1), Tok::Kw("not")) {
                        self.pos += 1;
                        CmpOp::IsNot
                    } else {
                        CmpOp::Is
                    }
                }
                Tok::Kw("not") if matches!(self.peek_at(1), Tok::Kw("in")) => {
                    self.pos += 1;
                    CmpOp::NotIn
                }
                _ => break,
            };
            self.pos += 1;
            ops.push((op, self.bitor()?));
        }
        if ops.is_empty() {
            return Ok(left);
        }
        Ok(Expr::new(
            ExprKind::Compare {
                left: Box::new(left),
                ops,
            },
            start.to(self.prev_span()),
        ))
    }

    /// `|`, `^`, `&`, shifts, `+ -`, `* / // %` by precedence climbing:
    /// one frame per operand instead of one per precedence level.
    fn bitor(&mut self) -> PResult<Expr> {
        self.binary(0)
    }

    fn binary_op(&self) -> Option<(BinOp, u8)> {
        let Tok::Op(o) = self.peek() else { return None };
        Some(match *o {
            "|" => (BinOp::BitOr, 0),
            "^" => (BinOp::BitXor, 1),
            "&" => (BinOp::BitAnd, 2),
            "<<" => (BinOp::LShift, 3),
            ">>" => (BinOp::RShift, 3),
            "+" => (BinOp::Add, 4),
            "-" => (BinOp::Sub, 4),
            "*" => (BinOp::Mul, 5),
            "/" => (BinOp::Div, 5),
            "//" => (BinOp::FloorDiv, 5),
            "%" => (BinOp::Mod, 5),
            _ => return None,
        })
    }

    fn binary(&mut self, min_level: u8) -> PResult<Expr> {
        self.scoped(|p| p.binary_inner(min_level))
    }

    fn binary_inner(&mut self, min_level: u8) -> PResult<Expr> {
        let start = self.span();
        let mut left = self.factor()?;
        loop {
            if self.at_op("@") {
                return Err(Diagnostic::unsupported(self.span(), "the '@' operator"));
            }
            let Some((op, level)) = self.binary_op() else {
                break;
            };
            if level < min_level {
                break;
            }
            self.pos += 1;
            let right = self.binary(level + 1)?;
            self.grow()?;
            left = Expr::new(
                ExprKind::BinOp {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                start.to(self.prev_span()),
            );
        }
        Ok(left)
    }

    fn factor(&mut self) -> PResult<Expr> {
        if !matches!(self.peek(), Tok::Op("-" | "+" | "~")) {
            return self.factor_inner();
        }
        self.level(Self::factor_inner)
    }

    fn factor_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        let op = match self.peek() {
            Tok::Op("-") => Some(UnaryOp::Neg),
            Tok::Op("+") => Some(UnaryOp::Pos),
            Tok::Op("~") => Some(UnaryOp::Invert),
            _ => None,
        };
        if let Some(op) = op {
            self.pos += 1;
            let operand = self.factor()?;
            // Fold a negative number literal, so `-9223372036854775808` works.
            if op == UnaryOp::Neg
                && let ExprKind::Const(Const::Float(f)) = operand.kind
            {
                return Ok(Expr::new(
                    ExprKind::Const(Const::Float(-f)),
                    start.to(operand.span),
                ));
            }
            return Ok(Expr::new(
                ExprKind::UnaryOp {
                    op,
                    operand: Box::new(operand),
                },
                start.to(self.prev_span()),
            ));
        }
        self.power()
    }

    fn power(&mut self) -> PResult<Expr> {
        let start = self.span();
        let base = self.primary()?;
        if self.eat_op("**") {
            let exp = self.level(Self::factor)?;
            return Ok(Expr::new(
                ExprKind::BinOp {
                    left: Box::new(base),
                    op: BinOp::Pow,
                    right: Box::new(exp),
                },
                start.to(self.prev_span()),
            ));
        }
        Ok(base)
    }

    fn primary(&mut self) -> PResult<Expr> {
        self.scoped(Self::primary_inner)
    }

    fn primary_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        let mut e = self.atom()?;
        loop {
            e = if self.eat_op("(") {
                self.call_trailer(e, start)?
            } else if self.eat_op("[") {
                self.subscript_trailer(e, start)?
            } else if self.eat_op(".") {
                self.attribute_trailer(e, start)?
            } else {
                return Ok(e);
            };
            self.grow()?;
        }
    }

    fn call_trailer(&mut self, func: Expr, start: Span) -> PResult<Expr> {
        let args = self.call_args()?;
        self.expect_op(")")?;
        Ok(Expr::new(
            ExprKind::Call {
                func: Box::new(func),
                args,
            },
            start.to(self.prev_span()),
        ))
    }

    fn subscript_trailer(&mut self, value: Expr, start: Span) -> PResult<Expr> {
        let index = self.subscript_list()?;
        self.expect_op("]")?;
        Ok(Expr::new(
            ExprKind::Subscript {
                value: Box::new(value),
                index: Box::new(index),
            },
            start.to(self.prev_span()),
        ))
    }

    fn attribute_trailer(&mut self, value: Expr, start: Span) -> PResult<Expr> {
        let aspan = self.span();
        let attr = self.expect_name()?;
        if attr.starts_with("__") && attr.ends_with("__") && &*attr != "__name__" {
            return Err(Diagnostic::unsupported(
                aspan,
                &format!("the attribute '{attr}'"),
            ));
        }
        Ok(Expr::new(
            ExprKind::Attribute {
                value: Box::new(value),
                attr,
            },
            start.to(self.prev_span()),
        ))
    }

    fn call_args(&mut self) -> PResult<Vec<Arg>> {
        let mut args = Vec::new();
        let mut kw_seen = false;
        while !self.at_op(")") {
            let aspan = self.span();
            if self.eat_op("**") {
                args.push(Arg::StarStar(self.test()?));
                kw_seen = true;
            } else if self.eat_op("*") {
                if args.iter().any(|a| matches!(a, Arg::StarStar(_))) {
                    return Err(Diagnostic::syntax(
                        aspan,
                        "iterable argument unpacking follows keyword argument unpacking",
                    ));
                }
                args.push(Arg::Star(self.test()?));
            } else if matches!(self.peek(), Tok::Name(_)) && matches!(self.peek_at(1), Tok::Op("="))
            {
                let n = self.expect_name()?;
                self.pos += 1;
                let v = self.test()?;
                if args
                    .iter()
                    .any(|a| matches!(a, Arg::Kw(k, _, _) if *k == n))
                {
                    return Err(Diagnostic::syntax(
                        aspan,
                        format!("keyword argument repeated: {n}"),
                    ));
                }
                args.push(Arg::Kw(n, v, aspan));
                kw_seen = true;
            } else {
                let v = self.test()?;
                if self.at_kw("for") {
                    let gens = self.comp_for()?;
                    let span = aspan.to(self.prev_span());
                    let genexp = Expr::new(
                        ExprKind::GenExp {
                            elt: Box::new(v),
                            gens,
                        },
                        span,
                    );
                    if !args.is_empty() || !self.at_op(")") {
                        return Err(Diagnostic::syntax(
                            span,
                            "Generator expression must be parenthesized",
                        ));
                    }
                    args.push(Arg::Pos(genexp));
                    break;
                }
                if kw_seen {
                    return Err(Diagnostic::syntax(
                        aspan,
                        "positional argument follows keyword argument",
                    ));
                }
                args.push(Arg::Pos(v));
            }
            if !self.eat_op(",") {
                break;
            }
        }
        Ok(args)
    }

    fn subscript_list(&mut self) -> PResult<Expr> {
        let start = self.span();
        let first = self.subscript()?;
        if !self.at_op(",") {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_op(",") {
            if self.at_op("]") {
                break;
            }
            items.push(self.subscript()?);
        }
        Ok(Expr::new(
            ExprKind::Tuple(items),
            start.to(self.prev_span()),
        ))
    }

    fn subscript(&mut self) -> PResult<Expr> {
        let start = self.span();
        let lower = if self.at_op(":") {
            None
        } else {
            let e = self.test()?;
            if !self.at_op(":") {
                return Ok(e);
            }
            Some(Box::new(e))
        };
        self.expect_op(":")?;
        let upper = if self.at_op(":") || self.at_op("]") || self.at_op(",") {
            None
        } else {
            Some(Box::new(self.test()?))
        };
        let step = if self.eat_op(":") {
            if self.at_op("]") || self.at_op(",") {
                None
            } else {
                Some(Box::new(self.test()?))
            }
        } else {
            None
        };
        Ok(Expr::new(
            ExprKind::Slice { lower, upper, step },
            start.to(self.prev_span()),
        ))
    }

    fn comp_for(&mut self) -> PResult<Vec<Comprehension>> {
        let mut gens = Vec::new();
        while self.at_kw("for") || self.at_kw("async") {
            if self.at_kw("async") {
                return Err(Diagnostic::unsupported(self.span(), "'async'"));
            }
            self.pos += 1;
            let target = self.target_list()?;
            self.expect_kw("in")?;
            let iter = self.or_test()?;
            let mut ifs = Vec::new();
            while self.eat_kw("if") {
                ifs.push(self.test_no_cond()?);
            }
            gens.push(Comprehension { target, iter, ifs });
            self.grow()?;
        }
        Ok(gens)
    }

    fn atom(&mut self) -> PResult<Expr> {
        let start = self.span();
        let kind = match self.peek() {
            Tok::Name(n) => {
                let n = n.clone();
                self.pos += 1;
                ExprKind::Name(name(n))
            }
            &Tok::Int(i) => {
                self.pos += 1;
                ExprKind::Const(Const::Int(i))
            }
            &Tok::Float(f) => {
                self.pos += 1;
                ExprKind::Const(Const::Float(f))
            }
            Tok::Kw("None") => {
                self.pos += 1;
                ExprKind::Const(Const::None)
            }
            Tok::Kw("True") => {
                self.pos += 1;
                ExprKind::Const(Const::Bool(true))
            }
            Tok::Kw("False") => {
                self.pos += 1;
                ExprKind::Const(Const::Bool(false))
            }
            Tok::Op("...") => {
                self.pos += 1;
                ExprKind::Const(Const::Ellipsis)
            }
            Tok::Str(_) | Tok::FStr(_) => return self.strings(),
            Tok::Op("(") => {
                self.pos += 1;
                match self.parens()? {
                    Ok(kind) => kind,
                    Err(grouped) => return Ok(grouped),
                }
            }
            Tok::Op("[") => {
                self.pos += 1;
                self.brackets()?
            }
            Tok::Op("{") => {
                self.pos += 1;
                self.braces()?
            }
            &Tok::Kw(k) => {
                return Err(Diagnostic::syntax(
                    start,
                    format!("invalid syntax: unexpected '{k}'"),
                ));
            }
            _ => return Err(self.unexpected()),
        };
        Ok(Expr::new(kind, start.to(self.prev_span())))
    }

    /// After `(`: a tuple, a generator expression or a grouped
    /// expression (`Err`).
    fn parens(&mut self) -> PResult<Result<ExprKind, Expr>> {
        Ok(Ok({
            if self.eat_op(")") {
                ExprKind::Tuple(Vec::new())
            } else {
                if self.at_kw("yield") {
                    return Err(Diagnostic::unsupported(self.span(), "'yield'"));
                }
                let first = self.test_or_star()?;
                if self.at_op(":=") {
                    return Err(Diagnostic::unsupported(
                        self.span(),
                        "the walrus operator ':='",
                    ));
                }
                if self.at_kw("for") {
                    let gens = self.comp_for()?;
                    self.expect_op(")")?;
                    ExprKind::GenExp {
                        elt: Box::new(first),
                        gens,
                    }
                } else if self.at_op(",") {
                    let mut items = vec![first];
                    while self.eat_op(",") {
                        if self.at_op(")") {
                            break;
                        }
                        items.push(self.test_or_star()?);
                    }
                    self.expect_op(")")?;
                    ExprKind::Tuple(items)
                } else {
                    self.expect_op(")")?;
                    if let ExprKind::Starred(_) = first.kind {
                        return Err(Diagnostic::syntax(
                            first.span,
                            "cannot use starred expression here",
                        ));
                    }
                    // Parentheses only group: keep the inner node, widen
                    // nothing (CPython reports the inner position too).
                    return Ok(Err(first));
                }
            }
        }))
    }

    /// After `[`: a list or a list comprehension.
    fn brackets(&mut self) -> PResult<ExprKind> {
        Ok({
            if self.eat_op("]") {
                ExprKind::List(Vec::new())
            } else {
                let first = self.test_or_star()?;
                if self.at_kw("for") {
                    let gens = self.comp_for()?;
                    self.expect_op("]")?;
                    ExprKind::ListComp {
                        elt: Box::new(first),
                        gens,
                    }
                } else {
                    let mut items = vec![first];
                    while self.eat_op(",") {
                        if self.at_op("]") {
                            break;
                        }
                        items.push(self.test_or_star()?);
                    }
                    self.expect_op("]")?;
                    ExprKind::List(items)
                }
            }
        })
    }

    /// After `{`: a dict, a set or a comprehension of either.
    fn braces(&mut self) -> PResult<ExprKind> {
        if self.eat_op("}") {
            return Ok(ExprKind::Dict(Vec::new()));
        }
        if self.at_op("**") {
            return self.dict_items(None);
        }
        let first = self.test_or_star()?;
        if self.eat_op(":") {
            let value = self.test()?;
            if self.at_kw("for") {
                let gens = self.comp_for()?;
                self.expect_op("}")?;
                return Ok(ExprKind::DictComp {
                    key: Box::new(first),
                    value: Box::new(value),
                    gens,
                });
            }
            return self.dict_items(Some((first, value)));
        }
        if self.at_kw("for") {
            let gens = self.comp_for()?;
            self.expect_op("}")?;
            return Ok(ExprKind::SetComp {
                elt: Box::new(first),
                gens,
            });
        }
        let mut items = vec![first];
        while self.eat_op(",") {
            if self.at_op("}") {
                break;
            }
            items.push(self.test_or_star()?);
        }
        self.expect_op("}")?;
        Ok(ExprKind::Set(items))
    }

    fn dict_items(&mut self, first: Option<(Expr, Expr)>) -> PResult<ExprKind> {
        let mut items = Vec::new();
        let mut need_comma = false;
        if let Some((k, v)) = first {
            items.push((Some(k), v));
            need_comma = true;
        }
        loop {
            if need_comma && !self.eat_op(",") {
                break;
            }
            need_comma = true;
            if self.at_op("}") {
                break;
            }
            if self.eat_op("**") {
                items.push((None, self.bitor()?));
            } else {
                let k = self.test()?;
                self.expect_op(":")?;
                let v = self.test()?;
                items.push((Some(k), v));
            }
        }
        self.expect_op("}")?;
        Ok(ExprKind::Dict(items))
    }

    /// One or more adjacent string literals (implicit concatenation).
    fn strings(&mut self) -> PResult<Expr> {
        let start = self.span();
        let mut parts: Vec<FStrPart> = Vec::new();
        let mut any_f = false;
        let mut plain = String::new();
        loop {
            match self.peek().clone() {
                Tok::Str(s) => {
                    self.pos += 1;
                    plain.push_str(&s);
                }
                Tok::FStr(fparts) => {
                    self.pos += 1;
                    any_f = true;
                    if !plain.is_empty() {
                        parts.push(FStrPart::Lit(Rc::from(std::mem::take(&mut plain).as_str())));
                    }
                    parts.extend(self.fparts(fparts)?);
                }
                _ => break,
            }
        }
        let span = start.to(self.prev_span());
        if !any_f {
            return Ok(Expr::new(
                ExprKind::Const(Const::Str(Rc::from(plain.as_str()))),
                span,
            ));
        }
        if !plain.is_empty() {
            parts.push(FStrPart::Lit(Rc::from(plain.as_str())));
        }
        Ok(Expr::new(ExprKind::FString(parts), span))
    }

    fn fparts(&mut self, raw: Vec<FPart>) -> PResult<Vec<FStrPart>> {
        let mut out = Vec::new();
        for p in raw {
            match p {
                FPart::Literal(s) => {
                    if !s.is_empty() {
                        out.push(FStrPart::Lit(Rc::from(s.as_str())));
                    }
                }
                FPart::Expr(f) => {
                    let tokens = tokenize_expression(&f.source, f.offset, f.line, f.col)?;
                    let mut sub = Parser {
                        tokens,
                        pos: 0,
                        depth: self.depth + 1,
                        tall: 0,
                    };
                    let expr = sub.testlist_star()?;
                    self.tall = self.tall.max(sub.tall);
                    if !sub.at(&Tok::Eof) {
                        return Err(sub.unexpected());
                    }
                    let spec = match f.spec {
                        Some(s) => Some(self.level(|p| p.fparts(s))?),
                        None => None,
                    };
                    out.push(FStrPart::Field {
                        expr: Box::new(expr),
                        conversion: f.conversion,
                        spec,
                        debug: f.debug.map(|d| Rc::from(d.as_str())),
                    });
                }
            }
        }
        Ok(out)
    }
}

/// What an expression is, for error messages ("function call", "literal").
fn describe(e: &Expr) -> &'static str {
    match &e.kind {
        ExprKind::Call { .. } => "function call",
        ExprKind::Const(_) | ExprKind::FString(_) => "literal",
        ExprKind::BinOp { .. } | ExprKind::UnaryOp { .. } => "expression",
        ExprKind::Compare { .. } => "comparison",
        ExprKind::Lambda(_) => "lambda",
        ExprKind::Tuple(_) => "tuple",
        ExprKind::List(_) => "list",
        ExprKind::Dict(_) | ExprKind::DictComp { .. } => "dict literal",
        ExprKind::Set(_) | ExprKind::SetComp { .. } => "set display",
        ExprKind::IfExp { .. } => "conditional expression",
        ExprKind::BoolOp { .. } => "expression",
        _ => "expression",
    }
}

fn check_target(e: &Expr) -> PResult<()> {
    match &e.kind {
        ExprKind::Name(n) => {
            if &*n.id == "__name__" {
                return Err(Diagnostic::unsupported(e.span, "assigning to '__name__'"));
            }
            Ok(())
        }
        ExprKind::Attribute { .. } | ExprKind::Subscript { .. } => Ok(()),
        ExprKind::Tuple(items) | ExprKind::List(items) => {
            let stars = items
                .iter()
                .filter(|i| matches!(i.kind, ExprKind::Starred(_)))
                .count();
            if stars > 1 {
                return Err(Diagnostic::syntax(
                    e.span,
                    "multiple starred expressions in assignment",
                ));
            }
            for i in items {
                match &i.kind {
                    ExprKind::Starred(inner) => check_target(inner)?,
                    _ => check_target(i)?,
                }
            }
            Ok(())
        }
        ExprKind::Starred(_) => Err(Diagnostic::syntax(
            e.span,
            "starred assignment target must be in a list or tuple",
        )),
        _ => Err(Diagnostic::syntax(
            e.span,
            format!("cannot assign to {}", describe(e)),
        )),
    }
}

fn check_del_target(e: &Expr) -> PResult<()> {
    match &e.kind {
        ExprKind::Name(_) | ExprKind::Attribute { .. } | ExprKind::Subscript { .. } => Ok(()),
        ExprKind::Tuple(items) | ExprKind::List(items) => {
            items.iter().try_for_each(check_del_target)
        }
        _ => Err(Diagnostic::syntax(
            e.span,
            format!("cannot delete {}", describe(e)),
        )),
    }
}
