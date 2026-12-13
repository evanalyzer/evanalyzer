//! # argparse
//!
//! `argparse.ArgumentParser` for the runner's call contract:
//! `add_argument` with `--name` options and positionals, `type`
//! (`int`/`float`/`str`), `default`, `required`, `help`, `choices` and
//! `action="store_true"`/`"store_false"`; `parse_args()` reads
//! `sys.argv[1:]` (or the list given) into a namespace (`args.input`).
//! A wrong call line ends the script with exit code 2 like CPython, its
//! message as a warning.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, flag, str_value};
use crate::host::{
    Args, Asked, CallCtx, ModuleDef, NativeError, NativeObject, ParamKind, ParamSpec, Raised,
    Signature,
};
use crate::interp::FatalKind;
use crate::value::{ExcKind, Ty, Value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
struct Arg {
    /// `--input` (option) or `input` (positional).
    flags: Vec<String>,
    dest: String,
    ty: Value,
    default: Value,
    required: bool,
    choices: Option<Vec<Value>>,
    /// `store_true` / `store_false`.
    store: Option<bool>,
}

struct Parser {
    prog: String,
    argv: Rc<[String]>,
    args: RefCell<Vec<Arg>>,
}

/// The parsed arguments (`argparse.Namespace`).
struct Namespace(Vec<(String, Value)>);

impl NativeObject for Namespace {
    fn type_name(&self) -> &str {
        "Namespace"
    }

    fn repr(&self) -> String {
        let parts: Vec<String> = self
            .0
            .iter()
            .map(|(k, v)| format!("{k}={}", crate::format::repr(v)))
            .collect();
        format!("Namespace({})", parts.join(", "))
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }

    /// A mistyped argument name is an error where it is read, not a method
    /// that counts as true in `if args.verbos:`.
    fn refused(&self, what: &Asked<'_>) -> Option<NativeError> {
        match what {
            Asked::Attribute(name) if self.get_attr(name).is_none() => Some(NativeError::new(
                ExcKind::AttributeError,
                format!("'Namespace' object has no attribute '{name}'"),
            )),
            _ => None,
        }
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        _args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(NativeError::new(
            ExcKind::AttributeError,
            format!("'Namespace' object has no attribute '{name}'"),
        )))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn usage_error(ctx: &mut CallCtx<'_>, prog: &str, message: &str) -> NativeError {
    let line = ctx.span.line;
    ctx.host_dyn()
        .warn(&format!("{prog}: error: {message}"), line);
    NativeError {
        kind: ExcKind::RuntimeError,
        message: message.to_string(),
        raised: Some(Raised::Fatal(FatalKind::Exit(2))),
    }
}

fn convert(ctx: &mut CallCtx<'_>, a: &Arg, text: &str, prog: &str) -> Result<Value, NativeError> {
    let v = match &a.ty {
        Value::None => str_value(text),
        Value::Type(t) => match **t {
            Ty::Int => match text.trim().parse::<i64>() {
                Ok(i) => Value::Int(i),
                Err(_) => {
                    return Err(usage_error(
                        ctx,
                        prog,
                        &format!(
                            "argument {}: invalid int value: '{text}'",
                            a.flags.join("/")
                        ),
                    ));
                }
            },
            Ty::Float => match crate::builtins::parse_float(text) {
                Some(f) => Value::Float(f),
                None => {
                    return Err(usage_error(
                        ctx,
                        prog,
                        &format!(
                            "argument {}: invalid float value: '{text}'",
                            a.flags.join("/")
                        ),
                    ));
                }
            },
            Ty::Str => str_value(text),
            _ => ctx.call(&a.ty, Args::new(vec![str_value(text)]))?,
        },
        f => ctx.call(f, Args::new(vec![str_value(text)]))?,
    };
    if let Some(choices) = &a.choices
        && !choices.iter().any(|c| crate::ops::eq(c, &v))
    {
        let list: Vec<String> = choices.iter().map(crate::format::repr).collect();
        return Err(usage_error(
            ctx,
            prog,
            &format!(
                "argument {}: invalid choice: {} (choose from {})",
                a.flags.join("/"),
                crate::format::repr(&v),
                list.join(", ")
            ),
        ));
    }
    Ok(v)
}

impl Parser {
    fn parse(&self, ctx: &mut CallCtx<'_>, given: Vec<String>) -> Result<Value, NativeError> {
        let args = self.args.borrow().clone();
        let mut values: Vec<Option<Value>> = vec![None; args.len()];
        let positionals: Vec<usize> = (0..args.len())
            .filter(|i| !args[*i].flags[0].starts_with('-'))
            .collect();
        let mut next_pos = 0;
        let mut i = 0;
        while i < given.len() {
            let tok = &given[i];
            if tok.starts_with('-') && tok.len() > 1 && tok.parse::<f64>().is_err() {
                let (name, inline) = match tok.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (tok.clone(), None),
                };
                let Some(k) = args.iter().position(|a| a.flags.contains(&name)) else {
                    return Err(usage_error(
                        ctx,
                        &self.prog,
                        &format!("unrecognized arguments: {}", given[i..].join(" ")),
                    ));
                };
                let a = &args[k];
                if let Some(b) = a.store {
                    values[k] = Some(Value::Bool(b));
                    i += 1;
                    continue;
                }
                let text = match inline {
                    Some(t) => t,
                    None => {
                        i += 1;
                        match given.get(i) {
                            Some(t) => t.clone(),
                            None => {
                                return Err(usage_error(
                                    ctx,
                                    &self.prog,
                                    &format!(
                                        "argument {}: expected one argument",
                                        a.flags.join("/")
                                    ),
                                ));
                            }
                        }
                    }
                };
                values[k] = Some(convert(ctx, a, &text, &self.prog)?);
            } else {
                let Some(&k) = positionals.get(next_pos) else {
                    return Err(usage_error(
                        ctx,
                        &self.prog,
                        &format!("unrecognized arguments: {}", given[i..].join(" ")),
                    ));
                };
                next_pos += 1;
                values[k] = Some(convert(ctx, &args[k], tok, &self.prog)?);
            }
            i += 1;
        }
        let missing: Vec<String> = args
            .iter()
            .zip(&values)
            .filter(|(a, v)| v.is_none() && (a.required || !a.flags[0].starts_with('-')))
            .map(|(a, _)| a.flags.join("/"))
            .collect();
        if !missing.is_empty() {
            return Err(usage_error(
                ctx,
                &self.prog,
                &format!(
                    "the following arguments are required: {}",
                    missing.join(", ")
                ),
            ));
        }
        let mut out = Vec::new();
        for (a, v) in args.iter().zip(values) {
            let v = match v {
                Some(v) => v,
                None => match (&a.default, a.store) {
                    (Value::None, Some(b)) => Value::Bool(!b),
                    (Value::Str(s), None) if !matches!(a.ty, Value::None) => {
                        convert(ctx, a, s, &self.prog)?
                    }
                    (d, _) => d.clone(),
                },
            };
            out.push((a.dest.clone(), v));
        }
        Ok(Value::Object(Rc::new(Namespace(out))))
    }
}

impl NativeObject for Parser {
    fn type_name(&self) -> &str {
        "ArgumentParser"
    }

    fn repr(&self) -> String {
        format!(
            "ArgumentParser(prog={})",
            crate::format::str_repr(&self.prog)
        )
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(match name {
            "add_argument" => self.add(args),
            "parse_args" => (|| {
                let a = bind(args, "parse_args", &["args"], 0)?;
                let given = match &a[0] {
                    Value::None => self.argv.iter().skip(1).cloned().collect(),
                    v => ctx.collect(v)?.iter().map(crate::format::to_str).collect(),
                };
                self.parse(ctx, given)
            })(),
            _ => Err(NativeError::new(
                ExcKind::AttributeError,
                format!("'ArgumentParser' object has no attribute '{name}'"),
            )),
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Parser {
    fn add(&self, args: Args) -> Result<Value, NativeError> {
        let flags: Vec<String> = args
            .positional
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| NativeError::type_error("argument names must be str"))
            })
            .collect::<Result<_, _>>()?;
        if flags.is_empty() {
            return Err(NativeError::type_error("add_argument() needs a name"));
        }
        let mut arg = Arg {
            dest: flags
                .iter()
                .find(|f| f.starts_with("--"))
                .unwrap_or(&flags[0])
                .trim_start_matches('-')
                .replace('-', "_"),
            flags,
            ty: Value::None,
            default: Value::None,
            required: false,
            choices: None,
            store: None,
        };
        for (k, v) in args.keywords {
            match &*k {
                "type" => arg.ty = v,
                "default" => arg.default = v,
                "required" => arg.required = flag(&v, false),
                "help" | "metavar" => {}
                "dest" => arg.dest = crate::format::to_str(&v),
                "choices" => {
                    arg.choices = Some(match &v {
                        Value::List(l) => l.borrow().clone(),
                        Value::Tuple(t) => t.to_vec(),
                        _ => {
                            return Err(NativeError::type_error("choices must be a list or tuple"));
                        }
                    })
                }
                "action" => match v.as_str() {
                    Some("store_true") => arg.store = Some(true),
                    Some("store_false") => arg.store = Some(false),
                    Some("store") => {}
                    other => {
                        return Err(NativeError::value_error(format!(
                            "unknown action {} (internal scripts offer 'store', 'store_true', 'store_false')",
                            crate::format::repr(&other.map_or(Value::None, str_value))
                        )));
                    }
                },
                other => {
                    return Err(NativeError::type_error(format!(
                        "add_argument() got an unexpected keyword argument '{other}'"
                    )));
                }
            }
        }
        self.args.borrow_mut().push(arg);
        Ok(Value::None)
    }
}

pub(super) fn module(argv: &[String]) -> ModuleDef {
    let mut m = ModuleDef::new("argparse");
    m.doc = "The script's command-line arguments.".into();
    let argv: Rc<[String]> = Rc::from(argv);
    m.function(
        "ArgumentParser",
        Signature::new(vec![
            ParamSpec::keyword("prog", "None"),
            ParamSpec::keyword("description", "None"),
            ParamSpec::keyword("epilog", "None"),
        ]),
        doc(
            "A parser of the script's arguments (--input, --output, ...).",
            "argparse",
        ),
        move |_, args| {
            let a = bind(
                args,
                "ArgumentParser",
                &["prog", "description", "epilog"],
                0,
            )?;
            let prog = match &a[0] {
                Value::None => argv
                    .first()
                    .map(|p| p.rsplit('/').next().unwrap_or(p).to_string())
                    .unwrap_or_default(),
                v => crate::format::to_str(v),
            };
            Ok(Value::Object(Rc::new(Parser {
                prog,
                argv: argv.clone(),
                args: RefCell::new(Vec::new()),
            })))
        },
    );
    let _ = ParamKind::Normal;
    m
}
