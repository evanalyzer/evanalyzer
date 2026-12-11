// Copyright 2026 Joachim Danmayr.
// Licensed under the PolyForm Noncommercial License 1.0.0.

// @generated - do not edit by hand
#[allow(unused_imports)]
use crate::settings::modules::ParamValue;
#[allow(unused_imports)]
use crate::types::classes::{ModelClass, ModelSegmentationClass};
use crate::{
    core_types::{ImageAddress, ImageChannelIdx, MemoryId, PixelUnits, SizeUnits, SizeUnitsRel},
    types::classes::{ObjectClass, SegmentationClass},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::collections::BTreeMap;
use std::path::PathBuf;

// ============ ENUM SETTINGS ============

/// What to do with an object's class labels once the model has predicted (and
/// `segmentation_mapping` has remapped) a class for it.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectAiObjectClassifierAiClassifyMatchHandlingSettings {
    #[default]
    #[serde(
        alias = "add-output-class-if-match",
        alias = "addOutputClassIfMatch",
        alias = "add_output_class_if_match"
    )]
    AddOutputClassIfMatch,
    #[serde(
        alias = "reclassify-if-match",
        alias = "reclassifyIfMatch",
        alias = "reclassify_if_match"
    )]
    ReclassifyIfMatch,
}

/// How the reference is shifted onto the target.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelAlignmentSettings {
    /// Estimated per image (phase correlation).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "auto")]
    Auto {
        /// Larger shifts (px) are not believed: the fallback is used.
        #[schemars(range(min = 0, max = 100))]
        max_shift: f32,
        /// Below this quality (0 - 1) the fallback is used.
        #[schemars(range(min = 0, max = 1))]
        min_quality: f32,
        /// Shift right (+) used when the estimate isn't believed (px).
        #[schemars(range(min = -100, max = 100))]
        fallback_dx: f32,
        /// Shift down (+) used when the estimate isn't believed (px).
        #[schemars(range(min = -100, max = 100))]
        fallback_dy: f32,
    },
    /// A fixed shift of the reference.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "fixed")]
    Fixed {
        /// Shift right (+) or left (−) in pixels.
        #[schemars(range(min = -100, max = 100))]
        dx: f32,
        /// Shift down (+) or up (−) in pixels.
        #[schemars(range(min = -100, max = 100))]
        dy: f32,
    },
    /// Not shifted.
    #[serde(alias = "none")]
    None,
}

impl Default for MathSubtractReferenceChannelAlignmentSettings {
    fn default() -> Self {
        Self::Auto {
            max_shift: 5.0f32,
            min_quality: 0.3f32,
            fallback_dx: 0.0f32,
            fallback_dy: 0.0f32,
        }
    }
}

/// On which planes an annotation is used.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectLoadAnnotaedObjectsAnnotationUseSettings {
    /// Where it was drawn: an annotation of a plane on that plane, one
    /// drawn on a z-projection in analyses on a z-projection. An analysis on
    /// a z-projection uses every annotation of the time point.
    #[default]
    #[serde(alias = "own-plane", alias = "ownPlane", alias = "own_plane")]
    OwnPlane,
    /// On every plane of its time point, wherever it was drawn - e.g. a
    /// region outlined once in a Max view, analysed plane by plane.
    #[serde(alias = "every-plane", alias = "everyPlane", alias = "every_plane")]
    EveryPlane,
    /// On every plane and time point - e.g. a fixed region in a time
    /// series.
    #[serde(
        alias = "every-plane-and-time-point",
        alias = "everyPlaneAndTimePoint",
        alias = "every_plane_and_time_point"
    )]
    EveryPlaneAndTimePoint,
}

/// How the estimated illumination field is combined with the original image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersIlluminationCorrectionApplyMethodSettings {
    /// `corrected = image * mean(field) / field`. Multiplicative correction
    /// that preserves overall image brightness - the right default for
    /// gain/vignetting-style illumination problems.
    #[default]
    #[serde(alias = "divide")]
    Divide,
    /// `corrected = image - (field - mean(field))`. Additive correction.
    #[serde(alias = "subtract")]
    Subtract,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationThresholdAveragingSettings {
    #[default]
    #[serde(alias = "mean")]
    Mean,
    #[serde(alias = "median")]
    Median,
}

/// The background removed from both channels.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelBackgroundSettings {
    /// The median over a circle (as Median Subtract).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "median")]
    Median {
        /// Radius (px): a little larger than the structures.
        #[schemars(range(min = 1, max = 200))]
        radius: f32,
    },
    /// Rolling Ball.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "rolling-ball", alias = "rollingBall", alias = "rolling_ball")]
    RollingBall {
        /// Radius of the ball (px).
        #[schemars(range(min = 1, max = 200))]
        radius: f32,
    },
    /// No background removed.
    #[serde(alias = "none")]
    None,
}

impl Default for MathSubtractReferenceChannelBackgroundSettings {
    fn default() -> Self {
        Self::Median { radius: 30.0f32 }
    }
}

/// The geometric shape used to probe the image intensity surface.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersRollingBallBallTypeSettings {
    /// A spherical cap.
    ///
    /// This is the traditional ImageJ algorithm. Best for images with
    /// distinct, round features like cells or particles.
    #[default]
    #[serde(alias = "ball")]
    Ball,
    /// A sliding parabolic surface.
    ///
    /// Mathematically smoother at the edges than the Ball, often
    /// resulting in fewer artifacts on complex gradients.
    #[serde(alias = "paraboloid")]
    Paraboloid,
}

/// The camera's offset (its black level).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelCameraOffsetSettings {
    /// No offset subtracted.
    #[serde(alias = "none")]
    None,
    /// Fixed offsets per channel.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "manual")]
    Manual {
        /// Offset of the target.
        #[schemars(range(min = 0, max = 65535))]
        target: f32,
        /// Offset of the reference.
        #[schemars(range(min = 0, max = 65535))]
        reference: f32,
    },
}

impl Default for MathSubtractReferenceChannelCameraOffsetSettings {
    fn default() -> Self {
        Self::None {}
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathLoadChannelChannelZProjectionSettings {
    #[default]
    #[serde(alias = "auto")]
    Auto,
    #[serde(alias = "none")]
    None,
    #[serde(
        alias = "max-intensity",
        alias = "maxIntensity",
        alias = "max_intensity"
    )]
    MaxIntensity,
    #[serde(
        alias = "min-intensity",
        alias = "minIntensity",
        alias = "min_intensity"
    )]
    MinIntensity,
    #[serde(
        alias = "avg-intensity",
        alias = "avgIntensity",
        alias = "avg_intensity"
    )]
    AvgIntensity,
    #[serde(
        alias = "sum-intensity",
        alias = "sumIntensity",
        alias = "sum_intensity"
    )]
    SumIntensity,
    #[serde(
        alias = "take-the-middle",
        alias = "takeTheMiddle",
        alias = "take_the_middle"
    )]
    TakeTheMiddle,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[allow(clippy::enum_variant_names)]
pub enum ObjectClassifyObjectsClassifyMatchHandlingSettings {
    #[default]
    #[serde(
        alias = "add-output-class-if-match",
        alias = "addOutputClassIfMatch",
        alias = "add_output_class_if_match"
    )]
    AddOutputClassIfMatch,
    #[serde(
        alias = "add-output-class-if-not-match",
        alias = "addOutputClassIfNotMatch",
        alias = "add_output_class_if_not_match"
    )]
    AddOutputClassIfNotMatch,
    #[serde(
        alias = "remove-input-class-if-match",
        alias = "removeInputClassIfMatch",
        alias = "remove_input_class_if_match"
    )]
    RemoveInputClassIfMatch,
    #[serde(
        alias = "remove-input-class-if-not-match",
        alias = "removeInputClassIfNotMatch",
        alias = "remove_input_class_if_not_match"
    )]
    RemoveInputClassIfNotMatch,
    #[serde(
        alias = "remove-output-class-if-match",
        alias = "removeOutputClassIfMatch",
        alias = "remove_output_class_if_match"
    )]
    RemoveOutputClassIfMatch,
    #[serde(
        alias = "remove-output-class-if-not-match",
        alias = "removeOutputClassIfNotMatch",
        alias = "remove_output_class_if_not_match"
    )]
    RemoveOutputClassIfNotMatch,
    #[serde(
        alias = "remove-all-classes-if-match",
        alias = "removeAllClassesIfMatch",
        alias = "remove_all_classes_if_match"
    )]
    RemoveAllClassesIfMatch,
    #[serde(
        alias = "remove-all-classes-if-not-match",
        alias = "removeAllClassesIfNotMatch",
        alias = "remove_all_classes_if_not_match"
    )]
    RemoveAllClassesIfNotMatch,
    #[serde(
        alias = "reclassify-if-match",
        alias = "reclassifyIfMatch",
        alias = "reclassify_if_match"
    )]
    ReclassifyIfMatch,
    #[serde(
        alias = "reclassify-if-not-match",
        alias = "reclassifyIfNotMatch",
        alias = "reclassify_if_not_match"
    )]
    ReclassifyIfNotMatch,
}

/// Which overlapping objects count as partners.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectColocObjectsColocMultiplicitySettings {
    /// Every overlapping object meeting the minimum overlap is a partner -
    /// a spot touching two others has two.
    #[default]
    #[serde(alias = "many-to-many", alias = "manyToMany", alias = "many_to_many")]
    ManyToMany,
    /// Only the partner with the largest overlap, per class - e.g. a small
    /// object on the border of two larger ones picks the larger overlap;
    /// ties go to the one further up (then further left).
    #[serde(alias = "one-to-one", alias = "oneToOne", alias = "one_to_one")]
    OneToOne,
    /// Only objects of these classes may have more than one partner; every
    /// other class in `classes_to_coloc` is capped to its best-overlapping
    /// one. E.g. with `classes_to_coloc: [Cell, Spot]` and `MultiFor([Cell])`,
    /// a cell can have any number of spots, but each spot one cell (the one
    /// it overlaps most). Kept for older pipelines - Relate Objects links
    /// spots to cells.
    #[serde(alias = "multi-for", alias = "multiFor", alias = "multi_for")]
    MultiFor(Vec<ObjectClass>),
}

/// How the illumination field is estimated from the block-reduced image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersIlluminationCorrectionCorrectionMethodSettings {
    /// Block *mean*. The right default for typical uneven illumination
    /// (vignetting, uneven excitation): every block contributes its average
    /// brightness to the estimated field.
    #[default]
    #[serde(alias = "regular")]
    Regular,
    /// Block *minimum*. Use this when dense or bright foreground objects
    /// would otherwise pull the mean-based estimate upward - the minimum
    /// hugs the true background floor instead.
    #[serde(alias = "background")]
    Background,
}

/// How Costes' automatic thresholds are searched for - a trade-off between
/// speed and how exactly the threshold is found.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeasureColocalizationCostesMethodSettings {
    /// No Costes values.
    #[default]
    #[serde(alias = "off")]
    Off,
    /// A shrinking window of candidates - a few passes over the image, also
    /// for 16-bit images.
    #[serde(alias = "faster")]
    Faster,
    /// Candidates from the top down, skipping while far off (slow on 16-bit
    /// images).
    #[serde(alias = "fast")]
    Fast,
    /// Every candidate from the top down (very slow on 16-bit images).
    #[serde(alias = "accurate")]
    Accurate,
}

/// The area the shift and factor are estimated over.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelEstimationScopeSettings {
    /// The whole image - per tile for now on an image larger than 4096 px
    /// (logged).
    #[default]
    #[serde(alias = "image")]
    Image,
    /// Each tile on its own.
    #[serde(alias = "tile")]
    Tile,
}

/// How the rules combine.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeasureExcludeImageExcludeWhenSettings {
    /// One rule met is enough.
    #[default]
    #[serde(alias = "any-rule", alias = "anyRule", alias = "any_rule")]
    AnyRule,
    /// Every rule must be met.
    #[serde(alias = "all-rules", alias = "allRules", alias = "all_rules")]
    AllRules,
}

/// How the scale factor `a` is set.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelFactorSettings {
    /// Fitted per image: a robust line through the structure's pixels
    /// (reference above its noise), pixels bright in only one channel left
    /// out - EVs in the target as well as dots in the reference only (e.g.
    /// dye aggregates). The fit is used when it is precise (see Max
    /// Uncertainty). A precise factor of about 0 is a result too (the
    /// target shows nothing of the reference, e.g. a field without serum):
    /// a negative one is set to 0.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "robust-fit", alias = "robustFit", alias = "robust_fit")]
    RobustFit {
        /// Fit pixels: reference above its median + this × its noise.
        #[schemars(range(min = 0, max = 100))]
        noise_factor: f32,
        /// Fit pixels: reference also above this percentile.
        #[schemars(range(min = 0, max = 100))]
        min_percentile: f32,
        /// Pixels this many times the noise above the line (EVs) or below
        /// it (dots in the reference only) are left out.
        #[schemars(range(min = 0.5, max = 100))]
        outlier_k: f32,
        /// Fit the offset `b` too; otherwise the line goes through 0.
        fit_offset: bool,
        /// The fit is used when its uncertainty moves the subtracted signal
        /// at the reference's bright pixels (99th percentile of the fit
        /// pixels) by less than this many times the noise; otherwise the
        /// fallback. Unlike R² it accepts a precise factor of about 0
        /// (nothing of the reference in the target). Real images: 0.01 -
        /// 0.05.
        #[schemars(range(min = 0.01, max = 10))]
        max_uncertainty: f32,
        /// The factor used when the fit fails (0 = subtract nothing).
        #[schemars(range(min = 0, max = 1000))]
        fallback: f32,
        /// A fitted factor below this uses the fallback.
        #[schemars(range(min = 0, max = 1000))]
        min_value: f32,
        /// A fitted factor above this uses the fallback.
        #[schemars(range(min = 0, max = 1000))]
        max_value: f32,
    },
    /// A fixed factor (e.g. measured on single-stain controls).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "fixed")]
    Fixed {
        /// The factor `a`. (Not named `value`: the generated settings code
        /// has a parameter of that name.)
        #[schemars(range(min = 0, max = 1000))]
        factor: f32,
    },
    /// From the exposure times: `a = calibration · t_target / t_reference`.
    #[serde(rename_all = "camelCase")]
    #[serde(
        alias = "exposure-ratio",
        alias = "exposureRatio",
        alias = "exposure_ratio"
    )]
    ExposureRatio {
        /// The factor at equal exposure times.
        #[schemars(range(min = 0, max = 1000))]
        calibration: f32,
        /// Exposure time of the target (ms).
        #[schemars(range(min = 0.001, max = 1000000))]
        exposure_target_ms: f32,
        /// Exposure time of the reference (ms).
        #[schemars(range(min = 0.001, max = 1000000))]
        exposure_reference_ms: f32,
    },
}

impl Default for MathSubtractReferenceChannelFactorSettings {
    fn default() -> Self {
        Self::RobustFit {
            noise_factor: 4.0f32,
            min_percentile: 50.0f32,
            outlier_k: 3.0f32,
            fit_offset: true,
            max_uncertainty: 0.25f32,
            fallback: 0.0f32,
            min_value: 0.0f32,
            max_value: 100.0f32,
        }
    }
}

/// How the red, green and blue of a pixel become one gray value.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersColorToGrayscaleGrayscaleMethodSettings {
    /// The brightness as the eye sees it: 0.2126 R + 0.7152 G + 0.0722 B
    /// (ITU-R BT.709).
    #[default]
    #[serde(alias = "brightness")]
    Brightness,
    /// The red channel alone.
    #[serde(alias = "red")]
    Red,
    /// The green channel alone - often the best contrast in H&E.
    #[serde(alias = "green")]
    Green,
    /// The blue channel alone.
    #[serde(alias = "blue")]
    Blue,
    /// (R + G + B) / 3 - the gray value intensities of a colour image are
    /// measured with, as in ImageJ.
    #[serde(alias = "average")]
    Average,
    /// The brightest of R, G and B per pixel (HSV value, as Color Filter
    /// uses).
    #[serde(alias = "maximum")]
    Maximum,
    /// 1 − brightness: stained tissue bright on a dark background, as
    /// Threshold expects objects - for brightfield slides.
    #[serde(alias = "darkness")]
    Darkness,
}

/// The image [`GrowRegions`] grows its regions through.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsGrowChannelSettings {
    /// The pipeline's image as it is at this step.
    #[default]
    #[serde(
        alias = "pipeline-step",
        alias = "pipelineStep",
        alias = "pipeline_step"
    )]
    PipelineStep,
    /// An image channel as it was read.
    #[serde(
        alias = "image-channel",
        alias = "imageChannel",
        alias = "image_channel"
    )]
    ImageChannel(ImageChannelIdx),
    /// A memory slot as it is at this step (stored by Image Cache).
    #[serde(alias = "memory")]
    Memory(MemoryId),
}

/// Which neighbouring pixel joins a [`GrowRegions`] region next.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsGrowthOrderSettings {
    /// The brightest: a region spreads downhill from its peak (spots,
    /// blobs).
    #[default]
    #[serde(alias = "intensity")]
    Intensity,
    /// The one closest to the seed's value: a region covers what looks like
    /// its seed (evenly bright objects).
    #[serde(alias = "similarity")]
    Similarity,
}

/// Specifies the feature extraction method for the Hessian matrix.
///
/// The Hessian matrix describes the local second-order structure of an image,
/// often used for blob detection (LoG) or ridge extraction.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersHessianHessianModeSettings {
    /// Computes the determinant: $det(H) = I_{xx}I_{yy} - I_{xy}^2$.
    ///
    /// High values typically indicate "blob-like" structures or corners.
    #[default]
    #[serde(alias = "determinant")]
    Determinant,
    /// Extracts the first (larger) eigenvalue ($\lambda_1$).
    ///
    /// Useful for detecting the maximum local curvature, identifying
    /// the principal axis of a ridge.
    #[serde(
        alias = "eigenvalues-x",
        alias = "eigenvaluesX",
        alias = "eigenvalues_x"
    )]
    EigenvaluesX,
    /// Extracts the second (smaller) eigenvalue ($\lambda_2$).
    ///
    /// Highlights secondary curvature; when both $\lambda_1$ and $\lambda_2$
    /// are large, it indicates a blob or interest point.
    #[serde(
        alias = "eigenvalues-y",
        alias = "eigenvaluesY",
        alias = "eigenvalues_y"
    )]
    EigenvaluesY,
}

/// Defines the interaction type with the persistent image storage.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathImageCacheImageCacheModeSettings {
    /// Captures the current image from the pipeline and writes it to the cache.
    ///
    /// Used for "checkpointing" results at a specific stage in the pipeline
    /// for later comparison or retrieval.
    #[default]
    #[serde(alias = "store")]
    Store,
    /// Retrieves a previously stored image from the cache and injects it
    /// into the current pipeline context.
    ///
    /// This effectively replaces the current working image with the cached version.
    #[serde(alias = "load")]
    Load,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSaveImageImageSourceSettings {
    #[default]
    #[serde(alias = "image")]
    Image,
    #[serde(alias = "instance-map", alias = "instanceMap", alias = "instance_map")]
    InstanceMap,
    #[serde(
        alias = "segmentation-mask",
        alias = "segmentationMask",
        alias = "segmentation_mask"
    )]
    SegmentationMask,
}

/// How the image is scaled before an AI model sees it - computed over each
/// tile (an image up to 4096 x 4096 px is one tile; on a whole slide every
/// tile is scaled by its own pixels, so a tile of mostly background has its
/// noise stretched).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiSegmentationInputNormalizationInputNormalizationSettings {
    /// What the model was trained with: StarDist the tile's 1st and 99.8th
    /// percentile, Cellpose its 1st and 99th, a U-Net what its model file
    /// says (e.g. zero mean, unit variance).
    #[serde(
        alias = "model-default",
        alias = "modelDefault",
        alias = "model_default"
    )]
    ModelDefault,
    /// These percentiles of the tile become 0 and 1.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "percentile")]
    Percentile {
        /// The percentile that becomes 0.
        #[schemars(range(min = 0, max = 100))]
        low: f32,
        /// The percentile that becomes 1.
        #[schemars(range(min = 0, max = 100))]
        high: f32,
    },
    /// The pixels as read (scaled by their bit depth to 0..1).
    #[serde(alias = "off")]
    Off,
}

impl Default for AiSegmentationInputNormalizationInputNormalizationSettings {
    fn default() -> Self {
        Self::ModelDefault {}
    }
}

/// How an [`IntensityFilter`] compares the object's metric with its threshold.
/// Both comparisons are strict: an object exactly at the threshold matches
/// neither.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectClassifyObjectsIntensityComparisonSettings {
    /// The metric must be greater than the threshold.
    #[default]
    #[serde(alias = "above")]
    Above,
    /// The metric must be less than the threshold.
    #[serde(alias = "below")]
    Below,
}

/// Which per-channel intensity statistic of an object an [`IntensityFilter`]
/// compares. All are measured on the raw image channel when the objects are
/// extracted (see `Object::intensities`).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectClassifyObjectsIntensityMetricSettings {
    /// Mean pixel intensity inside the object.
    #[default]
    #[serde(alias = "avg")]
    Avg,
    /// Sum of all pixel intensities inside the object (integrated density) -
    /// grows with the object's size, unlike the other metrics.
    #[serde(alias = "sum")]
    Sum,
    /// Darkest pixel inside the object.
    #[serde(alias = "min")]
    Min,
    /// Brightest pixel inside the object.
    #[serde(alias = "max")]
    Max,
}

/// Specifies how intensity adjustments are calculated.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersIntensityTransformIntensityTransformModeSettings {
    /// Parameters are calculated based on image statistics (e.g., histogram analysis).
    #[default]
    #[serde(alias = "automatic")]
    Automatic,
    /// Parameters are provided explicitly by the user.
    #[serde(alias = "manual")]
    Manual,
}

/// How [`TranslateImage`] computes the values between pixels.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SpartialTransformTranslateImageInterpolationSettings {
    /// The nearest pixel (the only choice for label images).
    #[default]
    #[serde(alias = "nearest")]
    Nearest,
    /// Bilinear, from the 4 nearest pixels.
    #[serde(alias = "linear")]
    Linear,
    /// Bicubic, from the 16 nearest pixels (Keys, a = −0.5): sharper than
    /// Linear, may over- and undershoot at edges.
    #[serde(alias = "cubic")]
    Cubic,
}

/// The shape of the kernel (structuring element).
///
/// Disk and Ellipse are one shape (a disk of `radius`, an ellipse of a
/// width and height), so are Square and Rectangle. Diamond, Octagon, Star
/// and the lines have a radius only: in Kernel size mode their width and
/// height must be the same (the diameter, `2 · radius + 1`; a line's
/// length).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MorphologyMorphologicalTransformationKernelShapesSettings {
    /// Every pixel within the radius of the centre, `dx² + dy² <= r²` (the
    /// disk of scikit-image and CellProfiler: radius 1 is a plus of 5
    /// pixels, radius 2 a diamond of 13). With a width and height: the
    /// ellipse. Keeps the round shape of objects.
    #[default]
    #[serde(alias = "disk")]
    Disk,
    /// The ellipse of the width and height, `(dx/rx)² + (dy/ry)² <= 1`;
    /// with a radius: the disk.
    #[serde(alias = "ellipse")]
    Ellipse,
    /// The full square of `2 · radius + 1` pixels (8-connectivity); with a
    /// width and height: the rectangle.
    #[serde(alias = "square")]
    Square,
    /// The full rectangle of the width and height; with a radius: the square.
    #[serde(alias = "rectangle")]
    Rectangle,
    /// Every pixel at most the radius away in steps along rows and columns,
    /// `|dx| + |dy| <= r` (4-connectivity grown by the radius).
    #[serde(alias = "diamond")]
    Diamond,
    /// The square with its corners cut at 45°: inside both the square of the
    /// radius and the square turned by 45° (`|dx| + |dy| <= round(r · √2)`).
    /// Closer to a disk than the square, cheaper than a large disk.
    #[serde(alias = "octagon")]
    Octagon,
    /// The square and the square turned by 45° together: eight points,
    /// reaching `round(r · √2)` up, down and to the sides.
    #[serde(alias = "star")]
    Star,
    /// The centre row and column only (4-connectivity); with a width and
    /// height arms of different lengths.
    #[serde(alias = "cross")]
    Cross,
    /// A horizontal line of `2 · radius + 1` pixels (0°): joins or keeps
    /// structures that run from left to right.
    #[serde(
        alias = "line-horizontal",
        alias = "lineHorizontal",
        alias = "line_horizontal"
    )]
    LineHorizontal,
    /// A vertical line (90°): joins or keeps structures that run from top
    /// to bottom.
    #[serde(
        alias = "line-vertical",
        alias = "lineVertical",
        alias = "line_vertical"
    )]
    LineVertical,
    /// A diagonal line from the lower left to the upper right (45°).
    #[serde(
        alias = "line-diagonal-45",
        alias = "lineDiagonal45",
        alias = "line_diagonal_45"
    )]
    LineDiagonal45,
    /// A diagonal line from the upper left to the lower right (135°).
    #[serde(
        alias = "line-diagonal-135",
        alias = "lineDiagonal135",
        alias = "line_diagonal_135"
    )]
    LineDiagonal135,
}

/// How the size of the kernel is given.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MorphologyMorphologicalTransformationKernelSizingSettings {
    /// One radius for every direction: the kernel reaches `radius` pixels
    /// from its centre pixel, `2 · radius + 1` across.
    ///
    /// At most an analysis tile (4096 px) across: a kernel never sees
    /// further. Lines, squares, rectangles and crosses take the same time
    /// at any size; a disk, ellipse, diamond, octagon or star takes a pass
    /// over the image per row of the kernel, so a large one is slow.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "radius")]
    Radius {
        /// How far the kernel reaches from its centre pixel, in pixels.
        /// 0 is the centre pixel alone.
        #[schemars(range(min = 0, max = 2048))]
        radius: usize,
    },
    /// A width and height of their own (Ellipse, Rectangle, Cross; the
    /// other shapes need both the same). A Rectangle of 1 x 61 is a
    /// vertical line, one of 61 x 1 a horizontal one.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "kernel-size", alias = "kernelSize", alias = "kernel_size")]
    KernelSize {
        /// The width in pixels. Must be an odd number (1, 3, 5, ...), so
        /// the kernel has a centre pixel - an even size would shift objects.
        #[schemars(range(min = 1, max = 4097))]
        width: usize,
        /// The height in pixels, an odd number like the width.
        #[schemars(range(min = 1, max = 4097))]
        height: usize,
    },
}

impl Default for MorphologyMorphologicalTransformationKernelSizingSettings {
    fn default() -> Self {
        Self::Radius { radius: 1usize }
    }
}

/// Whether [`Vesselness`] looks for bright or dark lines.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersVesselnessLinePolaritySettings {
    #[default]
    #[serde(alias = "bright")]
    Bright,
    #[serde(alias = "dark")]
    Dark,
}

/// How [`FindMaxima`] chooses its quality cut-off.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationFindMaximaMaximaCutoffSettings {
    /// Maxima above `min_quality` are kept.
    #[serde(alias = "manual")]
    Manual,
    /// Otsu's method on the qualities of all maxima splits spots from noise
    /// peaks.
    #[serde(alias = "otsu")]
    Otsu,
    /// Maxima more than `noise_factor` times the noise above the background
    /// are kept. Background: the median of all pixels; noise: their median
    /// absolute deviation × 1.4826 (the standard deviation for normally
    /// distributed noise). Both from the image this step gets, so after a
    /// blur the blurred noise counts. Spots must cover less than half the
    /// image (else they raise the background).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "noise")]
    Noise {
        /// How many times the noise a maximum must lie above the
        /// background: 3 keeps few noise peaks, 5 hardly any; lower finds
        /// fainter spots and more noise.
        #[schemars(range(min = 0, max = 100))]
        noise_factor: f32,
    },
}

impl Default for SegmentationFindMaximaMaximaCutoffSettings {
    fn default() -> Self {
        Self::Manual {}
    }
}

/// What [`GrowRegions`] does where regions of different seeds meet.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsMeetingSettings {
    /// Each pixel goes to one region: the border lies on the darkest line
    /// between them (touching spots counted apart).
    #[serde(alias = "separate")]
    Separate,
    /// Every region grows as if it were alone: a pixel may belong to
    /// several (e.g. each spot's whole halo) - a region may then take in a
    /// neighbouring spot if the valley between them stays above its stop
    /// level.
    #[serde(alias = "overlap")]
    Overlap,
    /// Regions that meet over a shallow valley become one object (several
    /// maxima on one object); regions with a deep valley between them stay
    /// apart.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "merge")]
    Merge {
        /// The deepest valley merged, as a part of the dimmer region's
        /// contrast (peak - background): 0.2 merges regions whose border
        /// lies at most 20 % below the dimmer peak. Two objects only
        /// touching at their stop level never merge below 1 - the stop
        /// fraction.
        #[schemars(range(min = 0, max = 1))]
        max_valley: f32,
    },
}

impl Default for ObjectGrowRegionsMeetingSettings {
    fn default() -> Self {
        Self::Separate {}
    }
}

/// What a merge adds up and a split divides - telling a true merge or
/// split from objects that only pass close by.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LibsLinkingMergeSplitAmountSettings {
    /// The area: for objects that keep their size (e.g. cells).
    #[default]
    #[serde(alias = "area")]
    Area,
    /// The summed intensity of `channel` (mean times area): for spots
    /// below the resolution limit (e.g. vesicles), whose brightness adds
    /// up but whose size doesn't.
    #[serde(alias = "intensity")]
    Intensity,
}

/// The specific morphological transformation to perform.
///
/// Morphological operations process images based on shapes, typically used to
/// remove noise, isolate individual elements, or join disparate elements.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MorphologyMorphologicalTransformationMorphOpsSettings {
    /// Expands the bright regions of an image. Useful for filling small holes.
    #[default]
    #[serde(alias = "dilate")]
    Dilate,
    /// Shrinks the bright regions of an image. Useful for removing small noise.
    #[serde(alias = "erode")]
    Erode,
    /// An erosion followed by a dilation. Removes small bright spots (noise)
    /// while preserving the relative size of larger objects.
    #[serde(alias = "open")]
    Open,
    /// A dilation followed by an erosion. Fills small dark gaps or cracks
    /// within bright objects.
    #[serde(alias = "close")]
    Close,
    /// The dilation minus the erosion: the edges of bright regions. On a
    /// segmentation mask the outline of every object, inside and outside
    /// its border.
    #[serde(alias = "gradient")]
    Gradient,
    /// The image minus its opening: small bright structures (spots, thin
    /// lines) without the background they sit on. On a segmentation mask
    /// the parts Open removes.
    #[serde(
        alias = "white-top-hat",
        alias = "whiteTopHat",
        alias = "white_top_hat"
    )]
    WhiteTopHat,
    /// The closing minus the image: small dark structures (gaps, holes),
    /// shown bright. On a segmentation mask the gaps Close fills.
    #[serde(
        alias = "black-top-hat",
        alias = "blackTopHat",
        alias = "black_top_hat"
    )]
    BlackTopHat,
}

/// Which objects count as neighbours (how the neighbourhood of an object
/// is determined).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeasureObjectNeighborsNeighborMethodSettings {
    /// Every object first grows over the background until it meets the
    /// others; then the ones it touches.
    #[default]
    #[serde(
        alias = "expand-until-adjacent",
        alias = "expandUntilAdjacent",
        alias = "expand_until_adjacent"
    )]
    ExpandUntilAdjacent,
    /// The objects it touches (1 px apart at most).
    #[serde(alias = "adjacent")]
    Adjacent,
    /// The objects within the distance.
    #[serde(
        alias = "within-distance",
        alias = "withinDistance",
        alias = "within_distance"
    )]
    WithinDistance,
}

/// Boolean set operation applied between an `input_class` object ("A") and the union of
/// its overlapping `other_class` ROIs ("B").
///
/// Any operation whose result has no pixels left (e.g. `Subtract` where B covers A,
/// `Xor` of identical masks) yields no object: nothing is created, measured or stored,
/// regardless of `keep_unmatched`. In place, the input object is removed.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectObjectMathObjectSetOperationSettings {
    /// Intersection: pixels present in both A and B.
    #[default]
    #[serde(alias = "and")]
    And,
    /// Union: pixels present in A or B (or both). The result can extend beyond A's
    /// own bounding box into B's territory.
    #[serde(alias = "or")]
    Or,
    /// Symmetric difference: pixels present in exactly one of A, B (the overlap
    /// itself is excluded). Like `Or`, the result can extend beyond A's bbox.
    #[serde(alias = "xor")]
    Xor,
    /// Set difference: pixels in A that are NOT in B (A \ B). The classic use case
    /// is deriving a cytoplasm-only region from a whole-cell mask and its nucleus.
    #[serde(alias = "subtract")]
    Subtract,
}

/// The mathematical or logical operation to perform between two images.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathImageMathOperandSettings {
    /// No operation; typically used as a placeholder.
    #[default]
    #[serde(alias = "none")]
    None,
    /// Unary operation: Negates the intensities of the primary image.
    #[serde(alias = "invert")]
    Invert,
    /// Arithmetic addition: `A + B`. (Clamped to the maximum pixel value).
    #[serde(alias = "add")]
    Add,
    /// Arithmetic subtraction: `A - B`. (Clamped to zero).
    #[serde(alias = "subtract")]
    Subtract,
    /// Arithmetic multiplication: `A * B`.
    #[serde(alias = "multiply")]
    Multiply,
    /// Arithmetic division: `A / B`.
    #[serde(alias = "divide")]
    Divide,
    /// Bitwise AND operation.
    #[serde(alias = "and")]
    And,
    /// Bitwise OR operation.
    #[serde(alias = "or")]
    Or,
    /// Bitwise XOR operation.
    #[serde(alias = "xor")]
    Xor,
    /// Per-pixel minimum: `min(A, B)`. (Darkest Pixel).
    #[serde(alias = "min")]
    Min,
    /// Per-pixel maximum: `max(A, B)`. (Brightest Pixel).
    #[serde(alias = "max")]
    Max,
    /// Arithmetic mean: `(A + B) / 2`.
    #[serde(alias = "average")]
    Average,
    /// Absolute difference: `|A - B|`. Useful for change detection.
    #[serde(
        alias = "difference-type",
        alias = "differenceType",
        alias = "difference_type"
    )]
    DifferenceType,
}

/// How many populations Otsu splits the histogram into.
///
/// `Three` needs a second, jointly-optimized cut - see [`ThresholdMethod::Otsu`].
/// Not generalized past three: a fourth class would need a genuine "which of the
/// K-1 cuts" selector in place of `middle_class`, not just a wider range - see
/// the multilevel-thresholding note on `thresh_otsu_multi`.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationThresholdOtsuClassesSettings {
    #[serde(alias = "two")]
    Two,
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "three")]
    Three {
        middle_class: SegmentationThresholdOtsuMiddleClassSettings,
    },
}

impl Default for SegmentationThresholdOtsuClassesSettings {
    fn default() -> Self {
        Self::Two {}
    }
}

/// Which side of a three-class Otsu split the middle-intensity population joins.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationThresholdOtsuMiddleClassSettings {
    #[default]
    #[serde(alias = "foreground")]
    Foreground,
    #[serde(alias = "background")]
    Background,
}

/// What [`SubtractReferenceChannel`] puts out.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelOutputImageSettings {
    /// The target without the reference's signal.
    #[default]
    #[serde(alias = "residual")]
    Residual,
    /// The scaled, aligned reference `a · align(T) + b` (to inspect the
    /// estimate).
    #[serde(
        alias = "scaled-reference",
        alias = "scaledReference",
        alias = "scaled_reference"
    )]
    ScaledReference,
    /// The residual in units of its local noise: the deviation from its
    /// local baseline (median over 21 × 21 px) over the spread of the
    /// deviations there, from the negative side only (noise is symmetric,
    /// EVs only add light - so they don't raise their own noise). The noise
    /// is higher where the image is brighter (photon noise) and where the
    /// subtraction leaves leftovers of the structure; both raise it, so 5
    /// means five times the noise right there - the same on the structure,
    /// on a bright sheet and on dark background. For spot detection (a
    /// threshold, Wavelet Spots) where leftovers or bright regions would
    /// count as spots.
    #[serde(alias = "significance")]
    Significance,
}

/// What fills the strip [`TranslateImage`] empties at the image edge.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SpartialTransformTranslateImagePaddingSettings {
    /// The edge pixel repeated.
    #[default]
    #[serde(alias = "replicate")]
    Replicate,
    /// Mirrored at the edge, without repeating the edge pixel
    /// (…, 2, 1, 0, 1, 2, …).
    #[serde(alias = "reflect")]
    Reflect,
    /// A fixed value (`pad_value`).
    #[serde(alias = "constant")]
    Constant,
}

/// How large the pieces are that a large tile runs through a U-Net or
/// StarDist network in (square; a tile up to a piece runs whole). Smaller
/// pieces take less RAM, larger ones are faster - a U-Net on a slide: 1024
/// ~2.6 GB at once, 2048 ~8.5 GB.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiSegmentationPieceSizePieceSizeSettings {
    /// As large as the computer's RAM allows (2048, 1024 or 512) for a
    /// model seeing a limited neighbourhood - its result is the same
    /// whatever the size, up to float rounding; 1024 on every computer for
    /// a model normalizing by the whole image (InstanceNorm), whose result
    /// the size changes a little.
    #[serde(alias = "auto")]
    Auto,
    /// The same pieces for every model on every computer.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "fixed")]
    Fixed {
        /// Pixels per side of a piece.
        #[schemars(range(min = 256, max = 4096))]
        side: i32,
    },
}

impl Default for AiSegmentationPieceSizePieceSizeSettings {
    fn default() -> Self {
        Self::Auto {}
    }
}

/// Whether [`GrowRegions`]' objects are brighter or darker than their
/// background.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsPolaritySettings {
    /// Brighter than the background (fluorescence).
    #[default]
    #[serde(alias = "bright")]
    Bright,
    /// Darker than the background (brightfield, stains).
    #[serde(alias = "dark")]
    Dark,
}

/// Specifies the statistical operation to perform on the local pixel neighborhood.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersRankFilterRankFilterTypeSettings {
    /// Selects the middle value. Excellent for removing salt-and-pepper noise
    /// while preserving sharp edges.
    #[default]
    #[serde(alias = "median")]
    Median,
    /// Selects the lowest intensity (Erosion). Shrinks bright regions and
    /// expands dark regions.
    #[serde(alias = "min")]
    Min,
    /// Selects the highest intensity (Dilation). Expands bright regions and
    /// shrinks dark regions.
    #[serde(alias = "max")]
    Max,
    /// Computes the average value. Acts as a box blur, smoothing the image
    /// but blurring edges.
    #[serde(alias = "mean")]
    Mean,
    /// Replaces a pixel only if it deviates from the neighborhood median
    /// by more than the specified threshold.
    #[serde(alias = "outliers")]
    Outliers(f32),
}

/// How a child is matched to a parent.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectRelateObjectsRelateRuleSettings {
    /// The child belongs to the parent its centre of mass lies in - robust
    /// for small children such as spots in a cell.
    #[default]
    #[serde(
        alias = "centre-inside",
        alias = "centreInside",
        alias = "centre_inside"
    )]
    CentreInside,
    /// The child belongs to the parent it shares the most pixels with -
    /// for children whose centre can lie outside themselves (crescents, the
    /// overlap regions of ColocalizeObjects).
    #[serde(
        alias = "largest-overlap",
        alias = "largestOverlap",
        alias = "largest_overlap"
    )]
    LargestOverlap,
}

/// Which side of the value meets a rule.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeasureExcludeImageRuleComparisonSettings {
    /// Met below the value (e.g. a focus score too low).
    #[default]
    #[serde(alias = "below")]
    Below,
    /// Met above the value (e.g. too many saturated pixels).
    #[serde(alias = "above")]
    Above,
}

/// The level from which a pixel counts as saturated.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelSaturationSettings {
    /// The image's largest gray value (255 for 8 bit, 4095 for 12 bit,
    /// 65535 for 16 bit, …). None for float images.
    #[serde(alias = "auto")]
    Auto,
    /// A fixed level.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "manual")]
    Manual {
        /// Pixels at or above this gray value are saturated (camera counts,
        /// e.g. 4000 of a 12-bit camera's 4095; on float images as stored).
        #[schemars(range(min = 0, max = 1000000000))]
        level: f32,
    },
    /// No pixel is left out.
    #[serde(alias = "off")]
    Off,
}

impl Default for MathSubtractReferenceChannelSaturationSettings {
    fn default() -> Self {
        Self::Auto {}
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationWatershedSeedSourceSettings {
    #[default]
    #[serde(alias = "distance-map", alias = "distanceMap", alias = "distance_map")]
    DistanceMap,
    #[serde(alias = "intensity")]
    Intensity,
}

/// How [`SubtractReferenceChannel`] matches the sharpness of target and
/// reference.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelSharpnessSettings {
    /// The extra blurs set by hand (Target / Reference Extra Sigma).
    #[serde(alias = "manual")]
    Manual,
    /// Estimated per image, after the alignment: how much blurrier one
    /// channel is than the other (their cross-spectrum over the
    /// reference's spectrum, see `libs::blur_matching`), and the sharper
    /// one blurred by the difference - for channels whose focus differs
    /// from image to image. Without an estimate (too little structure in
    /// the target) the extra blurs set by hand are used. With Factor Robust
    /// Fit the estimate is used only where the factor fits at least as
    /// well (R²) as with the blurs set by hand: structures of different
    /// colour ratio at different scales (e.g. coarse serum and fine beads)
    /// can read as a blur difference.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "auto")]
    Auto {
        /// Larger differences (σ, px) are not believed: the extra blurs set
        /// by hand are used.
        #[schemars(range(min = 0.5, max = 20))]
        max_sigma: f32,
    },
}

impl Default for MathSubtractReferenceChannelSharpnessSettings {
    fn default() -> Self {
        Self::Manual {}
    }
}

/// How [`SubtractReferenceChannel`] interpolates the shifted reference.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelShiftInterpolationSettings {
    /// Bicubic (Keys, a = −0.5).
    #[default]
    #[serde(alias = "cubic")]
    Cubic,
    /// Bilinear: a little smoother.
    #[serde(alias = "linear")]
    Linear,
}

/// How [`GrowRegions`] smooths its growth channel before growing.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsSmoothingSettings {
    /// The raw channel.
    #[serde(alias = "none")]
    None,
    /// A Gaussian of standard deviation `sigma`: noise smaller than σ no
    /// longer stops or splits a region. As a guide, σ ≈ 1 - 2 px for noisy
    /// spots, at most about a quarter of the smallest object's radius
    /// (larger blurs the regions' outlines).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "gaussian")]
    Gaussian {
        /// The standard deviation of the Gaussian.
        #[schemars(range(min = 0.1, max = 100))]
        sigma: f32,
        /// Unit of `sigma`.
        unit: SizeUnits,
    },
}

impl Default for ObjectGrowRegionsSmoothingSettings {
    fn default() -> Self {
        Self::None {}
    }
}

/// Smoothing applied to the block-reduced field to remove blockiness before
/// it is used as the correction field.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersIlluminationCorrectionSmoothingMethodSettings {
    /// Use the block-reduced field as-is.
    #[serde(alias = "none")]
    None,
    /// Separable Gaussian blur of the block grid.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "gaussian")]
    Gaussian {
        /// Standard deviation, in block-grid units.
        #[schemars(range(min = 0.1, max = 20))]
        sigma: f32,
    },
    /// Windowed median filter of the block grid.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "median")]
    Median {
        /// Neighborhood radius, in block-grid units.
        #[schemars(range(min = 1, max = 20))]
        radius: usize,
    },
    /// Fits a smooth 2nd-order polynomial surface
    /// (a + bx + cy + dx² + exy + fy²) through the block grid. Has no
    /// tunable radius/sigma, so it's the most stable option when unsure.
    #[serde(
        alias = "fit-polynomial",
        alias = "fitPolynomial",
        alias = "fit_polynomial"
    )]
    FitPolynomial,
}

impl Default for FiltersIlluminationCorrectionSmoothingMethodSettings {
    fn default() -> Self {
        Self::None {}
    }
}

/// What [`TransformFunction::Span`] does on a side without an object to reach.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsSpanMissingSideSettings {
    /// The area ends at the object's own outermost pixel on that side.
    #[default]
    #[serde(alias = "own-edge", alias = "ownEdge", alias = "own_edge")]
    OwnEdge,
    /// The object gives no area (in place: it is removed).
    #[serde(alias = "remove")]
    Remove,
}

/// How many parts [`TransformFunction::Split`] cuts an object into.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsSplitCountSettings {
    /// Always this many parts.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "manual")]
    Manual {
        #[schemars(range(min = 1, max = 1000))]
        parts: usize,
    },
    /// The number of parts that fits the object's repeating pattern in `channel` best:
    /// the channel's mean per column (per row for Rows) inside the object is a profile,
    /// and of `min_parts`..=`max_parts` the count whose part width repeats in it most
    /// clearly wins (see [`auto_split_count`]). For regular strips with visible gaps
    /// between them; with empty or touching parts (e.g. many blots) use Manual.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "auto")]
    Auto {
        /// The channel whose pattern is looked at
        channel: ImageChannelIdx,
        #[schemars(range(min = 2, max = 1000))]
        min_parts: usize,
        #[schemars(range(min = 2, max = 1000))]
        max_parts: usize,
    },
}

impl Default for ObjectTransformObjectsSplitCountSettings {
    fn default() -> Self {
        Self::Manual { parts: 2usize }
    }
}

/// How [`TransformFunction::Split`] cuts an object.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsSplitDirectionSettings {
    /// Strips side by side, cut along x (e.g. vertical lanes).
    #[default]
    #[serde(alias = "columns")]
    Columns,
    /// Strips one above the other, cut along y.
    #[serde(alias = "rows")]
    Rows,
}

/// Where [`TransformFunction::Split`] puts its cuts.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsSplitPlacementSettings {
    /// The parts side by side from the object's edge: the box divided evenly.
    #[serde(alias = "even")]
    Even,
    /// The parts keep their width, the whole row of them is shifted by up to
    /// half a part to where `channel`'s bright content sits in the middle of
    /// the parts and the dark gaps at the cuts (see [`fit_split_shift`]) -
    /// e.g. lanes that don't start right at the area's edge. A part shifted
    /// over the object's edge is cut there; the strip left over at the other
    /// edge belongs to no part. A flat channel keeps the even cuts.
    #[serde(rename_all = "camelCase")]
    #[serde(
        alias = "fit-to-channel",
        alias = "fitToChannel",
        alias = "fit_to_channel"
    )]
    FitToChannel {
        /// The channel whose pattern the parts are fitted to
        channel: ImageChannelIdx,
    },
}

impl Default for ObjectTransformObjectsSplitPlacementSettings {
    fn default() -> Self {
        Self::Even {}
    }
}

/// What [`TransformFunction::Split`] divides.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsSplitShapeSettings {
    /// The object's bounding box: the cuts are straight lines across it (along y for
    /// Columns).
    #[default]
    #[serde(alias = "box")]
    Box,
    /// The object's four corners - e.g. an area from Span on a tilted blot: the first and
    /// last edge along the direction (top and bottom for Columns) are divided into equal
    /// shares, and each cut joins the points the same share along both, so the cuts lean
    /// from the one side's lean to the other's. The corners are the object's outermost
    /// pixels towards its four corners; an object that isn't close to four-cornered (its
    /// area more than 10 % off theirs) is divided as a Box instead. Placement and Auto
    /// count read the channel along the same leaning strips.
    #[serde(alias = "four-corners", alias = "fourCorners", alias = "four_corners")]
    FourCorners,
}

/// The second input of a [`Spotnet`] model.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiSegmentationSpotnetSpotReferenceSettings {
    /// The model takes the spot channel alone.
    #[serde(alias = "none")]
    None,
    /// The model takes a reference channel as its second input.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "channel")]
    Channel {
        /// The channel showing only the structures (as it was read).
        channel: ImageChannelIdx,
    },
}

impl Default for AiSegmentationSpotnetSpotReferenceSettings {
    fn default() -> Self {
        Self::None {}
    }
}

/// Which stain the step keeps.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersColorDeconvolutionStainOutputSettings {
    /// Stain 1: Hematoxylin in every preset (nuclei).
    #[default]
    #[serde(alias = "stain-1", alias = "stain1", alias = "stain_1")]
    Stain1,
    /// Stain 2: DAB in H-DAB, Eosin in H&E and H-E-DAB.
    #[serde(alias = "stain-2", alias = "stain2", alias = "stain_2")]
    Stain2,
    /// Stain 3: DAB in H-E-DAB, else the residual - what neither stain
    /// explains (high where the stain vectors don't fit the slide).
    #[serde(alias = "stain-3", alias = "stain3", alias = "stain_3")]
    Stain3,
}

/// The stains' colors: Ruifrok & Johnston's measured stain vectors (OD of
/// red, green, blue), or your own.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersColorDeconvolutionStainVectorsSettings {
    /// Hematoxylin and DAB (immunohistochemistry).
    #[serde(alias = "h-dab", alias = "hDab", alias = "h_dab")]
    HDab,
    /// Hematoxylin and Eosin.
    #[serde(alias = "hE", alias = "he")]
    HE,
    /// Hematoxylin, Eosin and DAB.
    #[serde(alias = "hEDab", alias = "he-dab", alias = "he_dab")]
    HEDab,
    /// Your own stain vectors, e.g. measured on a single-stained slide: the
    /// optical density of each stain in red, green and blue. Stain 3 all 0:
    /// the residual (perpendicular to stains 1 and 2).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "custom")]
    Custom {
        #[schemars(range(min = 0, max = 1))]
        stain_1_red: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_1_green: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_1_blue: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_2_red: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_2_green: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_2_blue: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_3_red: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_3_green: f32,
        #[schemars(range(min = 0, max = 1))]
        stain_3_blue: f32,
    },
}

impl Default for FiltersColorDeconvolutionStainVectorsSettings {
    fn default() -> Self {
        Self::HDab {}
    }
}

/// Which pixels may join a [`GrowRegions`] region. "Brighter"/"above"
/// count the other way round for dark objects.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectGrowRegionsStopRuleSettings {
    /// A level between the background (0) and the seed (1): 0.5 cuts each
    /// region at half its height (full width at half maximum), so dim and
    /// bright objects keep the same shape. Intensity: pixels above the
    /// level, measured from the region's peak (the brightest pixel the seed
    /// reaches without going down). Similarity: pixels closer to
    /// the seed's value than (1 - fraction) of its contrast, on either side.
    /// A seed not above its background grows nothing.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "relative")]
    Relative {
        /// The level between the background (0) and the seed (1).
        #[schemars(range(min = 0, max = 1))]
        fraction: f32,
    },
    /// The classic magic wand. Intensity: pixels at most `tolerance` below
    /// the region's peak. Similarity: pixels at most `tolerance` from the
    /// seed's value, on either side.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "tolerance")]
    Tolerance {
        /// How far a pixel may lie from the peak or seed value.
        #[schemars(range(min = 0, max = 65535))]
        tolerance: f32,
        /// Unit of `tolerance` (bit: 0 - 255/65535, %: 0 - 100, rel: 0 - 1).
        unit: PixelUnits,
    },
    /// Pixels above one fixed level, the same for every seed.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "threshold")]
    Threshold {
        /// The level a pixel must lie above.
        #[schemars(range(min = 0, max = 65535))]
        level: f32,
        /// Unit of `level` (bit: 0 - 255/65535, %: 0 - 100, rel: 0 - 1).
        unit: PixelUnits,
    },
    /// Pixels more than `noise_factor` times the noise above the
    /// background: a region covers what stands out from the noise around
    /// it - the same factor fits every exposure.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "noise")]
    Noise {
        /// How many times the noise a pixel must lie above the background.
        #[schemars(range(min = 0, max = 100))]
        noise_factor: f32,
    },
}

impl Default for ObjectGrowRegionsStopRuleSettings {
    fn default() -> Self {
        Self::Relative { fraction: 0.5f32 }
    }
}

/// The image [`SubtractReferenceChannel`] corrects.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MathSubtractReferenceChannelTargetSourceSettings {
    /// The pipeline's image at this step.
    #[serde(
        alias = "current-image",
        alias = "currentImage",
        alias = "current_image"
    )]
    CurrentImage,
    /// An image channel as it was read.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "channel")]
    Channel {
        /// The channel to correct.
        channel: ImageChannelIdx,
    },
}

impl Default for MathSubtractReferenceChannelTargetSourceSettings {
    fn default() -> Self {
        Self::CurrentImage {}
    }
}

/// The specific calculation to extract from the Structure Tensor.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersStructureTensorTensorModeSettings {
    /// Extracts the first (primary) eigenvalue.
    ///
    /// Represents the local image intensity variation in the direction
    /// perpendicular to the edge. Useful for edge detection.
    #[default]
    #[serde(
        alias = "eigenvalues-x",
        alias = "eigenvaluesX",
        alias = "eigenvalues_x"
    )]
    EigenvaluesX,
    /// Extracts the second (secondary) eigenvalue.
    ///
    /// Represents the local image intensity variation along the edge.
    /// High values typically indicate corners or noise.
    #[serde(
        alias = "eigenvalues-y",
        alias = "eigenvaluesY",
        alias = "eigenvalues_y"
    )]
    EigenvaluesY,
    /// Computes the local anisotropy (coherence) of the image.
    ///
    /// Measures how strongly the local neighborhood is oriented.
    /// Ranges from 0 (isotropic/noise) to 1 (perfectly oriented/straight edge).
    #[serde(alias = "coherence")]
    Coherence,
}

/// Which values per feature: the mean of the four directions, or one per
/// direction.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeasureTextureTextureDirectionsSettings {
    /// The mean of the four directions - one value per feature.
    #[default]
    #[serde(alias = "mean")]
    Mean,
    /// A value per direction (0°, 45°, 90°, 135°) - four times as many
    /// values.
    #[serde(alias = "each")]
    Each,
}

/// The mathematical strategy used to determine the optimal global threshold.
///
/// Most methods analyze the image histogram to find a "cut-off" point that
/// best separates the foreground from the background.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationThresholdThresholdMethodSettings {
    /// No threshold applied; typically used for bypass logic.
    #[serde(alias = "none")]
    None,
    /// Uses the user-provided `min_threshold` and `max_threshold` values directly.
    #[serde(alias = "manual")]
    Manual,
    /// Li's Minimum Cross Entropy method. Effective for images with varying backgrounds.
    #[serde(alias = "li")]
    Li,
    /// An iterative version of Kittler and Illingworth's minimum error thresholding.
    #[serde(alias = "min-error", alias = "minError", alias = "min_error")]
    MinError,
    /// Zack's algorithm. Geometric method best for skewed histograms with a single clear peak.
    #[serde(alias = "triangle")]
    Triangle,
    /// Tsai's method. Preserves the moments of the original image in the binary result.
    #[serde(alias = "moments")]
    Moments,
    /// Huang's fuzzy thresholding. Minimizes the measures of fuzziness.
    #[serde(alias = "huang")]
    Huang,
    /// Assumes a bimodal histogram and finds the average of two peaks.
    #[serde(alias = "intermodes")]
    Intermodes,
    /// Ridler-Calvard iterative clustering. Similar to Otsu but uses a different error metric.
    #[serde(alias = "iso-data", alias = "isoData", alias = "iso_data")]
    IsoData,
    /// Kapur's method. Uses the entropy of the histogram to find the threshold.
    #[serde(alias = "max-entropy", alias = "maxEntropy", alias = "max_entropy")]
    MaxEntropy,
    /// Uses the average intensity of all pixels as the threshold.
    #[serde(alias = "mean")]
    Mean,
    /// Pre-smooths the histogram until there are only two peaks; finds the minimum between them.
    #[serde(alias = "minimum")]
    Minimum,
    /// Minimizes intra-class variance (maximizes inter-class variance).
    ///
    /// `Two` behaves exactly as before - one cut, `thresh_otsu`. `Three` jointly
    /// finds two simultaneous cuts (Otsu's variance criterion is additive across
    /// classes, so this is the same search one level deeper - see `thresh_otsu_multi`)
    /// and returns whichever cut `middle_class` selects: the lower cut puts
    /// the middle intensity class into the foreground, the upper cut into the
    /// background - useful when dim structures sit between object and
    /// background.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "otsu")]
    Otsu {
        classes: SegmentationThresholdOtsuClassesSettings,
    },
    /// Assumes a fixed percentage of pixels belong to the foreground.
    #[serde(alias = "percentile")]
    Percentile,
    /// Based on the Renyi entropy of the histogram; a generalization of MaxEntropy.
    #[serde(
        alias = "renyi-entropy",
        alias = "renyiEntropy",
        alias = "renyi_entropy"
    )]
    RenyiEntropy,
    /// An extension of Kapur's method using a different coefficient for entropy.
    #[serde(alias = "shanbhag")]
    Shanbhag,
    /// Minimizes a cost function based on the discrepancy between two classes.
    #[serde(alias = "yen")]
    Yen,
    /// Trims outliers from both ends of the sorted pixel distribution, then
    /// sets the threshold at `deviations_above_average` standard deviations
    /// (or MADs) above the trimmed mean (or median). Well suited to images
    /// with a clean, low
    /// background and sparse foreground, since the outlier trim keeps bright
    /// foreground pixels from dragging the background estimate upward.
    #[serde(rename_all = "camelCase")]
    #[serde(
        alias = "robust-background",
        alias = "robustBackground",
        alias = "robust_background"
    )]
    RobustBackground {
        lower_outlier_fraction: f32,
        upper_outlier_fraction: f32,
        averaging_method: SegmentationThresholdAveragingSettings,
        deviations_above_average: f32,
    },
}

impl Default for SegmentationThresholdThresholdMethodSettings {
    fn default() -> Self {
        Self::None {}
    }
}

/// Which image the threshold *value* is calculated from. Allows calculating a
/// threshold on one image (e.g. the raw, unblurred image, whose histogram is
/// not flattened by the blur) and applying it to another (the blurred image
/// actually being segmented): the cut-off computed here is always applied
/// against the
/// pipeline's actual current image - see [`ThresholdEntry::value_source`].
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SegmentationThresholdThresholdValueSourceSettings {
    /// Calculate the threshold from the pipeline's current image - the same
    /// image the threshold is applied to. This is the historical behavior.
    #[default]
    #[serde(alias = "actual-image", alias = "actualImage", alias = "actual_image")]
    ActualImage,
    /// Calculate the threshold from the unedited image this channel started
    /// the pipeline with, ignoring any preprocessing (blur, illumination
    /// correction, ...) applied so far. Looked up in the pipeline cache under
    /// `ImageAddress::Channel` for the current image's channel.
    #[serde(alias = "raw-image", alias = "rawImage", alias = "raw_image")]
    RawImage,
    /// Calculate the threshold from a user-defined snapshot stored earlier in
    /// the pipeline (e.g. via the `ImageCache` command), addressed by
    /// `MemoryId`.
    #[serde(alias = "memory")]
    Memory(MemoryId),
}

/// Each variant carries only the parameters it actually uses, so there's no shared field whose
/// meaning shifts depending on which function is selected (e.g. a "factor" that's a unitless
/// multiplier for `Scale` but a length in `size_unit` for `SnapArea`).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ObjectTransformObjectsTransformFunctionSettings {
    /// Scale the object by the given scale factor.
    ///
    /// Shape keeps and center of the object keeps the same, it is just shrinked or expanded.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "scale")]
    Scale {
        /// Unitless scale factor
        #[schemars(range(min = 0, max = 65535))]
        factor: f32,
    },
    /// Draws a circle around the object which is `extra_size` bigger than the object's bounding box.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "snap-area", alias = "snapArea", alias = "snap_area")]
    SnapArea {
        /// Size added on top of the object's bounding-box diameter
        #[schemars(range(min = 0, max = 65535))]
        extra_size: f32,
        /// Unit `extra_size` is expressed in
        unit: SizeUnits,
    },
    /// Draws a circle around the object's bounding box, with `min_diameter` as the minimum diameter.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "min-circle", alias = "minCircle", alias = "min_circle")]
    MinCircle {
        /// Minimum circle diameter
        #[schemars(range(min = 0, max = 65535))]
        min_diameter: f32,
        /// Unit `min_diameter` is expressed in
        unit: SizeUnits,
    },
    /// Draws a circle with exactly `diameter` as diameter around the object.
    ///
    /// If `diameter` is 0, the object's bounding box is used as the diameter instead.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "draw-circle", alias = "drawCircle", alias = "draw_circle")]
    DrawCircle {
        /// Circle diameter (0 = use the object's bounding box)
        #[schemars(range(min = 0, max = 65535))]
        diameter: f32,
        /// Unit `diameter` is expressed in
        unit: SizeUnits,
    },
    /// Replaces the object with the ellipse fitted to its mask.
    #[serde(rename_all = "camelCase")]
    #[serde(
        alias = "fitting-ellipse",
        alias = "fittingEllipse",
        alias = "fitting_ellipse"
    )]
    FittingEllipse {
        /// Unitless scale factor for the fitted ellipse
        #[schemars(range(min = 0, max = 65535))]
        scale: f32,
    },
    /// Grows the object outward by `margin`, following its actual contour (standard flat
    /// dilation with a disk structuring element) - unlike `Scale`, irregular shapes
    /// grow by a uniform margin instead of being stretched proportionally.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "expand")]
    Expand {
        /// Margin added on every side of the mask's contour
        #[schemars(range(min = 0, max = 65535))]
        margin: f32,
        /// Unit `margin` is expressed in
        unit: SizeUnits,
    },
    /// Grows the objects outward by `margin` without growing into each other: every
    /// background pixel within `margin` of an object goes to the nearest object, so
    /// neighbouring objects split the space between them instead of overlapping.
    /// With a large margin the objects grow until they touch.
    #[serde(rename_all = "camelCase")]
    #[serde(
        alias = "expand-without-overlap",
        alias = "expandWithoutOverlap",
        alias = "expand_without_overlap"
    )]
    ExpandWithoutOverlap {
        /// How far the objects grow at most
        #[schemars(range(min = 0, max = 65535))]
        margin: f32,
        /// Unit `margin` is expressed in
        unit: SizeUnits,
    },
    /// Shrinks the object inward by `margin`, following its actual contour (standard flat
    /// erosion with a disk structuring element).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "shrink")]
    Shrink {
        /// Margin removed from every side of the mask's contour
        #[schemars(range(min = 0, max = 65535))]
        margin: f32,
        /// Unit `margin` is expressed in
        unit: SizeUnits,
    },
    /// Replaces the object with its filled bounding box, grown by `margin` on every side
    /// (clipped to the image) - e.g. a rectangular area around a band or a lane.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "bounding-box", alias = "boundingBox", alias = "bounding_box")]
    BoundingBox {
        /// Margin added on every side of the bounding box
        #[schemars(range(min = 0, max = 65535))]
        margin: f32,
        /// Unit `margin` is expressed in
        unit: SizeUnits,
    },
    /// Cuts the object into equal parts side by side - e.g. a blot's lane area into its
    /// lanes: its bounding box (or its four corners, see `shape`) is divided into `count`
    /// strips of the same size (the pixels that don't divide evenly go to the later strips),
    /// and each part is the object's pixels in one strip. A strip without pixels of the
    /// object gives no part.
    ///
    /// Writes no measurements: a part's place comes from its centroid (and from
    /// Relate Objects to the area it was cut from).
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "split")]
    Split {
        /// Columns: strips side by side (cut along x); Rows: strips one above the other
        direction: ObjectTransformObjectsSplitDirectionSettings,
        /// Box: straight cuts across the bounding box; Four corners: cuts that lean with the object's sides
        shape: ObjectTransformObjectsSplitShapeSettings,
        /// How many parts: a fixed number, or found in the image
        count: ObjectTransformObjectsSplitCountSettings,
        /// Where the cuts go: evenly from the object's edge, or shifted to fit a channel's pattern
        placement: ObjectTransformObjectsSplitPlacementSettings,
    },
    /// Replaces the object with the four-cornered area from it to the nearest object of
    /// `reach_class` on either side - e.g. a blot's band row into the area from ladder to
    /// ladder, following the blot when it is tilted:
    ///
    /// - The two short edges are the facing sides of the nearest `reach_class` object on
    /// each side (one beside the object, within its extent across): a straight line
    /// fitted to that side over the reached object's whole length, so a leaning ladder
    /// gives a leaning edge, placed `gap` in front of its pixels.
    /// - The two long edges are parallel lines square to the reached objects' mean lean
    /// that hold all of the object's pixels, grown by `margin`. A band row's own outline
    /// (smears, weak lanes) says little about a tilt, the reached objects do. With no
    /// object reached, they are the thinnest such strip (within 45°) instead.
    ///
    /// A side without such an object takes the object's own outermost pixel there (at the
    /// other side's lean, else square to the long edges), or removes the object - see
    /// `missing_side`. An untilted object without objects to reach gives its bounding box
    /// grown by `margin` across.
    #[serde(rename_all = "camelCase")]
    #[serde(alias = "span")]
    Span {
        /// Columns: reaches left and right; Rows: reaches up and down
        direction: ObjectTransformObjectsSplitDirectionSettings,
        /// The objects the area reaches to (e.g. the ladders)
        reach_class: ObjectClass,
        /// A side without an object to reach: the object's own edge, or no area at all
        missing_side: ObjectTransformObjectsSpanMissingSideSettings,
        /// Space left free in front of a reached object
        #[schemars(range(min = 0, max = 65535))]
        gap: f32,
        /// Added to both long edges (above and below for Columns)
        #[schemars(range(min = 0, max = 65535))]
        margin: f32,
        /// Unit `gap` and `margin` are expressed in
        unit: SizeUnits,
    },
}

impl Default for ObjectTransformObjectsTransformFunctionSettings {
    fn default() -> Self {
        Self::Scale { factor: 1.0f32 }
    }
}

/// How a multi-channel U-Net output should be turned into a single foreground
/// probability map. Ignored for single-channel outputs, which are always
/// treated as already-activated foreground probabilities.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiSegmentationUnetUNetOutputModeSettings {
    /// Channels are mutually-exclusive class scores (e.g. a background/foreground
    /// classification head). `softmax` is applied over the channel dimension
    /// first, then the channel at `foreground_channel` is taken as the
    /// foreground probability.
    #[default]
    #[serde(
        alias = "softmax-classes",
        alias = "softmaxClasses",
        alias = "softmax_classes"
    )]
    SoftmaxClasses,
    /// Channels are independent, already-activated probability maps — e.g. a
    /// foreground-mask channel plus a separate boundary channel, as produced by
    /// boundary-aware models (mask + boundary heads are *not* mutually
    /// exclusive, so they must never be put through a softmax together). The
    /// channel at `foreground_channel` is used directly.
    #[serde(
        alias = "independent-channels",
        alias = "independentChannels",
        alias = "independent_channels"
    )]
    IndependentChannels,
}

/// How [`WaveletSpots`] estimates the noise of each level.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersWaveletSpotsWaveletNoiseSettings {
    /// From each level on its own, as in the paper. Where spots or other
    /// structures fill much of the image, the coarser levels count them as
    /// noise and their threshold rises.
    #[default]
    #[serde(alias = "per-level", alias = "perLevel", alias = "per_level")]
    PerLevel,
    /// From the finest level, which holds the least structure, scaled to
    /// the other levels as Gaussian noise passes through the transform.
    /// Steadier with many spots or a structured background.
    #[serde(alias = "finest-level", alias = "finestLevel", alias = "finest_level")]
    FinestLevel,
}

/// The unit of [`WaveletSpots`]' result.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FiltersWaveletSpotsWaveletOutputSettings {
    /// The paper's product of the combined levels: intensity to the power
    /// of their number.
    #[default]
    #[serde(alias = "product")]
    Product,
    /// The geometric mean of the combined levels (the product's n-th root):
    /// the same spots and maxima, in the image's units, so Find Maxima's
    /// cut-off and prominence don't change with the number of levels.
    #[serde(alias = "intensity")]
    Intensity,
}

// ============ PREPROCESSING ============

/// Removes details finer than `sigma_small` (noise) and structures coarser
/// than `sigma_large` (uneven background), keeps everything in between.
///
/// [Bandpass] -> [Threshold | Find Maxima]
///
/// The result is in the image's intensity units around 0: bright objects
/// positive, the removed background 0. With `sigma_large` 0 it is a plain
/// blur, with `sigma_small` 0 a background subtraction.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct BandpassSettings {
    /// σ of the narrower Gaussian: details finer than about this are
    /// smoothed away (noise). 0: no smoothing.
    #[schemars(range(min = 0, max = 10000))]
    pub sigma_small: f32,
    /// σ of the wider Gaussian, subtracted: structures coarser than about
    /// this are removed (uneven background). Must be larger than
    /// `sigma_small`; 0: nothing removed.
    #[schemars(range(min = 0, max = 10000))]
    pub sigma_large: f32,
    /// Unit both σ are expressed in.
    pub unit: SizeUnits,
}

impl Default for BandpassSettings {
    fn default() -> Self {
        Self {
            sigma_small: 1.0f32,
            sigma_large: 15.0f32,
            unit: SizeUnits::Pixels,
        }
    }
}

/// Smooths an image by averaging pixel intensities within a local neighborhood.
///
/// This algorithm applies a uniform box filter where every pixel within the moving
/// window contributes equally to the final value. It is a computationally fast
/// method used for general image smoothing, blending variations, and rapid noise
/// suppression where edge precision is less critical.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct BlurSettings {
    /// The size of the blur matrix.
    ///
    /// Must be an odd number (e.g., 3, 5, 7)
    #[schemars(range(min = 3, max = 27))]
    pub kernel_size: usize,
}

impl Default for BlurSettings {
    fn default() -> Self {
        Self {
            kernel_size: 3usize,
        }
    }
}

/// Separates a brightfield RGB image into its stains and keeps one as a
/// gray image: how much of the stain each pixel has (0 = none, 255 in 8 bit
/// = OD 2.55; the 8-bit value / 100 is the optical density).
///
/// For IHC: Stain 2 of H-DAB is the DAB (brown) signal - threshold it, or
/// measure the DAB per nucleus found on Stain 1.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ColorDeconvolutionSettings {
    /// The stains on the slide.
    pub stains: FiltersColorDeconvolutionStainVectorsSettings,
    /// The stain the step keeps.
    pub output: FiltersColorDeconvolutionStainOutputSettings,
    /// The brightness of empty glass (no tissue), 0-255 whatever the image's
    /// bit depth - lower it when the scanner's background isn't pure white.
    #[schemars(range(min = 1, max = 255))]
    pub background: f32,
}

impl Default for ColorDeconvolutionSettings {
    fn default() -> Self {
        Self {
            stains: FiltersColorDeconvolutionStainVectorsSettings::HDab,
            output: FiltersColorDeconvolutionStainOutputSettings::Stain1,
            background: 255.0f32,
        }
    }
}

/// A command that filters an image based on a specific HSV color range.
///
/// Pixels falling outside the HSV range are masked
/// out by setting to black.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ColorFilterCommandSettings {
    /// The HSV color bounds to be preserved by the filter.
    pub range: HsvRangeSettings,
}

/// Turns a colour (RGB) image into a gray image - e.g. before Threshold,
/// which needs one value per pixel. A gray image passes through unchanged.
///
/// For stains (Hematoxylin, DAB, Eosin) use Color Deconvolution instead; for
/// one colour range, Color Filter.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ColorToGrayscaleSettings {
    /// How the red, green and blue of a pixel become one gray value.
    pub method: FiltersColorToGrayscaleGrayscaleMethodSettings,
}

impl Default for ColorToGrayscaleSettings {
    fn default() -> Self {
        Self {
            method: FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness,
        }
    }
}

/// Enhances spots of one size with a band-pass: a slightly blurred minus a
/// more blurred copy of the image keeps the details of a spot's size and
/// removes finer noise and coarser background and structures.
///
/// [Difference of Gaussians] -> [Find Maxima] -> [Extract Objects]
///
/// Bright spots become positive peaks, dark spots negative ones, flat
/// background 0. Measure intensities on the original channel, not on this
/// image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct DifferenceOfGaussiansSettings {
    /// The scale σ of the spots to enhance (the narrower Gaussian; the
    /// wider one is 1.6 σ); as a guide, σ ≈
    /// spot radius / √2 (1.4 for spots of 4 px). Smaller details count as
    /// noise, larger ones as background.
    #[schemars(range(min = 0.1, max = 1000))]
    pub sigma: f32,
    /// Unit `sigma` is expressed in.
    pub unit: SizeUnits,
}

impl Default for DifferenceOfGaussiansSettings {
    fn default() -> Self {
        Self {
            sigma: 1.5f32,
            unit: SizeUnits::Pixels,
        }
    }
}

/// A command that calculates the Euclidean Distance Map (EDM) of an f32 image.
///
/// This algorithm identifies pixels below a threshold as "background" and
/// calculates the distance of every "foreground" pixel to the nearest background pixel.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct DistanceTransformSettings {
    /// Values less than or equal to this are treated as background (distance = 0).
    pub threshold: f32,
    /// If true, the pixels outside the image boundary are treated as background.
    pub edges_are_background: bool,
}

/// Extracts structural boundaries and fine edges using the multi-stage Canny algorithm.
///
/// This algorithm identifies optimal edge locations by calculating spatial intensity
/// gradients, suppressing non-maximum pixel responses to thin lines down to 1-pixel width,
/// and applying a dual-threshold hysteresis loop to preserve weak edges connected
/// to strong ones while completely rejecting isolated noise.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct EdgeDetectionCannySettings {
    /// Size of the Gaussian smoothing kernel.
    ///
    /// Must be an odd number (e.g., 3, 5). Larger values reduce
    /// noise but can blur fine edge details.
    pub kernel_size: usize,
    /// Lower bound for hysteresis thresholding [0.0, 1.0].
    ///
    /// Edges with a gradient intensity below this value are discarded.
    pub threshold_min: f32,
    /// Upper bound for hysteresis thresholding [0.0, 1.0].
    ///
    /// Edges with a gradient intensity above this value are considered
    /// "strong" and are automatically preserved.
    pub threshold_max: f32,
}

/// Extracts directional boundaries by computing spatial image intensity gradients.
///
/// This algorithm applies localized 3x3 kernels to approximate the first derivative
/// of pixel intensities across the horizontal and vertical axes. It highlights
/// areas of sharp luminance changes, producing a continuous gradient map that
/// emphasizes prominent structural edges and surface transitions.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct EdgeDetectionSobelSettings {
    /// The size of the Sobel operator window.
    ///
    /// Typically 3. Larger values (5, 7) provide a more smoothed
    /// gradient but result in "thicker" edges. Must be an odd number.
    pub kernel_size: usize,
}

/// Configuration for contrast enhancement and histogram manipulation.
///
/// This algorithm can perform linear contrast stretching, normalization,
/// or histogram equalization to improve the dynamic range of an image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct EnhanceContrastSettings {
    /// Percentage of pixels to "clip" from the top and bottom of the histogram.
    ///
    /// In percent (0 - 100), split evenly between the darkest and the
    /// brightest pixels, like ImageJ: 0.35 clips 0.175 % at each end. A small
    /// value (ImageJ's default is 0.35) ignores hot/dead pixels that would
    /// otherwise prevent effective contrast stretching.
    pub saturated_pixels: f32,
    /// Whether to linearly stretch the remaining pixel intensities to fill
    /// the full [0.0, 1.0] range.
    pub normalize: bool,
    /// Whether to apply Histogram Equalization.
    ///
    /// This redistributes pixel intensities to achieve a uniform distribution,
    /// which is highly effective for images with low contrast but high noise.
    pub equalize_histogram: bool,
}

/// Smooths an image and reduces background noise using a Gaussian kernel.
///
/// This algorithm applies a localized, bell-curve weighted blur that suppresses
/// high-frequency pixel variations (like camera noise, salt-and-pepper artifacts,
/// or dust) while preserving structural features. It is commonly used as a
/// preprocessing step to optimize thresholding and edge detection tasks.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct GaussianBlurSettings {
    /// The size of the blur matrix.
    ///
    /// Must be an odd number (e.g., 3, 5, 7).
    #[schemars(range(min = 3, max = 49))]
    pub kernel_size: usize,
    /// The standard deviation of the Gaussian kernel.
    ///
    /// Higher values create a more significant blur effect.
    /// $$N \approx 6\sigma + 1$$
    #[schemars(range(min = 0.1, max = 8))]
    pub sigma: f32,
}

impl Default for GaussianBlurSettings {
    fn default() -> Self {
        Self {
            kernel_size: 3usize,
            sigma: 0.34f32,
        }
    }
}

/// Extracts continuous structural ridges, tubular vessels, and blobs using second-order spatial derivatives.
///
/// This algorithm constructs a localized Hessian matrix for each pixel to analyze local curvature
/// and intensity topography. By evaluating the eigenvalues of this matrix, it differentiates
/// between directional ridges (like blood vessels or filaments), distinct intensity peaks (blobs),
/// and flat regions, making it highly effective for curvilinear feature extraction.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct HessianSettings {
    /// Determines which component of the Hessian matrix structure to extract.
    ///
    /// Depending on the mode, this can highlight interest points (blobs)
    /// or directional features (ridges).
    pub mode: FiltersHessianHessianModeSettings,
}

/// Defines a range within the HSV (Hue, Saturation, Value) color space.
///
/// This is commonly used for color-based filtering or "chroma keying."
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct HsvRangeSettings {
    /// Minimum Hue angle in degrees [0.0, 360.0].
    #[schemars(range(min = 0, max = 360))]
    pub min_h: f32,
    /// Maximum Hue angle in degrees [0.0, 360.0].
    #[schemars(range(min = 0, max = 360))]
    pub max_h: f32,
    /// Minimum Saturation normalized [0.0, 1.0].
    #[schemars(range(min = 0, max = 1))]
    pub min_s: f32,
    /// Maximum Saturation normalized [0.0, 1.0].
    #[schemars(range(min = 0, max = 1))]
    pub max_s: f32,
    /// Minimum Value (Brightness) normalized [0.0, 1.0].
    #[schemars(range(min = 0, max = 1))]
    pub min_v: f32,
    /// Maximum Value (Brightness) normalized [0.0, 1.0].
    #[schemars(range(min = 0, max = 1))]
    pub max_v: f32,
}

impl Default for HsvRangeSettings {
    fn default() -> Self {
        Self {
            min_h: 0.0f32,
            max_h: 360.0f32,
            min_s: 0.0f32,
            max_s: 1.0f32,
            min_v: 0.0f32,
            max_v: 1.0f32,
        }
    }
}

/// Use this when your images are brighter in the middle and dimmer toward
/// the edges/corners (vignetting), or show any other smooth shading pattern
/// that repeats the same way across every tile or every image from the same
/// microscope/camera setup - a consequence of the optics or illumination,
/// not the sample. Left uncorrected, that shading makes intensity
/// comparisons between regions of an image (or between images/wells)
/// unreliable, even though it rarely stops segmentation from finding
/// objects on its own.
///
/// Use **Rolling Ball** instead when the problem is a
/// *local* background glow or halo under/around individual objects (e.g.
/// out-of-focus light, autofluorescence, uneven staining) that differs from
/// image to image rather than being tied to the acquisition setup -
/// RollingBall strips that local floor so thresholding/segmentation works
/// cleanly. The two solve different problems: RollingBall won't fix a
/// global brightness gradient, and this filter won't remove a local halo.
///
/// ### How it works
///
/// Flat-field ("illumination") correction: estimates a smooth, slowly-varying
/// gain/offset field caused by uneven illumination (vignetting, dust on the
/// condenser, uneven excitation) and removes it in a single calculate+apply
/// step, so the field never has to be stored as an intermediate image
/// and re-read.
///
/// Unlike `RollingBall`, which estimates a *local* per-object background
/// baseline via a rolling structural element, this estimates one *global*,
/// low-frequency field for the whole image/channel.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct IlluminationCorrectionSettings {
    /// How the illumination field is estimated from the image.
    pub method: FiltersIlluminationCorrectionCorrectionMethodSettings,
    /// Block size, in pixels, used to reduce the image to a coarse
    /// illumination estimate before smoothing. Should be larger than the
    /// largest foreground object, so objects are averaged/eroded away and
    /// only the slow-varying illumination trend survives.
    #[schemars(range(min = 1, max = 2000))]
    pub block_size: usize,
    /// Smoothing applied to the block-reduced field to remove blockiness.
    pub smoothing: FiltersIlluminationCorrectionSmoothingMethodSettings,
    /// How the field is combined with the original image.
    pub apply_method: FiltersIlluminationCorrectionApplyMethodSettings,
    /// Stretch the corrected image's intensities to fill the full
    /// `[0.0, 1.0]` range afterward - guards against `Divide` pushing
    /// previously-dim regions above `1.0`.
    pub rescale: bool,
}

impl Default for IlluminationCorrectionSettings {
    fn default() -> Self {
        Self {
            method: FiltersIlluminationCorrectionCorrectionMethodSettings::default(),
            block_size: 60usize,
            smoothing: FiltersIlluminationCorrectionSmoothingMethodSettings::default(),
            apply_method: FiltersIlluminationCorrectionApplyMethodSettings::default(),
            rescale: bool::default(),
        }
    }
}

/// A filter that performs pixel-wise mathematical operations between the current
/// pipeline image and a secondary image stored in the cache.
///
/// This command allows for complex image blending, masking, and comparison.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImageMathSettings {
    /// The specific mathematical or logical operator to apply.
    pub operand: MathImageMathOperandSettings,
    /// The second image to use for the operation.
    pub second_image_address: ImageAddress,
    /// If false, the calculation is `(Current Image OP Cached Image)`.
    /// If true, the calculation is `(Cached Image OP Current Image)`.
    ///
    /// This is critical for non-commutative operations like Subtraction or Division.
    pub swap_operands: bool,
}

/// Configuration for adjusting image contrast and brightness.
///
/// This transformation applies a linear mapping to pixel values.
/// In manual mode, the output is typically calculated as:
/// `output = input * contrast + brightness`.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct IntensityTransformationSettings {
    /// Determines whether to use automated enhancement or user-defined values.
    pub mode: FiltersIntensityTransformIntensityTransformModeSettings,
    /// Contrast multiplier (gain).
    ///
    /// Only active in manual mode.
    /// Values > 1.0 increase contrast, while values < 1.0 decrease it.
    pub contrast: f32,
    /// Brightness offset (bias).
    ///
    /// Only active in manual mode.
    /// Positive values brighten the image, negative values darken it.
    pub brightness: f32,
}

/// Configuration for the Laplacian edge detection filter.
///
/// The Laplacian is a second-order derivative operator used to find regions of
/// rapid intensity change. It is particularly effective for detecting edges
/// and fine details, though it is highly sensitive to noise.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LaplacianSettings {
    /// The size of the discrete Laplacian aperture.
    ///
    /// Typically 3. Larger sizes (5, 7) approximate the Laplacian of Gaussian (LoG)
    /// more closely but are more computationally expensive. Must be an odd number.
    #[schemars(range(min = 3, max = 7))]
    pub kernel_size: usize,
}

impl Default for LaplacianSettings {
    fn default() -> Self {
        Self {
            kernel_size: 3usize,
        }
    }
}

/// Enhances spots of one size: keeps the details of a spot's size and
/// removes finer noise and coarser background and structures.
///
/// [Laplacian of Gaussian] -> [Find Maxima] -> [Extract Objects]
///
/// Bright spots become positive peaks, dark spots negative ones, flat and
/// evenly sloped background 0. Measure intensities on the original channel,
/// not on this image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LaplacianOfGaussianSettings {
    /// The scale σ of the spots to enhance (Lindeberg's `t = σ²`). A
    /// Gaussian spot of standard deviation σ responds most; as a guide, σ ≈
    /// spot radius / √2 (1.4 for spots of 4 px). Smaller details count as
    /// noise, larger ones as background.
    #[schemars(range(min = 0.1, max = 1000))]
    pub sigma: f32,
    /// Unit `sigma` is expressed in.
    pub unit: SizeUnits,
}

impl Default for LaplacianOfGaussianSettings {
    fn default() -> Self {
        Self {
            sigma: 1.5f32,
            unit: SizeUnits::Pixels,
        }
    }
}

fn _serde_default_loadchannel_projection() -> MathLoadChannelChannelZProjectionSettings {
    MathLoadChannelChannelZProjectionSettings::Auto
}
fn _serde_default_loadchannel_z_index() -> u32 {
    0u32
}
/// Loads an image channel as the image the following steps work on.
///
/// Replaces the current image. Use it as the first step of a pipeline
/// without an image source, or to switch channels within a pipeline - e.g.
/// a module that detects nuclei in one channel and cells in another.
///
/// Projection: Auto loads the channel as the project's z-stack setting does.
/// Any other choice loads it with its own z-projection, or one z-plane (None).
/// Use it with a project that analyzes one projection or one plane: if the project analyzes the z-planes one by one, the pipeline runs once per plane on the same image and its objects repeat for every plane.
/// Objects found on another projection are still drawn over the project's image, and annotations are matched to the project's z-planes.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LoadChannelSettings {
    /// The image channel to load.
    pub channel: ImageChannelIdx,
    /// Optional z projection setting
    ///
    /// If set to Auto the global z-projection setting from the project is used.
    /// If not Auto the image channel is loaded with the given z-projection settings.
    #[serde(default = "_serde_default_loadchannel_projection")]
    pub projection: MathLoadChannelChannelZProjectionSettings,
    /// With projection None: the z-plane loaded (0 = the first).
    #[serde(default = "_serde_default_loadchannel_z_index")]
    pub z_index: u32,
}

impl Default for LoadChannelSettings {
    fn default() -> Self {
        Self {
            channel: ImageChannelIdx::default(),
            projection: MathLoadChannelChannelZProjectionSettings::Auto,
            z_index: 0u32,
        }
    }
}

/// A background subtraction filter that uses a median rank operator.
///
/// This algorithm is highly effective for removing large-scale background
/// variations while preserving small, high-contrast features. It works by
/// estimating the background as the median intensity within a local radius.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MedianSubtractSettings {
    /// The radius of the neighborhood used to estimate the background.
    ///
    /// Features smaller than this radius will be preserved, while
    /// larger structures will be treated as background and removed.
    pub radius: f64,
}

/// A filter that applies mathematical morphology to an image.
///
/// Morphological operations use a structuring element (kernel) to probe
/// and modify the shapes within an image: a disk, ellipse, square,
/// rectangle, diamond, octagon, star, cross or a line (horizontal,
/// vertical, diagonal), sized by a radius or by a width and height. E.g. a
/// Close with a horizontal line joins the bands of a row into one region,
/// an Open with a vertical one keeps only tall structures.
///
/// Its place in the pipeline decides what it works on: before a
/// segmentation on the image, after one (e.g. a Threshold) on the
/// segmentation mask - every class transformed as its own mask: classes grow
/// into background only (Dilate) and touching classes shrink away from each
/// other equally (Erode), whatever their class numbers.
///
/// Pixels outside the image are ignored: nothing darkens or shrinks from
/// the image border. Close (and Black top-hat) therefore also fills a gap
/// between an object and the border that is narrower than half the kernel.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MorphologicalCommandSettings {
    /// The transformation type (e.g., Dilate, Erode).
    pub op: MorphologyMorphologicalTransformationMorphOpsSettings,
    /// The shape of the structuring element.
    pub kernel_shape: MorphologyMorphologicalTransformationKernelShapesSettings,
    /// The size of the structuring element: a radius, or a width and height.
    pub size: MorphologyMorphologicalTransformationKernelSizingSettings,
}

/// A filter that transforms pixels based on the statistical rank of their neighbors.
///
/// Rank filters are non-linear operators used for noise reduction,
/// morphological operations, and feature enhancement.
///
/// This algorithm sorts (ranks) all pixel values within a local neighborhood
/// window and assigns a specific percentile value to the center pixel. By selecting
/// different ranks, it acts as a configurable operator: the minimum rank performs
/// erosion, the maximum rank performs dilation, and the median rank (50th percentile)
/// provides highly effective impulse noise suppression while preserving sharp structural edges.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct RankFilterSettings {
    /// The circular radius of the neighborhood to consider.
    ///
    /// A radius of 1.0 roughly corresponds to a 3x3 square, while larger
    /// values increase the effect's strength and computational cost.
    pub radius: f64,
    /// The specific ranking algorithm to apply to the neighborhood.
    pub filter_type: FiltersRankFilterRankFilterTypeSettings,
}

/// Removes non-uniform background illumination by calculating a local intensity baseline.
///
/// This algorithm models the image as a 3D intensity landscape and conceptually rolls
/// a sphere of a user-defined radius underneath it. The ball cannot penetrate narrow
/// intensity peaks (true signal objects) but follows the sweeping, lower-frequency
/// curves of background variations. The path traced by the ball establishes a local
/// baseline map that is subtracted from the original image to isolate foreground features.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RollingBallSettings {
    /// The radius of the ball or paraboloid in pixels.
    ///
    /// This should be at least as large as the radius of the largest
    /// object in the image that is not part of the background.
    #[schemars(range(min = 1, max = 64))]
    pub radius: f64,
    /// The geometric shape of the rolling structural element.
    pub ball_type: FiltersRollingBallBallTypeSettings,
    pub pre_smooth: bool,
}

impl Default for RollingBallSettings {
    fn default() -> Self {
        Self {
            radius: 4.0f64,
            ball_type: FiltersRollingBallBallTypeSettings::default(),
            pre_smooth: bool::default(),
        }
    }
}

/// Analyzes local image texture, directional orientation, and corner features using a second-moment matrix.
///
/// This algorithm summarizes the predominant directions of the image gradient within a local
/// neighborhood, smoothing the structural data with a Gaussian window. By evaluating the
/// eigenvalues of the resulting matrix tensor, it distinguishes between flat areas (both eigenvalues
/// near zero), straight linear boundaries (one dominant eigenvalue indicating structural direction),
/// and complex corners or intersections (two large eigenvalues).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct StructureTensorSettings {
    /// The mathematical output to be produced by the algorithm.
    pub mode: FiltersStructureTensorTensorModeSettings,
    /// The size of the integration window used to average the local gradients.
    ///
    /// Larger windows provide more stability against noise but reduce
    /// spatial resolution.
    pub kernel_size: usize,
    /// The standard deviation for the Gaussian weighting of the integration window.
    ///
    /// Controls the spatial "reach" of the neighborhood analysis.
    pub sigma: f32,
}

/// Removes a signal from the image with a channel that shows only that
/// signal (the reference) - e.g. serum filaments or autofluorescence in an
/// EV spot channel: `residual = S − (a · align(T) + b)`. The scale `a`, the
/// offset `b` and the shift are set by hand or estimated from the image.
/// Typically the first step of a pipeline, before the spot detection.
///
/// **Order:** camera offset → background (both channels) → alignment (the
/// reference shifted onto the target - before the fit: a wrong shift gives
/// a wrong `a` and leaves a relief) → extra blur of the sharper channel (set
/// by hand or estimated per image, see [`Sharpness`]) →
/// the same smoothing of both (unsmoothed, noise in the reference biases
/// `a` low) → factor → subtraction (by default only where the reference is
/// brighter than its background).
///
/// **Assumption:** estimating the factor from the image assumes the target's
/// own signal is not correlated with the reference. If it binds the
/// reference structure (e.g. a protein on the filaments), use a Fixed
/// factor measured on single-stain controls.
///
/// **Reading the residual:** a relief (bright on one side, dark on the
/// other) → alignment. A bright centre line with dark sides → raise the
/// target's extra blur; a dark centre line with bright sides → raise the
/// reference's. The whole structure too bright or too dark → Factor scale.
///
/// **Spot detection afterwards:** leftovers of the structure that one
/// factor can't remove (e.g. channels focused differently) and the higher
/// photon noise of bright regions look like spots to a global cut-off.
/// Output Significance divides the residual by its local noise, so a
/// cut-off (e.g. 5 in a threshold) means the same everywhere.
///
/// Measures per image: the factor, offset, shift, alignment quality, R²,
/// the parts of fit and saturated pixels, whether a fallback was used (for
/// the shift or the factor) and with Sharpness Auto the extra blurs used (on an image split into tiles: the median over the
/// tiles). Exclude
/// Image can leave images out by them - e.g. "Fallback used" above 0.5.
///
/// Runs per tile, the whole image up to 4096 px: on a larger image each
/// tile has its own estimates for now (Image scope logs a warning), and the
/// shift pads the tile borders with their edge pixels (no overlap with the
/// neighbouring tiles).
///
/// The EV-in-serum assay - spots in the current image, the serum channel 4,
/// everything else at its default:
///
/// ```json
/// { "type": "SUBTRACT_REFERENCE_CHANNEL", "id": "reference", "referenceChannel": 4 }
/// ```
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SubtractReferenceChannelSettings {
    /// Image to correct: the current pipeline image, or a channel.
    pub target: MathSubtractReferenceChannelTargetSourceSettings,
    /// Channel containing only the signal to remove.
    pub reference_channel: ImageChannelIdx,
    /// Output: the residual, or the scaled aligned reference (for
    /// inspection).
    pub output: MathSubtractReferenceChannelOutputImageSettings,
    /// How the reference is shifted onto the target.
    pub alignment: MathSubtractReferenceChannelAlignmentSettings,
    /// Interpolation for the shift.
    pub interpolation: MathSubtractReferenceChannelShiftInterpolationSettings,
    /// Slowly varying background, removed from both channels.
    pub background: MathSubtractReferenceChannelBackgroundSettings,
    /// Gaussian smoothing (σ, px) applied identically to both channels (0 =
    /// off).
    #[schemars(range(min = 0, max = 20))]
    pub smoothing_sigma: f32,
    /// How the sharper channel is blurred to the other's sharpness before
    /// the fit: by the extra blurs set below, or estimated per image.
    pub sharpness: MathSubtractReferenceChannelSharpnessSettings,
    /// Extra blur (σ, px) for the target if it is sharper than the
    /// reference (0 = off). With Sharpness Auto: used when no estimate is
    /// made.
    #[schemars(range(min = 0, max = 20))]
    pub target_extra_sigma: f32,
    /// Extra blur (σ, px) for the reference if it is sharper than the
    /// target (0 = off). With Sharpness Auto: used when no estimate is
    /// made.
    #[schemars(range(min = 0, max = 20))]
    pub reference_extra_sigma: f32,
    /// Camera offset subtracted from target and reference before anything
    /// else.
    pub camera_offset: MathSubtractReferenceChannelCameraOffsetSettings,
    /// Pixels at or above this level (in either channel) are left out of
    /// all estimates - and their neighbours as far as the blurs and the
    /// shift reach.
    pub saturation: MathSubtractReferenceChannelSaturationSettings,
    /// How the scale factor `a` is set.
    pub factor: MathSubtractReferenceChannelFactorSettings,
    /// Multiplies `a` after it is set (fine tuning, 1 = unchanged).
    #[schemars(range(min = 0, max = 100))]
    pub factor_scale: f32,
    /// Names the step's measurements (factor, shift, …) in the results.
    pub id: String,
    /// Area the estimates (shift, factor) are computed over.
    pub estimation_scope: MathSubtractReferenceChannelEstimationScopeSettings,
    /// Local maximum of the reference over this radius (px) before
    /// subtracting; tolerates a small leftover shift or edge mismatch (0 =
    /// off).
    #[schemars(range(min = 0, max = 10))]
    pub edge_tolerance: f32,
    /// Subtract only where the reference is brighter than its background
    /// (after the background is removed): dark lines or holes in the
    /// reference (cracks, gaps) subtract nothing instead of brightening the
    /// result. Off: the reference's dips are subtracted too. Needs a
    /// background removal - without one the reference is never below 0.
    pub only_brighter_reference: bool,
    /// Set negative residual values to 0.
    pub clip_negative: bool,
}

impl Default for SubtractReferenceChannelSettings {
    fn default() -> Self {
        Self {
            target: MathSubtractReferenceChannelTargetSourceSettings::default(),
            reference_channel: ImageChannelIdx(1),
            output: MathSubtractReferenceChannelOutputImageSettings::Residual,
            alignment: MathSubtractReferenceChannelAlignmentSettings::default(),
            interpolation: MathSubtractReferenceChannelShiftInterpolationSettings::Cubic,
            background: MathSubtractReferenceChannelBackgroundSettings::default(),
            smoothing_sigma: 1.0f32,
            sharpness: MathSubtractReferenceChannelSharpnessSettings::Manual,
            target_extra_sigma: 0.0f32,
            reference_extra_sigma: 0.0f32,
            camera_offset: MathSubtractReferenceChannelCameraOffsetSettings::default(),
            saturation: MathSubtractReferenceChannelSaturationSettings::default(),
            factor: MathSubtractReferenceChannelFactorSettings::default(),
            factor_scale: 1.0f32,
            id: String::default(),
            estimation_scope: MathSubtractReferenceChannelEstimationScopeSettings::Image,
            edge_tolerance: 0.0f32,
            only_brighter_reference: true,
            clip_negative: true,
        }
    }
}

/// Shifts the image by a fraction of a pixel; it keeps its size.
///
/// Positive `dy` moves the content down, positive `dx` to the right:
/// `output(y, x) = input(y − dy, x − dx)` - as `scipy.ndimage.shift`, so
/// shifts measured in Python can be used as they are. The strip the shift
/// empties at the edge is filled as set under Padding. A volume is shifted
/// plane by plane; a colour image the same in every colour.
///
/// Cubic is Keys' cubic convolution with a = −0.5 (Catmull-Rom). Whole-pixel
/// shifts copy the pixels, whatever the interpolation. Label images can
/// only be shifted with Nearest.
///
/// Runs per tile: on an image split into tiles (larger than 4096 px) the
/// padding also fills the strip at the inner tile borders - as wide as the
/// shift.
///
/// A fixed channel shift as a step of a module:
///
/// ```json
/// { "id": 2, "enabled": true,
/// "command": { "type": "TRANSLATE_IMAGE", "dy": 0.5, "dx": -1.25,
/// "interpolation": "CUBIC", "padding": "REPLICATE", "padValue": 0.0 } }
/// ```
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TranslateImageSettings {
    /// Shift down (+) or up (−) in pixels; fractions allowed.
    #[schemars(range(min = -1000, max = 1000))]
    pub dy: f64,
    /// Shift right (+) or left (−) in pixels; fractions allowed.
    #[schemars(range(min = -1000, max = 1000))]
    pub dx: f64,
    /// How pixel values between grid positions are computed.
    pub interpolation: SpartialTransformTranslateImageInterpolationSettings,
    /// What fills the strip that the shift empties at the image edge.
    pub padding: SpartialTransformTranslateImagePaddingSettings,
    /// Fill value for padding = Constant.
    #[schemars(range(min = -65535, max = 65535))]
    pub pad_value: f32,
}

impl Default for TranslateImageSettings {
    fn default() -> Self {
        Self {
            dy: 0.0f64,
            dx: 0.0f64,
            interpolation: SpartialTransformTranslateImageInterpolationSettings::Linear,
            padding: SpartialTransformTranslateImagePaddingSettings::Replicate,
            pad_value: 0.0f32,
        }
    }
}

/// Highlights lines (fibres, neurites, vessels) of the given widths, so a
/// threshold segments them (Frangi vesselness).
///
/// [Vesselness] -> [Threshold] -> [Connected Components] -> [Extract Objects] -> [Skeletonize Objects]
///
/// The result is 0..1: high in the middle of a line, low for the
/// background, blobs and flat areas.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct VesselnessSettings {
    /// The width of the thinnest lines to find.
    #[schemars(range(min = 0.5, max = 1000))]
    pub min_width: f32,
    /// The width of the widest lines to find.
    #[schemars(range(min = 0.5, max = 1000))]
    pub max_width: f32,
    /// How many widths between the thinnest and the widest are tried
    /// (spaced evenly on a log scale). More: steadier response over the
    /// widths, slower.
    #[schemars(range(min = 1, max = 10))]
    pub width_steps: usize,
    /// Unit the widths are expressed in.
    pub width_unit: SizeUnits,
    /// Bright lines on a dark background (fluorescence) or dark lines on a
    /// bright one (brightfield).
    pub polarity: FiltersVesselnessLinePolaritySettings,
    /// How strongly blobs are suppressed (Frangi's β): lower suppresses
    /// more, so only clearly elongated structures stay.
    #[schemars(range(min = 0.05, max = 5))]
    pub blob_suppression: f32,
    /// Structures much weaker than this count as noise (Frangi's c, on the
    /// relative 0..1 scale of the image's second derivatives). 0:
    /// automatic - half the strongest structure in the image (on a whole
    /// slide: in each tile).
    #[schemars(range(min = 0, max = 1))]
    pub noise_level: f32,
}

impl Default for VesselnessSettings {
    fn default() -> Self {
        Self {
            min_width: 2.0f32,
            max_width: 6.0f32,
            width_steps: 3usize,
            width_unit: SizeUnits::Pixels,
            polarity: FiltersVesselnessLinePolaritySettings::Bright,
            blob_suppression: 0.5f32,
            noise_level: 0.0f32,
        }
    }
}

/// Enhances spots by combining several levels of detail: keeps what stands
/// out of the noise at each level from `first_level` to `levels`.
///
/// [Wavelet Spots] -> [Find Maxima] -> [Extract Objects]
///
/// The result is positive at bright spots and exactly 0 everywhere else
/// (background, dark spots, what stands out at one level only). With output
/// Product it is the paper's multiscale product: the image's intensities to
/// the power of the number of combined levels, so a manual cut-off in Find
/// Maxima is the paper's detection level in these units. With output
/// Intensity it is in the image's units. Measure intensities on the
/// original channel, not on this image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct WaveletSpotsSettings {
    /// How many levels are computed: level i holds details of about 2^i
    /// pixels, so 3 suits spots up to about 8 px.
    #[schemars(range(min = 2, max = 5))]
    pub levels: usize,
    /// The finest level that is combined; the levels below are skipped.
    /// Level 1 is mostly noise: 2 gives fewer false spots for spots of 4 px
    /// and more. At most `levels`.
    #[schemars(range(min = 1, max = 5))]
    pub first_level: usize,
    /// A level counts at a pixel only where it is at least this many times
    /// its noise; 3 in the paper.
    #[schemars(range(min = 0, max = 20))]
    pub noise_factor: f32,
    /// How the noise of each level is estimated.
    pub noise: FiltersWaveletSpotsWaveletNoiseSettings,
    /// The unit of the result.
    pub output: FiltersWaveletSpotsWaveletOutputSettings,
}

impl Default for WaveletSpotsSettings {
    fn default() -> Self {
        Self {
            levels: 3usize,
            first_level: 1usize,
            noise_factor: 3.0f32,
            noise: FiltersWaveletSpotsWaveletNoiseSettings::PerLevel,
            output: FiltersWaveletSpotsWaveletOutputSettings::Product,
        }
    }
}

/// A filter that computes the Gaussian-weighted standard deviation of a local neighborhood.
///
/// Unlike a standard deviation filter which treats all pixels in a window equally,
/// the Weighted Deviation uses a Gaussian kernel to give more importance to
/// pixels closer to the center. This is particularly effective for edge-preserving
/// noise analysis and local contrast enhancement.
///
/// This algorithm evaluates local variance by calculating two distinct Gaussian-blurred
/// baselines across the image: the weighted average of the pixel intensities, and the
/// weighted average of the squared intensities. By subtracting the squared mean from
/// the mean of squares, it yields a localized, smooth statistical variance map that
/// highlights micro-textures and subtle surface boundaries without producing blocky artifacts.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct WeightedDeviationSettings {
    /// The size of the local neighborhood window.
    ///
    /// Must be an odd number. Larger windows capture broader texture
    /// variations but increase computational load.
    pub kernel_size: usize,
    /// The standard deviation for the Gaussian weighting function.
    ///
    /// Defines the "softness" of the neighborhood boundaries. A larger
    /// sigma includes more of the surrounding context in the deviation calculation.
    pub sigma: f32,
}

// ============ SEGMENTATION ============

fn _serde_default_cellpose_max_resize() -> i32 {
    0i32
}
fn _serde_default_cellpose_flow_threshold() -> f32 {
    0.4f32
}
fn _serde_default_cellpose_cellpose_postprocessing() -> bool {
    true
}
fn _serde_default_cellpose_replicate_gray_channel() -> bool {
    true
}
fn _serde_default_cellpose_normalization()
-> AiSegmentationInputNormalizationInputNormalizationSettings {
    AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
}
/// Instance segmentation using a Cellpose-SAM model
///
/// [AI Cellpose Segmentation] -> [Extract Objects]
///
/// Object segmentation using Cellpose-SAM model which can be downloaded from
/// https://evanalyzer.org/downloads/#ai-models
///
/// Cellpose-SAM is a biological segmentation model that integrates the pretrained transformer
/// architecture of Meta's Segment Anything Model (SAM) with the Cellpose framework to accurately
/// predict vector flow fields for dense cellular structures.
/// By combining these methods, it achieves "superhuman generalization," outperforming the average
/// accuracy of human annotators and reaching near-optimal cell masking performance. [1]
///
/// [1] Pachitariu, M., Rariden, M., & Stringer, C. (2025). Cellpose-SAM: superhuman generalization for cellular segmentation. bioRxiv. doi.org
///
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct CellposeSettings {
    /// The Cellpose-SAM model file (EVAnalyzer's `.safetensors`, converted
    /// once from Cellpose's own, e.g. `cpsam_v2`).
    pub model_path: PathBuf,
    /// The class assigned to pixels of every detected object. All other
    /// pixels are assigned `SegmentationClass::BACKGROUND`.
    pub segmentation_class: SegmentationClass,
    /// Number of input channels the model expects. The grayscale image goes in
    /// channel 0; any further channels are zero-filled. Cellpose-SAM's
    /// patch-embedding convolution only has weights for up to 3 input
    /// channels: `2` (cytoplasm + optional nucleus) is standard, `1` is for
    /// single-channel exports.
    #[schemars(range(min = 1, max = 3))]
    pub input_channels: i32,
    /// Cell probability above which a pixel takes part in the flow dynamics and
    /// can be assigned to an object. The raw cell-probability logits are passed
    /// through a sigmoid first, so this is a probability in `[0, 1]` (Cellpose's
    /// default logit threshold of `0` corresponds to `0.5`).
    #[schemars(range(min = 0, max = 1))]
    pub probability_threshold: f32,
    /// Number of Euler integration steps used to follow the flow field. Higher
    /// values let pixels of large cells reach their sink at the cost of runtime;
    /// Cellpose's default is `200`.
    #[schemars(range(min = 1, max = 1000))]
    pub flow_iterations: i32,
    /// Minimum object size, in pixels. After the dynamics, any instance smaller
    /// than this is removed (its pixels become background). `0` disables the filter.
    #[schemars(range(min = 0, max = 100000))]
    pub min_object_size: i32,
    /// Longest image side, in pixels, the image is scaled down to before
    /// segmentation; the masks are scaled back up to the original size
    /// afterwards. Smaller values make large cells look like the cell sizes
    /// the model was trained on and are faster. The scale is taken from the
    /// full image, so every tile is scaled the same. `0` keeps the full
    /// resolution (the Cellpose web demo uses `1000`).
    #[schemars(range(min = 0, max = 100000))]
    #[serde(default = "_serde_default_cellpose_max_resize")]
    pub max_resize: i32,
    /// Flow error threshold: an object whose shape doesn't match the flows
    /// the model predicted (mean squared error above this value) is removed.
    /// Increase to keep more objects, decrease to keep only clean ones. `0`
    /// disables the check (Cellpose's default is `0.4`).
    #[schemars(range(min = 0, max = 10))]
    #[serde(default = "_serde_default_cellpose_flow_threshold")]
    pub flow_threshold: f32,
    /// Build the objects from the flows exactly like Cellpose does: pixels
    /// follow the interpolated flows, an object only starts where more than
    /// 10 pixels end up together, and pixels that reach no such spot become
    /// background. Off, every spot any pixel ends up at starts an object,
    /// which can join touching cells. Cellpose also fills the holes inside
    /// each object - add a Fill Object Holes step after this one for that.
    #[serde(default = "_serde_default_cellpose_cellpose_postprocessing")]
    pub cellpose_postprocessing: bool,
    /// Copy the gray image into every input channel instead of filling the
    /// extra channels with zeros. With `input_channels = 3` this matches
    /// Cellpose run on an RGB image whose channels are (nearly) equal.
    #[serde(default = "_serde_default_cellpose_replicate_gray_channel")]
    pub replicate_gray_channel: bool,
    /// How the image is scaled before the model sees it: by default the
    /// tile's 1st and 99th percentile become 0 and 1, as Cellpose does.
    #[serde(default = "_serde_default_cellpose_normalization")]
    pub normalization: AiSegmentationInputNormalizationInputNormalizationSettings,
}

impl Default for CellposeSettings {
    fn default() -> Self {
        Self {
            model_path: PathBuf::default(),
            segmentation_class: SegmentationClass(1),
            input_channels: 2i32,
            probability_threshold: 0.5f32,
            flow_iterations: 200i32,
            min_object_size: 15i32,
            max_resize: 0i32,
            flow_threshold: 0.4f32,
            cellpose_postprocessing: true,
            replicate_gray_channel: true,
            normalization: AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault,
        }
    }
}

/// Finds spots as local maxima: each pixel that is the brightest within the
/// radius becomes one 1-pixel object.
///
/// [Laplacian of Gaussian | Difference of Gaussians | Wavelet Spots | Gaussian Blur] -> [Find Maxima] -> [Extract Objects] -> [Transform Objects (Draw Circle)]
///
/// Writes the segmentation and the instance map (both replaced): the maxima
/// get the segmentation class and one instance each; the image stays as it
/// is. A plateau (equal neighbouring pixels) gives one maximum, its pixel
/// nearest the plateau's centre; of equal maxima within the radius the one
/// found first (row order) is kept. Flat regions (a background of 0) are
/// never maxima.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct FindMaximaSettings {
    /// A pixel is a maximum only if no pixel within this radius is brighter.
    /// About half the spot diameter: smaller finds several maxima per spot,
    /// larger merges neighbouring spots into one.
    #[schemars(range(min = 1, max = 1000))]
    pub radius: f32,
    /// Unit `radius` is expressed in.
    pub radius_unit: SizeUnits,
    /// How the quality cut-off is chosen. A maximum's quality is the image's
    /// value at it.
    ///
    /// Manual: maxima above `min_quality` are kept.
    /// Otsu: Otsu's method on the qualities of all maxima of the image
    /// splits spots from noise peaks.
    /// Noise: maxima more than `noise_factor` times the image's noise above
    /// its background are kept - the same factor fits every exposure.
    ///
    /// With Otsu and Noise `min_quality` stays the lowest cut-off, so an
    /// image without spots doesn't turn its noise into spots.
    pub cutoff: SegmentationFindMaximaMaximaCutoffSettings,
    /// Maxima with a quality at or below this value are dropped (with Otsu
    /// and Noise: the lowest cut-off).
    #[schemars(range(min = 0, max = 65535))]
    pub min_quality: f32,
    /// Unit used for `min_quality`.
    ///
    /// bit: 0 - 255/65535
    /// %: 0 - 100.0
    /// rel: 0 - 1.0
    pub quality_unit: PixelUnits,
    /// Only maxima on pixels of the current segmentation (any class, e.g.
    /// from a Threshold before) count. Brighter pixels outside it still
    /// suppress maxima within the radius.
    pub inside_segmentation: bool,
    /// Drop maxima closer to the image border than the radius.
    pub exclude_at_edges: bool,
    /// The segmentation class the maxima get.
    pub segmentation_class: SegmentationClass,
}

impl Default for FindMaximaSettings {
    fn default() -> Self {
        Self {
            radius: 2.0f32,
            radius_unit: SizeUnits::Pixels,
            cutoff: SegmentationFindMaximaMaximaCutoffSettings::Manual,
            min_quality: 0.0f32,
            quality_unit: PixelUnits::Bit,
            inside_segmentation: bool::default(),
            exclude_at_edges: bool::default(),
            segmentation_class: SegmentationClass::default(),
        }
    }
}

fn _serde_default_pixelclassifier_min_certainty() -> f32 {
    0.0f32
}
/// Segments the image with a pixel classifier trained in the AI training dialog.
///
/// [Preprocessing] -> [Pixel classifier] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]
///
/// Train a classifier in EVAnalyzer's AI training dialog from your annotated objects; the training saves it as an `.evamodel` file, which this step applies.
/// The classifier assigns every pixel of the image to a class, producing a segmented image.
/// The segmentation mapping translates the model's classes into this project's segmentation classes.
///
/// Use a pixel classifier in place of a threshold step.
/// Like a threshold, it is usually followed by a Connected Components step and then an Extract Objects step.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PixelClassifierSettings {
    /// Path to a trained pixel classifier model, saved from the AI training dialog.
    pub model_path: PathBuf,
    /// Maps the model's predicted classes to this project's segmentation classes.
    pub segmentation_mapping: Vec<SegmentationMappingSettings>,
    /// Pixels the model is less sure about than this become background (0 = off).
    /// The certainty is the share of trees (random forest) or neighbours (KNN) voting for the class, or the probability of the class (MLP).
    #[schemars(range(min = 0, max = 1))]
    #[serde(default = "_serde_default_pixelclassifier_min_certainty")]
    pub min_certainty: f32,
}

/// Maps one class the model was trained to predict to a class ID meaningful
/// in this project. Model class IDs are a snapshot taken at training time
/// (see `evanalyzer_cfg::PixelClassLabel`'s doc comment) and aren't
/// guaranteed to line up with this project's own `SegmentationClass` IDs -
/// this is the bridge between the two.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SegmentationMappingSettings {
    /// The class the classifier model predicts.
    pub model_class: ModelSegmentationClass,
    /// The project's own segmentation class pixels predicted as
    /// `model_class` are written as.
    pub segmentation_class: SegmentationClass,
}

fn _serde_default_spotnet_piece_size() -> AiSegmentationPieceSizePieceSizeSettings {
    AiSegmentationPieceSizePieceSizeSettings::Auto
}
fn _serde_default_spotnet_normalization()
-> AiSegmentationInputNormalizationInputNormalizationSettings {
    AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
}
/// Spot detection with a SpotNet model trained in EVAnalyzer (`.safetensors`):
/// a small network that gives every pixel the probability of being a spot's
/// centre; the map's peaks above `threshold` become one-pixel objects, one
/// per spot - also for touching spots, which a threshold would merge.
///
/// The spots are found in the pipeline's image. A model trained with a
/// reference channel (a channel showing only the structures spots must not
/// be found on, e.g. serum) gets that channel too and compares the two
/// itself - tolerant to channels a few pixels apart. Runs on a GPU when
/// there is one, else on the CPU.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SpotnetSettings {
    /// The SpotNet model file (EVAnalyzer's `.safetensors`), trained in the app.
    pub model_path: PathBuf,
    /// The class every found spot gets. All other pixels are assigned
    /// `SegmentationClass::BACKGROUND`.
    pub segmentation_class: SegmentationClass,
    /// A peak of the spot probability counts as a spot from this on: lower
    /// finds fainter spots and more wrong ones.
    #[schemars(range(min = 0, max = 1))]
    pub threshold: f32,
    /// The second input of a model trained with a reference channel; none
    /// for a model of the spot channel alone.
    pub reference: AiSegmentationSpotnetSpotReferenceSettings,
    /// How large the pieces are that a large tile runs through the network
    /// in: smaller ones take less RAM, larger ones are faster.
    #[serde(default = "_serde_default_spotnet_piece_size")]
    pub piece_size: AiSegmentationPieceSizePieceSizeSettings,
    /// How the image is scaled before the model sees it: by default each
    /// channel's 1st and 99.8th percentile of the tile become 0 and 1, as
    /// the model was trained.
    #[serde(default = "_serde_default_spotnet_normalization")]
    pub normalization: AiSegmentationInputNormalizationInputNormalizationSettings,
}

impl Default for SpotnetSettings {
    fn default() -> Self {
        Self {
            model_path: PathBuf::default(),
            segmentation_class: SegmentationClass(1),
            threshold: 0.5f32,
            reference: AiSegmentationSpotnetSpotReferenceSettings::None,
            piece_size: AiSegmentationPieceSizePieceSizeSettings::Auto,
            normalization: AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault,
        }
    }
}

fn _serde_default_stardist_piece_size() -> AiSegmentationPieceSizePieceSizeSettings {
    AiSegmentationPieceSizePieceSizeSettings::Auto
}
fn _serde_default_stardist_normalization()
-> AiSegmentationInputNormalizationInputNormalizationSettings {
    AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
}
/// Instance segmentation with a pretrained StarDist 2D model, from an
/// EVAnalyzer model file (`.safetensors`, converted once from StarDist's own,
/// e.g. `2D_versatile_fluo` - `crates/nn`).
///
/// For each grid cell the model gives the probability of an object's centre
/// and the distances to its boundary along `n_rays` equally spaced angles
/// (StarDist's star-convex polygons). On a grid coarser than the pixels the
/// polygons are scaled back to the image.
///
/// Per grid cell candidates above `probability_threshold` are converted to
/// star-convex polygons, then greedily filtered with non-maximum suppression
/// (polygons whose pixel-overlap ratio with a higher-scoring candidate exceeds
/// `nms_threshold` are discarded) before being rasterized into the pipeline's
/// segmentation and instance maps. Runs on a GPU when there is one
/// (convolutions in half precision there), else on the CPU.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct StardistSettings {
    /// The StarDist model file (EVAnalyzer's `.safetensors`).
    pub model_path: PathBuf,
    /// The class assigned to pixels of every detected object. All other
    /// pixels are assigned `SegmentationClass::BACKGROUND`.
    pub segmentation_class: SegmentationClass,
    /// Probability above which a grid cell is considered a candidate object center.
    #[schemars(range(min = 0, max = 1))]
    pub probability_threshold: f32,
    /// Pixel-overlap ratio (intersection / union) above which a lower-scoring
    /// candidate polygon is suppressed in favor of an overlapping higher-scoring one.
    #[schemars(range(min = 0, max = 1))]
    pub nms_threshold: f32,
    /// How large the pieces are that a large tile runs through the network
    /// in: smaller ones take less RAM, larger ones are faster.
    #[serde(default = "_serde_default_stardist_piece_size")]
    pub piece_size: AiSegmentationPieceSizePieceSizeSettings,
    /// How the image is scaled before the model sees it: by default the
    /// tile's 1st and 99.8th percentile become 0 and 1, as StarDist's
    /// models were trained.
    #[serde(default = "_serde_default_stardist_normalization")]
    pub normalization: AiSegmentationInputNormalizationInputNormalizationSettings,
}

impl Default for StardistSettings {
    fn default() -> Self {
        Self {
            model_path: PathBuf::default(),
            segmentation_class: SegmentationClass(1),
            probability_threshold: 0.5f32,
            nms_threshold: 0.3f32,
            piece_size: AiSegmentationPieceSizePieceSizeSettings::Auto,
            normalization: AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault,
        }
    }
}

fn _serde_default_threshold_id() -> String {
    String::default()
}
/// A filter that segments an image into discrete classes based on intensity.
///
/// This supports "Multi-Otsu" style behavior by allowing several
/// thresholds. Each pixel is evaluated against them to determine which
/// segmentation class it belongs to.
///
/// Measures per image the lower threshold each entry used - computed by an
/// automatic method or set by hand, in the entry's unit - so images whose
/// threshold is off can be found (and left out with Exclude Image). On an
/// image split into tiles: the median over the tiles.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThresholdSettings {
    /// Names the step's measurements (the thresholds used) in the results.
    /// Empty (a threshold a script or another command runs): nothing is
    /// measured.
    #[serde(default = "_serde_default_threshold_id")]
    pub id: String,
    /// A list of thresholding layers. Overlapping ranges are resolved
    /// by the order of the vector (last-in priority).
    pub thresholds: Vec<ThresholdEntrySettings>,
}

fn _serde_default_thresholdentry_value_source() -> SegmentationThresholdThresholdValueSourceSettings
{
    SegmentationThresholdThresholdValueSourceSettings::ActualImage
}
/// Configuration for a single thresholding operation within a multi-threshold stack.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ThresholdEntrySettings {
    /// The algorithm to use (Manual or Automatic).
    pub method: SegmentationThresholdThresholdMethodSettings,
    /// The lower intensity bound. Used directly in `Manual` mode, or as a
    /// floor for auto-methods.
    #[schemars(range(min = 0, max = 65535))]
    pub min_threshold: f32,
    /// The upper intensity bound. Used directly in `Manual` mode, or as a
    /// ceiling for auto-methods.
    #[schemars(range(min = 0, max = 65535))]
    pub max_threshold: f32,
    /// Unit used for the threshold value.
    ///
    /// bit: 0 - 255/65535
    /// %: 0 - 100.0
    /// rel: 0 - 1.0
    pub unit: PixelUnits,
    /// The classification ID assigned to pixels falling within this threshold range.
    pub segmentation_class: SegmentationClass,
    /// Defines which image should be taken for calculating the threhold value.
    ///
    /// This is the source which is used to calculate the threshold value.
    /// The value itself is applied to the actual image the pipeline stands.
    #[serde(default = "_serde_default_thresholdentry_value_source")]
    pub value_source: SegmentationThresholdThresholdValueSourceSettings,
}

impl Default for ThresholdEntrySettings {
    fn default() -> Self {
        Self {
            method: SegmentationThresholdThresholdMethodSettings::Manual,
            min_threshold: 0.0f32,
            max_threshold: 65535.0f32,
            unit: PixelUnits::Bit,
            segmentation_class: SegmentationClass::default(),
            value_source: SegmentationThresholdThresholdValueSourceSettings::ActualImage,
        }
    }
}

fn _serde_default_unet_piece_size() -> AiSegmentationPieceSizePieceSizeSettings {
    AiSegmentationPieceSizePieceSizeSettings::Auto
}
fn _serde_default_unet_normalization() -> AiSegmentationInputNormalizationInputNormalizationSettings
{
    AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
}
/// Semantic segmentation with a pretrained U-Net (torch-em `UNet2d`, the
/// architecture of bioimage.io's U-Nets), from an EVAnalyzer model file
/// (`.safetensors`, converted once from the original - `crates/nn`).
///
/// The model gives one or more channels per pixel: with one, its
/// foreground probability; with more, `output_mode` and `foreground_channel`
/// decide how the foreground probability is taken. The model file says
/// whether the image is normalized first (zero mean, unit variance). Runs on
/// a GPU when there is one (convolutions in half precision there), else on
/// the CPU.
///
/// Any tile size works: the tile is mirror-padded to the network's multiple
/// (16 for depth 4) plus a 16 px border (context for the pixels at the tile
/// edge, the "halo" bioimage.io models declare), and the prediction is
/// cropped back to the tile.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct UNetSettings {
    /// The U-Net model file (EVAnalyzer's `.safetensors`).
    pub model_path: PathBuf,
    /// The class assigned to pixels whose predicted probability reaches
    /// `probability_threshold`. All other pixels are assigned `SegmentationClass::BACKGROUND`.
    pub segmentation_class: SegmentationClass,
    /// Probability above which a pixel is classified as foreground.
    #[schemars(range(min = 0, max = 1))]
    pub probability_threshold: f32,
    /// How to interpret the model output when it has more than one channel.
    /// Ignored for single-channel outputs.
    pub output_mode: AiSegmentationUnetUNetOutputModeSettings,
    /// Index of the channel holding the foreground probability, used only
    /// when the model output has more than one channel. Out-of-range values
    /// are clamped to the last available channel.
    ///
    /// * For `SoftmaxClasses`, this is typically the last channel (e.g. `1`
    /// for a 2-class background/foreground head).
    /// * For `IndependentChannels`, this is whichever channel the model
    /// dedicates to the foreground mask — commonly `0` for boundary-aware
    /// models, which conventionally output mask before boundary.
    #[schemars(range(min = 0, max = 16))]
    pub foreground_channel: i32,
    /// Index of an optional **boundary** channel for boundary-aware models
    /// (e.g. bioimage.io's `affable-shark` / NucleiSegmentationBoundaryModel,
    /// which outputs mask in channel 0 and boundary in channel 1). Set to `-1`
    /// to disable.
    ///
    /// When enabled, a pixel is classified as foreground only where the
    /// foreground probability reaches `probability_threshold` **and** the
    /// boundary probability stays below `boundary_threshold`. This carves the
    /// predicted boundaries out as thin gaps, so a following `ConnectedComponents`
    /// separates touching objects directly — which is the whole point of a
    /// boundary model and the only way to split nuclei a plain mask merges.
    #[schemars(range(min = -1, max = 16))]
    pub boundary_channel: i32,
    /// Boundary probability at or above which a pixel is treated as an object
    /// boundary and excluded from the foreground. Only used when
    /// `boundary_channel` is enabled (>= 0). Lower values cut wider gaps
    /// (separate more aggressively); higher values cut thinner gaps.
    #[schemars(range(min = 0, max = 1))]
    pub boundary_threshold: f32,
    /// How large the pieces are that a large tile runs through the network
    /// in: smaller ones take less RAM, larger ones are faster.
    #[serde(default = "_serde_default_unet_piece_size")]
    pub piece_size: AiSegmentationPieceSizePieceSizeSettings,
    /// How the image is scaled before the model sees it: by default as the
    /// model file says (e.g. zero mean, unit variance over the tile).
    #[serde(default = "_serde_default_unet_normalization")]
    pub normalization: AiSegmentationInputNormalizationInputNormalizationSettings,
}

impl Default for UNetSettings {
    fn default() -> Self {
        Self {
            model_path: PathBuf::default(),
            segmentation_class: SegmentationClass(1),
            probability_threshold: 0.5f32,
            output_mode: AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses,
            foreground_channel: 1i32,
            boundary_channel: -1i32,
            boundary_threshold: 0.5f32,
            piece_size: AiSegmentationPieceSizePieceSizeSettings::Auto,
            normalization: AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault,
        }
    }
}

// ============ INSTANCESEGMENTATION ============

fn _serde_default_connectedcomponents_min_size() -> i32 {
    0i32
}
/// Identifies and labels discrete objects within a binary or multi-class image.
///
/// [Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedComponentsSettings {
    /// Minimum object size, in pixels, an object must have to be kept.
    ///
    /// After labeling, connected components with a pixel count below this
    /// threshold are discarded (their pixels are reset to background) and
    /// the remaining object IDs are re-compacted to a contiguous range.
    /// Useful for suppressing noise/speckle artifacts before they reach
    /// downstream measurement or classification steps. A value of 0 (the
    /// default) disables filtering.
    #[schemars(range(min = 1))]
    #[schemars(description = "unit: px²")]
    #[serde(default = "_serde_default_connectedcomponents_min_size")]
    pub min_size: i32,
}

/// Fills enclosed background holes in the segmentation map.
///
/// [Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]
///
/// Same behaviour as ImageJ's `Process > Binary > Fill Holes`: a
/// 4-connected flood fill of the background from the image border;
/// every background pixel it doesn't reach is a hole and is turned into
/// foreground.
///
/// Which pixels count as a "hole" is decided the same way ImageJ does it:
/// every non-background pixel is "foreground" regardless of its actual
/// label/class value, so a background pocket enclosed by *any* mix of labels
/// is still a hole. Unlike ImageJ, each hole is then attributed back to the
/// class that actually encloses it - every enclosed background region is
/// grouped into a connected component, and that component is filled with
/// whichever label is most common among its immediately bordering pixels
/// (falling back to `FILL_VALUE` only in the degenerate case of a hole with
/// no foreground neighbor at all). This keeps multi-class segmentation maps
/// correct: a hole inside a class-2 object is filled with 2, not merged with
/// a fixed value that happens to collide with an unrelated class elsewhere
/// in the image.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct FillHolesSettings {}

fn _serde_default_watershed_seed_source() -> SegmentationWatershedSeedSourceSettings {
    SegmentationWatershedSeedSourceSettings::DistanceMap
}
/// A morphological segmentation algorithm that splits touching objects using distance topography.
///
/// [Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]
///
/// This is a faithful port of ImageJ's `Process > Binary > Watershed`
/// (`MaximumFinder` applied to the Euclidean distance map). Touching objects that
/// `ConnectedComponents` merged into a single blob are split at their "necks":
/// the distance map's local maxima are the seeds, maxima protruding less than
/// `maximum_finder_tolerance` above the ridge connecting them to a higher maximum
/// are merged, and a constrained flood draws 1-pixel watershed lines between the
/// surviving basins. The split blob is then re-labeled into separate instances.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct WatershedSettings {
    /// Prominence tolerance for the maximum finder, in pixels of distance -
    /// **or**, when `seed_source == Intensity`, the maxima-suppression
    /// radius in pixels, derived from the typical object diameter (the
    /// disk-shaped local-maximum search footprint is `max(1, this - 0.5)`).
    /// Same field, two meanings depending on which surface seeds come from -
    /// both are fundamentally a spatial scale over the *seed-finding*
    /// surface, only the surface itself changes.
    ///
    /// For `DistanceMap`: a local maximum of the distance map is treated as
    /// a separate object only if it protrudes more than this value above
    /// the ridge connecting it to a higher maximum. This is ImageJ's
    /// "prominence"/"noise tolerance" parameter.
    ///
    /// * **Low values**: more sensitive; may over-segment ragged objects.
    /// * **High values**: more robust; may fail to split genuinely touching objects.
    ///
    /// ImageJ's default of `0.5` works well for most distance maps; raise it if a
    /// single object is being split into several pieces.
    #[schemars(range(min = 0.1, max = 20))]
    pub maximum_finder_tolerance: f32,
    /// Standard deviation (px) of an optional Gaussian blur applied *before*
    /// seed-finding, to the surface `seed_source` seeds from - the distance
    /// map for `DistanceMap`, or the grayscale intensity image for
    /// `Intensity` (smoothing the intensity image keeps noise from creating
    /// spurious brightness peaks, each of which would become its own seed).
    /// `0` disables it. The watershed *flood*
    /// always runs on the (unsmoothed-by-this-field) distance map either way.
    ///
    /// ImageJ's `trueEdmHeight` correction already handles ordinary ragged mask
    /// boundaries, so this is rarely needed for `DistanceMap`; for extremely
    /// noisy AI masks a value of `1.0`–`2.0` can further suppress spurious maxima.
    #[schemars(range(min = 0, max = 10))]
    pub smoothing_sigma: f32,
    /// Minimum object size, in pixels. After segmentation, any object smaller than
    /// this is removed (its pixels become background). `0` disables the filter.
    ///
    /// Use it to drop tiny fragments left by very ragged masks.
    #[schemars(range(min = 0, max = 100000))]
    pub min_object_size: i32,
    /// What surface local maxima are seeded from. The watershed *flood*
    /// itself is unaffected either way - it always runs on the distance
    /// map (the "Shape" watershed: boundaries follow the objects' geometry
    /// even when the seeds come from brightness).
    ///
    /// `DistanceMap` (default) emulates ImageJ's watershed implementation:
    /// seeds and flood both come from the distance map. `Intensity` instead
    /// finds seeds as local maxima of the (optionally smoothed) grayscale
    /// image, restricted to each object's own footprint ("Intensity"
    /// unclumping) - the fix for diffusely-connected regions whose *shape*
    /// has no separate peaks but whose *brightness* clearly does.
    #[serde(default = "_serde_default_watershed_seed_source")]
    pub seed_source: SegmentationWatershedSeedSourceSettings,
}

impl Default for WatershedSettings {
    fn default() -> Self {
        Self {
            maximum_finder_tolerance: 0.5f32,
            smoothing_sigma: 0.0f32,
            min_object_size: 0i32,
            seed_source: SegmentationWatershedSeedSourceSettings::DistanceMap,
        }
    }
}

// ============ EXTRACT ============

fn _serde_default_extractobjects_max_objects_before_fail() -> i32 {
    100000i32
}
fn _serde_default_extractobjects_class_mapping() -> Vec<ExtractClassMappingSettings> {
    vec![]
}
/// Represents a bounded object extracted from a labeled image.
/// A command to extract spatial statistics and bounding boxes from labeled objects.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ExtractObjectsSettings {
    /// Maximum allowed ROIs to extract.
    ///
    /// If this limit is exceeded the pipeline fails.
    /// This is a protection against memory overload.
    #[schemars(range(min = 100000, max = 100000))]
    #[serde(default = "_serde_default_extractobjects_max_objects_before_fail")]
    pub max_objects_before_fail: i32,
    /// Which object class the objects of a segmentation class get.
    ///
    /// Without an entry, a segmentation class's objects get the project class
    /// with the same number - what the Threshold's class choice means. Inside
    /// a module, map to one of the module's own classes to keep the
    /// objects internal to the module.
    #[serde(default = "_serde_default_extractobjects_class_mapping")]
    pub class_mapping: Vec<ExtractClassMappingSettings>,
}

impl Default for ExtractObjectsSettings {
    fn default() -> Self {
        Self {
            max_objects_before_fail: 100000i32,
            class_mapping: vec![],
        }
    }
}

/// Fills the holes inside every object, one object at a time.
///
/// [AI Cellpose / StarDist Segmentation | Watershed | Connected Components] -> [Fill Object Holes] -> [Extract Objects]
///
/// Works on the objects (instance map), so it has to come after a step that
/// creates objects and before Extract Objects. A pixel becomes part of an
/// object when it is enclosed by that object alone; a gap enclosed by several
/// touching objects together is left as it is. An object lying completely
/// inside another object's hole becomes part of the enclosing object. Filled
/// pixels get the class of the object they now belong to.
///
/// Use Fill Holes instead to fill holes in the segmentation map before the
/// objects are created (e.g. right after a Threshold).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct FillObjectHolesSettings {}

// ============ OBJECT ============

fn _serde_default_aiobjectclassifier_min_certainty() -> f32 {
    0.0f32
}
/// Classifies objects with a model trained in the AI training dialog (an
/// `.evamodel` file).
///
/// Every object found so far that matches the input classes is scored on
/// its own, with the same features as in training - for the ring features
/// the ring around the object is measured here, as in training. The predicted class is
/// mapped to one of this project's classes and applied as set under
/// **Match handling** - the same input selection as **Classify Objects**,
/// but the class comes from the model's prediction instead of a fixed rule.
///
/// A predicted class without a mapping leaves the object untouched (like
/// unmapped classes of the pixel classifier stay background): map only the
/// classes you care about.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct AiObjectClassifierSettings {
    /// Path to a trained object classifier model, saved from the AI training dialog.
    pub model_path: PathBuf,
    /// Maps the model's predicted classes to this project's object classes.
    pub segmentation_mapping: Vec<ClassificationMappingSettings>,
    /// Apply only to objects with this given segmentation class
    ///
    /// The segmentation class value is assigned to each pixel in the image
    /// after a Threshold, Pixel classifier or AI classifier.
    /// Leave empty to select the objects by their input classes only.
    /// With input classes too, an object must match both. Alone it also
    /// selects objects without a class left - the way to bring objects an
    /// earlier step removed back.
    pub origin_segmentation: Vec<SegmentationClass>,
    /// Restrict classification to objects that already carry one of these classes
    ///
    /// Only ROIs that have been assigned at least one of the listed classes by a prior
    /// pipeline step will be evaluated by the model.
    /// Leave empty to select the objects by their segmentation class only.
    /// With neither input classes nor a segmentation class the step does nothing.
    pub input_classes: Vec<ObjectClass>,
    /// What to do with object class labels after prediction
    ///
    /// - **AddOutputClassIfMatch** - append the mapped class alongside the object's existing classes.
    /// - **ReclassifyIfMatch** - clear every class the object carries and assign only the mapped class.
    pub match_handling: ObjectAiObjectClassifierAiClassifyMatchHandlingSettings,
    /// Objects the model is less sure about than this are left as they are (0 = off).
    /// The certainty is the share of trees (random forest) or neighbours (KNN) voting for the class, or the probability of the class (MLP).
    #[schemars(range(min = 0, max = 1))]
    #[serde(default = "_serde_default_aiobjectclassifier_min_certainty")]
    pub min_certainty: f32,
}

impl Default for AiObjectClassifierSettings {
    fn default() -> Self {
        Self {
            model_path: PathBuf::default(),
            segmentation_mapping: vec![],
            origin_segmentation: vec![],
            input_classes: vec![],
            match_handling:
                ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch,
            min_certainty: 0.0f32,
        }
    }
}

/// Maps one class the model was trained to predict to a class ID meaningful
/// in this project. Model class IDs are a snapshot taken at training time
/// (see `evanalyzer_cfg::ObjectClassLabel`'s doc comment) and aren't
/// guaranteed to line up with this project's own `ObjectClass` IDs - this is
/// the bridge between the two.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationMappingSettings {
    /// Object class predicted by the classifier model.
    pub object_class: ModelClass,
    /// The project's own object class objects predicted as `object_class`
    /// are assigned.
    pub output_class: ObjectClass,
}

fn _serde_default_classifyobjects_intensity_filters() -> Vec<IntensityFilterSettings> {
    vec![]
}
/// Classifies ROIs based on morphological and intensity features.
///
/// This command applies rule-based classification logic to assign object classes
/// to extracted ROIs. Classification is performed using configurable criteria
/// including area, shape descriptors, and intensity statistics.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ClassifyObjectsSettings {
    /// Apply only to objects with this given segmentation class
    ///
    /// The segmentation class value is assigned to each pixel in the image
    /// after a Threshold, Pixel classifier or AI classifier.
    /// Leave empty to select the objects by their input classes only.
    /// With input classes too, an object must match both. Alone it also
    /// selects objects without a class left - the way to bring objects an
    /// earlier step removed back.
    pub origin_segmentation: Vec<SegmentationClass>,
    /// Restrict classification to objects that already carry one of these classes
    ///
    /// Only ROIs that have been assigned at least one of the listed classes by a prior
    /// pipeline step will be evaluated against the morphological and intensity criteria below.
    /// Leave empty to select the objects by their segmentation class only.
    /// With neither input classes nor a segmentation class the step does nothing.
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
    pub match_handling: ObjectClassifyObjectsClassifyMatchHandlingSettings,
    /// Class label assigned to (or removed from) objects by the chosen operation
    ///
    /// Used as the target class for `AddOutputClass*` and `RemoveOutputClass*` operations.
    /// Has no effect when the selected operation only manipulates input classes or clears all classes.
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
    pub overlapping_with: ObjectClass,
    /// Minimum intersection size with an `overlapping_with` object, in `size_unit`
    ///
    /// An area in 2D (px² or nm²), a volume in 3D (px³ or nm³).
    /// Has no effect while `overlapping_with` is Unset.
    #[schemars(range(min = 0, max = 2147483600))]
    pub min_intersection_size: f32,
    /// Unit to use for object extraction
    pub size_unit: SizeUnits,
    /// Minimum size
    ///
    /// Minimum size of the object in the selected unit: its area in 2D
    /// (px² or nm²), its volume in 3D (px³ or nm³).
    #[schemars(range(min = 0, max = 2147483600))]
    pub min_size: f32,
    /// Maximum size
    ///
    /// Maximum size of the object in the selected unit: its area in 2D
    /// (px² or nm²), its volume in 3D (px³ or nm³).
    #[schemars(range(min = 0, max = 2147483600))]
    pub max_size: f32,
    /// Circularity range: 0 = elongated, 1 = perfect circle
    ///
    /// Circularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.
    /// A circle is the mathematically perfect shape for maximizing area while minimizing perimeter.
    /// It is calculated with `4*Pi*AreaSize / Perimeter^2`
    #[schemars(range(min = 0, max = 1))]
    pub min_circularity: f32,
    /// Circularity range: 0 = elongated, 1 = perfect circle
    ///
    /// Circularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.
    /// A circle is the mathematically perfect shape for maximizing area while minimizing perimeter.
    /// It is calculated with `4*Pi*AreaSize / Perimeter^2`
    #[schemars(range(min = 0, max = 1))]
    pub max_circularity: f32,
    /// Minimum Solidity/Compactness: 0 = hollow, 1 = perfect convex
    ///
    /// Solidity is a structural metric used in shape analysis to measure how "solid" or compact an object is.
    /// It compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,
    /// often visualized as a rubber band stretched around the shape).
    ///
    /// Solidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.
    /// Solidity < 1.0: The object has irregular boundaries, deep "bays," protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.
    #[schemars(range(min = 0, max = 1))]
    pub min_solidity: f32,
    /// Maximum Solidity/Compactness: 0 = hollow, 1 = perfect convex
    ///
    /// Solidity is a structural metric used in shape analysis to measure how "solid" or compact an object is.
    /// It compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,
    /// often visualized as a rubber band stretched around the shape).
    ///
    /// Solidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.
    /// Solidity < 1.0: The object has irregular boundaries, deep "bays," protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.
    #[schemars(range(min = 0, max = 1))]
    pub max_solidity: f32,
    /// Minimum proportional relationship between an object's width and its height
    ///
    /// This value is calculated by the object bounding box with and height and is defined with `a = with/height`.
    /// The value is without unit in the range of 0 to MAX_F32
    #[schemars(range(min = 0, max = 2147483600))]
    pub min_aspect_ratio: f32,
    /// Maximum proportional relationship between an object's width and its height
    ///
    /// This value is calculated by the object bounding box with and height and is defined with `a = with/height`.
    /// The value is without unit in the range of 0 to MAX_F32
    #[schemars(range(min = 0, max = 2147483600))]
    pub max_aspect_ratio: f32,
    /// Eccentricity: 0 = perfect circle, 1 = line
    ///
    /// Eccentricity is a metric that measures how much a shape deviates from being a perfect circle.
    /// It imagines the shape as an ellipse and measures how far apart its focal points are.
    /// It is calculated with `sqrt(1-(b/a)^2)`
    #[schemars(range(min = 0, max = 1))]
    pub min_eccentricity: f32,
    /// Eccentricity: 0 = perfect circle, 1 = line
    ///
    /// Eccentricity is a metric that measures how much a shape deviates from being a perfect circle.
    /// It imagines the shape as an ellipse and measures how far apart its focal points are.
    /// It is calculated with `sqrt(1-(b/a)^2)`
    #[schemars(range(min = 0, max = 1))]
    pub max_eccentricity: f32,
    /// Feret diameter threshold
    ///
    /// The absolute shortest parallel distance across the object.
    /// This represents the minimum sieve size a particle could pass through.
    ///
    /// In image processing and particle size analysis, the Feret diameter (often called the caliper diameter) is a metric used to measure the size of an irregular object.
    /// It mimics the action of a slide caliper, measuring the distance between two parallel tangential lines bounding the object at a specific angle.
    /// When analyzing objects or particles, applying Feret diameter thresholds allows you to filter out noise, classify objects by shape, or isolate specific structures based on their directional length rather than their total area.
    #[schemars(range(min = 0, max = 2147483600))]
    pub min_feret: f32,
    /// Maximum feret diameter threshold in selected unit (px or nm)
    ///
    /// The absolute longest distance across the object at any angle.
    /// Used to measure elongation or the maximum length of a particle.
    ///
    /// In image processing and particle size analysis, the Feret diameter (often called the caliper diameter) is a metric used to measure the size of an irregular object.
    /// It mimics the action of a slide caliper, measuring the distance between two parallel tangential lines bounding the object at a specific angle.
    /// When analyzing objects or particles, applying Feret diameter thresholds allows you to filter out noise, classify objects by shape, or isolate specific structures based on their directional length rather than their total area.
    #[schemars(range(min = 0, max = 2147483600))]
    pub max_feret: f32,
    /// Whether object can touch image edge
    pub allow_edge_touching: bool,
    /// Intensity criteria, e.g. "average in channel 1 brighter than 1200"
    ///
    /// All filters must match (logical AND), like every other criterion of
    /// this command. Combine an `Above` and a `Below` filter on the same
    /// channel and metric to select an intensity range. Empty: no intensity
    /// criterion.
    #[serde(default = "_serde_default_classifyobjects_intensity_filters")]
    pub intensity_filters: Vec<IntensityFilterSettings>,
}

impl Default for ClassifyObjectsSettings {
    fn default() -> Self {
        Self {
            origin_segmentation: vec![],
            input_classes: vec![],
            match_handling:
                ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfNotMatch,
            output_class: ObjectClass::Unset,
            overlapping_with: ObjectClass::Unset,
            min_intersection_size: 0.0f32,
            size_unit: SizeUnits::NanoMeter,
            min_size: 0.0f32,
            max_size: 2147483648.0f32,
            min_circularity: 0.0f32,
            max_circularity: 1.0f32,
            min_solidity: 0.0f32,
            max_solidity: 1.0f32,
            min_aspect_ratio: 0.0f32,
            max_aspect_ratio: 2147483648.0f32,
            min_eccentricity: 0.0f32,
            max_eccentricity: 1.0f32,
            min_feret: 0.0f32,
            max_feret: 2147483648.0f32,
            allow_edge_touching: true,
            intensity_filters: vec![],
        }
    }
}

fn _serde_default_colocalizeobjects_classes_to_coloc() -> Vec<ObjectClass> {
    vec![]
}
fn _serde_default_colocalizeobjects_all_combinations() -> bool {
    bool::default()
}
fn _serde_default_colocalizeobjects_exclude_classes() -> Vec<ObjectClass> {
    vec![]
}
fn _serde_default_colocalizeobjects_mark_objects_of() -> ObjectClass {
    ObjectClass::default()
}
fn _serde_default_colocalizeobjects_mark_as() -> ObjectClass {
    ObjectClass::default()
}
/// Calculates spatial colocalization and intersections between specified object classes.
///
/// This command scans the object cache, groups objects by their designated classes,
/// and performs spatial overlap analysis. It records colocalization relationships
/// between intersecting entities and can optionally generate new child ROIs representing
/// the precise intersection regions.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ColocalizeObjectsSettings {
    /// The classes whose objects must overlap (e.g. the ch1 and the ch2
    /// spots): each object overlapping an object of every other class
    /// records them as its partners - listed and counted in the results.
    ///
    /// Each overlap counts on its own: with A, B and C, an A object
    /// colocalizes when it overlaps a B object and a C object - also when
    /// the B and the C object lie in different parts of it and don't touch
    /// each other. It doesn't mean all three share an area; that is the
    /// overlap region ("Overlap regions as").
    #[serde(default = "_serde_default_colocalizeobjects_classes_to_coloc")]
    pub classes_to_coloc: Vec<ObjectClass>,
    /// Record every pair that overlaps, also of objects that don't overlap
    /// an object of each class: one step with A, B and C shows A∩B, A∩C,
    /// B∩C and A∩B∩C in the results' partner columns. Off: only the objects
    /// overlapping every other class record partners. "As" and the overlap
    /// regions always need every class.
    #[serde(default = "_serde_default_colocalizeobjects_all_combinations")]
    pub all_combinations: bool,
    /// Classes an object must NOT overlap to be considered colocalized.
    ///
    /// Exclude_classes is a blocklist — "even if an object matches everything else, throw it out if it also touches one of these classes."
    /// Concretely: you're looking for objects that overlap every class in classes_to_coloc (say Class 1 and Class 2).
    /// Without exclude_classes, any object satisfying that gets recorded as colocalized.
    /// With exclude_classes: an object that overlaps 1 and 2 but also touches Class 3 gets dropped entirely - no colocalization recorded for it at all, even though it passed the 1-and-2 check.
    /// So it's a "match A and B, but not C" filter
    ///
    /// Example: "cells colocalizing with both a nucleus stain and a membrane stain, but exclude any that also overlap a dead-cell marker."
    #[serde(default = "_serde_default_colocalizeobjects_exclude_classes")]
    pub exclude_classes: Vec<ObjectClass>,
    /// Minimum overlap to count objects as coloc - an area in 2D, a volume in 3D
    pub min_coloc_size: f32,
    /// Size unit for the minimum coloc size
    pub size_unit: SizeUnitsRel,
    /// Which overlapping objects count as partners.
    pub multiplicity: ObjectColocObjectsColocMultiplicitySettings,
    /// Class of the overlapping area if needed
    ///
    /// If defined the overlapping coloc area is added as new object and labeled with this class.
    /// It is the area all the objects share (A∩B∩C with three classes) - only
    /// made where they really do: an A object overlapping a B and a C object
    /// that don't touch each other is colocalized, but gets no overlap
    /// region.
    pub class_for_overlapping_areas: ObjectClass,
    /// Optional: the objects of this class that colocalize also get the
    /// class below (e.g. the ch1 spots overlapping a ch2 spot). `Unset`:
    /// the colocalizing objects of every class.
    #[serde(default = "_serde_default_colocalizeobjects_mark_objects_of")]
    pub mark_objects_of: ObjectClass,
    /// Optional: the class the colocalizing objects get (e.g. "ch1 with
    /// ch2") - to count them per image or relate them to cells. `Unset`:
    /// only the partners are recorded.
    ///
    /// Marked: the object overlaps an object of every other class, each on
    /// its own - not "all of them share an area" (see "Colocalize").
    #[serde(default = "_serde_default_colocalizeobjects_mark_as")]
    pub mark_as: ObjectClass,
    /// Optional additional label filters.
    ///
    /// Only classes which matches all of these filters are used for coloc calculation
    pub filter_classes: Vec<ObjectClass>,
}

impl Default for ColocalizeObjectsSettings {
    fn default() -> Self {
        Self {
            classes_to_coloc: vec![],
            all_combinations: bool::default(),
            exclude_classes: vec![],
            min_coloc_size: 0.0f32,
            size_unit: SizeUnitsRel::Pixels,
            multiplicity: ObjectColocObjectsColocMultiplicitySettings::ManyToMany,
            class_for_overlapping_areas: ObjectClass::default(),
            mark_objects_of: ObjectClass::default(),
            mark_as: ObjectClass::default(),
            filter_classes: vec![],
        }
    }
}

/// The object class the objects of one segmentation class get.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtractClassMappingSettings {
    /// The segmentation class, as set by Threshold, Pixel classifier, ...
    pub segmentation_class: SegmentationClass,
    /// The object class its objects get: a project class, or inside a
    /// module one of the module's own classes.
    pub object_class: ObjectClass,
}

/// Grows a region from each seed object through an image, like a magic
/// wand: e.g. a spot's outline from its maximum, or a nucleus from a point
/// inside it.
///
/// [Find Maxima] -> [Extract Objects] -> [Grow Regions]
///
/// Every seed gets its own stop level (relative to its own peak and
/// background, so dim and bright objects keep the same shape); touching
/// regions are split on the darkest line between them, may overlap, or are
/// merged. Each region keeps its seed's pixels; Relate Objects links it to
/// its seed. Seeds 1024 px across or more (a tissue-sized object) don't
/// grow: their region is the seed.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct GrowRegionsSettings {
    /// Objects carrying this class are the seeds (e.g. the maxima of Find
    /// Maxima after Extract Objects, or nuclei): each grows into one region.
    pub seeds: ObjectClass,
    /// The image the regions grow through: the pipeline's image at this
    /// step (e.g. after a background subtraction), an image channel (the raw
    /// spot or nucleus stain) or a memory slot.
    pub growth_channel: ObjectGrowRegionsGrowChannelSettings,
    /// Smooths the growth channel before growing (noisy images): the
    /// growth order, stop level, background and noise then come from the
    /// smoothed pixels. The regions' intensities are still measured on the
    /// raw channel.
    pub smoothing: ObjectGrowRegionsSmoothingSettings,
    /// Bright: objects brighter than their background (fluorescence).
    /// Dark: objects darker than their background (brightfield, stains) -
    /// everything below then counts the other way round.
    pub objects_are: ObjectGrowRegionsPolaritySettings,
    /// Which neighbouring pixel joins a region next.
    ///
    /// Intensity: the brightest - a region spreads downhill from its peak.
    /// For objects with a bright centre that fades out (spots, blobs).
    /// Similarity: the one closest to the seed's value (the median of the
    /// seed's pixels) - a region covers what looks like its seed. For evenly
    /// bright objects (nuclei, organelles); larger seeds give a steadier
    /// value than a single pixel.
    pub order: ObjectGrowRegionsGrowthOrderSettings,
    /// Which pixels may join a region (the seed's own pixels always
    /// belong to it).
    ///
    /// Relative, Noise: the background is the median of the pixels just
    /// beyond `max_distance` around the seed (2 px wide ring), the noise
    /// their median absolute deviation × 1.4826.
    pub stop: ObjectGrowRegionsStopRuleSettings,
    /// How far a region reaches at most from its seed (from the nearest
    /// seed pixel). Also where the background is measured: a little more
    /// than the largest object's radius.
    #[schemars(range(min = 1, max = 1000))]
    pub max_distance: f32,
    /// Unit of `max_distance`.
    pub distance_unit: SizeUnits,
    /// What happens where regions of different seeds meet.
    pub when_regions_meet: ObjectGrowRegionsMeetingSettings,
    /// Regions only grow into pixels of objects carrying this class (e.g.
    /// the thresholded cells). `Unset`: everywhere.
    pub mask: ObjectClass,
    /// The class the grown regions get.
    pub output_class: ObjectClass,
    /// Discard regions that touch the image border.
    pub exclude_at_edges: bool,
}

impl Default for GrowRegionsSettings {
    fn default() -> Self {
        Self {
            seeds: ObjectClass::default(),
            growth_channel: ObjectGrowRegionsGrowChannelSettings::PipelineStep,
            smoothing: ObjectGrowRegionsSmoothingSettings::default(),
            objects_are: ObjectGrowRegionsPolaritySettings::Bright,
            order: ObjectGrowRegionsGrowthOrderSettings::Intensity,
            stop: ObjectGrowRegionsStopRuleSettings::default(),
            max_distance: 10.0f32,
            distance_unit: SizeUnits::Pixels,
            when_regions_meet: ObjectGrowRegionsMeetingSettings::default(),
            mask: ObjectClass::default(),
            output_class: ObjectClass::default(),
            exclude_at_edges: bool::default(),
        }
    }
}

/// One intensity criterion of [`ClassifyObjects`], e.g. "average intensity
/// in channel 1 brighter than 1200".
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct IntensityFilterSettings {
    /// Image channel whose intensity is compared (0-based)
    ///
    /// An object without a measurement for this channel (the image has no
    /// such channel) never matches.
    #[schemars(range(min = 0, max = 10))]
    pub channel: ImageChannelIdx,
    /// Intensity statistic of the object to compare
    pub metric: ObjectClassifyObjectsIntensityMetricSettings,
    /// Whether the object must be brighter or darker than the threshold
    pub comparison: ObjectClassifyObjectsIntensityComparisonSettings,
    /// Intensity threshold, in `unit`
    ///
    /// For `Sum` this is the summed intensity of all object pixels, so it
    /// scales with the object's area.
    #[schemars(range(min = 0, max = 2147483600))]
    pub threshold: f32,
    /// Unit of `threshold`
    ///
    /// bit: gray value, 0 - 255/65535 (as in ImageJ/Fiji)
    /// %: 0 - 100.0
    /// rel: 0 - 1.0
    pub unit: PixelUnits,
}

impl Default for IntensityFilterSettings {
    fn default() -> Self {
        Self {
            channel: ImageChannelIdx(0),
            metric: ObjectClassifyObjectsIntensityMetricSettings::Avg,
            comparison: ObjectClassifyObjectsIntensityComparisonSettings::Above,
            threshold: 0.0f32,
            unit: PixelUnits::Bit,
        }
    }
}

fn _serde_default_loadannotatedobjects_use_on() -> ObjectLoadAnnotaedObjectsAnnotationUseSettings {
    ObjectLoadAnnotaedObjectsAnnotationUseSettings::OwnPlane
}
/// Loads the hand-annotated objects of the image into the pipeline.
///
/// Every loaded object gets a new object id, is marked as manually annotated
/// and has its intensities measured on every channel - from there on it is
/// handled like any segmented object.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LoadAnnotatedObjectsSettings {
    /// Only load annotations carrying at least one of these classes.
    ///
    /// Leave empty to load every annotated object of the image.
    pub input_classes: Vec<ObjectClass>,
    /// Class added to every loaded object, so later steps can select them.
    /// Set to `Unset` to add none.
    pub output_class: ObjectClass,
    /// Keep the classes the objects were given while annotating.
    ///
    /// Turn off to start from `output_class` alone.
    pub keep_annotated_classes: bool,
    /// On which planes an annotation is used: where it was drawn, or on
    /// every plane (and time point) - e.g. a region outlined once.
    #[serde(default = "_serde_default_loadannotatedobjects_use_on")]
    pub use_on: ObjectLoadAnnotaedObjectsAnnotationUseSettings,
}

impl Default for LoadAnnotatedObjectsSettings {
    fn default() -> Self {
        Self {
            input_classes: vec![],
            output_class: ObjectClass::default(),
            keep_annotated_classes: false,
            use_on: ObjectLoadAnnotaedObjectsAnnotationUseSettings::OwnPlane,
        }
    }
}

/// Computes a boolean set operation between two object classes, object pair by
/// object pair.
///
/// When more than one `other_class` object overlaps a given input object, all of them
/// are unioned into a single "B" before the operation is applied, so the result
/// doesn't depend on the order they'd otherwise be combined in.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ObjectMathSettings {
    /// Boolean set operation to apply
    pub operation: ObjectObjectMathObjectSetOperationSettings,
    /// ROIs carrying this class are the left-hand operand ("A").
    pub input_class: ObjectClass,
    /// ROIs carrying this class are the right-hand operand ("B").
    pub other_class: ObjectClass,
    /// Optional additional label filters applied to `other_class` objects.
    ///
    /// Only `other_class` objects that carry all listed classes are used.
    pub other_filter_classes: Vec<ObjectClass>,
    /// Size unit for `min_overlap_size`
    pub size_unit: SizeUnits,
    /// Minimum overlap before an `other_class` object is treated as a partner
    /// of an input object; objects overlapping less than this are ignored.
    /// An area in 2D, a volume in 3D.
    pub min_overlap_size: f32,
    /// If unset, the result replaces the input object in place.
    ///
    /// If set, a new object carrying this class is created for each input object instead,
    /// leaving the input object untouched.
    pub output_class: ObjectClass,
    /// When an input object has no qualifying overlapping partner: keep it unchanged in
    /// the output (true), or drop it entirely - no output for it at all - (false).
    ///
    /// Note this is a policy override, not the literal mathematical result: e.g. for
    /// `And`, the true result of "A and nothing" is empty, but `keep_unmatched = true`
    /// still leaves A untouched rather than emitting a zero-area object.
    ///
    /// An input object that has partners but whose result is empty is not "unmatched":
    /// the result is empty, so there is nothing to keep regardless of this setting - no
    /// output object is created, and in place the input object is removed. Unlike
    /// CellProfiler, which keeps zero-area objects to keep its label numbers one-to-one,
    /// none are kept here, as they would leak NaN/zero measurements into statistics.
    pub keep_unmatched: bool,
}

impl Default for ObjectMathSettings {
    fn default() -> Self {
        Self {
            operation: ObjectObjectMathObjectSetOperationSettings::default(),
            input_class: ObjectClass::default(),
            other_class: ObjectClass::default(),
            other_filter_classes: vec![],
            size_unit: SizeUnits::Pixels,
            min_overlap_size: 2.0f32,
            output_class: ObjectClass::Unset,
            keep_unmatched: true,
        }
    }
}

/// Grows a region around each seed object through a channel.
///
/// E.g. a cell around its nucleus through the cell stain: every pixel goes
/// to the seed it is reached from at the lowest cost, a step costing more
/// the more the stain's brightness changes - so neighbouring cells meet
/// where the stain is dim, not halfway between their nuclei. Each region
/// keeps its seed's pixels (Relate Objects links it to its seed).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PropagationSettings {
    /// Objects carrying this class are the seeds (e.g. nuclei): each grows
    /// into one region.
    pub seeds: ObjectClass,
    /// The channel the regions grow through (e.g. the cell or membrane
    /// stain).
    pub growth_channel: ImageChannelIdx,
    /// Regions only cover pixels of objects carrying this class (e.g. the
    /// thresholded cell stain). `Unset`: the whole image.
    pub mask: ObjectClass,
    /// How much plain distance counts against the change in brightness
    /// (λ): larger values split more by distance, `0` by brightness only.
    #[schemars(range(min = 0))]
    pub regularization: f32,
    /// The class the grown regions get.
    pub output_class: ObjectClass,
    /// Discard regions that touch the image border.
    pub exclude_at_edges: bool,
}

impl Default for PropagationSettings {
    fn default() -> Self {
        Self {
            seeds: ObjectClass::default(),
            growth_channel: ImageChannelIdx::default(),
            mask: ObjectClass::default(),
            regularization: 0.05f32,
            output_class: ObjectClass::default(),
            exclude_at_edges: bool::default(),
        }
    }
}

/// Links objects to the objects they belong to: each child (e.g. a spot)
/// gets at most one parent of each parent class (e.g. its cell).
///
/// The results then give per parent the number of its children and the
/// mean, median, ... of their measurements, and the parent's values next to
/// each child. A child already linked to a parent of one of these classes
/// is linked anew - or unlinked when no parent matches.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RelateObjectsSettings {
    /// The objects to link to a parent (e.g. spots).
    pub child_classes: Vec<ObjectClass>,
    /// The classes of the objects they belong to (e.g. Cell); a child gets
    /// at most one parent of each.
    pub parent_classes: Vec<ObjectClass>,
    /// How a child is matched to a parent.
    pub rule: ObjectRelateObjectsRelateRuleSettings,
    /// Remove the children that don't get a parent of every parent class
    /// (e.g. keep only the spots inside cells).
    pub remove_without_parent: bool,
}

impl Default for RelateObjectsSettings {
    fn default() -> Self {
        Self {
            child_classes: vec![],
            parent_classes: vec![],
            rule: ObjectRelateObjectsRelateRuleSettings::CentreInside,
            remove_without_parent: bool::default(),
        }
    }
}

/// Reduces each object to its 1-pixel-wide centre line (skeleton), for
/// filament analysis (neurites, vessels, fibres).
///
/// [Threshold] -> [Extract Objects] -> [Skeletonize Objects] -> [Relate Objects] -> [Measure Object Skeleton]
///
/// Each object of the input class gets one skeleton object; branch points
/// and end points can become 1-pixel objects of their own classes. Spurs
/// shorter than the minimum branch length are pruned. The input objects
/// stay as they are; link skeletons and points to them with Relate Objects.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SkeletonizeObjectsSettings {
    /// Objects carrying this class are skeletonized (e.g. the thresholded
    /// neurites).
    pub input_class: ObjectClass,
    /// The class the skeletons get (one per input object).
    pub skeleton_class: ObjectClass,
    /// The class the branch points get (one 1-pixel object each). Unset:
    /// none are created.
    pub branch_point_class: ObjectClass,
    /// The class the end points get (one 1-pixel object each). Unset: none
    /// are created.
    pub end_point_class: ObjectClass,
    /// Side branches shorter than this (from their end point to the branch
    /// point) are removed - the spurs a ragged outline leaves. 0: none are
    /// removed.
    #[schemars(range(min = 0, max = 100000))]
    pub min_branch_length: f32,
    /// Unit `min_branch_length` is expressed in.
    pub length_unit: SizeUnits,
}

impl Default for SkeletonizeObjectsSettings {
    fn default() -> Self {
        Self {
            input_class: ObjectClass::default(),
            skeleton_class: ObjectClass::default(),
            branch_point_class: ObjectClass::Unset,
            end_point_class: ObjectClass::Unset,
            min_branch_length: 5.0f32,
            length_unit: SizeUnits::Pixels,
        }
    }
}

/// Traces each neuron as a tree from its soma to its tips (the end points
/// of Skeletonize Objects) along the cheapest paths - bridging dim gaps and
/// giving each tip to the soma reaching it most cheaply - and splits it
/// into segments at its branch points.
///
/// [Skeletonize Objects (end points)] -> [Trace Filaments] -> [Measure Filament Tree]
///
/// Each segment is a 1-pixel-wide object of the output class, linked to the
/// next segment towards the soma (a root segment: none) and to its soma.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TraceFilamentsSettings {
    /// The somata: each the root of one tree.
    pub seeds: ObjectClass,
    /// The tips to reach (e.g. the end points of Skeletonize Objects).
    pub targets: ObjectClass,
    /// The class the segments get.
    pub output_class: ObjectClass,
    /// The channel the neurites are in (their stain).
    pub channel: ImageChannelIdx,
    /// Follow tube-shaped structures (vesselness of the channel at the
    /// fibre widths) - else the brightness alone, which also follows blobs
    /// and debris.
    pub follow_fibres: bool,
    /// The thinnest fibres to follow.
    #[schemars(range(min = 0.5, max = 1000))]
    pub min_width: f32,
    /// The widest fibres to follow.
    #[schemars(range(min = 0.5, max = 1000))]
    pub max_width: f32,
    /// How far from its soma a tip may be: the search window (soma box grown
    /// by this) - its RAM grows with its area (about 25 bytes per pixel,
    /// a window per thread).
    #[schemars(range(min = 1, max = 100000))]
    pub max_reach: f32,
    /// Side branches shorter than this are removed.
    #[schemars(range(min = 0, max = 100000))]
    pub min_branch_length: f32,
    /// Unit of the widths, the reach and the branch length.
    pub unit: SizeUnits,
}

impl Default for TraceFilamentsSettings {
    fn default() -> Self {
        Self {
            seeds: ObjectClass::default(),
            targets: ObjectClass::default(),
            output_class: ObjectClass::default(),
            channel: ImageChannelIdx::default(),
            follow_fibres: true,
            min_width: 2.0f32,
            max_width: 6.0f32,
            max_reach: 300.0f32,
            min_branch_length: 5.0f32,
            unit: SizeUnits::Pixels,
        }
    }
}

/// Transforms given ROIs and either replaces the old ones or creates new ones.
///
/// This command applies a geometric transform (scale, circle, fitted ellipse) to every object
/// carrying `input_class`. The transformed shape keeps the original object's bounding-box center.
/// If `output_class` is unset (or equal to `input_class`) the input object is replaced in place;
/// otherwise a new object carrying `output_class` is created alongside the untouched input object.
///
/// A transformed shape with no pixels left (e.g. `Shrink` by more than the object's own
/// size) is not an object: no new object is created, and in place the input object is removed.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TransformObjectsSettings {
    /// Geometric transform applied to each input object
    pub function: ObjectTransformObjectsTransformFunctionSettings,
    /// ROIs carrying this class are the input to the transform
    pub input_class: ObjectClass,
    /// If unset, the transformed shape replaces the input object in place.
    ///
    /// If set, a new object carrying this class is created for each transformed input object instead,
    /// leaving the input object untouched.
    pub output_class: ObjectClass,
}

impl Default for TransformObjectsSettings {
    fn default() -> Self {
        Self {
            function: ObjectTransformObjectsTransformFunctionSettings::default(),
            input_class: ObjectClass::default(),
            output_class: ObjectClass::Unset,
        }
    }
}

/// Computes a Voronoi tessellation from segmented seed objects.
///
/// Each seed center expands outward until it reaches another region, the optional mask
/// boundary, or the maximum radius. The resulting areas are stored as new ROIs labeled
/// with `output_class` and linked to their originating center object.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoronoiSettings {
    /// Object class whose instances act as Voronoi seed points.
    pub centers: ObjectClass,
    /// Additional label filters applied to center objects before tessellation.
    ///
    /// Only center objects that carry all listed classes pass the filter.
    /// Leave empty to include all objects of `centers`.
    pub center_filter_classes: Vec<ObjectClass>,
    /// Object class used to spatially constrain the Voronoi areas.
    ///
    /// Each computed Voronoi region is intersected with the union of all mask objects,
    /// discarding pixels that fall outside the mask. Set to `Unset` to expand
    /// to the full image boundary instead.
    pub mask: ObjectClass,
    /// Additional label filters applied to mask objects.
    ///
    /// Only mask objects that carry all listed classes pass the filter.
    /// Leave empty to include all objects of `mask`.
    pub mask_filter_classes: Vec<ObjectClass>,
    /// Object class assigned to the resulting Voronoi region ROIs.
    pub output_class: ObjectClass,
    /// Unit in which `max_radius` is expressed (e.g. pixels, nm, µm).
    pub unit: SizeUnits,
    /// Maximum expansion radius for a Voronoi region.
    ///
    /// Pixels farther than this distance from the nearest seed center are excluded
    /// from the region. Use `0` or a negative value to disable the limit.
    pub max_radius: f32,
    /// Discard Voronoi regions that touch the image border.
    pub exclude_areas_at_the_edges: bool,
    /// Discard Voronoi regions whose originating center object was filtered out or missing.
    pub exclude_areas_with_no_center: bool,
}

// ============ MEASURE ============

/// Leaves an image out of the results when its measurements say it's bad.
///
/// Each rule compares a measurement of an earlier step (e.g. Image
/// Quality's focus score) with a value. When the rules are met, the image
/// is analysed to the end but disabled in the results, with the reason - to
/// check it by hand and enable it again if it's fine. The rules are checked
/// on every plane; one plane meeting them excludes the whole image. A
/// measurement without a value (e.g. the slope of a flat image) doesn't
/// meet a rule.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExcludeImageSettings {
    /// Excluded when one rule is met, or only when all of them are.
    pub exclude_when: MeasureExcludeImageExcludeWhenSettings,
    /// The rules: a measurement below or above a value.
    pub rules: Vec<ExcludeRuleSettings>,
}

/// Per traced segment (Trace Filaments) its branch level, Strahler order,
/// path distance from the soma to its far end, length and straightness;
/// per neuron (on its soma) the total length, the primary neurites, branch
/// points and tips, the highest branch level and the longest path. Lengths
/// in pixels.
///
/// [Trace Filaments] -> [Measure Filament Tree]
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureFilamentTreeSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("tree_01/...").
    pub id: String,
    /// The segments measured (Trace Filaments' output class).
    pub segments: ObjectClass,
    /// The somata (Trace Filaments' seeds): the per-neuron values go on them.
    pub somata: ObjectClass,
}

/// Measures how much of the image the objects of a class cover.
///
/// The area in pixels and µm² (with a known pixel size) and the part of the
/// image (0..1). Where objects overlap, the area counts once.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureImageAreaOccupiedSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("area_occupied_01/...").
    pub id: String,
    /// The objects whose area is measured.
    pub object_class: ObjectClass,
}

/// Measures how two channels go together over the whole image -
/// colocalization of the whole image as one region.
///
/// Pearson (-1 to 1) uses every pixel. Manders M1 is the part of channel
/// A's intensity where channel B is bright too (M2 the other way round),
/// "bright" meaning above the threshold - a percentage of the channel's
/// maximum, or Costes' automatic threshold. The overlap coefficient, K1/K2
/// and RWC (Manders weighted by how similar the two pixels' ranks are) use
/// the same pixels.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureImageColocalizationSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("coloc_01/...").
    pub id: String,
    /// The first channel (A).
    pub channel_a: ImageChannelIdx,
    /// The second channel (B).
    pub channel_b: ImageChannelIdx,
    /// A pixel counts for Manders, the overlap and RWC when it is brighter
    /// than this percentage of its channel's maximum (in the image).
    #[schemars(range(min = 0, max = 100))]
    pub threshold_percent: f32,
    /// Manders with Costes' automatic thresholds, and how they are found.
    pub costes: MeasureColocalizationCostesMethodSettings,
}

impl Default for MeasureImageColocalizationSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            channel_a: ImageChannelIdx::default(),
            channel_b: ImageChannelIdx(1),
            threshold_percent: 15.0f32,
            costes: MeasureColocalizationCostesMethodSettings::Faster,
        }
    }
}

/// Measures the brightness of a channel across the whole image.
///
/// Total, mean, standard deviation, minimum, maximum, median, lower and
/// upper quartile and median absolute deviation - in gray values, like the
/// objects' intensities. It uses every pixel of the image, the background
/// too.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureImageIntensitySettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("intensity_01/...").
    pub id: String,
    /// The channel to measure.
    pub channel: ImageChannelIdx,
}

/// Measures how usable a channel of the image is: sharp, not noisy, not
/// overexposed.
///
/// Focus score (the variance over the mean - low: blurry), power log-log
/// slope (how fast fine detail fades - more negative: blurrier), the
/// percent of pixels at the image's maximum and minimum (high: saturated or
/// clipped) - all by their standard definitions - and the noise (σ in gray
/// values, Immerkær's estimate). Use them with "Exclude Image" to leave bad
/// images out of the results.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureImageQualitySettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("quality_01/...").
    pub id: String,
    /// The channel to measure.
    pub channel: ImageChannelIdx,
}

/// Measures the texture of a channel over the whole image - Haralick's
/// features of the gray-level co-occurrence matrix, per image.
///
/// The pixel pairs the scale apart in a direction say how the gray levels
/// go together: e.g. contrast is high where neighbours differ a lot, the
/// angular second moment where few pairs repeat over and over (smooth or
/// regular), entropy where the pairs are all different.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureImageTextureSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("texture_01/...").
    pub id: String,
    /// The channel measured.
    pub channel: ImageChannelIdx,
    /// How far apart the two pixels of a pair are, in pixels - about the
    /// size of the texture's grain.
    #[schemars(range(min = 1, max = 1000))]
    pub scale: u32,
    /// The gray levels the 8-bit values are rescaled to (2 to 256): fewer
    /// are faster and less noisy, more see finer differences.
    #[schemars(range(min = 2, max = 256))]
    pub gray_levels: u32,
    /// One value per feature (the mean of the directions) or one per
    /// direction.
    pub directions: MeasureTextureTextureDirectionsSettings,
}

impl Default for MeasureImageTextureSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            channel: ImageChannelIdx::default(),
            scale: 3u32,
            gray_levels: 256u32,
            directions: MeasureTextureTextureDirectionsSettings::Mean,
        }
    }
}

/// Measures how two channels go together in each object of a class -
/// colocalization of every object as its own region.
///
/// The values of Measure Image Colocalization (but the slope) of the
/// object's pixels: the threshold is a percentage of the object's maximum,
/// RWC ranks the values of all the objects, and Costes uses the whole
/// image's Costes thresholds.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectColocalizationSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("object_coloc_01/...").
    pub id: String,
    /// The objects measured.
    pub objects: ObjectClass,
    /// The first channel (A).
    pub channel_a: ImageChannelIdx,
    /// The second channel (B).
    pub channel_b: ImageChannelIdx,
    /// A pixel counts for Manders, the overlap and RWC when it is brighter
    /// than this percentage of its channel's maximum (in the object).
    #[schemars(range(min = 0, max = 100))]
    pub threshold_percent: f32,
    /// Manders with Costes' automatic thresholds (the whole image's), and
    /// how they are found.
    pub costes: MeasureColocalizationCostesMethodSettings,
}

impl Default for MeasureObjectColocalizationSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            channel_a: ImageChannelIdx::default(),
            channel_b: ImageChannelIdx(1),
            threshold_percent: 15.0f32,
            costes: MeasureColocalizationCostesMethodSettings::Faster,
        }
    }
}

/// Each child's distance to its parent of a class (linked by Relate
/// Objects): centre to centre, and from its centre to the parent's edge.
/// A child without a parent of the class has no value.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectDistanceToParentSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("parent_distance_01/...").
    pub id: String,
    /// The children measured (e.g. spots).
    pub children: ObjectClass,
    /// The class of their parent (as linked by Relate Objects, e.g. Cell).
    pub parent_class: ObjectClass,
}

/// For each object: its neighbours, how much of its outline touches them,
/// and its first and second closest object.
///
/// The closest objects are by the distance between the centres; each
/// distance names the object it is to. "Percent touching" is the part of
/// the object's outline pixels within the distance (+ ½ px) of a neighbour.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectNeighborsSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("neighbors_01/...").
    pub id: String,
    /// The objects measured.
    pub objects: ObjectClass,
    /// The objects that count as neighbours (unset: the measured objects
    /// themselves).
    pub neighbors: ObjectClass,
    /// Which objects count as neighbours.
    pub method: MeasureObjectNeighborsNeighborMethodSettings,
    /// With "Within a distance": how far, in pixels.
    #[schemars(range(min = 1, max = 1000))]
    pub distance: u32,
}

impl Default for MeasureObjectNeighborsSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            neighbors: ObjectClass::Unset,
            method: MeasureObjectNeighborsNeighborMethodSettings::ExpandUntilAdjacent,
            distance: 5u32,
        }
    }
}

/// For each object: its convex area and solidity (the convex area counts
/// the pixels whose centre lies in the convex hull, so a convex object has
/// a solidity of exactly 1; solidity = area / convex area),
/// its Euler number (1 - holes, 8-connected) and its radii (the distance of
/// its pixels to the nearest pixel outside it: maximum, mean, median).
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectShapeSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("shape_01/...").
    pub id: String,
    /// The objects measured.
    pub objects: ObjectClass,
}

/// Sholl analysis of skeletons: circles around a centre (the soma) at a
/// fixed step, the skeleton's crossings per circle (a profile - the curve
/// over the radius) and its summary: the most crossings, the critical and
/// the enclosing radius, the mean crossings and the Sholl regression
/// coefficient. Radii in pixels.
///
/// [Skeletonize Objects] -> [Relate Objects (skeletons to somata)] -> [Measure Object Sholl]
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectShollSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("sholl_01/...").
    pub id: String,
    /// The skeletons measured (the skeleton class of Skeletonize Objects).
    pub objects: ObjectClass,
    /// The class of the centres (e.g. the somata), linked to the skeletons
    /// as their parents by Relate Objects: the circles are around its
    /// centroid. Unset: around the skeleton's own centroid.
    pub centre_from: ObjectClass,
    /// The distance between two circles.
    #[schemars(range(min = 0.1, max = 100000))]
    pub ring_step: f32,
    /// The radius of the first circle. 0: one step.
    #[schemars(range(min = 0, max = 100000))]
    pub first_radius: f32,
    /// The radius of the last circle. 0: up to the farthest skeleton pixel.
    /// Set it to compare neurons at the same radii.
    #[schemars(range(min = 0, max = 100000))]
    pub last_radius: f32,
    /// Unit of the radii and the step.
    pub unit: SizeUnits,
}

impl Default for MeasureObjectShollSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            centre_from: ObjectClass::Unset,
            ring_step: 10.0f32,
            first_radius: 0.0f32,
            last_radius: 0.0f32,
            unit: SizeUnits::Pixels,
        }
    }
}

/// For each skeleton (Skeletonize Objects): its total length, the longest
/// path through it, its end points, branch points and segments (the lines
/// between them), their mean length and straightness (the straight
/// distance between a segment's ends / its length; loops don't count) and,
/// with "Diameter from", the mean diameter of the object it was made of
/// along it. Lengths in pixels.
///
/// [Skeletonize Objects] -> [Relate Objects] -> [Measure Object Skeleton]
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectSkeletonSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("skeleton_01/...").
    pub id: String,
    /// The skeletons measured (the skeleton class of Skeletonize Objects).
    pub objects: ObjectClass,
    /// The class of the objects the skeletons were made of (e.g. the
    /// neurites), linked to them as their parents by Relate Objects: the
    /// diameter is twice the distance from the skeleton to their outline.
    /// Unset: no diameter.
    pub diameter_from: ObjectClass,
}

impl Default for MeasureObjectSkeletonSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            diameter_from: ObjectClass::Unset,
        }
    }
}

/// Measures the texture of a channel in each object of a class - Haralick's
/// features of the gray-level co-occurrence matrix, per object.
///
/// The same values as Measure Image Texture, of the object's pixels only.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureObjectTextureSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("object_texture_01/...").
    pub id: String,
    /// The objects measured.
    pub objects: ObjectClass,
    /// The channel measured.
    pub channel: ImageChannelIdx,
    /// How far apart the two pixels of a pair are, in pixels - about the
    /// size of the texture's grain.
    #[schemars(range(min = 1, max = 1000))]
    pub scale: u32,
    /// The gray levels the 8-bit values are rescaled to (2 to 256): fewer
    /// are faster and less noisy, more see finer differences.
    #[schemars(range(min = 2, max = 256))]
    pub gray_levels: u32,
    /// One value per feature (the mean of the directions) or one per
    /// direction.
    pub directions: MeasureTextureTextureDirectionsSettings,
}

impl Default for MeasureObjectTextureSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            channel: ImageChannelIdx::default(),
            scale: 3u32,
            gray_levels: 256u32,
            directions: MeasureTextureTextureDirectionsSettings::Mean,
        }
    }
}

// ============ DATASET ============

/// How each track moved: path, displacement, the CASA speeds and ratios
/// (VCL, VSL, VAP, LIN, STR, WOB, ALH, BCF), turning angle and mean
/// squared displacement (α, D) - per track, in pixels and time points.
///
/// [Track LAP / Kalman / ...] -> [Measure Track Motion]
///
/// With a drift reference (objects that don't swim, e.g. immotile cells or
/// beads, tracked too) the drift of the image is taken away first: the
/// median step of the reference tracks from one time point to the next.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MeasureTrackMotionSettings {
    /// The step's ID, unique in the project - its values' keys start with
    /// it ("motion_01/...").
    pub id: String,
    /// The tracked objects measured (a tracking step must come before).
    pub objects: ObjectClass,
    /// Steps shorter than this are joined with the next ones before the
    /// turning angle is taken - jitter of the centre isn't turning. The
    /// path and speeds use every step.
    #[schemars(range(min = 0, max = 100000))]
    pub min_step: f32,
    /// Unit of the minimum step.
    pub unit: SizeUnits,
    /// The average path (for VAP, STR, WOB, ALH, BCF): each position is
    /// the mean of the positions this many time points before and after it.
    #[schemars(range(min = 0, max = 100))]
    pub average_over: usize,
    /// Objects that don't move by themselves (e.g. immotile cells, beads),
    /// tracked too: their median step is the image's drift and is taken
    /// away first. Unset: no drift correction.
    pub drift_reference: ObjectClass,
}

impl Default for MeasureTrackMotionSettings {
    fn default() -> Self {
        Self {
            id: String::default(),
            objects: ObjectClass::default(),
            min_step: 1.0f32,
            unit: SizeUnits::Pixels,
            average_over: 2usize,
            drift_reference: ObjectClass::Unset,
        }
    }
}

/// Links objects into tracks by the globally best assignment, predicting
/// each track's next position from its velocity (directed motion).
///
/// Objects of `object_class` in two consecutive frames of the same image and
/// z-plane are linked so that the sum of the squared distances to the
/// predicted positions is smallest, each object once. Each track's velocity
/// is followed by a Kalman filter. Then track ends are linked to starts up
/// to `max_gap_frames` later, and - if switched on - track ends into other
/// tracks (merge) and starts out of them (split), as in Track LAP.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TrackKalmanSettings {
    /// Object class to track.
    pub object_class: ObjectClass,
    /// Unit of the distances (e.g. pixels, nm).
    pub unit: SizeUnits,
    /// How far a new track's second object may be from its first - the
    /// fastest an object moves per frame.
    #[schemars(range(min = 0))]
    pub initial_max_distance: f32,
    /// How far an object may be from where its track predicts it - also
    /// the farthest a merge or split partner may be.
    #[schemars(range(min = 0))]
    pub max_distance: f32,
    /// How many frames in a row an object may be missing and its track
    /// still continue. 0: no gap closing.
    #[schemars(range(min = 0, max = 100))]
    pub max_gap_frames: usize,
    /// How far an object may be from where its track predicts it after a
    /// gap.
    #[schemars(range(min = 0))]
    pub max_gap_distance: f32,
    /// How exactly an object's position is known (its standard deviation)
    /// - the larger, the more the predictions follow the velocity rather
    /// than the last position.
    #[schemars(range(min = 0))]
    pub position_noise: f32,
    /// How much the velocity changes from one frame to the next (standard
    /// deviation) - the larger, the faster a track follows a turn.
    #[schemars(range(min = 0))]
    pub velocity_noise: f32,
    /// Detect two objects merging into one (e.g. vesicle fusion).
    pub merging: bool,
    /// Detect one object splitting into two (e.g. a vesicle budding off).
    pub splitting: bool,
    /// What a merge adds up and a split divides.
    pub merge_split_amount: LibsLinkingMergeSplitAmountSettings,
    /// The channel of the intensity, if `merge_split_amount` is the
    /// intensity.
    pub channel: ImageChannelIdx,
}

impl Default for TrackKalmanSettings {
    fn default() -> Self {
        Self {
            object_class: ObjectClass::default(),
            unit: SizeUnits::default(),
            initial_max_distance: 15000.0f32,
            max_distance: 5000.0f32,
            max_gap_frames: 2usize,
            max_gap_distance: 10000.0f32,
            position_noise: 200.0f32,
            velocity_noise: 1000.0f32,
            merging: bool::default(),
            splitting: bool::default(),
            merge_split_amount: LibsLinkingMergeSplitAmountSettings::Intensity,
            channel: ImageChannelIdx::default(),
        }
    }
}

/// Links objects into tracks by the globally best assignment, for objects
/// moving at random (Brownian motion).
///
/// Objects of `object_class` in two consecutive frames of the same image and
/// z-plane are linked so that the sum of the squared distances is smallest,
/// each object once (Jaqaman et al., 2008). Then track ends are linked to
/// starts up to `max_gap_frames` later (an object missed by the
/// segmentation), and - if switched on - track ends into other tracks
/// (merge) and starts out of them (split). A merge or split starts new
/// tracks, with the old ones as parents.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TrackLapSettings {
    /// Object class to track.
    pub object_class: ObjectClass,
    /// Unit of the distances (e.g. pixels, nm).
    pub unit: SizeUnits,
    /// How far an object may move from one frame to the next - also the
    /// farthest a merge or split partner may be.
    #[schemars(range(min = 0))]
    pub max_distance: f32,
    /// How many frames in a row an object may be missing and its track
    /// still continue. 0: no gap closing.
    #[schemars(range(min = 0, max = 100))]
    pub max_gap_frames: usize,
    /// How far an object may move while it is missing.
    #[schemars(range(min = 0))]
    pub max_gap_distance: f32,
    /// Detect two objects merging into one (e.g. vesicle fusion).
    pub merging: bool,
    /// Detect one object splitting into two (e.g. cell division).
    pub splitting: bool,
    /// What a merge adds up and a split divides.
    pub merge_split_amount: LibsLinkingMergeSplitAmountSettings,
    /// The channel of the intensity, if `merge_split_amount` is the
    /// intensity.
    pub channel: ImageChannelIdx,
}

impl Default for TrackLapSettings {
    fn default() -> Self {
        Self {
            object_class: ObjectClass::default(),
            unit: SizeUnits::default(),
            max_distance: 10000.0f32,
            max_gap_frames: 2usize,
            max_gap_distance: 15000.0f32,
            merging: bool::default(),
            splitting: bool::default(),
            merge_split_amount: LibsLinkingMergeSplitAmountSettings::Area,
            channel: ImageChannelIdx::default(),
        }
    }
}

/// Links each object to the nearest one in the next frame.
///
/// Objects of `object_class` in two consecutive frames of the same image and
/// z-plane are linked closest pair first, each object once, if they are at
/// most `max_distance` apart. Every object gets a track id; one that can't
/// be linked starts a new track.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TrackNearestNeighborSettings {
    /// Object class to track.
    pub object_class: ObjectClass,
    /// Unit in which `max_distance` is expressed (e.g. pixels, nm).
    pub unit: SizeUnits,
    /// How far an object may move from one frame to the next.
    ///
    /// Farther apart, it starts a new track.
    #[schemars(range(min = 0))]
    pub max_distance: f32,
}

impl Default for TrackNearestNeighborSettings {
    fn default() -> Self {
        Self {
            object_class: ObjectClass::default(),
            unit: SizeUnits::default(),
            max_distance: 10000.0f32,
        }
    }
}

/// Links objects into tracks by the globally best assignment of
/// overlapping masks.
///
/// Objects of `object_class` in two consecutive frames of the same image and
/// z-plane are linked so that they overlap the most in total, each object
/// once - two objects can be linked if their intersection over union is
/// at least `min_overlap`. Then track ends are linked to starts up to
/// `max_gap_frames` later, and - if switched on - track ends into other
/// tracks (merge) and starts out of them (split). A merge or split starts
/// new tracks, with the old ones as parents.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct TrackOverlapSettings {
    /// Object class to track.
    pub object_class: ObjectClass,
    /// How much two objects must overlap to be linked: intersection over
    /// union, from 0 to 1 (1: the same mask). For a merge or split, the
    /// part of the smaller object inside the bigger one.
    #[schemars(range(min = 0.01, max = 1))]
    pub min_overlap: f32,
    /// How many frames in a row an object may be missing and its track
    /// still continue. 0: no gap closing.
    #[schemars(range(min = 0, max = 100))]
    pub max_gap_frames: usize,
    /// Detect two objects merging into one.
    pub merging: bool,
    /// Detect one object splitting into two (e.g. cell division).
    pub splitting: bool,
    /// What a merge adds up and a split divides.
    pub merge_split_amount: LibsLinkingMergeSplitAmountSettings,
    /// The channel of the intensity, if `merge_split_amount` is the
    /// intensity.
    pub channel: ImageChannelIdx,
}

impl Default for TrackOverlapSettings {
    fn default() -> Self {
        Self {
            object_class: ObjectClass::default(),
            min_overlap: 0.3f32,
            max_gap_frames: 2usize,
            merging: bool::default(),
            splitting: bool::default(),
            merge_split_amount: LibsLinkingMergeSplitAmountSettings::Area,
            channel: ImageChannelIdx::default(),
        }
    }
}

// ============ UTILITY ============

/// A filter that acts as a synchronization point between the pipeline and a storage backend.
///
/// `ImageCache` allows the pipeline to branch or "undo" operations by saving
/// states to a named address and reloading them as needed.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImageCacheSettings {
    /// Whether to save the current state to the cache or load a state from it.
    pub mode: MathImageCacheImageCacheModeSettings,
    /// The unique identifier or memory slot where the image is stored.
    pub address: ImageAddress,
}

/// A command that exports the current image to a persistent file on disk.
///
/// This is a **transparent command**: it does not modify the image data in the
/// pipeline context, nor does it perform a buffer swap. It acts as a tap
/// to view the state of the image at a specific point in the pipeline.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SaveImageSettings {
    /// Name the image should be stord under
    pub name: String,
    /// Which image from the pipeline should be stored
    pub source: MathSaveImageImageSourceSettings,
}

impl Default for SaveImageSettings {
    fn default() -> Self {
        Self {
            name: String::default(),
            source: MathSaveImageImageSourceSettings::Image,
        }
    }
}

fn _serde_default_script_classes() -> Vec<ObjectClass> {
    vec![]
}
fn _serde_default_script_values() -> BTreeMap<String, ParamValue> {
    <BTreeMap<String, ParamValue>>::default()
}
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
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSettings {
    /// Object classes the script creates or uses. Commands the script runs
    /// may only use these classes, so the pipeline knows them without
    /// running the script.
    #[serde(default = "_serde_default_script_classes")]
    pub classes: Vec<ObjectClass>,
    /// Script source code
    pub source: String,
    /// The values set for the script's params, by name - only those that
    /// differ from the default the script gives. The script declares its
    /// params (`max_rounds = eva.param(10)`); a value for a name it doesn't
    /// declare is ignored.
    #[serde(default = "_serde_default_script_values")]
    pub values: BTreeMap<String, ParamValue>,
}

impl Default for ScriptSettings {
    fn default() -> Self {
        Self {
            classes: vec![],
            source: String::from(
                "import evanalyzer as eva\n\nimg = eva.image()\nprint(f\"Hello world from a {img.width}x{img.height} tile\")\n",
            ),
            values: <BTreeMap<String, ParamValue>>::default(),
        }
    }
}

// ============ OTHER ============

/// One rule: a measurement compared with a value.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExcludeRuleSettings {
    /// The measurement, made by an earlier step.
    pub measurement: String,
    /// Met when the measurement is below or above the value.
    pub comparison: MeasureExcludeImageRuleComparisonSettings,
    /// The value, in the measurement's unit.
    pub value: f64,
}
