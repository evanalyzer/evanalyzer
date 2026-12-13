//! # script_module
//!
//! The `evanalyzer` module a Script step's Python imports (R17):
//!
//! - one function per command (R17a, see `script_bridge`):
//!   `eva.gaussian_blur(img=None, *, kernel_size=3, ...)` adds the command
//!   to the pipeline, on `img` (default: the current image), which makes its
//!   result the current image, and returns that
//! - `use_module("Nuclei", channel=0)`: one of the project's modules
//! - `param`, `param_class`, `param_channel`, `param_choice`: the step's
//!   settings (see `script_params`)
//! - `image()`, `set_image(img)`, `show(img, label)`
//! - images: `+ - * /` with another image (Image Math)
//!
//! The script runs before any image is opened (R55): its calls are recorded
//! ([`Recorder`]), nothing is computed. So an image is a reference without
//! pixels, and everything that would need them is refused with the reason -
//! never silently true or false.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_bridge::{
    Setting, SettingValue, checked_value, command_from_settings, command_settings, entry_paths,
    function_name, setting_value,
};
use crate::algos::script::script_debug::short_value;
use crate::algos::script::script_params::{
    ParamDecl, ParamKind, ScriptValue, from_param_value, to_value,
};
use crate::algos::script::script_recorder::{
    CallPlace, ImageOperator, ImageRef, Recorder, Returned, ScriptFrame, ScriptVariable,
};
use crate::job::modules::{module_parameters, set_module_parameter, value_from_text};
use evanalyzer_cfg::core_types::ModuleParamKey;
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ModuleInstance, ParamValue};
use evanalyzer_cfg::settings::parameter_def::{ParamType, ParameterDef};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_script::{
    Args, Asked, BinOp, CallCtx, CmpOp, DebugAction, Doc, Host, ModuleDef, Modules, NativeError,
    NativeObject, ParamSpec, Pause, Signature, Value,
};
use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// The module's name.
pub(crate) const MODULE: &str = "evanalyzer";

/// The function that uses a module of the project.
pub(crate) const USE_MODULE: &str = "use_module";

/// Functions for values measured on the image: their names are taken, so
/// a later version can give them a meaning without changing a script.
pub(crate) const MEASURED_VALUES: [&str; 9] = [
    "count",
    "value",
    "mean",
    "median",
    "min",
    "max",
    "sum",
    "std",
    "percentile",
];

/// Why a script can't have what it asks for.
fn needs_the_image(what: &str) -> NativeError {
    NativeError::type_error(format!(
        "{what} needs the image's pixels - a script builds the pipeline before an image is \
         opened; put the condition into a command (e.g. Exclude Image, Classify Objects)"
    ))
}

/// An image in a script: a reference, see [`ImageRef`].
pub(crate) struct ScriptImage {
    pub(crate) image: ImageRef,
    /// The line of the call that made it; 0: the pipeline's image.
    line: u32,
}

impl NativeObject for ScriptImage {
    fn type_name(&self) -> &str {
        "Image"
    }

    fn repr(&self) -> String {
        match self.line {
            0 => "<the pipeline's image>".into(),
            line => format!("<image of line {line}>"),
        }
    }

    fn refused(&self, what: &Asked<'_>) -> Option<NativeError> {
        Some(match what {
            Asked::Truth => needs_the_image("a condition on an image"),
            Asked::Equality => needs_the_image("comparing images"),
            Asked::Attribute(name) => needs_the_image(&format!("`img.{name}`")),
        })
    }

    fn binary_op(
        &self,
        _op: BinOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        // Two images: `Host::binary_op`, which can record.
        Some(Err(NativeError::type_error(
            "an image can only be combined with another image (`a - b`, with + - * /) - for \
             numbers use a command (e.g. eva.intensity_transform)",
        )))
    }

    fn unary(&self, _op: evanalyzer_script::UnaryOp) -> Option<Result<Value, NativeError>> {
        Some(Err(NativeError::type_error(
            "an image has no sign - use a command (e.g. eva.image_math(operand=\"invert\"))",
        )))
    }

    fn compare(
        &self,
        _op: CmpOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(needs_the_image("comparing an image")))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// What a command that makes no image returns: it may be kept in a
/// variable, every other use is an error - `None` would be silently false.
struct NoResult {
    function: &'static str,
}

impl NoResult {
    fn error(&self) -> NativeError {
        NativeError::type_error(format!(
            "eva.{} gives no result to work with - it runs after the image's tiles, and a \
             script builds the pipeline before an image is opened",
            self.function
        ))
    }
}

impl NativeObject for NoResult {
    fn type_name(&self) -> &str {
        "NoResult"
    }

    fn repr(&self) -> String {
        format!("<no result of {}>", self.function)
    }

    fn refused(&self, _what: &Asked<'_>) -> Option<NativeError> {
        Some(self.error())
    }

    fn binary_op(
        &self,
        _op: BinOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(self.error()))
    }

    fn unary(&self, _op: evanalyzer_script::UnaryOp) -> Option<Result<Value, NativeError>> {
        Some(Err(self.error()))
    }

    fn compare(
        &self,
        _op: CmpOp,
        _other: &Value,
        _reflected: bool,
    ) -> Option<Result<Value, NativeError>> {
        Some(Err(self.error()))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The image `value` holds.
fn image_of(value: &Value, what: &str) -> Result<ImageRef, NativeError> {
    if let Value::Object(o) = value {
        if let Some(image) = o.as_any().downcast_ref::<ScriptImage>() {
            return Ok(image.image);
        }
        if let Some(nothing) = o.as_any().downcast_ref::<NoResult>() {
            return Err(nothing.error());
        }
    }
    Err(NativeError::type_error(format!(
        "{what} must be an image, not {}",
        value.type_name()
    )))
}

/// `img`: the image, `None` for the current one.
fn optional_image(value: Option<Value>) -> Result<Option<ImageRef>, NativeError> {
    match value {
        None | Some(Value::None) => Ok(None),
        Some(v) => image_of(&v, "img").map(Some),
    }
}

/// The modules a script can use.
#[derive(Clone)]
pub(crate) enum KnownModules {
    These(Rc<Vec<ModuleDefinition>>),
    /// Not known here (a check without the project): a use is recorded as
    /// written.
    Unknown,
}

impl KnownModules {
    /// `definitions` for the script of `settings` - copied only for one that
    /// uses modules.
    pub(crate) fn of(settings: &ScriptSettings, definitions: &[ModuleDefinition]) -> Self {
        Self::These(Rc::new(if settings.source.contains(USE_MODULE) {
            definitions.to_vec()
        } else {
            Vec::new()
        }))
    }
}

/// The variables before a line runs, per function level (the top level
/// first).
type Variables = Vec<(Rc<str>, Value)>;

/// What a script's calls go to: they're recorded.
pub(crate) struct RecordHost {
    pub(crate) recorder: Recorder,
    /// What the script printed: line and text.
    pub(crate) prints: Vec<(u32, String)>,
    /// The step's values of the script's params, by name.
    pub(crate) values: BTreeMap<String, ParamValue>,
    /// The script's params, by where their call is (`Span::start`).
    pub(crate) params: Rc<HashMap<u32, ParamDecl>>,
    pub(crate) modules: KnownModules,
    /// With a debugger: the variables at each command.
    watch: Option<Watch>,
}

#[derive(Default)]
struct Watch {
    /// Before the line each function level runs now.
    now: Vec<Variables>,
    /// Calls whose line hasn't ended: (call, level, the function's call).
    open: Vec<(usize, usize, u32)>,
}

impl Host for RecordHost {
    fn print(&mut self, text: &str, line: u32) {
        /// Kept of what a script prints: more is a loop nobody reads.
        const MAX_PRINTS: usize = 1000;
        if self.prints.len() < MAX_PRINTS {
            self.prints
                .push((line, text.strip_suffix('\n').unwrap_or(text).to_string()));
        }
    }

    /// Before each line, with a debugger only.
    fn pause(&mut self, pause: &Pause) -> DebugAction {
        self.line_starts(pause.depth, pause.call, &pause.variables);
        DebugAction::StepInto
    }

    fn finished(&mut self, globals: Vec<(Rc<str>, Value)>) {
        self.line_starts(0, 0, &globals);
    }

    /// Two images: Image Math.
    fn binary_op(
        &mut self,
        op: BinOp,
        a: &Value,
        b: &Value,
        line: u32,
        frames: &[evanalyzer_script::CallFrame],
    ) -> Option<Result<Value, NativeError>> {
        let image = |v: &Value| match v {
            Value::Object(o) => o.as_any().downcast_ref::<ScriptImage>().map(|i| i.image),
            _ => None,
        };
        let (a, b) = (image(a)?, image(b)?);
        let operator = match op {
            BinOp::Add => ImageOperator::Add,
            BinOp::Sub => ImageOperator::Subtract,
            BinOp::Mul => ImageOperator::Multiply,
            BinOp::Div => ImageOperator::Divide,
            _ => return None,
        };
        self.watch_call(frames);
        let index = self.recorder.len();
        let result = self
            .recorder
            .math(operator, a, b, call_place(line, frames))
            .map(|image| image_value(image, line))
            .map_err(NativeError::runtime_error);
        self.watched(index);
        Some(result)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl RecordHost {
    pub(crate) fn new(
        values: BTreeMap<String, ParamValue>,
        params: Rc<HashMap<u32, ParamDecl>>,
        modules: KnownModules,
        watch: bool,
    ) -> Self {
        Self {
            recorder: Recorder::default(),
            prints: Vec::new(),
            values,
            params,
            modules,
            watch: watch.then(Watch::default),
        }
    }

    /// A line of function level `level` (call `call` of it) starts: the
    /// calls recorded on the line before get its variables - what they
    /// assigned is set now.
    fn line_starts(&mut self, level: usize, call: u32, variables: &Variables) {
        let Some(watch) = &mut self.watch else { return };
        let ended: Vec<(usize, usize, u32)> = watch
            .open
            .extract_if(.., |(_, l, c)| *l > level || (*l == level && *c == call))
            .filter(|(_, l, _)| *l == level)
            .collect();
        if !ended.is_empty() {
            let shown = shown_variables(variables);
            for (index, level, _) in ended {
                self.recorder.set_variables(index, level, shown.clone());
            }
        }
        watch.now.truncate(level);
        watch.now.resize(level + 1, Vec::new());
        watch.now[level] = variables.clone();
    }

    /// The next call recorded, inside `frames`: its variables as they are
    /// before its line, until the line ends.
    fn watch_call(&mut self, frames: &[evanalyzer_script::CallFrame]) {
        let Some(watch) = &mut self.watch else { return };
        let index = self.recorder.len();
        for level in 0..=frames.len() {
            let call = level.checked_sub(1).map_or(0, |l| frames[l].call);
            watch.open.push((index, level, call));
        }
    }

    /// The variables of the call just recorded at `index`.
    fn watched(&mut self, index: usize) {
        let Some(watch) = &self.watch else { return };
        for (level, variables) in watch.now.iter().enumerate() {
            self.recorder
                .set_variables(index, level, shown_variables(variables));
        }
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
        Ok(to_value(&value))
    }
}

fn shown_variables(variables: &Variables) -> Vec<ScriptVariable> {
    variables
        .iter()
        .map(|(name, value)| ScriptVariable {
            name: name.to_string(),
            type_name: value.type_name(),
            value: short_value(evanalyzer_script::repr(value)),
            image: match value {
                Value::Object(o) => o.as_any().downcast_ref::<ScriptImage>().map(|i| i.image),
                _ => None,
            },
        })
        .collect()
}

fn call_place(line: u32, frames: &[evanalyzer_script::CallFrame]) -> CallPlace {
    CallPlace {
        line,
        frames: frames
            .iter()
            .map(|f| ScriptFrame {
                line: f.line,
                call: f.call,
                function: Arc::from(&*f.function),
            })
            .collect(),
    }
}

/// Records a call with `record`, which gets the host and the call's place.
fn record<T>(
    ctx: &mut CallCtx<'_>,
    record: impl FnOnce(&mut RecordHost, CallPlace) -> Result<T, String>,
) -> Result<T, NativeError> {
    let frames = ctx.frames().to_vec();
    let place = call_place(ctx.line(), &frames);
    let host = recording(ctx)?;
    host.watch_call(&frames);
    let index = host.recorder.len();
    let result = record(host, place).map_err(NativeError::runtime_error)?;
    host.watched(index);
    Ok(result)
}

fn image_value(image: ImageRef, line: u32) -> Value {
    Value::Object(Rc::new(ScriptImage { image, line }))
}

/// What a call returned, as the script gets it.
fn returned(returned: Returned, function: &'static str, line: u32) -> Value {
    match returned {
        Returned::Image(image) => image_value(image, line),
        Returned::Nothing => Value::Object(Rc::new(NoResult { function })),
    }
}

/// The recording, for a module function.
fn recording<'a>(ctx: &'a mut CallCtx<'_>) -> Result<&'a mut RecordHost, NativeError> {
    ctx.host::<RecordHost>()
        .ok_or_else(|| NativeError::runtime_error("no pipeline is being built"))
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
    add_modules(&mut m);
    add_images(&mut m);
    add_params(&mut m);
    add_refused(&mut m);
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
        let image = optional_image(bound.next().flatten())?;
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
        let line = ctx.line();
        let result = record(ctx, |host, place| {
            host.recorder
                .command(command, image, place)
                .map_err(|e| format!("{fname}: {e}"))
        })?;
        Ok(returned(result, fname, line))
    });
}

/// `eva.use_module("Nuclei", channel=0, ...)`.
fn add_modules(m: &mut ModuleDef) {
    let sig = || {
        Signature::new(vec![
            ParamSpec::required("module")
                .with_doc("the module's name, as in the Modules list of the project"),
            ParamSpec::optional("img", "None")
                .with_doc("the input image (default: the current image)"),
            ParamSpec {
                name: Rc::from("settings"),
                kind: evanalyzer_script::ParamKind::VarKw,
                default: None,
                doc: "the module's settings, by name".into(),
            },
        ])
    };
    m.function(
        USE_MODULE,
        sig(),
        Doc {
            summary: "Runs one of the project's modules, with its settings as keywords.".into(),
            category: "Modules".into(),
            snippet: None,
        },
        move |ctx, args| {
            let mut bound = args.bind(&sig(), USE_MODULE)?.into_iter();
            let name = bound.next().flatten().unwrap_or(Value::None);
            let name = name.as_str().ok_or_else(|| {
                NativeError::type_error(format!(
                    "use_module: the module's name must be a text, not {}",
                    name.type_name()
                ))
            })?;
            let image = optional_image(bound.next().flatten())?;
            let mut settings = Vec::new();
            if let Some(Value::Dict(given)) = bound.next().flatten() {
                for (key, value) in given.borrow().map.values() {
                    let key = key.as_str().unwrap_or_default().to_string();
                    let value = setting_value(value).map_err(|e| {
                        NativeError::value_error(format!("use_module: setting `{key}`: {e}"))
                    })?;
                    settings.push((key, value));
                }
            }
            let modules = recording(ctx)?.modules.clone();
            let instance = match &modules {
                KnownModules::These(definitions) => module_use(definitions, name, settings),
                KnownModules::Unknown => unknown_module_use(name, settings),
            }
            .map_err(|e| NativeError::value_error(format!("use_module: {e}")))?;
            let line = ctx.line();
            let result = record(ctx, |host, place| {
                host.recorder.module(instance, image, place)
            })?;
            Ok(returned(result, USE_MODULE, line))
        },
    );
}

/// The use of module `name` of `definitions` with `settings`.
fn module_use(
    definitions: &[ModuleDefinition],
    name: &str,
    settings: Vec<(String, SettingValue)>,
) -> Result<ModuleInstance, String> {
    let known = |d: &&ModuleDefinition| d.key == name;
    let definition = definitions
        .iter()
        .find(known)
        .or_else(|| definitions.iter().find(|d| d.meta.name == name))
        .ok_or_else(|| {
            let names: Vec<&str> = definitions.iter().map(|d| d.meta.name.as_str()).collect();
            if names.is_empty() {
                format!("no module `{name}` - the project has no modules")
            } else {
                format!(
                    "no module `{name}` in the project; it has: {}",
                    names.join(", ")
                )
            }
        })?;
    let mut instance = ModuleInstance {
        key: definition.key.clone(),
        values: Default::default(),
    };
    for (keyword, value) in settings {
        let parameters = module_parameters(&instance, definitions).map_err(|e| e.to_string())?;
        let parameter = parameters
            .iter()
            .find(|p| p.name == keyword)
            .ok_or_else(|| {
                let names: Vec<&str> = parameters.iter().map(|p| p.name.as_str()).collect();
                if names.is_empty() {
                    format!("module `{name}` has no settings, got `{keyword}`")
                } else {
                    format!(
                        "module `{name}` has no setting `{keyword}`; it has: {}",
                        names.join(", ")
                    )
                }
            })?;
        let SettingValue::Text(text) = value else {
            return Err(format!("setting `{keyword}` takes a plain value"));
        };
        let text =
            checked_value(parameter, &text).map_err(|e| format!("setting `{keyword}`: {e}"))?;
        set_module_parameter(
            &mut instance,
            definitions,
            &ModuleParamKey::from(keyword.as_str()),
            &text,
        )
        .map_err(|e| format!("setting `{keyword}`: {e}"))?;
    }
    Ok(instance)
}

/// [`module_use`] where the modules aren't known.
fn unknown_module_use(
    name: &str,
    settings: Vec<(String, SettingValue)>,
) -> Result<ModuleInstance, String> {
    let mut instance = ModuleInstance {
        key: name.to_string(),
        values: Default::default(),
    };
    for (keyword, value) in settings {
        let SettingValue::Text(text) = value else {
            return Err(format!("setting `{keyword}` takes a plain value"));
        };
        instance.values.insert(
            ModuleParamKey::from(keyword.as_str()),
            value_from_text(&text),
        );
    }
    Ok(instance)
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
        doc("The current image: what the next command works on."),
        |ctx, args| {
            args.bind(&Signature::new(vec![]), "image")?;
            let line = ctx.line();
            let image = recording(ctx)?.recorder.current();
            let line = if image == ImageRef::START { 0 } else { line };
            Ok(image_value(image, line))
        },
    );
    let one_image = || Signature::new(vec![ParamSpec::required("img")]);
    m.function(
        "set_image",
        one_image(),
        doc("Makes an earlier image the current one, the input of the next command."),
        move |ctx, args| {
            let mut a = args.bind(&one_image(), "set_image")?;
            let image = image_of(&a.swap_remove(0).unwrap_or(Value::None), "img")?;
            record(ctx, |host, place| host.recorder.set_image(image, place))?;
            Ok(Value::None)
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
            let image = image_of(a[0].as_ref().unwrap_or(&Value::None), "img")?;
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
            record(ctx, |host, place| host.recorder.show(image, label, place))?;
            Ok(Value::None)
        },
    );
}

/// Functions that only say why there's no such thing (yet): hidden from
/// the command table.
fn add_refused(m: &mut ModuleDef) {
    let mut add = |name: &'static str, why: Box<dyn Fn() -> NativeError>| {
        m.function(
            name,
            Signature::any(),
            Doc {
                category: REFUSED.into(),
                ..Doc::default()
            },
            move |_ctx, _args| Err(why()),
        );
    };
    for name in MEASURED_VALUES {
        add(
            name,
            Box::new(move || {
                NativeError::new(
                    evanalyzer_script::ExcKind::NotImplementedError,
                    format!(
                        "eva.{name}: measured values aren't supported yet - put the condition \
                         into a command (e.g. Exclude Image, Classify Objects)"
                    ),
                )
            }),
        );
    }
    for name in ["instance_count", "dot"] {
        add(
            name,
            Box::new(move || needs_the_image(&format!("eva.{name}"))),
        );
    }
    add(
        "channel",
        Box::new(|| {
            NativeError::type_error("use eva.load_channel(channel=...) - it returns the image too")
        }),
    );
}

/// The category of the functions [`add_refused`] adds.
pub(crate) const REFUSED: &str = "Refused";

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
            recording(ctx)?.param(at)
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
            recording(ctx)?.param(at)
        },
    );
}
