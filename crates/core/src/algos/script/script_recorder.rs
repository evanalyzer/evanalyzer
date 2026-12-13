//! # script_recorder
//!
//! What a script calls, written down as the pipeline it builds (R55,
//! docs/python_scripting_plan.md): the script runs once, before any image is
//! opened, and each command it calls is recorded instead of run.
//!
//! An image is a reference ([`ImageRef`]: "the image after that call"), never
//! pixels. A pipeline works on its current image, so a call on another one
//! needs it kept: [`Recorder::finish`] puts a Store after the command that
//! made the image and a Load before the call that uses it, and says after
//! which command the slot is free again - the list is straight, so the last
//! use is known exactly.
//!
//! No interpreter types in here: the `evanalyzer` module of a Script step
//! (`script_module`) is a thin layer on it, and so can be other languages'
//! bindings.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::algos::ExecutionScope;
use crate::job::algos_from_config::into_pipeline_step;
use crate::job::pipeline_step::PipelineStep;
use crate::pipeline::pipeline_cache::KeptSource;
use evanalyzer_cfg::core_types::{ImageAddress, MemoryId};
use evanalyzer_cfg::settings::modules::ModuleInstance;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::{
    ImageCacheSettings, ImageMathSettings, MathImageCacheImageCacheModeSettings,
    MathImageMathOperandSettings, ObjectGrowRegionsGrowChannelSettings,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Most commands one Script step may record: a runaway loop ends here.
pub const MAX_RECORDED_COMMANDS: usize = 10_000;

/// An image of the recorded pipeline: the one after a call, or
/// [`ImageRef::START`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageRef(u32);

impl ImageRef {
    /// The pipeline's image where the script starts.
    pub const START: ImageRef = ImageRef(0);
}

/// When a command runs: every tile command of a pipeline before its
/// whole-image commands, dataset commands once after all images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommandPhase {
    Tile,
    WholeImage,
    Dataset,
}

/// When `command` runs.
///
/// # Errors
/// The command can't be built from its settings.
pub fn command_phase(command: &PipelineCommand) -> Result<CommandPhase, String> {
    Ok(phase_and_image(command)?.0)
}

/// When `command` runs, and the image it reads if it's a whole-image
/// command that reads one of the pipeline's.
fn phase_and_image(
    command: &PipelineCommand,
) -> Result<(CommandPhase, Option<KeptSource>), String> {
    Ok(
        match into_pipeline_step(command.clone()).map_err(|e| e.to_string())? {
            PipelineStep::Dataset(_) => (CommandPhase::Dataset, None),
            PipelineStep::Image(algo) => match algo.execution_scope() {
                ExecutionScope::Tile => (CommandPhase::Tile, None),
                ExecutionScope::WholeImage => (CommandPhase::WholeImage, algo.kept_image()),
            },
        },
    )
}

/// One of the script's own functions a call was made in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptFrame {
    /// The line the function was called from.
    pub line: u32,
    /// Which call it is - two calls from one line differ.
    pub call: u32,
    pub function: Arc<str>,
}

/// Where in the script a call is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CallPlace {
    pub line: u32,
    /// The functions around it, outermost first (empty at the top level).
    pub frames: Vec<ScriptFrame>,
}

impl CallPlace {
    pub fn line(line: u32) -> Self {
        Self {
            line,
            frames: Vec::new(),
        }
    }
}

/// A variable of the script when a command was recorded - for the debugger.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptVariable {
    pub name: String,
    pub type_name: String,
    /// Its value as Python writes it, cut when long.
    pub value: String,
    /// The image it stands for.
    pub image: Option<ImageRef>,
}

/// `+ - * /` between two images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl ImageOperator {
    fn operand(self) -> MathImageMathOperandSettings {
        match self {
            Self::Add => MathImageMathOperandSettings::Add,
            Self::Subtract => MathImageMathOperandSettings::Subtract,
            Self::Multiply => MathImageMathOperandSettings::Multiply,
            Self::Divide => MathImageMathOperandSettings::Divide,
        }
    }
}

/// What a recorded command runs.
#[derive(Debug, Clone)]
pub enum Work {
    Command(PipelineCommand),
    /// A module use, expanded like a module step.
    Module(ModuleInstance),
}

/// What a call gives the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returned {
    Image(ImageRef),
    /// A whole-image or dataset command: it makes no image.
    Nothing,
}

#[derive(Debug)]
enum Action {
    Run {
        work: Work,
        phase: CommandPhase,
        /// The image it works on; `None`: it reads none.
        input: Option<ImageRef>,
        /// The image it makes the current one.
        output: Option<ImageRef>,
    },
    Math {
        operator: ImageOperator,
        a: ImageRef,
        b: ImageRef,
        output: ImageRef,
    },
    /// `set_image`.
    MakeCurrent(ImageRef),
    Show {
        image: ImageRef,
        label: String,
    },
}

#[derive(Debug)]
struct Call {
    action: Action,
    place: Arc<CallPlace>,
    /// Per function level (the top level first) its variables.
    variables: Vec<Vec<ScriptVariable>>,
}

/// Writes down what a script calls.
#[derive(Debug)]
pub struct Recorder {
    calls: Vec<Call>,
    current: ImageRef,
    images: u32,
    /// Commands recorded (`show` is none).
    commands: usize,
    /// The measurement IDs used, lower-case.
    ids: BTreeSet<String>,
}

impl Default for Recorder {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            current: ImageRef::START,
            images: 0,
            commands: 0,
            ids: BTreeSet::new(),
        }
    }
}

impl Recorder {
    /// The image the next command works on.
    pub fn current(&self) -> ImageRef {
        self.current
    }

    /// Gives a measurement command without an ID one in the order of the
    /// script ("threshold_script_01") - a step gets its when it's added. Its
    /// own pattern, so it is no step's.
    fn name_measurement(&mut self, command: &mut PipelineCommand) {
        let Some(prefix) = command.measurement_id_prefix() else {
            return;
        };
        let ids = &mut self.ids;
        if let Some(id) = command.measurement_id_mut() {
            if id.trim().is_empty() {
                *id = (1..)
                    .map(|n| format!("{prefix}_script_{n:02}"))
                    .find(|id| !ids.contains(id))
                    .expect("a free number");
            }
            ids.insert(id.to_lowercase());
        }
    }

    /// Records `command`, on `image` (`None`: the current one).
    ///
    /// # Errors
    /// Its settings don't work; it takes no image but got one; it is a
    /// Script step; too many commands.
    pub fn command(
        &mut self,
        mut command: PipelineCommand,
        image: Option<ImageRef>,
        place: CallPlace,
    ) -> Result<Returned, String> {
        if matches!(command, PipelineCommand::Script(_)) {
            return Err("a script can't contain a Script step".into());
        }
        let (phase, reads) = phase_and_image(&command)?;
        let one_of_them = "it got an image (`img=`) and a setting that picks one - give one of \
                           them";
        let input = match (phase, image, reads) {
            (CommandPhase::Tile, image, _) | (_, image, Some(KeptSource::PipelineStep)) => {
                Some(image.unwrap_or(self.current))
            }
            (_, None, _) => None,
            (CommandPhase::Dataset, ..) => {
                return Err(
                    "it runs once after all images and takes no image - leave out `img=`".into(),
                );
            }
            (CommandPhase::WholeImage, Some(_), Some(KeptSource::Memory(_))) => {
                return Err(one_of_them.into());
            }
            (CommandPhase::WholeImage, Some(_), None) => {
                return Err(match command {
                    // Set to an image channel.
                    PipelineCommand::GrowRegions(_) => one_of_them.into(),
                    _ => "it works on the image's objects and takes no image - leave out `img=`"
                        .into(),
                });
            }
        };
        self.name_measurement(&mut command);
        let output = (phase == CommandPhase::Tile).then(|| self.next_image());
        self.add_run(Work::Command(command), phase, input, output, place)
    }

    /// Records a module use, on `image` (`None`: the current one).
    ///
    /// # Errors
    /// Too many commands.
    pub fn module(
        &mut self,
        instance: ModuleInstance,
        image: Option<ImageRef>,
        place: CallPlace,
    ) -> Result<Returned, String> {
        let input = image.unwrap_or(self.current);
        let output = self.next_image();
        self.add_run(
            Work::Module(instance),
            CommandPhase::Tile,
            Some(input),
            Some(output),
            place,
        )
    }

    /// Records `a operator b` (Image Math); the result is the current image.
    ///
    /// # Errors
    /// Too many commands.
    pub fn math(
        &mut self,
        operator: ImageOperator,
        a: ImageRef,
        b: ImageRef,
        place: CallPlace,
    ) -> Result<ImageRef, String> {
        self.count()?;
        let output = self.next_image();
        self.current = output;
        self.add(
            Action::Math {
                operator,
                a,
                b,
                output,
            },
            place,
        );
        Ok(output)
    }

    /// Makes `image` the one the next command works on.
    ///
    /// # Errors
    /// Too many commands.
    pub fn set_image(&mut self, image: ImageRef, place: CallPlace) -> Result<(), String> {
        self.count()?;
        self.current = image;
        self.add(Action::MakeCurrent(image), place);
        Ok(())
    }

    /// Records that the preview shows `image` here.
    ///
    /// # Errors
    /// Too many of them.
    pub fn show(&mut self, image: ImageRef, label: String, place: CallPlace) -> Result<(), String> {
        self.count()?;
        self.add(Action::Show { image, label }, place);
        Ok(())
    }

    /// The commands and modules the script called, in order (the Image Math
    /// of `a - b` is none of them).
    pub fn commands(&self) -> impl Iterator<Item = &Work> {
        self.calls.iter().filter_map(|c| match &c.action {
            Action::Run { work, .. } => Some(work),
            _ => None,
        })
    }

    /// Every call that runs a command, in order: its line, when it runs and
    /// what it is (`None`: the Image Math of `a - b`).
    pub(crate) fn runs(&self) -> impl Iterator<Item = (u32, CommandPhase, Option<&Work>)> {
        self.calls.iter().filter_map(|c| match &c.action {
            Action::Run { work, phase, .. } => Some((c.place.line, *phase, Some(work))),
            Action::Math { .. } => Some((c.place.line, CommandPhase::Tile, None)),
            Action::MakeCurrent(_) | Action::Show { .. } => None,
        })
    }

    /// How many calls are recorded; the index the next one gets.
    pub fn len(&self) -> usize {
        self.calls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    /// Sets the variables of call `index`, per function level.
    pub fn set_variables(&mut self, index: usize, level: usize, variables: Vec<ScriptVariable>) {
        if let Some(call) = self.calls.get_mut(index) {
            if call.variables.len() <= level {
                call.variables.resize(level + 1, Vec::new());
            }
            call.variables[level] = variables;
        }
    }

    fn next_image(&mut self) -> ImageRef {
        self.images += 1;
        ImageRef(self.images)
    }

    fn count(&mut self) -> Result<(), String> {
        self.commands += 1;
        if self.commands > MAX_RECORDED_COMMANDS {
            return Err(format!(
                "the script runs more than {MAX_RECORDED_COMMANDS} commands - a loop without end?"
            ));
        }
        Ok(())
    }

    fn add_run(
        &mut self,
        work: Work,
        phase: CommandPhase,
        input: Option<ImageRef>,
        output: Option<ImageRef>,
        place: CallPlace,
    ) -> Result<Returned, String> {
        self.count()?;
        if let Some(output) = output {
            self.current = output;
        }
        self.add(
            Action::Run {
                work,
                phase,
                input,
                output,
            },
            place,
        );
        Ok(output.map_or(Returned::Nothing, Returned::Image))
    }

    fn add(&mut self, action: Action, place: CallPlace) {
        self.calls.push(Call {
            action,
            place: Arc::new(place),
            variables: Vec::new(),
        });
    }

    /// The commands recorded, with those that keep images around them.
    /// `slot` hands out a memory slot per kept image; `shows`: `show` calls
    /// keep their image (a preview's) - else they count for nothing.
    pub fn finish(self, shows: bool, mut slot: impl FnMut() -> MemoryId) -> Vec<RecordedCommand> {
        let last_use = self.last_uses(shows);
        let mut out = Finished {
            commands: Vec::with_capacity(self.calls.len()),
            slots: last_use.keys().map(|image| (*image, slot())).collect(),
            last_use,
            live: BTreeSet::new(),
            current: ImageRef::START,
            call: 0,
        };
        if let Some(first) = self.calls.first() {
            out.store(
                ImageRef::START,
                &Arc::new(CallPlace::line(first.place.line)),
            );
        }
        for (i, call) in self.calls.into_iter().enumerate() {
            out.call = i;
            let place = call.place;
            match call.action {
                Action::Run {
                    work,
                    phase,
                    input: Some(image),
                    output: Some(output),
                } => {
                    out.load(image, &place);
                    out.run(work, phase, output, &place, call.variables);
                }
                // A whole-image command: the image it reads is kept, the
                // current one stays.
                Action::Run {
                    mut work,
                    phase,
                    input,
                    output: _,
                } => {
                    if let Some(image) = input
                        && image != out.current
                        && let Work::Command(command) = &mut work
                    {
                        set_kept_memory(command, out.slots[&image]);
                    }
                    let current = out.current;
                    out.run(work, phase, current, &place, call.variables);
                    if let Some(image) = input {
                        out.free(image);
                    }
                }
                Action::Math {
                    operator,
                    a,
                    b,
                    output,
                } => {
                    // The current image stays where it is, the other one
                    // is read from its slot.
                    let swap = b == out.current && a != b;
                    let second = if swap {
                        a
                    } else {
                        out.load_for(a, a != b, &place);
                        b
                    };
                    let command = PipelineCommand::ImageMath(ImageMathSettings {
                        operand: operator.operand(),
                        second_image_address: ImageAddress::Memory(out.slots[&second]),
                        swap_operands: swap,
                    });
                    out.run(
                        Work::Command(command),
                        CommandPhase::Tile,
                        output,
                        &place,
                        call.variables,
                    );
                    out.free(second);
                }
                Action::MakeCurrent(image) => {
                    if image != out.current {
                        let load = out.cache(MathImageCacheImageCacheModeSettings::Load, image);
                        out.run(load, CommandPhase::Tile, image, &place, call.variables);
                        out.free(image);
                    }
                }
                Action::Show { image, label } => {
                    if shows {
                        if !out.commands.iter().any(|c| c.phase == CommandPhase::Tile) {
                            // A tile command to show it after: one that
                            // does nothing.
                            let keep = PipelineCommand::ImageCache(ImageCacheSettings {
                                mode: MathImageCacheImageCacheModeSettings::Store,
                                address: ImageAddress::Memory(slot()),
                            });
                            out.push(Work::Command(keep), CommandPhase::Tile, &place);
                        }
                        let image_at = out.source(image).unwrap_or(RecordedImage::CURRENT);
                        // Whole-image commands don't change the tile's image:
                        // what the last tile command left is shown.
                        let tile = out
                            .commands
                            .iter_mut()
                            .rfind(|c| c.phase == CommandPhase::Tile);
                        if let Some(command) = tile {
                            command.after.push(After::Show {
                                image: image_at,
                                line: place.line,
                                label,
                            });
                        }
                        if image != out.current {
                            out.free(image);
                        }
                    }
                }
            }
        }
        out.commands
    }

    /// The last call each image is read from a slot by - those that aren't
    /// the current one when used.
    fn last_uses(&self, shows: bool) -> BTreeMap<ImageRef, usize> {
        let mut last = BTreeMap::new();
        let mut current = ImageRef::START;
        for (i, call) in self.calls.iter().enumerate() {
            let mut used = |image: ImageRef, current: ImageRef| {
                if image != current {
                    last.insert(image, i);
                }
            };
            match &call.action {
                Action::Run { input, output, .. } => {
                    if let Some(image) = input {
                        used(*image, current);
                    }
                    current = output.unwrap_or(current);
                }
                Action::Math { a, b, output, .. } => {
                    if *a == current && *b == current {
                        // `a - a`: one of them from a slot.
                        last.insert(*a, i);
                    } else {
                        used(*a, current);
                        used(*b, current);
                    }
                    current = *output;
                }
                Action::MakeCurrent(image) => {
                    used(*image, current);
                    current = *image;
                }
                Action::Show { image, .. } => {
                    if shows {
                        used(*image, current);
                    }
                }
            }
        }
        last
    }
}

/// Where an image is when a command has run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordedImage {
    /// `None`: it's the pipeline's current image.
    pub slot: Option<MemoryId>,
}

impl RecordedImage {
    pub const CURRENT: RecordedImage = RecordedImage { slot: None };
}

/// What happens in the tile pass after a recorded command.
#[derive(Debug, Clone, PartialEq)]
pub enum After {
    /// The image in this slot isn't read any more.
    Free(MemoryId),
    /// The preview keeps this image (`show`).
    Show {
        image: RecordedImage,
        line: u32,
        label: String,
    },
}

/// A variable of the script after a command, with where its image is
/// (`None`: no image, or one nothing reads later - it isn't kept).
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedVariable {
    pub name: String,
    pub type_name: String,
    pub value: String,
    pub image: Option<RecordedImage>,
}

/// One command of the recorded pipeline.
#[derive(Debug, Clone)]
pub struct RecordedCommand {
    pub work: Work,
    pub phase: CommandPhase,
    pub place: Arc<CallPlace>,
    /// The command the script called - `false` for a Store or Load around it.
    pub is_call: bool,
    /// Per function level (the top level first) the variables after it; with
    /// a debugger only.
    pub variables: Vec<Vec<RecordedVariable>>,
    pub after: Vec<After>,
}

/// The list [`Recorder::finish`] builds.
struct Finished {
    commands: Vec<RecordedCommand>,
    /// The slot of each image read while it isn't the current one.
    slots: BTreeMap<ImageRef, MemoryId>,
    last_use: BTreeMap<ImageRef, usize>,
    /// The images in their slots now.
    live: BTreeSet<ImageRef>,
    current: ImageRef,
    /// The call being written.
    call: usize,
}

impl Finished {
    fn push(&mut self, work: Work, phase: CommandPhase, place: &Arc<CallPlace>) {
        self.commands.push(RecordedCommand {
            work,
            phase,
            place: place.clone(),
            is_call: false,
            variables: Vec::new(),
            after: Vec::new(),
        });
    }

    /// The command the script called; `output` is the current image then.
    fn run(
        &mut self,
        work: Work,
        phase: CommandPhase,
        output: ImageRef,
        place: &Arc<CallPlace>,
        variables: Vec<Vec<ScriptVariable>>,
    ) {
        self.push(work, phase, place);
        let new = output != self.current;
        self.current = output;
        let variables = variables
            .into_iter()
            .map(|level| {
                level
                    .into_iter()
                    .map(|v| RecordedVariable {
                        image: v.image.and_then(|image| self.source(image)),
                        name: v.name,
                        type_name: v.type_name,
                        value: v.value,
                    })
                    .collect()
            })
            .collect();
        if let Some(last) = self.commands.last_mut() {
            last.is_call = true;
            last.variables = variables;
        }
        if new && !self.live.contains(&output) {
            self.store(output, place);
        }
    }

    /// Where `image` is now; `None`: nowhere.
    fn source(&self, image: ImageRef) -> Option<RecordedImage> {
        if image == self.current {
            return Some(RecordedImage::CURRENT);
        }
        self.live.contains(&image).then(|| RecordedImage {
            slot: Some(self.slots[&image]),
        })
    }

    fn cache(&self, mode: MathImageCacheImageCacheModeSettings, image: ImageRef) -> Work {
        Work::Command(PipelineCommand::ImageCache(ImageCacheSettings {
            mode,
            address: ImageAddress::Memory(self.slots[&image]),
        }))
    }

    /// Keeps `image` - the current one - if a later call reads it.
    fn store(&mut self, image: ImageRef, place: &Arc<CallPlace>) {
        if self.slots.contains_key(&image) {
            let store = self.cache(MathImageCacheImageCacheModeSettings::Store, image);
            self.push(store, CommandPhase::Tile, place);
            self.live.insert(image);
        }
    }

    /// Makes `image` the current one for the command that follows.
    fn load(&mut self, image: ImageRef, place: &Arc<CallPlace>) {
        self.load_for(image, true, place);
    }

    /// [`Self::load`]; `free`: its slot may go then.
    fn load_for(&mut self, image: ImageRef, free: bool, place: &Arc<CallPlace>) {
        if image == self.current {
            return;
        }
        let load = self.cache(MathImageCacheImageCacheModeSettings::Load, image);
        self.push(load, CommandPhase::Tile, place);
        self.current = image;
        if free {
            self.free(image);
        }
    }

    /// Frees `image`'s slot if this call is the last that reads it.
    fn free(&mut self, image: ImageRef) {
        if self.last_use.get(&image) == Some(&self.call) && self.live.remove(&image) {
            let slot = self.slots[&image];
            self.after(After::Free(slot));
        }
    }

    fn after(&mut self, after: After) {
        if let Some(last) = self.commands.last_mut() {
            last.after.push(after);
        }
    }
}

/// Points `command`, which reads the pipeline's image of its step, at the
/// memory slot another image is in.
fn set_kept_memory(command: &mut PipelineCommand, slot: MemoryId) {
    if let PipelineCommand::GrowRegions(s) = command {
        s.growth_channel = ObjectGrowRegionsGrowChannelSettings::Memory(slot);
    }
}
