//! # pipeline_commands_generator
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::{collections::HashMap, fs, path::Path};
use syn::{GenericArgument, Item, ItemEnum, ItemStruct, PathArguments, Type, parse_file};

/// The first lines of every generated file: the license header, then the
/// `@generated` marker (rustfmt and reviewers skip such files).
const GENERATED_HEADER: &str = "// Copyright 2026 Joachim Danmayr.\n\
    // Licensed under the PolyForm Noncommercial License 1.0.0.\n\
    \n\
    // @generated - do not edit by hand\n";

pub fn generate_mappings() -> Result<(), Box<dyn std::error::Error>> {
    let mut commands = Vec::new();
    let mut enums = Vec::new();

    // Image steps (`impl ImageAlgorithm`) live in `algos`, dataset steps
    // (`impl DatasetAlgorithm`) in `dataset` - both become pipeline commands.
    for root in ["algos", "dataset"] {
        scan_module_root(root, &mut commands, &mut enums);
    }

    commands.sort_by(|a, b| a.struct_name.cmp(&b.struct_name));
    enums.sort_by(|a, b| a.enum_name.cmp(&b.enum_name));

    check_size_units(&commands, &enums);

    // --- Generate two separate files ---
    let config_code = generate_config_code(&commands, &enums);
    let from_code = generate_from_impls(&commands, &enums);
    let enum_code = generate_pipeline_command_enum(&commands, &enums);

    write_if_changed(
        Path::new("src/settings/pipeline_command_settings.rs"),
        &config_code,
    );
    write_if_changed(
        Path::new("../core/src/job/algos_from_config.rs"),
        &from_code,
    );
    write_if_changed(Path::new("src/settings/pipeline_command.rs"), &enum_code);

    // A note in the build log (`cargo build -vv`), not a warning.
    println!(
        "Generated {} command settings and {} enum settings",
        commands.len(),
        enums.len()
    );

    Ok(())
}

/// Collects the command structs and enums of the core module `root`
/// (`../core/src/<root>.rs` and `../core/src/<root>/`).
fn scan_module_root(root: &str, commands: &mut Vec<CommandInfo>, enums: &mut Vec<EnumInfo>) {
    let root_dir = Path::new("../core/src").join(root);
    let module_features = parse_module_features(&root_dir.with_extension("rs"));

    if let Ok(entries) = fs::read_dir(&root_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            // Top-level module name as declared in <root>.rs (`mod <name>;` /
            // `mod <name>.rs`), used to look up an optional `#[cfg(feature = "...")]`
            // gate that must be propagated onto the generated glue code.
            let module_name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
            let feature = module_features.get(module_name).and_then(|f| f.clone());

            if path.is_dir() {
                // A directory's own per-file `#[cfg(feature = "...")]` gates live on
                // the `pub mod <child>;` declarations in its sibling mod-root file
                // (e.g. `classification.rs` for `classification/`), not in <root>.rs -
                // parse those too so a submodule can be gated more specifically than
                // (or independently of) the directory's inherited top-level feature.
                let mod_root_overrides = parse_module_features(&path.with_extension("rs"));
                scan_directory(
                    &path,
                    commands,
                    enums,
                    feature.as_deref(),
                    &mod_root_overrides,
                );
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                extract_command_structs(&path, commands, enums, feature.as_deref());
            }
        }
    }
}

fn write_if_changed(path: &Path, content: &str) {
    let formatted = format_code(content).unwrap_or_else(|| content.to_string());
    let existing = fs::read_to_string(path).unwrap_or_default();
    if formatted != existing {
        fs::write(path, &formatted).expect("Failed to write file");
    }
}

/// Every size unit must say which fields are given in it: a size in nm can't
/// be used on an image without a pixel size, and job generation finds those
/// by this (`job/pixel_size.rs` in core). A command without it doesn't build,
/// so no new one can forget it.
fn check_size_units(commands: &[CommandInfo], enums: &[EnumInfo]) {
    let check = |owner: &str, fields: &[FieldInfo]| {
        for field in fields {
            let is_size_unit = matches!(field.ty.as_str(), "SizeUnits" | "SizeUnitsRel");
            let unit_of = &field.meta.unit_of;
            if is_size_unit == unit_of.is_empty() {
                panic!(
                    "cmdsmeta: {owner}: `{}` is a {}",
                    field.name,
                    if is_size_unit {
                        "size unit - name the fields given in it: \
                         `#[cmdsmeta(unit_of = \"min_size, max_size\")]`"
                    } else {
                        "field with `unit_of`, which is only for `SizeUnits` and `SizeUnitsRel`"
                    }
                );
            }
            for name in unit_of {
                if !fields.iter().any(|f| f.name == *name && f.ty == "f32") {
                    panic!(
                        "cmdsmeta: {owner}: `{}` is the unit of `{name}`, but there is no such \
                         `f32` field beside it",
                        field.name
                    );
                }
            }
        }
    };
    for command in commands {
        check(&command.struct_name, &command.fields);
    }
    for e in enums {
        for variant in &e.variants {
            check(
                &format!("{}::{}", e.enum_name, variant.name),
                &variant.named_fields,
            );
        }
    }
}

fn format_code(content: &str) -> Option<String> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    // Must match `workspace.package.edition` in the root Cargo.toml: rustfmt's
    // formatting heuristics (not just its parser) differ by edition - e.g.
    // struct-literal wrapping differs between the 2021 and 2024 "style
    // editions" - so formatting here with a stale edition produces output
    // that `cargo fmt --check` (which reads the real edition from Cargo.toml)
    // disagrees with, even though this function's own rustfmt call succeeds.
    let mut child = Command::new("rustfmt")
        .args(["--edition=2024", "--emit=stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(content.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    if output.status.success() {
        String::from_utf8(output.stdout).ok()
    } else {
        None
    }
}

// ============================================================
// FILE 1: Config structs + enums - no From impls, no core imports
// ============================================================

/// Rewrite type names in a default expression from core names to their generated
/// settings equivalents. `quote!` serialises `Foo::Bar` as `"Foo :: Bar"` (with
/// spaces), so we replace both the spaced and the compact forms.
fn remap_default_expr(expr: &str, enums: &[EnumInfo], commands: &[CommandInfo]) -> String {
    let mut result = expr.to_string();
    for enum_info in enums {
        let settings_name = format!(
            "{}{}Settings",
            to_pascal_case(&enum_info.source_file),
            enum_info.enum_name
        );
        result = replace_type_path(&result, &enum_info.enum_name, &settings_name);
    }
    for cmd in commands {
        let settings_name = format!("{}Settings", cmd.struct_name);
        result = replace_type_path(&result, &cmd.struct_name, &settings_name);
    }
    result
}

/// `expr` with the type `name` replaced by `replacement` where it starts a
/// path (`name::` or `name ::`) - only as a whole identifier, so an enum
/// `Interpolation` doesn't rewrite `ShiftInterpolation::Cubic`.
fn replace_type_path(expr: &str, name: &str, replacement: &str) -> String {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(expr.len());
    let mut rest = expr;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().next_back();
        let after = &rest[at + name.len()..];
        let starts_path = after.starts_with("::") || after.starts_with(" ::");
        out.push_str(&rest[..at]);
        if starts_path && !before.is_some_and(is_ident) {
            out.push_str(replacement);
        } else {
            out.push_str(name);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn format_default_for_type(ty: &str, val: f64) -> String {
    match ty {
        "f32" => {
            let s = format!("{}", val);
            if s.contains('.') {
                format!("{}f32", s)
            } else {
                format!("{}.0f32", s)
            }
        }
        "f64" => {
            let s = format!("{}", val);
            if s.contains('.') {
                format!("{}f64", s)
            } else {
                format!("{}.0f64", s)
            }
        }
        "usize" => format!("{}usize", val as u64),
        "u32" => format!("{}u32", val as u32),
        "u64" => format!("{}u64", val as u64),
        "i32" => format!("{}i32", val as i32),
        "i64" => format!("{}i64", val as i64),
        "bool" => (if val != 0.0 { "true" } else { "false" }).to_string(),
        _ => "Default::default()".to_string(),
    }
}

/// The default-value expression for one settings field, honouring an explicit
/// `#[cmdsmeta(default = ...)]` if present and falling back to the type's own `Default`
/// otherwise. Shared between a command struct's generated `Default` impl and a rich enum
/// variant's generated `Default` impl (both assemble a field-by-field literal).
fn field_default_expr(field: &FieldInfo, enums: &[EnumInfo], commands: &[CommandInfo]) -> String {
    let field_type = map_to_settings_type(&field.ty, enums, commands);
    if let Some(ref expr) = field.meta.default_expr {
        remap_default_expr(expr, enums, commands)
    } else if let Some(val) = field.meta.default {
        format_default_for_type(&field.ty, val)
    } else if field_type.starts_with("Vec<") {
        "vec![]".to_string()
    } else if field_type.starts_with("Option<") {
        "None".to_string()
    } else if field_type.contains('<') {
        // A generic type (`BTreeMap<String, ParamValue>`) needs the `<T>::` form.
        format!("<{}>::default()", field_type)
    } else {
        format!("{}::default()", field_type)
    }
}

/// The value expression converting one settings field into its core-side counterpart for a
/// generated `From<...Settings> for ...` impl: clamps numeric fields to `min`/`max`, recurses
/// into nested user enums/structs via `.into()`, and maps `Vec`/`Option`. Shared between a
/// command struct's `From` impl and a rich enum variant's `From` impl. `unit_access` reads the
/// size unit the field is given in, if it is a size: the unit decides its range.
fn field_value_expr(
    field: &FieldInfo,
    field_access: String,
    unit_access: Option<String>,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
) -> String {
    let meta = &field.meta;
    if field.ty == "f32" || field.ty == "f64" {
        if let Some(unit) = unit_access {
            match (meta.min, meta.max) {
                (Some(min), Some(max)) => {
                    return format!(
                        "crate::utils::size_units::clamp_size({field_access}, {min:?}, {max:?}, {unit})"
                    );
                }
                // 0 is 0 in every unit.
                (None | Some(0.0), None) => {}
                _ => panic!(
                    "cmdsmeta: the size `{}` needs both `min` and `max` (or only `min = 0`): its \
                     range depends on the unit",
                    field.name
                ),
            }
        }
        match (meta.min, meta.max) {
            (Some(min), Some(max)) => format!("{}.clamp({:?}, {:?})", field_access, min, max),
            (Some(min), None) => format!("{}.max({:?})", field_access, min),
            (None, Some(max)) => format!("{}.min({:?})", field_access, max),
            _ => field_access,
        }
    } else if is_user_enum(&field.ty, enums) || is_user_struct(&field.ty, commands) {
        format!("{}::from({})", field.ty, field_access)
    } else if let Some(inner) = field
        .ty
        .strip_prefix("Vec<")
        .and_then(|t| t.strip_suffix('>'))
        && (is_user_enum(inner, enums) || is_user_struct(inner, commands))
    {
        format!("{}.into_iter().map(|v| v.into()).collect()", field_access)
    } else if let Some(inner) = field
        .ty
        .strip_prefix("Option<")
        .and_then(|t| t.strip_suffix('>'))
        && (is_user_enum(inner, enums) || is_user_struct(inner, commands))
    {
        format!("{}.map(|v| v.into())", field_access)
    } else {
        field_access
    }
}

/// The name of the size unit among `fields` that `field` is given in.
fn size_unit_of<'a>(field: &FieldInfo, fields: &'a [FieldInfo]) -> Option<&'a str> {
    fields
        .iter()
        .find(|f| f.meta.unit_of.contains(&field.name))
        .map(|f| f.name.as_str())
}

/// Every field type referenced anywhere a settings/from-impl might need to
/// name it: every command struct's own fields (every `pub struct` in the
/// workspace is pushed into `commands` regardless of whether it implements
/// `ImageAlgorithm` - see `extract_command_structs` - so this already reaches
/// fields on non-command structs like `ThresholdEntry` too), *and* every rich
/// enum variant's named fields. The latter matters whenever a variant field's
/// type is itself a user enum (e.g. `ThresholdMethod::Otsu { classes:
/// OtsuClasses }`): `extract_fields` only walks a struct's own fields, so
/// without this, a type referenced solely from inside a variant - not from
/// any struct field - would never make it into `used_type_names`, and the
/// settings code generated for it in `generate_from_impls` would reference an
/// enum that `generate_config_code` never actually emitted.
fn collect_used_type_names(
    commands: &[CommandInfo],
    enums: &[EnumInfo],
) -> std::collections::HashSet<String> {
    use std::collections::HashSet;

    let mut used_type_names: HashSet<String> = HashSet::new();
    for cmd in commands {
        for field in &cmd.fields {
            used_type_names.insert(field.ty.clone());
            // A list's entry type counts too (`Vec<ScriptParam>`).
            if let Some(inner) = field
                .ty
                .strip_prefix("Vec<")
                .and_then(|t| t.strip_suffix('>'))
            {
                used_type_names.insert(inner.trim().to_string());
            }
        }
    }
    for e in enums {
        for variant in &e.variants {
            for field in &variant.named_fields {
                used_type_names.insert(field.ty.clone());
            }
        }
    }
    used_type_names
}

fn generate_config_code(commands: &[CommandInfo], enums: &[EnumInfo]) -> String {
    let used_type_names = collect_used_type_names(commands, enums);

    let filtered_enums: Vec<&EnumInfo> = enums
        .iter()
        .filter(|e| used_type_names.contains(&e.enum_name))
        .collect();

    let filtered_commands: Vec<&CommandInfo> = commands
        .iter()
        // .filter(|c| {
        //     let passes = used_type_names.contains(&c.struct_name)
        //         || !["Other"].contains(&c.category.as_str());
        //     passes
        // })
        .collect();

    let mut out = String::new();

    // Header - only config/serde imports, no core
    out.push_str(GENERATED_HEADER);
    // out.push_str("use indexmap::IndexMap;\n");
    out.push_str("use crate::{core_types::{ImageAddress,ImageChannelIdx,MemoryId,PixelUnits, SizeUnits, SizeUnitsRel}, types::classes::{ObjectClass, SegmentationClass}};\n");
    out.push_str("#[allow(unused_imports)]\nuse crate::types::classes::{ModelClass, ModelSegmentationClass};\n");
    out.push_str("use std::path::PathBuf;\n");
    // A Script step's values (`ParamValue`s by `param` name).
    out.push_str("#[allow(unused_imports)]\nuse std::collections::BTreeMap;\n");
    out.push_str("#[allow(unused_imports)]\nuse crate::settings::modules::ParamValue;\n");
    out.push_str("use schemars::JsonSchema;\n");
    out.push_str("use serde::{Deserialize, Serialize};\n\n");

    // Enums
    out.push_str("// ============ ENUM SETTINGS ============\n\n");
    for enum_info in &filtered_enums {
        let settings_name = enum_info.settings_name();
        let is_rich = enum_info.is_rich();

        push_doc_comments(&mut out, "", &enum_info.doc_comments);
        // `#[default]` only fits a unit variant: a first variant carrying a value
        // (`Number(i64)`) gets a hand-rolled Default below.
        let first_carries_value = enum_info
            .variants
            .first()
            .is_some_and(|v| v.data_type.is_some());
        if is_rich {
            // Internally tagged: each variant's own fields sit alongside the discriminant,
            // which schemars renders as `oneOf` + a `const`-valued "type" property — the
            // standard JSON Schema representation for "different fields depending on which
            // option is selected" (mirrors a serde-tagged Rust enum / OpenAPI discriminator).
            out.push_str(
                "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]\n",
            );
            out.push_str("#[serde(tag = \"type\", rename_all = \"SCREAMING_SNAKE_CASE\")]\n");
        } else if first_carries_value {
            out.push_str(
                "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]\n",
            );
            out.push_str("#[serde(rename_all = \"SCREAMING_SNAKE_CASE\")]\n");
        } else {
            out.push_str(
                "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]\n",
            );
            out.push_str("#[serde(rename_all = \"SCREAMING_SNAKE_CASE\")]\n");
        }
        // Variant names come from the core enum and are the serde names: kept
        // even when they all share a word.
        if variants_share_word(&enum_info.variants) {
            out.push_str("#[allow(clippy::enum_variant_names)]\n");
        }
        out.push_str(&format!("pub enum {} {{\n", settings_name));
        for (vi, variant) in enum_info.variants.iter().enumerate() {
            push_doc_comments(&mut out, "    ", &variant.doc_comments);
            if !is_rich && !first_carries_value && vi == 0 {
                out.push_str("    #[default]\n");
            }
            if variant.is_rich() {
                // The enum-level `rename_all` only renames variant identifiers, not the
                // fields of a struct-like variant — each variant needs its own rename_all
                // to keep field names camelCase, consistent with every other settings struct.
                out.push_str("    #[serde(rename_all = \"camelCase\")]\n");
                out.push_str(&serde_variant_alias_attr(&variant.name));
                out.push_str(&format!("    {} {{\n", variant.name));
                for field in &variant.named_fields {
                    push_doc_comments(&mut out, "        ", &field.doc_comments);
                    let mut range_parts = Vec::new();
                    if let Some(min) = field.meta.min {
                        range_parts.push(format!("min = {}", min));
                    }
                    if let Some(max) = field.meta.max {
                        range_parts.push(format!("max = {}", max));
                    }
                    if !range_parts.is_empty() {
                        out.push_str(&format!(
                            "        #[schemars(range({}))]\n",
                            range_parts.join(", ")
                        ));
                    }
                    out.push_str(&serde_field_rename_attr(&field.meta, "        "));
                    let field_type = map_to_settings_type(&field.ty, enums, commands);
                    out.push_str(&format!("        {}: {},\n", field.name, field_type));
                }
                out.push_str("    },\n");
            } else if let Some(ref data_type) = variant.data_type {
                out.push_str(&serde_variant_alias_attr(&variant.name));
                out.push_str(&format!("    {}({}),\n", variant.name, data_type));
            } else {
                out.push_str(&serde_variant_alias_attr(&variant.name));
                out.push_str(&format!("    {},\n", variant.name));
            }
        }
        out.push_str("}\n\n");

        // Rich enums opt out of #[derive(Default)] (the field defaults would otherwise be each
        // field type's zero value, ignoring any #[cmdsmeta(default = ...)] override), so they
        // need a hand-rolled Default impl — same idea as a command struct's Default impl below.
        if !is_rich && first_carries_value {
            let first = &enum_info.variants[0];
            out.push_str(&format!(
                "impl Default for {settings_name} {{\n    fn default() -> Self {{\n        Self::{}(Default::default())\n    }}\n}}\n\n",
                first.name
            ));
        }
        if is_rich && let Some(first) = enum_info.variants.first() {
            out.push_str(&format!("impl Default for {} {{\n", settings_name));
            out.push_str("    fn default() -> Self {\n");
            out.push_str(&format!("        Self::{} {{\n", first.name));
            for field in &first.named_fields {
                let default_expr = field_default_expr(field, enums, commands);
                out.push_str(&format!("            {}: {},\n", field.name, default_expr));
            }
            out.push_str("        }\n    }\n}\n\n");
        }
    }

    // Structs by category
    let mut by_category: HashMap<String, Vec<&CommandInfo>> = HashMap::new();
    for cmd in &filtered_commands {
        by_category
            .entry(cmd.category.clone())
            .or_default()
            .push(cmd);
    }

    for category in &[
        "Preprocessing",
        "Segmentation",
        "InstanceSegmentation",
        "Extract",
        "Object",
        "Measure",
        "Dataset",
        "Utility",
        "Other",
    ] {
        if let Some(cmds) = by_category.get(*category) {
            out.push_str(&format!(
                "\n// ============ {} ============\n\n",
                category.to_uppercase()
            ));

            for cmd in cmds {
                let settings_name = format!("{}Settings", cmd.struct_name);
                let has_explicit_defaults = cmd
                    .fields
                    .iter()
                    .any(|f| f.meta.default.is_some() || f.meta.default_expr.is_some());
                // Every default is the field type's own: derive `Default` instead of
                // a hand-written impl with the same values (clippy's `derivable_impls`).
                let derive_default = has_explicit_defaults
                    && cmd.fields.iter().all(|f| {
                        f.meta.default_expr.is_none()
                            && f.meta.default.is_none_or(|val| {
                                matches!(
                                    f.ty.as_str(),
                                    "f32"
                                        | "f64"
                                        | "usize"
                                        | "u32"
                                        | "u64"
                                        | "i32"
                                        | "i64"
                                        | "bool"
                                ) && format_default_for_type(&f.ty, val)
                                    == format_default_for_type(&f.ty, 0.0)
                            })
                    });

                // Generate serde default helper functions for optional fields that
                // carry an explicit default value. A plain `#[serde(default)]` would
                // fall back to the field-type's Default (e.g. 0 for i32), which is
                // wrong. The helper makes serde call the exact cmdsmeta default.
                let prefix = cmd.struct_name.to_ascii_lowercase();
                for field in &cmd.fields {
                    if !field.meta.optional {
                        continue;
                    }
                    let field_type = map_to_settings_type(&field.ty, enums, commands);
                    let fn_name = format!("_serde_default_{}_{}", prefix, field.name);
                    // Reuse the same default-expression logic as the struct's `Default`
                    // impl so generic types (`Vec<T>`, `Option<T>`) get a valid
                    // expression instead of the invalid `Vec<T>::default()`.
                    let body = field_default_expr(field, enums, commands);
                    out.push_str(&format!(
                        "fn {}() -> {} {{ {} }}\n",
                        fn_name, field_type, body
                    ));
                }

                push_doc_comments(&mut out, "", &cmd.doc_comments);
                if has_explicit_defaults {
                    // `serde(default)`, not `schemars(default)`: a field with a
                    // default may be missing from the file and is then filled
                    // from the struct's `Default` impl (new parameters load from
                    // old projects; saving writes them). schemars reads the same
                    // attribute, so the schema marks these fields not required
                    // and loader and schema always agree.
                    if derive_default {
                        out.push_str(
                            "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]\n",
                        );
                    } else {
                        out.push_str(
                            "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]\n",
                        );
                    }
                    out.push_str("#[serde(default)]\n");
                } else {
                    out.push_str(
                        "#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]\n",
                    );
                }
                out.push_str("#[serde(rename_all = \"camelCase\")]\n");
                out.push_str(&format!("pub struct {} {{\n", settings_name));

                for field in &cmd.fields {
                    push_doc_comments(&mut out, "    ", &field.doc_comments);

                    // schemars constraints
                    let meta = &field.meta;
                    let mut range_parts = Vec::new();
                    if let Some(min) = meta.min {
                        range_parts.push(format!("min = {}", min));
                    }
                    if let Some(max) = meta.max {
                        range_parts.push(format!("max = {}", max));
                    }
                    if !range_parts.is_empty() {
                        out.push_str(&format!(
                            "    #[schemars(range({}))]\n",
                            range_parts.join(", ")
                        ));
                    }
                    if let Some(ref unit) = meta.unit {
                        out.push_str(&format!(
                            "    #[schemars(description = \"unit: {}\")]\n",
                            unit
                        ));
                    }

                    // optional field: emit a serde default attribute pointing at
                    // the generated helper so the cmdsmeta default is used, not
                    // the field-type's zero/Default.
                    if meta.optional {
                        let fn_name = format!("_serde_default_{}_{}", prefix, field.name);
                        out.push_str(&format!("    #[serde(default = \"{}\")]\n", fn_name));
                    }

                    out.push_str(&serde_field_rename_attr(meta, "    "));
                    let field_type = map_to_settings_type(&field.ty, enums, commands);
                    out.push_str(&format!("    pub {}: {},\n", field.name, field_type));
                }
                out.push_str("}\n\n");

                if has_explicit_defaults && !derive_default {
                    out.push_str(&format!("impl Default for {} {{\n", settings_name));
                    out.push_str("    fn default() -> Self {\n");
                    out.push_str("        Self {\n");
                    for field in &cmd.fields {
                        let default_expr = field_default_expr(field, enums, commands);
                        out.push_str(&format!("            {}: {},\n", field.name, default_expr));
                    }
                    out.push_str("        }\n");
                    out.push_str("    }\n");
                    out.push_str("}\n\n");
                }
            }
        }
    }

    out
}

// ============================================================
// FILE 2: From impls - lives in core, imports both core + config
// ============================================================

fn generate_from_impls(commands: &[CommandInfo], enums: &[EnumInfo]) -> String {
    let used_type_names = collect_used_type_names(commands, enums);

    let filtered_enums: Vec<&EnumInfo> = enums
        .iter()
        .filter(|e| used_type_names.contains(&e.enum_name))
        .collect();

    let filtered_commands: Vec<&CommandInfo> = commands
        .iter()
        .filter(|c| {
            used_type_names.contains(&c.struct_name) || !["Other"].contains(&c.category.as_str())
        })
        .collect();

    let mut out = String::new();

    // Header - imports both core algos and config settings
    out.push_str(GENERATED_HEADER);
    out.push_str("use evanalyzer_cfg::settings::pipeline_command_settings::*;\n");
    out.push_str("use crate::algos::*;\n");
    out.push_str("#[allow(unused_imports)]\nuse crate::dataset::*;\n\n");

    // Enum From impls
    out.push_str("// ============ ENUM FROM IMPLS ============\n\n");
    for enum_info in &filtered_enums {
        let settings_name = format!(
            "{}{}Settings",
            to_pascal_case(&enum_info.source_file),
            enum_info.enum_name
        );

        if let Some(feature) = &enum_info.feature {
            out.push_str(&format!("#[cfg(feature = {feature:?})]\n"));
        }
        out.push_str(&format!(
            "impl From<{settings_name}> for {} {{\n",
            enum_info.enum_name
        ));
        out.push_str(&format!("    fn from(_s: {settings_name}) -> Self {{\n"));
        out.push_str("        match _s {\n");
        for variant in &enum_info.variants {
            if variant.is_rich() {
                let field_names: Vec<&str> = variant
                    .named_fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect();
                let pattern = field_names.join(", ");
                out.push_str(&format!(
                    "            {settings_name}::{} {{ {pattern} }} => {}::{} {{\n",
                    variant.name, enum_info.enum_name, variant.name
                ));
                for field in &variant.named_fields {
                    let value = field_value_expr(
                        field,
                        field.name.clone(),
                        size_unit_of(field, &variant.named_fields).map(str::to_string),
                        enums,
                        commands,
                    );
                    if value == field.name {
                        out.push_str(&format!("                {},\n", field.name));
                    } else {
                        out.push_str(&format!("                {}: {},\n", field.name, value));
                    }
                }
                out.push_str("            },\n");
            } else if variant.data_type.is_some() {
                out.push_str(&format!(
                    "            {settings_name}::{}(v) => {}::{}(v),\n",
                    variant.name, enum_info.enum_name, variant.name
                ));
            } else {
                out.push_str(&format!(
                    "            {settings_name}::{} => {}::{},\n",
                    variant.name, enum_info.enum_name, variant.name
                ));
            }
        }
        out.push_str("        }\n    }\n}\n\n");
    }

    // Struct From impls
    out.push_str("// ============ STRUCT FROM IMPLS ============\n\n");
    for cmd in &filtered_commands {
        let settings_name = format!("{}Settings", cmd.struct_name);

        if let Some(feature) = &cmd.feature {
            out.push_str(&format!("#[cfg(feature = {feature:?})]\n"));
        }
        out.push_str(&format!(
            "impl From<{settings_name}> for {} {{\n",
            cmd.struct_name
        ));
        out.push_str(&format!("    fn from(_s: {settings_name}) -> Self {{\n"));
        out.push_str(&format!("        {} {{\n", cmd.struct_name));

        for field in &cmd.fields {
            let field_access = format!("_s.{}", field.name);
            let unit_access = size_unit_of(field, &cmd.fields).map(|unit| format!("_s.{unit}"));
            let field_value = field_value_expr(field, field_access, unit_access, enums, commands);
            out.push_str(&format!("            {}: {},\n", field.name, field_value));
        }
        out.push_str("        }\n    }\n}\n\n");
    }

    // into_algorithm / into_pipeline_step standalone functions - only
    // structs that implement ImageAlgorithm or DatasetAlgorithm.
    let steps: Vec<&&CommandInfo> = filtered_commands
        .iter()
        .filter(|c| c.kind.is_some())
        .collect();
    out.push_str("// ============ INTO ALGORITHM ============\n\n");
    out.push_str("use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;\n");
    out.push_str("use evanalyzer_cfg::core_types::InternalErrors;\n");
    out.push_str("use crate::job::pipeline_step::PipelineStep;\n\n");

    out.push_str("/// The step `cmd` configures, ready to run.\n");
    out.push_str(
        "pub fn into_pipeline_step(cmd: PipelineCommand) -> Result<PipelineStep, InternalErrors> {\n",
    );
    out.push_str("    match cmd {\n");
    for cmd in &steps {
        let kind = cmd.kind.expect("filtered to steps");
        let variant = match kind {
            StepKind::Image => "Image",
            StepKind::Dataset => "Dataset",
        };
        let build = format!(
            "Ok(PipelineStep::{variant}(Box::new(crate::{}::{}::from(settings))))",
            kind.module(),
            cmd.struct_name
        );
        push_feature_gated_arm(&mut out, cmd, &build);
    }
    out.push_str("    }\n}\n\n");

    out.push_str("/// The image step `cmd` configures - an error for a dataset step, which\n");
    out.push_str("/// doesn't run per image.\n");
    out.push_str(
        "pub fn into_algorithm(cmd: PipelineCommand) -> Result<Box<dyn ImageAlgorithm>, InternalErrors> {\n",
    );
    out.push_str("    match into_pipeline_step(cmd)? {\n");
    out.push_str("        PipelineStep::Image(algo) => Ok(algo),\n");
    out.push_str(
        "        PipelineStep::Dataset(algo) => Err(InternalErrors::InvalidArgument(format!(\n",
    );
    out.push_str(
        "            \"{} is a dataset step: it runs once after all images, not per image\",\n",
    );
    out.push_str("            algo.name()\n");
    out.push_str("        ))),\n");
    out.push_str("    }\n}\n");

    out
}

/// One `PipelineCommand::<cmd>(settings) => <build>` match arm - for a
/// feature-gated command, plus the arm that reports the missing feature.
fn push_feature_gated_arm(out: &mut String, cmd: &CommandInfo, build: &str) {
    match &cmd.feature {
        Some(feature) => {
            out.push_str(&format!("        #[cfg(feature = {feature:?})]\n"));
            out.push_str(&format!(
                "        PipelineCommand::{}(settings) => {build},\n",
                cmd.struct_name
            ));
            out.push_str(&format!("        #[cfg(not(feature = {feature:?}))]\n"));
            out.push_str(&format!(
                "        PipelineCommand::{}(_settings) => Err(InternalErrors::Generic(\"This build was compiled without the {feature} feature; {} is unavailable.\".into())),\n",
                cmd.struct_name, cmd.struct_name
            ));
        }
        None => out.push_str(&format!(
            "        PipelineCommand::{}(settings) => {build},\n",
            cmd.struct_name
        )),
    }
}

// ============================================================
// All helpers unchanged from your original
// ============================================================

/// Scans `algos.rs` for top-level `#[cfg(feature = "...")] mod <name>;` declarations,
/// returning a map from module name to the gating feature (if any). A module with
/// no `#[cfg(feature = ...)]` attribute maps to `None`.
fn parse_module_features(algos_rs_path: &Path) -> HashMap<String, Option<String>> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string(algos_rs_path) else {
        return map;
    };
    let Ok(file) = parse_file(&content) else {
        return map;
    };
    for item in &file.items {
        if let Item::Mod(item_mod) = item {
            let name = item_mod.ident.to_string();
            let feature = item_mod.attrs.iter().find_map(|attr| {
                if !attr.path().is_ident("cfg") {
                    return None;
                }
                let tokens = attr.meta.require_list().ok()?.tokens.to_string();
                let start = tokens.find('"')?;
                let end = tokens[start + 1..].find('"')?;
                Some(tokens[start + 1..start + 1 + end].to_string())
            });
            map.insert(name, feature);
        }
    }
    map
}

fn scan_directory(
    dir: &Path,
    commands: &mut Vec<CommandInfo>,
    enums: &mut Vec<EnumInfo>,
    feature: Option<&str>,
    mod_root_overrides: &HashMap<String, Option<String>>,
) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_directory(&path, commands, enums, feature, mod_root_overrides);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|n| n != "mod.rs")
            {
                // A file-specific gate (from the mod-root file) takes precedence over
                // the inherited directory-level `feature`; a declaration with no cfg
                // attribute of its own (`Some(None)`) falls back to it instead.
                let module_name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
                let effective_feature = mod_root_overrides
                    .get(module_name)
                    .and_then(|f| f.clone())
                    .or_else(|| feature.map(|s| s.to_string()));
                extract_command_structs(&path, commands, enums, effective_feature.as_deref());
            }
        }
    }
}

#[allow(dead_code)]
/// `#[cmdsmeta(file_extensions = ...)]`: a string or a constant's name.
#[derive(Debug, Clone)]
enum FileExtensions {
    /// Comma-separated, e.g. "pt,pth".
    Literal(String),
    /// A constant of `src/file_extensions.rs`, e.g. `NN_MODEL_EXTENSIONS`.
    Constant(String),
}

#[derive(Debug, Clone)]
struct FieldMetadata {
    min: Option<f32>,
    max: Option<f32>,
    default: Option<f64>,
    default_expr: Option<String>,
    step: Option<f32>,
    /// Stable serialized name from #[cmdsmeta(key = "...")] (snake_case), so
    /// the Rust field can be renamed without breaking saved projects/scripts.
    key: Option<String>,
    unit: Option<String>,
    /// `#[cmdsmeta(unit_of = "min_size, max_size")]` on a `SizeUnits` field:
    /// the fields beside it that are given in this unit. Required there
    /// (see [`check_size_units`]).
    unit_of: Vec<String>,
    display_name: Option<String>,
    summary: bool,
    optional: bool,
    visibility: Visibility,
    /// File extensions (no leading dot) for `PathBuf` fields rendered with a
    /// "Browse…" button. Empty/absent means any file is selectable.
    file_extensions: Option<FileExtensions>,
    /// `#[cmdsmeta(script)]` on a `String` field: a Python script, edited in
    /// the script editor (`ParamType::Script`) instead of a text field.
    script: bool,
    /// `#[cmdsmeta(measurement)]` on a `String` field: a measurement's key,
    /// picked from the project's measurements (`ParamType::Measurement`).
    measurement: bool,
    /// `#[cmdsmeta(read_only)]`: shown, not editable (`ParamType::Label`) -
    /// e.g. a value that comes from elsewhere. On a data-carrying enum it's
    /// the variant choice that's fixed; the variant's own value stays
    /// editable.
    read_only: bool,
    /// `#[cmdsmeta(section = "...")]`: the section the setting is shown in.
    section: Option<String>,
    /// `#[cmdsmeta(measurement_id = "pearson")]` on a `String` field: the
    /// measurement step's ID (unique in the project, its measurements'
    /// keys start with it); new names are "pearson_01", "pearson_02", ...
    measurement_id: Option<String>,
}

/// `#[cmdsmeta(visibility = ...)]` of a setting or a dropdown option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Visibility {
    /// Always shown (also when no `visibility` is given).
    #[default]
    Default,
    /// Shown only while the step's advanced settings are expanded.
    Advanced,
    /// Never shown in the UI.
    Hidden,
}

impl Visibility {
    fn is_hidden(self) -> bool {
        self == Visibility::Hidden
    }
    fn is_advanced(self) -> bool {
        self == Visibility::Advanced
    }
}

/// Parses the value of `visibility = Default | Advanced | Hidden`.
fn parse_visibility(meta: &syn::meta::ParseNestedMeta) -> syn::Result<Visibility> {
    let value: syn::Ident = meta.value()?.parse()?;
    match value.to_string().as_str() {
        "Default" => Ok(Visibility::Default),
        "Advanced" => Ok(Visibility::Advanced),
        "Hidden" => Ok(Visibility::Hidden),
        other => {
            panic!("cmdsmeta: unknown visibility `{other}` - use `Default`, `Advanced` or `Hidden`")
        }
    }
}

impl Default for FieldMetadata {
    fn default() -> Self {
        Self {
            min: None,
            max: None,
            default: None,
            default_expr: None,
            step: None,
            key: None,
            unit: None,
            unit_of: Vec::new(),
            display_name: None,
            summary: false,
            optional: false,
            visibility: Visibility::Default,
            file_extensions: None,
            script: false,
            measurement: false,
            read_only: false,
            section: None,
            measurement_id: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct StructMetadata {
    /// Explicit category override from #[cmdsmeta(category = "...")]: a
    /// comma list, the first entry the command's home (its colour, its
    /// section when several chips are on), the others the stages it also
    /// works in (e.g. Morphological: `"preprocessing, instance_segmentation"`).
    category: Option<String>,
    /// Explicit display name override from #[cmdsmeta(display_name = "...")],
    /// shown in the command picker/header instead of the bare struct name.
    display_name: Option<String>,
    /// Explicit list of categories that may follow this command, from
    /// #[cmdsmeta(next = "extract,classify")]. Overrides the category-derived
    /// default successors (see `default_next_for_category`). Used to decouple a
    /// command's display `category` from what is allowed to come after it — e.g.
    /// StarDist/Cellpose live in `segment` for grouping but flow straight to
    /// `extract`, while U-Net (also `segment`) flows to `object`.
    next: Option<Vec<String>>,
    /// Stable serialized/script name from #[cmdsmeta(key = "...")] (snake_case).
    /// `None` keeps deriving it from the struct name; set it before renaming a
    /// struct so saved projects and scripts keep working.
    key: Option<String>,
    /// The command runs on volumes (3D) too, from #[cmdsmeta(volumes = true)].
    /// Without it a command works on planes (2D) only - module checks refuse
    /// it for a z-stack analysed as volume.
    volumes: bool,
}

/// Which step trait a command implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepKind {
    /// `impl ImageAlgorithm`: runs per tile or per image (`crate::algos`).
    Image,
    /// `impl DatasetAlgorithm`: runs once after every image (`crate::dataset`).
    Dataset,
}

impl StepKind {
    fn from_trait(name: &str) -> Option<Self> {
        match name {
            "ImageAlgorithm" => Some(Self::Image),
            "DatasetAlgorithm" => Some(Self::Dataset),
            _ => None,
        }
    }

    /// The core module the command struct is re-exported from.
    fn module(self) -> &'static str {
        match self {
            Self::Image => "algos",
            Self::Dataset => "dataset",
        }
    }
}

#[derive(Debug, Clone)]
struct CommandInfo {
    struct_name: String,
    fields: Vec<FieldInfo>,
    /// The home category (the first of `#[cmdsmeta(category = "...")]`).
    category: String,
    /// The further categories of `#[cmdsmeta(category = "a, b")]`, normalised.
    extra_categories: Vec<String>,
    _source_file: String,
    doc_comments: Vec<String>,
    /// `Some` for a pipeline command - a struct that implements one of the
    /// step traits - `None` for a helper struct used by one.
    kind: Option<StepKind>,
    struct_meta: StructMetadata,
    /// Cargo feature (in the `core` crate) that must be enabled for this command's
    /// `crate::algos::<struct_name>` to exist, e.g. `Some("ai")` for U-Net/Cellpose/StarDist.
    feature: Option<String>,
}

#[derive(Debug, Clone)]
struct FieldInfo {
    name: String,
    ty: String,
    doc_comments: Vec<String>,
    meta: FieldMetadata,
}

#[derive(Debug, Clone)]
struct EnumInfo {
    enum_name: String,
    variants: Vec<EnumVariant>,
    source_file: String,
    doc_comments: Vec<String>,
    feature: Option<String>,
}

impl EnumInfo {
    /// A "rich" enum has at least one struct-like (named-field) variant, e.g.
    /// `Scale { factor: f32 }`. These are generated as an internally-tagged
    /// (`#[serde(tag = "type")]`) settings enum — a `oneOf` + `const` discriminator in the
    /// JSON schema — so each variant only carries the fields it actually needs, instead of
    /// every command sharing one flat struct with fields whose meaning shifts per variant.
    ///
    /// Plain/tuple enums (e.g. `Outliers(f32)`) keep the existing externally-tagged
    /// representation, since internal tagging can't represent a tuple variant and switching
    /// representation would break already-saved project files.
    fn is_rich(&self) -> bool {
        self.variants.iter().any(|v| v.is_rich())
    }

    /// True if the GUI needs a discriminant dropdown *plus* extra sibling
    /// `ParameterDef`s for the currently active variant's own data - either a
    /// named-field ("rich") variant, or a single-unnamed-field tuple variant
    /// like `Outliers(f32)` or `MultiFor(Vec<ObjectClass>)`. Broader than
    /// [`Self::is_rich`], which is only about the *serialization* shape
    /// (internal vs external tagging) - a plain tuple variant keeps external
    /// tagging but still needs its payload exposed as an editable field.
    fn has_variant_payload(&self) -> bool {
        self.variants
            .iter()
            .any(|v| v.is_rich() || v.data_type.is_some())
    }

    fn settings_name(&self) -> String {
        format!(
            "{}{}Settings",
            to_pascal_case(&self.source_file),
            self.enum_name
        )
    }
}

#[derive(Debug, Clone)]
struct EnumVariant {
    name: String,
    data_type: Option<String>,
    /// Named (struct-like) variant fields, e.g. `Scale { factor: f32 }`. Empty for
    /// unit variants and for the single-unnamed-field tuple variants covered by
    /// `data_type` (e.g. `Outliers(f32)`). A variant has at most one of `data_type`
    /// / non-empty `named_fields` set.
    named_fields: Vec<FieldInfo>,
    doc_comments: Vec<String>,
    display_name: Option<String>,
    /// `#[cmdsmeta(visibility = ...)]` of this dropdown option.
    visibility: Visibility,
}

impl EnumVariant {
    fn is_rich(&self) -> bool {
        !self.named_fields.is_empty()
    }
}

fn extract_command_structs(
    file_path: &Path,
    commands: &mut Vec<CommandInfo>,
    enums: &mut Vec<EnumInfo>,
    feature: Option<&str>,
) {
    let content = match fs::read_to_string(file_path) {
        Ok(c) => c,
        Err(_) => return,
    };

    if !content.contains("impl ") {
        return;
    }

    let ast = match parse_file(&content) {
        Ok(ast) => ast,
        Err(e) => {
            eprintln!("Failed to parse {}: {}", file_path.display(), e);
            return;
        }
    };

    let category = determine_category(file_path);
    let source_file = extract_source_module(file_path);

    // Only structs with `impl ImageAlgorithm for X` / `impl DatasetAlgorithm
    // for X` are pipeline commands.
    let algo_structs: HashMap<String, StepKind> = ast
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Impl(item_impl) = item {
                let trait_name = item_impl
                    .trait_
                    .as_ref()
                    .and_then(|(path, _)| path.segments.last())
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                if let Some(kind) = StepKind::from_trait(&trait_name)
                    && let Type::Path(tp) = item_impl.self_ty.as_ref()
                {
                    return tp.path.segments.last().map(|s| (s.ident.to_string(), kind));
                }
            }
            None
        })
        .collect();

    for item in ast.items {
        match item {
            Item::Struct(item_struct) => {
                if !matches!(item_struct.vis, syn::Visibility::Public(_)) {
                    continue;
                }
                let struct_name = item_struct.ident.to_string();
                if struct_name.ends_with("Settings")
                    || struct_name.ends_with("Parameters")
                    || struct_name == "PipelineContext"
                {
                    continue;
                }
                let kind = algo_structs.get(&struct_name).copied();
                // Neither a step nor a settings helper of one (those derive
                // `CommandsMeta`): e.g. `DatasetContext` next to the steps.
                if kind.is_none() && !derives(&item_struct.attrs, "CommandsMeta") {
                    continue;
                }
                let fields = extract_fields(&item_struct);
                let doc_comments = extract_doc_comments(&item_struct.attrs);
                let struct_meta = parse_struct_meta(&item_struct.attrs);
                // Explicit category annotation overrides directory heuristic
                let declared: Vec<String> = struct_meta
                    .category
                    .as_deref()
                    .map(|raw| {
                        raw.split(',')
                            .map(str::trim)
                            .filter(|c| !c.is_empty())
                            .map(normalize_category)
                            .collect()
                    })
                    .unwrap_or_default();
                let effective_category = declared
                    .first()
                    .cloned()
                    .unwrap_or_else(|| category.clone());
                let extra_categories: Vec<String> = declared.iter().skip(1).cloned().collect();
                commands.push(CommandInfo {
                    struct_name,
                    fields,
                    category: effective_category,
                    extra_categories,
                    _source_file: source_file.clone(),
                    doc_comments,
                    kind,
                    struct_meta,
                    feature: feature.map(str::to_string),
                });
            }
            Item::Enum(item_enum) => {
                if !matches!(item_enum.vis, syn::Visibility::Public(_)) {
                    continue;
                }
                let enum_name = item_enum.ident.to_string();
                if enum_name.ends_with("Settings") || enum_name == "Result" || enum_name == "Option"
                {
                    continue;
                }
                let variants = extract_enum_variants(&item_enum);
                if !variants.is_empty() {
                    let doc_comments = extract_doc_comments(&item_enum.attrs);
                    enums.push(EnumInfo {
                        enum_name,
                        variants,
                        source_file: source_file.clone(),
                        doc_comments,
                        feature: feature.map(str::to_string),
                    });
                }
            }
            _ => {}
        }
    }
}

/// Whether `attrs` contain `#[derive(..., <name>, ...)]`.
fn derives(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("derive")
            && attr
                .meta
                .require_list()
                .is_ok_and(|list| list.tokens.to_string().split(',').any(|t| t.trim() == name))
    })
}

fn determine_category(file_path: &Path) -> String {
    let path_str = file_path.to_string_lossy();
    // Checked first, ahead of the generic filename-substring checks below:
    // a file living under `algos/object/` (e.g. `object_math.rs`) would
    // otherwise get misclassified by, say, the `"math"` check meant for
    // `algos/math/`.
    if path_str.contains("/dataset/") {
        "Dataset".to_string()
    } else if path_str.contains("/object/")
        || path_str.contains("classification")
        || path_str.contains("extract")
    {
        "Object".to_string()
    } else if path_str.contains("filters")
        || path_str.contains("blur")
        || path_str.contains("morphology")
        || path_str.contains("edge")
        || path_str.contains("contrast")
        || path_str.contains("color")
        || path_str.contains("math")
        || path_str.contains("spatial")
    {
        "Preprocessing".to_string()
    } else if path_str.contains("segmentation") || path_str.contains("threshold") {
        "Segmentation".to_string()
    } else {
        "Other".to_string()
    }
}

/// Normalise a user-supplied category string (from #[cmdsmeta(category = "...")]) into
/// the canonical internal name used throughout the generator.
fn normalize_category(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "Preprocessing" | "preprocessing" => "Preprocessing".to_string(),
        "segment" | "segmentation" | "ai_segmentation" => "Segmentation".to_string(),
        "instance_segmentation" => "InstanceSegmentation".to_string(),
        "extract" => "Extract".to_string(),
        "measure" => "Measure".to_string(),
        "object" | "classify" | "classification" => "Object".to_string(),
        "dataset" => "Dataset".to_string(),
        "utility" => "Utility".to_string(),
        _ => "Other".to_string(),
    }
}

/// Read struct-level #[cmdsmeta(category = "...")] attributes.
fn parse_struct_meta(attrs: &[syn::Attribute]) -> StructMetadata {
    let mut meta = StructMetadata::default();
    for attr in attrs {
        if attr.path().is_ident("cmdsmeta") {
            let _ = attr.parse_nested_meta(|m| {
                if m.path.is_ident("category") {
                    let value: syn::LitStr = m.value()?.parse()?;
                    meta.category = Some(value.value());
                } else if m.path.is_ident("display_name") {
                    let value: syn::LitStr = m.value()?.parse()?;
                    meta.display_name = Some(value.value());
                } else if m.path.is_ident("key") {
                    let value: syn::LitStr = m.value()?.parse()?;
                    meta.key = Some(validated_key(&value.value()));
                } else if m.path.is_ident("volumes") {
                    let value: syn::LitBool = m.value()?.parse()?;
                    meta.volumes = value.value();
                } else if m.path.is_ident("next") {
                    let value: syn::LitStr = m.value()?.parse()?;
                    meta.next = Some(
                        value
                            .value()
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    );
                }
                // Consume any value so the parser advances even for unknown keys
                if m.input.peek(syn::Token![=]) {
                    let _: syn::Expr = m.value()?.parse()?;
                }
                Ok(())
            });
        }
    }
    meta
}

/// Whether three or more variants all start or all end with the same
/// CamelCase word - what clippy's `enum_variant_names` flags.
fn variants_share_word(variants: &[EnumVariant]) -> bool {
    if variants.len() < 3 {
        return false;
    }
    let words = |name: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in name.chars() {
            match out.last_mut() {
                Some(w) if !c.is_uppercase() => w.push(c),
                _ => out.push(c.to_string()),
            }
        }
        out
    };
    let all: Vec<Vec<String>> = variants.iter().map(|v| words(&v.name)).collect();
    let same = |pick: fn(&Vec<String>) -> Option<&String>| {
        let first = pick(&all[0]);
        first.is_some() && all.iter().all(|w| pick(w) == first)
    };
    same(|w| w.first()) || same(|w| w.last())
}

/// Writes `docs` (trimmed source doc lines) as `///` comments, each line
/// as it is - the generated docs and the JSON schema descriptions read
/// exactly like the source.
fn push_doc_comments(out: &mut String, indent: &str, docs: &[String]) {
    for doc in docs {
        out.push_str(&format!("{indent}/// {doc}\n"));
    }
}

fn extract_doc_comments(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut docs = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("doc")
            && let syn::Meta::NameValue(nv) = &attr.meta
            && let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
        {
            // `/// text` lowers to `#[doc = " text"]` - the leading
            // space is part of the attribute value, not a stylistic
            // choice. Trimming only the end (as this used to) leaves
            // it in, so re-emitting via `format!("/// {}\n", doc)`
            // below doubles it up into `///  text`. `trim()` (both
            // ends) strips it, matching `extract_enum_variants`,
            // which already gets this right for variant docs.
            docs.push(s.value().trim().to_string());
        }
    }
    docs
}

fn extract_source_module(file_path: &Path) -> String {
    let path_str = file_path.to_string_lossy();
    // The path below the module root (`algos/` or `dataset/`).
    for root in ["algos/", "dataset/"] {
        if let Some(pos) = path_str.find(root) {
            let after_root = &path_str[pos + root.len()..];
            let without_rs = after_root.strip_suffix(".rs").unwrap_or(after_root);
            return without_rs.replace("/", "_").replace("\\", "_");
        }
    }
    "unknown".to_string()
}

fn extract_fields(item_struct: &ItemStruct) -> Vec<FieldInfo> {
    let mut fields = Vec::new();
    if let syn::Fields::Named(named) = &item_struct.fields {
        for field in &named.named {
            if let Some(ident) = &field.ident {
                let doc_comments = extract_doc_comments(&field.attrs);
                let metadata = parse_custom_meta(field);
                let ty = type_to_string(&field.ty);
                fields.push(FieldInfo {
                    name: ident.to_string(),
                    ty,
                    doc_comments,
                    meta: metadata,
                });
            }
        }
    }
    fields
}

fn extract_enum_variants(item_enum: &ItemEnum) -> Vec<EnumVariant> {
    item_enum
        .variants
        .iter()
        .map(|v| {
            let mut doc_comments = Vec::new();
            let mut display_name: Option<String> = None;
            let mut visibility = Visibility::Default;
            for attr in &v.attrs {
                if attr.path().is_ident("doc")
                    && let syn::Meta::NameValue(nv) = &attr.meta
                    && let syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(s),
                        ..
                    }) = &nv.value
                {
                    doc_comments.push(s.value().trim().to_string());
                }
                if attr.path().is_ident("cmdsmeta") {
                    let _ = attr.parse_nested_meta(|meta| {
                        if meta.path.is_ident("display_name") {
                            let value: syn::LitStr = meta.value()?.parse()?;
                            display_name = Some(value.value());
                        } else if meta.path.is_ident("visibility") {
                            visibility = parse_visibility(&meta)?;
                        } else if meta.path.is_ident("visible") {
                            panic!(
                                "cmdsmeta: `visible` was replaced by \
                                 `visibility = Default | Advanced | Hidden`"
                            );
                        } else if meta.input.peek(syn::Token![=]) {
                            let _: syn::Expr = meta.value()?.parse()?;
                        }
                        Ok(())
                    });
                }
            }
            let (data_type, named_fields) = match &v.fields {
                syn::Fields::Unnamed(unnamed) if unnamed.unnamed.len() == 1 => {
                    (Some(type_to_string(&unnamed.unnamed[0].ty)), Vec::new())
                }
                syn::Fields::Named(named) => {
                    let fields = named
                        .named
                        .iter()
                        .filter_map(|f| {
                            let ident = f.ident.as_ref()?;
                            Some(FieldInfo {
                                name: ident.to_string(),
                                ty: type_to_string(&f.ty),
                                doc_comments: extract_doc_comments(&f.attrs),
                                meta: parse_custom_meta(f),
                            })
                        })
                        .collect();
                    (None, fields)
                }
                _ => (None, Vec::new()),
            };
            EnumVariant {
                name: v.ident.to_string(),
                data_type,
                named_fields,
                doc_comments,
                display_name,
                visibility,
            }
        })
        .collect()
}

fn type_to_string(ty: &Type) -> String {
    match ty {
        Type::Path(type_path) => {
            let mut result = String::new();
            for (i, segment) in type_path.path.segments.iter().enumerate() {
                if i > 0 {
                    result.push_str("::");
                }
                result.push_str(&segment.ident.to_string());
                if let PathArguments::AngleBracketed(args) = &segment.arguments {
                    result.push('<');
                    for (i, arg) in args.args.iter().enumerate() {
                        if i > 0 {
                            result.push_str(", ");
                        }
                        match arg {
                            GenericArgument::Type(inner_ty) => {
                                result.push_str(&type_to_string(inner_ty));
                            }
                            GenericArgument::Const(expr) => {
                                result.push_str(&quote::quote!(#expr).to_string());
                            }
                            _ => result.push('_'),
                        }
                    }
                    result.push('>');
                }
            }
            result
        }
        Type::Array(type_array) => {
            format!(
                "[{}; {}]",
                type_to_string(&type_array.elem),
                quote::quote!(&type_array.len)
            )
        }
        _ => "Unknown".to_string(),
    }
}

fn map_to_settings_type(ty: &str, enums: &[EnumInfo], commands: &[CommandInfo]) -> String {
    if ty.starts_with("Vec<") && ty.ends_with('>') {
        let inner = &ty[4..ty.len() - 1];
        return format!("Vec<{}>", map_to_settings_type(inner, enums, commands));
    }
    if ty.starts_with("Option<") && ty.ends_with('>') {
        let inner = &ty[7..ty.len() - 1];
        return format!("Option<{}>", map_to_settings_type(inner, enums, commands));
    }
    if let Some(e) = enums.iter().find(|e| e.enum_name == ty) {
        return format!("{}{}Settings", to_pascal_case(&e.source_file), ty);
    }
    if commands.iter().any(|c| c.struct_name == ty) {
        return format!("{}Settings", ty);
    }
    ty.to_string()
}

fn parse_custom_meta(field: &syn::Field) -> FieldMetadata {
    let mut metadata = FieldMetadata::default();
    for attr in &field.attrs {
        if attr.path().is_ident("cmdsettings") || attr.path().is_ident("cmdsmeta") {
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("min") {
                    let stream = meta.value()?;
                    metadata.min = Some(if stream.peek(syn::LitFloat) {
                        stream.parse::<syn::LitFloat>()?.base10_parse::<f32>()?
                    } else {
                        stream.parse::<syn::LitInt>()?.base10_parse::<f32>()?
                    });
                } else if meta.path.is_ident("max") {
                    let stream = meta.value()?;
                    metadata.max = Some(if stream.peek(syn::LitFloat) {
                        stream.parse::<syn::LitFloat>()?.base10_parse::<f32>()?
                    } else {
                        stream.parse::<syn::LitInt>()?.base10_parse::<f32>()?
                    });
                } else if meta.path.is_ident("key") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.key = Some(validated_key(&value.value()));
                } else if meta.path.is_ident("unit") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.unit = Some(value.value());
                } else if meta.path.is_ident("unit_of") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.unit_of = value
                        .value()
                        .split(',')
                        .map(|name| name.trim().to_string())
                        .collect();
                } else if meta.path.is_ident("display_name") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.display_name = Some(value.value());
                } else if meta.path.is_ident("default") {
                    let stream = meta.value()?;
                    if stream.peek(syn::LitFloat) {
                        metadata.default =
                            Some(stream.parse::<syn::LitFloat>()?.base10_parse::<f64>()?);
                    } else if stream.peek(syn::LitInt) {
                        metadata.default =
                            Some(stream.parse::<syn::LitInt>()?.base10_parse::<f64>()?);
                    } else if stream.peek(syn::LitBool) {
                        let b = stream.parse::<syn::LitBool>()?;
                        metadata.default = Some(if b.value { 1.0 } else { 0.0 });
                    } else {
                        let expr: syn::Expr = stream.parse()?;
                        metadata.default_expr = Some(quote::quote!(#expr).to_string());
                    }
                } else if meta.path.is_ident("step") {
                    let stream = meta.value()?;
                    metadata.step = Some(if stream.peek(syn::LitFloat) {
                        stream.parse::<syn::LitFloat>()?.base10_parse::<f32>()?
                    } else {
                        stream.parse::<syn::LitInt>()?.base10_parse::<f32>()?
                    });
                } else if meta.path.is_ident("summary") {
                    // Default to true; if "= false" is present, honour it.
                    metadata.summary = true;
                    if let Ok(stream) = meta.value()
                        && let Ok(b) = stream.parse::<syn::LitBool>()
                    {
                        metadata.summary = b.value;
                    }
                } else if meta.path.is_ident("optional") {
                    metadata.optional = true;
                    if let Ok(stream) = meta.value()
                        && let Ok(b) = stream.parse::<syn::LitBool>()
                    {
                        metadata.optional = b.value;
                    }
                } else if meta.path.is_ident("visibility") {
                    metadata.visibility = parse_visibility(&meta)?;
                } else if meta.path.is_ident("visible") {
                    panic!(
                        "cmdsmeta: `visible` was replaced by \
                         `visibility = Default | Advanced | Hidden`"
                    );
                } else if meta.path.is_ident("file_extensions") {
                    // A string ("pt,pth") or the name of a constant in
                    // `src/file_extensions.rs` (`NN_MODEL_EXTENSIONS`).
                    let value: syn::Expr = meta.value()?.parse()?;
                    metadata.file_extensions = Some(match value {
                        syn::Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Str(s),
                            ..
                        }) => FileExtensions::Literal(s.value()),
                        syn::Expr::Path(p) if p.path.get_ident().is_some() => {
                            FileExtensions::Constant(p.path.get_ident().unwrap().to_string())
                        }
                        other => {
                            return Err(syn::Error::new_spanned(
                                other,
                                "cmdsmeta: `file_extensions` takes a string or a constant \
                                 of `src/file_extensions.rs`",
                            ));
                        }
                    });
                } else if meta.path.is_ident("read_only") {
                    metadata.read_only = true;
                } else if meta.path.is_ident("section") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.section = Some(value.value());
                } else if meta.path.is_ident("measurement_id") {
                    let value: syn::LitStr = meta.value()?.parse()?;
                    metadata.measurement_id = Some(value.value());
                } else if meta.path.is_ident("measurement") {
                    metadata.measurement = true;
                } else if meta.path.is_ident("script") {
                    metadata.script = true;
                    if let Ok(stream) = meta.value()
                        && let Ok(b) = stream.parse::<syn::LitBool>()
                    {
                        metadata.script = b.value;
                    }
                }
                Ok(())
            });
        }
    }
    metadata
}

fn pascal_to_title_case(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut result = String::new();
    for i in 0..chars.len() {
        let c = chars[i];
        if c.is_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            // Standard lower→upper boundary (e.g. "addOutput" → "add Output")
            // OR start of a new capitalized word after an acronym (e.g. "HTMLParser" → "HTML Parser")
            if prev.is_lowercase()
                || (prev.is_uppercase() && next.is_some_and(|n| n.is_lowercase()))
            {
                result.push(' ');
            }
        }
        // A number after a word is a word of its own ("Diagonal45" ->
        // "Diagonal 45").
        if c.is_ascii_digit() && i > 0 && chars[i - 1].is_lowercase() {
            result.push(' ');
        }
        result.push(c);
    }
    result
}

fn snake_to_title_case(s: &str) -> String {
    s.split('_')
        .filter(|w| !w.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn to_pascal_case(s: &str) -> String {
    s.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect()
}

fn to_camel_case(s: &str) -> String {
    let mut result = String::new();
    let mut capitalize_next = false;
    for (i, c) in s.chars().enumerate() {
        if c == '_' || c == '-' || c == ' ' {
            capitalize_next = true;
        } else if i == 0 {
            result.push(c.to_ascii_lowercase());
        } else if capitalize_next {
            result.push(c.to_ascii_uppercase());
            capitalize_next = false;
        } else {
            result.push(c);
        }
    }
    result
}

fn pascal_to_snake_case(s: &str) -> String {
    pascal_to_title_case(s)
        .split(' ')
        .map(|w| w.to_lowercase())
        .collect::<Vec<_>>()
        .join("_")
}

fn pascal_to_kebab_case(s: &str) -> String {
    pascal_to_title_case(s)
        .split(' ')
        .map(|w| w.to_lowercase())
        .collect::<Vec<_>>()
        .join("-")
}

/// Extra accepted spellings for one enum variant's serialized tag/value,
/// emitted as a `#[serde(alias = "...")]` line right above the variant.
/// The *canonical* form that actually gets written out is always whatever
/// the enclosing enum's `#[serde(rename_all = "SCREAMING_SNAKE_CASE")]`
/// produces - these aliases only widen what's *accepted* on read, so
/// hand-edited pipeline/project files (or ones saved by an older build that
/// wrote camelCase) still parse. Returns `""` if every alternate spelling
/// collapses to the same string (single-word variant names - e.g. "None" -
/// camelCase, snake_case and kebab-case are all just "none"), since a bare
/// `#[serde(alias = ...)]` with only duplicate values would be noise.
fn serde_variant_alias_attr(variant_name: &str) -> String {
    let mut aliases = vec![
        to_camel_case(variant_name),
        pascal_to_snake_case(variant_name),
        pascal_to_kebab_case(variant_name),
    ];
    aliases.sort();
    aliases.dedup();
    if aliases.is_empty() {
        return String::new();
    }
    let attrs: String = aliases
        .iter()
        .map(|a| format!("alias = \"{a}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!("    #[serde({attrs})]\n")
}

/// Validates a `#[cmdsmeta(key = "...")]` value: non-empty snake_case
/// (`[a-z0-9_]`, starting with a letter). Panics (= build error) otherwise.
fn validated_key(key: &str) -> String {
    let valid = key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        panic!("cmdsmeta: key `{key}` must be snake_case, e.g. `gaussian_blur`");
    }
    key.to_string()
}

/// Stable snake_case name of a command - its serialized `type` tag (upper-cased)
/// and its name in scripts: the explicit `key`, else derived from the struct name.
fn command_key(cmd: &CommandInfo) -> String {
    match &cmd.struct_meta.key {
        Some(key) => key.clone(),
        None => serde_snake_case(&cmd.struct_name),
    }
}

/// serde's `rename_all = "snake_case"` for a variant name: `_` before every
/// uppercase letter but the first (`UNet` -> `u_net`). Must match serde
/// exactly - the upper-cased result is the serialized `type` tag.
fn serde_snake_case(variant: &str) -> String {
    let mut out = String::new();
    for (i, c) in variant.char_indices() {
        if i > 0 && c.is_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// [`command_key`] in PascalCase, the form [`serde_variant_alias_attr`] expects.
fn command_pascal_name(cmd: &CommandInfo) -> String {
    match &cmd.struct_meta.key {
        Some(key) => to_pascal_case(key),
        None => cmd.struct_name.clone(),
    }
}

/// Panics (= build error) if two commands would share a serialized tag.
fn check_unique_command_keys(cmds: &[&CommandInfo]) {
    let mut seen: HashMap<String, &str> = HashMap::new();
    for cmd in cmds {
        let tag = command_key(cmd).to_ascii_uppercase();
        if let Some(other) = seen.insert(tag.clone(), &cmd.struct_name) {
            panic!(
                "cmdsmeta: `{}` and `{other}` both serialize as `{tag}` - give one an explicit `key`",
                cmd.struct_name
            );
        }
    }
}

/// `#[serde(rename = "...")]` for a field with an explicit `key`, else `""`.
fn serde_field_rename_attr(meta: &FieldMetadata, indent: &str) -> String {
    match &meta.key {
        Some(key) => format!("{indent}#[serde(rename = \"{}\")]\n", to_camel_case(key)),
        None => String::new(),
    }
}

fn is_user_enum(ty: &str, all_enums: &[EnumInfo]) -> bool {
    if ty.starts_with("Vec<")
        || ty.starts_with("Option<")
        || ty.starts_with("Result<")
        || ty.starts_with("HashMap<")
        || ty.starts_with("BTreeMap<")
        || ty.starts_with('[')
    {
        return false;
    }
    let stdlib_types = [
        "f32",
        "f64",
        "i32",
        "i64",
        "u32",
        "u64",
        "usize",
        "bool",
        "String",
        "PathBuf",
        "Duration",
        "SystemTime",
    ];
    if stdlib_types.contains(&ty) {
        return false;
    }
    all_enums.iter().any(|e| e.enum_name == ty)
}

fn is_user_struct(ty: &str, all_commands: &[CommandInfo]) -> bool {
    if ty.starts_with("Vec<")
        || ty.starts_with("Option<")
        || ty.starts_with("Result<")
        || ty.starts_with("HashMap<")
        || ty.starts_with("BTreeMap<")
        || ty.starts_with('[')
    {
        return false;
    }
    let stdlib_types = [
        "f32",
        "f64",
        "i32",
        "i64",
        "u32",
        "u64",
        "usize",
        "bool",
        "String",
        "PathBuf",
        "Duration",
        "SystemTime",
    ];
    if stdlib_types.contains(&ty) {
        return false;
    }
    all_commands.iter().any(|c| c.struct_name == ty)
}

/// A doc comment as the help text the app shows (markdown, drawn by the
/// GUI's `StyledText`), not as rustdoc: an intra-doc link becomes its name
/// as code (`[`a::B`]` -> `` `B` ``, `[text](a::B)` -> `text`), code
/// blocks and an "Examples" section go, other headings become a bold line.
/// The `///` comments re-emitted into `pipeline_command_settings.rs` keep
/// the rustdoc as it is.
fn doc_to_help(doc_comments: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_code = false;
    let mut in_examples = false;
    for line in doc_comments {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix('#') {
            let heading = heading.trim_start_matches('#').trim();
            in_examples =
                heading.eq_ignore_ascii_case("examples") || heading.eq_ignore_ascii_case("example");
            if !in_examples {
                out.push(format!("**{heading}**"));
            }
            continue;
        }
        if in_examples {
            continue;
        }
        out.push(replace_intra_doc_links(line));
    }
    // No blank lines left over at either end, nor two in a row.
    out.dedup_by(|b, a| a.trim().is_empty() && b.trim().is_empty());
    while out.first().is_some_and(|l| l.trim().is_empty()) {
        out.remove(0);
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out
}

/// `text` cut after its first sentence: (that sentence, the rest). A
/// period ends a sentence before a space, not in "e.g." / "i.e." or a
/// number.
fn split_first_sentence(text: &str) -> (&str, &str) {
    for (i, _) in text.match_indices(". ") {
        let word_start = text[..i].rfind(' ').map_or(0, |s| s + 1);
        // `(e.g. a spot)`: the abbreviation, not the bracket before it.
        let word = text[word_start..i].trim_start_matches(['(', '[', '"', '\'']);
        if matches!(word, "e.g" | "i.e" | "etc" | "vs" | "approx")
            || word.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        return (text[..=i].trim(), text[i + 1..].trim());
    }
    (text.trim(), "")
}

/// `[`a::B`]` / `[a::B]` -> `` `B` ``; `[text](a::B)` / `[text][a::B]` ->
/// `text`. A web link (`[text](https://...)`) stays.
fn replace_intra_doc_links(line: &str) -> String {
    let is_path = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '`' | '(' | ')' | '!'))
    };
    let last_segment = |s: &str| {
        let s = s.trim_matches('`').trim_end_matches("()");
        s.rsplit("::").next().unwrap_or(s).to_string()
    };
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let inner = &after[..close];
        let tail = &after[close + 1..];
        // `[text](target)` / `[text][target]`
        let target = match tail.chars().next() {
            Some('(') => tail[1..].find(')').map(|end| (&tail[1..1 + end], end + 2)),
            Some('[') => tail[1..].find(']').map(|end| (&tail[1..1 + end], end + 2)),
            _ => None,
        };
        match target {
            Some((target, len)) if target.contains("://") || target.starts_with('#') => {
                out.push_str(&rest[open..open + 1 + close + 1 + len]);
                rest = &tail[len..];
            }
            Some((target, len)) if is_path(target) => {
                if inner.starts_with('`') {
                    out.push_str(&format!("`{}`", last_segment(inner)));
                } else {
                    out.push_str(inner);
                }
                rest = &tail[len..];
            }
            Some(_) => {
                out.push('[');
                rest = after;
            }
            None if is_path(inner) && (inner.starts_with('`') || inner.contains("::")) => {
                out.push_str(&format!("`{}`", last_segment(inner)));
                rest = tail;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Escapes a doc-comment block into the single-line, backslash-escaped string literal body
/// used for both a `ParameterDef.description` and a discriminant-variant's own field.
fn escape_doc_comments(doc_comments: &[String]) -> String {
    let lines: Vec<String> = doc_to_help(doc_comments)
        .iter()
        .map(|s| {
            s.trim_start()
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .trim_end()
                .to_string()
        })
        .collect();
    let last_nonempty = lines
        .iter()
        .rposition(|s| !s.trim().is_empty())
        .map(|i| i + 1)
        .unwrap_or(0);
    lines[..last_nonempty].join("\\n")
}

/// Joins a list of `Vec<ParameterDef>`-typed expressions into one such expression. Used
/// wherever a variable number of sub-expressions (one per field, each already a `Vec`) need to
/// collapse into the single `Vec<ParameterDef>` a command/group-item/variant must produce.
fn concat_param_vecs(parts: &[String]) -> String {
    if parts.is_empty() {
        "vec![]".to_string()
    } else if parts.len() == 1 {
        parts[0].clone()
    } else {
        format!("[{}].concat()", parts.join(", "))
    }
}

/// Builds a single `ParameterDef { ... }` literal for one leaf field (not Vec/Option/HashMap/
/// array/nested-struct/rich-enum — the caller handles those before reaching this point).
///
/// `access` is the Rust expression that reads the field's current value — `"_s.kernel_size"`
/// for an ordinary struct field, or just the bound identifier (e.g. `"factor"`) when called for
/// a field bound out of a rich enum variant's pattern. Returns `None` for unrecognized types,
/// which are silently skipped.
///
/// `default_access` is the field's default value expression: rendered like the value
/// itself, it becomes `default_value` (the UI tells changed settings by it); `None`
/// leaves it empty.
// Each argument is a distinct piece of the literal; five call sites pass them
// straight through, so bundling them into a struct would only add noise.
#[allow(clippy::too_many_arguments)]
fn leaf_param_def_literal(
    ty: &str,
    meta: &FieldMetadata,
    access: &str,
    routing_name: &str,
    display_label: &str,
    description: &str,
    enums: &[EnumInfo],
    default_access: Option<&str>,
) -> Option<String> {
    let (param_type, value_expr, options_expr, option_advanced_expr, min, max) =
        leaf_parts(ty, meta, access, enums)?;
    let default_expr = default_access
        .and_then(|d| leaf_parts(ty, meta, &format!("({d})"), enums))
        .map(|parts| parts.1)
        .unwrap_or_else(|| "String::new()".to_string());
    let step = if param_type == "ParamType::Spinner" {
        meta.step.unwrap_or(1.0)
    } else {
        1.0_f32
    };
    // A measurement step's ID is filled in by itself: only for those who
    // want another name.
    let advanced = meta.visibility.is_advanced() || meta.measurement_id.is_some();
    let option_keys_expr = option_keys_expr(ty, param_type, enums);
    let unit_of = &meta.unit_of;
    Some(format!(
        "ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: {value_expr}, param_type: {param_type}, options: {options_expr}, min: {min:.1}f32, max: {max:.1}f32, step: {step:.4}f32, groups: vec![], default_value: {default_expr}, advanced: {advanced}, option_advanced: {option_advanced_expr}, option_keys: {option_keys_expr}, unit_of: &{unit_of:?}, section: String::new() }}",
    ))
}

/// `&["a", "b"]`: the snake_case names of the shown variants of enum `ty`
/// when it is a dropdown (`ParameterDef::option_keys`), else `&[]`.
fn option_keys_expr(ty: &str, param_type: &str, enums: &[EnumInfo]) -> String {
    // "um" is easier to type than "µm".
    match ty {
        "SizeUnits" => return "&[\"nm\", \"um\", \"px\"]".to_string(),
        "SizeUnitsRel" => return "&[\"nm\", \"um\", \"px\", \"%\"]".to_string(),
        _ => {}
    }
    if param_type != "ParamType::Dropdown" {
        return "&[]".into();
    }
    let Some(enum_info) = enums.iter().find(|e| e.enum_name.as_str() == ty) else {
        return "&[]".into();
    };
    let keys: Vec<String> = enum_info
        .variants
        .iter()
        .filter(|v| !v.visibility.is_hidden())
        .map(|v| format!("\"{}\"", serde_snake_case(&v.name)))
        .collect();
    format!("&[{}]", keys.join(", "))
}

/// `ty` with the model-class aliases (`ModelClass`, `ModelSegmentationClass`,
/// see `types/classes.rs`) replaced by the class type they alias, so they get
/// the same picker and parsing. Only `object_classes()` tells them apart.
fn class_base_type(ty: &str) -> String {
    fn base(name: &str) -> &str {
        match name {
            "ModelClass" => "ObjectClass",
            "ModelSegmentationClass" => "SegmentationClass",
            other => other,
        }
    }
    for wrapper in ["Vec<", "Option<"] {
        if let Some(inner) = ty.strip_prefix(wrapper).and_then(|t| t.strip_suffix('>')) {
            return format!("{wrapper}{}>", base(inner));
        }
    }
    base(ty).to_string()
}

/// The type-dependent parts of a leaf `ParameterDef`: param type, value expression,
/// options expression, per-option "advanced" flags expression, min, max.
fn leaf_parts(
    ty: &str,
    meta: &FieldMetadata,
    access: &str,
    enums: &[EnumInfo],
) -> Option<(&'static str, String, String, String, f32, f32)> {
    let ty = class_base_type(ty);
    let ty = ty.as_str();
    let no_flags = || "vec![]".to_string();
    let (param_type, value_expr, options_expr, min, max) = match ty {
        "f32" | "f64" => {
            if meta.step.is_some() {
                // step given → spinner regardless of min/max
                (
                    "ParamType::Spinner",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    meta.min.unwrap_or(0.0),
                    meta.max.unwrap_or(0.0),
                )
            } else if meta.min.is_some() && meta.max.is_some() {
                // min+max but no step → spinner
                (
                    "ParamType::Spinner",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    meta.min.unwrap(),
                    meta.max.unwrap(),
                )
            } else {
                (
                    "ParamType::Number",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    meta.min.unwrap_or(0.0),
                    meta.max.unwrap_or(0.0),
                )
            }
        }
        "usize" | "u32" | "u64" | "i32" | "i64" => {
            // min == max → read-only label; value is shown but not editable.
            if let (Some(min_v), Some(max_v)) = (meta.min, meta.max)
                && (min_v - max_v).abs() < f32::EPSILON
            {
                return Some((
                    "ParamType::Label",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    no_flags(),
                    0.0,
                    0.0,
                ));
            }
            if let (Some(step), Some(min_v), Some(max_v)) = (meta.step, meta.min, meta.max) {
                if step > 0.0 && min_v < max_v {
                    let count = ((max_v - min_v) / step).floor() as usize + 1;
                    if count < 10 {
                        let opts: Vec<String> = (0..count)
                            .map(|i| {
                                let v = min_v + i as f32 * step;
                                format!("\"{}\".to_string()", v as i64)
                            })
                            .collect();
                        (
                            "ParamType::Dropdown",
                            format!("format!(\"{{}}\", {access})"),
                            format!("vec![{}]", opts.join(", ")),
                            min_v,
                            max_v,
                        )
                    } else {
                        (
                            "ParamType::Spinner",
                            format!("format!(\"{{}}\", {access})"),
                            "vec![]".to_string(),
                            min_v,
                            max_v,
                        )
                    }
                } else {
                    (
                        "ParamType::Number",
                        format!("format!(\"{{}}\", {access})"),
                        "vec![]".to_string(),
                        meta.min.unwrap_or(0.0),
                        meta.max.unwrap_or(0.0),
                    )
                }
            } else if let Some(_step) = meta.step {
                // step without min/max → spinner with no clamping bounds
                (
                    "ParamType::Spinner",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    meta.min.unwrap_or(0.0),
                    meta.max.unwrap_or(0.0),
                )
            } else {
                (
                    "ParamType::Number",
                    format!("format!(\"{{}}\", {access})"),
                    "vec![]".to_string(),
                    meta.min.unwrap_or(0.0),
                    meta.max.unwrap_or(0.0),
                )
            }
        }
        "bool" => (
            "ParamType::Toggle",
            format!("format!(\"{{}}\", {access})"),
            "vec![]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "String" => (
            if meta.script {
                "ParamType::Script"
            } else if meta.measurement {
                "ParamType::Measurement"
            } else {
                "ParamType::Text"
            },
            format!("{access}.clone()"),
            "vec![]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "PathBuf" => {
            // The Slint browse button reads a single comma-separated string from
            // `options[0]` (it splits on ',' itself), so emit one CSV element
            // rather than one element per extension — otherwise only the first
            // extension reaches the file dialog filter.
            let extensions_expr = match &meta.file_extensions {
                Some(FileExtensions::Constant(name)) => {
                    format!("vec![crate::{name}.to_string()]")
                }
                Some(FileExtensions::Literal(exts)) => {
                    let csv = exts
                        .split(',')
                        .map(|e| e.trim())
                        .filter(|e| !e.is_empty())
                        .collect::<Vec<_>>()
                        .join(",");
                    if csv.is_empty() {
                        "vec![]".to_string()
                    } else {
                        format!("vec![\"{csv}\".to_string()]")
                    }
                }
                None => "vec![]".to_string(),
            };
            (
                "ParamType::FilePath",
                format!("{access}.display().to_string()"),
                extensions_expr,
                0.0_f32,
                0.0_f32,
            )
        }
        "ObjectClass" => (
            "ParamType::ObjClass",
            format!("{access}.to_text()"),
            "vec![]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "SegmentationClass" => (
            "ParamType::SegClass",
            format!("format!(\"{{}}\", {access}.as_u32())"),
            "vec![]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "ImageChannelIdx" => (
            "ParamType::ImageChannel",
            format!("{access}.to_string()"),
            "vec![]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "ImageAddress" => (
            "ParamType::ImageAddress",
            format!("{access}.to_param_value()"),
            format!(
                "{{ let (kind, nr) = {access}.param_parts(); vec![kind.to_string(), nr.to_string()] }}"
            ),
            0.0_f32,
            0.0_f32,
        ),
        // A memory slot alone (e.g. Grow Regions' `Memory(MemoryId)` growth
        // channel): the image-address picker, limited to memory kinds by the
        // third option `"memory"`. Same value format, so module insights,
        // slot renaming and script checks treat it like any image address.
        // `access` is a field place or the `__inner` binding of a tuple variant
        // matched by reference; `mem_ref` is a `&MemoryId` for both.
        "MemoryId" => {
            let mem_ref = if access == "__inner" {
                access.to_string()
            } else {
                format!("&{access}")
            };
            (
                "ParamType::ImageAddress",
                format!(
                    "ImageAddress::Memory({{ let __m: &MemoryId = {mem_ref}; *__m }}).to_param_value()"
                ),
                format!(
                    "{{ let (kind, nr) = ImageAddress::Memory({{ let __m: &MemoryId = {mem_ref}; *__m }}).param_parts(); vec![kind.to_string(), nr.to_string(), \"memory\".to_string()] }}"
                ),
                0.0_f32,
                0.0_f32,
            )
        }
        "PixelUnits" => (
            "ParamType::PixelUnits",
            format!(
                "match {access} {{ PixelUnits::Bit => \"bit\".to_string(), PixelUnits::Percent => \"%\".to_string(), PixelUnits::Relative => \"rel\".to_string() }}"
            ),
            "vec![\"bit\".to_string(), \"%\".to_string(), \"rel\".to_string()]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        "SizeUnits" => (
            "ParamType::SizeUnits",
            format!(
                "match {access} {{ SizeUnits::NanoMeter => \"nm\".to_string(), SizeUnits::MicroMeter => \"µm\".to_string(), SizeUnits::Pixels => \"px\".to_string() }}"
            ),
            "vec![\"nm\".to_string(), \"µm\".to_string(), \"px\".to_string()]".to_string(),
            0.0_f32,
            0.0_f32,
        ),
        // A size unit that may also be relative ("%"), e.g. coloc's minimum
        // overlap as a share of the smaller object. Same widget as SizeUnits,
        // one more option.
        "SizeUnitsRel" => (
            "ParamType::SizeUnits",
            format!(
                "match {access} {{ SizeUnitsRel::NanoMeter => \"nm\".to_string(), SizeUnitsRel::MicroMeter => \"µm\".to_string(), SizeUnitsRel::Pixels => \"px\".to_string(), SizeUnitsRel::Percent => \"%\".to_string() }}"
            ),
            "vec![\"nm\".to_string(), \"µm\".to_string(), \"px\".to_string(), \"%\".to_string()]"
                .to_string(),
            0.0_f32,
            0.0_f32,
        ),
        _ => {
            {
                let enum_info = enums.iter().find(|e| e.enum_name.as_str() == ty)?;
                // A rich (named-field) enum's own fields are exposed by the caller as
                // additional sibling ParameterDefs, conditional on the active variant — here
                // we only render the discriminant dropdown itself.
                let settings_name = enum_info.settings_name();
                let display_map: Vec<(String, String)> = enum_info
                    .variants
                    .iter()
                    .map(|v| {
                        let label = v
                            .display_name
                            .as_deref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| pascal_to_title_case(&v.name));
                        (v.name.clone(), label)
                    })
                    .collect();
                // Hidden options never reach the dropdown; advanced ones are flagged.
                let shown: Vec<(&EnumVariant, &(String, String))> = enum_info
                    .variants
                    .iter()
                    .zip(display_map.iter())
                    .filter(|(v, _)| !v.visibility.is_hidden())
                    .collect();
                let options: Vec<String> = shown
                    .iter()
                    .map(|(_, (_, d))| format!("\"{}\".to_string()", d))
                    .collect();
                let flags: Vec<String> = shown
                    .iter()
                    .map(|(v, _)| v.visibility.is_advanced().to_string())
                    .collect();
                let flags_expr = format!("vec![{}]", flags.join(", "));
                let match_arms: String = enum_info
                    .variants
                    .iter()
                    .map(|v| {
                        let label = v
                            .display_name
                            .as_deref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| pascal_to_title_case(&v.name));
                        // Data variants (e.g. Outliers(f32) or a rich Scale { factor: f32 })
                        // need a wildcard inner pattern.
                        let pattern = if v.is_rich() {
                            format!("{settings_name}::{} {{ .. }}", v.name)
                        } else if v.data_type.is_some() {
                            format!("{settings_name}::{}(_)", v.name)
                        } else {
                            format!("{settings_name}::{}", v.name)
                        };
                        format!("{pattern} => \"{label}\".to_string()")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let value_expr = format!("match {access} {{ {match_arms} }}");
                return Some((
                    "ParamType::Dropdown",
                    value_expr,
                    format!("vec![{}]", options.join(", ")),
                    flags_expr,
                    0.0_f32,
                    0.0_f32,
                ));
            }
        }
    };

    Some((param_type, value_expr, options_expr, no_flags(), min, max))
}

/// Builds the additional ParameterDefs contributed by an enum field's *currently active*
/// variant — i.e. the part of "conditional fields" that actually varies the field list, not
/// just the value of a fixed one. Returns a single `match &{access} { ... }` expression of type
/// `Vec<ParameterDef>`, one arm per variant, so switching the discriminant naturally switches
/// which sibling fields exist. Handles both a rich (named-field) variant, e.g.
/// `Scale { factor: f32 }`, and a plain tuple variant with one unnamed field, e.g.
/// `Outliers(f32)` / `MultiFor(Vec<ObjectClass>)`.
fn enum_variant_param_defs(
    enum_info: &EnumInfo,
    access: &str,
    routing_prefix: &str,
    enums: &[EnumInfo],
) -> String {
    let settings_name = enum_info.settings_name();
    let arms: Vec<String> = enum_info
        .variants
        .iter()
        .map(|v| {
            if v.is_rich() {
                let field_names: Vec<&str> =
                    v.named_fields.iter().map(|f| f.name.as_str()).collect();
                let pattern = format!(
                    "{settings_name}::{} {{ {} }}",
                    v.name,
                    field_names.join(", ")
                );
                // One `Vec<ParameterDef>`-typed expression per visible field, concatenated
                // below - mirrors `field_to_param_def`'s own two-expression treatment of a
                // rich-enum-typed field (dropdown + a recursive match over its active
                // variant's own sibling fields). Without recursing here, a field whose type
                // is itself a variant-payload-carrying enum (e.g. `OtsuClasses`, nested
                // inside `ThresholdMethod::Otsu`) would only ever expose its own discriminant
                // dropdown - switching *that* dropdown's variant (e.g. `Two` -> `Three`)
                // would never surface `Three`'s own `middle_class` field.
                let field_exprs: Vec<String> = v
                    .named_fields
                    .iter()
                    .filter(|f| !f.meta.visibility.is_hidden())
                    .flat_map(|f| {
                        let routing_name = format!("{routing_prefix}.{}", f.name);
                        let display_label = f
                            .meta
                            .display_name
                            .as_deref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| snake_to_title_case(&f.name));
                        let description = escape_doc_comments(&f.doc_comments);
                        if let Some(nested_enum) = enums.iter().find(|e| e.enum_name == f.ty)
                            && nested_enum.has_variant_payload()
                        {
                            let dropdown = leaf_param_def_literal(
                                &f.ty,
                                &f.meta,
                                &f.name,
                                &routing_name,
                                &display_label,
                                &description,
                                enums,
                                Some(&field_default_expr(f, enums, &[])),
                            )
                            .expect("enum dropdown literal is always Some");
                            let nested_fields =
                                enum_variant_param_defs(nested_enum, &f.name, &routing_name, enums);
                            return vec![format!("vec![{dropdown}]"), nested_fields];
                        }
                        leaf_param_def_literal(
                            &f.ty,
                            &f.meta,
                            &f.name,
                            &routing_name,
                            &display_label,
                            &description,
                            enums,
                            Some(&field_default_expr(f, enums, &[])),
                        )
                        .map(|lit| vec![format!("vec![{lit}]")])
                        .unwrap_or_default()
                    })
                    .collect();
                return format!("{pattern} => {}", concat_param_vecs(&field_exprs));
            }
            if let Some(data_ty) = &v.data_type {
                let pattern = format!("{settings_name}::{}(__inner)", v.name);
                let routing_name = format!("{routing_prefix}.0");
                let display_label = v
                    .display_name
                    .as_deref()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| pascal_to_title_case(&v.name));
                let description = escape_doc_comments(&v.doc_comments);
                let literal = tuple_variant_param_def_literal(
                    data_ty,
                    "__inner",
                    &routing_name,
                    &display_label,
                    &description,
                    enums,
                );
                let field_literals = literal.into_iter().collect::<Vec<_>>().join(", ");
                return format!("{pattern} => vec![{field_literals}]");
            }
            format!("{settings_name}::{} => vec![]", v.name)
        })
        .collect();
    format!("match &{access} {{ {} }}", arms.join(", "))
}

/// Builds the single `ParameterDef` literal for a tuple variant's lone, unnamed
/// payload field (e.g. `Outliers(f32)`'s `f32`, or `MultiFor(Vec<ObjectClass>)`'s
/// `Vec<ObjectClass>`) - the tuple-variant counterpart to a rich variant's named
/// fields, which have no field name to route a display label/metadata through, so
/// this always uses the variant's own display name/doc comment and default metadata.
fn tuple_variant_param_def_literal(
    ty: &str,
    access: &str,
    routing_name: &str,
    display_label: &str,
    description: &str,
    enums: &[EnumInfo],
) -> Option<String> {
    let ty = class_base_type(ty);
    let ty = ty.as_str();
    // A tuple variant's payload has no settings field (and so no default value or
    // visibility) of its own.
    let default_expr = "String::new()";
    let advanced = false;
    // Vec<ObjectClass> / Vec<SegmentationClass> → multi-select class picker, mirroring
    // the struct-field handling in `field_to_param_def` (a tuple variant's payload has
    // no field name to flatten a nested user struct through, so only these two
    // special-cased Vec forms and `leaf_param_def_literal`'s leaf types are supported).
    if ty == "Vec<ObjectClass>" {
        let value_expr = format!(
            "{access}.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(\",\")"
        );
        let flags_expr = format!(
            "(0u32..33u32).map(|__idx| if {access}.iter().any(|c| c.to_u32() == Some(__idx)) {{ \"1\".to_string() }} else {{ \"0\".to_string() }}).collect::<Vec<_>>()"
        );
        return Some(format!(
            "ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: {value_expr}, param_type: ParamType::MultiObjClass, options: {flags_expr}, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: {default_expr}, advanced: {advanced}, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }}"
        ));
    }
    if ty == "Vec<SegmentationClass>" {
        let value_expr = format!(
            "{access}.iter().map(|c| c.as_u32().to_string()).collect::<Vec<_>>().join(\",\")"
        );
        let flags_expr = format!(
            "(0u32..33u32).map(|__idx| if {access}.iter().any(|c| c.as_u32() == __idx) {{ \"1\".to_string() }} else {{ \"0\".to_string() }}).collect::<Vec<_>>()"
        );
        return Some(format!(
            "ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: {value_expr}, param_type: ParamType::MultiSegClass, options: {flags_expr}, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: {default_expr}, advanced: {advanced}, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }}"
        ));
    }
    let meta = FieldMetadata::default();
    leaf_param_def_literal(
        ty,
        &meta,
        access,
        routing_name,
        display_label,
        description,
        enums,
        None,
    )
}

/// Returns a list of `Vec<ParameterDef>`-typed expressions contributing this field's
/// parameter(s); the caller (one field list per command, or per group item) joins them with
/// [`concat_param_vecs`]. A rich-enum field contributes two expressions: the discriminant
/// dropdown, and a `match` over the active variant for its sibling fields — which is what makes
/// the visible field set actually change when the user switches the dropdown, rather than just
/// changing a label's value.
fn field_to_param_def(
    field: &FieldInfo,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    var: &str,
    name_prefix: &str,
) -> Vec<String> {
    let parts = field_param_defs(field, enums, commands, var, name_prefix);
    // Everything the field contributes (a rich enum's variant fields, a
    // flattened struct's fields) goes in its section.
    match &field.meta.section {
        Some(section) if !parts.is_empty() => vec![format!(
            "ParameterDef::in_section({}, {section:?})",
            concat_param_vecs(&parts)
        )],
        _ => parts,
    }
}

/// [`field_to_param_def`] without the field's section.
fn field_param_defs(
    field: &FieldInfo,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    var: &str,
    name_prefix: &str,
) -> Vec<String> {
    let ty = &class_base_type(&field.ty);
    let name = &field.name;
    let meta = &field.meta;

    if meta.visibility.is_hidden() {
        return vec![];
    }

    let routing_name = format!("{}{}", name_prefix, name);
    let display_label = meta
        .display_name
        .as_deref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| snake_to_title_case(name));
    let description = escape_doc_comments(&field.doc_comments);
    let access = format!("{var}.{name}");

    let advanced = meta.visibility.is_advanced();

    // Vec<UserStruct> → Group param
    if ty.starts_with("Vec<") && ty.ends_with('>') {
        let inner_ty = &ty[4..ty.len() - 1];
        // The class list's default, rendered like its value (an empty `vec![]`
        // needs its element type spelled out to compile on its own).
        let default_list = match field_default_expr(field, enums, commands) {
            expr if expr == "vec![]" => format!("Vec::<{inner_ty}>::new()"),
            expr => expr,
        };
        if let Some(inner_cmd) = commands.iter().find(|c| c.struct_name == inner_ty) {
            let inner_parts: Vec<String> = inner_cmd
                .fields
                .iter()
                .flat_map(|inner_field| {
                    field_to_param_def(inner_field, enums, commands, "__item", "")
                })
                .collect();
            let inner_expr = concat_param_vecs(&inner_parts);
            return vec![format!(
                "vec![ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: {access}.iter().map(|__item| {inner_expr}).collect(), default_value: String::new(), advanced: {advanced}, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }}]"
            )];
        }
        // Vec<ObjectClass> / Vec<SegmentationClass> → multi-select class picker.
        // options holds 33 flag strings ("1"/"0") for classes 0–32; the Slint
        // popup reads options[i] instead of doing a string.contains() check.
        if inner_ty == "ObjectClass" {
            let value_expr = format!(
                "{access}.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(\",\")"
            );
            let default_expr = value_expr.replace(&access, &format!("({default_list})"));
            let flags_expr = format!(
                "(0u32..33u32).map(|__idx| if {access}.iter().any(|c| c.to_u32() == Some(__idx)) {{ \"1\".to_string() }} else {{ \"0\".to_string() }}).collect::<Vec<_>>()"
            );
            return vec![format!(
                "vec![ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: {value_expr}, param_type: ParamType::MultiObjClass, options: {flags_expr}, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: {default_expr}, advanced: {advanced}, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }}]"
            )];
        }
        if inner_ty == "SegmentationClass" {
            let value_expr = format!(
                "{access}.iter().map(|c| c.as_u32().to_string()).collect::<Vec<_>>().join(\",\")"
            );
            let default_expr = value_expr.replace(&access, &format!("({default_list})"));
            let flags_expr = format!(
                "(0u32..33u32).map(|__idx| if {access}.iter().any(|c| c.as_u32() == __idx) {{ \"1\".to_string() }} else {{ \"0\".to_string() }}).collect::<Vec<_>>()"
            );
            return vec![format!(
                "vec![ParameterDef {{ name: \"{routing_name}\".to_string(), display_name: \"{display_label}\".to_string(), description: \"{description}\".to_string(), value: {value_expr}, param_type: ParamType::MultiSegClass, options: {flags_expr}, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: {default_expr}, advanced: {advanced}, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }}]"
            )];
        }

        return vec![]; // Vec<primitive> or Vec<unknown> - skip
    }

    // Other non-leaf types - skip
    if ty.starts_with("Option<") || ty.starts_with("HashMap<") || ty.starts_with('[') {
        return vec![];
    }

    // Plain nested UserStruct → flatten its fields inline
    if let Some(nested_cmd) = commands.iter().find(|c| c.struct_name == *ty) {
        let new_prefix = format!("{}{}.", name_prefix, name);
        return nested_cmd
            .fields
            .iter()
            .flat_map(|inner_field| {
                field_to_param_def(inner_field, enums, commands, &access, &new_prefix)
            })
            .collect();
    }

    // Enum with a data-carrying variant (e.g. a rich `Scale { factor: f32 }`, or a
    // plain tuple `Outliers(f32)` / `MultiFor(Vec<ObjectClass>)`) → discriminant
    // dropdown, PLUS a second expression that switches in the active variant's own
    // field(s). This is what makes the *set* of visible parameters change with the
    // dropdown, not just one field's value.
    if let Some(enum_info) = enums.iter().find(|e| e.enum_name.as_str() == ty.as_str())
        && enum_info.has_variant_payload()
    {
        let dropdown = leaf_param_def_literal(
            ty,
            meta,
            &access,
            &routing_name,
            &display_label,
            &description,
            enums,
            Some(&field_default_expr(field, enums, commands)),
        )
        .expect("enum dropdown literal is always Some");
        let dropdown = if meta.read_only {
            as_label(&dropdown)
        } else {
            dropdown
        };
        let variant_fields = enum_variant_param_defs(enum_info, &access, &routing_name, enums);
        return vec![format!("vec![{dropdown}]"), variant_fields];
    }

    match leaf_param_def_literal(
        ty,
        meta,
        &access,
        &routing_name,
        &display_label,
        &description,
        enums,
        Some(&field_default_expr(field, enums, commands)),
    ) {
        Some(literal) if meta.read_only => vec![format!("vec![{}]", as_label(&literal))],
        Some(literal) => vec![format!("vec![{literal}]")],
        None => vec![],
    }
}

/// A `ParameterDef` literal shown as a read-only label instead of its
/// control (`#[cmdsmeta(read_only)]`).
fn as_label(literal: &str) -> String {
    let start = literal
        .find("param_type: ")
        .expect("a ParameterDef literal names its param_type");
    let end = start
        + literal[start..]
            .find(',')
            .expect("param_type is followed by more fields");
    format!(
        "{}param_type: ParamType::Label{}",
        &literal[..start],
        &literal[end..]
    )
}

/// Returns (label, format_spec, value_expr) triples for fields with
/// `summary = true`. `format_spec` is the part after `:` inside the `{}`
/// placeholder (e.g. `.3`), empty for plain `{}`.
fn collect_summary_exprs(
    field: &FieldInfo,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    var: &str,
    name_prefix: &str,
) -> Vec<(String, &'static str, String)> {
    let ty = &field.ty;
    let name = &field.name;
    let meta = &field.meta;

    if meta.visibility.is_hidden() {
        return vec![];
    }

    if ty.starts_with("Vec<")
        || ty.starts_with("Option<")
        || ty.starts_with("HashMap<")
        || ty.starts_with('[')
    {
        return vec![];
    }
    if let Some(nested_cmd) = commands.iter().find(|c| c.struct_name == *ty) {
        let nested_var = format!("{}.{}", var, name);
        let new_prefix = format!("{}{}", name_prefix, name);
        return nested_cmd
            .fields
            .iter()
            .flat_map(|f| {
                collect_summary_exprs(f, enums, commands, &nested_var, &format!("{}.", new_prefix))
            })
            .collect();
    }
    if !meta.summary {
        return vec![];
    }
    let label = meta
        .display_name
        .as_deref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| snake_to_title_case(name));
    let (spec, expr) = match ty.as_str() {
        "f32" | "f64" | "usize" | "u32" | "u64" | "i32" | "i64" => (".3", format!("{var}.{name}")),
        "bool" | "String" => ("", format!("{var}.{name}")),
        _ => {
            if let Some(enum_info) = enums.iter().find(|e| e.enum_name == *ty) {
                let settings_name = enum_info.settings_name();
                let match_arms: String = enum_info
                    .variants
                    .iter()
                    .map(|v| {
                        let label = v
                            .display_name
                            .as_deref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| pascal_to_title_case(&v.name));
                        // Rich (named-field) variants only ever show the variant's own name
                        // here — the per-field values would need their own summary slots,
                        // which collect_summary_exprs doesn't support yet.
                        let pattern = if v.is_rich() {
                            format!("{settings_name}::{} {{ .. }}", v.name)
                        } else if v.data_type.is_some() {
                            format!("{settings_name}::{}(_)", v.name)
                        } else {
                            format!("{settings_name}::{}", v.name)
                        };
                        format!("{pattern} => \"{label}\".to_string()")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                ("", format!("match {var}.{name} {{ {match_arms} }}"))
            } else {
                return vec![];
            }
        }
    };
    vec![(label, spec, expr)]
}

/// Statements pushing every project object class held by `expr` (of type
/// `ty`) onto a `classes: Vec<ObjectClass>` - for
/// `PipelineCommand::object_classes()`. Walks into group structs, lists,
/// options and enum variant payloads, so a class field anywhere in a command
/// is found without listing it by hand. The model-class aliases
/// (`ModelClass`, `ModelSegmentationClass`) don't match and are skipped -
/// they hold a trained model's own class IDs. `is_ref` says whether `expr` is a
/// reference (a loop item or pattern binding) rather than a field place.
/// `depth` keeps loop/binding names of nested levels apart.
fn class_collect_stmts(
    ty: &str,
    expr: &str,
    is_ref: bool,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    depth: usize,
) -> Vec<String> {
    let value = if is_ref {
        format!("*{expr}")
    } else {
        expr.to_string()
    };
    match ty {
        "ObjectClass" => return vec![format!("classes.push({value});")],
        "SegmentationClass" => {
            return vec![format!(
                "classes.push(ObjectClass::from_segmentation_class({value}));"
            )];
        }
        _ => {}
    }
    // Lists and options of classes: `iter()` works on both.
    let list_inner = ty
        .strip_prefix("Vec<")
        .or_else(|| ty.strip_prefix("Option<"))
        .and_then(|t| t.strip_suffix('>'));
    match list_inner {
        Some("ObjectClass") => return vec![format!("classes.extend({expr}.iter().copied());")],
        Some("SegmentationClass") => {
            return vec![format!(
                "classes.extend({expr}.iter().copied().map(ObjectClass::from_segmentation_class));"
            )];
        }
        Some(inner) => {
            let item = format!("item{depth}");
            let body = class_collect_stmts(inner, &item, true, enums, commands, depth + 1);
            if body.is_empty() {
                return vec![];
            }
            return vec![format!(
                "for {item} in {expr}.iter() {{ {} }}",
                body.join(" ")
            )];
        }
        None => {}
    }
    if let Some(nested) = commands.iter().find(|c| c.struct_name == ty) {
        return nested
            .fields
            .iter()
            .flat_map(|f| {
                field_class_collect_stmts(
                    f,
                    &format!("{expr}.{}", f.name),
                    false,
                    enums,
                    commands,
                    depth,
                )
            })
            .collect();
    }
    if let Some(enum_info) = enums.iter().find(|e| e.enum_name == ty) {
        let settings_name = enum_info.settings_name();
        // (pattern, body) per variant holding classes.
        let arms: Vec<(String, String)> = enum_info
            .variants
            .iter()
            .filter_map(|v| {
                if v.is_rich() {
                    let mut bindings = Vec::new();
                    let mut body = Vec::new();
                    for f in &v.named_fields {
                        let binding = format!("{}{depth}", f.name);
                        let stmts = field_class_collect_stmts(
                            f,
                            &binding,
                            true,
                            enums,
                            commands,
                            depth + 1,
                        );
                        if !stmts.is_empty() {
                            bindings.push(format!("{}: {binding}", f.name));
                            body.extend(stmts);
                        }
                    }
                    (!body.is_empty()).then(|| {
                        (
                            format!(
                                "{settings_name}::{} {{ {}, .. }}",
                                v.name,
                                bindings.join(", ")
                            ),
                            body.join(" "),
                        )
                    })
                } else if let Some(data_ty) = &v.data_type {
                    let binding = format!("payload{depth}");
                    let body =
                        class_collect_stmts(data_ty, &binding, true, enums, commands, depth + 1);
                    (!body.is_empty()).then(|| {
                        (
                            format!("{settings_name}::{}({binding})", v.name),
                            body.join(" "),
                        )
                    })
                } else {
                    None
                }
            })
            .collect();
        if arms.is_empty() {
            return vec![];
        }
        // One arm of a multi-variant enum: `if let` (clippy's `single_match`).
        if let [(pattern, body)] = arms.as_slice()
            && enum_info.variants.len() > 1
        {
            return vec![format!("if let {pattern} = &{expr} {{ {body} }}")];
        }
        let arms: Vec<String> = arms
            .iter()
            .map(|(pattern, body)| format!("{pattern} => {{ {body} }}"))
            .collect();
        return vec![format!(
            "#[allow(unreachable_patterns)] match &{expr} {{ {}, _ => {{}} }}",
            arms.join(", ")
        )];
    }
    vec![]
}

/// [`class_collect_stmts`] for one field.
fn field_class_collect_stmts(
    field: &FieldInfo,
    expr: &str,
    is_ref: bool,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    depth: usize,
) -> Vec<String> {
    class_collect_stmts(&field.ty, expr, is_ref, enums, commands, depth)
}

fn field_to_apply_change(
    field: &FieldInfo,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
    var: &str,
    name_prefix: &str,
) -> Vec<String> {
    let ty = &class_base_type(&field.ty);
    let name = &field.name;
    let display_name = format!("{}{}", name_prefix, name);

    if field.meta.visibility.is_hidden() {
        return vec![];
    }

    // Vec<ObjectClass> / Vec<SegmentationClass> → toggle or full-replace via comma-separated list
    if let Some(inner) = ty.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')) {
        if inner == "ObjectClass" {
            let branch = format!(
                "if param_name == \"{display_name}\" {{ \
                    if let Some(id) = value.strip_prefix(\"toggle:\").and_then(ObjectClass::from_text) {{ \
                        if {var}.{name}.contains(&id) {{ \
                            {var}.{name}.retain(|c| *c != id); \
                        }} else {{ \
                            {var}.{name}.push(id); \
                        }} \
                    }} else {{ \
                        {var}.{name} = value.split(',').filter(|x| !x.trim().is_empty()).filter_map(ObjectClass::from_text).filter(|c| *c != ObjectClass::Unset).collect(); \
                    }} \
                }}"
            );
            return vec![branch];
        }
        if inner == "SegmentationClass" {
            let branch = format!(
                "if param_name == \"{display_name}\" {{ \
                    if let Some(id) = value.strip_prefix(\"toggle:\").and_then(|x| x.trim().parse::<u32>().ok()) {{ \
                        if {var}.{name}.iter().any(|c| c.as_u32() == id) {{ \
                            {var}.{name}.retain(|c| c.as_u32() != id); \
                        }} else {{ \
                            {var}.{name}.push(SegmentationClass(id)); \
                        }} \
                    }} else {{ \
                        {var}.{name} = value.split(',').filter(|x| !x.is_empty()).filter_map(|x| x.trim().parse::<u32>().ok()).map(SegmentationClass).collect(); \
                    }} \
                }}"
            );
            return vec![branch];
        }
    }

    // Vec<UserStruct> → compound key "{field}.{idx}.{nested_field}" for item-level edits
    if let Some(inner) = ty.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')) {
        if let Some(inner_cmd) = commands.iter().find(|c| c.struct_name == inner) {
            let nested_raw: Vec<String> = inner_cmd
                .fields
                .iter()
                .flat_map(|f| field_to_apply_change(f, enums, commands, "item", ""))
                .collect();
            if !nested_raw.is_empty() {
                // Rename the Rust variable from "param_name" to "nested_name" inside the nested branches
                let nested_branches: Vec<String> = nested_raw
                    .into_iter()
                    .map(|b| {
                        b.replace("param_name ==", "nested_name ==")
                            .replace("param_name.starts_with", "nested_name.starts_with")
                            .replace("param_name.strip_prefix", "nested_name.strip_prefix")
                    })
                    .collect();
                let prefix = format!("{display_name}.");
                let cond = format!(
                    "let Some(rest) = param_name.strip_prefix(\"{prefix}\") \
                     && let Some((_i, nested_name)) = rest.split_once('.') \
                     && let Ok(_idx) = _i.parse::<usize>() \
                     && let Some(item) = {var}.{name}.get_mut(_idx)",
                );
                return vec![if_collapsed(&cond, &nested_branches.join("\n"))];
            }
        }
        return vec![];
    }

    // Option, HashMap, arrays → skip
    if ty.starts_with("Option<") || ty.starts_with("HashMap<") || ty.starts_with('[') {
        return vec![];
    }

    // Plain nested UserStruct → recurse with dotted path
    if let Some(nested_cmd) = commands.iter().find(|c| c.struct_name == *ty) {
        let nested_var = format!("{}.{}", var, name);
        let new_prefix = format!("{}{}.", name_prefix, name);
        let mut results = Vec::new();
        for inner_field in &nested_cmd.fields {
            results.extend(field_to_apply_change(
                inner_field,
                enums,
                commands,
                &nested_var,
                &new_prefix,
            ));
        }
        return results;
    }

    // Enum with a data-carrying variant → setting the field itself picks a variant
    // (constructed with its own field/payload defaults); setting "{field}.{inner}"
    // mutates the active variant's field(s) without disturbing which one is active.
    if let Some(enum_info) = enums.iter().find(|e| e.enum_name.as_str() == ty.as_str())
        && enum_info.has_variant_payload()
    {
        let access = format!("{var}.{name}");
        return vec![enum_variant_apply_change(
            enum_info,
            &access,
            &display_name,
            enums,
            commands,
        )];
    }

    let access = format!("{var}.{name}");
    match leaf_apply_change_branch(ty, &access, &display_name, enums) {
        Some(branch) => vec![branch],
        None => vec![],
    }
}

/// Builds the `if param_name == "{condition}" { ... }` body for a single leaf field, given
/// the Rust expression to assign into (`assign`, e.g. `"_s.kernel_size"` for a struct field, or
/// `"*field1"` for a field bound out of a rich enum variant via `ref mut`). Shared between a
/// command struct's top-level fields and a rich enum variant's own fields.
fn leaf_apply_change_branch(
    ty: &str,
    assign: &str,
    condition: &str,
    enums: &[EnumInfo],
) -> Option<String> {
    let ty = class_base_type(ty);
    let ty = ty.as_str();
    let body = match ty {
        "f32" => format!("if let Ok(v) = value.parse::<f32>() {{ {assign} = v; }}"),
        "f64" => format!("if let Ok(v) = value.parse::<f64>() {{ {assign} = v; }}"),
        "usize" => format!("if let Ok(v) = value.parse::<usize>() {{ {assign} = v; }}"),
        "u32" => format!("if let Ok(v) = value.parse::<u32>() {{ {assign} = v; }}"),
        "u64" => format!("if let Ok(v) = value.parse::<u64>() {{ {assign} = v; }}"),
        "i32" => format!("if let Ok(v) = value.parse::<i32>() {{ {assign} = v; }}"),
        "i64" => format!("if let Ok(v) = value.parse::<i64>() {{ {assign} = v; }}"),
        "bool" => format!("{assign} = value == \"true\";"),
        "String" => format!("{assign} = value.to_string();"),
        "PathBuf" => format!("{assign} = std::path::PathBuf::from(value);"),
        "ObjectClass" => {
            format!("if let Some(v) = ObjectClass::from_text(value) {{ {assign} = v; }}")
        }
        "SegmentationClass" => {
            format!("if let Ok(v) = value.parse::<u32>() {{ {assign} = SegmentationClass(v); }}")
        }
        "ImageAddress" => {
            format!("if let Some(v) = ImageAddress::from_param_value(value) {{ {assign} = v; }}")
        }
        "ImageChannelIdx" => {
            format!("if let Ok(v) = value.parse::<u32>() {{ {assign} = ImageChannelIdx(v); }}")
        }
        "MemoryId" => format!(
            "if let Some(ImageAddress::Memory(v)) = ImageAddress::from_param_value(value) {{ {assign} = v; }}"
        ),
        "PixelUnits" => format!(
            "{assign} = match value {{ \"bit\" => PixelUnits::Bit, \"%\" => PixelUnits::Percent, _ => PixelUnits::Relative }};"
        ),
        "SizeUnits" => format!(
            "{assign} = match value {{ \"nm\" => SizeUnits::NanoMeter, \"µm\" | \"um\" => SizeUnits::MicroMeter, _ => SizeUnits::Pixels }};"
        ),
        "SizeUnitsRel" => format!(
            "{assign} = match value {{ \"nm\" => SizeUnitsRel::NanoMeter, \"µm\" | \"um\" => SizeUnitsRel::MicroMeter, \"%\" => SizeUnitsRel::Percent, _ => SizeUnitsRel::Pixels }};"
        ),
        _ => {
            {
                let enum_info = enums.iter().find(|e| e.enum_name.as_str() == ty)?;
                let settings_name = enum_info.settings_name();
                // Only plain unit variants can be picked by label here; data-carrying
                // variants (tuple or rich) need their own fields supplied, which a flat
                // `param_name == condition` set can't do — see `enum_variant_apply_change`,
                // which `field_to_apply_change` routes to instead whenever the enum has any
                // data-carrying variant, so this branch never actually sees one in practice.
                let arms: String = enum_info
                    .variants
                    .iter()
                    .filter(|v| v.data_type.is_none() && !v.is_rich())
                    .map(|v| {
                        let label = v
                            .display_name
                            .as_deref()
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| pascal_to_title_case(&v.name));
                        format!("\"{}\" => {}::{}, ", label, settings_name, v.name)
                    })
                    .collect();
                // `assign` is sometimes a bare place (`item.method`) and
                // sometimes a deref (`*classes`, for a field nested inside a
                // rich enum variant - see `enum_variant_apply_change`'s
                // `nested_branches`). Method-call precedence binds tighter
                // than prefix `*`, so an unparenthesized `*classes.clone()`
                // would parse as `*(classes.clone())` - deref-ing the already
                // *owned* clone, not cloning the dereferenced place. Wrapping
                // `assign` keeps both cases correct.
                format!("{assign} = match value {{ {arms}_ => ({assign}).clone() }};")
            }
        }
    };
    Some(if_collapsed(
        &format!("param_name == \"{condition}\""),
        &body,
    ))
}

/// `if {cond} {{ {body} }}`, with a `body` that is itself one `if` without
/// `else` merged into the condition as a let-chain
/// (`if {cond} && {inner_cond} {{ {inner_body} }}`), which does exactly the
/// same but keeps the generated code free of clippy's `collapsible_if`.
fn if_collapsed(cond: &str, body: &str) -> String {
    match split_single_if(body) {
        Some((inner_cond, inner_body)) => {
            format!("if {cond} && {inner_cond} {{ {inner_body} }}")
        }
        None => format!("if {cond} {{ {body} }}"),
    }
}

/// Splits generated code that is exactly one `if COND { BODY }` statement
/// (no `else`, nothing before or after, no `||` in `COND`) into
/// `(COND, BODY)`. Anything else gives `None`. String and char literals are
/// skipped so their content never counts as code.
fn split_single_if(code: &str) -> Option<(&str, &str)> {
    let code = code.trim();
    let rest = code.strip_prefix("if ")?;
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    let mut last_open = None;
    let mut last_close = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'\'' if i + 2 < bytes.len() && bytes[i + 2] == b'\'' => i += 2,
            b'{' => {
                if depth == 0 {
                    last_open = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    last_close = Some(i);
                }
            }
            b';' if depth == 0 => return None,
            b'|' if depth == 0 && bytes.get(i + 1) == Some(&b'|') => return None,
            _ if depth == 0 => {
                let word_start =
                    i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
                let tail = &rest[i..];
                if word_start && (tail.starts_with("if ") || tail.starts_with("else")) {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let (open, close) = (last_open?, last_close?);
    if depth != 0 || close + 1 != rest.len() || open > close {
        return None;
    }
    Some((rest[..open].trim(), rest[open + 1..close].trim()))
}

/// Builds the apply_param_change branches for a rich enum field: one to switch the active
/// variant (constructing it with its own `#[cmdsmeta(default = ...)]` field values), and one
/// per variant to mutate a single inner field — keyed by `"{field}.{inner_field}"` — without
/// disturbing which variant is active.
fn enum_variant_apply_change(
    enum_info: &EnumInfo,
    access: &str,
    display_name: &str,
    enums: &[EnumInfo],
    commands: &[CommandInfo],
) -> String {
    let settings_name = enum_info.settings_name();

    let switch_arms: String = enum_info
        .variants
        .iter()
        .map(|v| {
            let label = v
                .display_name
                .as_deref()
                .map(|s| s.to_string())
                .unwrap_or_else(|| pascal_to_title_case(&v.name));
            let construct = if v.is_rich() {
                let fields: String = v
                    .named_fields
                    .iter()
                    .map(|f| format!("{}: {}, ", f.name, field_default_expr(f, enums, commands)))
                    .collect();
                format!("{settings_name}::{} {{ {fields} }}", v.name)
            } else if let Some(data_ty) = &v.data_type {
                // Construct the tuple variant's own payload from its type's default
                // (e.g. `vec![]` for `Vec<ObjectClass>`), the same way a rich variant's
                // fields are defaulted - so switching the dropdown actually switches the
                // active variant instead of silently keeping the previous one (which,
                // being a *different* variant, would otherwise never match this arm and
                // the switch would appear to do nothing).
                let synthetic = FieldInfo {
                    name: "0".to_string(),
                    ty: data_ty.clone(),
                    doc_comments: vec![],
                    meta: FieldMetadata::default(),
                };
                format!(
                    "{settings_name}::{}({})",
                    v.name,
                    field_default_expr(&synthetic, enums, commands)
                )
            } else {
                format!("{settings_name}::{}", v.name)
            };
            format!("\"{label}\" => {construct}, ")
        })
        .collect();
    // See the matching comment in `leaf_apply_change_branch`: `access` can be
    // a deref (`*field`) when this is reached for a field nested inside
    // another rich enum variant, so `.clone()` must apply to the
    // parenthesized place, not to `access` textually as written.
    let switch_branch = format!(
        "if param_name == \"{display_name}\" {{ {access} = match value {{ {switch_arms}_ => ({access}).clone() }}; }}"
    );

    let mut nested_branches = String::new();
    for v in &enum_info.variants {
        if v.is_rich() {
            let bindings: String = v
                .named_fields
                .iter()
                .map(|f| format!("ref mut {}, ", f.name))
                .collect();
            let inner: Vec<String> = v
                .named_fields
                .iter()
                .filter(|f| !f.meta.visibility.is_hidden())
                .filter_map(|f| {
                    let condition = format!("{display_name}.{}", f.name);
                    let assign = format!("*{}", f.name);
                    // A field whose own type is itself a variant-payload-carrying enum
                    // (e.g. `OtsuClasses`, nested inside `ThresholdMethod::Otsu`) needs the
                    // same recursive treatment `field_to_apply_change` gives a top-level
                    // field of that shape: a switch branch for the field itself, PLUS
                    // nested branches for its own active variant's sibling fields.
                    // `leaf_apply_change_branch`'s fallback only supports picking a plain
                    // unit variant by label - it would silently no-op switching `classes`
                    // to `Three`, and could never reach `Three`'s own `middle_class` field.
                    if let Some(nested_enum) = enums.iter().find(|e| e.enum_name == f.ty)
                        && nested_enum.has_variant_payload()
                    {
                        return Some(enum_variant_apply_change(
                            nested_enum,
                            &assign,
                            &condition,
                            enums,
                            commands,
                        ));
                    }
                    leaf_apply_change_branch(&f.ty, &assign, &condition, enums)
                })
                .collect();
            if inner.is_empty() {
                continue;
            }
            nested_branches.push_str(&if_collapsed(
                &format!(
                    "let {settings_name}::{} {{ {bindings} }} = {access}",
                    v.name
                ),
                &inner.join("\n"),
            ));
            nested_branches.push('\n');
            continue;
        }
        if let Some(data_ty) = &v.data_type {
            let condition = format!("{display_name}.0");
            if let Some(branch) =
                tuple_variant_apply_change_branch(data_ty, "__inner", &condition, enums)
            {
                nested_branches.push_str(&if_collapsed(
                    &format!(
                        "let {settings_name}::{}(ref mut __inner) = {access}",
                        v.name
                    ),
                    &branch,
                ));
                nested_branches.push('\n');
            }
        }
    }

    format!("{switch_branch}\n{nested_branches}")
}

/// Builds the single `apply_param_change` branch for a tuple variant's lone
/// payload, bound as `ref mut __inner` inside the variant's own `if let` match
/// arm (see [`enum_variant_apply_change`]). Mirrors the `Vec<ObjectClass>`/
/// `Vec<SegmentationClass>` toggle-or-replace handling in `field_to_apply_change`,
/// since a tuple variant's payload skips that function entirely (it has no field
/// name / struct access path to route through), plus `leaf_apply_change_branch`
/// for any other leaf type (e.g. `Outliers(f32)`'s `f32`).
fn tuple_variant_apply_change_branch(
    ty: &str,
    assign: &str,
    condition: &str,
    enums: &[EnumInfo],
) -> Option<String> {
    let ty = class_base_type(ty);
    let ty = ty.as_str();
    if ty == "Vec<ObjectClass>" {
        return Some(format!(
            "if param_name == \"{condition}\" {{ \
                if let Some(id) = value.strip_prefix(\"toggle:\").and_then(ObjectClass::from_text) {{ \
                    if {assign}.contains(&id) {{ \
                        {assign}.retain(|c| *c != id); \
                    }} else {{ \
                        {assign}.push(id); \
                    }} \
                }} else {{ \
                    *{assign} = value.split(',').filter(|x| !x.trim().is_empty()).filter_map(ObjectClass::from_text).filter(|c| *c != ObjectClass::Unset).collect(); \
                }} \
            }}"
        ));
    }
    if ty == "Vec<SegmentationClass>" {
        return Some(format!(
            "if param_name == \"{condition}\" {{ \
                if let Some(id) = value.strip_prefix(\"toggle:\").and_then(|x| x.trim().parse::<u32>().ok()) {{ \
                    if {assign}.iter().any(|c| c.as_u32() == id) {{ \
                        {assign}.retain(|c| c.as_u32() != id); \
                    }} else {{ \
                        {assign}.push(SegmentationClass(id)); \
                    }} \
                }} else {{ \
                    *{assign} = value.split(',').filter(|x| !x.is_empty()).filter_map(|x| x.trim().parse::<u32>().ok()).map(SegmentationClass).collect(); \
                }} \
            }}"
        ));
    }
    // `leaf_apply_change_branch`'s bodies assign directly into `{assign}` (e.g.
    // `{assign} = v`), so - matching the convention `enum_variant_apply_change` already
    // uses for a rich variant's own `ref mut`-bound scalar fields - the access needs its
    // own deref baked in up front, since `assign` here is a bare `ref mut` binding
    // (`&mut T`), not an already-dereferenced l-value.
    let deref_assign = format!("*{assign}");
    leaf_apply_change_branch(ty, &deref_assign, condition, enums)
}

/// The name shown to the user for a command: the `#[cmdsmeta(display_name = "...")]`
/// override if present and non-empty, otherwise the bare struct name.
fn command_display_name(cmd: &CommandInfo) -> &str {
    cmd.struct_meta
        .display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&cmd.struct_name)
}

/// The enum variants of `cmd`'s categories, the home first, no repeats.
fn command_categories(cmd: &CommandInfo) -> Vec<String> {
    let mut variants: Vec<String> = Vec::new();
    for category in std::iter::once(&cmd.category).chain(&cmd.extra_categories) {
        let variant = category_to_enum_variant(category).to_string();
        if !variants.contains(&variant) {
            variants.push(variant);
        }
    }
    variants
}

fn category_to_enum_variant(category: &str) -> &str {
    match category {
        "Preprocessing" => "Preprocess",
        "Segmentation" => "Segment",
        "InstanceSegmentation" => "InstanceSegmentation",
        "Extract" => "Extract",
        "Measure" => "Measure",
        "Object" => "Object",
        "Dataset" => "Dataset",
        "Utility" => "Utility",
        _ => "Preprocess",
    }
}

/// Default successor categories for a command that does not declare an explicit
/// `#[cmdsmeta(next = "...")]`. Mirrors the linear pipeline order
/// (Preprocess → Segment → InstanceSegmentation → Extract → Object) but lets a
/// stage repeat (e.g. InstanceSegmentation → InstanceSegmentation so Watershed
/// can follow ConnectedComponents).
///
/// Ordering is significant: the **first** entry is the *suggested* next category
/// (the command picker pre-selects its chip), the rest are merely allowed. So the
/// default after an InstanceSegmentation step suggests Extract but still permits
/// another InstanceSegmentation step; ConnectedComponents overrides this to
/// suggest InstanceSegmentation (Watershed) first.
fn default_next_for_category(variant: &str) -> &'static [&'static str] {
    match variant {
        "Preprocess" => &["Segment", "Preprocess"],
        "Segment" => &["InstanceSegmentation"],
        "InstanceSegmentation" => &["Extract", "InstanceSegmentation"],
        "Extract" => &["Object", "Extract"],
        "Object" => &["Object"],
        "Measure" => &["Measure", "Dataset"],
        "Dataset" => &["Dataset"],
        // A utility step fits anywhere: what follows it is what may follow
        // the step before it (see `step_roles`).
        "Utility" => &[
            "Preprocess",
            "Segment",
            "InstanceSegmentation",
            "Extract",
            "Object",
        ],
        _ => &["Segment"],
    }
}

/// `next` (enum variant names) with the categories that may always follow
/// an object step: a measurement and a dataset step need extracted objects
/// (a measurement the final ones), and a dataset step runs after every
/// image anyway, wherever it sits.
fn with_later_steps(mut next: Vec<String>) -> Vec<String> {
    if next.iter().any(|v| v == "Object") {
        for later in ["Measure", "Dataset"] {
            if !next.iter().any(|v| v == later) {
                next.push(later.to_string());
            }
        }
    }
    next
}

/// `variants` as a `&[CommandCategory::A, ...]` literal.
fn category_slice(variants: &[String]) -> String {
    let items: Vec<String> = variants
        .iter()
        .map(|v| format!("CommandCategory::{v}"))
        .collect();
    format!("&[{}]", items.join(", "))
}

fn generate_pipeline_command_enum(commands: &[CommandInfo], enums: &[EnumInfo]) -> String {
    let mut out = String::new();
    const GENERATE_ALL_DEFAULT: bool = false;

    // Only true algorithm structs go into the PipelineCommand enum.
    let algo_commands: Vec<&CommandInfo> = commands.iter().filter(|c| c.kind.is_some()).collect();

    out.push_str(GENERATED_HEADER);
    out.push_str("use crate::settings::pipeline_command_settings::*;\n");
    out.push_str("use crate::settings::parameter_def::{ParamType, ParameterDef};\n");
    out.push_str("use crate::types::classes::{ObjectClass, SegmentationClass};\n");
    out.push_str("#[allow(unused_imports)]\nuse crate::types::classes::{ModelClass, ModelSegmentationClass};\n");
    out.push_str("#[allow(unused_imports)]\nuse crate::core_types::{ImageAddress, ImageChannelIdx, MemoryId, PixelUnits, SizeUnits, SizeUnitsRel};\n");
    // Default values of `PathBuf` settings (`ParameterDef::default_value`).
    out.push_str("#[allow(unused_imports)]\nuse std::path::PathBuf;\n");
    out.push_str("use schemars::JsonSchema;\n");
    out.push_str("use serde::{Deserialize, Serialize};\n\n");

    // --- CommandCategory enum ---
    out.push_str(
        "#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]\n",
    );
    out.push_str("#[serde(rename_all = \"camelCase\")]\n");
    out.push_str("pub enum CommandCategory {\n");
    out.push_str("    Preprocess,\n");
    out.push_str("    Segment,\n");
    out.push_str("    InstanceSegmentation,\n");
    out.push_str("    Extract,\n");
    out.push_str("    Object,\n");
    out.push_str("    /// Measures objects or the image (once its objects are final).\n");
    out.push_str("    Measure,\n");
    out.push_str("    /// Runs once after every image, on the objects of all of them.\n");
    out.push_str("    Dataset,\n");
    out.push_str("    /// Fits anywhere (Script, Save Image, Image Cache): listed whatever\n");
    out.push_str("    /// the picker's chips, it has no role of its own.\n");
    out.push_str("    Utility,\n");
    out.push_str("}\n\n");

    // --- CommandCategory methods (ordering rules) ---
    out.push_str("impl CommandCategory {\n");
    out.push_str("    /// Ordered position in the pipeline (0 = first, higher = later).\n");
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("    pub fn display_order(self) -> u8 {\n");
    out.push_str("        match self {\n");
    out.push_str("            Self::Preprocess           => 0,\n");
    out.push_str("            Self::Segment              => 1,\n");
    out.push_str("            Self::InstanceSegmentation => 2,\n");
    out.push_str("            Self::Extract              => 3,\n");
    out.push_str("            Self::Object               => 4,\n");
    out.push_str("            Self::Measure              => 5,\n");
    out.push_str("            Self::Dataset              => 6,\n");
    out.push_str("            Self::Utility              => 7,\n");
    out.push_str("        }\n    }\n\n");
    out.push_str("    /// Which categories are valid immediately before this one in a pipeline.\n");
    out.push_str("    /// An empty slice means this category can start a pipeline.\n");
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("    pub fn allowed_after(self) -> &'static [CommandCategory] {\n");
    out.push_str("        match self {\n");
    out.push_str("            Self::Preprocess           => &[Self::Preprocess],\n");
    out.push_str("            Self::Segment              => &[Self::Preprocess, Self::Segment],\n");
    out.push_str(
        "            Self::InstanceSegmentation => &[Self::Segment, Self::InstanceSegmentation],\n",
    );
    out.push_str(
        "            Self::Extract              => &[Self::InstanceSegmentation, Self::Extract],\n",
    );
    out.push_str("            Self::Object               => &[Self::Extract, Self::Object],\n");
    out.push_str(
        "            Self::Measure              => &[Self::Extract, Self::Object, Self::Measure],\n",
    );
    out.push_str("            Self::Dataset              => &[Self::Extract, Self::Object, Self::Measure, Self::Dataset],\n");
    out.push_str("            Self::Utility              => &[Self::Preprocess, Self::Segment, Self::InstanceSegmentation, Self::Extract, Self::Object, Self::Measure],\n");
    out.push_str("        }\n    }\n\n");
    out.push_str("    /// The natural next category after this one, used to pre-filter the command picker.\n");
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("    pub fn suggested_next(self) -> CommandCategory {\n");
    out.push_str("        match self {\n");
    out.push_str("            Self::Preprocess           => Self::Segment,\n");
    out.push_str("            Self::Segment              => Self::InstanceSegmentation,\n");
    out.push_str("            Self::InstanceSegmentation => Self::Extract,\n");
    out.push_str("            Self::Extract              => Self::Object,\n");
    out.push_str("            Self::Object               => Self::Object,\n");
    out.push_str("            Self::Measure              => Self::Measure,\n");
    out.push_str("            Self::Dataset              => Self::Dataset,\n");
    out.push_str("            Self::Utility              => Self::Preprocess,\n");
    out.push_str("        }\n    }\n\n");
    // default_next(): what may follow a step running in this category - for
    // a command with several categories, what follows depends on the one it
    // runs in (see `step_roles`).
    out.push_str("    /// The categories that may follow a step of this category (the first\n");
    out.push_str("    /// suggested), unless a command names its own (`allowed_next`).\n");
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("    pub fn default_next(self) -> &'static [CommandCategory] {\n");
    out.push_str("        match self {\n");
    for variant in [
        "Preprocess",
        "Segment",
        "InstanceSegmentation",
        "Extract",
        "Object",
        "Measure",
        "Dataset",
        "Utility",
    ] {
        let next = with_later_steps(
            default_next_for_category(variant)
                .iter()
                .map(|c| c.to_string())
                .collect(),
        );
        out.push_str(&format!(
            "            Self::{variant} => {},\n",
            category_slice(&next)
        ));
    }
    out.push_str("        }\n    }\n");
    out.push_str("}\n\n");

    // --- PipelineCommand enum ---
    out.push_str("#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]\n");
    out.push_str("#[serde(tag = \"type\", rename_all = \"SCREAMING_SNAKE_CASE\")]\n");
    out.push_str("pub enum PipelineCommand {\n");
    check_unique_command_keys(&algo_commands);
    for cmd in &algo_commands {
        let settings_name = format!("{}Settings", cmd.struct_name);
        if cmd.struct_meta.key.is_some() {
            out.push_str(&format!(
                "    #[serde(rename = \"{}\")]\n",
                command_key(cmd).to_ascii_uppercase()
            ));
        }
        out.push_str(&serde_variant_alias_attr(&command_pascal_name(cmd)));
        out.push_str(&format!("    {}({}),\n", cmd.struct_name, settings_name));
    }
    out.push_str("}\n\n");

    // --- CommandMeta + helpers ---

    out.push_str("#[allow(dead_code)]\n");
    out.push_str("pub struct CommandMeta {\n");
    out.push_str("    pub id: i32,\n");
    out.push_str("    pub name: &'static str,\n");
    out.push_str("    pub category: CommandCategory,\n");
    out.push_str("    /// `category` first, then the further stages it works in.\n");
    out.push_str("    pub categories: &'static [CommandCategory],\n");
    out.push_str("    pub summary: &'static str,\n");
    out.push_str("    pub description: &'static str,\n");
    out.push_str("}\n\n");

    out.push_str("#[allow(dead_code)]\n");
    out.push_str("pub fn all_command_meta() -> Vec<CommandMeta> {\n    vec![\n");
    for (i, cmd) in algo_commands.iter().enumerate() {
        let escape = |s: &str| s.trim().replace('\\', "\\\\").replace('"', "\\\"");
        let help = doc_to_help(&cmd.doc_comments);
        // Summary: the first sentence (one line in the picker), description:
        // the rest - a sentence may span lines, a paragraph sentences.
        let split = help
            .iter()
            .position(|s| s.trim().is_empty())
            .unwrap_or(help.len());
        let first = help[..split]
            .iter()
            .map(|s| s.trim())
            .collect::<Vec<_>>()
            .join(" ");
        let (summary, more) = split_first_sentence(&first);
        let description = std::iter::once(more.to_string())
            .filter(|more| !more.is_empty())
            .chain(
                std::iter::once(String::new()).filter(|_| !more.is_empty() && split < help.len()),
            )
            .chain(
                help[split..]
                    .iter()
                    .skip_while(|s| s.trim().is_empty())
                    .cloned(),
            )
            .map(|s| escape(&s))
            .collect::<Vec<_>>()
            .join("\\n");
        let summary = escape(summary);
        let cat = category_to_enum_variant(&cmd.category);
        let categories = category_slice(&command_categories(cmd));
        let display_name = command_display_name(cmd);
        out.push_str(&format!(
            "        CommandMeta {{ id: {i}, name: \"{display_name}\", category: CommandCategory::{cat}, categories: {categories}, summary: \"{summary}\", description: \"{description}\" }},\n",
        ));
    }
    out.push_str("    ]\n}\n\n");

    out.push_str("#[allow(dead_code)]\n");
    out.push_str("pub fn default_command(id: i32) -> Option<PipelineCommand> {\n    match id {\n");
    for (i, cmd) in algo_commands.iter().enumerate() {
        out.push_str(&format!(
            "        {i} => Some(PipelineCommand::{}({}Settings::default())),\n",
            cmd.struct_name, cmd.struct_name
        ));
    }
    out.push_str("        _ => None,\n    }\n}\n\n");

    // --- impl PipelineCommand ---
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("impl PipelineCommand {\n");

    // KEYS / key() / default_for_key(): stable snake_case names, used by scripts.
    out.push_str("    /// Stable snake_case name of every command, as used by scripts; the\n");
    out.push_str("    /// serialized `type` tag is the same name upper-cased.\n");
    out.push_str("    pub const KEYS: &'static [&'static str] = &[\n");
    for cmd in &algo_commands {
        out.push_str(&format!("        \"{}\",\n", command_key(cmd)));
    }
    out.push_str("    ];\n\n");
    out.push_str("    /// This command's entry in [`Self::KEYS`].\n");
    out.push_str("    pub fn key(&self) -> &'static str {\n        match self {\n");
    for cmd in &algo_commands {
        out.push_str(&format!(
            "            Self::{}(_) => \"{}\",\n",
            cmd.struct_name,
            command_key(cmd)
        ));
    }
    out.push_str("        }\n    }\n\n");
    out.push_str("    /// The command named `key` (see [`Self::KEYS`]) with default settings.\n");
    out.push_str(
        "    pub fn default_for_key(key: &str) -> Option<PipelineCommand> {\n        match key {\n",
    );
    for cmd in &algo_commands {
        out.push_str(&format!(
            "            \"{}\" => Some(Self::{}({}Settings::default())),\n",
            command_key(cmd),
            cmd.struct_name,
            cmd.struct_name
        ));
    }
    out.push_str("            _ => None,\n        }\n    }\n\n");

    // name()
    out.push_str("    pub fn name(&self) -> &str {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        out.push_str(&format!(
            "            Self::{}(_) => \"{}\",\n",
            cmd.struct_name,
            command_display_name(cmd)
        ));
    }
    out.push_str("        }\n    }\n\n");

    // supports_volumes()
    let volume_commands: Vec<String> = algo_commands
        .iter()
        .filter(|cmd| cmd.struct_meta.volumes)
        .map(|cmd| format!("Self::{}(_)", cmd.struct_name))
        .collect();
    out.push_str("    /// Whether this command runs on volumes (3D) too - `#[cmdsmeta(volumes =\n");
    out.push_str("    /// true)]`. Every other command works on planes (2D) only.\n");
    out.push_str("    pub fn supports_volumes(&self) -> bool {\n");
    if volume_commands.is_empty() {
        out.push_str("        false\n");
    } else {
        out.push_str(&format!(
            "        matches!(self, {})\n",
            volume_commands.join(" | ")
        ));
    }
    out.push_str("    }\n\n");

    // category()
    out.push_str("    pub fn category(&self) -> &CommandCategory {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let variant = category_to_enum_variant(&cmd.category);
        out.push_str(&format!(
            "            Self::{}(_) => &CommandCategory::{},\n",
            cmd.struct_name, variant
        ));
    }
    out.push_str("        }\n    }\n\n");

    // categories(): the home first, then the further stages.
    out.push_str("    /// Every category this command works in, its home (`category`) first:\n");
    out.push_str("    /// the picker lists it under each, the step's role picks one\n");
    out.push_str("    /// (see `step_roles`).\n");
    out.push_str("    pub fn categories(&self) -> &'static [CommandCategory] {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        out.push_str(&format!(
            "            Self::{}(_) => {},\n",
            cmd.struct_name,
            category_slice(&command_categories(cmd))
        ));
    }
    out.push_str("        }\n    }\n\n");

    // allowed_next(): which categories may follow this specific command in a
    // pipeline. Defaults to the category's natural successors, but a command can
    // override this via #[cmdsmeta(next = "...")] to decouple display grouping
    // from flow — e.g. StarDist/Cellpose are shown under `segment` yet flow
    // straight to `extract`, while U-Net (also `segment`) flows to `object`.
    out.push_str("    /// Categories that may be inserted immediately after this command.\n");
    out.push_str("    pub fn allowed_next(&self) -> &'static [CommandCategory] {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let variant = category_to_enum_variant(&cmd.category);
        let next_variants: Vec<String> = with_later_steps(match &cmd.struct_meta.next {
            Some(list) => list
                .iter()
                .map(|c| category_to_enum_variant(&normalize_category(c)).to_string())
                .collect(),
            None => default_next_for_category(variant)
                .iter()
                .map(|c| c.to_string())
                .collect(),
        });
        out.push_str(&format!(
            "            Self::{}(_) => {},\n",
            cmd.struct_name,
            category_slice(&next_variants)
        ));
    }
    out.push_str("        }\n    }\n\n");

    // to_parameters()
    out.push_str("    pub fn to_parameters(&self) -> Vec<ParameterDef> {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let parts: Vec<String> = cmd
            .fields
            .iter()
            .flat_map(|field| field_to_param_def(field, enums, commands, "_s", ""))
            .collect();
        out.push_str(&format!(
            "            Self::{}(_s) => {},\n",
            cmd.struct_name,
            concat_param_vecs(&parts)
        ));
    }
    out.push_str("        }\n    }\n\n");

    // default_settings() - returns a boxed default for UI "add command" dialogs
    if GENERATE_ALL_DEFAULT {
        out.push_str("    pub fn all_defaults() -> Vec<PipelineCommand> {\n");
        out.push_str("        vec![\n");
        for cmd in &algo_commands {
            out.push_str(&format!(
                "            PipelineCommand::{}({}Settings::default()),\n",
                cmd.struct_name, cmd.struct_name
            ));
        }
        out.push_str("        ]\n    }\n");
    }

    // to_summary() - short human-readable parameter line for the step header
    out.push_str("    pub fn to_summary(&self) -> String {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let parts: Vec<(String, &str, String)> = cmd
            .fields
            .iter()
            .flat_map(|f| collect_summary_exprs(f, enums, commands, "s", ""))
            .collect();
        if parts.is_empty() {
            out.push_str(&format!(
                "            Self::{}(_) => String::new(),\n",
                cmd.struct_name
            ));
        } else {
            let fmt_str: String = parts
                .iter()
                .map(|(lbl, spec, _)| {
                    if spec.is_empty() {
                        format!("{lbl}: {{}}")
                    } else {
                        format!("{lbl}: {{:{spec}}}")
                    }
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let args: String = parts
                .iter()
                .map(|(_, _, expr)| expr.clone())
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "            Self::{}(s) => format!(\"{fmt_str}\", {args}),\n",
                cmd.struct_name
            ));
        }
    }
    out.push_str("        }\n    }\n\n");

    // object_classes() - every project class a command creates, reads or filters on
    out.push_str("    /// Every object class this command creates, reads or filters on.\n");
    out.push_str("    /// Segmentation classes count as the object class Extract Objects turns\n");
    out.push_str("    /// them into. `Unset`, a module's `Local` classes, Background, the\n");
    out.push_str("    /// manual-annotation marker and\n");
    out.push_str("    /// `ModelClass`/`ModelSegmentationClass` fields (a trained model's own\n");
    out.push_str("    /// class IDs) are left out - they never name a class of the project.\n");
    out.push_str("    pub fn object_classes(&self) -> Vec<ObjectClass> {\n");
    out.push_str("        let mut classes = self.all_object_classes();\n");
    out.push_str("        classes.retain(|c| {\n");
    out.push_str("            !matches!(c, ObjectClass::Unset | ObjectClass::Local(_))\n");
    out.push_str("                && *c != ObjectClass::BACKGROUND\n");
    out.push_str("                && c.to_u32() != Some(SegmentationClass::MANUAL_ANNOTATED.0)\n");
    out.push_str("        });\n");
    out.push_str("        classes\n");
    out.push_str("    }\n\n");
    // measurement_id(): a measurement step's own ID (see
    // `FieldMetadata::measurement_id`).
    let named: Vec<(&&CommandInfo, &FieldInfo, &str)> = algo_commands
        .iter()
        .filter_map(|cmd| {
            cmd.fields.iter().find_map(|f| {
                f.meta.measurement_id.as_deref().map(|prefix| {
                    assert_eq!(
                        f.ty, "String",
                        "cmdsmeta: measurement_id on {}.{} - it must be a String",
                        cmd.struct_name, f.name
                    );
                    (cmd, f, prefix)
                })
            })
        })
        .collect();
    out.push_str("    /// A measurement step's ID - unique in the project, its\n");
    out.push_str("    /// measurements' keys start with it. `None`: no measurement step.\n");
    out.push_str("    pub fn measurement_id(&self) -> Option<&str> {\n        match self {\n");
    for (cmd, field, _) in &named {
        out.push_str(&format!(
            "            Self::{}(s) => Some(s.{}.as_str()),\n",
            cmd.struct_name, field.name
        ));
    }
    out.push_str("            _ => None,\n        }\n    }\n\n");
    out.push_str("    /// [`Self::measurement_id`] to change.\n");
    out.push_str(
        "    pub fn measurement_id_mut(&mut self) -> Option<&mut String> {\n        match self {\n",
    );
    for (cmd, field, _) in &named {
        out.push_str(&format!(
            "            Self::{}(s) => Some(&mut s.{}),\n",
            cmd.struct_name, field.name
        ));
    }
    out.push_str("            _ => None,\n        }\n    }\n\n");
    out.push_str("    /// How a new name of this measurement step starts (\"pearson\" ->\n");
    out.push_str("    /// \"pearson_01\").\n");
    out.push_str(
        "    pub fn measurement_id_prefix(&self) -> Option<&'static str> {\n        match self {\n",
    );
    for (cmd, _, prefix) in &named {
        out.push_str(&format!(
            "            Self::{}(_) => Some(\"{}\"),\n",
            cmd.struct_name, prefix
        ));
    }
    out.push_str("            _ => None,\n        }\n    }\n\n");

    out.push_str("    /// The module local classes (`ObjectClass::Local`) this command\n");
    out.push_str("    /// uses - only allowed inside a module.\n");
    out.push_str("    pub fn local_classes(&self) -> Vec<ObjectClass> {\n");
    out.push_str("        let mut classes = self.all_object_classes();\n");
    out.push_str("        classes.retain(|c| matches!(c, ObjectClass::Local(_)));\n");
    out.push_str("        classes\n");
    out.push_str("    }\n\n");
    out.push_str("    fn all_object_classes(&self) -> Vec<ObjectClass> {\n");
    out.push_str("        let mut classes: Vec<ObjectClass> = Vec::new();\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let stmts: Vec<String> = cmd
            .fields
            .iter()
            .flat_map(|f| {
                field_class_collect_stmts(f, &format!("s.{}", f.name), false, enums, commands, 0)
            })
            .collect();
        if stmts.is_empty() {
            out.push_str(&format!(
                "            Self::{}(_) => {{}}\n",
                cmd.struct_name
            ));
        } else {
            out.push_str(&format!(
                "            Self::{}(s) => {{ {} }}\n",
                cmd.struct_name,
                stmts.join(" ")
            ));
        }
    }
    out.push_str("        }\n");
    out.push_str("        classes\n");
    out.push_str("    }\n\n");

    // apply_param_change() - write a single leaf parameter value back to settings
    out.push_str("    pub fn apply_param_change(&mut self, param_name: &str, value: &str) {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let branches: Vec<String> = cmd
            .fields
            .iter()
            .flat_map(|f| field_to_apply_change(f, enums, commands, "s", ""))
            .collect();
        if branches.is_empty() {
            out.push_str(&format!(
                "            Self::{}(_) => {{}}\n",
                cmd.struct_name
            ));
        } else {
            out.push_str(&format!("            Self::{}(s) => {{\n", cmd.struct_name));
            for b in &branches {
                out.push_str(&format!("                {b}\n"));
            }
            out.push_str("            }\n");
        }
    }
    out.push_str("        }\n    }\n\n");

    // add_group_item() - clone-last strategy for Vec<UserStruct> fields
    out.push_str("    pub fn add_group_item(&mut self, param_name: &str) {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let vec_fields: Vec<&FieldInfo> = cmd
            .fields
            .iter()
            .filter(|f| {
                if let Some(inner) = f.ty.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')) {
                    commands.iter().any(|c| c.struct_name == inner)
                } else {
                    false
                }
            })
            .collect();
        if vec_fields.is_empty() {
            out.push_str(&format!(
                "            Self::{}(_) => {{}}\n",
                cmd.struct_name
            ));
        } else {
            out.push_str(&format!("            Self::{}(s) => {{\n", cmd.struct_name));
            for f in &vec_fields {
                let inner_ty = &f.ty[4..f.ty.len() - 1]; // strip Vec< >
                let inner_settings = format!("{}Settings", inner_ty);
                out.push_str(&format!(
                    "                if param_name == \"{}\" {{ if let Some(last) = s.{}.last().cloned() {{ s.{}.push(last); }} else {{ s.{}.push({}::default()); }} }}\n",
                    f.name, f.name, f.name, f.name, inner_settings
                ));
            }
            out.push_str("            }\n");
        }
    }
    out.push_str("        }\n    }\n\n");

    // remove_group_item()
    out.push_str("    pub fn remove_group_item(&mut self, param_name: &str, idx: usize) {\n");
    out.push_str("        match self {\n");
    for cmd in &algo_commands {
        let vec_fields: Vec<&FieldInfo> = cmd
            .fields
            .iter()
            .filter(|f| {
                if let Some(inner) = f.ty.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')) {
                    commands.iter().any(|c| c.struct_name == inner)
                } else {
                    false
                }
            })
            .collect();
        if vec_fields.is_empty() {
            out.push_str(&format!(
                "            Self::{}(_) => {{}}\n",
                cmd.struct_name
            ));
        } else {
            out.push_str(&format!("            Self::{}(s) => {{\n", cmd.struct_name));
            for f in &vec_fields {
                out.push_str(&format!(
                    "                if param_name == \"{}\" && idx < s.{}.len() {{ s.{}.remove(idx); }}\n",
                    f.name, f.name, f.name
                ));
            }
            out.push_str("            }\n");
        }
    }
    out.push_str("        }\n    }\n\n");

    out.push_str("}\n\n");

    out
}
