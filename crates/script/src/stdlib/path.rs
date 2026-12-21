//! # path
//!
//! `os.path` (`join`, `basename`, `dirname`, `split`, `splitext`,
//! `exists`, `isfile`, `isdir`), `os` (`listdir`, `makedirs`, `sep`) and
//! `pathlib.Path` (`/`, `name`, `stem`, `suffix`, `parent`, `exists`,
//! `read_text`, `write_text`, `glob`, `iterdir`, `mkdir`, ...). Paths
//! use `/` like on Linux (`PosixPath`); every file access goes through
//! the host, which decides what the script may see.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{bind, doc, flag, str_value};
use crate::ast::{BinOp, CmpOp};
use crate::host::{
    Args, CallCtx, FileKind, ModuleDef, NativeError, NativeObject, ParamKind, ParamSpec, Signature,
};
use crate::value::{ExcKind, Key, Value};
use std::any::Any;
use std::rc::Rc;

// ------------------------------------------------------------ posix rules

/// `os.path.join`.
pub(crate) fn join(parts: &[&str]) -> String {
    let mut out = String::new();
    for p in parts {
        if p.starts_with('/') {
            out = p.to_string();
        } else if out.is_empty() || out.ends_with('/') {
            out.push_str(p);
        } else {
            out.push('/');
            out.push_str(p);
        }
    }
    out
}

/// `os.path.split`: (head, tail).
fn split(p: &str) -> (String, String) {
    match p.rfind('/') {
        Some(i) => {
            let head = &p[..=i];
            let trimmed = head.trim_end_matches('/');
            let head = if trimmed.is_empty() { head } else { trimmed };
            (head.to_string(), p[i + 1..].to_string())
        }
        None => (String::new(), p.to_string()),
    }
}

/// `os.path.splitext`: (root, ext).
fn splitext(p: &str) -> (String, String) {
    let base_start = p.rfind('/').map_or(0, |i| i + 1);
    let base = &p[base_start..];
    let lead = base.len() - base.trim_start_matches('.').len();
    match base[lead..].rfind('.') {
        Some(i) => {
            let at = base_start + lead + i;
            (p[..at].to_string(), p[at..].to_string())
        }
        None => (p.to_string(), String::new()),
    }
}

/// pathlib's normal form: no `//`, no `.` parts, no trailing `/`; `.`
/// for nothing.
fn normal(p: &str) -> String {
    let abs = p.starts_with('/');
    let parts: Vec<&str> = p
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    let body = parts.join("/");
    match (abs, body.is_empty()) {
        (true, _) => format!("/{body}"),
        (false, true) => ".".into(),
        (false, false) => body,
    }
}

// ------------------------------------------------------------ Path

pub(crate) struct PathObj(pub(crate) String);

fn path_value(p: impl AsRef<str>) -> Value {
    Value::Object(Rc::new(PathObj(normal(p.as_ref()))))
}

/// A path argument: a text or a `Path`.
pub(crate) fn path_text(v: &Value) -> Result<String, NativeError> {
    match v {
        Value::Str(s) => Ok(s.to_string()),
        Value::Object(o) => match o.as_any().downcast_ref::<PathObj>() {
            Some(p) => Ok(p.0.clone()),
            None => Err(not_path(v)),
        },
        other => Err(not_path(other)),
    }
}

fn not_path(v: &Value) -> NativeError {
    NativeError::type_error(format!(
        "expected str, bytes or os.PathLike object, not {}",
        v.type_name()
    ))
}

impl PathObj {
    fn name(&self) -> &str {
        if self.0 == "/" || self.0 == "." {
            return "";
        }
        self.0.rsplit('/').next().unwrap_or("")
    }

    fn suffix(&self) -> String {
        let name = self.name();
        match name.rfind('.') {
            Some(i) if i > 0 && i + 1 < name.len() => name[i..].to_string(),
            _ => String::new(),
        }
    }

    fn parent(&self) -> String {
        match self.0.rfind('/') {
            Some(0) => "/".into(),
            Some(i) => self.0[..i].to_string(),
            None => ".".into(),
        }
    }

    fn joined(&self, other: &str) -> String {
        if other.starts_with('/') || self.0 == "." {
            other.to_string()
        } else {
            join(&[&self.0, other])
        }
    }
}

/// `*` / `?` / `[...]` against one name.
fn glob_match(pat: &[char], name: &[char]) -> bool {
    match (pat.first(), name.first()) {
        (None, None) => true,
        (Some('*'), _) => {
            glob_match(&pat[1..], name) || (!name.is_empty() && glob_match(pat, &name[1..]))
        }
        (Some('?'), Some(_)) => glob_match(&pat[1..], &name[1..]),
        (Some('['), Some(c)) => {
            let Some(end) = pat.iter().skip(1).position(|x| *x == ']').map(|i| i + 1) else {
                return pat.first() == name.first() && glob_match(&pat[1..], &name[1..]);
            };
            let class = &pat[1..end];
            let (neg, class) = match class.first() {
                Some('!') => (true, &class[1..]),
                _ => (false, class),
            };
            let mut hit = false;
            let mut i = 0;
            while i < class.len() {
                if i + 2 < class.len() && class[i + 1] == '-' {
                    hit |= class[i] <= *c && *c <= class[i + 2];
                    i += 3;
                } else {
                    hit |= class[i] == *c;
                    i += 1;
                }
            }
            hit != neg && glob_match(&pat[end + 1..], &name[1..])
        }
        (Some(p), Some(c)) => p == c && glob_match(&pat[1..], &name[1..]),
        _ => false,
    }
}

fn glob(
    ctx: &mut CallCtx<'_>,
    base: &str,
    parts: &[&str],
    out: &mut Vec<String>,
) -> Result<(), NativeError> {
    let Some((first, rest)) = parts.split_first() else {
        out.push(base.to_string());
        return Ok(());
    };
    let child = |name: &str| {
        if base == "." {
            name.to_string()
        } else {
            join(&[base, name])
        }
    };
    if *first == "**" {
        // This folder and every folder below it.
        glob(ctx, base, rest, out)?;
        let mut names = ctx.host_dyn().list_dir(base)?;
        names.sort();
        for n in names {
            if n.starts_with('.') {
                continue;
            }
            let p = child(&n);
            if ctx.host_dyn().file_kind(&p) == Some(FileKind::Dir) {
                glob(ctx, &p, parts, out)?;
            }
        }
        return Ok(());
    }
    if !first.contains(['*', '?', '[']) {
        let p = child(first);
        if ctx.host_dyn().file_kind(&p).is_some() {
            glob(ctx, &p, rest, out)?;
        }
        return Ok(());
    }
    let pat: Vec<char> = first.chars().collect();
    let mut names = match ctx.host_dyn().list_dir(base) {
        Ok(n) => n,
        Err(e) if e.kind == ExcKind::FileNotFoundError => return Ok(()),
        Err(e) => return Err(e),
    };
    names.sort();
    for n in names {
        if n.starts_with('.') && !first.starts_with('.') {
            continue;
        }
        let chars: Vec<char> = n.chars().collect();
        if glob_match(&pat, &chars) {
            let p = child(&n);
            if rest.is_empty() || ctx.host_dyn().file_kind(&p) == Some(FileKind::Dir) {
                glob(ctx, &p, rest, out)?;
            }
        }
    }
    Ok(())
}

impl NativeObject for PathObj {
    fn type_name(&self) -> &str {
        "PosixPath"
    }

    fn repr(&self) -> String {
        format!("PosixPath({})", crate::format::str_repr(&self.0))
    }

    fn str(&self) -> String {
        self.0.clone()
    }

    fn hash_key(&self) -> Option<Key> {
        Some(Key::Tuple(Rc::from([
            Key::Type(self.type_name().to_string()),
            Key::Str(self.0.as_str().into()),
        ])))
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        Some(match name {
            "name" => str_value(self.name()),
            "suffix" => str_value(self.suffix()),
            "stem" => {
                let n = self.name();
                let s = self.suffix();
                str_value(&n[..n.len() - s.len()])
            }
            "suffixes" => {
                let n = self.name().trim_start_matches('.');
                // "a." has no suffix at all.
                let n = if n.ends_with('.') { "" } else { n };
                let parts: Vec<&str> = n.split('.').collect();
                Value::list(
                    parts
                        .iter()
                        .skip(1)
                        .map(|s| str_value(format!(".{s}")))
                        .collect(),
                )
            }
            "parent" => path_value(self.parent()),
            "parts" => {
                let mut parts: Vec<Value> = Vec::new();
                if self.0.starts_with('/') {
                    parts.push(str_value("/"));
                }
                parts.extend(
                    self.0
                        .split('/')
                        .filter(|s| !s.is_empty() && *s != ".")
                        .map(str_value),
                );
                Value::tuple(parts)
            }
            _ => return None,
        })
    }

    fn binary_op(
        &self,
        op: BinOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        if op != BinOp::Div {
            return None;
        }
        let o = path_text(other).ok()?;
        Some(Ok(path_value(if reflected {
            PathObj(normal(&o)).joined(&self.0)
        } else {
            self.joined(&o)
        })))
    }

    fn compare(
        &self,
        op: CmpOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        let Value::Object(o) = other else {
            return matches!(op, CmpOp::Eq | CmpOp::NotEq)
                .then(|| Ok(Value::Bool(op == CmpOp::NotEq)));
        };
        let o = &o.as_any().downcast_ref::<PathObj>()?.0;
        let (a, b) = if reflected {
            (o, &self.0)
        } else {
            (&self.0, o)
        };
        let r = match op {
            CmpOp::Eq => a == b,
            CmpOp::NotEq => a != b,
            CmpOp::Lt => a < b,
            CmpOp::LtE => a <= b,
            CmpOp::Gt => a > b,
            CmpOp::GtE => a >= b,
            _ => return None,
        };
        Some(Ok(Value::Bool(r)))
    }

    fn call_method(
        &self,
        ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        Some(self.method(ctx, name, args))
    }

    fn has_method(&self, name: &str) -> bool {
        [
            "exists",
            "is_file",
            "is_dir",
            "read_text",
            "write_text",
            "mkdir",
            "iterdir",
            "glob",
            "rglob",
            "with_suffix",
            "with_name",
            "with_stem",
            "joinpath",
            "relative_to",
            "as_posix",
            "is_absolute",
        ]
        .contains(&name)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The text argument of `with_name` and its kin.
fn name_arg<'a>(v: &'a Value, method: &str) -> Result<&'a str, NativeError> {
    v.as_str().ok_or_else(|| {
        NativeError::type_error(format!("{method}() needs a str, not {}", v.type_name()))
    })
}

impl PathObj {
    /// This path with another last part.
    fn renamed(&self, name: &str) -> Result<Value, NativeError> {
        if self.name().is_empty() {
            return Err(NativeError::value_error(format!(
                "{} has an empty name",
                self.repr()
            )));
        }
        if name.is_empty() || name.contains('/') || name == "." {
            return Err(NativeError::value_error(format!(
                "Invalid name {}",
                crate::format::str_repr(name)
            )));
        }
        Ok(path_value(PathObj(self.parent()).joined(name)))
    }

    fn method(&self, ctx: &mut CallCtx<'_>, name: &str, args: Args) -> Result<Value, NativeError> {
        let p = self.0.as_str();
        match name {
            "exists" | "is_file" | "is_dir" => {
                bind(args, name, &[], 0)?;
                let kind = ctx.host_dyn().file_kind(p);
                Ok(Value::Bool(match name {
                    "exists" => kind.is_some(),
                    "is_file" => kind == Some(FileKind::File),
                    _ => kind == Some(FileKind::Dir),
                }))
            }
            "read_text" => {
                bind(args, name, &["encoding"], 0)?;
                let bytes = ctx.host_dyn().read_file(p)?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| NativeError::value_error("'utf-8' codec can't decode the file"))?;
                crate::ops::check_str_len(text.len(), ctx.limits())?;
                Ok(str_value(text))
            }
            "write_text" => {
                let a = bind(args, name, &["data", "encoding"], 1)?;
                let Some(text) = a[0].as_str() else {
                    return Err(NativeError::type_error(format!(
                        "data must be str, not {}",
                        a[0].type_name()
                    )));
                };
                ctx.host_dyn().write_file(p, text.as_bytes())?;
                Ok(Value::Int(text.chars().count() as i64))
            }
            "mkdir" => {
                let a = bind(args, name, &["mode", "parents", "exist_ok"], 0)?;
                let exists = ctx.host_dyn().file_kind(p).is_some();
                if exists {
                    if flag(&a[2], false) {
                        return Ok(Value::None);
                    }
                    return Err(NativeError::new(
                        ExcKind::OSError,
                        format!("[Errno 17] File exists: '{p}'"),
                    ));
                }
                if !flag(&a[1], false) && ctx.host_dyn().file_kind(&self.parent()).is_none() {
                    return Err(NativeError::new(
                        ExcKind::FileNotFoundError,
                        format!("[Errno 2] No such file or directory: '{p}'"),
                    ));
                }
                ctx.host_dyn().make_dir(p)?;
                Ok(Value::None)
            }
            "iterdir" => {
                bind(args, name, &[], 0)?;
                let mut names = ctx.host_dyn().list_dir(p)?;
                names.sort();
                Ok(list_iter(
                    names
                        .into_iter()
                        .map(|n| path_value(self.joined(&n)))
                        .collect(),
                ))
            }
            "glob" | "rglob" => {
                let a = bind(args, name, &["pattern"], 1)?;
                let Some(pattern) = a[0].as_str() else {
                    return Err(NativeError::type_error("pattern must be str"));
                };
                if pattern.is_empty() {
                    return Err(NativeError::value_error(format!(
                        "Unacceptable pattern: {}",
                        crate::format::str_repr(pattern)
                    )));
                }
                let full = if name == "rglob" {
                    format!("**/{pattern}")
                } else {
                    pattern.to_string()
                };
                let parts: Vec<&str> = full.split('/').filter(|s| !s.is_empty()).collect();
                let mut found = Vec::new();
                glob(ctx, p, &parts, &mut found)?;
                Ok(list_iter(found.into_iter().map(path_value).collect()))
            }
            "with_suffix" => {
                let a = bind(args, name, &["suffix"], 1)?;
                let s = name_arg(&a[0], name)?;
                if !s.is_empty() && (!s.starts_with('.') || s == ".") {
                    return Err(NativeError::value_error(format!(
                        "Invalid suffix {}",
                        crate::format::str_repr(s)
                    )));
                }
                let old = self.name();
                self.renamed(&format!("{}{s}", &old[..old.len() - self.suffix().len()]))
            }
            "with_name" => {
                let a = bind(args, name, &["name"], 1)?;
                self.renamed(name_arg(&a[0], name)?)
            }
            "with_stem" => {
                let a = bind(args, name, &["stem"], 1)?;
                let stem = name_arg(&a[0], name)?;
                self.renamed(&format!("{stem}{}", self.suffix()))
            }
            "joinpath" => {
                let mut cur = self.0.clone();
                for v in &args.positional {
                    cur = PathObj(cur).joined(&path_text(v)?);
                }
                Ok(path_value(cur))
            }
            "relative_to" => {
                let a = bind(args, name, &["other"], 1)?;
                let base = normal(&path_text(&a[0])?);
                let rest = if base == "." {
                    Some(p)
                } else if p == base {
                    Some(".")
                } else {
                    p.strip_prefix(&base)
                        .and_then(|r| r.strip_prefix('/'))
                        .or_else(|| (base == "/").then(|| p.trim_start_matches('/')))
                };
                match rest {
                    Some(r) => Ok(path_value(r)),
                    None => Err(NativeError::value_error(format!(
                        "{} is not in the subpath of {}",
                        crate::format::str_repr(p),
                        crate::format::str_repr(&base)
                    ))),
                }
            }
            "as_posix" => Ok(str_value(p)),
            "is_absolute" => Ok(Value::Bool(p.starts_with('/'))),
            _ => Err(NativeError::new(
                ExcKind::AttributeError,
                format!("'PosixPath' object has no attribute '{name}'"),
            )),
        }
    }
}

fn list_iter(items: Vec<Value>) -> Value {
    Value::Iterator(Rc::new(std::cell::RefCell::new(
        crate::iter::ValueIter::seq(items, "generator"),
    )))
}

fn varargs(name: &str) -> ParamSpec {
    ParamSpec {
        kind: ParamKind::VarArgs,
        ..ParamSpec::required(name)
    }
}

pub(super) fn pathlib_module() -> ModuleDef {
    let mut m = ModuleDef::new("pathlib");
    m.doc = "Paths as objects.".into();
    m.function(
        "Path",
        Signature::new(vec![varargs("pathsegments")]),
        doc("A path from its parts (Path('a') / 'b.csv').", "pathlib"),
        |_, args| {
            let mut cur = String::from(".");
            for v in &args.positional {
                cur = PathObj(cur).joined(&path_text(v)?);
            }
            Ok(path_value(cur))
        },
    );
    m
}

pub(super) fn os_module() -> ModuleDef {
    let mut m = ModuleDef::new("os");
    m.doc = "Folders and files.".into();
    m.constant("sep", str_value("/"));
    m.function(
        "listdir",
        Signature::new(vec![ParamSpec::optional("path", "'.'")]),
        doc("The names in a folder.", "os"),
        |ctx, args| {
            let a = bind(args, "listdir", &["path"], 0)?;
            let p = if matches!(a[0], Value::None) {
                ".".to_string()
            } else {
                path_text(&a[0])?
            };
            let names = ctx.host_dyn().list_dir(&p)?;
            Ok(Value::list(names.into_iter().map(str_value).collect()))
        },
    );
    m.function(
        "makedirs",
        Signature::new(vec![
            ParamSpec::required("name"),
            ParamSpec::optional("mode", "511"),
            ParamSpec::optional("exist_ok", "False"),
        ]),
        doc("Makes a folder and its parents.", "os"),
        |ctx, args| {
            let a = bind(args, "makedirs", &["name", "mode", "exist_ok"], 1)?;
            let p = path_text(&a[0])?;
            if ctx.host_dyn().file_kind(&p).is_some() {
                if flag(&a[2], false) {
                    return Ok(Value::None);
                }
                return Err(NativeError::new(
                    ExcKind::OSError,
                    format!("[Errno 17] File exists: '{p}'"),
                ));
            }
            ctx.host_dyn().make_dir(&p)?;
            Ok(Value::None)
        },
    );
    m
}

pub(super) fn os_path_module() -> ModuleDef {
    let mut m = ModuleDef::new("os.path");
    m.doc = "Path texts.".into();
    m.constant("sep", str_value("/"));
    m.function(
        "join",
        Signature::new(vec![ParamSpec::required("a"), varargs("p")]),
        doc("The parts joined with /.", "os.path"),
        |_, args| {
            let parts = args
                .positional
                .iter()
                .map(path_text)
                .collect::<Result<Vec<_>, _>>()?;
            if parts.is_empty() {
                return Err(NativeError::type_error(
                    "join() missing 1 required positional argument: 'a'",
                ));
            }
            Ok(str_value(join(
                &parts.iter().map(String::as_str).collect::<Vec<_>>(),
            )))
        },
    );
    for (name, summary) in [
        ("basename", "The last part of a path."),
        ("dirname", "The path without its last part."),
        ("split", "(dirname, basename)."),
        (
            "splitext",
            "(the path without its extension, the extension).",
        ),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("p")]),
            doc(summary, "os.path"),
            move |_, args| {
                let a = bind(args, name, &["p"], 1)?;
                let p = path_text(&a[0])?;
                let (head, tail) = if name == "splitext" {
                    splitext(&p)
                } else {
                    split(&p)
                };
                Ok(match name {
                    "basename" => str_value(tail),
                    "dirname" => str_value(head),
                    _ => Value::tuple(vec![str_value(head), str_value(tail)]),
                })
            },
        );
    }
    for (name, summary) in [
        ("exists", "Whether something is at the path."),
        ("isfile", "Whether a file is at the path."),
        ("isdir", "Whether a folder is at the path."),
    ] {
        m.function(
            name,
            Signature::new(vec![ParamSpec::required("path")]),
            doc(summary, "os.path"),
            move |ctx, args| {
                let a = bind(args, name, &["path"], 1)?;
                let p = path_text(&a[0])?;
                let kind = ctx.host_dyn().file_kind(&p);
                Ok(Value::Bool(match name {
                    "exists" => kind.is_some(),
                    "isfile" => kind == Some(FileKind::File),
                    _ => kind == Some(FileKind::Dir),
                }))
            },
        );
    }
    m
}
