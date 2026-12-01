//! # deep_learning
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-27
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! The training panel's Deep-Learning tab (mode 2): what the project's
//! annotations give for the chosen classes (counts, readiness), the model
//! file to fine-tune, and the training itself - a network trained by the
//! backend and saved into the project's models folder as `.safetensors`.

use super::AiLearningController;
use crate::{AiLearningState, DeepLearningSlint};
use evanalyzer_app::annotations::ObjectMetricSettingsExt;
use evanalyzer_app::project::ImageEntryExt;
use evanalyzer_app::project::ImageListExt;
use evanalyzer_app::training::HeldBackCountExt;
use evanalyzer_app::training::{
    ModelDestination, NetworkTrainingRequest, TrainedArtifact, TrainingImages,
};
use evanalyzer_cfg::core_types::{
    HeldBackCount, InternalErrors, ObjectClass, TrainingProgressEvent, TrainingStats,
};
use evanalyzer_cfg::settings::deep_learning_settings::{
    AugmentationSettings, CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION, DeepLearningClassSettings,
    DeepLearningDevice, DeepLearningModelKind, DeepLearningSettings, NetworkTrainingSettings,
    TrainingSetSettings, ValidationSettings,
};
use evanalyzer_cfg::settings::images_settings::TrainingRole;
use evanalyzer_cfg::settings::meta_data::MetaData;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_cfg::settings::project_settings::ProjectSettings;
use log::{info, warn};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::path::PathBuf;
use std::sync::Arc;

/// Below this many spots a network learns little (the panel warns).
const FEW_SPOTS: usize = 20;

/// A set of the LEARN FROM list: indexes into the project's classes and
/// the image channels (-1: none chosen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DlSet {
    pub(super) class: i32,
    pub(super) channel: i32,
    /// Read only when the tab uses a reference channel.
    pub(super) reference: i32,
}

impl From<&crate::DlSetSlint> for DlSet {
    fn from(row: &crate::DlSetSlint) -> Self {
        Self {
            class: row.class,
            channel: row.channel,
            reference: row.reference,
        }
    }
}

/// A set of a trained network: the class it finds and the channels it
/// reads.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TrainedSet {
    pub(super) spot_class: ObjectClass,
    pub(super) spot_channel: i32,
    pub(super) reference_channel: Option<i32>,
    /// "Spots CY5 · CY5" - names its pipeline when there are several.
    pub(super) label: String,
}

/// A network trained and saved: its file and its sets - for "Add to
/// pipeline".
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TrainedSpotNet {
    pub(super) model: PathBuf,
    pub(super) sets: Vec<TrainedSet>,
}

/// One epoch's losses for the curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct EpochPoint {
    pub(super) train: f32,
    pub(super) held_back: Option<f32>,
}

/// The curve of `values` (one per epoch) as path commands in a 100 x 100
/// view: epoch 0 at the left, `total` epochs across, 0 at the bottom and
/// `max` at the top. Empty for no values.
pub(super) fn curve(values: impl Iterator<Item = f32>, total: usize, max: f32) -> String {
    let across = total.saturating_sub(1).max(1) as f32;
    let top = if max > 0.0 { max } else { 1.0 };
    values
        .enumerate()
        .map(|(i, v)| {
            let (x, y) = (
                i as f32 / across * 100.0,
                100.0 - (v / top).clamp(0.0, 1.0) * 100.0,
            );
            format!("{} {x:.2} {y:.2}", if i == 0 { "M" } else { "L" })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the project's annotations give for one set's class.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct SetCounts {
    /// Annotations of the class: its spots.
    pub(super) spots: usize,
    /// Those of them drawn as a shape (not with the Spot tool): a spot at
    /// their centre.
    pub(super) shapes: usize,
    /// Images with at least one of them.
    pub(super) spot_images: usize,
    /// Spots on an image with training areas but in none of them.
    pub(super) spots_outside: usize,
}

impl SetCounts {
    /// The spots the training uses: those not outside every area.
    pub(super) fn used(&self) -> usize {
        self.spots - self.spots_outside
    }
}

/// What the project's annotations give for the tab's classes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct DlCounts {
    /// All sets together (see [`SetCounts`]); `spot_images`: images with a
    /// spot of any set.
    pub(super) spots: usize,
    pub(super) shapes: usize,
    pub(super) spot_images: usize,
    pub(super) spots_outside: usize,
    /// Each set's, in list order.
    pub(super) sets: Vec<SetCounts>,
    /// Training areas, and the images with one.
    pub(super) areas: usize,
    pub(super) area_images: usize,
    pub(super) validation_areas: usize,
    /// The images learned from, those of them without a spot of any set
    /// (learned as having none) and the images only checked on.
    pub(super) training_images: usize,
    pub(super) empty_images: usize,
    pub(super) validation_images: usize,
}

/// Whether `spot`'s centre lies in the annotation `area` (its mask).
fn inside(spot: &ObjectMetricSettings, area: &ObjectMetricSettings) -> bool {
    let [x, y] = spot.centre().map(|c| c as u32);
    let [x0, y0, x1, y1] = area.bbox;
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let index = ((y - y0) * (x1 - x0 + 1) + (x - x0)) as usize;
    area.mask_data.get(index).is_some_and(|bit| *bit)
}

/// The counts the tab shows for each set's class (`objects`, in list
/// order; `None`: not chosen) / `area` / `validation` over the `chosen`
/// images, each in the series it is trained in (annotations excluded from
/// training left out). A validation image's spots are only checked on: not
/// counted.
pub(super) fn count(
    project: &ProjectSettings,
    objects: &[Option<ObjectClass>],
    area: Option<ObjectClass>,
    validation: Option<ObjectClass>,
    chosen: Option<&TrainingImages>,
) -> DlCounts {
    let mut counts = DlCounts {
        sets: vec![SetCounts::default(); objects.len()],
        ..DlCounts::default()
    };
    let Some(chosen) = chosen else {
        return counts;
    };
    for (path, entry) in project.images.list.iter() {
        match chosen.role(path, entry) {
            None => continue,
            Some(TrainingRole::Validation) => {
                counts.validation_images += 1;
                continue;
            }
            Some(TrainingRole::Training) => counts.training_images += 1,
        }
        let Some(series) = entry
            .series
            .get(&entry.active_series(&project.images.settings))
        else {
            counts.empty_images += 1;
            continue;
        };
        let used: Vec<&ObjectMetricSettings> = series
            .objects
            .iter()
            .filter(|o| !o.exclude_from_training)
            .collect();
        let of = |class: Option<ObjectClass>| {
            used.iter()
                .copied()
                .filter(move |o| class.is_some_and(|c| o.object_class.contains(&c)))
        };
        let areas: Vec<&ObjectMetricSettings> = of(area).collect();
        counts.areas += areas.len();
        counts.validation_areas += of(validation).count();
        counts.area_images += usize::from(!areas.is_empty());
        let mut any_spot = false;
        for (set, &class) in counts.sets.iter_mut().zip(objects) {
            let spots: Vec<&ObjectMetricSettings> = of(class).collect();
            set.spots += spots.len();
            set.shapes += spots.iter().filter(|s| !s.is_point()).count();
            if !areas.is_empty() {
                set.spots_outside += spots
                    .iter()
                    .filter(|s| {
                        !areas.iter().any(|a| {
                            a.z_stack == s.z_stack && a.t_stack == s.t_stack && inside(s, a)
                        })
                    })
                    .count();
            }
            set.spot_images += usize::from(!spots.is_empty());
            any_spot |= !spots.is_empty();
        }
        counts.spot_images += usize::from(any_spot);
        counts.empty_images += usize::from(!any_spot);
    }
    counts.spots = counts.sets.iter().map(|s| s.spots).sum();
    counts.shapes = counts.sets.iter().map(|s| s.shapes).sum();
    counts.spots_outside = counts.sets.iter().map(|s| s.spots_outside).sum();
    counts
}

/// The IMAGES section's warning: training images without a spot.
pub(super) fn empty_warning(counts: &DlCounts) -> String {
    match counts.empty_images {
        0 => String::new(),
        n => format!(
            "{} without spots – learned as having none. Mark {} spots, or set {} to “No”.",
            plural(n, "training image", "training images"),
            if n == 1 { "its" } else { "their" },
            if n == 1 { "it" } else { "them" }
        ),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The tab's texts: under the LEARN FROM list, under the area class,
/// under the validation choice.
pub(super) fn texts(
    counts: &DlCounts,
    dl: &DeepLearningSlint,
    sets: &[DlSet],
) -> (String, String, String) {
    let shapes = match counts.shapes {
        0 => String::new(),
        n => format!(
            " ({} as a spot at {} centre)",
            plural(n, "drawn shape", "drawn shapes"),
            if n == 1 { "its" } else { "their" }
        ),
    };
    let objects = if sets.len() > 1 {
        if sets.iter().any(|s| s.class < 0) {
            "Choose the class of every set.".to_string()
        } else {
            format!(
                "Each set is one class marked on its channel{shapes}. All sets train one model \
                 together – it learns what a spot looks like on every channel."
            )
        }
    } else if sets.iter().all(|s| s.class < 0) {
        "Choose the class whose spots it learns.".to_string()
    } else if counts.spots == 0 {
        "No spots of this class yet – mark them with the Spot tool (X).".to_string()
    } else {
        format!(
            "{} on {}{shapes} – mark more with the Spot tool (X).",
            plural(counts.spots, "spot", "spots"),
            plural(counts.spot_images, "image", "images")
        )
    };
    let area = if dl.area_class < 0 {
        "No area class – every image counts as fully marked.".to_string()
    } else if counts.areas == 0 {
        "No areas of this class yet – every image counts as fully marked.".to_string()
    } else {
        let mut text = format!(
            "{} on {}.",
            plural(counts.areas, "area", "areas"),
            plural(counts.area_images, "image", "images")
        );
        if counts.spots_outside > 0 {
            text.push_str(&format!(
                " {} outside an area and left out.",
                plural(counts.spots_outside, "spot lies", "spots lie")
            ));
        }
        text
    };
    let images = counts.training_images;
    let validation = match dl.validation {
        _ if dl.validation != 2 && counts.validation_images > 0 => format!(
            "Checked on {} – never trained on.",
            plural(
                counts.validation_images,
                "validation image",
                "validation images"
            )
        ),
        1 if dl.validation_class < 0 => "Choose the class of the validation areas.".to_string(),
        1 if counts.validation_areas == 0 => "No validation areas of this class yet.".to_string(),
        _ if dl.validation_class >= 0 && counts.validation_areas > 0 => format!(
            "Checked on {} – never trained on.",
            plural(
                counts.validation_areas,
                "validation area",
                "validation areas"
            )
        ),
        0 if images < 5 => format!(
            "{} – too few to hold one back: draw validation areas to check the training.",
            plural(images, "image", "images")
        ),
        0 => format!(
            "No validation areas drawn – {} % of the {images} images held back.",
            dl.held_back_percent
        ),
        _ => String::new(),
    };
    (objects, area, validation)
}

/// The set whose few spots weigh most against the others: `(small, big)`
/// list indexes when the set with the fewest used spots has at least 4x
/// fewer than the one with the most (sets with a class and spots only).
pub(super) fn imbalance(counts: &DlCounts, sets: &[DlSet]) -> Option<(usize, usize)> {
    let used: Vec<(usize, usize)> = counts
        .sets
        .iter()
        .enumerate()
        .filter(|&(i, c)| sets.get(i).is_some_and(|s| s.class >= 0) && c.used() > 0)
        .map(|(i, c)| (i, c.used()))
        .collect();
    let small = used.iter().min_by_key(|&&(_, n)| n)?;
    let big = used.iter().max_by_key(|&&(_, n)| n)?;
    (big.1 >= 4 * small.1).then_some((small.0, big.0))
}

/// The warning under the LEARN FROM list (`labels`: each set's name): a
/// set with far fewer spots than another; "" none.
pub(super) fn sets_warning(counts: &DlCounts, sets: &[DlSet], labels: &[String]) -> String {
    let Some((small, big)) = imbalance(counts, sets) else {
        return String::new();
    };
    let ratio = counts.sets[big].used() / counts.sets[small].used();
    format!(
        "{} has {ratio}× fewer spots than {}. Every set gets the same share of crops, so it \
         still counts – but its few spots are seen again and again. More of them give a better \
         model.",
        labels[small], labels[big]
    )
}

/// The LEARN FROM head: "3 sets · 2 976 spots".
pub(super) fn sets_summary(counts: &DlCounts) -> String {
    format!(
        "{} · {}",
        plural(counts.sets.len(), "set", "sets"),
        plural(counts.spots, "spot", "spots")
    )
}

/// The footer's hint: the text and 0 can't train, 1 trains but weak, 2
/// ready. `labels`: each set's name; `gpu`: it trains on a GPU (chosen and
/// found).
pub(super) fn readiness(
    counts: &DlCounts,
    dl: &DeepLearningSlint,
    sets: &[DlSet],
    labels: &[String],
    gpu: bool,
) -> (String, i32) {
    let not_ready = |why: &str| (format!("Not ready – {why}"), 0);
    let several = sets.len() > 1;
    if sets.is_empty() || sets.iter().any(|s| s.class < 0) {
        return not_ready(if several {
            "choose the class of every set."
        } else {
            "choose the spot class to learn."
        });
    }
    if counts.training_images == 0 {
        return not_ready("no image to learn from: mark images for training.");
    }
    if counts.spots == 0 {
        return not_ready("no marked spots to learn from yet.");
    }
    if let Some(i) = counts.sets.iter().position(|c| c.spots == 0) {
        let name = labels
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("Set {}", i + 1));
        return not_ready(&format!("{name} has no marked spots."));
    }
    if dl.start == 1 && dl.start_file.is_empty() {
        return not_ready("choose the model file to fine-tune.");
    }
    if dl.use_reference {
        if sets.iter().any(|s| s.reference < 0) {
            return not_ready("choose the reference channel of every set.");
        }
        if sets.iter().any(|s| s.reference == s.channel) {
            return not_ready("the reference channel must be another channel.");
        }
    }
    let key = |s: &DlSet| {
        (
            s.class,
            s.channel,
            if dl.use_reference { s.reference } else { -1 },
        )
    };
    for (i, set) in sets.iter().enumerate() {
        if let Some(j) = sets[..i].iter().position(|other| key(other) == key(set)) {
            return not_ready(&format!("set {} is the same as set {}.", i + 1, j + 1));
        }
    }
    if dl.validation == 1 && counts.validation_areas == 0 && counts.validation_images == 0 {
        return not_ready("no validation areas or images to check on.");
    }
    let areas: Vec<i32> = [dl.area_class, dl.validation_class]
        .into_iter()
        .filter(|&c| c >= 0)
        .collect();
    if (areas.len() == 2 && areas[0] == areas[1]) || sets.iter().any(|s| areas.contains(&s.class)) {
        return not_ready("spots, training areas and validation areas need different classes.");
    }
    if let Some((i, few)) = counts
        .sets
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.used()))
        .find(|&(_, used)| used < FEW_SPOTS)
    {
        let which = if several {
            format!(" in set {}", i + 1)
        } else {
            String::new()
        };
        return (
            format!(
                "Ready – but few spots{which} ({few}): the network may learn little; 100 or more are better."
            ),
            1,
        );
    }
    // Trains, but slower, or without knowing how well.
    let unchecked = dl.validation == 2;
    match (gpu, unchecked) {
        (false, true) => {
            return (
                "Ready – on the CPU (about 3× slower) and without a check: no F1, the last epoch \
                 is kept."
                    .into(),
                1,
            );
        }
        (false, false) => {
            return (
                "Ready – on the CPU: about 3× slower than on a GPU, and the computer is busy \
                 meanwhile."
                    .into(),
                1,
            );
        }
        (true, true) => {
            return (
                "Ready – without a check: no F1, the last epoch is kept.".into(),
                1,
            );
        }
        (true, false) => {}
    }
    let used = counts.spots - counts.spots_outside;
    let where_ = if dl.area_class >= 0 && counts.areas > 0 {
        format!("in {}", plural(counts.areas, "area", "areas"))
    } else {
        format!("on {}", plural(counts.spot_images, "image", "images"))
    };
    if several {
        return (
            format!("Ready – {used} spots of {} sets {where_}.", sets.len()),
            2,
        );
    }
    (format!("Ready – {used} spots {where_}."), 2)
}

/// LEARN FROM's head and note: "3 sets · 2976 spots", or - a set with a
/// class but no marked spot - "3 sets · 1 empty" (red) and what to do
/// about it. `channels`: each set's spot channel name.
pub(super) fn learn_head(
    counts: &DlCounts,
    sets: &[DlSet],
    labels: &[String],
    channels: &[String],
) -> (String, bool, String) {
    let empty: Vec<usize> = counts
        .sets
        .iter()
        .enumerate()
        .filter(|&(i, c)| c.spots == 0 && sets.get(i).is_some_and(|s| s.class >= 0))
        .map(|(i, _)| i)
        .collect();
    let Some(&first) = empty.first() else {
        return (sets_summary(counts), false, String::new());
    };
    let name = labels.get(first).cloned().unwrap_or_default();
    let channel = channels.get(first).cloned().unwrap_or_default();
    (
        format!(
            "{} · {} empty",
            plural(sets.len(), "set", "sets"),
            empty.len()
        ),
        true,
        format!(
            "{name} has no marked spots on {channel}. Mark some with the Spot tool (X), or remove \
             the set."
        ),
    )
}

/// A strength in % as a factor range: 20 → ×0.83-1.2 (a halving as likely
/// as a doubling).
fn percent_range(percent: i32) -> (f32, f32) {
    let high = 1.0 + percent.max(0) as f32 / 100.0;
    (1.0 / high, high)
}

/// The crop variations the tab's choice trains with: none (Off), the
/// training's own (Recommended - exactly as before Custom existed), or each
/// as set (Custom). The reference shift in every case.
pub(super) fn augmentation_of(dl: &DeepLearningSlint) -> AugmentationSettings {
    let max_channel_shift = dl.max_shift.max(0) as usize;
    if !dl.augment {
        return AugmentationSettings {
            rotate: false,
            flip: false,
            brightness_low: 1.0,
            brightness_high: 1.0,
            max_channel_shift,
            ..AugmentationSettings::default()
        };
    }
    if !dl.aug_custom {
        return AugmentationSettings {
            max_channel_shift,
            ..AugmentationSettings::default()
        };
    }
    let (brightness_low, brightness_high) = if dl.aug_brightness_on {
        percent_range(dl.aug_brightness)
    } else {
        (1.0, 1.0)
    };
    let strength = |on: bool, percent: i32| {
        if on {
            percent.max(0) as f32 / 100.0
        } else {
            0.0
        }
    };
    AugmentationSettings {
        rotate: dl.aug_rotate,
        flip: dl.aug_flip,
        brightness_low,
        brightness_high,
        max_channel_shift,
        zoom: strength(dl.aug_zoom_on, dl.aug_zoom),
        contrast: strength(dl.aug_contrast_on, dl.aug_contrast),
        noise: if dl.aug_noise_on {
            dl.aug_noise.max(0.0)
        } else {
            0.0
        },
    }
}

/// The crop variations it trains with, in short: the chips under FEATURES
/// (the reference shift only with a reference channel).
pub(super) fn augment_chips(dl: &DeepLearningSlint) -> Vec<(String, String)> {
    let a = augmentation_of(dl);
    let mut chips = Vec::new();
    if a.rotate {
        chips.push(("Rotate".to_string(), "90°".to_string()));
    }
    if a.flip {
        chips.push(("Mirror".to_string(), String::new()));
    }
    if a.brightness_low != 1.0 || a.brightness_high != 1.0 {
        chips.push((
            "Brightness".to_string(),
            if dl.aug_custom {
                format!("±{} %", dl.aug_brightness)
            } else {
                format!("×{}–{}", a.brightness_low, a.brightness_high)
            },
        ));
    }
    if a.contrast > 0.0 {
        chips.push(("Contrast".to_string(), format!("±{} %", dl.aug_contrast)));
    }
    if a.zoom > 0.0 {
        chips.push(("Zoom".to_string(), format!("±{} %", dl.aug_zoom)));
    }
    if a.noise > 0.0 {
        chips.push(("Noise".to_string(), format!("σ {}", a.noise)));
    }
    if dl.use_reference && a.max_channel_shift > 0 {
        chips.push((
            "Reference shift".to_string(),
            format!("≤ {} px", a.max_channel_shift),
        ));
    }
    chips
}

/// The tab's choices as the training's settings; `classes`: the project's
/// classes (indexes of `dl`'s choices).
pub(super) fn settings_of(
    dl: &DeepLearningSlint,
    sets: &[DlSet],
    model_name: &str,
    classes: &[ObjectClass],
) -> DeepLearningSettings {
    let class = |index: i32| {
        usize::try_from(index)
            .ok()
            .and_then(|i| classes.get(i))
            .copied()
    };
    let sets = sets
        .iter()
        .map(|set| {
            let mut channels = vec![set.channel.max(0)];
            if dl.use_reference {
                channels.push(set.reference.max(0));
            }
            TrainingSetSettings {
                objects: class(set.class).unwrap_or(ObjectClass::Unset),
                channels,
            }
        })
        .collect();
    DeepLearningSettings {
        schema_version: CURRENT_DEEP_LEARNING_SETTINGS_SCHEMA_VERSION,
        meta: MetaData {
            name: model_name.to_string(),
            ..Default::default()
        },
        model: DeepLearningModelKind::SpotNet,
        start_from: (dl.start == 1 && !dl.start_file.is_empty())
            .then(|| PathBuf::from(dl.start_file.as_str())),
        sets,
        classes: DeepLearningClassSettings {
            area: class(dl.area_class),
            validation: if dl.validation == 2 {
                None
            } else {
                class(dl.validation_class)
            },
        },
        training: NetworkTrainingSettings {
            epochs: dl.epochs.max(1) as usize,
            patch_size: dl.patch_size.max(32) as usize,
            augmentation: augmentation_of(dl),
            validation: match dl.validation {
                1 => ValidationSettings::Areas,
                2 => ValidationSettings::Off,
                _ => ValidationSettings::Auto {
                    fraction: dl.held_back_percent.clamp(1, 99) as f32 / 100.0,
                },
            },
            patience: (dl.patience > 0 && dl.validation != 2).then_some(dl.patience as usize),
            ..NetworkTrainingSettings::default()
        },
        seed: dl.seed.max(0) as u64,
        device: if dl.gpu {
            DeepLearningDevice::Gpu
        } else {
            DeepLearningDevice::Cpu
        },
    }
}

/// A new LEARN FROM row: no class yet, on `channel`.
fn new_set_row(channel: i32) -> crate::DlSetSlint {
    crate::DlSetSlint {
        class: -1,
        channel,
        reference: -1,
        count: "".into(),
        weak: false,
        empty: false,
    }
}

/// Each set's name for texts: its class's ("Set 2" without one).
fn set_labels(sets: &[DlSet], state: &AiLearningState<'_>) -> Vec<String> {
    let names = state.get_class_names();
    sets.iter()
        .enumerate()
        .map(|(i, set)| {
            usize::try_from(set.class)
                .ok()
                .and_then(|c| names.row_data(c))
                .map(|n| n.to_string())
                .unwrap_or_else(|| format!("Set {}", i + 1))
        })
        .collect()
}

/// Board B's per-set rows and their mean F1 - none with one set. A set
/// below the mean by more than 0.1 is marked weak.
pub(super) fn set_scores(
    sets: &[HeldBackCount],
    labels: &[(String, slint::Color)],
) -> (Vec<crate::DlSetScoreSlint>, String) {
    if sets.len() < 2 {
        return (Vec::new(), String::new());
    }
    let mean = HeldBackCount::mean_f1(sets);
    let rows = sets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (name, color) = labels
                .get(i)
                .cloned()
                .unwrap_or_else(|| (format!("Set {}", i + 1), slint::Color::default()));
            crate::DlSetScoreSlint {
                name: name.into(),
                color,
                found: format!("{} of {}", s.matched, s.annotated).into(),
                wrong: (s.found - s.matched).to_string().into(),
                score: format!("{:.2}", s.f1()).into(),
                weak: s.annotated > 0 && s.f1() < mean - 0.1,
            }
        })
        .collect();
    (rows, format!("{mean:.2}"))
}

impl AiLearningController {
    /// Adds a pipeline running the network last trained (see
    /// `pipeline_for_network`) - one undo step; the pipelines panel shows
    /// and selects it.
    pub(super) fn add_network_to_pipeline(self: &Arc<Self>) {
        let Some(trained) = self.last_network.lock().unwrap().clone() else {
            return;
        };
        self.app_state.begin_undo_step();
        // One pipeline per set: a pipeline reads one channel.
        let added: Vec<(u32, String)> = {
            let mut project = self.app_state.get_project_write();
            let several = trained.sets.len() > 1;
            let mut added = Vec::new();
            for set in &trained.sets {
                let id = project.pipelines.iter().map(|p| p.id.0).max().unwrap_or(0) + 1;
                let mut pipeline = evanalyzer_app::ai::learning::pipeline_for_network(
                    &trained.model,
                    set.spot_class,
                    set.spot_channel,
                    set.reference_channel,
                    evanalyzer_cfg::core_types::PipelineId(id),
                );
                if several {
                    pipeline.name = format!("{} · {}", pipeline.name, set.label);
                }
                added.push((id, pipeline.name.clone()));
                project.add_pipeline(pipeline);
            }
            added
        };
        let Some((first, _)) = added.first() else {
            return;
        };
        self.app_state.mark_dirty();
        self.app_state.pipeline_added(*first);
        self.set_can_add_to_pipeline(false);
        let names: Vec<String> = added.iter().map(|(_, n)| format!("'{n}'")).collect();
        self.set_training_status(
            &format!(
                "Added the {} {} - the preview shows {} spots with auto preview on.",
                if names.len() == 1 {
                    "pipeline"
                } else {
                    "pipelines"
                },
                names.join(", "),
                if names.len() == 1 { "its" } else { "their" }
            ),
            false,
        );
    }

    /// Board B emptied for a new training; `can_stop`: "Stop and keep best"
    /// offered.
    fn reset_progress(self: &Arc<Self>, can_stop: bool) {
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_dl_epoch(0);
                state.set_dl_total_epochs(0);
                state.set_dl_train_curve("".into());
                state.set_dl_held_curve("".into());
                state.set_dl_found("".into());
                state.set_dl_wrong("".into());
                state.set_dl_set_scores(ModelRc::new(VecModel::default()));
                state.set_dl_mean_score("".into());
                state.set_dl_scores_final(false);
                state.set_dl_can_stop(can_stop);
                state.set_dl_stopping(false);
            }
        }) {
            warn!("Failed to reset the training progress: {e}");
        }
    }

    /// Board B's per-set check (`labels`: each set's name and color) -
    /// nothing with one set; `final_`: the kept model's.
    fn push_set_scores(
        self: &Arc<Self>,
        sets: &[HeldBackCount],
        labels: &[(String, slint::Color)],
        final_: bool,
    ) {
        let (rows, mean) = set_scores(sets, labels);
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_dl_set_scores(ModelRc::new(VecModel::from(rows)));
                state.set_dl_mean_score(mean.into());
                state.set_dl_scores_final(final_);
            }
        }) {
            warn!("Failed to show the sets' checks: {e}");
        }
    }

    /// Board B after an epoch: its number, the curves, the held-back check.
    fn push_progress(
        self: &Arc<Self>,
        epoch: usize,
        total: usize,
        points: &[EpochPoint],
        held_back: Option<HeldBackCount>,
    ) {
        let max = points
            .iter()
            .flat_map(|p| [Some(p.train), p.held_back])
            .flatten()
            .fold(0.0f32, f32::max)
            * 1.05;
        let train = curve(points.iter().map(|p| p.train), total, max);
        let held = curve(points.iter().filter_map(|p| p.held_back), total, max);
        let (found, wrong) = match held_back {
            Some(h) => (
                format!("{} of {}", h.matched, h.annotated),
                (h.found - h.matched).to_string(),
            ),
            None => (String::new(), String::new()),
        };
        let ui_weak = self.ui.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AiLearningState>();
                state.set_dl_epoch(epoch as i32 + 1);
                state.set_dl_total_epochs(total as i32);
                state.set_dl_train_curve(train.into());
                state.set_dl_held_curve(held.into());
                state.set_dl_found(found.into());
                state.set_dl_wrong(wrong.into());
            }
        }) {
            warn!("Failed to show the training progress: {e}");
        }
    }

    /// "Stop and keep best": the training ends after this epoch.
    fn stop_training(self: &Arc<Self>) {
        if let Some(stop) = self.training_stop.lock().unwrap().as_ref() {
            stop.cancel();
            self.stop_requested
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<AiLearningState>().set_dl_stopping(true);
        }
    }

    /// The Deep-Learning callbacks.
    pub(super) fn attach_deep_learning_callbacks(self: &Arc<Self>, ui: &crate::AppWindow) {
        let manager = self.clone();
        ui.global::<AiLearningState>().on_dl_changed(move || {
            manager.clear_cancel_note();
            manager.sync_deep_learning_to_slint();
        });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_browse_start_clicked(move || manager.browse_start_model());
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_stop_clicked(move || manager.stop_training());
        // The list Rust keeps (rows edited in place): one set to start.
        ui.global::<AiLearningState>()
            .set_dl_sets(ModelRc::new(VecModel::from(vec![new_set_row(0)])));
        let manager = self.clone();
        ui.global::<AiLearningState>().on_dl_add_set(move || {
            if let Some(ui) = manager.ui.upgrade() {
                let sets = ui.global::<AiLearningState>().get_dl_sets();
                if let Some(rows) = sets.as_any().downcast_ref::<VecModel<crate::DlSetSlint>>() {
                    // The next channel: a new set is usually another one.
                    let channels = ui
                        .global::<AiLearningState>()
                        .get_channel_names()
                        .row_count();
                    let channel = rows.row_count().min(channels.saturating_sub(1)) as i32;
                    rows.push(new_set_row(channel));
                }
            }
            manager.sync_deep_learning_to_slint();
        });
        let manager = self.clone();
        ui.global::<AiLearningState>()
            .on_dl_remove_set(move |index| {
                if let Some(ui) = manager.ui.upgrade() {
                    let sets = ui.global::<AiLearningState>().get_dl_sets();
                    if let Some(rows) = sets.as_any().downcast_ref::<VecModel<crate::DlSetSlint>>()
                        && rows.row_count() > 1
                        && (index as usize) < rows.row_count()
                    {
                        rows.remove(index as usize);
                    }
                }
                manager.sync_deep_learning_to_slint();
            });
    }

    /// The backend's GPU for the DEVICE row - asked once, when the tab is
    /// first shown (looking opens the GPU driver: not at start-up).
    fn look_for_gpu(self: &Arc<Self>) {
        if self
            .gpu_looked_up
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let backend = self.app_state.backend();
        let ui_weak = self.ui.clone();
        crate::helper::ui_thread::spawn(move || {
            let name = backend
                .system_info()
                .ok()
                .and_then(|info| info.gpus.into_iter().find(|g| g.used))
                .map(|g| g.name)
                .unwrap_or_default();
            let _ = crate::helper::ui_thread::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<AiLearningState>().set_dl_gpu_name(name.into());
                }
            });
        });
    }

    /// What the network file `path` is, in one line, from its header (the
    /// model card of an AI step): "SpotNet · its description"; why not,
    /// when it can't be read or is no SpotNet.
    fn network_file_summary(&self, path: &std::path::Path) -> String {
        use evanalyzer_app::ai::model_file::{self, ModelFileNote, ModelKind};
        let backend = self.app_state.backend();
        let files = backend.files();
        let read = |len: usize| files.read_file_start(path, len).map_err(|e| e.to_string());
        let start =
            read(model_file::FIRST_READ).and_then(|start| match model_file::header_size(&start) {
                Ok(size) if size > start.len() && start.len() == model_file::FIRST_READ => {
                    read(size)
                }
                _ => Ok(start),
            });
        match model_file::model_file_note(
            ModelKind::SpotNet,
            path,
            start.as_deref().map_err(Clone::clone),
        ) {
            ModelFileNote::Fits(card) => [card.kind.to_string(), card.description, card.details]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            ModelFileNote::WrongKind(problem) | ModelFileNote::Unusable(problem) => problem.message,
        }
    }

    /// The model file a fine-tuning starts from.
    fn browse_start_model(self: &Arc<Self>) {
        let request = crate::FileRequest::open_file("Fine-tune a model file")
            .filter("EVAnalyzer network", &["safetensors"]);
        let this = Arc::clone(self);
        self.app_state.file_browser.open(request, move |path| {
            let Some(path) = path else {
                return;
            };
            let Some(ui) = this.ui.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let mut dl = state.get_dl();
            dl.start_file = path.display().to_string().into();
            dl.start = 1;
            state.set_dl(dl);
            state.set_dl_start_name(
                path.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default()
                    .into(),
            );
            state.set_dl_start_summary(this.network_file_summary(&path).into());
            // Saved under a new name, so the file fine-tuned stays.
            let stem = path
                .file_stem()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut settings = state.get_settings();
            if settings.model_name.trim().is_empty() || settings.model_name.trim() == stem {
                settings.model_name = format!("{stem}-v2").into();
                state.set_settings(settings);
            }
            this.refresh_name_warning();
            this.sync_deep_learning_to_slint();
        });
    }

    /// The tab's choice lists, counts, texts and the footer's readiness -
    /// only while the tab is shown (the classifiers' readiness otherwise).
    pub(super) fn sync_deep_learning_to_slint(self: &Arc<Self>) {
        let manager = self.clone();
        let ui_weak = self.ui.clone();
        let app_state = self.app_state.clone();
        if let Err(e) = crate::helper::ui_thread::invoke_from_event_loop(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let state = ui.global::<AiLearningState>();
            let none = std::iter::once(slint::SharedString::from("None"));
            let classes: Vec<_> = none.clone().chain(state.get_class_names().iter()).collect();
            let channels: Vec<_> = none.chain(state.get_channel_names().iter()).collect();
            state.set_dl_class_choices(ModelRc::new(VecModel::from(classes)));
            state.set_dl_reference_choices(ModelRc::new(VecModel::from(channels)));
            // "None" without a dot, then each one's color.
            let none_first = |colors: ModelRc<slint::Color>| -> ModelRc<slint::Color> {
                let all: Vec<slint::Color> =
                    std::iter::once(slint::Color::from_argb_u8(0, 0, 0, 0))
                        .chain(colors.iter())
                        .collect();
                ModelRc::new(VecModel::from(all))
            };
            state.set_dl_class_choice_colors(none_first(state.get_class_colors()));
            state.set_dl_reference_choice_colors(none_first(state.get_channel_colors()));
            if state.get_settings().mode != 2 {
                return;
            }
            manager.look_for_gpu();
            let dl = state.get_dl();
            let project = app_state.get_project();
            let project_classes: Vec<ObjectClass> = project
                .classification
                .classes()
                .iter()
                .map(|c| c.global())
                .collect();
            let class = |index: i32| {
                usize::try_from(index)
                    .ok()
                    .and_then(|i| project_classes.get(i))
                    .copied()
            };
            drop(project);
            let chosen = manager.chosen_images();
            let rows = state.get_dl_sets();
            let sets: Vec<DlSet> = rows.iter().map(|r| DlSet::from(&r)).collect();
            let objects: Vec<Option<ObjectClass>> = sets.iter().map(|s| class(s.class)).collect();
            let counts = count(
                &app_state.get_project().settings,
                &objects,
                class(dl.area_class),
                class(dl.validation_class),
                chosen.as_ref(),
            );
            let labels = set_labels(&sets, &state);
            let small = imbalance(&counts, &sets).map(|(small, _)| small);
            for (i, (mut row, c)) in rows.iter().zip(&counts.sets).enumerate() {
                let text: slint::SharedString = if row.class < 0 {
                    "".into()
                } else {
                    c.spots.to_string().into()
                };
                let weak = row.class >= 0 && (c.used() < FEW_SPOTS || small == Some(i));
                let empty = row.class >= 0 && c.spots == 0;
                if row.count != text || row.weak != weak || row.empty != empty {
                    row.count = text;
                    row.weak = weak;
                    row.empty = empty;
                    rows.set_row_data(i, row);
                }
            }
            state.set_images_warning(empty_warning(&counts).into());
            let (objects, area, validation) = texts(&counts, &dl, &sets);
            let gpu = dl.gpu && !state.get_dl_gpu_name().is_empty();
            let (ready, tone) = readiness(&counts, &dl, &sets, &labels, gpu);
            let channel_names = state.get_channel_names();
            let set_channels: Vec<String> = sets
                .iter()
                .map(|s| {
                    channel_names
                        .row_data(s.channel.max(0) as usize)
                        .map(|c| c.to_string())
                        .unwrap_or_default()
                })
                .collect();
            let (count_text, problem, note) = learn_head(&counts, &sets, &labels, &set_channels);
            state.set_learn_count(count_text.into());
            state.set_learn_problem(problem);
            state.set_learn_note(note.into());
            state.set_learn_empty(false);
            state.set_dl_chips(ModelRc::new(VecModel::from(super::chip_row_models(
                &augment_chips(&dl),
            ))));
            state.set_dl_sets_warning(sets_warning(&counts, &sets, &labels).into());
            state.set_dl_objects_text(objects.into());
            state.set_dl_area_text(area.into());
            state.set_dl_validation_text(validation.into());
            state.set_readiness_text(ready.into());
            state.set_readiness_tone(tone);
        }) {
            warn!("Failed to sync the Deep-Learning tab: {e}");
        }
    }

    /// Trains the tab's network on the project's annotations (on the
    /// backend) and saves it as `<project>/models/<model_name>.safetensors`.
    pub(super) fn train_network(self: &Arc<Self>, model_name: String) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let state = ui.global::<AiLearningState>();
        let dl = state.get_dl();
        let sets: Vec<DlSet> = state
            .get_dl_sets()
            .iter()
            .map(|r| DlSet::from(&r))
            .collect();
        // Each set's name ("Spots CY5 · CY5") and its class's color, for the
        // per-set check and the pipelines.
        let set_names = set_labels(&sets, &state);
        let class_colors = state.get_class_colors();
        let named: Vec<(String, slint::Color)> = sets
            .iter()
            .zip(&set_names)
            .map(|(set, name)| {
                let color = usize::try_from(set.class)
                    .ok()
                    .and_then(|i| class_colors.row_data(i))
                    .unwrap_or_default();
                let channel = state
                    .get_channel_names()
                    .row_data(set.channel.max(0) as usize)
                    .unwrap_or_default();
                (format!("{name} · {channel}"), color)
            })
            .collect();
        if model_name.is_empty() {
            self.set_training_status("Enter a model name before training.", true);
            return;
        }
        let project = self.app_state.get_project();
        let Some(project_path) = project.tmp_settings.current_project.clone() else {
            drop(project);
            self.set_training_status("Save the project before training a network.", true);
            return;
        };
        let project_dir = project_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let classes: Vec<ObjectClass> = project
            .classification
            .classes()
            .iter()
            .map(|c| c.global())
            .collect();
        let project_settings = project.settings.clone();
        drop(project);
        let z_stack_handling = project_settings
            .images
            .settings
            .z_stack
            .as_ref()
            .map(|z| z.z_projection.clone())
            .unwrap_or_default();
        let Some(images) = self.chosen_images() else {
            self.set_training_status("Open an image to train on it.", true);
            return;
        };
        let request = NetworkTrainingRequest {
            project: project_settings,
            images,
            settings: settings_of(&dl, &sets, &model_name, &classes),
            z_stack_handling,
            save_to: Some(ModelDestination {
                project_dir: project_dir.clone(),
                model_name: model_name.clone(),
            }),
        };
        let training = match self.app_state.backend().start_network_training(request) {
            Ok(training) => training,
            Err(e) => {
                self.set_training_status(&e.to_string(), true);
                return;
            }
        };
        info!("Starting network training ('{model_name}')");
        self.set_can_add_to_pipeline(false);
        self.set_training_status("", false);
        self.clear_cancel_note();
        self.set_training_in_progress(true);
        self.stop_requested
            .store(false, std::sync::atomic::Ordering::Relaxed);
        *self.training_cancel_flag.lock().unwrap() = Some(training.cancel_handle());
        *self.training_stop.lock().unwrap() = training.stop_handle();
        *self.last_network.lock().unwrap() = None;
        self.reset_progress(training.stop_handle().is_some());
        // The summary card: "SpotNet · new model · 3 sets (CY5, CY7, FITC) · GPU".
        let set_channels: Vec<String> = named
            .iter()
            .map(|(label, _)| label.rsplit(" · ").next().unwrap_or_default().to_string())
            .collect();
        let subtitle = format!(
            "SpotNet · {} · {} ({}) · {}",
            if dl.start == 1 {
                "fine-tuned"
            } else {
                "new model"
            },
            plural(sets.len(), "set", "sets"),
            set_channels.join(", "),
            if dl.gpu { "GPU" } else { "CPU" }
        );
        let setup = format!(
            "SpotNet · {} · {} epochs · crops {} px · {}",
            plural(sets.len(), "set", "sets"),
            dl.epochs,
            dl.patch_size,
            if dl.gpu { "GPU" } else { "CPU" }
        );
        let crop = dl.patch_size;
        let start = std::time::Instant::now();
        self.show_run(super::run::RunView {
            phase: 1,
            title: model_name.clone(),
            subtitle: subtitle.clone(),
            fraction: 0.0,
            pill: "starting".into(),
            ..Default::default()
        });
        let trained = TrainedSpotNet {
            model: PathBuf::new(),
            sets: sets
                .iter()
                .zip(&named)
                .map(|(set, (label, _))| TrainedSet {
                    spot_class: classes
                        .get(set.class.max(0) as usize)
                        .copied()
                        .unwrap_or(ObjectClass::Unset),
                    spot_channel: set.channel.max(0),
                    reference_channel: dl.use_reference.then_some(set.reference.max(0)),
                    label: label.clone(),
                })
                .collect(),
        };
        let manager = self.clone();
        crate::helper::ui_thread::spawn(move || {
            let mut stats = None;
            let mut points: Vec<EpochPoint> = Vec::new();
            // The best epoch's check so far (its mean F1 picks it).
            let mut best: Option<(usize, f32)> = None;
            let mut last_epoch = 0;
            for event in training.events() {
                if let TrainingProgressEvent::Finished { stats: s, .. } = event {
                    if let TrainingStats::Network {
                        check: evanalyzer_cfg::core_types::NetworkCheck::Scored { sets, .. },
                        ..
                    } = &s
                    {
                        manager.push_set_scores(sets, &named, true);
                    }
                    stats = Some(s);
                    continue;
                }
                if let TrainingProgressEvent::Epoch {
                    epoch,
                    total_epochs,
                    train_loss,
                    val_loss,
                    held_back,
                    held_back_sets,
                } = &event
                {
                    last_epoch = epoch + 1;
                    points.push(EpochPoint {
                        train: *train_loss,
                        held_back: *val_loss,
                    });
                    manager.push_progress(*epoch, *total_epochs, &points, *held_back);
                    let score = if held_back_sets.is_empty() {
                        held_back.map(|h| h.f1())
                    } else {
                        Some(HeldBackCount::mean_f1(held_back_sets))
                    };
                    if let Some(score) = score
                        && best.is_none_or(|(_, b)| score > b)
                    {
                        best = Some((epoch + 1, score));
                        manager.push_set_scores(held_back_sets, &named, false);
                    }
                    let done = epoch + 1;
                    let left = if done < *total_epochs {
                        let per = start.elapsed().as_secs_f64() / done as f64;
                        format!(
                            "~{} left",
                            super::run::duration_text(std::time::Duration::from_secs_f64(
                                per * (*total_epochs - done) as f64
                            ))
                        )
                    } else {
                        String::new()
                    };
                    let mut pill = format!("epoch {done} / {total_epochs}");
                    if let Some((_, b)) = best {
                        pill.push_str(&format!(" · F1 {b:.2}"));
                    }
                    if !left.is_empty() {
                        pill.push_str(&format!(" · {}", left.trim_end_matches(" left")));
                    }
                    manager.show_run(super::run::RunView {
                        phase: 1,
                        title: model_name.clone(),
                        subtitle: subtitle.clone(),
                        fraction: done as f32 / (*total_epochs).max(1) as f32,
                        eta: match best {
                            Some((e, _)) if left.is_empty() => format!("best: epoch {e}"),
                            Some((e, _)) => format!("{left} · best: epoch {e}"),
                            None => left,
                        },
                        pill,
                        ..Default::default()
                    });
                }
                if let Some(line) = super::describe_training_progress(&event) {
                    log::debug!("{line}");
                }
            }
            *manager.training_stop.lock().unwrap() = None;
            let stopped = manager
                .stop_requested
                .swap(false, std::sync::atomic::Ordering::Relaxed);
            match training.wait() {
                Ok(network) => match network.save(
                    manager.app_state.backend().files(),
                    &project_dir,
                    &model_name,
                ) {
                    Ok(path) => {
                        info!("Network training completed: {}", path.display());
                        manager.app_state.model_saved();
                        let used = evanalyzer_app::ai::learning::model_is_used(
                            &manager.app_state.get_project().settings,
                            &path,
                        );
                        *manager.last_network.lock().unwrap() = Some(TrainedSpotNet {
                            model: path.clone(),
                            ..trained
                        });
                        manager.set_can_add_to_pipeline(!used);
                        let mut view = super::run::network_result(
                            &model_name,
                            stats.as_ref(),
                            &named,
                            stopped,
                            start.elapsed(),
                        );
                        view.file = path.to_string_lossy().to_string();
                        view.setup = setup.clone();
                        if used {
                            view.note = "A pipeline already uses it – the preview shows it.".into();
                        }
                        let toast = if view.score.is_empty() {
                            format!("{model_name} trained")
                        } else {
                            format!("{model_name} trained · F1 {}", view.score)
                        };
                        manager.show_run(view);
                        manager.toast_if_closed(toast);
                    }
                    Err(e) => {
                        warn!("Failed to save the trained network: {e}");
                        manager.show_run(super::run::failed(
                            &format!("It trained, but saving failed: {e}"),
                            crop,
                            true,
                        ));
                    }
                },
                Err(InternalErrors::Cancelled) => {
                    manager.cancelled(&if last_epoch > 0 {
                        format!(
                            "Training cancelled at epoch {last_epoch} – nothing was saved. The setup is as you left it."
                        )
                    } else {
                        "Training cancelled – nothing was saved. The setup is as you left it."
                            .to_string()
                    });
                }
                Err(e) => {
                    warn!("Network training failed: {e}");
                    let mut view = super::run::failed(&e.to_string(), crop, true);
                    if view.out_of_memory && last_epoch == 0 {
                        view.fail_text = view.fail_text.replacen(
                            "The GPU ran out of memory",
                            "The GPU ran out of memory in epoch 1",
                            1,
                        );
                    }
                    manager.show_run(view);
                }
            }
            manager.set_training_in_progress(false);
            // The model file exists now: training again would replace it.
            manager.refresh_name_warning();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitvec::prelude::*;
    use evanalyzer_app::project::ImageListExt;
    use evanalyzer_cfg::settings::images_settings::{ImageEntry, SeriesSettings};

    const SPOT: ObjectClass = ObjectClass::Global(1);
    const AREA: ObjectClass = ObjectClass::Global(2);
    const VALIDATION: ObjectClass = ObjectClass::Global(3);
    const OTHER: ObjectClass = ObjectClass::Global(4);

    fn annotation(class: ObjectClass, [x0, y0, x1, y1]: [u32; 4]) -> ObjectMetricSettings {
        let n = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        ObjectMetricSettings {
            object_class: [class].into(),
            bbox: [x0, y0, x1, y1],
            mask_data: bitvec![u64, Lsb0; 1; n],
            area: n,
            ..Default::default()
        }
    }

    fn spot(x: u32, y: u32) -> ObjectMetricSettings {
        annotation(SPOT, [x, y, x, y])
    }

    fn project(images: Vec<Vec<ObjectMetricSettings>>) -> ProjectSettings {
        let mut project = ProjectSettings::default();
        for (i, objects) in images.into_iter().enumerate() {
            let mut entry = ImageEntry::default();
            entry.series.insert(
                0,
                SeriesSettings {
                    objects,
                    ..Default::default()
                },
            );
            entry.review.training = Some(TrainingRole::Training);
            project
                .images
                .list
                .insert(PathBuf::from(format!("{i}.tif")), entry);
        }
        project
    }

    const MARKED: Option<&TrainingImages> = Some(&TrainingImages::Marked);

    fn dl() -> DeepLearningSlint {
        DeepLearningSlint {
            model: 0,
            start: 0,
            start_file: "".into(),
            use_reference: false,
            area_class: 1,
            validation_class: -1,
            epochs: 200,
            patch_size: 128,
            validation: 0,
            held_back_percent: 20,
            patience: 20,
            seed: 1,
            augment: true,
            aug_custom: false,
            aug_rotate: true,
            aug_flip: true,
            aug_brightness_on: true,
            aug_brightness: 40,
            aug_contrast_on: false,
            aug_contrast: 10,
            aug_zoom_on: false,
            aug_zoom: 20,
            aug_noise_on: false,
            aug_noise: 0.02,
            max_shift: 3,
            gpu: true,
        }
    }

    #[test]
    fn recommended_trains_as_before_and_custom_as_set() {
        let recommended = augmentation_of(&dl());
        assert_eq!(
            recommended,
            AugmentationSettings {
                max_channel_shift: 3,
                ..AugmentationSettings::default()
            }
        );
        let mut off = dl();
        off.augment = false;
        let none = augmentation_of(&off);
        assert!(!none.rotate && !none.flip && none.brightness_low == 1.0 && none.zoom == 0.0);
        let mut custom = dl();
        custom.aug_custom = true;
        custom.aug_flip = false;
        custom.aug_brightness = 20;
        custom.aug_zoom_on = true;
        custom.aug_noise_on = true;
        let set = augmentation_of(&custom);
        assert!(set.rotate && !set.flip);
        assert!(
            (set.brightness_high - 1.2).abs() < 1e-6
                && (set.brightness_low - 1.0 / 1.2).abs() < 1e-6
        );
        assert!((set.zoom - 0.2).abs() < 1e-6);
        assert_eq!(set.contrast, 0.0, "contrast stays off");
        assert!((set.noise - 0.02).abs() < 1e-6);
        let chips: Vec<String> = augment_chips(&custom)
            .into_iter()
            .map(|(n, d)| format!("{n} {d}").trim().to_string())
            .collect();
        assert_eq!(
            chips,
            [
                "Rotate 90°",
                "Brightness ±20 %",
                "Zoom ±20 %",
                "Noise σ 0.02"
            ]
        );
    }

    /// One set: class 0 (SPOT) on channel 0.
    fn one() -> Vec<DlSet> {
        vec![DlSet {
            class: 0,
            channel: 0,
            reference: -1,
        }]
    }

    fn counted(sets: &[SetCounts]) -> DlCounts {
        DlCounts {
            spots: sets.iter().map(|s| s.spots).sum(),
            spots_outside: sets.iter().map(|s| s.spots_outside).sum(),
            spot_images: 3,
            areas: 4,
            area_images: 3,
            training_images: 3,
            sets: sets.to_vec(),
            ..Default::default()
        }
    }

    fn spots(n: usize) -> SetCounts {
        SetCounts {
            spots: n,
            spot_images: 3,
            ..Default::default()
        }
    }

    #[test]
    fn spots_areas_and_spots_outside_are_counted() {
        let project = project(vec![
            vec![
                annotation(AREA, [0, 0, 9, 9]),
                spot(2, 2),
                spot(20, 20),                   // outside the area
                annotation(SPOT, [4, 4, 5, 5]), // a drawn shape: a spot too
            ],
            vec![spot(1, 1)], // no area: fully marked, not "outside"
            vec![annotation(VALIDATION, [0, 0, 3, 3])],
        ]);
        let counts = count(
            &project,
            &[Some(SPOT)],
            Some(AREA),
            Some(VALIDATION),
            MARKED,
        );
        let set = SetCounts {
            spots: 4,
            shapes: 1,
            spot_images: 2,
            spots_outside: 1,
        };
        assert_eq!(
            counts,
            DlCounts {
                spots: 4,
                shapes: 1,
                spot_images: 2,
                spots_outside: 1,
                sets: vec![set],
                areas: 1,
                area_images: 1,
                validation_areas: 1,
                training_images: 3,
                empty_images: 1,
                validation_images: 0,
            }
        );
    }

    #[test]
    fn every_set_is_counted_and_an_image_is_empty_without_a_spot_of_any() {
        let project = project(vec![
            vec![spot(1, 1), spot(2, 2), annotation(OTHER, [5, 5, 5, 5])],
            vec![annotation(OTHER, [3, 3, 3, 3])],
            vec![annotation(AREA, [0, 0, 1, 1])],
        ]);
        let counts = count(
            &project,
            &[Some(SPOT), Some(OTHER), None],
            None,
            None,
            MARKED,
        );
        assert_eq!(
            counts.sets.iter().map(|s| s.spots).collect::<Vec<_>>(),
            [2, 2, 0]
        );
        assert_eq!(counts.sets[1].spot_images, 2);
        assert_eq!(
            (counts.spots, counts.spot_images, counts.empty_images),
            (4, 2, 1)
        );
    }

    #[test]
    fn a_spot_in_an_area_s_bounding_box_but_not_its_mask_is_outside() {
        let mut ring = annotation(AREA, [0, 0, 2, 2]);
        ring.mask_data.set(4, false); // the middle pixel (1, 1)
        let project = project(vec![vec![ring, spot(1, 1)]]);
        assert_eq!(
            count(&project, &[Some(SPOT)], Some(AREA), None, MARKED).spots_outside,
            1
        );
    }

    #[test]
    fn only_the_images_learned_from_count_and_validation_images_check() {
        let mut project = project(vec![
            vec![annotation(AREA, [0, 0, 9, 9]), spot(2, 2)],
            vec![spot(1, 1), spot(3, 3)],
            vec![spot(5, 5)],
            vec![annotation(OTHER, [0, 0, 3, 3])], // learned as no spots
        ]);
        for (name, role) in [("1.tif", None), ("2.tif", Some(TrainingRole::Validation))] {
            project
                .images
                .list
                .get_mut(std::path::Path::new(name))
                .unwrap()
                .review
                .training = role;
        }
        let counts = count(&project, &[Some(SPOT)], Some(AREA), None, MARKED);
        assert_eq!(
            (
                counts.spots,
                counts.training_images,
                counts.empty_images,
                counts.validation_images
            ),
            (1, 2, 1, 1)
        );
        assert_eq!(
            empty_warning(&counts),
            "1 training image without spots – learned as having none. Mark its spots, or set it to “No”."
        );
        let only = TrainingImages::Only(PathBuf::from("1.tif"));
        assert_eq!(
            count(&project, &[Some(SPOT)], Some(AREA), None, Some(&only)).spots,
            2,
            "only this image, whatever is marked"
        );
        let mut checked = dl();
        checked.validation = 1; // only drawn areas / validation images
        assert_ne!(
            readiness(&counts, &checked, &one(), &[], true).0,
            "Not ready – no validation areas or images to check on.",
            "a validation image is one"
        );
        assert_eq!(
            readiness(
                &count(&project, &[Some(SPOT)], Some(AREA), None, None),
                &dl(),
                &one(),
                &[],
                true
            )
            .0,
            "Not ready – no image to learn from: mark images for training."
        );
    }

    #[test]
    fn the_texts_say_what_the_annotations_give() {
        let set = SetCounts {
            spots: 184,
            shapes: 0,
            spot_images: 6,
            spots_outside: 12,
        };
        let counts = DlCounts {
            spots: 184,
            spot_images: 6,
            spots_outside: 12,
            sets: vec![set],
            areas: 9,
            area_images: 6,
            training_images: 6,
            ..Default::default()
        };
        let (objects, area, validation) = texts(&counts, &dl(), &one());
        assert_eq!(
            objects,
            "184 spots on 6 images – mark more with the Spot tool (X)."
        );
        assert_eq!(
            area,
            "9 areas on 6 images. 12 spots lie outside an area and left out."
        );
        assert!(
            validation.contains("20 % of the 6 images held back"),
            "{validation}"
        );
        let drawn = DlCounts {
            shapes: 3,
            ..counts.clone()
        };
        assert_eq!(
            texts(&drawn, &dl(), &one()).0,
            "184 spots on 6 images (3 drawn shapes as a spot at their centre) – mark more with the Spot tool (X)."
        );
        let mut none = dl();
        none.area_class = -1;
        assert!(
            texts(&counts, &none, &one())
                .1
                .contains("every image counts as fully marked")
        );
        let two = [
            one()[0],
            DlSet {
                class: 3,
                channel: 1,
                reference: -1,
            },
        ];
        assert!(
            texts(&counts, &dl(), &two)
                .0
                .contains("All sets train one model together")
        );
        let unset = [
            one()[0],
            DlSet {
                class: -1,
                channel: 1,
                reference: -1,
            },
        ];
        assert_eq!(
            texts(&counts, &dl(), &unset).0,
            "Choose the class of every set."
        );
    }

    #[test]
    fn the_footer_says_when_it_can_train() {
        let ready = counted(&[spots(150)]);
        assert_eq!(
            readiness(&ready, &dl(), &one(), &[], true),
            ("Ready – 150 spots in 4 areas.".into(), 2)
        );
        let few = counted(&[spots(8)]);
        assert_eq!(readiness(&few, &dl(), &one(), &[], true).1, 1);
        let unset = [DlSet {
            class: -1,
            ..one()[0]
        }];
        assert_eq!(readiness(&ready, &dl(), &unset, &[], true).1, 0);
        let mut fine_tune = dl();
        fine_tune.start = 1;
        assert_eq!(
            readiness(&ready, &fine_tune, &one(), &[], true).1,
            0,
            "no file chosen"
        );
        let mut same = dl();
        same.area_class = 0;
        assert_eq!(
            readiness(&ready, &same, &one(), &[], true).1,
            0,
            "the spot class as area class"
        );
        let mut reference = dl();
        reference.use_reference = true;
        let on_itself = [DlSet {
            reference: 0,
            ..one()[0]
        }];
        assert_eq!(
            readiness(&ready, &reference, &on_itself, &[], true).1,
            0,
            "the spot channel as reference"
        );
        assert_eq!(
            readiness(&ready, &reference, &one(), &[], true).0,
            "Not ready – choose the reference channel of every set."
        );
        assert_eq!(
            readiness(&DlCounts::default(), &dl(), &one(), &[], true).1,
            0,
            "no image"
        );
        let no_spots = DlCounts {
            training_images: 2,
            sets: vec![SetCounts::default()],
            ..Default::default()
        };
        assert_eq!(
            readiness(&no_spots, &dl(), &one(), &[], true).0,
            "Not ready – no marked spots to learn from yet."
        );
    }

    #[test]
    fn an_empty_set_is_red_with_what_to_do() {
        let sets = [
            DlSet {
                class: 1,
                channel: 0,
                reference: -1,
            },
            DlSet {
                class: 2,
                channel: 1,
                reference: -1,
            },
        ];
        let labels = ["Spots CY5".to_string(), "Spots CY7".to_string()];
        let channels = ["CY5".to_string(), "CY7".to_string()];
        let empty = counted(&[spots(812), spots(0)]);
        let (count, problem, note) = learn_head(&empty, &sets, &labels, &channels);
        assert_eq!(count, "2 sets · 1 empty");
        assert!(problem);
        assert!(
            note.starts_with("Spots CY7 has no marked spots on CY7."),
            "{note}"
        );
        assert_eq!(
            readiness(&empty, &dl(), &sets, &labels, true).0,
            "Not ready – Spots CY7 has no marked spots."
        );
        let full = counted(&[spots(812), spots(204)]);
        let (count, problem, note) = learn_head(&full, &sets, &labels, &channels);
        assert_eq!(
            (count.as_str(), problem, note.as_str()),
            ("2 sets · 1016 spots", false, "")
        );
    }

    #[test]
    fn the_cpu_and_no_check_are_warned_of() {
        let ready = counted(&[spots(500)]);
        let (text, tone) = readiness(&ready, &dl(), &one(), &[], false);
        assert_eq!(tone, 1);
        assert!(text.starts_with("Ready – on the CPU"), "{text}");
        let mut unchecked = dl();
        unchecked.validation = 2;
        let (text, tone) = readiness(&ready, &unchecked, &one(), &[], true);
        assert_eq!(
            (text.as_str(), tone),
            ("Ready – without a check: no F1, the last epoch is kept.", 1)
        );
        let (text, _) = readiness(&ready, &unchecked, &one(), &[], false);
        assert!(text.contains("CPU") && text.contains("no F1"), "{text}");
    }

    #[test]
    fn the_footer_checks_every_set() {
        let a = DlSet {
            class: 0,
            channel: 0,
            reference: -1,
        };
        let b = DlSet {
            class: 3,
            channel: 1,
            reference: -1,
        };
        let ready = counted(&[spots(150), spots(60)]);
        assert_eq!(
            readiness(&ready, &dl(), &[a, b], &[], true),
            ("Ready – 210 spots of 2 sets in 4 areas.".into(), 2)
        );
        let empty = counted(&[spots(150), spots(0)]);
        assert_eq!(
            readiness(&empty, &dl(), &[a, b], &[], true).0,
            "Not ready – Set 2 has no marked spots."
        );
        let few = counted(&[spots(150), spots(8)]);
        assert!(
            readiness(&few, &dl(), &[a, b], &[], true)
                .0
                .starts_with("Ready – but few spots in set 2 (8)"),
            "{:?}",
            readiness(&few, &dl(), &[a, b], &[], true)
        );
        assert_eq!(
            readiness(&ready, &dl(), &[a, a], &[], true).0,
            "Not ready – set 2 is the same as set 1."
        );
        // The same class on another channel is another set.
        let a_on_1 = DlSet { channel: 1, ..a };
        assert_eq!(readiness(&ready, &dl(), &[a, a_on_1], &[], true).1, 2);
    }

    #[test]
    fn a_set_with_far_fewer_spots_is_warned_of() {
        let a = DlSet {
            class: 0,
            channel: 0,
            reference: -1,
        };
        let b = DlSet {
            class: 3,
            channel: 1,
            reference: -1,
        };
        let labels = ["Spots FITC".to_string(), "Spots CY7".to_string()];
        let even = counted(&[spots(150), spots(60)]);
        assert_eq!(imbalance(&even, &[a, b]), None);
        assert_eq!(sets_warning(&even, &[a, b], &labels), "");
        let uneven = counted(&[spots(1960), spots(204)]);
        assert_eq!(imbalance(&uneven, &[a, b]), Some((1, 0)));
        assert!(
            sets_warning(&uneven, &[a, b], &labels)
                .starts_with("Spots CY7 has 9× fewer spots than Spots FITC."),
            "{}",
            sets_warning(&uneven, &[a, b], &labels)
        );
        assert_eq!(sets_summary(&uneven), "2 sets · 2164 spots");
    }

    #[test]
    fn every_set_s_check_is_a_row_with_the_mean() {
        let count = |annotated, found, matched| HeldBackCount {
            annotated,
            found,
            matched,
        };
        let labels = [
            ("Spots CY5 · CY5".to_string(), slint::Color::default()),
            ("Spots CY7 · CY7".to_string(), slint::Color::default()),
        ];
        assert_eq!(
            set_scores(&[count(4, 4, 4)], &labels).0.len(),
            0,
            "one set: none"
        );
        let (rows, mean) = set_scores(&[count(10, 10, 10), count(10, 4, 2)], &labels);
        assert_eq!(mean, "0.64");
        assert_eq!(rows[1].name, "Spots CY7 · CY7");
        assert_eq!(
            (
                rows[1].found.as_str(),
                rows[1].wrong.as_str(),
                rows[1].score.as_str()
            ),
            ("2 of 10", "2", "0.29")
        );
        assert!(rows[1].weak && !rows[0].weak);
    }

    #[test]
    fn a_curve_runs_across_the_epochs_from_the_bottom() {
        assert_eq!(
            curve([1.0, 0.5, 0.0].into_iter(), 3, 1.0),
            "M 0.00 0.00 L 50.00 50.00 L 100.00 100.00"
        );
        assert_eq!(curve(std::iter::empty(), 10, 1.0), "");
        // 2 of 5 epochs so far: they fill a quarter of the width.
        assert!(curve([0.2, 0.2].into_iter(), 5, 0.4).ends_with("L 25.00 50.00"));
    }

    #[test]
    fn the_choices_become_the_trainings_settings() {
        let classes = [SPOT, AREA, VALIDATION, OTHER];
        let mut choice = dl();
        choice.use_reference = true;
        choice.validation_class = 2;
        choice.held_back_percent = 30;
        let sets = [
            DlSet {
                class: 0,
                channel: 0,
                reference: 2,
            },
            DlSet {
                class: 3,
                channel: 1,
                reference: 2,
            },
        ];
        let settings = settings_of(&choice, &sets, "spots", &classes);
        assert_eq!(settings.meta.name, "spots");
        assert_eq!(
            settings.sets,
            vec![
                TrainingSetSettings {
                    objects: SPOT,
                    channels: vec![0, 2]
                },
                TrainingSetSettings {
                    objects: OTHER,
                    channels: vec![1, 2]
                },
            ]
        );
        assert_eq!(settings.classes.area, Some(AREA));
        assert_eq!(settings.classes.validation, Some(VALIDATION));
        assert_eq!(
            settings.training.validation,
            ValidationSettings::Auto { fraction: 0.3 }
        );
        assert_eq!(settings.training.patience, Some(20));
        assert!(settings.training.augmentation.rotate);

        let mut plain = dl();
        plain.augment = false;
        plain.validation = 2;
        plain.area_class = -1;
        let settings = settings_of(&plain, &sets, "plain", &classes);
        assert_eq!(settings.sets[0].channels, vec![0], "no reference channel");
        assert_eq!(settings.classes.area, None);
        assert_eq!(settings.training.validation, ValidationSettings::Off);
        assert_eq!(settings.training.patience, None, "nothing to stop on");
        assert!(!settings.training.augmentation.rotate);
    }
}
