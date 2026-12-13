//! # script_params
//!
//! A script's params: values the script gets from its step's settings (or a
//! module parameter) instead of from its code.
//!
//! ```python
//! import evanalyzer as eva
//! nuclei_channel = eva.param_channel(0)    # a setting of the step
//! max_rounds = eva.param(10)               # type from the value: a number
//! method = eva.param_choice("Otsu", ["Otsu", "Li"])
//! step = 100.0                             # a plain variable, not a setting
//! ```
//!
//! A param is a call of `param`, `param_class`, `param_channel` or
//! `param_choice` at the script's top level, assigned to a name (or given
//! `name="..."`); it returns the step's value for it, or its default. The
//! default must be a plain value - a number, `True`/`False` or a text - so
//! the declarations are read without running the script
//! ([`declaration`]).
//!
//! The script is the only declaration. The step stores just the values that
//! differ from the defaults, by name (`ScriptSettings::values`); the editor
//! shows one setting `values.<name>` per param ([`script_parameters`]),
//! which module parameters bind to like any other setting.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-15
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::{ImageChannelIdx, ObjectClass};
use evanalyzer_cfg::settings::modules::ParamValue;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_script::{CallSite, Lit, Value};
use std::collections::BTreeMap;

/// A param's value, typed.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptValue {
    Number(i64),
    Decimal(f64),
    Bool(bool),
    Text(String),
    Class(ObjectClass),
    Channel(ImageChannelIdx),
}

/// A param's type: by its function, for `param` by the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Number,
    Decimal,
    Bool,
    Text,
    /// A class: a number in the script (`"L1"` for a module's own class).
    Class,
    /// An image channel: a number in the script.
    Channel,
    /// One of a list of texts (`param_choice`).
    Choice,
}

impl ParamKind {
    fn name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Decimal => "decimal",
            Self::Bool => "bool",
            Self::Text => "text",
            Self::Class => "class",
            Self::Channel => "channel",
            Self::Choice => "choice",
        }
    }
}

/// A param of a script.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDecl {
    pub name: String,
    pub kind: ParamKind,
    pub default: ScriptValue,
    /// A choice's options.
    pub options: Vec<String>,
}

/// The functions that declare a param.
pub(crate) const PARAM_FUNCTIONS: [&str; 4] =
    ["param", "param_class", "param_channel", "param_choice"];

/// The param a call of `function` declares.
///
/// # Errors
/// What's wrong with the call: inside a function, no name, a default that
/// is no plain value of the param's type, a choice not among its options.
pub(crate) fn declaration(function: &str, call: &CallSite) -> Result<ParamDecl, String> {
    if call.in_function {
        return Err(format!(
            "{function}() must be called at the script's top level, not in a function"
        ));
    }
    if call.has_splat {
        return Err(format!(
            "{function}() takes plain arguments, no `*` or `**`"
        ));
    }
    let keyword = |name: &str| call.keywords.iter().find(|k| &*k.0 == name).map(|k| &k.1);
    let default = call.args.first().or_else(|| keyword("default"));
    let name = match keyword("name") {
        Some(Lit::Str(n)) => n.to_string(),
        Some(_) => return Err(format!("{function}(): `name` must be a text")),
        None => match &call.target {
            Some(t) => t.to_string(),
            None => {
                return Err(format!(
                    "{function}() needs a name: assign it (`rounds = eva.{function}(...)`) or pass `name=\"...\"`"
                ));
            }
        },
    };
    let Some(default) = default else {
        return Err(format!("{function}() `{name}`: missing the default"));
    };
    let plain = "a plain value (a number, True/False or a text)";
    let (kind, default) = match (function, default) {
        ("param", Lit::Int(n)) => (ParamKind::Number, ScriptValue::Number(*n)),
        ("param", Lit::Float(x)) => (ParamKind::Decimal, ScriptValue::Decimal(*x)),
        ("param", Lit::Bool(b)) => (ParamKind::Bool, ScriptValue::Bool(*b)),
        ("param", Lit::Str(t)) => (ParamKind::Text, ScriptValue::Text(t.to_string())),
        ("param", _) => return Err(format!("param `{name}`: the default must be {plain}")),
        ("param_class", Lit::Int(n)) if *n >= 0 => {
            let n = u32::try_from(*n).map_err(|_| format!("param `{name}`: no class {n}"))?;
            (ParamKind::Class, ScriptValue::Class(ObjectClass::Global(n)))
        }
        ("param_class", Lit::Int(-1)) => (ParamKind::Class, ScriptValue::Class(ObjectClass::Unset)),
        ("param_class", _) => {
            return Err(format!(
                "param `{name}`: a class param needs a whole-number default (-1: none)"
            ));
        }
        ("param_channel", Lit::Int(n)) => match u32::try_from(*n) {
            Ok(c) => (ParamKind::Channel, ScriptValue::Channel(ImageChannelIdx(c))),
            Err(_) => return Err(format!("param `{name}`: a channel can't be negative")),
        },
        ("param_channel", _) => {
            return Err(format!(
                "param `{name}`: a channel param needs a whole-number default"
            ));
        }
        ("param_choice", Lit::Str(t)) => (ParamKind::Choice, ScriptValue::Text(t.to_string())),
        ("param_choice", _) => {
            return Err(format!(
                "param `{name}`: a choice param needs a text default"
            ));
        }
        _ => return Err(format!("{function}() declares no param")),
    };
    let mut options = Vec::new();
    if kind == ParamKind::Choice {
        let given = call.args.get(1).or_else(|| keyword("options"));
        let Some(Lit::List(items) | Lit::Tuple(items)) = given else {
            return Err(format!(
                "param `{name}`: the options must be a list of texts"
            ));
        };
        for item in items {
            let Lit::Str(o) = item else {
                return Err(format!(
                    "param `{name}`: the options must be a list of texts"
                ));
            };
            options.push(o.to_string());
        }
        if !options.contains(&value_text(&default)) {
            return Err(format!(
                "param `{name}`: the default `{}` is not one of the options",
                value_text(&default)
            ));
        }
    }
    Ok(ParamDecl {
        name,
        kind,
        default,
        options,
    })
}

/// A stored value as a value of `kind`.
///
/// # Errors
/// It's no value of `kind` (e.g. a text for a number).
pub fn from_param_value(kind: ParamKind, value: &ParamValue) -> Result<ScriptValue, String> {
    let wrong = || Err(format!("the step's value {value:?} is no {}", kind.name()));
    Ok(match (kind, value) {
        (ParamKind::Number, ParamValue::Int(n)) => ScriptValue::Number(*n),
        (ParamKind::Decimal, ParamValue::Int(n)) => ScriptValue::Decimal(*n as f64),
        (ParamKind::Decimal, ParamValue::Float(x)) => ScriptValue::Decimal(*x),
        (ParamKind::Bool, ParamValue::Bool(b)) => ScriptValue::Bool(*b),
        (ParamKind::Text | ParamKind::Choice, ParamValue::Text(t)) => ScriptValue::Text(t.clone()),
        (ParamKind::Class, ParamValue::Int(n)) if *n >= 0 => {
            ScriptValue::Class(ObjectClass::Global(*n as u32))
        }
        (ParamKind::Class, ParamValue::Int(-1)) => ScriptValue::Class(ObjectClass::Unset),
        (ParamKind::Class, ParamValue::Text(t)) => match ObjectClass::from_text(t) {
            Some(class) => ScriptValue::Class(class),
            None => return wrong(),
        },
        (ParamKind::Channel, ParamValue::Int(n)) if *n >= 0 => {
            ScriptValue::Channel(ImageChannelIdx(*n as u32))
        }
        _ => return wrong(),
    })
}

/// `value` as stored in the step.
pub(crate) fn to_param_value(value: &ScriptValue) -> ParamValue {
    match value {
        ScriptValue::Number(n) => ParamValue::Int(*n),
        ScriptValue::Decimal(x) => ParamValue::Float(*x),
        ScriptValue::Bool(b) => ParamValue::Bool(*b),
        ScriptValue::Text(t) => ParamValue::Text(t.clone()),
        ScriptValue::Class(class) => match class {
            ObjectClass::Global(n) => ParamValue::Int(*n as i64),
            ObjectClass::Unset => ParamValue::Int(-1),
            local => ParamValue::Text(local.to_text()),
        },
        ScriptValue::Channel(c) => ParamValue::Int(c.0 as i64),
    }
}

/// `value` as the editor's control shows it.
fn value_text(value: &ScriptValue) -> String {
    match value {
        ScriptValue::Number(n) => n.to_string(),
        ScriptValue::Decimal(x) => x.to_string(),
        ScriptValue::Bool(b) => b.to_string(),
        ScriptValue::Text(t) => t.clone(),
        ScriptValue::Class(class) => class.to_text(),
        ScriptValue::Channel(c) => c.0.to_string(),
    }
}

/// The value `decl` has in a step with `values`: the stored one if it fits,
/// else the default.
pub(crate) fn current(decl: &ParamDecl, values: &BTreeMap<String, ParamValue>) -> ScriptValue {
    values
        .get(&decl.name)
        .and_then(|v| from_param_value(decl.kind, v).ok())
        .unwrap_or_else(|| decl.default.clone())
}

/// The editor's settings for a step's `param`s: one per declaration, named
/// `values.<name>`, with the control of its type.
pub fn script_parameters(
    decls: &[ParamDecl],
    values: &BTreeMap<String, ParamValue>,
) -> Vec<ParameterDef> {
    decls
        .iter()
        .map(|decl| ParameterDef {
            name: format!("values.{}", decl.name),
            display_name: decl.name.clone(),
            description: format!("param `{}` of the script", decl.name),
            value: value_text(&current(decl, values)),
            param_type: match decl.kind {
                ParamKind::Number | ParamKind::Decimal => ParamType::Number,
                ParamKind::Bool => ParamType::Toggle,
                ParamKind::Text => ParamType::Text,
                ParamKind::Choice => ParamType::Dropdown,
                ParamKind::Class => ParamType::ObjClass,
                ParamKind::Channel => ParamType::ImageChannel,
            },
            options: decl.options.clone(),
            min: 0.0,
            max: 0.0,
            step: if decl.kind == ParamKind::Decimal {
                0.1
            } else {
                1.0
            },
            groups: vec![],
            default_value: value_text(&decl.default),
            advanced: false,
            option_advanced: vec![],
            option_keys: &[],
            unit_of: &[],
            section: String::new(),
        })
        .collect()
}

/// Sets `param` `name`'s value in `values` from `text` (as the editor's
/// control reports it); a value equal to the default is removed - only
/// changed values are stored.
///
/// # Errors
/// The script declares no such `param`, or `text` is no value of its type.
pub fn set_script_value(
    decls: &[ParamDecl],
    values: &mut BTreeMap<String, ParamValue>,
    name: &str,
    text: &str,
) -> Result<(), String> {
    let decl = decls
        .iter()
        .find(|d| d.name == name)
        .ok_or_else(|| format!("the script has no param `{name}`"))?;
    let text = text.trim();
    let bad = || format!("`{text}` is no {}", decl.kind.name());
    let value = match decl.kind {
        ParamKind::Number => ScriptValue::Number(
            text.parse::<i64>()
                .or_else(|_| text.parse::<f64>().map(|x| x.round() as i64))
                .map_err(|_| bad())?,
        ),
        ParamKind::Decimal => ScriptValue::Decimal(text.parse().map_err(|_| bad())?),
        ParamKind::Bool => ScriptValue::Bool(match text {
            "true" => true,
            "false" => false,
            _ => return Err(bad()),
        }),
        ParamKind::Text => ScriptValue::Text(text.to_string()),
        ParamKind::Choice => match decl.options.iter().find(|o| o.as_str() == text) {
            Some(o) => ScriptValue::Text(o.clone()),
            None => {
                return Err(format!(
                    "`{text}` is not one of: {}",
                    decl.options.join(", ")
                ));
            }
        },
        ParamKind::Class => ScriptValue::Class(ObjectClass::from_text(text).ok_or_else(bad)?),
        ParamKind::Channel => {
            ScriptValue::Channel(ImageChannelIdx(text.parse().map_err(|_| bad())?))
        }
    };
    if value == decl.default {
        values.remove(name);
    } else {
        values.insert(name.to_string(), to_param_value(&value));
    }
    Ok(())
}

/// `value` as the script sees it: numbers, channels and global classes as
/// whole numbers, the unset class as -1, a module class as its text "L<n>".
pub(crate) fn to_value(value: &ScriptValue) -> Value {
    match value {
        ScriptValue::Number(n) => Value::Int(*n),
        ScriptValue::Decimal(x) => Value::Float(*x),
        ScriptValue::Bool(b) => Value::Bool(*b),
        ScriptValue::Text(t) => Value::str(t),
        ScriptValue::Class(ObjectClass::Global(n)) => Value::Int(i64::from(*n)),
        ScriptValue::Class(ObjectClass::Unset) => Value::Int(-1),
        ScriptValue::Class(class) => Value::str(&class.to_text()),
        ScriptValue::Channel(c) => Value::Int(i64::from(c.0)),
    }
}
