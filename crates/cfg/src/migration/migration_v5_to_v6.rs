//! # migration_v5_to_v6
//!
//! Migrates a [`ProjectSettings`](crate::settings::project_settings::ProjectSettings)
//! document from schema version 5 to version 6.
//!
//! Version 6 moves the grouping of the images out of the plate settings:
//! `plate.groupingMode` / `plate.groupingRegex` become
//! `grouping.mode` / `grouping.regex` - it groups the images list, every
//! results view and every export, not only the plate.
//!
//! What it groups the images into are groups (wells are one kind), so the
//! names that said "well" for them say "group":
//! - data exports: output `WELLS` -> `GROUPS`, `split` `WELL` -> `GROUP`,
//!   `timeCourse.lines` / `profile.lines` `WELL` -> `GROUP`; table format
//!   1 -> 2 (the files: `groups.csv`, the column `group`);
//! - results views: `list.rowsPerGroup` `wells` -> `groups`,
//!   `chart.groupBy` / `chart.profileLines` `Well` -> `Group`,
//!   `chart.timeLines` `Group` (a folder) -> `Folder` and `Well` -> `Group`.
//!
//! Morphological Transform's structuring element gets more shapes and a
//! size given as a radius or as a width and height: `kernelSize` (one odd
//! size) becomes `size` `{ "type": "KERNEL_SIZE", "width": s, "height": s }`
//! - the same extent as before (not a radius: a module parameter bound to
//! the size keeps its value). `kernelShape` `BOX` becomes `SQUARE` (a
//! missing one too: the new default is a disk), `ELLIPSE` and `CROSS`
//! stay. A module parameter bound to `kernel_size` is bound to
//! `size.width` and `size.height`; one bound to `kernel_shape` gets "Square"
//! for "Box" in its default and in every instance's value. The ellipse is
//! the one of the literature now (`(dx/rx)² + (dy/ry)² <= 1`, before the
//! half pixel larger `dx² + dy² <= (size/2)²`): its rim can differ by a
//! pixel.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use serde_json::{Map, Value, json};

pub fn migrate_from_v5_to_v6(raw: &mut Value) {
    move_grouping(raw);
    rename_export_wells(raw);
    rename_view_wells(raw);
    migrate_morphological_kernel(raw);
}

/// Morphological's `kernelSize` / `kernelShape` -> `size` / the new
/// shapes in pipelines and modules, and the module parameters bound to them.
fn migrate_morphological_kernel(raw: &mut Value) {
    // (module key, parameter key) of the parameters bound to a kernel shape.
    let mut shape_parameters = Vec::new();
    if let Some(Value::Array(modules)) = raw.get_mut("modules") {
        for module in modules.iter_mut() {
            shape_parameters.extend(migrate_kernel_bindings(module));
            migrate_kernel_in(module.get_mut("steps"));
        }
    }
    if let Some(Value::Array(pipelines)) = raw.get_mut("pipelines") {
        for pipeline in pipelines.iter_mut() {
            migrate_kernel_in(pipeline.get_mut("steps"));
        }
    }
    if shape_parameters.is_empty() {
        return;
    }
    for container in ["pipelines", "modules"] {
        if let Some(Value::Array(items)) = raw.get_mut(container) {
            for item in items {
                if let Some(Value::Array(steps)) = item.get_mut("steps") {
                    for step in steps {
                        rename_shape_values(step.get_mut("module"), &shape_parameters);
                    }
                }
            }
        }
    }
}

/// Sets `value[key]` to `to` where it is the string `from`.
fn rename(value: Option<&mut Value>, key: &str, from: &str, to: &str) {
    if let Some(slot) = value.and_then(|v| v.get_mut(key))
        && slot.as_str() == Some(from)
    {
        *slot = Value::String(to.into());
    }
}

/// The data exports' well names -> group names, table format 1 -> 2.
fn rename_export_wells(raw: &mut Value) {
    let Some(exports) = raw.get_mut("exports").and_then(Value::as_array_mut) else {
        return;
    };
    for export in exports {
        if export.get("tableFormat").and_then(Value::as_u64) == Some(1) {
            export["tableFormat"] = Value::from(2);
        }
        let Some(entries) = export.get_mut("entries").and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in entries {
            if let Some(outputs) = entry.get_mut("outputs").and_then(Value::as_array_mut) {
                for output in outputs {
                    if output.as_str() == Some("WELLS") {
                        *output = Value::String("GROUPS".into());
                    }
                }
            }
            rename(Some(entry), "split", "WELL", "GROUP");
            rename(entry.get_mut("timeCourse"), "lines", "WELL", "GROUP");
            rename(entry.get_mut("profile"), "lines", "WELL", "GROUP");
        }
    }
}

/// The results views' well names -> group names.
fn rename_view_wells(raw: &mut Value) {
    let Some(views) = raw
        .get_mut("resultsViews")
        .and_then(|v| v.get_mut("views"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for view in views {
        let Some(settings) = view.get_mut("settings") else {
            continue;
        };
        rename(settings.get_mut("list"), "rowsPerGroup", "wells", "groups");
        let chart = settings.get_mut("chart");
        if let Some(chart) = chart {
            rename(Some(chart), "groupBy", "Well", "Group");
            rename(Some(chart), "profileLines", "Well", "Group");
            // In this order: the old `Group` (a folder) first.
            rename(Some(chart), "timeLines", "Group", "Folder");
            rename(Some(chart), "timeLines", "Well", "Group");
        }
    }
}

/// `plate.groupingMode` / `plate.groupingRegex` -> `grouping.mode` /
/// `grouping.regex`; a project without them gets no `grouping` (the
/// default).
pub(crate) fn move_grouping(raw: &mut Value) {
    let Some(root) = raw.as_object_mut() else {
        return;
    };
    let Some(plate) = root.get_mut("plate").and_then(Value::as_object_mut) else {
        return;
    };
    let mut grouping = Map::new();
    if let Some(mode) = plate.remove("groupingMode") {
        grouping.insert("mode".into(), mode);
    }
    if let Some(regex) = plate.remove("groupingRegex") {
        grouping.insert("regex".into(), regex);
    }
    if !grouping.is_empty() {
        root.insert("grouping".into(), Value::Object(grouping));
    }
}

/// Whether `command_type` (any spelling serde accepts) is Morphological.
fn is_morphological(command_type: &str) -> bool {
    command_type
        .replace(['_', '-'], "")
        .eq_ignore_ascii_case("morphologicalcommand")
}

fn is_morphological_step(step: &Value) -> bool {
    step.get("command")
        .and_then(|c| c.get("type"))
        .and_then(Value::as_str)
        .is_some_and(is_morphological)
}

/// The new name of an old kernel shape (any spelling serde accepted).
fn new_shape_name(old: &str) -> Option<&'static str> {
    match old.to_ascii_lowercase().as_str() {
        "box" => Some("SQUARE"),
        "ellipse" => Some("ELLIPSE"),
        "cross" => Some("CROSS"),
        _ => None,
    }
}

/// `kernelSize` -> `size` (a width and height), `kernelShape` -> the new
/// shape in the Morphological commands of `steps`.
fn migrate_kernel_in(steps: Option<&mut Value>) {
    let Some(Value::Array(steps)) = steps else {
        return;
    };
    for step in steps.iter_mut().filter(|s| is_morphological_step(s)) {
        let Some(Value::Object(command)) = step.get_mut("command") else {
            continue;
        };
        let size = command.remove("kernelSize").unwrap_or(json!(3));
        command.insert(
            "size".into(),
            json!({ "type": "KERNEL_SIZE", "width": size, "height": size }),
        );
        let shape = command
            .get("kernelShape")
            .and_then(Value::as_str)
            .map_or(Some("SQUARE"), new_shape_name);
        if let Some(shape) = shape {
            command.insert("kernelShape".into(), json!(shape));
        }
    }
}

/// Rebinds `module`'s parameters bound to a Morphological step's
/// `kernel_size` to its `size.width` and `size.height`, and renames "Box"
/// in the default of those bound to its `kernel_shape`. Returns the keys
/// `(module, parameter)` of the latter.
fn migrate_kernel_bindings(module: &mut Value) -> Vec<(Value, Value)> {
    let morphological: Vec<Value> = module
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|step| is_morphological_step(step))
        .filter_map(|step| step.get("id").cloned())
        .collect();
    let module_key = module.get("key").cloned().unwrap_or(Value::Null);
    let mut shape_parameters = Vec::new();
    let Some(Value::Array(parameters)) = module.get_mut("parameters") else {
        return shape_parameters;
    };
    for parameter in parameters {
        let Some(Value::Array(bindings)) = parameter.get_mut("bindings") else {
            continue;
        };
        let to = |binding: &Value, param: &str| {
            binding
                .get("step")
                .is_some_and(|step| morphological.contains(step))
                && binding.get("param") == Some(&json!(param))
        };
        let binds_shape = bindings.iter().any(|b| to(b, "kernel_shape"));
        let mut rebound = Vec::with_capacity(bindings.len());
        for binding in bindings.drain(..) {
            if to(&binding, "kernel_size") {
                let step = binding["step"].clone();
                rebound.push(json!({ "step": step, "param": "size.width" }));
                rebound.push(json!({ "step": step, "param": "size.height" }));
            } else {
                rebound.push(binding);
            }
        }
        *bindings = rebound;
        if binds_shape {
            rename_shape_value(parameter.get_mut("default"));
            if let Some(key) = parameter.get("key") {
                shape_parameters.push((module_key.clone(), key.clone()));
            }
        }
    }
    shape_parameters
}

/// A kernel shape's dropdown value "Box" -> "Square" (the other old shapes
/// keep their names).
fn rename_shape_value(value: Option<&mut Value>) {
    if let Some(value) = value
        && value
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case("box"))
    {
        *value = json!("Square");
    }
}

/// The values of a module instance for the parameters bound to a kernel
/// shape.
fn rename_shape_values(instance: Option<&mut Value>, shape_parameters: &[(Value, Value)]) {
    let Some(instance) = instance else {
        return;
    };
    let key = instance.get("key").cloned().unwrap_or(Value::Null);
    let Some(Value::Object(values)) = instance.get_mut("values") else {
        return;
    };
    for (module, parameter) in shape_parameters {
        if *module == key
            && let Some(parameter) = parameter.as_str()
        {
            rename_shape_value(values.get_mut(parameter));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::load_config::load_project_settings;
    use crate::settings::grouping_settings::GroupingMode;
    use crate::settings::pipeline_command::PipelineCommand;
    use crate::settings::project_settings::ProjectSettings;

    /// A version 5 project's plate grouping is the project's grouping;
    /// the plate keeps its other values.
    #[test]
    fn the_plate_grouping_becomes_the_projects_grouping() {
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(5);
        raw.as_object_mut().unwrap().remove("grouping");
        raw["plate"]["groupingMode"] = serde_json::json!("CUSTOM");
        raw["plate"]["groupingRegex"] = serde_json::json!("^(.*)_()()([0-9]+)");
        raw["plate"]["plateSize"] = serde_json::json!("PLATE8X12");

        let settings = load_project_settings(raw).expect("a version 5 project");
        assert_eq!(settings.grouping.mode, GroupingMode::Custom);
        assert_eq!(settings.grouping.regex, "^(.*)_()()([0-9]+)");
        assert_eq!(
            settings.plate.plate_size,
            crate::settings::plate_settings::PlateSize::Plate8x12
        );
        let saved = serde_json::to_value(&settings).unwrap();
        assert!(saved["plate"].get("groupingMode").is_none());
    }

    /// The exports' and views' well names become group names; other values
    /// stay.
    #[test]
    fn wells_become_groups_in_exports_and_views() {
        let mut raw = serde_json::json!({
            "exports": [{ "tableFormat": 1, "entries": [
                { "kind": "DATA", "outputs": ["OBJECTS", "WELLS", "PLATE"], "split": "WELL",
                  "timeCourse": { "lines": "WELL" }, "profile": { "lines": "WELL" } },
                { "kind": "DATA", "outputs": ["WELL_GRID"], "split": "IMAGE",
                  "timeCourse": { "lines": "FOLDER" } }
            ]}],
            "resultsViews": { "views": [
                { "settings": { "list": { "rowsPerGroup": "wells" },
                  "chart": { "groupBy": "Well", "timeLines": "Well", "profileLines": "Well" } } },
                { "settings": { "list": { "rowsPerGroup": "folders" },
                  "chart": { "groupBy": "WellRow", "timeLines": "Group" } } },
                { "settings": null }
            ]}
        });
        super::migrate_from_v5_to_v6(&mut raw);
        let export = &raw["exports"][0];
        assert_eq!(export["tableFormat"], 2);
        let data = &export["entries"][0];
        assert_eq!(
            data["outputs"],
            serde_json::json!(["OBJECTS", "GROUPS", "PLATE"])
        );
        assert_eq!(data["split"], "GROUP");
        assert_eq!(data["timeCourse"]["lines"], "GROUP");
        assert_eq!(data["profile"]["lines"], "GROUP");
        let other = &export["entries"][1];
        assert_eq!(other["outputs"], serde_json::json!(["WELL_GRID"]));
        assert_eq!(other["split"], "IMAGE");
        assert_eq!(other["timeCourse"]["lines"], "FOLDER");

        let views = &raw["resultsViews"]["views"];
        assert_eq!(views[0]["settings"]["list"]["rowsPerGroup"], "groups");
        assert_eq!(views[0]["settings"]["chart"]["groupBy"], "Group");
        assert_eq!(views[0]["settings"]["chart"]["timeLines"], "Group");
        assert_eq!(views[0]["settings"]["chart"]["profileLines"], "Group");
        assert_eq!(views[1]["settings"]["list"]["rowsPerGroup"], "folders");
        assert_eq!(views[1]["settings"]["chart"]["groupBy"], "WellRow");
        assert_eq!(views[1]["settings"]["chart"]["timeLines"], "Folder");
    }

    /// The kernel size becomes a width and height (the same extent), Box
    /// becomes Square, in pipelines and modules; other commands stay.
    #[test]
    fn the_kernel_size_and_shape_become_the_new_size_and_shapes() {
        let mut raw = serde_json::json!({
            "pipelines": [{ "steps": [
                { "command": { "type": "MORPHOLOGICAL_COMMAND", "op": "CLOSE", "kernelSize": 7, "kernelShape": "BOX" }},
                { "command": { "type": "morphologicalCommand" }},
                { "command": { "type": "MORPHOLOGICAL_COMMAND", "kernelSize": 5, "kernelShape": "ELLIPSE" }},
                { "command": { "type": "BLUR", "kernelSize": 5 }},
                { "module": { "key": "M", "values": { "shape": "Box", "size": 9 } }},
                { "module": { "key": "OTHER", "values": { "shape": "Box" } }}
            ]}],
            "modules": [{
                "key": "M",
                "steps": [
                    { "id": 1, "command": { "type": "MORPHOLOGICAL_COMMAND", "kernelSize": 9, "kernelShape": "CROSS" }},
                    { "id": 2, "command": { "type": "BLUR", "kernelSize": 3 }}
                ],
                "parameters": [
                    { "key": "size", "default": 9, "bindings": [
                        { "step": 1, "param": "kernel_size" },
                        { "step": 2, "param": "kernel_size" }
                    ]},
                    { "key": "shape", "default": "Box", "bindings": [
                        { "step": 1, "param": "kernel_shape" }
                    ]}
                ]
            }]
        });
        super::migrate_from_v5_to_v6(&mut raw);
        let steps = &raw["pipelines"][0]["steps"];
        let size = |s: u64| serde_json::json!({ "type": "KERNEL_SIZE", "width": s, "height": s });
        assert_eq!(
            steps[0]["command"],
            serde_json::json!({ "type": "MORPHOLOGICAL_COMMAND", "op": "CLOSE", "size": size(7), "kernelShape": "SQUARE" })
        );
        // The old defaults (size 3, Box) written out: the new ones differ.
        assert_eq!(
            steps[1]["command"],
            serde_json::json!({ "type": "morphologicalCommand", "size": size(3), "kernelShape": "SQUARE" })
        );
        assert_eq!(steps[2]["command"]["kernelShape"], "ELLIPSE");
        assert_eq!(steps[2]["command"]["size"], size(5));
        // Only Morphological's.
        assert_eq!(
            steps[3]["command"],
            serde_json::json!({ "type": "BLUR", "kernelSize": 5 })
        );
        // The instance values of the shape parameter, of module M only.
        assert_eq!(
            steps[4]["module"]["values"],
            serde_json::json!({ "shape": "Square", "size": 9 })
        );
        assert_eq!(steps[5]["module"]["values"]["shape"], "Box");

        let module = &raw["modules"][0];
        assert_eq!(module["steps"][0]["command"]["size"], size(9));
        assert_eq!(module["steps"][0]["command"]["kernelShape"], "CROSS");
        assert_eq!(module["steps"][1]["command"]["kernelSize"], 3);
        assert_eq!(
            module["parameters"][0]["bindings"],
            serde_json::json!([
                { "step": 1, "param": "size.width" },
                { "step": 1, "param": "size.height" },
                { "step": 2, "param": "kernel_size" }
            ])
        );
        assert_eq!(module["parameters"][0]["default"], 9);
        assert_eq!(module["parameters"][1]["default"], "Square");
    }

    /// A version 5 project with a Morphological step loads with the same
    /// kernel extent and shape as before.
    #[test]
    fn a_version_5_project_keeps_its_morphological_kernel() {
        use crate::settings::pipeline_command_settings::{
            MorphologyMorphologicalTransformationKernelShapesSettings as Shape,
            MorphologyMorphologicalTransformationKernelSizingSettings as Sizing,
        };
        let mut raw = serde_json::to_value(ProjectSettings::default()).unwrap();
        raw["schemaVersion"] = serde_json::json!(5);
        raw["pipelines"] = serde_json::json!([{ "id": 1, "name": "P", "imageSource": "SCRATCHPAD", "enabled": true, "steps": [
            { "id": 1, "enabled": true,
              "command": { "type": "MORPHOLOGICAL_COMMAND", "op": "OPEN", "kernelSize": 11, "kernelShape": "BOX" }}
        ]}]);
        let settings = load_project_settings(raw).expect("a version 5 project");
        let Some(PipelineCommand::MorphologicalCommand(morph)) =
            settings.pipelines[0].steps[0].command()
        else {
            panic!(
                "not Morphological: {:?}",
                settings.pipelines[0].steps[0].command()
            );
        };
        assert_eq!(morph.kernel_shape, Shape::Square);
        assert_eq!(
            morph.size,
            Sizing::KernelSize {
                width: 11,
                height: 11
            }
        );
        let saved = serde_json::to_value(&settings).unwrap();
        assert!(
            saved["pipelines"][0]["steps"][0]["command"]
                .get("kernelSize")
                .is_none()
        );
    }
}
