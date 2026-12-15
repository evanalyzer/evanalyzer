//! # script_executor
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-10
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::script::script_bridge::{
    citations, command_from_settings, entry_paths, literal_setting,
};
use crate::algos::script::script_module::{
    self, KnownModules, MODULE, REFUSED, RecordHost, USE_MODULE,
};
use crate::algos::script::script_params::{self, PARAM_FUNCTIONS, ParamDecl};
use crate::algos::script::script_recorder::{Recorder, Work};
use crate::algos::{ExecutionScope, GlobalPipelineCache, ImageAlgorithm, PipelineContext};
use evanalyzer_cfg::core_types::{CitationMetadata, InternalErrors, MemoryId, ObjectClass};
use evanalyzer_cfg::settings::modules::{ModuleDefinition, ParamValue};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::ScriptSettings;
use evanalyzer_cfg::settings::script_names::{command_key, command_settings};
use evanalyzer_script::{
    CallSite, FatalKind, Lit, Modules, Program, Reference, RunOptions, ScriptErrorKind,
};
use log::debug;
use macros::CommandsMeta;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// Builds a part of the pipeline with a Python script.
///
/// The script runs once, before any image is opened, and its commands
/// (`eva.gaussian_blur(kernel_size=5)`) take the step's place in the
/// pipeline - with the loops, conditions and calculations of Python around
/// them, and the step's own settings (`size = eva.param(5)`). They run as
/// fast as the same steps. An image stands for what a command makes of it;
/// its pixels and what is measured on it aren't known to the script.
///
/// # Examples
///
/// ```python
/// import evanalyzer as eva
///
/// size = eva.param(3)
/// img = eva.gaussian_blur(kernel_size=size)
/// background = eva.gaussian_blur(kernel_size=size * 5)
/// img - background
/// ```
#[derive(CommandsMeta)]
#[cmdsmeta(category = "utility")]
pub struct Script {
    /// Script source code
    #[cmdsmeta(
        script,
        default = String::from("import evanalyzer as eva\n\nsize = eva.param(3)\neva.gaussian_blur(kernel_size=size)\n")
    )]
    pub source: String,

    /// The values set for the script's params, by name - only those that
    /// differ from the default the script gives. The script declares its
    /// params (`max_rounds = eva.param(10)`); a value for a name it doesn't
    /// declare is ignored.
    #[cmdsmeta(optional, visibility = Hidden)]
    pub values: BTreeMap<String, ParamValue>,
}

/// Only for what every command has (its name, its citations): a job runs
/// the commands the script records instead (`job::modules::expand_step`).
impl ImageAlgorithm for Script {
    /// # Errors
    /// Always: a script runs when the pipeline is built, not on an image.
    fn execute(
        &self,
        _ctx: &mut PipelineContext,
        _cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        Err(InternalErrors::Internal(
            "a Script step was not replaced by its commands".into(),
        ))
    }

    fn name(&self) -> &'static str {
        "Script"
    }

    /// Itself and the commands it records (not those of modules it uses).
    fn cite(&self) -> Vec<&'static CitationMetadata> {
        let mut cites = vec![&CitationMetadata::DANMAYR];
        let found = script_use(&ScriptSettings {
            source: self.source.clone(),
            values: self.values.clone(),
        });
        for cite in &found.cites {
            if !cites.iter().any(|c| std::ptr::eq(*c, *cite)) {
                cites.push(cite);
            }
        }
        cites
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }
}

/// What a script did when it ran: the calls recorded and what it printed.
pub(crate) struct Recording {
    pub(crate) recorder: Recorder,
    /// Line and text.
    pub(crate) prints: Vec<(u32, String)>,
}

/// Runs the script of a Script step once and records its commands. `watch`:
/// with the variables at each (for a debugger).
///
/// # Errors
/// What the check finds, or the line that failed.
pub(crate) fn record_script(
    settings: &ScriptSettings,
    modules: KnownModules,
    watch: bool,
) -> Result<Recording, Vec<ScriptProblem>> {
    let compiled = compiled_or_problems(&settings.source)?;
    let mut host = RecordHost::new(
        settings.values.clone(),
        compiled.params.clone(),
        modules,
        watch,
    );
    let options = RunOptions {
        step_first: watch,
        report_globals: watch,
        ..RunOptions::default()
    };
    let result = MODULES.with(|m| compiled.program.run(&mut host, m, &options));
    if let Err(e) = result {
        let message = match e.kind {
            ScriptErrorKind::Fatal(FatalKind::OperationLimit) => {
                "the script runs too long - a loop without end?".to_string()
            }
            ScriptErrorKind::Fatal(FatalKind::MemoryLimit) => format!(
                "the script's lists and texts need more than {} MB - a list that never stops growing?",
                options.limits.max_memory.unwrap_or(0) >> 20
            ),
            // `raise ValueError()`
            _ if e.message.is_empty() => {
                let text = e.to_string();
                text.split_once(": ").map_or(text.clone(), |t| t.1.into())
            }
            _ => e.message,
        };
        return Err(vec![ScriptProblem::on_line(
            &settings.source,
            e.line as usize,
            message,
        )]);
    }
    Ok(Recording {
        recorder: host.recorder,
        prints: host.prints,
    })
}

/// `problems` as one error.
pub(crate) fn script_error(problems: &[ScriptProblem]) -> InternalErrors {
    let text: Vec<String> = problems
        .iter()
        .map(|p| format!("line {}: {}", p.line, p.message))
        .collect();
    InternalErrors::InvalidArgument(format!("Script error: {}", text.join("; ")))
}

/// The params of `source` (see [`script_params`]).
///
/// # Errors
/// The script doesn't pass the check (a param call too) - with its line.
pub fn declared_script_params(source: &str) -> Result<Vec<ParamDecl>, String> {
    compiled_or_problems(source)
        .map(|c| c.decls.clone())
        .map_err(|problems| {
            let text: Vec<String> = problems
                .iter()
                .map(|p| format!("line {}: {}", p.line, p.message))
                .collect();
            text.join("; ")
        })
}

pub use evanalyzer_script::ScriptType;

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
    /// "Commands", "Modules", "Images", "Step settings", "Math" or
    /// "Statistics".
    pub category: String,
    /// A command's own category ("Preprocess", ...); empty otherwise.
    pub group: String,
    /// `gaussian_blur(img=None, *, kernel_size=3)`.
    pub signature: String,
    pub summary: String,
    /// Each parameter with its default (`kernel_size=3`) and its doc.
    pub params: Vec<(String, String)>,
    /// A method or attribute of this type of object (`module` is empty
    /// then); an attribute's signature is its name alone.
    pub of: Option<ScriptType>,
    /// The type of object it gives, when that is always the same.
    pub gives: Option<ScriptType>,
}

/// The methods and attributes of the objects pandas and matplotlib give
/// (`DataFrame`, `Axes`, ...), for the script editor's suggestions.
pub fn script_type_members() -> Vec<ScriptFunctionDoc> {
    evanalyzer_script::type_members()
        .into_iter()
        .map(|m| ScriptFunctionDoc {
            module: String::new(),
            name: m.name,
            command_key: None,
            title: m.of.label().to_string(),
            category: m.of.label().to_string(),
            group: String::new(),
            signature: m.signature,
            summary: m.summary.to_string(),
            params: Vec::new(),
            of: Some(m.of),
            gives: m.gives,
        })
        .collect()
}

/// Every function a pipeline script can call on `evanalyzer`, in the
/// module's order, then those of `math` and `statistics`.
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
/// section is the `evanalyzer` module: its commands under "Commands", the
/// others by their own category.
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
                if f.doc.category == REFUSED {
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
                    of: None,
                    gives: evanalyzer_script::function_gives(module_name, name),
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

    /// A problem of line `line` (1-based) of `source` as a whole.
    fn on_line(source: &str, line: usize, message: String) -> Self {
        let line = line.max(1);
        let start: usize = source
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum();
        let text = source[start..].lines().next().unwrap_or("");
        let indent = text.len() - text.trim_start().len();
        Self {
            start: start + indent,
            end: start + text.trim_end().len().max(indent),
            line,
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
/// is fine), where the project isn't known: the check, then the script runs
/// with its params' defaults (a module it uses isn't looked at).
pub fn script_problems(source: &str) -> Vec<ScriptProblem> {
    let settings = ScriptSettings {
        source: source.to_string(),
        values: Default::default(),
    };
    record_script(&settings, KnownModules::Unknown, false)
        .err()
        .unwrap_or_default()
}

/// `command`'s settings as the editor shows them: the generated ones (sizes with
/// the range of their unit), and for a Script step one per param of its script (`values.<name>`, see
/// [`script_params`]). Module parameters bind to these too.
pub fn command_parameters(
    command: &evanalyzer_cfg::settings::pipeline_command::PipelineCommand,
) -> Vec<evanalyzer_cfg::settings::parameter_def::ParameterDef> {
    let mut parameters = command.to_parameters();
    crate::utils::size_units::fit_ranges(&mut parameters);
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
}

/// What the commands a script records use.
#[derive(Default)]
struct ScriptUse {
    /// Their classes, the module's own too; none is `Unset` or listed
    /// twice.
    classes: Vec<ObjectClass>,
    cites: Vec<&'static CitationMetadata>,
    /// The commands and module uses in the order they run, with those that
    /// keep images.
    works: Vec<Work>,
}

thread_local! {
    /// [`script_use`] of the scripts asked for last, by source and values:
    /// the editor asks for the same few again and again.
    static USES: RefCell<HashMap<String, Rc<ScriptUse>>> = RefCell::new(HashMap::new());
}

/// What the commands of a Script step use; nothing while its script has
/// problems. What is inside a module it uses isn't in here.
fn script_use(settings: &ScriptSettings) -> Rc<ScriptUse> {
    let key = format!("{:?}\n{}", settings.values, settings.source);
    if let Some(found) = USES.with_borrow(|u| u.get(&key).cloned()) {
        return found;
    }
    let mut found = ScriptUse::default();
    if let Ok(recording) = record_script(settings, KnownModules::Unknown, false) {
        for command in recording.recorder.commands() {
            let Work::Command(command) = command else {
                continue;
            };
            for class in command
                .object_classes()
                .into_iter()
                .chain(command.local_classes())
            {
                if class != ObjectClass::Unset && !found.classes.contains(&class) {
                    found.classes.push(class);
                }
            }
            for cite in citations(command.clone()) {
                if !found.cites.iter().any(|c| std::ptr::eq(*c, cite)) {
                    found.cites.push(cite);
                }
            }
        }
        found.works = works_of(recording.recorder);
    }
    let found = Rc::new(found);
    USES.with_borrow_mut(|u| {
        if u.len() >= COMPILED_CACHE_SIZE {
            u.clear();
        }
        u.insert(key, found.clone());
    });
    found
}

/// The commands and module uses (of `modules`, the project's) the script of
/// a Script step records, in the order they run; none while it has
/// problems. For what the commands are: the memory slots of kept images
/// aren't those of a run.
pub fn script_works(settings: &ScriptSettings, modules: &[ModuleDefinition]) -> Vec<Work> {
    if !settings.source.contains(USE_MODULE) {
        return script_use(settings).works.clone();
    }
    record_script(settings, KnownModules::of(settings, modules), false)
        .map(|recording| works_of(recording.recorder))
        .unwrap_or_default()
}

fn works_of(recorder: Recorder) -> Vec<Work> {
    recorder
        .finish(false, || MemoryId::PipelineContext(0))
        .into_iter()
        .map(|c| c.work)
        .collect()
}

/// The project classes `command` uses, as
/// [`PipelineCommand::object_classes`] - for a Script step those its script
/// uses.
pub fn command_classes(command: &PipelineCommand) -> Vec<ObjectClass> {
    let PipelineCommand::Script(settings) = command else {
        return command.object_classes();
    };
    let mut classes = script_use(settings).classes.clone();
    classes.retain(|c| !matches!(c, ObjectClass::Local(_)) && *c != ObjectClass::BACKGROUND);
    classes
}

/// The module's own classes `command` uses, as
/// [`PipelineCommand::local_classes`] - for a Script step those its script
/// uses.
pub fn command_local_classes(command: &PipelineCommand) -> Vec<ObjectClass> {
    let PipelineCommand::Script(settings) = command else {
        return command.local_classes();
    };
    let mut classes = script_use(settings).classes.clone();
    classes.retain(|c| matches!(c, ObjectClass::Local(_)));
    classes
}

fn compiled_or_problems(source: &str) -> Result<Rc<Compiled>, Problems> {
    if let Some(c) = COMPILED.with_borrow(|c| c.get(source).cloned()) {
        return Ok(c);
    }
    let compiled = Rc::new(check_script(source)?);
    COMPILED.with_borrow_mut(|c| {
        if c.len() >= COMPILED_CACHE_SIZE {
            c.clear();
        }
        c.insert(source.to_string(), compiled.clone());
    });
    Ok(compiled)
}

type Problems = Vec<ScriptProblem>;

/// Compiles `source` and checks what can be seen without running it: its
/// params, and every command with the settings written literally - all
/// problems at once, also on lines the script would not get to.
pub(crate) fn check_script(source: &str) -> Result<Compiled, Problems> {
    let program = MODULES
        .with(|m| evanalyzer_script::compile(source, m))
        .map_err(|diags| diagnostic_problems(&diags))?;
    let mut problems = Problems::new();
    let mut decls: Vec<ParamDecl> = Vec::new();
    let mut params = HashMap::new();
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
            if let Err((span, e)) = literal_command(key, r) {
                problems.push(ScriptProblem::at(span, format!("{}: {e}", r.member)));
                continue;
            }
            problems.extend(image_problem(r));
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
