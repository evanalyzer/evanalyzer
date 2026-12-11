//! # stdlib
//!
//! The standard library subset (R2) as native modules: `math`,
//! `statistics`, `re`, `json`, `csv`, `os.path`, `pathlib`, `argparse`,
//! `sys` and `warnings`. Each behaves like CPython 3.13 for what it offers
//! and refuses the rest (an unknown name or keyword fails the static
//! check). Files are reached only through the [`Host`](crate::Host)
//! (the sandbox, R4).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod argparse;
mod csv;
mod json;
pub(crate) mod math;
pub(crate) mod path;
pub(crate) mod re;
mod statistics;

use crate::host::{Args, Doc, ModuleDef, Modules, NativeError, ParamSpec, Signature};
use crate::interp::FatalKind;
use crate::value::{ExcKind, Value};
use std::rc::Rc;

/// What the standard library needs from the use.
#[derive(Debug, Clone, Default)]
pub struct StdlibOptions {
    /// `sys.argv`: the script's name, then its arguments.
    pub argv: Vec<String>,
}

/// Registers `math` and `statistics` only: pure computations, no files or
/// arguments - what a pipeline script gets.
pub fn register_math_statistics(modules: &mut Modules) {
    modules.register(math::module());
    modules.register(statistics::module());
}

/// Registers every standard-library module.
pub fn register_stdlib(modules: &mut Modules, options: &StdlibOptions) {
    modules.register(math::module());
    modules.register(statistics::module());
    modules.register(re::module());
    modules.register(json::module());
    modules.register(csv::module());
    modules.register(path::os_module());
    modules.register(path::os_path_module());
    modules.register(path::pathlib_module());
    modules.register(argparse::module(&options.argv));
    modules.register(sys_module(&options.argv));
    modules.register(warnings_module());
}

fn sys_module(argv: &[String]) -> ModuleDef {
    let mut m = ModuleDef::new("sys");
    m.doc = "The script's arguments and ending it.".into();
    let argv_value = Value::list(argv.iter().map(|a| Value::str(a)).collect());
    m.constant("argv", argv_value);
    m.function(
        "exit",
        Signature::new(vec![ParamSpec::optional("status", "None")]),
        doc(
            "Ends the script; 0 or None is success, a text is printed as the error.",
            "sys",
        ),
        |ctx, args| {
            let status = args.positional.into_iter().next().unwrap_or(Value::None);
            let code = match &status {
                Value::None => 0,
                Value::Bool(b) => *b as i32,
                Value::Int(i) => i32::try_from(*i).unwrap_or(1),
                other => {
                    let line = ctx.line();
                    ctx.host_dyn().warn(&crate::format::to_str(other), line);
                    1
                }
            };
            Err(NativeError {
                kind: ExcKind::RuntimeError,
                message: String::new(),
                raised: Some(crate::host::Raised::Fatal(FatalKind::Exit(code))),
            })
        },
    );
    m
}

fn warnings_module() -> ModuleDef {
    let mut m = ModuleDef::new("warnings");
    m.doc = "Warnings that do not stop the script.".into();
    m.function(
        "warn",
        Signature::new(vec![
            ParamSpec::required("message"),
            ParamSpec::optional("category", "None"),
            ParamSpec::optional("stacklevel", "1"),
        ]),
        doc(
            "Writes a warning (into the log); the script goes on.",
            "warnings",
        ),
        |ctx, args| {
            let a = bind(args, "warn", &["message", "category", "stacklevel"], 1)?;
            let text = crate::format::to_str(&a[0]);
            let line = ctx.line();
            ctx.host_dyn().warn(&text, line);
            Ok(Value::None)
        },
    );
    m
}

// ------------------------------------------------------------ helpers

pub(crate) fn doc(summary: &str, category: &str) -> Doc {
    Doc {
        summary: summary.to_string(),
        category: category.to_string(),
        snippet: None,
    }
}

/// The arguments by parameter name (`names`; the first `required` must
/// be given; missing ones are [`Value::None`]).
pub(crate) fn bind(
    args: Args,
    fname: &str,
    names: &[&str],
    required: usize,
) -> Result<Vec<Value>, NativeError> {
    let sig = Signature::new(
        names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                if i < required {
                    ParamSpec::required(n)
                } else {
                    ParamSpec::optional(n, "None")
                }
            })
            .collect(),
    );
    Ok(args
        .bind(&sig, fname)?
        .into_iter()
        .map(|v| v.unwrap_or(Value::None))
        .collect())
}

/// A real number (`int`, `float` or `bool`).
pub(crate) fn real(v: &Value) -> Result<f64, NativeError> {
    v.as_f64().ok_or_else(|| {
        NativeError::type_error(format!("must be real number, not {}", v.type_name()))
    })
}

/// An integer (`int` or `bool`).
pub(crate) fn integer(v: &Value, what: &str) -> Result<i64, NativeError> {
    v.as_int().ok_or_else(|| {
        NativeError::type_error(format!(
            "'{}' object cannot be interpreted as an integer{what}",
            v.type_name()
        ))
    })
}

/// `None` → `default`, else a bool by truth.
pub(crate) fn flag(v: &Value, default: bool) -> bool {
    match v {
        Value::None => default,
        other => other.truthy(),
    }
}

pub(crate) fn str_value(s: impl AsRef<str>) -> Value {
    Value::Str(Rc::from(s.as_ref()))
}

/// A Python pattern compiled (unsupported features refused).
pub(crate) fn compile_regex(pattern: &str) -> Result<regex::Regex, NativeError> {
    re::compile(pattern)
}

/// A Python replacement text (`\1`, `\g<name>`) in the `regex` crate's
/// form (`${1}`, `${name}`, `$$`).
pub(crate) fn python_repl_to_rust(repl: &str) -> String {
    re::repl_to_rust(repl)
}
