//! # Classification Module
//!
//! Provides functionality for classifying ROIs based on morphological and intensity metrics.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-05-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! ## Overview
//! This module implements object classification algorithms that assign object classes
//! to regions of interest based on configurable criteria and machine learning models.

use crate::ImageDimensionality;
use crate::utils::size_units::SizeUnitsExt;
use crate::{
    ImageChannel,
    algos::libs::spatial_grid::BboxGrid,
    algos::{ExecutionScope, ImageAlgorithm},
    image::PixelSizes,
    object::Object,
};
use evanalyzer_cfg::core_types::{
    CitationMetadata, ImageChannelIdx, InternalErrors,
    ObjectClass::{self, Unset},
    ObjectId, PixelUnits, SegmentationClass, SizeUnits,
};
use evanalyzer_cfg::settings::pipeline_command_settings::ClassifyObjectsSettings;
use log::{debug, info, warn};
use macros::CommandsMeta;

// The variant names are the file format's (serde), all on "…Match".
#[allow(clippy::enum_variant_names)]
#[derive(CommandsMeta)]
pub enum ClassifyMatchHandling {
    #[cmdsmeta(display_name = "Add class on match", visibility = Advanced)]
    AddOutputClassIfMatch,
    #[cmdsmeta(display_name = "Add class on mismatch", visibility = Advanced)]
    AddOutputClassIfNotMatch,

    #[cmdsmeta(display_name = "Remove class on match", visibility = Hidden)]
    RemoveInputClassIfMatch,
    #[cmdsmeta(display_name = "Remove class on mismatch", visibility = Hidden)]
    RemoveInputClassIfNotMatch,

    #[cmdsmeta(display_name = "Remove output class on match", visibility = Advanced)]
    RemoveOutputClassIfMatch,
    #[cmdsmeta(display_name = "Remove output class on mismatch", visibility = Advanced)]
    RemoveOutputClassIfNotMatch,

    #[cmdsmeta(display_name = "Remove objects matching criteria", visibility = Advanced)]
    RemoveAllClassesIfMatch,
    #[cmdsmeta(display_name = "Keep objects matching criteria")]
    RemoveAllClassesIfNotMatch,

    #[cmdsmeta(display_name = "Reclassify on match")]
    ReclassifyIfMatch,
    #[cmdsmeta(display_name = "Reclassify on mismatch")]
    ReclassifyIfNotMatch,
}

/// Which per-channel intensity statistic of an object an [`IntensityFilter`]
/// compares. All are measured on the raw image channel when the objects are
/// extracted (see `Object::intensities`).
#[derive(CommandsMeta)]
pub enum IntensityMetric {
    /// Mean pixel intensity inside the object.
    #[cmdsmeta(display_name = "Average")]
    Avg,
    /// Sum of all pixel intensities inside the object (integrated density) -
    /// grows with the object's size, unlike the other metrics.
    #[cmdsmeta(display_name = "Sum")]
    Sum,
    /// Darkest pixel inside the object.
    #[cmdsmeta(display_name = "Minimum")]
    Min,
    /// Brightest pixel inside the object.
    #[cmdsmeta(display_name = "Maximum")]
    Max,
}

/// How an [`IntensityFilter`] compares the object's metric with its threshold.
/// Both comparisons are strict: an object exactly at the threshold matches
/// neither.
#[derive(CommandsMeta)]
pub enum IntensityComparison {
    /// The metric must be greater than the threshold.
    #[cmdsmeta(display_name = "Brighter than")]
    Above,
    /// The metric must be less than the threshold.
    #[cmdsmeta(display_name = "Darker than")]
    Below,
}

/// One intensity criterion of [`ClassifyObjects`], e.g. "average intensity
/// in channel 1 brighter than 1200".
#[derive(CommandsMeta)]
pub struct IntensityFilter {
    /// Image channel whose intensity is compared (0-based)
    ///
    /// An object without a measurement for this channel (the image has no
    /// such channel) never matches.
    #[cmdsmeta(default = ImageChannelIdx(0), min = 0, max = 10, step = 1)]
    pub channel: ImageChannelIdx,

    /// Intensity statistic of the object to compare
    #[cmdsmeta(default = IntensityMetric::Avg)]
    pub metric: IntensityMetric,

    /// Whether the object must be brighter or darker than the threshold
    #[cmdsmeta(default = IntensityComparison::Above)]
    pub comparison: IntensityComparison,

    /// Intensity threshold, in `unit`
    ///
    /// For `Sum` this is the summed intensity of all object pixels, so it
    /// scales with the object's area.
    #[cmdsmeta(default = 0, min = 0, max = 2147483648.0, step = 1)]
    pub threshold: f32,

    /// Unit of `threshold`
    ///
    /// bit: gray value, 0 - 255/65535 (as in ImageJ/Fiji)
    /// %: 0 - 100.0
    /// rel: 0 - 1.0
    #[cmdsmeta(default = PixelUnits::Bit, visibility = Advanced)]
    pub unit: PixelUnits,
}

impl IntensityFilter {
    /// Whether `object` passes this filter. `nr_of_bits` is the image's bit
    /// depth, needed to convert a `Bit` threshold into the normalized [0, 1]
    /// space the object intensities are stored in.
    fn matches(&self, object: &Object, nr_of_bits: u16) -> bool {
        // Intensities are keyed by the raw `i32` channel index.
        let Some(intensity) = object.intensities.get(&(self.channel.0 as i32)) else {
            return false;
        };
        let value = match self.metric {
            IntensityMetric::Avg => intensity.avg_intensity,
            IntensityMetric::Sum => intensity.sum_intensity,
            IntensityMetric::Min => intensity.min_intensity,
            IntensityMetric::Max => intensity.max_intensity,
        };
        let threshold = self.unit.to_relative(self.threshold, nr_of_bits) as f64;
        match self.comparison {
            IntensityComparison::Above => value > threshold,
            IntensityComparison::Below => value < threshold,
        }
    }
}

/// Classifies ROIs based on morphological and intensity features.
///
/// This command applies rule-based classification logic to assign object classes
/// to extracted ROIs. Classification is performed using configurable criteria
/// including area, shape descriptors, and intensity statistics.
#[derive(CommandsMeta)]
#[cmdsmeta(category = "object")]
pub struct ClassifyObjects {
    /// Apply only to objects with this given segmentation class
    ///
    /// The segmentation class value is assigned to each pixel in the image
    /// after a Threshold, Pixel classifier or AI classifier.
    /// Leave empty to select the objects by their input classes only.
    /// With input classes too, an object must match both. Alone it also
    /// selects objects without a class left - the way to bring objects an
    /// earlier step removed back.
    #[cmdsmeta(visibility = Advanced)]
    pub origin_segmentation: Vec<SegmentationClass>,

    /// Restrict classification to objects that already carry one of these classes
    ///
    /// Only ROIs that have been assigned at least one of the listed classes by a prior
    /// pipeline step will be evaluated against the morphological and intensity criteria below.
    /// Leave empty to select the objects by their segmentation class only.
    /// With neither input classes nor a segmentation class the step does nothing.
    #[cmdsmeta(display_name = "Input Classes")]
    pub input_classes: Vec<ObjectClass>,

    /// What to do with object class labels after criteria evaluation
    ///
    /// Controls whether the output class is added or existing classes are removed,
    /// and whether the action is triggered on a criteria **match** or a **non-match**:
    ///
    /// - **AddOutputClassIfMatch** - append the output class to objects that pass the criteria.
    /// - **AddOutputClassIfNotMatch** - append the output class to objects that fail the criteria.
    /// - **RemoveInputClassIfMatch / NotMatch** - strip all input classes from matching / non-matching objects.
    /// - **RemoveOutputClassIfMatch / NotMatch** - strip the output class from matching / non-matching objects.
    /// - **RemoveAllClassesIfMatch / NotMatch** - clear every class label from matching / non-matching objects.
    ///
    /// With no criterion set (every range at its default, edge touching
    /// allowed, no intensity filter, `overlapping_with` Unset) every object
    /// matches - except for the three remove-on-match operations, where then
    /// nothing matches and nothing is removed.
    #[cmdsmeta(default = ClassifyMatchHandling::RemoveAllClassesIfNotMatch)]
    pub match_handling: ClassifyMatchHandling,

    /// Class label assigned to (or removed from) objects by the chosen operation
    ///
    /// Used as the target class for `AddOutputClass*` and `RemoveOutputClass*` operations.
    /// Has no effect when the selected operation only manipulates input classes or clears all classes.
    #[cmdsmeta(default = ObjectClass::Unset, display_name = "Output Tag")]
    pub output_class: ObjectClass,

    /// Additional criterion: the object must intersect an object carrying this class
    ///
    /// If unset (the default) this filter is not applied - with a
    /// remove-on-match operation and no other criterion the step then
    /// removes nothing: how a module switches an optional removal off
    /// (e.g. spots on tetraspecks, for images without them). When set, an object only
    /// satisfies the overall criteria if it also overlaps at least one object carrying this
    /// class by at least `min_intersection_size`. Combine with e.g.
    /// `RemoveAllClassesIfMatch` to drop objects that intersect another class's objects,
    /// or `AddOutputClassIfMatch` to tag objects that do.
    /// Unset with no other criterion set: the remove-on-match operations remove nothing.
    #[cmdsmeta(default = ObjectClass::Unset, display_name = "Intersecting With", visibility = Advanced)]
    pub overlapping_with: ObjectClass,

    /// Minimum intersection size with an `overlapping_with` object, in `size_unit`
    ///
    /// An area in 2D (px², nm² or µm²), a volume in 3D (px³, nm³ or µm³).
    /// Has no effect while `overlapping_with` is Unset.
    #[cmdsmeta(default = 0, min = 0.0, max = 2147483648.0, summary = false, visibility = Advanced)]
    pub min_intersection_size: f32,

    /// Unit to use for object extraction
    #[cmdsmeta(default = SizeUnits::Pixels)]
    #[cmdsmeta(unit_of = "min_intersection_size, min_size, max_size, min_feret, max_feret")]
    pub size_unit: SizeUnits,

    /// Minimum size
    ///
    /// Minimum size of the object in the selected unit: its area in 2D
    /// (px², nm² or µm²), its volume in 3D (px³, nm³ or µm³).
    #[cmdsmeta(default = 0, min = 0.0, max = 2147483648.0, summary = true)]
    pub min_size: f32,

    /// Maximum size
    ///
    /// Maximum size of the object in the selected unit: its area in 2D
    /// (px², nm² or µm²), its volume in 3D (px³, nm³ or µm³).
    #[cmdsmeta(default = 2147483648.0, min = 0.0, max = 2147483648.0, summary = false)]
    pub max_size: f32,

    /// Circularity range: 0 = elongated, 1 = perfect circle
    ///
    /// Circularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.
    /// A circle is the mathematically perfect shape for maximizing area while minimizing perimeter.
    /// It is calculated with `4*Pi*AreaSize / Perimeter^2`
    #[cmdsmeta(default = 0.0, min = 0.0, max = 1.0, step = 0.1, summary = false)]
    pub min_circularity: f32,

    /// Circularity range: 0 = elongated, 1 = perfect circle
    ///
    /// Circularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.
    /// A circle is the mathematically perfect shape for maximizing area while minimizing perimeter.
    /// It is calculated with `4*Pi*AreaSize / Perimeter^2`
    #[cmdsmeta(default = 1.0, min = 0.0, max = 1.0, step = 0.1, summary = false)]
    pub max_circularity: f32,

    /// Minimum Solidity/Compactness: 0 = hollow, 1 = perfect convex
    ///
    /// Solidity is a structural metric used in shape analysis to measure how "solid" or compact an object is.
    /// It compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,
    /// often visualized as a rubber band stretched around the shape).
    ///
    /// Solidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.
    /// Solidity < 1.0: The object has irregular boundaries, deep "bays," protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.
    #[cmdsmeta(default = 0.0, min = 0.0, max = 1.0, step = 0.1, summary = false, visibility = Advanced)]
    pub min_solidity: f32,

    /// Maximum Solidity/Compactness: 0 = hollow, 1 = perfect convex
    ///
    /// Solidity is a structural metric used in shape analysis to measure how "solid" or compact an object is.
    /// It compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,
    /// often visualized as a rubber band stretched around the shape).
    ///
    /// Solidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.
    /// Solidity < 1.0: The object has irregular boundaries, deep "bays," protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.
    #[cmdsmeta(default = 1.0, min = 0.0, max = 1.0, step = 0.1, summary = false, visibility = Advanced)]
    pub max_solidity: f32,

    /// Minimum proportional relationship between an object's width and its height
    ///
    /// This value is calculated by the object bounding box with and height and is defined with `a = with/height`.
    /// The value is without unit in the range of 0 to MAX_F32
    #[cmdsmeta(default = 0.0, min = 0.0, max = 2147483648.0, summary = false, visibility = Advanced)]
    pub min_aspect_ratio: f32,

    /// Maximum proportional relationship between an object's width and its height
    ///
    /// This value is calculated by the object bounding box with and height and is defined with `a = with/height`.
    /// The value is without unit in the range of 0 to MAX_F32
    #[cmdsmeta(
        default = 2147483648.0,
        min = 0.0,
        max = 2147483648.0,
        step = 1.0,
        summary = false
    )]
    #[cmdsmeta(visibility = Advanced)]
    pub max_aspect_ratio: f32,

    /// Eccentricity: 0 = perfect circle, 1 = line
    ///
    /// Eccentricity is a metric that measures how much a shape deviates from being a perfect circle.
    /// It imagines the shape as an ellipse and measures how far apart its focal points are.
    /// It is calculated with `sqrt(1-(b/a)^2)`
    #[cmdsmeta(default = 0.0, min = 0.0, max = 1.0, step = 0.1, summary = true, visibility = Advanced)]
    pub min_eccentricity: f32,

    /// Eccentricity: 0 = perfect circle, 1 = line
    ///
    /// Eccentricity is a metric that measures how much a shape deviates from being a perfect circle.
    /// It imagines the shape as an ellipse and measures how far apart its focal points are.
    /// It is calculated with `sqrt(1-(b/a)^2)`
    #[cmdsmeta(default = 1.0, min = 0.0, max = 1.0, step = 0.1, summary = true, visibility = Advanced)]
    pub max_eccentricity: f32,

    /// Minimum Feret diameter in the selected unit (px or nm)
    ///
    /// The Feret diameter is the longest distance across the object at any
    /// angle, as a slide caliper measures it. Use it to filter out noise or
    /// to pick structures by their length rather than their area.
    #[cmdsmeta(default = 0, min = 0.0, max = 2147483648.0, summary = false, step = 1, visibility = Advanced)]
    pub min_feret: f32,

    /// Maximum Feret diameter in the selected unit (px or nm)
    ///
    /// The Feret diameter is the longest distance across the object at any
    /// angle, as a slide caliper measures it.
    #[cmdsmeta(
        default = 2147483648.0,
        min = 0.0,
        max = 2147483648.0,
        summary = false,
        step = 1
    )]
    #[cmdsmeta(visibility = Advanced)]
    pub max_feret: f32,

    /// Whether object can touch image edge
    #[cmdsmeta(default = true, summary = true)]
    pub allow_edge_touching: bool,

    /// Intensity criteria, e.g. "average in channel 1 brighter than 1200"
    ///
    /// All filters must match (logical AND), like every other criterion of
    /// this command. Combine an `Above` and a `Below` filter on the same
    /// channel and metric to select an intensity range. Empty: no intensity
    /// criterion.
    // `optional`: projects saved before this setting existed still load.
    #[cmdsmeta(default = vec![], optional = true)]
    pub intensity_filters: Vec<IntensityFilter>,
}

/// The default of the largest size and Feret diameter: no limit, whatever
/// the unit.
const NO_LIMIT: f32 = 2147483648.0;

impl Default for ClassifyObjects {
    fn default() -> Self {
        Self {
            min_size: 0.0,
            max_size: NO_LIMIT,
            min_circularity: 0.0,
            max_circularity: 1.0,
            min_solidity: 0.0,
            max_solidity: 1.0,
            min_aspect_ratio: 0.0,
            max_aspect_ratio: 2147483648.0,
            min_eccentricity: 0.0,
            max_eccentricity: 1.0,
            min_feret: 0.0,
            max_feret: NO_LIMIT,
            allow_edge_touching: true,
            size_unit: SizeUnits::Pixels,
            origin_segmentation: vec![],
            output_class: Unset,
            overlapping_with: Unset,
            min_intersection_size: 0.0,
            input_classes: vec![],
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            intensity_filters: vec![],
        }
    }
}

impl ImageAlgorithm for ClassifyObjects {
    fn execute(
        &self,
        ctx: &mut crate::pipeline::pipeline_context::PipelineContext,
        cache: &mut crate::pipeline::pipeline_cache::GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        // Nothing selects objects: classifying "every object" would also
        // give objects removed by an earlier step a class again. The editor
        // warns about it (`module_checks`).
        if self.input_classes.is_empty() && self.origin_segmentation.is_empty() {
            return Ok(());
        }
        // "Remove objects matching criteria" without a criterion: nothing
        // matches, so nothing is removed (not every object). The editor
        // warns about it too.
        if self.removes_on_match() && !self.has_criterion() {
            debug!("Classify objects: removes on match without a criterion - nothing to remove");
            return Ok(());
        }
        let px_size = ctx.pixel_sizes();
        let min_intersection_px =
            self.size_unit.area_px(self.min_intersection_size, px_size) as usize;

        // ROIs carrying the class the overlap criterion checks against. Collected once
        // up front since evaluating it below needs to read other `object_cache` entries while
        // the entry under evaluation is also being read - the two can't interleave with the
        // mutation pass further down, which needs a mutable borrow of the same map.
        let overlap_candidates: Vec<ObjectId> = if self.overlapping_with == Unset {
            Vec::new()
        } else {
            cache
                .object_cache
                .values()
                .filter(|object| object.is_of(&self.overlapping_with, ctx.scope))
                .map(|object| object.id.clone())
                .collect()
        };
        // Prunes `matches_overlap`'s per-object scan down from the full
        // `overlap_candidates` list to a small candidate set - see `BboxGrid` docs.
        let overlap_grid = BboxGrid::build(&overlap_candidates, cache);

        // A filter on a channel no object was measured in silently fails
        // every object - most likely a wrong channel index, so say so.
        let nr_of_bits = ctx.image_meta.nr_of_bits;
        for filter in &self.intensity_filters {
            let measured = cache
                .object_cache
                .values()
                .any(|object| object.intensities.contains_key(&(filter.channel.0 as i32)));
            if !measured && !cache.object_cache.is_empty() {
                warn!(
                    "Classify objects: intensity filter on channel {} matches no object - \
                     no object has an intensity measured in that channel",
                    filter.channel
                );
            }
        }

        let evaluations: Vec<(ObjectId, bool)> = cache
            .object_cache
            .values()
            // Both given: an object must match both.
            .filter(|object| {
                (self.origin_segmentation.is_empty()
                    || self
                        .origin_segmentation
                        .contains(&object.segmentation_class))
                    && if self.input_classes.is_empty() {
                        object.is_visible_in(ctx.scope)
                    } else {
                        object.is_of_any(&self.input_classes, ctx.scope)
                    }
            })
            .map(|object| {
                let matches = self.matches_criteria(object, px_size)
                    && self
                        .intensity_filters
                        .iter()
                        .all(|filter| filter.matches(object, nr_of_bits))
                    && self.matches_overlap(object, cache, &overlap_grid, min_intersection_px);
                (object.id.clone(), matches)
            })
            .collect();

        let scope = ctx.scope;
        for (id, matches) in evaluations {
            let Some(object) = cache.object_cache.get_mut(&id) else {
                continue;
            };
            match self.match_handling {
                ClassifyMatchHandling::AddOutputClassIfMatch => {
                    if matches {
                        object.add_object_class(self.output_class, scope)?;
                    }
                }
                ClassifyMatchHandling::AddOutputClassIfNotMatch => {
                    if !matches {
                        object.add_object_class(self.output_class, scope)?;
                    }
                }
                ClassifyMatchHandling::RemoveInputClassIfMatch => {
                    if matches {
                        for class in &self.input_classes {
                            object.remove_object_class(class, scope);
                        }
                    }
                }
                ClassifyMatchHandling::RemoveInputClassIfNotMatch => {
                    if !matches {
                        for class in &self.input_classes {
                            object.remove_object_class(class, scope);
                        }
                    }
                }
                ClassifyMatchHandling::RemoveOutputClassIfMatch => {
                    if matches {
                        object.remove_object_class(&self.output_class, scope);
                    }
                }
                ClassifyMatchHandling::RemoveOutputClassIfNotMatch => {
                    if !matches {
                        object.remove_object_class(&self.output_class, scope);
                    }
                }
                ClassifyMatchHandling::RemoveAllClassesIfMatch => {
                    if matches {
                        object.clear_object_classes();
                    }
                }
                ClassifyMatchHandling::RemoveAllClassesIfNotMatch => {
                    if !matches {
                        object.clear_object_classes();
                    }
                }
                ClassifyMatchHandling::ReclassifyIfMatch => {
                    if matches {
                        object.clear_object_classes();
                        object.add_object_class(self.output_class, scope)?;
                    }
                }
                ClassifyMatchHandling::ReclassifyIfNotMatch => {
                    if !matches {
                        object.clear_object_classes();
                        object.add_object_class(self.output_class, scope)?;
                    }
                }
            }
        }

        Ok(())
    }

    fn name(&self) -> &'static str {
        "Classify Objects"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        vec![&CitationMetadata::DANMAYR]
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::WholeImage
    }
}

impl ClassifyObjects {
    /// Whether `match_handling` removes classes from the objects matching
    /// the criteria - the operations that do nothing without a criterion.
    fn removes_on_match(&self) -> bool {
        matches!(
            self.match_handling,
            ClassifyMatchHandling::RemoveAllClassesIfMatch
                | ClassifyMatchHandling::RemoveInputClassIfMatch
                | ClassifyMatchHandling::RemoveOutputClassIfMatch
        )
    }

    /// Whether any criterion narrows the objects down: a range off its
    /// default, edge touching forbidden, an intensity filter or an
    /// `overlapping_with` class. Without one every object passes.
    fn has_criterion(&self) -> bool {
        let open = Self::default();
        self.overlapping_with != Unset
            || !self.intensity_filters.is_empty()
            || self.allow_edge_touching != open.allow_edge_touching
            || self.min_size != open.min_size
            || self.max_size != open.max_size
            || self.min_circularity != open.min_circularity
            || self.max_circularity != open.max_circularity
            || self.min_solidity != open.min_solidity
            || self.max_solidity != open.max_solidity
            || self.min_aspect_ratio != open.min_aspect_ratio
            || self.max_aspect_ratio != open.max_aspect_ratio
            || self.min_eccentricity != open.min_eccentricity
            || self.max_eccentricity != open.max_eccentricity
            || self.min_feret != open.min_feret
            || self.max_feret != open.max_feret
    }

    /// Evaluates whether an object matches the classification criteria.
    ///
    /// # Arguments
    /// * `object` - The object to evaluate
    ///
    /// # Returns
    /// `true` if the object matches all criteria, `false` otherwise
    fn matches_criteria(&self, object: &Object, pixel_sizes: &PixelSizes) -> bool {
        let min_area_px = self.size_unit.area_px(self.min_size, pixel_sizes) as usize;
        let max_area_px = match self.max_size {
            NO_LIMIT.. => usize::MAX,
            size => self.size_unit.area_px(size, pixel_sizes) as usize,
        };

        // Check area
        if object.area < min_area_px || object.area > max_area_px {
            return false;
        }

        // Check edge touching
        if object.touches_edge && !self.allow_edge_touching {
            return false;
        }

        // Check circularity. ImageJ's own particle analyzer (see
        // `ParticleAnalyzer.analyzeParticle`) clamps circularity to 1.0 for
        // this comparison specifically - not for the value it reports -
        // since small/blocky shapes can legitimately compute to just above
        // 1.0 (the traced-perimeter algorithm's corner correction slightly
        // undercorrects them), and without the clamp a `max_circularity`
        // left at its default of 1.0 would reject shapes ImageJ itself would
        // still call "circularity 1.0" and keep.
        let mut circularity = object.circularity();
        if circularity > 1.0 && self.max_circularity <= 1.0 {
            circularity = 1.0;
        }
        if circularity < self.min_circularity || circularity > self.max_circularity {
            return false;
        }

        // Check solidity
        // Solidity and Feret need the convex hull - not computed when their
        // range is open (the defaults: every object passes).
        let open = Self::default();
        if self.min_solidity != open.min_solidity || self.max_solidity != open.max_solidity {
            let solidity = object.get_solidity();
            if solidity < self.min_solidity || solidity > self.max_solidity {
                return false;
            }
        }

        // Check aspect ratio
        let aspect_ratio = object.get_aspect_ratio();
        if aspect_ratio < self.min_aspect_ratio || aspect_ratio > self.max_aspect_ratio {
            return false;
        }

        // Check eccentricity (from ellipse fitting)
        let ellipse = object.get_ellipse();
        if ellipse.eccentricity < self.min_eccentricity
            || ellipse.eccentricity > self.max_eccentricity
        {
            return false;
        }

        // Check Feret diameter
        if self.min_feret != open.min_feret || self.max_feret != open.max_feret {
            let feret = self
                .size_unit
                .length_from_px(object.get_feret_diameter(), pixel_sizes);
            if feret < self.min_feret || (feret > self.max_feret && self.max_feret < NO_LIMIT) {
                return false;
            }
        }

        true
    }

    /// Checks the `overlapping_with` criterion: whether `object` intersects at least one
    /// ROI carrying the `overlapping_with` class (indexed in `grid`) by at least
    /// `min_intersection_px`. Always true when `overlapping_with` is Unset (filter disabled).
    fn matches_overlap(
        &self,
        object: &Object,
        cache: &crate::pipeline::pipeline_cache::GlobalPipelineCache,
        grid: &BboxGrid,
        min_intersection_px: usize,
    ) -> bool {
        if self.overlapping_with == Unset {
            return true;
        }

        grid.candidates(object.bbox).iter().any(|other_id| {
            *other_id != object.id
                && cache
                    .object_cache
                    .get(other_id)
                    .and_then(|other| object.overlaps(other))
                    .is_some_and(|intersection| intersection.area >= min_intersection_px)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::pipeline::scope::Scope;
    use bitvec::vec;

    use super::*;
    use crate::image::Point2d;
    use crate::image::{Image, ImageSize};
    use crate::{
        ImageContainer, ImagePlane, ManagedImage,
        image::PixelSizes,
        object::ObjectInit,
        pipeline::{
            pipeline::PipelineImageMeta, pipeline_cache::GlobalPipelineCache,
            pipeline_context::PipelineContext,
        },
    };
    use bitvec::prelude::*;
    use std::path::PathBuf;

    #[test]
    fn test_classification_criteria_default() {
        let criteria = ClassifyObjects::default();
        assert_eq!(criteria.min_size, 0.0);
        assert_eq!(criteria.max_size, 2147483600.0);
        assert!(criteria.allow_edge_touching);
        assert_eq!(criteria.overlapping_with, ObjectClass::Unset);
        assert_eq!(criteria.min_intersection_size, 0.0);
    }

    fn make_ctx() -> PipelineContext {
        let size = ImageSize {
            width: 1,
            height: 1,
        };
        let img = Image::<f32, 1>::new(size, vec![0.0f32]).unwrap();
        let managed = ManagedImage {
            data: img,
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        };
        PipelineContext::new_from_image(
            PathBuf::default(),
            PipelineImageMeta {
                image_tile_info: crate::ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: size.width,
                    height: size.height,
                },
                full_image_width: size,
                is_rgb: false,
                nr_of_bits: 8,
                pixel_sizes: PixelSizes {
                    px_size_x: 1.0,
                    px_size_y: 1.0,
                    px_size_z: 1.0,
                },
            },
            ImageContainer::F32Gray(managed).into(),
        )
        .unwrap()
    }

    fn make_filled_object(id: u128, bbox: [u32; 4], class: ObjectClass) -> Object {
        let [x_min, y_min, x_max, y_max] = bbox;
        // bbox uses inclusive convention: width = xmax - xmin + 1
        let w = (x_max - x_min + 1) as usize;
        let h = (y_max - y_min + 1) as usize;
        let area = w * h;
        let mask_data = BitVec::<u64, Lsb0>::repeat(true, area);
        let mut object = Object::new(ObjectInit {
            id: ObjectId(id),
            bbox,
            mask_data,
            area,
            plane: ImagePlane::default(),
            ..Default::default()
        });
        object.add_object_class(class, Scope::Global).unwrap();
        object
    }

    const CLASS_A: ObjectClass = ObjectClass::Global(1);
    const CLASS_B: ObjectClass = ObjectClass::Global(2);
    const ID_A: u128 = 100_000;
    const ID_B: u128 = 200_000;

    fn run(cmd: &ClassifyObjects, cache: &mut GlobalPipelineCache) {
        cmd.execute(&mut make_ctx(), cache).unwrap();
    }

    /// The Feret limits are lengths in `size_unit`. A 5 x 1 object is 4 px
    /// long (between its outermost pixel centres), at 100 nm per pixel
    /// 400 nm.
    #[test]
    fn the_feret_range_is_in_the_selected_unit() {
        let object = make_filled_object(ID_A, [0, 0, 4, 0], CLASS_A);
        let sizes = PixelSizes {
            px_size_x: 100.0,
            px_size_y: 100.0,
            px_size_z: 0.0,
        };
        let matches = |size_unit, min_feret, max_feret| {
            ClassifyObjects {
                size_unit,
                min_feret,
                max_feret,
                ..Default::default()
            }
            .matches_criteria(&object, &sizes)
        };
        let no_limit = ClassifyObjects::default().max_feret;
        use SizeUnits::{NanoMeter, Pixels};
        assert!(matches(Pixels, 3.5, 4.5));
        assert!(!matches(Pixels, 350.0, 450.0));
        assert!(matches(NanoMeter, 350.0, 450.0));
        assert!(matches(NanoMeter, 350.0, no_limit));
        assert!(!matches(NanoMeter, 3.5, 4.5));
        assert!(!matches(NanoMeter, 450.0, no_limit));
    }

    #[test]
    fn the_default_largest_size_is_no_limit_in_every_unit() {
        // 16 px of 100 µm: 1.6e11 nm², more than the default's number.
        let object = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        let sizes = PixelSizes {
            px_size_x: 100_000.0,
            px_size_y: 100_000.0,
            px_size_z: 0.0,
        };
        for size_unit in [
            SizeUnits::Pixels,
            SizeUnits::NanoMeter,
            SizeUnits::MicroMeter,
        ] {
            let mut cmd = ClassifyObjects {
                size_unit,
                ..Default::default()
            };
            assert!(cmd.matches_criteria(&object, &sizes), "{size_unit:?}");
            cmd.max_size = 15.0;
            assert!(!cmd.matches_criteria(&object, &sizes), "{size_unit:?}");
        }
    }

    #[test]
    fn overlapping_with_unset_by_default_does_not_filter() {
        // Two non-overlapping ROIs, no overlap criterion configured: the criteria (which are
        // otherwise wide open) must match both, exactly as before this feature existed.
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let object_a = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        let object_b = make_filled_object(ID_B, [10, 10, 14, 14], CLASS_B);
        cache.object_cache.insert(object_a.id.clone(), object_a);
        cache.object_cache.insert(object_b.id.clone(), object_b);

        run(&cmd, &mut cache);

        assert!(
            cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global)
        );
        assert!(
            cache
                .object_cache
                .get(&ObjectId(ID_B))
                .unwrap()
                .is_of(&CLASS_B, Scope::Global)
        );
    }

    #[test]
    fn overlapping_with_removes_class_from_non_intersecting_object() {
        // A doesn't overlap B, so with `overlapping_with: CLASS_B` set, A fails the criteria
        // and RemoveAllClassesIfNotMatch strips its class.
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            overlapping_with: CLASS_B,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let object_a = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        let object_b = make_filled_object(ID_B, [10, 10, 14, 14], CLASS_B);
        cache.object_cache.insert(object_a.id.clone(), object_a);
        cache.object_cache.insert(object_b.id.clone(), object_b);

        run(&cmd, &mut cache);

        assert!(
            !cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global),
            "A doesn't intersect any CLASS_B object, so it should fail the criteria"
        );
    }

    #[test]
    fn overlapping_with_keeps_class_on_intersecting_object() {
        // A overlaps B, so with `overlapping_with: CLASS_B` set, A passes the criteria and
        // keeps its class.
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            overlapping_with: CLASS_B,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        // A=[0,4]x[0,4], B=[2,6]x[2,6] -> overlap [2,4]x[2,4]
        let object_a = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        let object_b = make_filled_object(ID_B, [2, 2, 6, 6], CLASS_B);
        cache.object_cache.insert(object_a.id.clone(), object_a);
        cache.object_cache.insert(object_b.id.clone(), object_b);

        run(&cmd, &mut cache);

        assert!(
            cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global),
            "A intersects a CLASS_B object, so it should pass the criteria"
        );
    }

    #[test]
    fn min_intersection_area_rejects_too_small_an_overlap() {
        // A and B overlap by a single pixel ([4,4]x[4,4] = 1 px), but min_intersection_size
        // demands at least 4 - too small an overlap must not count as a match.
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            overlapping_with: CLASS_B,
            min_intersection_size: 4.0,
            size_unit: SizeUnits::Pixels,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        // A=[0,4]x[0,4], B=[4,8]x[4,8] -> overlap is the single pixel (4,4)
        let object_a = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        let object_b = make_filled_object(ID_B, [4, 4, 8, 8], CLASS_B);
        cache.object_cache.insert(object_a.id.clone(), object_a);
        cache.object_cache.insert(object_b.id.clone(), object_b);

        run(&cmd, &mut cache);

        assert!(
            !cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global),
            "overlap area (1px) is below min_intersection_size (4px), so A should fail"
        );
    }

    // -- match_handling: every other test in this file uses
    // `RemoveAllClassesIfNotMatch` - these cover the other 9 `ClassifyMatchHandling`
    // variants, each previously untested. `min_circularity: 2.0` is an
    // unreachable bound (circularity tops out at 1.0) used to force
    // `matches == false` for the "IfNotMatch" cases, since a lone filled
    // rectangular object otherwise passes the wide-open default criteria.

    #[test]
    fn add_output_class_if_match_adds_alongside_the_existing_class() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_B,
            match_handling: ClassifyMatchHandling::AddOutputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        let object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(
            object.is_of(&CLASS_A, Scope::Global),
            "original class must be kept, not replaced"
        );
        assert!(object.is_of(&CLASS_B, Scope::Global));
    }

    #[test]
    fn add_output_class_if_not_match_only_fires_when_criteria_fail() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_B,
            min_circularity: 2.0,
            match_handling: ClassifyMatchHandling::AddOutputClassIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        assert!(
            cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_B, Scope::Global)
        );
    }

    /// `input_classes` selects objects carrying at least one of the listed
    /// classes (not all of them).
    #[test]
    fn input_classes_select_objects_carrying_any_of_them() {
        const CLASS_C: ObjectClass = ObjectClass::Global(3);
        const CLASS_OUT: ObjectClass = ObjectClass::Global(9);
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_OUT,
            match_handling: ClassifyMatchHandling::AddOutputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        for (id, class) in [(ID_A, CLASS_A), (ID_B, CLASS_B), (300_000, CLASS_C)] {
            cache
                .object_cache
                .insert(ObjectId(id), make_filled_object(id, [0, 0, 4, 4], class));
        }
        run(&cmd, &mut cache);

        let classified = |id| {
            cache
                .object_cache
                .get(&ObjectId(id))
                .unwrap()
                .is_of(&CLASS_OUT, Scope::Global)
        };
        assert!(classified(ID_A), "carries one listed class (A)");
        assert!(classified(ID_B), "carries the other listed class (B)");
        assert!(!classified(300_000), "carries none of them");
    }

    /// `origin_segmentation` restricts the objects evaluated, like in the AI
    /// object classifier.
    #[test]
    fn origin_segmentation_restricts_the_classified_objects() {
        const CLASS_OUT: ObjectClass = ObjectClass::Global(9);
        let cmd = ClassifyObjects {
            origin_segmentation: vec![SegmentationClass(2)],
            output_class: CLASS_OUT,
            match_handling: ClassifyMatchHandling::AddOutputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        for (id, seg) in [(ID_A, 1), (ID_B, 2)] {
            let mut object = make_filled_object(id, [0, 0, 4, 4], CLASS_A);
            object.segmentation_class = SegmentationClass(seg);
            cache.object_cache.insert(ObjectId(id), object);
        }
        run(&cmd, &mut cache);

        let classified = |id| {
            cache
                .object_cache
                .get(&ObjectId(id))
                .unwrap()
                .is_of(&CLASS_OUT, Scope::Global)
        };
        assert!(!classified(ID_A), "segmentation class 1 is not selected");
        assert!(classified(ID_B), "segmentation class 2 is");
    }

    /// Input classes and a segmentation class both given: an object must
    /// match both.
    #[test]
    fn input_classes_and_origin_segmentation_must_both_match() {
        const CLASS_OUT: ObjectClass = ObjectClass::Global(9);
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A],
            origin_segmentation: vec![SegmentationClass(2)],
            output_class: CLASS_OUT,
            match_handling: ClassifyMatchHandling::AddOutputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        for (id, class, seg) in [
            (ID_A, CLASS_A, 2),
            (ID_B, CLASS_A, 1),
            (300_000, CLASS_B, 2),
        ] {
            let mut object = make_filled_object(id, [0, 0, 4, 4], class);
            object.segmentation_class = SegmentationClass(seg);
            cache.object_cache.insert(ObjectId(id), object);
        }
        run(&cmd, &mut cache);

        let classified = |id| {
            cache
                .object_cache
                .get(&ObjectId(id))
                .unwrap()
                .is_of(&CLASS_OUT, Scope::Global)
        };
        assert!(classified(ID_A), "input class and segmentation class match");
        assert!(!classified(ID_B), "only the input class matches");
        assert!(!classified(300_000), "only the segmentation class matches");
    }

    /// Neither input classes nor a segmentation class: the step does
    /// nothing - it neither strips classes nor gives a class to an object
    /// an earlier step removed (one without a class left).
    #[test]
    fn without_input_classes_and_origin_segmentation_nothing_changes() {
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        let mut removed = make_filled_object(ID_B, [10, 10, 14, 14], CLASS_A);
        removed.clear_object_classes();
        cache.object_cache.insert(ObjectId(ID_B), removed);

        for (name, match_handling) in [
            ("remove all", ClassifyMatchHandling::RemoveAllClassesIfMatch),
            ("reclassify", ClassifyMatchHandling::ReclassifyIfMatch),
            (
                "add output class",
                ClassifyMatchHandling::AddOutputClassIfMatch,
            ),
        ] {
            let cmd = ClassifyObjects {
                output_class: CLASS_B,
                match_handling,
                ..Default::default()
            };
            run(&cmd, &mut cache);

            let object_a = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
            assert!(object_a.is_of(&CLASS_A, Scope::Global), "{name}");
            assert!(!object_a.is_of(&CLASS_B, Scope::Global), "{name}");
            assert!(
                cache
                    .object_cache
                    .get(&ObjectId(ID_B))
                    .unwrap()
                    .object_classes()
                    .is_empty(),
                "{name}: a removed object stays removed"
            );
        }
    }

    #[test]
    fn remove_input_class_if_match_strips_listed_input_classes_only() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A],
            allow_edge_touching: false,
            match_handling: ClassifyMatchHandling::RemoveInputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let mut object = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        object.add_object_class(CLASS_B, Scope::Global).unwrap();
        cache.object_cache.insert(ObjectId(ID_A), object);
        run(&cmd, &mut cache);

        let object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(
            !object.is_of(&CLASS_A, Scope::Global),
            "listed input class must be removed"
        );
        assert!(
            object.is_of(&CLASS_B, Scope::Global),
            "class not in input_classes must survive"
        );
    }

    #[test]
    fn remove_input_class_if_not_match_only_fires_when_criteria_fail() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A],
            min_circularity: 2.0,
            match_handling: ClassifyMatchHandling::RemoveInputClassIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        assert!(
            !cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global)
        );
    }

    #[test]
    fn remove_output_class_if_match_strips_only_the_output_class() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_A,
            allow_edge_touching: false,
            match_handling: ClassifyMatchHandling::RemoveOutputClassIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let mut object = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        object.add_object_class(CLASS_B, Scope::Global).unwrap();
        cache.object_cache.insert(ObjectId(ID_A), object);
        run(&cmd, &mut cache);

        let object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(!object.is_of(&CLASS_A, Scope::Global));
        assert!(
            object.is_of(&CLASS_B, Scope::Global),
            "only the output class should be touched"
        );
    }

    #[test]
    fn remove_output_class_if_not_match_only_fires_when_criteria_fail() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_A,
            min_circularity: 2.0,
            match_handling: ClassifyMatchHandling::RemoveOutputClassIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        assert!(
            !cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global)
        );
    }

    #[test]
    fn remove_all_classes_if_match_clears_every_class() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            allow_edge_touching: false,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let mut object = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        object.add_object_class(CLASS_B, Scope::Global).unwrap();
        cache.object_cache.insert(ObjectId(ID_A), object);
        run(&cmd, &mut cache);

        assert!(
            cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .object_classes()
                .is_empty()
        );
    }

    /// Remove on match without a criterion (`overlapping_with` Unset, every
    /// range at its default): nothing matches, nothing is removed.
    #[test]
    fn remove_on_match_without_a_criterion_removes_nothing() {
        for (name, match_handling) in [
            ("remove all", ClassifyMatchHandling::RemoveAllClassesIfMatch),
            (
                "remove input",
                ClassifyMatchHandling::RemoveInputClassIfMatch,
            ),
            (
                "remove output",
                ClassifyMatchHandling::RemoveOutputClassIfMatch,
            ),
        ] {
            let cmd = ClassifyObjects {
                input_classes: vec![CLASS_A],
                output_class: CLASS_A,
                match_handling,
                ..Default::default()
            };
            assert!(!cmd.has_criterion());
            let mut cache = GlobalPipelineCache::default();
            cache.object_cache.insert(
                ObjectId(ID_A),
                make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
            );
            run(&cmd, &mut cache);

            assert!(
                object(&cache, ID_A).is_of(&CLASS_A, Scope::Global),
                "{name}"
            );
        }
    }

    /// The other operations still act on every selected object without a
    /// criterion - e.g. reclassify renames a class.
    #[test]
    fn reclassify_on_match_without_a_criterion_still_reclassifies_every_object() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A],
            output_class: CLASS_B,
            match_handling: ClassifyMatchHandling::ReclassifyIfMatch,
            ..Default::default()
        };
        assert!(!cmd.has_criterion());
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        assert!(object(&cache, ID_A).is_of(&CLASS_B, Scope::Global));
    }

    /// Each setting off its default counts as a criterion.
    #[test]
    fn has_criterion_sees_every_narrowed_setting() {
        let open = ClassifyObjects::default();
        assert!(!open.has_criterion());
        let narrowed = [
            ClassifyObjects {
                overlapping_with: CLASS_B,
                ..Default::default()
            },
            ClassifyObjects {
                intensity_filters: vec![intensity_filter(
                    0,
                    IntensityMetric::Avg,
                    IntensityComparison::Above,
                    0.0,
                )],
                ..Default::default()
            },
            ClassifyObjects {
                allow_edge_touching: false,
                ..Default::default()
            },
            ClassifyObjects {
                min_size: 1.0,
                ..Default::default()
            },
            ClassifyObjects {
                max_size: 1000.0,
                ..Default::default()
            },
            ClassifyObjects {
                min_circularity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                max_circularity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                min_solidity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                max_solidity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                min_aspect_ratio: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                max_aspect_ratio: 2.0,
                ..Default::default()
            },
            ClassifyObjects {
                min_eccentricity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                max_eccentricity: 0.5,
                ..Default::default()
            },
            ClassifyObjects {
                min_feret: 1.0,
                ..Default::default()
            },
            ClassifyObjects {
                max_feret: 1000.0,
                ..Default::default()
            },
        ];
        for (i, cmd) in narrowed.iter().enumerate() {
            assert!(cmd.has_criterion(), "setting {i}");
        }
    }

    #[test]
    fn reclassify_if_match_replaces_every_class_with_the_output_class() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_B,
            match_handling: ClassifyMatchHandling::ReclassifyIfMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        let object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(!object.is_of(&CLASS_A, Scope::Global));
        assert!(object.is_of(&CLASS_B, Scope::Global));
        assert_eq!(
            object.object_classes().len(),
            1,
            "reclassify should leave exactly the output class"
        );
    }

    #[test]
    fn reclassify_if_not_match_only_fires_when_criteria_fail() {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            output_class: CLASS_B,
            min_circularity: 2.0,
            match_handling: ClassifyMatchHandling::ReclassifyIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(
            ObjectId(ID_A),
            make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A),
        );
        run(&cmd, &mut cache);

        let object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(!object.is_of(&CLASS_A, Scope::Global));
        assert!(object.is_of(&CLASS_B, Scope::Global));
    }

    // -- intensity_filters. `make_ctx` is an 8-bit image, so a `Bit`
    // threshold of 51 is 0.2 normalized.

    /// Lone CLASS_A object whose channel-1 intensity has the given
    /// normalized average, and sum = 10 * average.
    fn object_with_avg_intensity(avg: f64) -> GlobalPipelineCache {
        let mut object = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        object.intensities.insert(
            1,
            crate::object::Intensity {
                avg_intensity: avg,
                sum_intensity: avg * 10.0,
                ..Default::default()
            },
        );
        let mut cache = GlobalPipelineCache::default();
        cache.object_cache.insert(ObjectId(ID_A), object);
        cache
    }

    fn intensity_filter(
        channel: u32,
        metric: IntensityMetric,
        comparison: IntensityComparison,
        threshold: f32,
    ) -> IntensityFilter {
        IntensityFilter {
            channel: ImageChannelIdx(channel),
            metric,
            comparison,
            threshold,
            unit: PixelUnits::Bit,
        }
    }

    fn keeps_class_with(filters: Vec<IntensityFilter>, avg: f64) -> bool {
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            intensity_filters: filters,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = object_with_avg_intensity(avg);
        run(&cmd, &mut cache);
        cache
            .object_cache
            .get(&ObjectId(ID_A))
            .unwrap()
            .is_of(&CLASS_A, Scope::Global)
    }

    #[test]
    fn intensity_filter_above_keeps_only_brighter_objects() {
        let brighter_than_51 = || {
            vec![intensity_filter(
                1,
                IntensityMetric::Avg,
                IntensityComparison::Above,
                51.0,
            )]
        };
        assert!(keeps_class_with(brighter_than_51(), 0.3));
        assert!(!keeps_class_with(brighter_than_51(), 0.1));
    }

    #[test]
    fn intensity_filter_below_keeps_only_darker_objects() {
        let darker_than_51 = || {
            vec![intensity_filter(
                1,
                IntensityMetric::Avg,
                IntensityComparison::Below,
                51.0,
            )]
        };
        assert!(keeps_class_with(darker_than_51(), 0.1));
        assert!(!keeps_class_with(darker_than_51(), 0.3));
    }

    #[test]
    fn intensity_filter_comparison_is_strict_at_the_threshold() {
        // 0.25 is exact in binary, so the object sits exactly on the
        // threshold: neither brighter nor darker than it.
        for comparison in [IntensityComparison::Above, IntensityComparison::Below] {
            let filter = IntensityFilter {
                threshold: 0.25,
                unit: PixelUnits::Relative,
                ..intensity_filter(1, IntensityMetric::Avg, comparison, 0.0)
            };
            assert!(!keeps_class_with(vec![filter], 0.25));
        }
    }

    #[test]
    fn intensity_filter_compares_the_selected_metric() {
        // avg 0.1 (25.5 gray), sum 1.0 (255 gray): only the sum is above 100.
        let above_100 = |metric| {
            vec![intensity_filter(
                1,
                metric,
                IntensityComparison::Above,
                100.0,
            )]
        };
        assert!(keeps_class_with(above_100(IntensityMetric::Sum), 0.1));
        assert!(!keeps_class_with(above_100(IntensityMetric::Avg), 0.1));
    }

    #[test]
    fn intensity_filter_threshold_honors_the_unit() {
        let mut filter =
            intensity_filter(1, IntensityMetric::Avg, IntensityComparison::Above, 20.0);
        filter.unit = PixelUnits::Percent; // 20 % = 0.2
        let filter_rel = IntensityFilter {
            threshold: 0.2,
            unit: PixelUnits::Relative,
            ..intensity_filter(1, IntensityMetric::Avg, IntensityComparison::Above, 0.0)
        };
        assert!(keeps_class_with(vec![filter], 0.25));
        assert!(!keeps_class_with(vec![filter_rel], 0.15));
    }

    #[test]
    fn intensity_filters_must_all_match_to_select_a_range() {
        let range = || {
            vec![
                intensity_filter(1, IntensityMetric::Avg, IntensityComparison::Above, 51.0),
                intensity_filter(1, IntensityMetric::Avg, IntensityComparison::Below, 102.0),
            ]
        };
        assert!(keeps_class_with(range(), 0.3), "inside (51, 102)");
        assert!(!keeps_class_with(range(), 0.1), "below the range");
        assert!(!keeps_class_with(range(), 0.5), "above the range");
    }

    #[test]
    fn intensity_filter_on_an_unmeasured_channel_never_matches() {
        // Both comparisons fail: a missing measurement isn't "0 intensity".
        for comparison in [IntensityComparison::Above, IntensityComparison::Below] {
            let filters = vec![intensity_filter(7, IntensityMetric::Avg, comparison, 51.0)];
            assert!(!keeps_class_with(filters, 0.3));
        }
    }

    #[test]
    fn overlapping_with_ignores_self_intersection() {
        // The overlap candidate bucket can legitimately include the object being evaluated
        // itself (e.g. `overlapping_with` set to one of the object's own classes). It must not
        // be allowed to "intersect itself" to pass the criteria.
        let cmd = ClassifyObjects {
            input_classes: vec![CLASS_A, CLASS_B],
            overlapping_with: CLASS_A,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
            ..Default::default()
        };
        let mut cache = GlobalPipelineCache::default();
        let object_a = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        cache.object_cache.insert(object_a.id.clone(), object_a);

        run(&cmd, &mut cache);

        assert!(
            !cache
                .object_cache
                .get(&ObjectId(ID_A))
                .unwrap()
                .is_of(&CLASS_A, Scope::Global),
            "a lone object must not be considered as intersecting itself"
        );
    }

    /// End-to-end cross-check of the grid-pruned `matches_overlap` scan against an
    /// independent naive O(N*M) reference computed directly here with `Object::overlaps`
    /// (bypassing `BboxGrid` entirely) - across many randomized layouts with size and
    /// position variance (small/large mixes, dense clusters, near-misses, wide empty
    /// gaps). Complements
    /// `spatial_grid::tests::randomized_layouts_never_miss_a_true_bbox_intersection`
    /// (which only checks the grid's candidate lists in isolation, not this criterion
    /// built on top of them).
    #[test]
    fn randomized_overlapping_with_matches_naive_pairwise_reference() {
        struct Rng(u32);
        impl Rng {
            fn next(&mut self) -> u32 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 17;
                self.0 ^= self.0 << 5;
                self.0
            }
            fn range(&mut self, n: u32) -> u32 {
                self.next() % n
            }
        }

        for seed in 1..12u32 {
            let mut rng = Rng(seed * 104_729 + 1);
            let mut cache = GlobalPipelineCache::default();
            let mut subject_ids = Vec::new();
            let mut candidate_ids = Vec::new();
            let mut next_id: u128 = 1;

            // Subjects (CLASS_A) - the objects being classified.
            for _ in 0..25 {
                let w = 1 + rng.range(20);
                let h = 1 + rng.range(20);
                let x = rng.range(50);
                let y = rng.range(50);
                let object = make_filled_object(next_id, [x, y, x + w, y + h], CLASS_A);
                next_id += 1;
                subject_ids.push(object.id.clone());
                cache.object_cache.insert(object.id.clone(), object);
            }
            // Candidates (CLASS_B) - the `overlapping_with` ROIs.
            for _ in 0..25 {
                let w = 1 + rng.range(20);
                let h = 1 + rng.range(20);
                let x = rng.range(50);
                let y = rng.range(50);
                let object = make_filled_object(next_id, [x, y, x + w, y + h], CLASS_B);
                next_id += 1;
                candidate_ids.push(object.id.clone());
                cache.object_cache.insert(object.id.clone(), object);
            }

            // Naive reference, computed before `execute` mutates anything: whether each
            // subject truly overlaps at least one candidate.
            let expected: std::collections::HashMap<ObjectId, bool> = subject_ids
                .iter()
                .map(|subject_id| {
                    let subject = cache.object_cache.get(subject_id).unwrap();
                    let overlaps_any = candidate_ids.iter().any(|candidate_id| {
                        cache
                            .object_cache
                            .get(candidate_id)
                            .and_then(|candidate| subject.overlaps(candidate))
                            .is_some()
                    });
                    (subject_id.clone(), overlaps_any)
                })
                .collect();

            let cmd = ClassifyObjects {
                input_classes: vec![CLASS_A, CLASS_B],
                overlapping_with: CLASS_B,
                match_handling: ClassifyMatchHandling::RemoveAllClassesIfNotMatch,
                ..Default::default()
            };
            run(&cmd, &mut cache);

            for subject_id in &subject_ids {
                let still_has_class = cache
                    .object_cache
                    .get(subject_id)
                    .unwrap()
                    .is_of(&CLASS_A, Scope::Global);
                assert_eq!(
                    still_has_class, expected[subject_id],
                    "seed {seed}: subject {subject_id:?} - grid-pruned overlap result \
                     diverged from the naive pairwise reference"
                );
            }
        }
    }

    // ---- Scopes: two instances of one module ----

    const LOCAL_SEED: ObjectClass = ObjectClass::Local(1);

    fn scope(n: u32) -> Scope {
        Scope::Scoped(crate::pipeline::scope::ScopeId(n))
    }

    /// A filled object with the local class `LOCAL_SEED` of `scope`.
    fn local_object(id: u128, x: u32, scope: Scope) -> Object {
        let mut object = make_filled_object(id, [x, 0, x + 4, 4], CLASS_A);
        object.clear_object_classes();
        object.add_object_class(LOCAL_SEED, scope).unwrap();
        object
    }

    fn run_in(cmd: &ClassifyObjects, cache: &mut GlobalPipelineCache, scope: Scope) {
        let mut ctx = make_ctx();
        ctx.scope = scope;
        cmd.execute(&mut ctx, cache).unwrap();
    }

    fn object(cache: &GlobalPipelineCache, id: u128) -> &Object {
        cache.object_cache.get(&ObjectId(id)).unwrap()
    }

    #[test]
    fn two_instances_with_the_same_local_class_dont_see_each_others_objects() {
        let mut cache = GlobalPipelineCache::default();
        for object in [
            local_object(ID_A, 0, scope(1)),
            local_object(ID_B, 10, scope(2)),
        ] {
            cache.object_cache.insert(object.id.clone(), object);
        }
        // Instance 1 turns its seeds into project objects.
        let reclassify = ClassifyObjects {
            input_classes: vec![LOCAL_SEED],
            match_handling: ClassifyMatchHandling::ReclassifyIfMatch,
            output_class: CLASS_B,
            ..Default::default()
        };
        run_in(&reclassify, &mut cache, scope(1));

        let a = object(&cache, ID_A);
        assert_eq!(a.scope(), Scope::Global, "reclassified: now the project's");
        assert!(a.is_of(&CLASS_B, Scope::Global));
        let b = object(&cache, ID_B);
        assert_eq!(b.scope(), scope(2), "instance 2's seed is untouched");
        assert!(b.is_of(&LOCAL_SEED, scope(2)));
        assert!(!b.is_of(&LOCAL_SEED, scope(1)));
    }

    #[test]
    fn all_objects_means_the_projects_and_the_own_scopes() {
        let mut cache = GlobalPipelineCache::default();
        let global = make_filled_object(ID_A, [0, 0, 4, 4], CLASS_A);
        for object in [global, local_object(ID_B, 10, scope(1))] {
            cache.object_cache.insert(object.id.clone(), object);
        }
        // No input classes, a segmentation class only: every object of it
        // the command sees loses its classes (none touches the edge).
        let clear_all = ClassifyObjects {
            origin_segmentation: vec![SegmentationClass(0)],
            allow_edge_touching: false,
            match_handling: ClassifyMatchHandling::RemoveAllClassesIfMatch,
            ..Default::default()
        };
        run_in(&clear_all, &mut cache, scope(2));

        assert!(
            object(&cache, ID_A).object_classes().is_empty(),
            "global: seen"
        );
        assert!(
            object(&cache, ID_B).is_of(&LOCAL_SEED, scope(1)),
            "another instance's object: not seen"
        );
    }

    #[test]
    fn adding_a_project_class_to_a_local_object_is_refused() {
        let mut cache = GlobalPipelineCache::default();
        let seed = local_object(ID_A, 0, scope(1));
        cache.object_cache.insert(seed.id.clone(), seed);
        let add = ClassifyObjects {
            input_classes: vec![LOCAL_SEED],
            match_handling: ClassifyMatchHandling::AddOutputClassIfMatch,
            output_class: CLASS_B,
            ..Default::default()
        };
        let mut ctx = make_ctx();
        ctx.scope = scope(1);
        let error = add.execute(&mut ctx, &mut cache).unwrap_err().to_string();
        assert!(
            error.contains("local classes and project classes"),
            "{error}"
        );
    }

    /// A filled `w` x `h` rectangle with its moments (for the ellipse).
    fn rectangle_with_moments(w: u32, h: u32) -> Object {
        let (mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for y in 0..h as u64 {
            for x in 0..w as u64 {
                sx += x;
                sy += y;
                sxx += x * x;
                syy += y * y;
                sxy += x * y;
            }
        }
        let area = (w * h) as usize;
        Object::new(ObjectInit {
            id: ObjectId(1),
            bbox: [0, 0, w - 1, h - 1],
            mask_data: BitVec::<u64, Lsb0>::repeat(true, area),
            area,
            sum_x: sx,
            sum_y: sy,
            sum_x2: sxx,
            sum_y2: syy,
            sum_xy: sxy,
            ..Default::default()
        })
    }

    fn unit_pixels() -> PixelSizes {
        PixelSizes {
            px_size_x: 1.0,
            px_size_y: 1.0,
            px_size_z: 1.0,
        }
    }

    /// The open defaults keep every object; each shape range rejects an
    /// object just outside it and keeps one just inside.
    #[test]
    fn each_shape_range_rejects_an_object_just_outside_it() {
        let object = rectangle_with_moments(6, 2);
        let px = unit_pixels();
        let open = ClassifyObjects::default();
        assert!(open.matches_criteria(&object, &px));

        let solidity = object.get_solidity();
        let aspect = object.get_aspect_ratio();
        let eccentricity = object.get_ellipse().eccentricity;
        assert!(aspect > 1.5, "a 6 x 2 box is elongated: {aspect}");
        assert!(eccentricity > 0.5, "{eccentricity}");
        type Change = Box<dyn Fn(&mut ClassifyObjects)>;
        let outside: Vec<(&str, Change)> = vec![
            (
                "solidity",
                Box::new(move |c| c.max_solidity = solidity - 0.01),
            ),
            (
                "solidity",
                Box::new(move |c| c.min_solidity = solidity + 0.01),
            ),
            (
                "aspect",
                Box::new(move |c| c.max_aspect_ratio = aspect - 0.01),
            ),
            (
                "aspect",
                Box::new(move |c| c.min_aspect_ratio = aspect + 0.01),
            ),
            (
                "eccentricity",
                Box::new(move |c| c.max_eccentricity = eccentricity - 0.01),
            ),
            (
                "eccentricity",
                Box::new(move |c| c.min_eccentricity = eccentricity + 0.01),
            ),
        ];
        for (what, change) in outside {
            let mut cmd = ClassifyObjects::default();
            change(&mut cmd);
            assert!(!cmd.matches_criteria(&object, &px), "{what}");
        }
        let mut inside = ClassifyObjects::default();
        inside.min_solidity = solidity - 0.01;
        inside.max_solidity = solidity + 0.01;
        inside.min_aspect_ratio = aspect - 0.01;
        inside.max_aspect_ratio = aspect + 0.01;
        inside.min_eccentricity = eccentricity - 0.01;
        inside.max_eccentricity = eccentricity + 0.01;
        assert!(inside.matches_criteria(&object, &px));
    }

    /// An object touching the edge is kept only when that's allowed.
    #[test]
    fn an_edge_object_is_rejected_unless_allowed() {
        let mut object = rectangle_with_moments(3, 3);
        object.touches_edge = true;
        let px = unit_pixels();
        let mut cmd = ClassifyObjects::default();
        assert!(cmd.matches_criteria(&object, &px));
        cmd.allow_edge_touching = false;
        assert!(!cmd.matches_criteria(&object, &px));
        object.touches_edge = false;
        assert!(cmd.matches_criteria(&object, &px));
    }

    /// Min and Max compare the object's darkest and brightest pixel; a Bit
    /// threshold is a gray value of the image's bit depth.
    #[test]
    fn min_and_max_intensity_filters_compare_the_extreme_pixels() {
        let mut object = rectangle_with_moments(2, 2);
        object.intensities.insert(
            0,
            crate::Intensity {
                min_intensity: 10.0 / 255.0,
                max_intensity: 200.0 / 255.0,
                avg_intensity: 100.0 / 255.0,
                ..Default::default()
            },
        );
        let filter = |metric, comparison, threshold| IntensityFilter {
            channel: ImageChannelIdx(0),
            metric,
            comparison,
            threshold,
            unit: PixelUnits::Bit,
        };
        use IntensityComparison::{Above, Below};
        assert!(filter(IntensityMetric::Min, Above, 5.0).matches(&object, 8));
        assert!(!filter(IntensityMetric::Min, Above, 20.0).matches(&object, 8));
        assert!(filter(IntensityMetric::Max, Above, 150.0).matches(&object, 8));
        assert!(!filter(IntensityMetric::Max, Above, 210.0).matches(&object, 8));
        assert!(filter(IntensityMetric::Max, Below, 210.0).matches(&object, 8));
        // In 16 bit, 150 is a much smaller fraction: the max is above it too,
        // and the min (10/255 = 0.039) is above 150/65535.
        assert!(filter(IntensityMetric::Min, Above, 150.0).matches(&object, 16));
        // No measurement of channel 1: never matches.
        let mut other = filter(IntensityMetric::Max, Below, 1e9);
        other.channel = ImageChannelIdx(1);
        assert!(!other.matches(&object, 8));
    }
}
