//! # script_module
//!
//! The `evanalyzer` module a Script step's Python imports (R17):
//!
//! - one function per tile command (R17a, see `script_bridge`):
//!   `eva.gaussian_blur(img=None, *, kernel_size=3, ...)` runs the command
//!   on `img` (default: the current image), which makes its result the
//!   current image, and returns it
//! - `param`, `param_class`, `param_channel`, `param_choice`: the step's
//!   settings (see `script_params`)
//! - `image()`, `set_image(img)`, `channel(i)`, `instance_count()`,
//!   `show(img, label)`, `dot(a, b, margin=0, mask=None)`
//! - images: `width`, `height`, `mean()`, `min()`, `max()`, `dot(...)`,
//!   `+ - * /` and comparisons
//!
//! Images share the pixel buffer with the pipeline ([`ScriptImage`]), so
//! passing them around is free. `img = eva.cmd(img)` hands the command the
//! only reference (the script crate moves a value on its last use), so the
//! command can write in place; an image still held by a variable is copied
//! first (copy-on-write) and keeps its value.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::functions::dot::dot;
use crate::algos::script::functions::image_math::{Operand, combine};
use crate::algos::script::script_bridge::{
    Setting, check_tile_scope, command_from_settings, command_settings, entry_paths, function_name,
    setting_value,
};
use crate::algos::script::script_debug::{DebugStep, Paused, PausedVariable, short_value};
use crate::algos::script::script_params::{
    ParamDecl, ParamKind, ScriptValue, from_param_value, to_value,
};
use crate::image::ImageContainer;
use crate::job::algos_from_config::into_algorithm;
use crate::pipeline::pipeline_cache::{CacheAddress, GlobalPipelineCache};
use crate::pipeline::pipeline_context::{PipelineContext, ShownImage};
use evanalyzer_cfg::core_types::BreakPlace;
use evanalyzer_cfg::core_types::ObjectClass;
use evanalyzer_cfg::settings::modules::ParamValue;
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_script::{
    Args, BinOp, CallCtx, CmpOp, DebugAction, Doc, Host, ModuleDef, Modules, NativeError,
    NativeObject, ParamSpec, Pause, PauseReason, Signature, Value,
};
use log::info;
use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// The module's name.
pub(crate) const MODULE: &str = "evanalyzer";

/// What an image in a script offers after `img.`: name, signature (empty for
/// a value) and summary - for the script editor. Kept next to
/// [`ScriptImage`]'s `get_attr` / `call_method`; a test checks they agree.
pub const IMAGE_MEMBERS: &[(&str, &str, &str)] = &[
    ("width", "", "The image's width in pixels (of the tile)."),
    ("height", "", "The image's height in pixels (of the tile)."),
    ("mean", "mean()", "The mean pixel value."),
    ("min", "min()", "The smallest pixel value."),
    ("max", "max()", "The largest pixel value."),
    (
        "dot",
        "dot(b, margin=0, mask=None)",
        "The dot product with image b (pixel by pixel, summed), leaving out margin pixels at the edges and pixels outside mask.",
    ),
];

/// An image in a script.
pub(crate) struct ScriptImage(pub(crate) Arc<ImageContainer>);

impl NativeObject for ScriptImage {
    fn type_name(&self) -> &str {
        "Image"
    }

    fn repr(&self) -> String {
        let size = self.0.size();
        format!("<Image {}x{}>", size.width, size.height)
    }

    fn get_attr(&self, name: &str) -> Option<Value> {
        let size = self.0.size();
        match name {
            "width" => Some(Value::Int(size.width as i64)),
            "height" => Some(Value::Int(size.height as i64)),
            _ => None,
        }
    }

    fn call_method(
        &self,
        _ctx: &mut CallCtx<'_>,
        name: &str,
        args: Args,
    ) -> Option<Result<Value, NativeError>> {
        let no_args = |args: Args, f: fn(&Self) -> f64| {
            args.bind(&Signature::new(vec![]), name)?;
            Ok(Value::Float(f(self)))
        };
        Some(match name {
            "mean" => no_args(args, Self::mean),
            "min" => no_args(args, Self::min),
            "max" => no_args(args, Self::max),
            "dot" => {
                let mut full = Args::new(vec![Value::None]);
                full.positional.extend(args.positional);
                full.keywords = args.keywords;
                dot_call(&self.0, full)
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
        let f: fn(f32, f32) -> f32 = match op {
            BinOp::Add => |a, b| a + b,
            BinOp::Sub => |a, b| a - b,
            BinOp::Mul => |a, b| a * b,
            BinOp::Div => |a, b| a / b,
            _ => return None,
        };
        self.combine(other, reflected, f, op.symbol())
    }

    fn compare(
        &self,
        op: CmpOp,
        other: &Value,
        reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        let f: fn(f32, f32) -> f32 = match op {
            CmpOp::Lt => |a, b| f32::from(u8::from(a < b)),
            CmpOp::LtE => |a, b| f32::from(u8::from(a <= b)),
            CmpOp::Gt => |a, b| f32::from(u8::from(a > b)),
            CmpOp::GtE => |a, b| f32::from(u8::from(a >= b)),
            CmpOp::Eq => |a, b| f32::from(u8::from(a == b)),
            CmpOp::NotEq => |a, b| f32::from(u8::from(a != b)),
            _ => return None,
        };
        self.combine(other, reflected, f, "comparison")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl ScriptImage {
    /// `self op other`; `None` when `other` is no number or image.
    fn combine(
        &self,
        other: &Value,
        reflected: bool,
        f: fn(f32, f32) -> f32,
        what: &str,
    ) -> Option<Result<Value, NativeError>> {
        let other_image;
        let operand = match other {
            Value::Int(i) => Operand::Number(*i as f32),
            Value::Float(x) => Operand::Number(*x as f32),
            Value::Object(o) => {
                other_image = o.as_any().downcast_ref::<ScriptImage>()?.0.clone();
                Operand::Image(&other_image)
            }
            _ => return None,
        };
        Some(
            combine(&self.0, operand, reflected, f)
                .map(|img| image_value(Arc::new(img)))
                .map_err(|e| NativeError::value_error(format!("image {what}: {e}"))),
        )
    }
}

fn image_value(image: Arc<ImageContainer>) -> Value {
    Value::Object(Rc::new(ScriptImage(image)))
}

/// The image `value` holds.
fn image_of(value: &Value, what: &str) -> Result<Arc<ImageContainer>, NativeError> {
    match value {
        Value::Object(o) => o
            .as_any()
            .downcast_ref::<ScriptImage>()
            .map(|i| i.0.clone()),
        _ => None,
    }
    .ok_or_else(|| {
        NativeError::type_error(format!(
            "{what} must be an image, not {}",
            value.type_name()
        ))
    })
}

/// What a script's calls work on: the step's context and the pipeline
/// cache, lent to the script for one run.
pub(crate) struct StepHost {
    pub(crate) ctx: PipelineContext,
    pub(crate) cache: GlobalPipelineCache,
    /// The script step's declared classes and those of its class params;
    /// commands may use only these.
    pub(crate) classes: Vec<ObjectClass>,
    /// The step's values of the script's params, by name.
    pub(crate) values: BTreeMap<String, ParamValue>,
    /// The script's params, by where their call is (`Span::start`).
    pub(crate) params: Rc<HashMap<u32, ParamDecl>>,
}

impl Host for StepHost {
    /// A log entry (R48).
    fn print(&mut self, text: &str, line: u32) {
        info!(
            "[script] line {line}: {}",
            text.strip_suffix('\n').unwrap_or(text)
        );
    }

    fn cancelled(&mut self) -> bool {
        self.is_cancelled()
    }

    /// A line breakpoint: at the Show line the image variables there go
    /// to the preview, named; at a Stop line, or a step of the debugger,
    /// the run waits for the front end (docs/breakpoints_plan.md).
    fn pause(&mut self, pause: &Pause) -> DebugAction {
        let Some(debug) = self.ctx.script_debug.as_deref() else {
            return DebugAction::Continue;
        };
        let at_show = debug.show_line == Some(pause.line);
        let wait = self.cache.script_debugger.clone().filter(|session| {
            pause.reason == PauseReason::Step
                || session.stops_at(debug.pipeline_id, &debug.path, Some(pause.line))
        });
        // Lines are one deeper than their step, one more per call.
        let depth = debug.path.len() + 1 + pause.depth;
        if at_show && let Some(list) = self.ctx.shown.as_mut() {
            for (name, value) in &pause.variables {
                if let Value::Object(o) = value
                    && let Some(image) = o.as_any().downcast_ref::<ScriptImage>()
                {
                    ShownImage::record(list, pause.line, name.to_string(), image.0.clone());
                }
            }
        }
        let Some(session) = wait else {
            return DebugAction::Continue;
        };
        let paused = self.paused(pause);
        match session.wait(paused, depth, self.cache.cancel.as_deref()) {
            DebugStep::Continue => DebugAction::Continue,
            DebugStep::StepOver => DebugAction::StepOver,
            DebugStep::StepInto => DebugAction::StepInto,
            DebugStep::StepOut => DebugAction::StepOut,
            DebugStep::Stop => DebugAction::Stop,
        }
    }

    /// The Stops can change while the run waits.
    fn stop_lines(&mut self) -> Option<Vec<u32>> {
        let debug = self.ctx.script_debug.as_deref()?;
        let session = self.cache.script_debugger.as_ref()?;
        let mut lines = session.stop_lines(debug.pipeline_id, &debug.path);
        lines.extend(debug.show_line);
        Some(lines)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl StepHost {
    /// What a pause shows: the variables (their repr), the image ones as
    /// images, and the step's image with its tile.
    fn paused(&self, pause: &Pause) -> Paused {
        let mut images = Vec::new();
        let variables = pause
            .variables
            .iter()
            .map(|(name, value)| {
                if let Value::Object(o) = value
                    && let Some(image) = o.as_any().downcast_ref::<ScriptImage>()
                {
                    ShownImage::record(&mut images, pause.line, name.to_string(), image.0.clone());
                }
                PausedVariable {
                    name: name.to_string(),
                    type_name: value.type_name(),
                    value: short_value(evanalyzer_script::repr(value)),
                }
            })
            .collect();
        let tile = self.ctx.image_meta.image_tile_info;
        let (pipeline_id, path) = self
            .ctx
            .script_debug
            .as_deref()
            .map(|d| (d.pipeline_id, d.path.clone()))
            .unwrap_or_default();
        Paused {
            place: BreakPlace::line(pipeline_id, path, pause.line),
            function: pause.function.to_string(),
            at_breakpoint: pause.reason == PauseReason::Breakpoint,
            variables,
            images,
            image: self.ctx.image.clone(),
            segmentation: None,
            instances: None,
            channel_idx: None,
            tile_offset_x: tile.offset_x,
            tile_offset_y: tile.offset_y,
            tile_width: tile.width,
            tile_height: tile.height,
            nr_bits: self.ctx.image_meta.nr_of_bits,
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cache
            .cancel
            .as_ref()
            .is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Makes `image` the step's current image, the input of the next command.
    pub(crate) fn set_image(&mut self, image: Arc<ImageContainer>) -> Result<(), String> {
        let size = self.ctx.image.size();
        let new_size = image.size();
        if (size.width, size.height) != (new_size.width, new_size.height) {
            return Err(format!(
                "image is {}x{}, but this tile is {}x{}",
                new_size.width, new_size.height, size.width, size.height
            ));
        }
        self.ctx.image = image;
        Ok(())
    }

    /// Channel `index` of the image, for the current tile.
    pub(crate) fn channel(&self, index: i64) -> Result<Arc<ImageContainer>, String> {
        let index = i32::try_from(index).map_err(|_| format!("no channel {index}"))?;
        let tile = self.ctx.image_meta.image_tile_info;
        self.cache
            .get_image_from_cache(&CacheAddress::Channel((index, tile)), tile)
            .ok_or_else(|| format!("channel {index} is not loaded for this pipeline"))
    }

    /// Number of distinct objects in the instance map of this tile.
    pub(crate) fn instance_count(&self) -> i64 {
        self.ctx.instance_map.as_ref().map_or(0, |map| {
            let ids: HashSet<u32> = map
                .as_slice()
                .iter()
                .copied()
                .filter(|&id| id != 0)
                .collect();
            ids.len() as i64
        })
    }

    /// Runs `command` on `image` (`None`: the current image) exactly like a
    /// pipeline step would; its result is the current image afterwards.
    pub(crate) fn run_command(
        &mut self,
        function: &str,
        command: PipelineCommand,
        image: Option<Arc<ImageContainer>>,
    ) -> Result<(), String> {
        if let Some(class) = command
            .object_classes()
            .into_iter()
            .find(|c| !self.classes.contains(c))
        {
            return Err(format!(
                "{function} uses class {}, which is not in this script step's classes - \
                 add it to the step's settings",
                class.to_text()
            ));
        }
        let algo = into_algorithm(command).map_err(|e| format!("{function}: {e}"))?;
        check_tile_scope(function, algo.execution_scope())?;
        if let Some(image) = image {
            self.set_image(image)
                .map_err(|e| format!("{function}: {e}"))?;
        }
        #[cfg(test)]
        IMAGE_REFS.set(Arc::strong_count(&self.ctx.image));
        algo.run(&mut self.ctx, &mut self.cache)
            .map_err(|e| format!("{function}: {e}"))
    }

    /// The value of the param called at `at`.
    fn param(&mut self, at: u32) -> Result<Value, NativeError> {
        let params = self.params.clone();
        let decl = params.get(&at).ok_or_else(|| {
            NativeError::runtime_error("a param must be assigned at the script's top level")
        })?;
        let value = match self.values.get(&decl.name) {
            Some(stored) => from_param_value(decl.kind, stored)
                .map_err(|why| NativeError::value_error(format!("param `{}`: {why}", decl.name)))?,
            None => decl.default.clone(),
        };
        if decl.kind == ParamKind::Choice
            && let ScriptValue::Text(t) = &value
            && !decl.options.contains(t)
        {
            return Err(NativeError::value_error(format!(
                "param `{}`: the step's value `{t}` is not one of: {}",
                decl.name,
                decl.options.join(", ")
            )));
        }
        if let ScriptValue::Class(class) = &value
            && *class != ObjectClass::Unset
            && !self.classes.contains(class)
        {
            self.classes.push(*class);
        }
        Ok(to_value(&value))
    }
}

#[cfg(test)]
thread_local! {
    /// How many references the current image had when the last command
    /// started (1: it may write in place).
    pub(crate) static IMAGE_REFS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The running step, for a module function.
fn step<'a>(ctx: &'a mut CallCtx<'_>) -> Result<&'a mut StepHost, NativeError> {
    ctx.host::<StepHost>()
        .ok_or_else(|| NativeError::runtime_error("no pipeline step is running"))
}

fn runtime(e: String) -> NativeError {
    NativeError::runtime_error(e)
}

/// The `evanalyzer` module, plus `math` and `statistics`.
pub(crate) fn modules() -> Modules {
    let mut m = ModuleDef::new(MODULE);
    m.doc = "The pipeline commands and the Script step's images and settings.".into();
    let mut seen = HashSet::new();
    for key in PipelineCommand::KEYS
        .iter()
        .copied()
        .filter(|k| *k != "script")
    {
        if seen.insert(key) {
            add_command(&mut m, key);
        }
    }
    add_images(&mut m);
    add_params(&mut m);
    let mut modules = Modules::new();
    modules.register(m);
    // Pure computations a step may need (no files, no arguments).
    evanalyzer_script::register_math_statistics(&mut modules);
    modules
}

/// `eva.<key>(img=None, *, setting=default, ...)`.
fn add_command(m: &mut ModuleDef, key: &'static str) {
    let Some(default) = PipelineCommand::default_for_key(key) else {
        return;
    };
    let settings: Rc<Vec<Setting>> = Rc::new(command_settings(&default));
    let fname = function_name(key);
    let mut params = vec![
        ParamSpec::optional("img", "None").with_doc("the input image (default: the current image)"),
    ];
    params.extend(settings.iter().map(|s| {
        ParamSpec::keyword(&s.keyword, &python_default(&s.def)).with_doc(&s.def.description)
    }));
    let sig = Rc::new(Signature::new(params));
    let doc = Doc {
        summary: String::new(),
        category: format!("{:?}", default.category()),
        snippet: None,
    };
    let call_sig = sig.clone();
    m.function(fname, (*sig).clone(), doc, move |ctx, args| {
        let mut bound = args.bind(&call_sig, fname)?.into_iter();
        let image = match bound.next().flatten() {
            None | Some(Value::None) => None,
            Some(v) => {
                let image = image_of(&v, "img")?;
                // The script's reference goes now: a command on the only
                // reference may write in place.
                drop(v);
                Some(image)
            }
        };
        let mut paths = Vec::new();
        for (setting, value) in settings.iter().zip(bound) {
            let Some(value) = value else { continue };
            let value = setting_value(&value).map_err(|e| {
                NativeError::value_error(format!("{fname}: setting `{}`: {e}", setting.keyword))
            })?;
            entry_paths(&setting.path, value, &mut paths);
        }
        let command = command_from_settings(key, paths)
            .map_err(|e| NativeError::value_error(format!("{fname}: {e}")))?;
        let host = step(ctx)?;
        host.run_command(fname, command, image).map_err(runtime)?;
        Ok(image_value(host.ctx.image.clone()))
    });
}

/// A setting's current value as Python source, for the signature.
fn python_default(def: &ParameterDef) -> String {
    match def.param_type {
        ParamType::Toggle => if def.value == "true" { "True" } else { "False" }.into(),
        ParamType::Number
        | ParamType::Spinner
        | ParamType::Slider
        | ParamType::SegClass
        | ParamType::ImageChannel
            if def.value.parse::<f64>().is_ok() =>
        {
            def.value.clone()
        }
        ParamType::ObjClass if def.value.parse::<i64>().is_ok() => def.value.clone(),
        ParamType::Group => "[]".into(),
        ParamType::Dropdown => format!("{:?}", def.script_choice(&def.value)),
        _ => format!("{:?}", def.value),
    }
}

fn add_images(m: &mut ModuleDef) {
    let doc = |summary: &str| Doc {
        summary: summary.into(),
        category: "Images".into(),
        snippet: None,
    };
    m.function(
        "image",
        Signature::new(vec![]),
        doc("The current image."),
        |ctx, args| {
            args.bind(&Signature::new(vec![]), "image")?;
            Ok(image_value(step(ctx)?.ctx.image.clone()))
        },
    );
    let one_image = || Signature::new(vec![ParamSpec::required("img")]);
    m.function(
        "set_image",
        one_image(),
        doc("Makes an image the current one, the input of the next command."),
        move |ctx, args| {
            let a = args.bind(&one_image(), "set_image")?;
            let image = image_of(a[0].as_ref().unwrap(), "img")?;
            step(ctx)?.set_image(image).map_err(runtime)?;
            Ok(Value::None)
        },
    );
    let channel_sig = || Signature::new(vec![ParamSpec::required("index")]);
    m.function(
        "channel",
        channel_sig(),
        doc("Channel `index` of the image, for this tile."),
        move |ctx, args| {
            let a = args.bind(&channel_sig(), "channel")?;
            let index = match &a[0] {
                Some(Value::Int(i)) => *i,
                Some(other) => {
                    return Err(NativeError::type_error(format!(
                        "channel() index must be an int, not {}",
                        other.type_name()
                    )));
                }
                None => unreachable!(),
            };
            Ok(image_value(step(ctx)?.channel(index).map_err(runtime)?))
        },
    );
    m.function(
        "instance_count",
        Signature::new(vec![]),
        Doc {
            summary: "The number of objects in this tile.".into(),
            category: "Objects".into(),
            snippet: None,
        },
        |ctx, args| {
            args.bind(&Signature::new(vec![]), "instance_count")?;
            Ok(Value::Int(step(ctx)?.instance_count()))
        },
    );
    let show_sig = || {
        Signature::new(vec![
            ParamSpec::required("img"),
            ParamSpec::optional("label", "''"),
        ])
    };
    m.function(
        "show",
        show_sig(),
        doc("Shows an image in the editor's preview (nothing in an analysis)."),
        move |ctx, args| {
            let a = args.bind(&show_sig(), "show")?;
            let image = image_of(a[0].as_ref().unwrap(), "img")?;
            let label = match &a[1] {
                None => String::new(),
                Some(v) => v
                    .as_str()
                    .ok_or_else(|| {
                        NativeError::type_error(format!(
                            "show: `label` must be a text, not {}",
                            v.type_name()
                        ))
                    })?
                    .to_string(),
            };
            let line = ctx.span.line;
            // Kept only while a preview looks at this step (R40).
            if let Some(list) = step(ctx)?.ctx.shown.as_mut() {
                ShownImage::record(list, line, label, image);
            }
            Ok(Value::None)
        },
    );
    m.function(
        "dot",
        dot_signature(),
        doc("The mean of the pixel-wise product of two images."),
        |_ctx, args| {
            let first = args.positional.first().cloned().unwrap_or(Value::None);
            let image = image_of(&first, "a")?;
            dot_call(&image, args)
        },
    );
}

fn dot_signature() -> Signature {
    Signature::new(vec![
        ParamSpec::required("a"),
        ParamSpec::required("b"),
        ParamSpec::keyword("margin", "0"),
        ParamSpec::keyword("mask", "None"),
    ])
}

/// `dot(a, b, margin=0, mask=None)` with `a` already read.
fn dot_call(a: &ImageContainer, args: Args) -> Result<Value, NativeError> {
    let bound = args.bind(&dot_signature(), "dot")?;
    let b = image_of(bound[1].as_ref().unwrap(), "b")?;
    let margin = match &bound[2] {
        None => 0,
        Some(Value::Int(m)) => usize::try_from(*m).map_err(|_| {
            NativeError::value_error(format!("dot: `margin` must not be negative, got {m}"))
        })?,
        Some(other) => {
            return Err(NativeError::type_error(format!(
                "dot: `margin` must be a whole number, not {}",
                other.type_name()
            )));
        }
    };
    let mask = match &bound[3] {
        None | Some(Value::None) => None,
        Some(v) => Some(image_of(v, "mask")?),
    };
    dot(a, &b, margin, mask.as_deref())
        .map(Value::Float)
        .map_err(|e| NativeError::value_error(format!("dot: {e}")))
}

fn add_params(m: &mut ModuleDef) {
    let doc = |summary: &str| Doc {
        summary: summary.into(),
        category: "Step settings".into(),
        snippet: None,
    };
    let with_name = |mut params: Vec<ParamSpec>| {
        params.push(ParamSpec::optional("name", "None"));
        Signature::new(params)
    };
    for (function, summary) in [
        (
            "param",
            "A setting of the step: a number, decimal, bool or text.",
        ),
        ("param_class", "A class setting of the step (-1: none)."),
        ("param_channel", "A channel setting of the step."),
    ] {
        let sig = with_name(vec![ParamSpec::required("default")]);
        let call_sig = sig.clone();
        m.function(function, sig, doc(summary), move |ctx, args| {
            args.bind(&call_sig, function)?;
            let at = ctx.span.start;
            step(ctx)?.param(at)
        });
    }
    let sig = with_name(vec![
        ParamSpec::required("default"),
        ParamSpec::required("options"),
    ]);
    let call_sig = sig.clone();
    m.function(
        "param_choice",
        sig,
        doc("A setting of the step: one of a list of texts."),
        move |ctx, args| {
            args.bind(&call_sig, "param_choice")?;
            let at = ctx.span.start;
            step(ctx)?.param(at)
        },
    );
}
