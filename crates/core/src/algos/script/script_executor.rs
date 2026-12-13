//! # script_executor
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_bridge::{
    Setting, apply_checked, check_command, citations, command_from_settings, command_key,
    command_settings, compare_param_names, entry_paths, literal_setting,
};
use crate::algos::script::script_module::{self, MODULE, StepHost};
use crate::algos::script::script_params::{self, PARAM_FUNCTIONS, ParamDecl, ScriptValue};
use crate::algos::{ExecutionScope, GlobalPipelineCache, ImageAlgorithm, PipelineContext};
use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors, ObjectClass};
use evanalyzer_cfg::settings::modules::ParamValue;
use evanalyzer_cfg::settings::parameter_def::ParamType;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_script::{
    CallSite, FatalKind, Lit, Modules, Program, Reference, RunOptions, ScriptErrorKind,
};
use log::debug;
use macros::CommandsMeta;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// Runs a user-written Python script as a pipeline step.
///
/// The script imports the `evanalyzer` module: one function per pipeline
/// command (`eva.gaussian_blur(img, kernel_size=5)`), the current image
/// (`eva.image()`, `eva.set_image(img)`), the image's channels
/// (`eva.channel(0)`), the object count (`eva.instance_count()`) and the
/// step's own settings (`rounds = eva.param(10)`). `print(...)` writes to
/// the log.
///
/// # Examples
///
/// ```python
/// import evanalyzer as eva
///
/// img = eva.image()
/// print(f"Hello world from a {img.width}x{img.height} tile")
/// img = eva.gaussian_blur(img, kernel_size=5)
/// ```
#[derive(CommandsMeta)]
#[cmdsmeta(category = "utility")]
pub struct Script {
    /// Script source code
    #[cmdsmeta(
        script,
        default = String::from("import evanalyzer as eva\n\nimg = eva.image()\nprint(f\"Hello world from a {img.width}x{img.height} tile\")\n")
    )]
    pub source: String,

    /// The values set for the script's params, by name - only those that
    /// differ from the default the script gives. The script declares its
    /// params (`max_rounds = eva.param(10)`); a value for a name it doesn't
    /// declare is ignored.
    #[cmdsmeta(optional, visibility = Hidden)]
    pub values: BTreeMap<String, ParamValue>,
}

impl ImageAlgorithm for Script {
    /// Runs the script once for the current tile.
    ///
    /// # Errors
    /// [`InternalErrors::Generic`] with the line when the script doesn't
    /// pass the check, fails at runtime or exceeds the limits;
    /// [`InternalErrors::Cancelled`] when the analysis was cancelled.
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        let compiled = compiled(&self.source)?;
        // Line breakpoints only in a preview (docs/breakpoints_plan.md).
        let options = match ctx.script_debug.as_deref() {
            Some(debug) => RunOptions {
                breakpoints: debug.lines.clone(),
                step_first: debug.step_first,
                ..RunOptions::default()
            },
            None => RunOptions::default(),
        };
        let mut lent = LentHost::lend(
            ctx,
            cache,
            compiled.object_classes(&self.values),
            self.values.clone(),
            compiled.params.clone(),
        );
        let result =
            MODULES.with(|modules| compiled.program.run(&mut lent.host, modules, &options));
        let cancelled = lent.host.is_cancelled();
        drop(lent);
        match result {
            Ok(()) => Ok(()),
            // Cancelled, or stopped in the debugger (R49).
            Err(e)
                if cancelled
                    || matches!(
                        e.kind,
                        ScriptErrorKind::Fatal(FatalKind::Cancelled | FatalKind::Stopped)
                    ) =>
            {
                Err(InternalErrors::Cancelled)
            }
            Err(e) => Err(InternalErrors::Generic(format!("Script error: {e}"))),
        }
    }

    fn name(&self) -> &'static str {
        "Script"
    }

    /// Itself and the commands the script runs, each with the settings the
    /// script writes for it (its defaults where they are computed).
    fn cite(&self) -> Vec<&'static CitationMetadata> {
        let mut cites = vec![&CitationMetadata::DANMAYR];
        if let Ok(compiled) = compiled(&self.source) {
            for cite in &compiled.cites {
                if !cites.iter().any(|c| std::ptr::eq(*c, *cite)) {
                    cites.push(cite);
                }
            }
        }
        cites
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }

    /// Each command run by the script prepares its own workspace.
    fn scratch_is_workspace(&self) -> bool {
        false
    }
}

/// The params of `source` (see [`script_params`]).
///
/// # Errors
/// The script doesn't pass the check (a param call too) - with its line.
pub fn declared_script_params(source: &str) -> Result<Vec<ParamDecl>, String> {
    match compiled(source) {
        Ok(c) => Ok(c.decls.clone()),
        Err(InternalErrors::Generic(e)) => {
            Err(e.strip_prefix("Script error: ").unwrap_or(&e).to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// One function of the `evanalyzer` module, as the script editor's command
/// table shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptFunctionDoc {
    /// The module it belongs to: `evanalyzer`, `math` or `statistics`.
    pub module: String,
    /// The Python name (`gaussian_blur`).
    pub name: String,
    /// The pipeline command it runs.
    pub command_key: Option<&'static str>,
    /// What the table lists: the command's name, else the function's.
    pub title: String,
    /// "Commands", "Images", "Objects", "Step settings", "Math" or
    /// "Statistics".
    pub category: String,
    /// A command's own category ("Preprocess", ...); empty otherwise.
    pub group: String,
    /// `gaussian_blur(img=None, *, kernel_size=3)`.
    pub signature: String,
    pub summary: String,
    /// Each parameter with its default (`kernel_size=3`) and its doc.
    pub params: Vec<(String, String)>,
}

/// Every function a pipeline script can call on `evanalyzer`, in the
/// module's order (commands that can't run per tile are left out), then
/// those of `math` and `statistics`.
pub fn script_functions() -> Vec<ScriptFunctionDoc> {
    MODULES.with(|modules| {
        module_functions(
            modules,
            &[
                (MODULE, None),
                ("math", Some("Math")),
                ("statistics", Some("Statistics")),
            ],
        )
    })
}

/// The functions of `sections`' modules in `modules`, in each module's
/// order: (module, the table's section for all its functions). A `None`
/// section is the `evanalyzer` module: its commands (those that run per
/// tile) under "Commands", the others by their own category.
pub fn module_functions(
    modules: &evanalyzer_script::Modules,
    sections: &[(&str, Option<&str>)],
) -> Vec<ScriptFunctionDoc> {
    use evanalyzer_cfg::settings::pipeline_command::all_command_meta;
    use evanalyzer_script::{Member, ParamKind};
    let meta = all_command_meta();
    {
        let mut out = Vec::new();
        for &(module_name, section) in sections {
            let Some(module) = modules.get(module_name) else {
                continue;
            };
            for (name, member) in &module.members {
                let Member::Function(f) = member else {
                    continue;
                };
                let key = if section.is_some() || module_name != MODULE {
                    None
                } else {
                    command_key(name)
                };
                if key.is_some_and(|k| check_command(k).is_err()) {
                    continue;
                }
                let mut parts = Vec::new();
                let mut star = false;
                let mut params = Vec::new();
                for p in &f.sig.params {
                    let shown = match (&p.kind, &p.default) {
                        (ParamKind::VarArgs, _) => format!("*{}", p.name),
                        (ParamKind::VarKw, _) => format!("**{}", p.name),
                        (_, Some(d)) => format!("{}={d}", p.name),
                        (_, None) => p.name.to_string(),
                    };
                    if p.kind == ParamKind::KeywordOnly && !star {
                        parts.push("*".to_string());
                    }
                    star |= matches!(p.kind, ParamKind::KeywordOnly | ParamKind::VarArgs);
                    parts.push(shown.clone());
                    params.push((shown, p.doc.clone()));
                }
                let command = key.and_then(PipelineCommand::default_for_key);
                let (title, summary) = match &command {
                    Some(cmd) => (
                        cmd.name().to_string(),
                        meta.iter()
                            .find(|m| m.name == cmd.name())
                            .map_or(String::new(), |m| m.summary.to_string()),
                    ),
                    None => (name.to_string(), f.doc.summary.clone()),
                };
                let (category, group) = match (section, &command) {
                    (Some(s), _) => (s.to_string(), String::new()),
                    (None, Some(_)) => ("Commands".to_string(), f.doc.category.clone()),
                    (None, None) => (f.doc.category.clone(), String::new()),
                };
                out.push(ScriptFunctionDoc {
                    module: module_name.to_string(),
                    name: name.to_string(),
                    command_key: key,
                    title,
                    category,
                    group,
                    signature: format!("{name}({})", parts.join(", ")),
                    summary,
                    params,
                });
            }
        }
        out
    }
}

/// One problem the check finds in a script, as the script editor marks it.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptProblem {
    /// Byte range in the source.
    pub start: usize,
    pub end: usize,
    /// 1-based.
    pub line: usize,
    pub message: String,
    /// Valid Python that the app does not run (real Python would).
    pub unsupported: bool,
    /// The name meant ("did you mean ...?"), for a quick fix.
    pub suggestion: Option<String>,
}

impl ScriptProblem {
    fn at(span: evanalyzer_script::Span, message: String) -> Self {
        Self {
            start: span.start as usize,
            end: span.end as usize,
            line: span.line as usize,
            message,
            unsupported: false,
            suggestion: None,
        }
    }
}

/// The check's diagnostics as the editor marks them.
fn diagnostic_problems(diags: &[evanalyzer_script::Diagnostic]) -> Problems {
    diags
        .iter()
        .map(|d| {
            let mut msg = d.message.clone();
            if let Some(s) = &d.suggestion {
                msg.push_str(&format!(" - did you mean '{s}'?"));
            }
            ScriptProblem {
                unsupported: d.kind == evanalyzer_script::DiagnosticKind::Unsupported,
                suggestion: d.suggestion.clone(),
                ..ScriptProblem::at(d.span, msg)
            }
        })
        .collect()
}

/// The problems of `source` with `modules` - the language's check only, no
/// pipeline rules (an export script's).
pub fn script_problems_with(
    source: &str,
    modules: &evanalyzer_script::Modules,
) -> Vec<ScriptProblem> {
    diagnostic_problems(&evanalyzer_script::check(source, modules))
}

/// Every problem in `source`, in the order the check finds them (empty: it
/// is fine) - what the script editor marks while typing.
pub fn script_problems(source: &str) -> Vec<ScriptProblem> {
    check_script(source).err().unwrap_or_default()
}

/// `command`'s settings as the editor shows them: the generated ones, and
/// for a Script step one per param of its script (`values.<name>`, see
/// [`script_params`]). Module parameters bind to these too.
pub fn command_parameters(
    command: &evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
) -> Vec<evanalyzer_cfg::settings::parameter_def::ParameterDef> {
    let mut parameters = command.to_parameters();
    if let evanalyzer_cfg::settings::pipeline_command::PipelineCommand::Script(settings) = command
        && let Ok(decls) = declared_script_params(&settings.source)
    {
        parameters.extend(script_params::script_parameters(&decls, &settings.values));
    }
    parameters
}

/// Sets setting `path` of `command` from `text`, as the editor reports it -
/// [`command_parameters`]' counterpart (a Script step's `values.<name>`
/// too). A value the setting doesn't take leaves it as it is.
pub fn apply_command_param(
    command: &mut evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
    path: &str,
    text: &str,
) {
    if let evanalyzer_cfg::settings::pipeline_command::PipelineCommand::Script(settings) = command
        && let Some(name) = path.strip_prefix("values.")
    {
        if let Ok(decls) = declared_script_params(&settings.source)
            && let Err(e) =
                script_params::set_script_value(&decls, &mut settings.values, name, text)
        {
            debug!("script param {name}: {e}");
        }
        return;
    }
    command.apply_param_change(path, text);
}

/// Compiled scripts kept per thread; a pipeline rarely has more than a few.
const COMPILED_CACHE_SIZE: usize = 16;

thread_local! {
    /// The `evanalyzer` module, built once per thread that runs a script.
    static MODULES: Modules = script_module::modules();
    /// Scripts compiled on this thread, by source text.
    pub(crate) static COMPILED: RefCell<HashMap<String, Rc<Compiled>>> = RefCell::new(HashMap::new());
}

/// A checked script with what is read from it without running it.
pub(crate) struct Compiled {
    pub(crate) program: Program,
    pub(crate) decls: Vec<ParamDecl>,
    /// The params by where their call is.
    pub(crate) params: Rc<HashMap<u32, ParamDecl>>,
    pub(crate) cites: Vec<&'static CitationMetadata>,
    /// The classes the commands use as the script writes them - without
    /// those of its class params (a step's value decides them).
    classes: Vec<ObjectClass>,
}

impl Compiled {
    /// Every class the script of a step with `values` uses, its module's
    /// own (from class params) too; none is `Unset` or listed twice.
    fn object_classes(&self, values: &BTreeMap<String, ParamValue>) -> Vec<ObjectClass> {
        let mut classes = self.classes.clone();
        for decl in &self.decls {
            if let ScriptValue::Class(class) = script_params::current(decl, values)
                && class != ObjectClass::Unset
                && !classes.contains(&class)
            {
                classes.push(class);
            }
        }
        classes
    }
}

/// The classes a Script step uses; none while its script has problems.
fn script_classes(settings: &ScriptSettings) -> Vec<ObjectClass> {
    compiled(&settings.source)
        .map(|c| c.object_classes(&settings.values))
        .unwrap_or_default()
}

/// The project classes `command` uses, as
/// [`PipelineCommand::object_classes`] - for a Script step those its script
/// uses.
pub fn command_classes(command: &PipelineCommand) -> Vec<ObjectClass> {
    let PipelineCommand::Script(settings) = command else {
        return command.object_classes();
    };
    let mut classes = script_classes(settings);
    classes.retain(|c| !matches!(c, ObjectClass::Local(_)) && *c != ObjectClass::BACKGROUND);
    classes
}

/// The module's own classes `command` uses, as
/// [`PipelineCommand::local_classes`] - for a Script step those its class
/// params are set to.
pub fn command_local_classes(command: &PipelineCommand) -> Vec<ObjectClass> {
    let PipelineCommand::Script(settings) = command else {
        return command.local_classes();
    };
    let mut classes = script_classes(settings);
    classes.retain(|c| matches!(c, ObjectClass::Local(_)));
    classes
}

fn compiled(source: &str) -> Result<Rc<Compiled>, InternalErrors> {
    if let Some(c) = COMPILED.with_borrow(|c| c.get(source).cloned()) {
        return Ok(c);
    }
    let compiled = Rc::new(check_script(source).map_err(|problems| {
        let text: Vec<String> = problems
            .iter()
            .map(|p| format!("line {}: {}", p.line, p.message))
            .collect();
        InternalErrors::Generic(format!("Script error: {}", text.join("; ")))
    })?);
    COMPILED.with_borrow_mut(|c| {
        if c.len() >= COMPILED_CACHE_SIZE {
            c.clear();
        }
        c.insert(source.to_string(), compiled.clone());
    });
    Ok(compiled)
}

type Problems = Vec<ScriptProblem>;

/// Compiles `source` and checks what the pipeline must know before it runs:
/// every command it names can run per tile (R51) with the settings it
/// writes literally, and its params.
pub(crate) fn check_script(source: &str) -> Result<Compiled, Problems> {
    let program = MODULES
        .with(|m| evanalyzer_script::compile(source, m))
        .map_err(|diags| diagnostic_problems(&diags))?;
    let mut problems = Problems::new();
    let mut decls: Vec<ParamDecl> = Vec::new();
    let mut params = HashMap::new();
    let mut cites: Vec<&'static CitationMetadata> = Vec::new();
    let mut calls: Vec<(&str, &Reference)> = Vec::new();
    for r in program.references().iter().filter(|r| &*r.module == MODULE) {
        let at = |msg: String| ScriptProblem::at(r.span, msg);
        if PARAM_FUNCTIONS.contains(&&*r.member) {
            // Without a call: `from evanalyzer import param`.
            let Some(call) = &r.call else { continue };
            match script_params::declaration(&r.member, call) {
                Ok(decl) if decls.iter().any(|d| d.name == decl.name) => {
                    problems.push(at(format!("param `{}` is declared twice", decl.name)));
                }
                Ok(decl) => {
                    params.insert(r.span.start, decl.clone());
                    decls.push(decl);
                }
                Err(e) => problems.push(at(e)),
            }
        } else if let Some(key) = command_key(&r.member) {
            if let Err(e) = check_command(key) {
                problems.push(at(e));
                continue;
            }
            let command = match literal_command(key, r) {
                Ok(c) => c,
                Err((span, e)) => {
                    problems.push(ScriptProblem::at(span, format!("{}: {e}", r.member)));
                    continue;
                }
            };
            if let Some(problem) = image_problem(r) {
                problems.push(problem);
                continue;
            }
            calls.push((key, r));
            for cite in citations(command) {
                if !cites.iter().any(|c| std::ptr::eq(*c, cite)) {
                    cites.push(cite);
                }
            }
        }
    }
    // Once every class param is known - one may be declared further down.
    let class_params: HashSet<&str> = program
        .references()
        .iter()
        .filter(|r| &*r.module == MODULE && &*r.member == "param_class")
        .filter_map(|r| r.call.as_ref()?.target.as_deref())
        .collect();
    let mut classes: Vec<ObjectClass> = Vec::new();
    for (key, r) in calls {
        match call_classes(key, r, &program, &class_params) {
            Ok(used) => {
                for class in used {
                    if !classes.contains(&class) {
                        classes.push(class);
                    }
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    if !problems.is_empty() {
        problems.sort_by_key(|p| p.start);
        return Err(problems);
    }
    Ok(Compiled {
        program,
        decls,
        params: Rc::new(params),
        cites,
        classes,
    })
}

/// A call given something that is no image as its image (`img="None"`).
fn image_problem(r: &Reference) -> Option<ScriptProblem> {
    let call = r.call.as_ref()?;
    let (given, span) = match call.keywords.iter().find(|k| &*k.0 == "img") {
        Some((_, lit, span)) => (lit, *span),
        None => (call.args.first()?, r.span),
    };
    let what = match given {
        // `None`: the current image.
        Lit::None | Lit::Name(_) | Lit::Other => return None,
        Lit::Str(_) => "a text",
        Lit::Bool(_) | Lit::Int(_) | Lit::Float(_) => "a number",
        Lit::List(_) | Lit::Tuple(_) | Lit::Dict(_) => "a list",
    };
    Some(ScriptProblem::at(
        span,
        format!(
            "{}: img must be an image, not {what} - leave it out for the current image",
            r.member
        ),
    ))
}

/// Stand-ins for a class only known when the script runs, and for one a
/// class param gives: set like any class, then found (or not) among those
/// the command uses - so a computed setting that is no class is no problem.
const COMPUTED_CLASS: i64 = 3_999_999_999;
const PARAM_CLASS: i64 = 3_999_999_998;

/// The classes the call `r` of command `key` uses, without those of class
/// params. What isn't seen here (settings from a `**dict`, a class behind
/// a computed choice) is refused when the call runs.
///
/// # Errors
/// A class that is computed: the pipeline has to know it before it runs.
fn call_classes(
    key: &str,
    r: &Reference,
    program: &Program,
    class_params: &HashSet<&str>,
) -> Result<Vec<ObjectClass>, ScriptProblem> {
    let Some(mut command) = PipelineCommand::default_for_key(key) else {
        return Ok(Vec::new());
    };
    let Some(call) = &r.call else {
        return Ok(command.object_classes());
    };
    // Most commands have no class at all.
    let settings = command_settings(&command);
    let has_class = |s: &Setting| {
        matches!(
            s.def.param_type,
            ParamType::ObjClass
                | ParamType::SegClass
                | ParamType::MultiObjClass
                | ParamType::MultiSegClass
                | ParamType::Group
        )
    };
    if !settings.iter().any(has_class) {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for (keyword, lit, _) in &call.keywords {
        if let Some(s) = settings.iter().find(|s| *s.keyword == **keyword)
            && let Some(Ok(value)) = literal_setting(&with_stand_ins(lit, program, class_params))
        {
            entry_paths(&s.path, value, &mut paths);
        }
    }
    paths.sort_by(|a, b| compare_param_names(&a.0, &b.0));
    for (path, value) in &paths {
        // A wrong value is `literal_command`'s to report.
        let _ = apply_checked(&mut command, path, value);
    }
    let mut classes = command.object_classes();
    if classes.contains(&ObjectClass::Global(COMPUTED_CLASS as u32)) {
        let computed = call.keywords.iter().find(|(keyword, lit, _)| {
            settings
                .iter()
                .any(|s| *s.keyword == **keyword && has_class(s))
                && holds_computed(&with_stand_ins(lit, program, class_params))
        });
        return Err(ScriptProblem::at(
            computed.map_or(r.span, |k| k.2),
            format!(
                "{}: the class must be known before the script runs - write its number, or \
                 assign it from a param (`cells = eva.param_class(1)`)",
                r.member
            ),
        ));
    }
    classes.retain(|c| *c != ObjectClass::Global(PARAM_CLASS as u32));
    Ok(classes)
}

/// `lit` with its names replaced by what they stand for: a constant's value,
/// [`PARAM_CLASS`], else [`COMPUTED_CLASS`].
fn with_stand_ins(lit: &Lit, program: &Program, class_params: &HashSet<&str>) -> Lit {
    let inner = |l: &Lit| with_stand_ins(l, program, class_params);
    match lit {
        Lit::Name(n) if class_params.contains(&**n) => Lit::Int(PARAM_CLASS),
        Lit::Name(n) => program
            .constant(n)
            .cloned()
            .unwrap_or(Lit::Int(COMPUTED_CLASS)),
        Lit::Other => Lit::Int(COMPUTED_CLASS),
        Lit::List(items) => Lit::List(items.iter().map(inner).collect()),
        Lit::Tuple(items) => Lit::Tuple(items.iter().map(inner).collect()),
        Lit::Dict(items) => Lit::Dict(items.iter().map(|(k, v)| (inner(k), inner(v))).collect()),
        known => known.clone(),
    }
}

fn holds_computed(lit: &Lit) -> bool {
    match lit {
        Lit::Int(n) => *n == COMPUTED_CLASS,
        Lit::List(items) | Lit::Tuple(items) => items.iter().any(holds_computed),
        Lit::Dict(items) => items.iter().any(|(_, v)| holds_computed(v)),
        _ => false,
    }
}

/// Command `key` with the settings a call writes literally - with its
/// defaults when one of them is computed at run time (a setting may
/// depend on it). Errors with the place of the setting.
fn literal_command(
    key: &str,
    r: &Reference,
) -> Result<PipelineCommand, (evanalyzer_script::Span, String)> {
    let default = || {
        PipelineCommand::default_for_key(key).ok_or((r.span, format!("unknown command `{key}`")))
    };
    let Some(call) = r.call.as_deref().filter(|c| !c.has_splat) else {
        return default();
    };
    // The image is no setting: `img=img` hides no wrong setting.
    let mut call = call.clone();
    call.keywords.retain(|(keyword, ..)| &**keyword != "img");
    let Some(literal) = literal_settings(&call) else {
        return default();
    };
    let settings = command_settings(&default()?);
    let mut paths = Vec::new();
    for (keyword, value, span) in literal {
        let value = value.map_err(|e| (span, format!("setting `{keyword}`: {e}")))?;
        // An unknown keyword is the static check's to report.
        if let Some(s) = settings.iter().find(|s| *s.keyword == *keyword) {
            entry_paths(&s.path, value, &mut paths);
        }
    }
    command_from_settings(key, paths).map_err(|e| (call.span, e))
}

pub(crate) type LiteralSettings<'a> = Vec<(
    &'a str,
    Result<crate::algos::script::script_bridge::SettingValue, String>,
    evanalyzer_script::Span,
)>;

/// Every keyword argument of `call` as a setting value; `None` when one of
/// them is computed.
pub(crate) fn literal_settings(call: &CallSite) -> Option<LiteralSettings<'_>> {
    call.keywords
        .iter()
        .map(|(k, lit, span)| literal_setting(lit).map(|v| (&**k, v, *span)))
        .collect()
}

/// Lends the step's context and cache to a [`StepHost`] for one script run
/// and puts them back when dropped - after errors and panics too.
struct LentHost<'a> {
    ctx: &'a mut PipelineContext,
    cache: &'a mut GlobalPipelineCache,
    host: StepHost,
}

impl<'a> LentHost<'a> {
    fn lend(
        ctx: &'a mut PipelineContext,
        cache: &'a mut GlobalPipelineCache,
        classes: Vec<ObjectClass>,
        values: BTreeMap<String, ParamValue>,
        params: Rc<HashMap<u32, ParamDecl>>,
    ) -> Self {
        let host = StepHost {
            ctx: ctx.take(),
            cache: std::mem::take(cache),
            classes,
            values,
            params,
        };
        Self { ctx, cache, host }
    }
}

impl Drop for LentHost<'_> {
    fn drop(&mut self) {
        std::mem::swap(self.ctx, &mut self.host.ctx);
        std::mem::swap(self.cache, &mut self.host.cache);
    }
}
