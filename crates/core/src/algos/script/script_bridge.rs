//! # script_bridge
//!
//! Lets a script use the regular pipeline commands, one Python function per
//! command, named by its key:
//!
//! ```python
//! import evanalyzer as eva
//! img = eva.gaussian_blur(kernel_size=5, sigma=1.2)
//! eva.threshold(img, thresholds=[{"method": "otsu"}])
//! eva.connected_components()
//! ```
//!
//! Commands start from their default settings. The settings are keyword
//! arguments named like the step settings in the GUI (`to_parameters`/
//! `apply_param_change`), so a script and a step behave the same: a dotted
//! name becomes `_` (`size.width` -> `size_width`), a list setting takes a
//! list of dicts (`thresholds=[{"method": "otsu"}]`, keys as in the GUI,
//! dotted ones too; `[]` for no entries). Every value is checked before it is applied:
//! `apply_param_change` silently ignores unknown names and values it can't
//! parse, which in a script would hide typos.
//!
//! The names scripts use - of the functions, settings and defaults - are in
//! `evanalyzer_cfg::settings::script_names`, shared with the reference
//! (`docs/reference/script_reference.md`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::job::algos_from_config::into_pipeline_step;
use crate::utils::size_units::fit_ranges;
use evanalyzer_cfg::core_types::{CitationMetadata, ImageAddress, ObjectClass};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::script_names::command_settings;
use evanalyzer_script::{Lit, Value, charge_memory};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Setting `keyword` of command function `key` (`function_placement_channel`
/// of `transform_objects`), at any depth of its choices - what the editor's
/// hover shows. `None`: no such command or keyword.
pub fn script_setting(key: &str, keyword: &str) -> Option<ParameterDef> {
    let command = PipelineCommand::default_for_key(key)?;
    command_settings(&command)
        .into_iter()
        .find(|s| s.keyword == keyword)
        .map(|s| s.def)
}

/// A setting's value from a script, before it is checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SettingValue {
    /// A value as `apply_param_change` takes it.
    Text(String),
    /// A list setting's entries, each its settings by name.
    Entries(Vec<Vec<(String, SettingValue)>>),
}

/// A script value as a setting value.
pub(crate) fn setting_value(value: &Value) -> Result<SettingValue, String> {
    match value {
        Value::List(items) => list_value(&items.borrow()),
        Value::Tuple(items) => list_value(items),
        other => {
            let text = scalar_text(other)?;
            charge_memory(text.len());
            Ok(SettingValue::Text(text))
        }
    }
}

fn list_value(items: &[Value]) -> Result<SettingValue, String> {
    if !items.is_empty() && items.iter().all(|v| matches!(v, Value::Dict(_))) {
        let mut entries = Vec::with_capacity(items.len());
        for item in items {
            let Value::Dict(d) = item else { unreachable!() };
            let mut entry = Vec::new();
            for (k, v) in d.borrow().map.values() {
                let Value::Str(k) = k else {
                    return Err(format!(
                        "a list entry's keys must be texts, got {}",
                        k.type_name()
                    ));
                };
                entry.push((k.to_string(), setting_value(v)?));
            }
            entries.push(entry);
        }
        // Kept with the recorded command: part of the script's memory.
        charge_memory(entries.len() * size_of::<Vec<(String, SettingValue)>>());
        return Ok(SettingValue::Entries(entries));
    }
    let texts: Result<Vec<String>, String> = items
        .iter()
        .map(|item| match item {
            Value::Int(i) => Ok(i.to_string()),
            // A module's own class from a class param ("L1").
            Value::Str(s) => Ok(s.to_string()),
            other => Err(format!(
                "list entries must be integers or dicts, got {}",
                other.type_name()
            )),
        })
        .collect();
    let text = texts?.join(",");
    charge_memory(text.len());
    Ok(SettingValue::Text(text))
}

/// A plain value in the text form `apply_param_change` expects.
fn scalar_text(value: &Value) -> Result<String, String> {
    match value {
        Value::Bool(b) => Ok(b.to_string()),
        Value::Int(i) => Ok(i.to_string()),
        Value::Float(f) if f.is_finite() => Ok(f.to_string()),
        Value::Float(f) => Err(format!("{f} is not a finite number")),
        Value::Str(s) => Ok(s.to_string()),
        other => Err(format!("unsupported value of type {}", other.type_name())),
    }
}

/// A literal as a setting value; `None` when it is only known at run time.
pub(crate) fn literal_setting(lit: &Lit) -> Option<Result<SettingValue, String>> {
    let text = |t: String| Some(Ok(SettingValue::Text(t)));
    match lit {
        Lit::Bool(b) => text(b.to_string()),
        Lit::Int(i) => text(i.to_string()),
        Lit::Float(f) if f.is_finite() => text(f.to_string()),
        Lit::Float(f) => Some(Err(format!("{f} is not a finite number"))),
        Lit::Str(s) => text(s.to_string()),
        Lit::None => Some(Err("unsupported value of type NoneType".into())),
        Lit::List(items) | Lit::Tuple(items) => {
            if !lit.is_known() {
                return None;
            }
            if !items.is_empty() && items.iter().all(|i| matches!(i, Lit::Dict(_))) {
                let mut entries = Vec::with_capacity(items.len());
                for item in items {
                    let Lit::Dict(pairs) = item else {
                        unreachable!()
                    };
                    let mut entry = Vec::new();
                    for (k, v) in pairs {
                        let Lit::Str(k) = k else {
                            return Some(Err("a list entry's keys must be texts".into()));
                        };
                        match literal_setting(v)? {
                            Ok(v) => entry.push((k.to_string(), v)),
                            Err(e) => return Some(Err(e)),
                        }
                    }
                    entries.push(entry);
                }
                return Some(Ok(SettingValue::Entries(entries)));
            }
            let mut texts = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Lit::Int(i) => texts.push(i.to_string()),
                    Lit::Str(s) => texts.push(s.to_string()),
                    _ => return Some(Err("list entries must be integers or dicts".into())),
                }
            }
            text(texts.join(","))
        }
        Lit::Dict(_) => Some(Err("unsupported value of type dict".into())),
        Lit::Name(_) | Lit::Other => None,
    }
}

/// Adds the `(setting, text)` pairs of `value` for setting `path`.
pub(crate) fn entry_paths(path: &str, value: SettingValue, out: &mut Vec<(String, String)>) {
    match value {
        SettingValue::Text(t) => out.push((path.to_string(), t)),
        SettingValue::Entries(entries) => {
            for (i, entry) in entries.into_iter().enumerate() {
                for (name, v) in entry {
                    entry_paths(&format!("{path}.{i}.{name}"), v, out);
                }
            }
        }
    }
}

/// The command `key` with its defaults and the script's settings
/// (`(setting, text)`, see [`entry_paths`]).
pub(crate) fn command_from_settings(
    key: &str,
    mut settings: Vec<(String, String)>,
) -> Result<PipelineCommand, String> {
    if key == "script" {
        return Err("a script can't run another script step".into());
    }
    let mut cmd = PipelineCommand::default_for_key(key).ok_or_else(|| {
        format!(
            "unknown command `{key}`; available: {}",
            PipelineCommand::KEYS
                .iter()
                .filter(|k| **k != "script")
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    // Parents before their dependents ("method" before "method.classes"),
    // list items in index order ("thresholds.2" before "thresholds.10"), a
    // unit before the values in it (their range depends on it).
    settings.sort_by(|a, b| compare_param_names(&a.0, &b.0));
    // A list setting has the entries given, not more of the default's.
    let mut lists: BTreeMap<String, usize> = BTreeMap::new();
    for (name, value) in settings {
        let mut parts = name.splitn(3, '.');
        if let (Some(list), Some(Ok(index)), Some(_)) = (
            parts.next(),
            parts.next().map(str::parse::<usize>),
            parts.next(),
        ) {
            lists.insert(list.to_string(), index + 1);
        }
        apply_checked(&mut cmd, &name, &value)?;
    }
    for (list, given) in lists {
        for i in (given..list_len(&cmd, &list)).rev() {
            cmd.remove_group_item(&list, i);
        }
    }
    Ok(cmd)
}

/// How many entries list setting `name` has (0: it is no list).
fn list_len(command: &PipelineCommand, name: &str) -> usize {
    command
        .to_parameters()
        .iter()
        .find(|p| p.name == name)
        .map_or(0, |p| p.groups.len())
}

/// The citations of `command`; nothing when it can't be built.
pub(crate) fn citations(command: PipelineCommand) -> Vec<&'static CitationMetadata> {
    into_pipeline_step(command)
        .map(|a| a.cite())
        .unwrap_or_default()
}

/// Applies one parameter after checking that the command has it and that
/// the value fits its type. Writing to the next index of a list parameter
/// (`thresholds.1.method` on a one-entry list) adds an entry first.
pub(crate) fn apply_checked(
    cmd: &mut PipelineCommand,
    name: &str,
    value: &str,
) -> Result<(), String> {
    let mut params = checked_parameters(cmd);
    if !params.contains_key(name) && grow_list_for(cmd, &params, name)? {
        params = checked_parameters(cmd);
    }
    let def = params.get(name).ok_or_else(|| {
        let available: Vec<&str> = params
            .iter()
            .filter(|(_, d)| is_settable(d))
            .map(|(n, _)| n.as_str())
            .collect();
        format!(
            "unknown parameter `{name}`; available: {}",
            available.join(", ")
        )
    })?;
    // `thresholds=[]`: no entries.
    if def.param_type == ParamType::Group && value.is_empty() {
        for i in (0..def.groups.len()).rev() {
            cmd.remove_group_item(name, i);
        }
        return Ok(());
    }
    let value = checked_value(def, value).map_err(|e| format!("parameter `{name}`: {e}"))?;
    cmd.apply_param_change(name, &value);
    Ok(())
}

/// `command`'s settings by name, sizes with the range of their unit.
fn checked_parameters(command: &PipelineCommand) -> BTreeMap<String, ParameterDef> {
    let mut parameters = command.to_parameters();
    fit_ranges(&mut parameters);
    flatten(&parameters)
}

/// `group.index.field` with `index` one past the end of list parameter
/// `group`: adds an entry and returns `true`.
fn grow_list_for(
    cmd: &mut PipelineCommand,
    params: &BTreeMap<String, ParameterDef>,
    name: &str,
) -> Result<bool, String> {
    let mut parts = name.splitn(3, '.');
    let (Some(group), Some(index), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(false);
    };
    let (Some(def), Ok(index)) = (params.get(group), index.parse::<usize>()) else {
        return Ok(false);
    };
    if def.param_type != ParamType::Group {
        return Ok(false);
    }
    let len = def.groups.len();
    if index != len {
        return Err(format!(
            "`{group}` has {len} entries; `{name}` must use index 0..={len}"
        ));
    }
    cmd.add_group_item(group);
    Ok(true)
}

/// Every parameter by its full name; list entries as `group.index.field`
/// (the same paths the GUI sends).
pub(crate) fn flatten(params: &[ParameterDef]) -> BTreeMap<String, ParameterDef> {
    fn walk(params: &[ParameterDef], prefix: &str, out: &mut BTreeMap<String, ParameterDef>) {
        for p in params {
            let name = format!("{prefix}{}", p.name);
            if p.param_type == ParamType::Group {
                for (i, item) in p.groups.iter().enumerate() {
                    walk(item, &format!("{name}.{i}."), out);
                }
            }
            out.insert(name, p.clone());
        }
    }
    let mut out = BTreeMap::new();
    walk(params, "", &mut out);
    out
}

pub(crate) fn is_settable(def: &ParameterDef) -> bool {
    !matches!(
        def.param_type,
        ParamType::Group | ParamType::Label | ParamType::Script
    )
}

/// Compares dotted names segment by segment, numeric segments by value,
/// a unit (`unit`, `size_unit`) before the others.
pub(crate) fn compare_param_names(a: &str, b: &str) -> Ordering {
    let mut a = a.split('.');
    let mut b = b.split('.');
    loop {
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    _ => {
                        let is_unit = |name: &str| name.ends_with("unit");
                        is_unit(y).cmp(&is_unit(x)).then_with(|| x.cmp(y))
                    }
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// Checks `value` against the parameter's type and range and returns it in
/// the exact form `apply_param_change` expects (dropdown labels are matched
/// ignoring case, spaces, `_` and `-`, so `"iso_data"` selects "Iso Data").
pub(crate) fn checked_value(def: &ParameterDef, value: &str) -> Result<String, String> {
    match def.param_type {
        ParamType::Number | ParamType::Spinner | ParamType::Slider => {
            let v: f64 = value
                .parse()
                .map_err(|_| format!("expected a number, got `{value}`"))?;
            if def.max > def.min && ((v as f32) < def.min || v as f32 > def.max) {
                return Err(format!(
                    "{value} is outside the allowed range {}..={}",
                    def.min, def.max
                ));
            }
            Ok(value.to_string())
        }
        ParamType::Toggle => match value {
            "true" | "false" => Ok(value.to_string()),
            _ => Err(format!("expected true or false, got `{value}`")),
        },
        // The option's key ("white_top_hat") or its label ("White Top
        // Hat"), in any case and with blanks, `_` or `-`: the label is what
        // the step takes.
        ParamType::Dropdown | ParamType::PixelUnits | ParamType::SizeUnits => {
            let wanted = normalize_label(value);
            let by_key = def
                .option_keys
                .iter()
                .position(|k| normalize_label(k) == wanted);
            by_key
                .or_else(|| {
                    def.options
                        .iter()
                        .position(|o| normalize_label(o) == wanted)
                })
                .and_then(|i| def.options.get(i))
                .cloned()
                .ok_or_else(|| {
                    format!("`{value}` is not one of: {}", def.script_choices().join(", "))
                })
        }
        // A number, -1 for none, or a module's own class ("L1" - a class
        // param inside a module).
        ParamType::ObjClass => ObjectClass::from_text(value)
            .map(|_| value.to_string())
            .ok_or_else(|| format!("expected a class id (or -1 for none), got `{value}`")),
        ParamType::SegClass | ParamType::ImageChannel => value
            .parse::<u32>()
            .map(|_| value.to_string())
            .map_err(|_| format!("expected a non-negative integer, got `{value}`")),
        ParamType::MultiObjClass => {
            for id in value.split(',').filter(|x| !x.is_empty()) {
                ObjectClass::from_text(id.trim())
                    .ok_or_else(|| format!("expected a list of class ids, got `{value}`"))?;
            }
            Ok(value.to_string())
        }
        ParamType::MultiSegClass => {
            for id in value.split(',').filter(|x| !x.is_empty()) {
                id.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("expected a list of class ids, got `{value}`"))?;
            }
            Ok(value.to_string())
        }
        ParamType::ImageAddress => ImageAddress::from_param_value(value)
            .map(|_| value.to_string())
            .ok_or_else(|| {
                format!("expected an image like \"channel:0\", \"memory:1\" or \"scratchpad\", got `{value}`")
            }),
        // A measurement by its key, e.g. "quality_01/focus_score".
        ParamType::Text | ParamType::FilePath | ParamType::Measurement => Ok(value.to_string()),
        ParamType::Group => Err("is a list; pass its entries as a list of dicts".into()),
        ParamType::Label => Err("is read-only".into()),
        ParamType::Script => Err("can't be set from a script".into()),
    }
}

fn normalize_label(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}
