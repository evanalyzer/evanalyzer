// Copyright 2026 Joachim Danmayr.
// Licensed under the PolyForm Noncommercial License 1.0.0.

// @generated - do not edit by hand
#[allow(unused_imports)]
use crate::core_types::{
    ImageAddress, ImageChannelIdx, MemoryId, PixelUnits, SizeUnits, SizeUnitsRel,
};
use crate::settings::parameter_def::{ParamType, ParameterDef};
use crate::settings::pipeline_command_settings::*;
#[allow(unused_imports)]
use crate::types::classes::{ModelClass, ModelSegmentationClass};
use crate::types::classes::{ObjectClass, SegmentationClass};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CommandCategory {
    Preprocess,
    Segment,
    InstanceSegmentation,
    Extract,
    Object,
    /// Measures objects or the image (once its objects are final).
    Measure,
    /// Runs once after every image, on the objects of all of them.
    Dataset,
    /// Fits anywhere (Script, Save Image, Image Cache): listed whatever
    /// the picker's chips, it has no role of its own.
    Utility,
}

impl CommandCategory {
    /// Ordered position in the pipeline (0 = first, higher = later).
    #[allow(dead_code)]
    pub fn display_order(self) -> u8 {
        match self {
            Self::Preprocess => 0,
            Self::Segment => 1,
            Self::InstanceSegmentation => 2,
            Self::Extract => 3,
            Self::Object => 4,
            Self::Measure => 5,
            Self::Dataset => 6,
            Self::Utility => 7,
        }
    }

    /// Which categories are valid immediately before this one in a pipeline.
    /// An empty slice means this category can start a pipeline.
    #[allow(dead_code)]
    pub fn allowed_after(self) -> &'static [CommandCategory] {
        match self {
            Self::Preprocess => &[Self::Preprocess],
            Self::Segment => &[Self::Preprocess, Self::Segment],
            Self::InstanceSegmentation => &[Self::Segment, Self::InstanceSegmentation],
            Self::Extract => &[Self::InstanceSegmentation, Self::Extract],
            Self::Object => &[Self::Extract, Self::Object],
            Self::Measure => &[Self::Extract, Self::Object, Self::Measure],
            Self::Dataset => &[Self::Extract, Self::Object, Self::Measure, Self::Dataset],
            Self::Utility => &[
                Self::Preprocess,
                Self::Segment,
                Self::InstanceSegmentation,
                Self::Extract,
                Self::Object,
                Self::Measure,
            ],
        }
    }

    /// The natural next category after this one, used to pre-filter the command picker.
    #[allow(dead_code)]
    pub fn suggested_next(self) -> CommandCategory {
        match self {
            Self::Preprocess => Self::Segment,
            Self::Segment => Self::InstanceSegmentation,
            Self::InstanceSegmentation => Self::Extract,
            Self::Extract => Self::Object,
            Self::Object => Self::Object,
            Self::Measure => Self::Measure,
            Self::Dataset => Self::Dataset,
            Self::Utility => Self::Preprocess,
        }
    }

    /// The categories that may follow a step of this category (the first
    /// suggested), unless a command names its own (`allowed_next`).
    #[allow(dead_code)]
    pub fn default_next(self) -> &'static [CommandCategory] {
        match self {
            Self::Preprocess => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::Segment => &[CommandCategory::InstanceSegmentation],
            Self::InstanceSegmentation => &[
                CommandCategory::Extract,
                CommandCategory::InstanceSegmentation,
            ],
            Self::Extract => &[
                CommandCategory::Object,
                CommandCategory::Extract,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Object => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Measure => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::Dataset => &[CommandCategory::Dataset],
            Self::Utility => &[
                CommandCategory::Preprocess,
                CommandCategory::Segment,
                CommandCategory::InstanceSegmentation,
                CommandCategory::Extract,
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PipelineCommand {
    #[serde(
        alias = "ai-object-classifier",
        alias = "aiObjectClassifier",
        alias = "ai_object_classifier"
    )]
    AiObjectClassifier(AiObjectClassifierSettings),
    #[serde(alias = "bandpass")]
    Bandpass(BandpassSettings),
    #[serde(alias = "blur")]
    Blur(BlurSettings),
    #[serde(alias = "cellpose")]
    Cellpose(CellposeSettings),
    #[serde(
        alias = "classify-objects",
        alias = "classifyObjects",
        alias = "classify_objects"
    )]
    ClassifyObjects(ClassifyObjectsSettings),
    #[serde(
        alias = "colocalize-objects",
        alias = "colocalizeObjects",
        alias = "colocalize_objects"
    )]
    ColocalizeObjects(ColocalizeObjectsSettings),
    #[serde(
        alias = "color-deconvolution",
        alias = "colorDeconvolution",
        alias = "color_deconvolution"
    )]
    ColorDeconvolution(ColorDeconvolutionSettings),
    #[serde(
        alias = "color-filter-command",
        alias = "colorFilterCommand",
        alias = "color_filter_command"
    )]
    ColorFilterCommand(ColorFilterCommandSettings),
    #[serde(
        alias = "color-to-grayscale",
        alias = "colorToGrayscale",
        alias = "color_to_grayscale"
    )]
    ColorToGrayscale(ColorToGrayscaleSettings),
    #[serde(
        alias = "connected-components",
        alias = "connectedComponents",
        alias = "connected_components"
    )]
    ConnectedComponents(ConnectedComponentsSettings),
    #[serde(
        alias = "difference-of-gaussians",
        alias = "differenceOfGaussians",
        alias = "difference_of_gaussians"
    )]
    DifferenceOfGaussians(DifferenceOfGaussiansSettings),
    #[serde(
        alias = "distance-transform",
        alias = "distanceTransform",
        alias = "distance_transform"
    )]
    DistanceTransform(DistanceTransformSettings),
    #[serde(
        alias = "edge-detection-canny",
        alias = "edgeDetectionCanny",
        alias = "edge_detection_canny"
    )]
    EdgeDetectionCanny(EdgeDetectionCannySettings),
    #[serde(
        alias = "edge-detection-sobel",
        alias = "edgeDetectionSobel",
        alias = "edge_detection_sobel"
    )]
    EdgeDetectionSobel(EdgeDetectionSobelSettings),
    #[serde(
        alias = "enhance-contrast",
        alias = "enhanceContrast",
        alias = "enhance_contrast"
    )]
    EnhanceContrast(EnhanceContrastSettings),
    #[serde(
        alias = "exclude-image",
        alias = "excludeImage",
        alias = "exclude_image"
    )]
    ExcludeImage(ExcludeImageSettings),
    #[serde(
        alias = "extract-objects",
        alias = "extractObjects",
        alias = "extract_objects"
    )]
    ExtractObjects(ExtractObjectsSettings),
    #[serde(alias = "fill-holes", alias = "fillHoles", alias = "fill_holes")]
    FillHoles(FillHolesSettings),
    #[serde(
        alias = "fill-object-holes",
        alias = "fillObjectHoles",
        alias = "fill_object_holes"
    )]
    FillObjectHoles(FillObjectHolesSettings),
    #[serde(alias = "find-maxima", alias = "findMaxima", alias = "find_maxima")]
    FindMaxima(FindMaximaSettings),
    #[serde(
        alias = "gaussian-blur",
        alias = "gaussianBlur",
        alias = "gaussian_blur"
    )]
    GaussianBlur(GaussianBlurSettings),
    #[serde(alias = "grow-regions", alias = "growRegions", alias = "grow_regions")]
    GrowRegions(GrowRegionsSettings),
    #[serde(alias = "hessian")]
    Hessian(HessianSettings),
    #[serde(
        alias = "illumination-correction",
        alias = "illuminationCorrection",
        alias = "illumination_correction"
    )]
    IlluminationCorrection(IlluminationCorrectionSettings),
    #[serde(alias = "image-cache", alias = "imageCache", alias = "image_cache")]
    ImageCache(ImageCacheSettings),
    #[serde(alias = "image-math", alias = "imageMath", alias = "image_math")]
    ImageMath(ImageMathSettings),
    #[serde(
        alias = "intensity-transformation",
        alias = "intensityTransformation",
        alias = "intensity_transformation"
    )]
    IntensityTransformation(IntensityTransformationSettings),
    #[serde(alias = "laplacian")]
    Laplacian(LaplacianSettings),
    #[serde(
        alias = "laplacian-of-gaussian",
        alias = "laplacianOfGaussian",
        alias = "laplacian_of_gaussian"
    )]
    LaplacianOfGaussian(LaplacianOfGaussianSettings),
    #[serde(
        alias = "load-annotated-objects",
        alias = "loadAnnotatedObjects",
        alias = "load_annotated_objects"
    )]
    LoadAnnotatedObjects(LoadAnnotatedObjectsSettings),
    #[serde(alias = "load-channel", alias = "loadChannel", alias = "load_channel")]
    LoadChannel(LoadChannelSettings),
    #[serde(
        alias = "measure-filament-tree",
        alias = "measureFilamentTree",
        alias = "measure_filament_tree"
    )]
    MeasureFilamentTree(MeasureFilamentTreeSettings),
    #[serde(
        alias = "measure-image-area-occupied",
        alias = "measureImageAreaOccupied",
        alias = "measure_image_area_occupied"
    )]
    MeasureImageAreaOccupied(MeasureImageAreaOccupiedSettings),
    #[serde(
        alias = "measure-image-colocalization",
        alias = "measureImageColocalization",
        alias = "measure_image_colocalization"
    )]
    MeasureImageColocalization(MeasureImageColocalizationSettings),
    #[serde(
        alias = "measure-image-intensity",
        alias = "measureImageIntensity",
        alias = "measure_image_intensity"
    )]
    MeasureImageIntensity(MeasureImageIntensitySettings),
    #[serde(
        alias = "measure-image-quality",
        alias = "measureImageQuality",
        alias = "measure_image_quality"
    )]
    MeasureImageQuality(MeasureImageQualitySettings),
    #[serde(
        alias = "measure-image-texture",
        alias = "measureImageTexture",
        alias = "measure_image_texture"
    )]
    MeasureImageTexture(MeasureImageTextureSettings),
    #[serde(
        alias = "measure-object-colocalization",
        alias = "measureObjectColocalization",
        alias = "measure_object_colocalization"
    )]
    MeasureObjectColocalization(MeasureObjectColocalizationSettings),
    #[serde(
        alias = "measure-object-distance-to-parent",
        alias = "measureObjectDistanceToParent",
        alias = "measure_object_distance_to_parent"
    )]
    MeasureObjectDistanceToParent(MeasureObjectDistanceToParentSettings),
    #[serde(
        alias = "measure-object-neighbors",
        alias = "measureObjectNeighbors",
        alias = "measure_object_neighbors"
    )]
    MeasureObjectNeighbors(MeasureObjectNeighborsSettings),
    #[serde(
        alias = "measure-object-shape",
        alias = "measureObjectShape",
        alias = "measure_object_shape"
    )]
    MeasureObjectShape(MeasureObjectShapeSettings),
    #[serde(
        alias = "measure-object-sholl",
        alias = "measureObjectSholl",
        alias = "measure_object_sholl"
    )]
    MeasureObjectSholl(MeasureObjectShollSettings),
    #[serde(
        alias = "measure-object-skeleton",
        alias = "measureObjectSkeleton",
        alias = "measure_object_skeleton"
    )]
    MeasureObjectSkeleton(MeasureObjectSkeletonSettings),
    #[serde(
        alias = "measure-object-texture",
        alias = "measureObjectTexture",
        alias = "measure_object_texture"
    )]
    MeasureObjectTexture(MeasureObjectTextureSettings),
    #[serde(
        alias = "measure-track-motion",
        alias = "measureTrackMotion",
        alias = "measure_track_motion"
    )]
    MeasureTrackMotion(MeasureTrackMotionSettings),
    #[serde(
        alias = "median-subtract",
        alias = "medianSubtract",
        alias = "median_subtract"
    )]
    MedianSubtract(MedianSubtractSettings),
    #[serde(
        alias = "morphological-command",
        alias = "morphologicalCommand",
        alias = "morphological_command"
    )]
    MorphologicalCommand(MorphologicalCommandSettings),
    #[serde(alias = "object-math", alias = "objectMath", alias = "object_math")]
    ObjectMath(ObjectMathSettings),
    #[serde(
        alias = "pixel-classifier",
        alias = "pixelClassifier",
        alias = "pixel_classifier"
    )]
    PixelClassifier(PixelClassifierSettings),
    #[serde(alias = "propagation")]
    Propagation(PropagationSettings),
    #[serde(alias = "rank-filter", alias = "rankFilter", alias = "rank_filter")]
    RankFilter(RankFilterSettings),
    #[serde(
        alias = "relate-objects",
        alias = "relateObjects",
        alias = "relate_objects"
    )]
    RelateObjects(RelateObjectsSettings),
    #[serde(alias = "rolling-ball", alias = "rollingBall", alias = "rolling_ball")]
    RollingBall(RollingBallSettings),
    #[serde(alias = "save-image", alias = "saveImage", alias = "save_image")]
    SaveImage(SaveImageSettings),
    #[serde(alias = "script")]
    Script(ScriptSettings),
    #[serde(
        alias = "skeletonize-objects",
        alias = "skeletonizeObjects",
        alias = "skeletonize_objects"
    )]
    SkeletonizeObjects(SkeletonizeObjectsSettings),
    #[serde(alias = "spotnet")]
    Spotnet(SpotnetSettings),
    #[serde(alias = "stardist")]
    Stardist(StardistSettings),
    #[serde(
        alias = "structure-tensor",
        alias = "structureTensor",
        alias = "structure_tensor"
    )]
    StructureTensor(StructureTensorSettings),
    #[serde(
        alias = "subtract-reference-channel",
        alias = "subtractReferenceChannel",
        alias = "subtract_reference_channel"
    )]
    SubtractReferenceChannel(SubtractReferenceChannelSettings),
    #[serde(alias = "threshold")]
    Threshold(ThresholdSettings),
    #[serde(
        alias = "trace-filaments",
        alias = "traceFilaments",
        alias = "trace_filaments"
    )]
    TraceFilaments(TraceFilamentsSettings),
    #[serde(alias = "track-kalman", alias = "trackKalman", alias = "track_kalman")]
    TrackKalman(TrackKalmanSettings),
    #[serde(alias = "track-lap", alias = "trackLap", alias = "track_lap")]
    TrackLap(TrackLapSettings),
    #[serde(
        alias = "track-nearest-neighbor",
        alias = "trackNearestNeighbor",
        alias = "track_nearest_neighbor"
    )]
    TrackNearestNeighbor(TrackNearestNeighborSettings),
    #[serde(
        alias = "track-overlap",
        alias = "trackOverlap",
        alias = "track_overlap"
    )]
    TrackOverlap(TrackOverlapSettings),
    #[serde(
        alias = "transform-objects",
        alias = "transformObjects",
        alias = "transform_objects"
    )]
    TransformObjects(TransformObjectsSettings),
    #[serde(
        alias = "translate-image",
        alias = "translateImage",
        alias = "translate_image"
    )]
    TranslateImage(TranslateImageSettings),
    #[serde(alias = "u-net", alias = "uNet", alias = "u_net")]
    UNet(UNetSettings),
    #[serde(alias = "vesselness")]
    Vesselness(VesselnessSettings),
    #[serde(alias = "voronoi")]
    Voronoi(VoronoiSettings),
    #[serde(alias = "watershed")]
    Watershed(WatershedSettings),
    #[serde(
        alias = "wavelet-spots",
        alias = "waveletSpots",
        alias = "wavelet_spots"
    )]
    WaveletSpots(WaveletSpotsSettings),
    #[serde(
        alias = "weighted-deviation",
        alias = "weightedDeviation",
        alias = "weighted_deviation"
    )]
    WeightedDeviation(WeightedDeviationSettings),
}

#[allow(dead_code)]
pub struct CommandMeta {
    pub id: i32,
    pub name: &'static str,
    pub category: CommandCategory,
    /// `category` first, then the further stages it works in.
    pub categories: &'static [CommandCategory],
    pub summary: &'static str,
    pub description: &'static str,
}

#[allow(dead_code)]
pub fn all_command_meta() -> Vec<CommandMeta> {
    vec![
        CommandMeta {
            id: 0,
            name: "AI Object Classifier",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Classifies objects with a model trained in the AI training dialog (an `.evamodel` file).",
            description: "Every object found so far that matches the input classes is scored on\nits own, with the same features as in training - for the ring features\nthe ring around the object is measured here, as in training. The predicted class is\nmapped to one of this project's classes and applied as set under\n**Match handling** - the same input selection as **Classify Objects**,\nbut the class comes from the model's prediction instead of a fixed rule.\n\nA predicted class without a mapping leaves the object untouched (like\nunmapped classes of the pixel classifier stay background): map only the\nclasses you care about.",
        },
        CommandMeta {
            id: 1,
            name: "Bandpass",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Removes details finer than `sigma_small` (noise) and structures coarser than `sigma_large` (uneven background), keeps everything in between.",
            description: "[Bandpass] -> [Threshold | Find Maxima]\n\nThe result is in the image's intensity units around 0: bright objects\npositive, the removed background 0. With `sigma_large` 0 it is a plain\nblur, with `sigma_small` 0 a background subtraction.",
        },
        CommandMeta {
            id: 2,
            name: "Blur",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Smooths an image by averaging pixel intensities within a local neighborhood.",
            description: "This algorithm applies a uniform box filter where every pixel within the moving\nwindow contributes equally to the final value. It is a computationally fast\nmethod used for general image smoothing, blending variations, and rapid noise\nsuppression where edge precision is less critical.",
        },
        CommandMeta {
            id: 3,
            name: "AI Cellpose Segmentation",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Instance segmentation using a Cellpose-SAM model",
            description: "[AI Cellpose Segmentation] -> [Extract Objects]\n\nObject segmentation using Cellpose-SAM model which can be downloaded from\nhttps://evanalyzer.org/downloads/#ai-models\n\nCellpose-SAM is a biological segmentation model that integrates the pretrained transformer\narchitecture of Meta's Segment Anything Model (SAM) with the Cellpose framework to accurately\npredict vector flow fields for dense cellular structures.\nBy combining these methods, it achieves \"superhuman generalization,\" outperforming the average\naccuracy of human annotators and reaching near-optimal cell masking performance. [1]\n\n[1] Pachitariu, M., Rariden, M., & Stringer, C. (2025). Cellpose-SAM: superhuman generalization for cellular segmentation. bioRxiv. doi.org",
        },
        CommandMeta {
            id: 4,
            name: "ClassifyObjects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Classifies ROIs based on morphological and intensity features.",
            description: "This command applies rule-based classification logic to assign object classes\nto extracted ROIs. Classification is performed using configurable criteria\nincluding area, shape descriptors, and intensity statistics.",
        },
        CommandMeta {
            id: 5,
            name: "Colocalize Objects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Calculates spatial colocalization and intersections between specified object classes.",
            description: "This command scans the object cache, groups objects by their designated classes,\nand performs spatial overlap analysis. It records colocalization relationships\nbetween intersecting entities and can optionally generate new child ROIs representing\nthe precise intersection regions.",
        },
        CommandMeta {
            id: 6,
            name: "Color Deconvolution",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Separates a brightfield RGB image into its stains and keeps one as a gray image: how much of the stain each pixel has (0 = none, 255 in 8 bit = OD 2.55; the 8-bit value / 100 is the optical density).",
            description: "For IHC: Stain 2 of H-DAB is the DAB (brown) signal - threshold it, or\nmeasure the DAB per nucleus found on Stain 1.",
        },
        CommandMeta {
            id: 7,
            name: "Color Filter",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A command that filters an image based on a specific HSV color range.",
            description: "Pixels falling outside the HSV range are masked\nout by setting to black.",
        },
        CommandMeta {
            id: 8,
            name: "Color to Grayscale",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Turns a colour (RGB) image into a gray image - e.g. before Threshold, which needs one value per pixel.",
            description: "A gray image passes through unchanged.\n\nFor stains (Hematoxylin, DAB, Eosin) use Color Deconvolution instead; for\none colour range, Color Filter.",
        },
        CommandMeta {
            id: 9,
            name: "ConnectedComponents",
            category: CommandCategory::InstanceSegmentation,
            categories: &[CommandCategory::InstanceSegmentation],
            summary: "Identifies and labels discrete objects within a binary or multi-class image.",
            description: "[Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]",
        },
        CommandMeta {
            id: 10,
            name: "Difference of Gaussians",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Enhances spots of one size with a band-pass: a slightly blurred minus a more blurred copy of the image keeps the details of a spot's size and removes finer noise and coarser background and structures.",
            description: "[Difference of Gaussians] -> [Find Maxima] -> [Extract Objects]\n\nBright spots become positive peaks, dark spots negative ones, flat\nbackground 0. Measure intensities on the original channel, not on this\nimage.",
        },
        CommandMeta {
            id: 11,
            name: "DistanceTransform",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A command that calculates the Euclidean Distance Map (EDM) of an f32 image.",
            description: "This algorithm identifies pixels below a threshold as \"background\" and\ncalculates the distance of every \"foreground\" pixel to the nearest background pixel.",
        },
        CommandMeta {
            id: 12,
            name: "EdgeDetectionCanny",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Extracts structural boundaries and fine edges using the multi-stage Canny algorithm.",
            description: "This algorithm identifies optimal edge locations by calculating spatial intensity\ngradients, suppressing non-maximum pixel responses to thin lines down to 1-pixel width,\nand applying a dual-threshold hysteresis loop to preserve weak edges connected\nto strong ones while completely rejecting isolated noise.",
        },
        CommandMeta {
            id: 13,
            name: "EdgeDetectionSobel",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Extracts directional boundaries by computing spatial image intensity gradients.",
            description: "This algorithm applies localized 3x3 kernels to approximate the first derivative\nof pixel intensities across the horizontal and vertical axes. It highlights\nareas of sharp luminance changes, producing a continuous gradient map that\nemphasizes prominent structural edges and surface transitions.",
        },
        CommandMeta {
            id: 14,
            name: "EnhanceContrast",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Stretches or equalizes the histogram of an image to use its full intensity range.",
            description: "This algorithm can perform linear contrast stretching, normalization,\nor histogram equalization to improve the dynamic range of an image.",
        },
        CommandMeta {
            id: 15,
            name: "Exclude Image",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Leaves an image out of the results when its measurements say it's bad.",
            description: "Each rule compares a measurement of an earlier step (e.g. Image\nQuality's focus score) with a value. When the rules are met, the image\nis analysed to the end but disabled in the results, with the reason - to\ncheck it by hand and enable it again if it's fine. The rules are checked\non every plane; one plane meeting them excludes the whole image. A\nmeasurement without a value (e.g. the slope of a flat image) doesn't\nmeet a rule.",
        },
        CommandMeta {
            id: 16,
            name: "ExtractObjects",
            category: CommandCategory::Extract,
            categories: &[CommandCategory::Extract],
            summary: "Turns the labels of a segmentation into objects, each with its outline, bounding box and object class.",
            description: "",
        },
        CommandMeta {
            id: 17,
            name: "FillHoles",
            category: CommandCategory::InstanceSegmentation,
            categories: &[CommandCategory::InstanceSegmentation],
            summary: "Fills enclosed background holes in the segmentation map.",
            description: "[Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]\n\nSame behaviour as ImageJ's `Process > Binary > Fill Holes`: a\n4-connected flood fill of the background from the image border;\nevery background pixel it doesn't reach is a hole and is turned into\nforeground.\n\nWhich pixels count as a \"hole\" is decided the same way ImageJ does it:\nevery non-background pixel is \"foreground\" regardless of its actual\nlabel/class value, so a background pocket enclosed by *any* mix of labels\nis still a hole. Unlike ImageJ, each hole is then attributed back to the\nclass that actually encloses it - every enclosed background region is\ngrouped into a connected component, and that component is filled with\nwhichever label is most common among its immediately bordering pixels\n(falling back to `FILL_VALUE` only in the degenerate case of a hole with\nno foreground neighbor at all). This keeps multi-class segmentation maps\ncorrect: a hole inside a class-2 object is filled with 2, not merged with\na fixed value that happens to collide with an unrelated class elsewhere\nin the image.",
        },
        CommandMeta {
            id: 18,
            name: "FillObjectHoles",
            category: CommandCategory::Extract,
            categories: &[CommandCategory::Extract],
            summary: "Fills the holes inside every object, one object at a time.",
            description: "[AI Cellpose / StarDist Segmentation | Watershed | Connected Components] -> [Fill Object Holes] -> [Extract Objects]\n\nWorks on the objects (instance map), so it has to come after a step that\ncreates objects and before Extract Objects. A pixel becomes part of an\nobject when it is enclosed by that object alone; a gap enclosed by several\ntouching objects together is left as it is. An object lying completely\ninside another object's hole becomes part of the enclosing object. Filled\npixels get the class of the object they now belong to.\n\nUse Fill Holes instead to fill holes in the segmentation map before the\nobjects are created (e.g. right after a Threshold).",
        },
        CommandMeta {
            id: 19,
            name: "Find Maxima",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Finds spots as local maxima: each pixel that is the brightest within the radius becomes one 1-pixel object.",
            description: "[Laplacian of Gaussian | Difference of Gaussians | Wavelet Spots | Gaussian Blur] -> [Find Maxima] -> [Extract Objects] -> [Transform Objects (Draw Circle)]\n\nWrites the segmentation and the instance map (both replaced): the maxima\nget the segmentation class and one instance each; the image stays as it\nis. A plateau (equal neighbouring pixels) gives one maximum, its pixel\nnearest the plateau's centre; of equal maxima within the radius the one\nfound first (row order) is kept. Flat regions (a background of 0) are\nnever maxima.",
        },
        CommandMeta {
            id: 20,
            name: "GaussianBlur",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Smooths an image and reduces background noise using a Gaussian kernel.",
            description: "This algorithm applies a localized, bell-curve weighted blur that suppresses\nhigh-frequency pixel variations (like camera noise, salt-and-pepper artifacts,\nor dust) while preserving structural features. It is commonly used as a\npreprocessing step to optimize thresholding and edge detection tasks.",
        },
        CommandMeta {
            id: 21,
            name: "Grow Regions",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Grows a region from each seed object through an image, like a magic wand: e.g. a spot's outline from its maximum, or a nucleus from a point inside it.",
            description: "[Find Maxima] -> [Extract Objects] -> [Grow Regions]\n\nEvery seed gets its own stop level (relative to its own peak and\nbackground, so dim and bright objects keep the same shape); touching\nregions are split on the darkest line between them, may overlap, or are\nmerged. Each region keeps its seed's pixels; Relate Objects links it to\nits seed. Seeds 1024 px across or more (a tissue-sized object) don't\ngrow: their region is the seed.",
        },
        CommandMeta {
            id: 22,
            name: "Hessian",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Extracts continuous structural ridges, tubular vessels, and blobs using second-order spatial derivatives.",
            description: "This algorithm constructs a localized Hessian matrix for each pixel to analyze local curvature\nand intensity topography. By evaluating the eigenvalues of this matrix, it differentiates\nbetween directional ridges (like blood vessels or filaments), distinct intensity peaks (blobs),\nand flat regions, making it highly effective for curvilinear feature extraction.",
        },
        CommandMeta {
            id: 23,
            name: "IlluminationCorrection",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Use this when your images are brighter in the middle and dimmer toward the edges/corners (vignetting), or show any other smooth shading pattern that repeats the same way across every tile or every image from the same microscope/camera setup - a consequence of the optics or illumination, not the sample.",
            description: "Left uncorrected, that shading makes intensity comparisons between regions of an image (or between images/wells) unreliable, even though it rarely stops segmentation from finding objects on its own.\n\nUse **Rolling Ball** instead when the problem is a\n*local* background glow or halo under/around individual objects (e.g.\nout-of-focus light, autofluorescence, uneven staining) that differs from\nimage to image rather than being tied to the acquisition setup -\nRollingBall strips that local floor so thresholding/segmentation works\ncleanly. The two solve different problems: RollingBall won't fix a\nglobal brightness gradient, and this filter won't remove a local halo.\n\n**How it works**\n\nFlat-field (\"illumination\") correction: estimates a smooth, slowly-varying\ngain/offset field caused by uneven illumination (vignetting, dust on the\ncondenser, uneven excitation) and removes it in a single calculate+apply\nstep, so the field never has to be stored as an intermediate image\nand re-read.\n\nUnlike `RollingBall`, which estimates a *local* per-object background\nbaseline via a rolling structural element, this estimates one *global*,\nlow-frequency field for the whole image/channel.",
        },
        CommandMeta {
            id: 24,
            name: "ImageCache",
            category: CommandCategory::Utility,
            categories: &[CommandCategory::Utility],
            summary: "A filter that acts as a synchronization point between the pipeline and a storage backend.",
            description: "`ImageCache` allows the pipeline to branch or \"undo\" operations by saving\nstates to a named address and reloading them as needed.",
        },
        CommandMeta {
            id: 25,
            name: "ImageMath",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A filter that performs pixel-wise mathematical operations between the current pipeline image and a secondary image stored in the cache.",
            description: "This command allows for complex image blending, masking, and comparison.",
        },
        CommandMeta {
            id: 26,
            name: "IntensityTransformation",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Changes the contrast and brightness of an image.",
            description: "This transformation applies a linear mapping to pixel values.\nIn manual mode, the output is typically calculated as:\n`output = input * contrast + brightness`.",
        },
        CommandMeta {
            id: 27,
            name: "Laplacian",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Highlights edges and fine details with the Laplacian filter.",
            description: "The Laplacian is a second-order derivative operator used to find regions of\nrapid intensity change. It is particularly effective for detecting edges\nand fine details, though it is highly sensitive to noise.",
        },
        CommandMeta {
            id: 28,
            name: "Laplacian of Gaussian",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Enhances spots of one size: keeps the details of a spot's size and removes finer noise and coarser background and structures.",
            description: "[Laplacian of Gaussian] -> [Find Maxima] -> [Extract Objects]\n\nBright spots become positive peaks, dark spots negative ones, flat and\nevenly sloped background 0. Measure intensities on the original channel,\nnot on this image.",
        },
        CommandMeta {
            id: 29,
            name: "LoadAnnotatedObjects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Loads the hand-annotated objects of the image into the pipeline.",
            description: "Every loaded object gets a new object id, is marked as manually annotated\nand has its intensities measured on every channel - from there on it is\nhandled like any segmented object.",
        },
        CommandMeta {
            id: 30,
            name: "LoadChannel",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Loads an image channel as the image the following steps work on.",
            description: "Replaces the current image. Use it as the first step of a pipeline\nwithout an image source, or to switch channels within a pipeline - e.g.\na module that detects nuclei in one channel and cells in another.\n\nProjection: Auto loads the channel as the project's z-stack setting does.\nAny other choice loads it with its own z-projection, or one z-plane (None).\nUse it with a project that analyzes one projection or one plane: if the project analyzes the z-planes one by one, the pipeline runs once per plane on the same image and its objects repeat for every plane.\nObjects found on another projection are still drawn over the project's image, and annotations are matched to the project's z-planes.",
        },
        CommandMeta {
            id: 31,
            name: "Measure Filament Tree",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Per traced segment (Trace Filaments) its branch level, Strahler order, path distance from the soma to its far end, length and straightness; per neuron (on its soma) the total length, the primary neurites, branch points and tips, the highest branch level and the longest path.",
            description: "Lengths in pixels.\n\n[Trace Filaments] -> [Measure Filament Tree]",
        },
        CommandMeta {
            id: 32,
            name: "Measure Image Area Occupied",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures how much of the image the objects of a class cover.",
            description: "The area in pixels and µm² (with a known pixel size) and the part of the\nimage (0..1). Where objects overlap, the area counts once.",
        },
        CommandMeta {
            id: 33,
            name: "Measure Image Colocalization",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures how two channels go together over the whole image - colocalization of the whole image as one region.",
            description: "Pearson (-1 to 1) uses every pixel. Manders M1 is the part of channel\nA's intensity where channel B is bright too (M2 the other way round),\n\"bright\" meaning above the threshold - a percentage of the channel's\nmaximum, or Costes' automatic threshold. The overlap coefficient, K1/K2\nand RWC (Manders weighted by how similar the two pixels' ranks are) use\nthe same pixels.",
        },
        CommandMeta {
            id: 34,
            name: "Measure Image Intensity",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures the brightness of a channel across the whole image.",
            description: "Total, mean, standard deviation, minimum, maximum, median, lower and\nupper quartile and median absolute deviation - in gray values, like the\nobjects' intensities. It uses every pixel of the image, the background\ntoo.",
        },
        CommandMeta {
            id: 35,
            name: "Measure Image Quality",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures how usable a channel of the image is: sharp, not noisy, not overexposed.",
            description: "Focus score (the variance over the mean - low: blurry), power log-log\nslope (how fast fine detail fades - more negative: blurrier), the\npercent of pixels at the image's maximum and minimum (high: saturated or\nclipped) - all by their standard definitions - and the noise (σ in gray\nvalues, Immerkær's estimate). Use them with \"Exclude Image\" to leave bad\nimages out of the results.",
        },
        CommandMeta {
            id: 36,
            name: "Measure Image Texture",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures the texture of a channel over the whole image - Haralick's features of the gray-level co-occurrence matrix, per image.",
            description: "The pixel pairs the scale apart in a direction say how the gray levels\ngo together: e.g. contrast is high where neighbours differ a lot, the\nangular second moment where few pairs repeat over and over (smooth or\nregular), entropy where the pairs are all different.",
        },
        CommandMeta {
            id: 37,
            name: "Measure Object Colocalization",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures how two channels go together in each object of a class - colocalization of every object as its own region.",
            description: "The values of Measure Image Colocalization (but the slope) of the\nobject's pixels: the threshold is a percentage of the object's maximum,\nRWC ranks the values of all the objects, and Costes uses the whole\nimage's Costes thresholds.",
        },
        CommandMeta {
            id: 38,
            name: "Measure Object Distance To Parent",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Each child's distance to its parent of a class (linked by Relate Objects): centre to centre, and from its centre to the parent's edge.",
            description: "A child without a parent of the class has no value.",
        },
        CommandMeta {
            id: 39,
            name: "Measure Object Neighbors",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "For each object: its neighbours, how much of its outline touches them, and its first and second closest object.",
            description: "The closest objects are by the distance between the centres; each\ndistance names the object it is to. \"Percent touching\" is the part of\nthe object's outline pixels within the distance (+ ½ px) of a neighbour.",
        },
        CommandMeta {
            id: 40,
            name: "Measure Object Shape",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "For each object: its convex area and solidity (the convex area counts the pixels whose centre lies in the convex hull, so a convex object has a solidity of exactly 1; solidity = area / convex area), its Euler number (1 - holes, 8-connected) and its radii (the distance of its pixels to the nearest pixel outside it: maximum, mean, median).",
            description: "",
        },
        CommandMeta {
            id: 41,
            name: "Measure Object Sholl",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Sholl analysis of skeletons: circles around a centre (the soma) at a fixed step, the skeleton's crossings per circle (a profile - the curve over the radius) and its summary: the most crossings, the critical and the enclosing radius, the mean crossings and the Sholl regression coefficient.",
            description: "Radii in pixels.\n\n[Skeletonize Objects] -> [Relate Objects (skeletons to somata)] -> [Measure Object Sholl]",
        },
        CommandMeta {
            id: 42,
            name: "Measure Object Skeleton",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "For each skeleton (Skeletonize Objects): its total length, the longest path through it, its end points, branch points and segments (the lines between them), their mean length and straightness (the straight distance between a segment's ends / its length; loops don't count) and, with \"Diameter from\", the mean diameter of the object it was made of along it.",
            description: "Lengths in pixels.\n\n[Skeletonize Objects] -> [Relate Objects] -> [Measure Object Skeleton]",
        },
        CommandMeta {
            id: 43,
            name: "Measure Object Texture",
            category: CommandCategory::Measure,
            categories: &[CommandCategory::Measure],
            summary: "Measures the texture of a channel in each object of a class - Haralick's features of the gray-level co-occurrence matrix, per object.",
            description: "The same values as Measure Image Texture, of the object's pixels only.",
        },
        CommandMeta {
            id: 44,
            name: "Measure Track Motion",
            category: CommandCategory::Dataset,
            categories: &[CommandCategory::Dataset],
            summary: "How each track moved: path, displacement, the CASA speeds and ratios (VCL, VSL, VAP, LIN, STR, WOB, ALH, BCF), turning angle and mean squared displacement (α, D) - per track, in pixels and time points.",
            description: "[Track LAP / Kalman / ...] -> [Measure Track Motion]\n\nWith a drift reference (objects that don't swim, e.g. immotile cells or\nbeads, tracked too) the drift of the image is taken away first: the\nmedian step of the reference tracks from one time point to the next.",
        },
        CommandMeta {
            id: 45,
            name: "MedianSubtract",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A background subtraction filter that uses a median rank operator.",
            description: "This algorithm is highly effective for removing large-scale background\nvariations while preserving small, high-contrast features. It works by\nestimating the background as the median intensity within a local radius.",
        },
        CommandMeta {
            id: 46,
            name: "MorphologicalCommand",
            category: CommandCategory::Preprocess,
            categories: &[
                CommandCategory::Preprocess,
                CommandCategory::InstanceSegmentation,
            ],
            summary: "A filter that applies mathematical morphology to an image.",
            description: "Morphological operations use a structuring element (kernel) to probe\nand modify the shapes within an image: a disk, ellipse, square,\nrectangle, diamond, octagon, star, cross or a line (horizontal,\nvertical, diagonal), sized by a radius or by a width and height. E.g. a\nClose with a horizontal line joins the bands of a row into one region,\nan Open with a vertical one keeps only tall structures.\n\nIts place in the pipeline decides what it works on: before a\nsegmentation on the image, after one (e.g. a Threshold) on the\nsegmentation mask - every class transformed as its own mask: classes grow\ninto background only (Dilate) and touching classes shrink away from each\nother equally (Erode), whatever their class numbers.\n\nPixels outside the image are ignored: nothing darkens or shrinks from\nthe image border. Close (and Black top-hat) therefore also fills a gap\nbetween an object and the border that is narrower than half the kernel.",
        },
        CommandMeta {
            id: 47,
            name: "ObjectMath",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Computes a boolean set operation between two object classes, object pair by object pair.",
            description: "When more than one `other_class` object overlaps a given input object, all of them\nare unioned into a single \"B\" before the operation is applied, so the result\ndoesn't depend on the order they'd otherwise be combined in.",
        },
        CommandMeta {
            id: 48,
            name: "AI Pixel Classifier",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Segments the image with a pixel classifier trained in the AI training dialog.",
            description: "[Preprocessing] -> [Pixel classifier] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]\n\nTrain a classifier in EVAnalyzer's AI training dialog from your annotated objects; the training saves it as an `.evamodel` file, which this step applies.\nThe classifier assigns every pixel of the image to a class, producing a segmented image.\nThe segmentation mapping translates the model's classes into this project's segmentation classes.\n\nUse a pixel classifier in place of a threshold step.\nLike a threshold, it is usually followed by a Connected Components step and then an Extract Objects step.",
        },
        CommandMeta {
            id: 49,
            name: "Propagation",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Grows a region around each seed object through a channel.",
            description: "E.g. a cell around its nucleus through the cell stain: every pixel goes\nto the seed it is reached from at the lowest cost, a step costing more\nthe more the stain's brightness changes - so neighbouring cells meet\nwhere the stain is dim, not halfway between their nuclei. Each region\nkeeps its seed's pixels (Relate Objects links it to its seed).",
        },
        CommandMeta {
            id: 50,
            name: "RankFilter",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A filter that transforms pixels based on the statistical rank of their neighbors.",
            description: "Rank filters are non-linear operators used for noise reduction,\nmorphological operations, and feature enhancement.\n\nThis algorithm sorts (ranks) all pixel values within a local neighborhood\nwindow and assigns a specific percentile value to the center pixel. By selecting\ndifferent ranks, it acts as a configurable operator: the minimum rank performs\nerosion, the maximum rank performs dilation, and the median rank (50th percentile)\nprovides highly effective impulse noise suppression while preserving sharp structural edges.",
        },
        CommandMeta {
            id: 51,
            name: "Relate Objects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Links objects to the objects they belong to: each child (e.g. a spot) gets at most one parent of each parent class (e.g. its cell).",
            description: "The results then give per parent the number of its children and the\nmean, median, ... of their measurements, and the parent's values next to\neach child. A child already linked to a parent of one of these classes\nis linked anew - or unlinked when no parent matches.",
        },
        CommandMeta {
            id: 52,
            name: "Rolling Ball",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Removes non-uniform background illumination by calculating a local intensity baseline.",
            description: "This algorithm models the image as a 3D intensity landscape and conceptually rolls\na sphere of a user-defined radius underneath it. The ball cannot penetrate narrow\nintensity peaks (true signal objects) but follows the sweeping, lower-frequency\ncurves of background variations. The path traced by the ball establishes a local\nbaseline map that is subtracted from the original image to isolate foreground features.",
        },
        CommandMeta {
            id: 53,
            name: "SaveImage",
            category: CommandCategory::Utility,
            categories: &[CommandCategory::Utility],
            summary: "A command that exports the current image to a persistent file on disk.",
            description: "This is a **transparent command**: it does not modify the image data in the\npipeline context, nor does it perform a buffer swap. It acts as a tap\nto view the state of the image at a specific point in the pipeline.",
        },
        CommandMeta {
            id: 54,
            name: "Script",
            category: CommandCategory::Utility,
            categories: &[CommandCategory::Utility],
            summary: "Builds a part of the pipeline with a Python script.",
            description: "The script runs once, before any image is opened, and its commands\n(`eva.gaussian_blur(kernel_size=5)`) take the step's place in the\npipeline - with the loops, conditions and calculations of Python around\nthem, and the step's own settings (`size = eva.param(5)`). They run as\nfast as the same steps. An image stands for what a command makes of it;\nits pixels and what is measured on it aren't known to the script.",
        },
        CommandMeta {
            id: 55,
            name: "Skeletonize Objects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Reduces each object to its 1-pixel-wide centre line (skeleton), for filament analysis (neurites, vessels, fibres).",
            description: "[Threshold] -> [Extract Objects] -> [Skeletonize Objects] -> [Relate Objects] -> [Measure Object Skeleton]\n\nEach object of the input class gets one skeleton object; branch points\nand end points can become 1-pixel objects of their own classes. Spurs\nshorter than the minimum branch length are pruned. The input objects\nstay as they are; link skeletons and points to them with Relate Objects.",
        },
        CommandMeta {
            id: 56,
            name: "AI SpotNet Spot Detection",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Spot detection with a SpotNet model trained in EVAnalyzer (`.safetensors`): a small network that gives every pixel the probability of being a spot's centre; the map's peaks above `threshold` become one-pixel objects, one per spot - also for touching spots, which a threshold would merge.",
            description: "The spots are found in the pipeline's image. A model trained with a\nreference channel (a channel showing only the structures spots must not\nbe found on, e.g. serum) gets that channel too and compares the two\nitself - tolerant to channels a few pixels apart. Runs on a GPU when\nthere is one, else on the CPU.",
        },
        CommandMeta {
            id: 57,
            name: "AI Stardist Segmentation",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Instance segmentation with a pretrained StarDist 2D model, from an EVAnalyzer model file (`.safetensors`, converted once from StarDist's own, e.g. `2D_versatile_fluo` - `crates/nn`).",
            description: "For each grid cell the model gives the probability of an object's centre\nand the distances to its boundary along `n_rays` equally spaced angles\n(StarDist's star-convex polygons). On a grid coarser than the pixels the\npolygons are scaled back to the image.\n\nPer grid cell candidates above `probability_threshold` are converted to\nstar-convex polygons, then greedily filtered with non-maximum suppression\n(polygons whose pixel-overlap ratio with a higher-scoring candidate exceeds\n`nms_threshold` are discarded) before being rasterized into the pipeline's\nsegmentation and instance maps. Runs on a GPU when there is one\n(convolutions in half precision there), else on the CPU.",
        },
        CommandMeta {
            id: 58,
            name: "StructureTensor",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Analyzes local image texture, directional orientation, and corner features using a second-moment matrix.",
            description: "This algorithm summarizes the predominant directions of the image gradient within a local\nneighborhood, smoothing the structural data with a Gaussian window. By evaluating the\neigenvalues of the resulting matrix tensor, it distinguishes between flat areas (both eigenvalues\nnear zero), straight linear boundaries (one dominant eigenvalue indicating structural direction),\nand complex corners or intersections (two large eigenvalues).",
        },
        CommandMeta {
            id: 59,
            name: "Subtract Reference Channel",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Removes a signal from the image with a channel that shows only that signal (the reference) - e.g. serum filaments or autofluorescence in an EV spot channel: `residual = S − (a · align(T) + b)`.",
            description: "The scale `a`, the offset `b` and the shift are set by hand or estimated from the image. Typically the first step of a pipeline, before the spot detection.\n\n**Order:** camera offset → background (both channels) → alignment (the\nreference shifted onto the target - before the fit: a wrong shift gives\na wrong `a` and leaves a relief) → extra blur of the sharper channel (set\nby hand or estimated per image, see `Sharpness`) →\nthe same smoothing of both (unsmoothed, noise in the reference biases\n`a` low) → factor → subtraction (by default only where the reference is\nbrighter than its background).\n\n**Assumption:** estimating the factor from the image assumes the target's\nown signal is not correlated with the reference. If it binds the\nreference structure (e.g. a protein on the filaments), use a Fixed\nfactor measured on single-stain controls.\n\n**Reading the residual:** a relief (bright on one side, dark on the\nother) → alignment. A bright centre line with dark sides → raise the\ntarget's extra blur; a dark centre line with bright sides → raise the\nreference's. The whole structure too bright or too dark → Factor scale.\n\n**Spot detection afterwards:** leftovers of the structure that one\nfactor can't remove (e.g. channels focused differently) and the higher\nphoton noise of bright regions look like spots to a global cut-off.\nOutput Significance divides the residual by its local noise, so a\ncut-off (e.g. 5 in a threshold) means the same everywhere.\n\nMeasures per image: the factor, offset, shift, alignment quality, R²,\nthe parts of fit and saturated pixels, whether a fallback was used (for\nthe shift or the factor) and with Sharpness Auto the extra blurs used (on an image split into tiles: the median over the\ntiles). Exclude\nImage can leave images out by them - e.g. \"Fallback used\" above 0.5.\n\nRuns per tile, the whole image up to 4096 px: on a larger image each\ntile has its own estimates for now (Image scope logs a warning), and the\nshift pads the tile borders with their edge pixels (no overlap with the\nneighbouring tiles).\n\nThe EV-in-serum assay - spots in the current image, the serum channel 4,\neverything else at its default:",
        },
        CommandMeta {
            id: 60,
            name: "Threshold",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "A filter that segments an image into discrete classes based on intensity.",
            description: "This supports \"Multi-Otsu\" style behavior by allowing several\nthresholds. Each pixel is evaluated against them to determine which\nsegmentation class it belongs to.\n\nMeasures per image the lower threshold each entry used - computed by an\nautomatic method or set by hand, in the entry's unit - so images whose\nthreshold is off can be found (and left out with Exclude Image). On an\nimage split into tiles: the median over the tiles.",
        },
        CommandMeta {
            id: 61,
            name: "Trace Filaments",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Traces each neuron as a tree from its soma to its tips (the end points of Skeletonize Objects) along the cheapest paths - bridging dim gaps and giving each tip to the soma reaching it most cheaply - and splits it into segments at its branch points.",
            description: "[Skeletonize Objects (end points)] -> [Trace Filaments] -> [Measure Filament Tree]\n\nEach segment is a 1-pixel-wide object of the output class, linked to the\nnext segment towards the soma (a root segment: none) and to its soma.",
        },
        CommandMeta {
            id: 62,
            name: "Track Kalman",
            category: CommandCategory::Dataset,
            categories: &[CommandCategory::Dataset],
            summary: "Links objects into tracks by the globally best assignment, predicting each track's next position from its velocity (directed motion).",
            description: "Objects of `object_class` in two consecutive frames of the same image and\nz-plane are linked so that the sum of the squared distances to the\npredicted positions is smallest, each object once. Each track's velocity\nis followed by a Kalman filter. Then track ends are linked to starts up\nto `max_gap_frames` later, and - if switched on - track ends into other\ntracks (merge) and starts out of them (split), as in Track LAP.",
        },
        CommandMeta {
            id: 63,
            name: "Track LAP",
            category: CommandCategory::Dataset,
            categories: &[CommandCategory::Dataset],
            summary: "Links objects into tracks by the globally best assignment, for objects moving at random (Brownian motion).",
            description: "Objects of `object_class` in two consecutive frames of the same image and\nz-plane are linked so that the sum of the squared distances is smallest,\neach object once (Jaqaman et al., 2008). Then track ends are linked to\nstarts up to `max_gap_frames` later (an object missed by the\nsegmentation), and - if switched on - track ends into other tracks\n(merge) and starts out of them (split). A merge or split starts new\ntracks, with the old ones as parents.",
        },
        CommandMeta {
            id: 64,
            name: "TrackNearestNeighbor",
            category: CommandCategory::Dataset,
            categories: &[CommandCategory::Dataset],
            summary: "Links each object to the nearest one in the next frame.",
            description: "Objects of `object_class` in two consecutive frames of the same image and\nz-plane are linked closest pair first, each object once, if they are at\nmost `max_distance` apart. Every object gets a track id; one that can't\nbe linked starts a new track.",
        },
        CommandMeta {
            id: 65,
            name: "Track Overlap",
            category: CommandCategory::Dataset,
            categories: &[CommandCategory::Dataset],
            summary: "Links objects into tracks by the globally best assignment of overlapping masks.",
            description: "Objects of `object_class` in two consecutive frames of the same image and\nz-plane are linked so that they overlap the most in total, each object\nonce - two objects can be linked if their intersection over union is\nat least `min_overlap`. Then track ends are linked to starts up to\n`max_gap_frames` later, and - if switched on - track ends into other\ntracks (merge) and starts out of them (split). A merge or split starts\nnew tracks, with the old ones as parents.",
        },
        CommandMeta {
            id: 66,
            name: "TransformObjects",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Transforms given ROIs and either replaces the old ones or creates new ones.",
            description: "This command applies a geometric transform (scale, circle, fitted ellipse) to every object\ncarrying `input_class`. The transformed shape keeps the original object's bounding-box center.\nIf `output_class` is unset (or equal to `input_class`) the input object is replaced in place;\notherwise a new object carrying `output_class` is created alongside the untouched input object.\n\nA transformed shape with no pixels left (e.g. `Shrink` by more than the object's own\nsize) is not an object: no new object is created, and in place the input object is removed.",
        },
        CommandMeta {
            id: 67,
            name: "Translate Image",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Shifts the image by a fraction of a pixel; it keeps its size.",
            description: "Positive `dy` moves the content down, positive `dx` to the right:\n`output(y, x) = input(y − dy, x − dx)` - as `scipy.ndimage.shift`, so\nshifts measured in Python can be used as they are. The strip the shift\nempties at the edge is filled as set under Padding. A volume is shifted\nplane by plane; a colour image the same in every colour.\n\nCubic is Keys' cubic convolution with a = −0.5 (Catmull-Rom). Whole-pixel\nshifts copy the pixels, whatever the interpolation. Label images can\nonly be shifted with Nearest.\n\nRuns per tile: on an image split into tiles (larger than 4096 px) the\npadding also fills the strip at the inner tile borders - as wide as the\nshift.\n\nA fixed channel shift as a step of a module:",
        },
        CommandMeta {
            id: 68,
            name: "AI UNet Segmentation",
            category: CommandCategory::Segment,
            categories: &[CommandCategory::Segment],
            summary: "Semantic segmentation with a pretrained U-Net (torch-em `UNet2d`, the architecture of bioimage.io's U-Nets), from an EVAnalyzer model file (`.safetensors`, converted once from the original - `crates/nn`).",
            description: "The model gives one or more channels per pixel: with one, its\nforeground probability; with more, `output_mode` and `foreground_channel`\ndecide how the foreground probability is taken. The model file says\nwhether the image is normalized first (zero mean, unit variance). Runs on\na GPU when there is one (convolutions in half precision there), else on\nthe CPU.\n\nAny tile size works: the tile is mirror-padded to the network's multiple\n(16 for depth 4) plus a 16 px border (context for the pixels at the tile\nedge, the \"halo\" bioimage.io models declare), and the prediction is\ncropped back to the tile.",
        },
        CommandMeta {
            id: 69,
            name: "Vesselness",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Highlights lines (fibres, neurites, vessels) of the given widths, so a threshold segments them (Frangi vesselness).",
            description: "[Vesselness] -> [Threshold] -> [Connected Components] -> [Extract Objects] -> [Skeletonize Objects]\n\nThe result is 0..1: high in the middle of a line, low for the\nbackground, blobs and flat areas.",
        },
        CommandMeta {
            id: 70,
            name: "Voronoi",
            category: CommandCategory::Object,
            categories: &[CommandCategory::Object],
            summary: "Computes a Voronoi tessellation from segmented seed objects.",
            description: "Each seed center expands outward until it reaches another region, the optional mask\nboundary, or the maximum radius. The resulting areas are stored as new ROIs labeled\nwith `output_class` and linked to their originating center object.",
        },
        CommandMeta {
            id: 71,
            name: "Watershed",
            category: CommandCategory::InstanceSegmentation,
            categories: &[CommandCategory::InstanceSegmentation],
            summary: "A morphological segmentation algorithm that splits touching objects using distance topography.",
            description: "[Preprocessing] -> [Segment/Threshold] -> [Fill Holes] -> [Connected Components] -> [Watershed] -> [Extract Objects]\n\nThis is a faithful port of ImageJ's `Process > Binary > Watershed`\n(`MaximumFinder` applied to the Euclidean distance map). Touching objects that\n`ConnectedComponents` merged into a single blob are split at their \"necks\":\nthe distance map's local maxima are the seeds, maxima protruding less than\n`maximum_finder_tolerance` above the ridge connecting them to a higher maximum\nare merged, and a constrained flood draws 1-pixel watershed lines between the\nsurviving basins. The split blob is then re-labeled into separate instances.",
        },
        CommandMeta {
            id: 72,
            name: "Wavelet Spots",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "Enhances spots by combining several levels of detail: keeps what stands out of the noise at each level from `first_level` to `levels`.",
            description: "[Wavelet Spots] -> [Find Maxima] -> [Extract Objects]\n\nThe result is positive at bright spots and exactly 0 everywhere else\n(background, dark spots, what stands out at one level only). With output\nProduct it is the paper's multiscale product: the image's intensities to\nthe power of the number of combined levels, so a manual cut-off in Find\nMaxima is the paper's detection level in these units. With output\nIntensity it is in the image's units. Measure intensities on the\noriginal channel, not on this image.",
        },
        CommandMeta {
            id: 73,
            name: "WeightedDeviation",
            category: CommandCategory::Preprocess,
            categories: &[CommandCategory::Preprocess],
            summary: "A filter that computes the Gaussian-weighted standard deviation of a local neighborhood.",
            description: "Unlike a standard deviation filter which treats all pixels in a window equally,\nthe Weighted Deviation uses a Gaussian kernel to give more importance to\npixels closer to the center. This is particularly effective for edge-preserving\nnoise analysis and local contrast enhancement.\n\nThis algorithm evaluates local variance by calculating two distinct Gaussian-blurred\nbaselines across the image: the weighted average of the pixel intensities, and the\nweighted average of the squared intensities. By subtracting the squared mean from\nthe mean of squares, it yields a localized, smooth statistical variance map that\nhighlights micro-textures and subtle surface boundaries without producing blocky artifacts.",
        },
    ]
}

#[allow(dead_code)]
pub fn default_command(id: i32) -> Option<PipelineCommand> {
    match id {
        0 => Some(PipelineCommand::AiObjectClassifier(
            AiObjectClassifierSettings::default(),
        )),
        1 => Some(PipelineCommand::Bandpass(BandpassSettings::default())),
        2 => Some(PipelineCommand::Blur(BlurSettings::default())),
        3 => Some(PipelineCommand::Cellpose(CellposeSettings::default())),
        4 => Some(PipelineCommand::ClassifyObjects(
            ClassifyObjectsSettings::default(),
        )),
        5 => Some(PipelineCommand::ColocalizeObjects(
            ColocalizeObjectsSettings::default(),
        )),
        6 => Some(PipelineCommand::ColorDeconvolution(
            ColorDeconvolutionSettings::default(),
        )),
        7 => Some(PipelineCommand::ColorFilterCommand(
            ColorFilterCommandSettings::default(),
        )),
        8 => Some(PipelineCommand::ColorToGrayscale(
            ColorToGrayscaleSettings::default(),
        )),
        9 => Some(PipelineCommand::ConnectedComponents(
            ConnectedComponentsSettings::default(),
        )),
        10 => Some(PipelineCommand::DifferenceOfGaussians(
            DifferenceOfGaussiansSettings::default(),
        )),
        11 => Some(PipelineCommand::DistanceTransform(
            DistanceTransformSettings::default(),
        )),
        12 => Some(PipelineCommand::EdgeDetectionCanny(
            EdgeDetectionCannySettings::default(),
        )),
        13 => Some(PipelineCommand::EdgeDetectionSobel(
            EdgeDetectionSobelSettings::default(),
        )),
        14 => Some(PipelineCommand::EnhanceContrast(
            EnhanceContrastSettings::default(),
        )),
        15 => Some(PipelineCommand::ExcludeImage(
            ExcludeImageSettings::default(),
        )),
        16 => Some(PipelineCommand::ExtractObjects(
            ExtractObjectsSettings::default(),
        )),
        17 => Some(PipelineCommand::FillHoles(FillHolesSettings::default())),
        18 => Some(PipelineCommand::FillObjectHoles(
            FillObjectHolesSettings::default(),
        )),
        19 => Some(PipelineCommand::FindMaxima(FindMaximaSettings::default())),
        20 => Some(PipelineCommand::GaussianBlur(
            GaussianBlurSettings::default(),
        )),
        21 => Some(PipelineCommand::GrowRegions(GrowRegionsSettings::default())),
        22 => Some(PipelineCommand::Hessian(HessianSettings::default())),
        23 => Some(PipelineCommand::IlluminationCorrection(
            IlluminationCorrectionSettings::default(),
        )),
        24 => Some(PipelineCommand::ImageCache(ImageCacheSettings::default())),
        25 => Some(PipelineCommand::ImageMath(ImageMathSettings::default())),
        26 => Some(PipelineCommand::IntensityTransformation(
            IntensityTransformationSettings::default(),
        )),
        27 => Some(PipelineCommand::Laplacian(LaplacianSettings::default())),
        28 => Some(PipelineCommand::LaplacianOfGaussian(
            LaplacianOfGaussianSettings::default(),
        )),
        29 => Some(PipelineCommand::LoadAnnotatedObjects(
            LoadAnnotatedObjectsSettings::default(),
        )),
        30 => Some(PipelineCommand::LoadChannel(LoadChannelSettings::default())),
        31 => Some(PipelineCommand::MeasureFilamentTree(
            MeasureFilamentTreeSettings::default(),
        )),
        32 => Some(PipelineCommand::MeasureImageAreaOccupied(
            MeasureImageAreaOccupiedSettings::default(),
        )),
        33 => Some(PipelineCommand::MeasureImageColocalization(
            MeasureImageColocalizationSettings::default(),
        )),
        34 => Some(PipelineCommand::MeasureImageIntensity(
            MeasureImageIntensitySettings::default(),
        )),
        35 => Some(PipelineCommand::MeasureImageQuality(
            MeasureImageQualitySettings::default(),
        )),
        36 => Some(PipelineCommand::MeasureImageTexture(
            MeasureImageTextureSettings::default(),
        )),
        37 => Some(PipelineCommand::MeasureObjectColocalization(
            MeasureObjectColocalizationSettings::default(),
        )),
        38 => Some(PipelineCommand::MeasureObjectDistanceToParent(
            MeasureObjectDistanceToParentSettings::default(),
        )),
        39 => Some(PipelineCommand::MeasureObjectNeighbors(
            MeasureObjectNeighborsSettings::default(),
        )),
        40 => Some(PipelineCommand::MeasureObjectShape(
            MeasureObjectShapeSettings::default(),
        )),
        41 => Some(PipelineCommand::MeasureObjectSholl(
            MeasureObjectShollSettings::default(),
        )),
        42 => Some(PipelineCommand::MeasureObjectSkeleton(
            MeasureObjectSkeletonSettings::default(),
        )),
        43 => Some(PipelineCommand::MeasureObjectTexture(
            MeasureObjectTextureSettings::default(),
        )),
        44 => Some(PipelineCommand::MeasureTrackMotion(
            MeasureTrackMotionSettings::default(),
        )),
        45 => Some(PipelineCommand::MedianSubtract(
            MedianSubtractSettings::default(),
        )),
        46 => Some(PipelineCommand::MorphologicalCommand(
            MorphologicalCommandSettings::default(),
        )),
        47 => Some(PipelineCommand::ObjectMath(ObjectMathSettings::default())),
        48 => Some(PipelineCommand::PixelClassifier(
            PixelClassifierSettings::default(),
        )),
        49 => Some(PipelineCommand::Propagation(PropagationSettings::default())),
        50 => Some(PipelineCommand::RankFilter(RankFilterSettings::default())),
        51 => Some(PipelineCommand::RelateObjects(
            RelateObjectsSettings::default(),
        )),
        52 => Some(PipelineCommand::RollingBall(RollingBallSettings::default())),
        53 => Some(PipelineCommand::SaveImage(SaveImageSettings::default())),
        54 => Some(PipelineCommand::Script(ScriptSettings::default())),
        55 => Some(PipelineCommand::SkeletonizeObjects(
            SkeletonizeObjectsSettings::default(),
        )),
        56 => Some(PipelineCommand::Spotnet(SpotnetSettings::default())),
        57 => Some(PipelineCommand::Stardist(StardistSettings::default())),
        58 => Some(PipelineCommand::StructureTensor(
            StructureTensorSettings::default(),
        )),
        59 => Some(PipelineCommand::SubtractReferenceChannel(
            SubtractReferenceChannelSettings::default(),
        )),
        60 => Some(PipelineCommand::Threshold(ThresholdSettings::default())),
        61 => Some(PipelineCommand::TraceFilaments(
            TraceFilamentsSettings::default(),
        )),
        62 => Some(PipelineCommand::TrackKalman(TrackKalmanSettings::default())),
        63 => Some(PipelineCommand::TrackLap(TrackLapSettings::default())),
        64 => Some(PipelineCommand::TrackNearestNeighbor(
            TrackNearestNeighborSettings::default(),
        )),
        65 => Some(PipelineCommand::TrackOverlap(
            TrackOverlapSettings::default(),
        )),
        66 => Some(PipelineCommand::TransformObjects(
            TransformObjectsSettings::default(),
        )),
        67 => Some(PipelineCommand::TranslateImage(
            TranslateImageSettings::default(),
        )),
        68 => Some(PipelineCommand::UNet(UNetSettings::default())),
        69 => Some(PipelineCommand::Vesselness(VesselnessSettings::default())),
        70 => Some(PipelineCommand::Voronoi(VoronoiSettings::default())),
        71 => Some(PipelineCommand::Watershed(WatershedSettings::default())),
        72 => Some(PipelineCommand::WaveletSpots(
            WaveletSpotsSettings::default(),
        )),
        73 => Some(PipelineCommand::WeightedDeviation(
            WeightedDeviationSettings::default(),
        )),
        _ => None,
    }
}

#[allow(dead_code)]
impl PipelineCommand {
    /// Stable snake_case name of every command, as used by scripts; the
    /// serialized `type` tag is the same name upper-cased.
    pub const KEYS: &'static [&'static str] = &[
        "ai_object_classifier",
        "bandpass",
        "blur",
        "cellpose",
        "classify_objects",
        "colocalize_objects",
        "color_deconvolution",
        "color_filter_command",
        "color_to_grayscale",
        "connected_components",
        "difference_of_gaussians",
        "distance_transform",
        "edge_detection_canny",
        "edge_detection_sobel",
        "enhance_contrast",
        "exclude_image",
        "extract_objects",
        "fill_holes",
        "fill_object_holes",
        "find_maxima",
        "gaussian_blur",
        "grow_regions",
        "hessian",
        "illumination_correction",
        "image_cache",
        "image_math",
        "intensity_transformation",
        "laplacian",
        "laplacian_of_gaussian",
        "load_annotated_objects",
        "load_channel",
        "measure_filament_tree",
        "measure_image_area_occupied",
        "measure_image_colocalization",
        "measure_image_intensity",
        "measure_image_quality",
        "measure_image_texture",
        "measure_object_colocalization",
        "measure_object_distance_to_parent",
        "measure_object_neighbors",
        "measure_object_shape",
        "measure_object_sholl",
        "measure_object_skeleton",
        "measure_object_texture",
        "measure_track_motion",
        "median_subtract",
        "morphological_command",
        "object_math",
        "pixel_classifier",
        "propagation",
        "rank_filter",
        "relate_objects",
        "rolling_ball",
        "save_image",
        "script",
        "skeletonize_objects",
        "spotnet",
        "stardist",
        "structure_tensor",
        "subtract_reference_channel",
        "threshold",
        "trace_filaments",
        "track_kalman",
        "track_lap",
        "track_nearest_neighbor",
        "track_overlap",
        "transform_objects",
        "translate_image",
        "u_net",
        "vesselness",
        "voronoi",
        "watershed",
        "wavelet_spots",
        "weighted_deviation",
    ];

    /// This command's entry in [`Self::KEYS`].
    pub fn key(&self) -> &'static str {
        match self {
            Self::AiObjectClassifier(_) => "ai_object_classifier",
            Self::Bandpass(_) => "bandpass",
            Self::Blur(_) => "blur",
            Self::Cellpose(_) => "cellpose",
            Self::ClassifyObjects(_) => "classify_objects",
            Self::ColocalizeObjects(_) => "colocalize_objects",
            Self::ColorDeconvolution(_) => "color_deconvolution",
            Self::ColorFilterCommand(_) => "color_filter_command",
            Self::ColorToGrayscale(_) => "color_to_grayscale",
            Self::ConnectedComponents(_) => "connected_components",
            Self::DifferenceOfGaussians(_) => "difference_of_gaussians",
            Self::DistanceTransform(_) => "distance_transform",
            Self::EdgeDetectionCanny(_) => "edge_detection_canny",
            Self::EdgeDetectionSobel(_) => "edge_detection_sobel",
            Self::EnhanceContrast(_) => "enhance_contrast",
            Self::ExcludeImage(_) => "exclude_image",
            Self::ExtractObjects(_) => "extract_objects",
            Self::FillHoles(_) => "fill_holes",
            Self::FillObjectHoles(_) => "fill_object_holes",
            Self::FindMaxima(_) => "find_maxima",
            Self::GaussianBlur(_) => "gaussian_blur",
            Self::GrowRegions(_) => "grow_regions",
            Self::Hessian(_) => "hessian",
            Self::IlluminationCorrection(_) => "illumination_correction",
            Self::ImageCache(_) => "image_cache",
            Self::ImageMath(_) => "image_math",
            Self::IntensityTransformation(_) => "intensity_transformation",
            Self::Laplacian(_) => "laplacian",
            Self::LaplacianOfGaussian(_) => "laplacian_of_gaussian",
            Self::LoadAnnotatedObjects(_) => "load_annotated_objects",
            Self::LoadChannel(_) => "load_channel",
            Self::MeasureFilamentTree(_) => "measure_filament_tree",
            Self::MeasureImageAreaOccupied(_) => "measure_image_area_occupied",
            Self::MeasureImageColocalization(_) => "measure_image_colocalization",
            Self::MeasureImageIntensity(_) => "measure_image_intensity",
            Self::MeasureImageQuality(_) => "measure_image_quality",
            Self::MeasureImageTexture(_) => "measure_image_texture",
            Self::MeasureObjectColocalization(_) => "measure_object_colocalization",
            Self::MeasureObjectDistanceToParent(_) => "measure_object_distance_to_parent",
            Self::MeasureObjectNeighbors(_) => "measure_object_neighbors",
            Self::MeasureObjectShape(_) => "measure_object_shape",
            Self::MeasureObjectSholl(_) => "measure_object_sholl",
            Self::MeasureObjectSkeleton(_) => "measure_object_skeleton",
            Self::MeasureObjectTexture(_) => "measure_object_texture",
            Self::MeasureTrackMotion(_) => "measure_track_motion",
            Self::MedianSubtract(_) => "median_subtract",
            Self::MorphologicalCommand(_) => "morphological_command",
            Self::ObjectMath(_) => "object_math",
            Self::PixelClassifier(_) => "pixel_classifier",
            Self::Propagation(_) => "propagation",
            Self::RankFilter(_) => "rank_filter",
            Self::RelateObjects(_) => "relate_objects",
            Self::RollingBall(_) => "rolling_ball",
            Self::SaveImage(_) => "save_image",
            Self::Script(_) => "script",
            Self::SkeletonizeObjects(_) => "skeletonize_objects",
            Self::Spotnet(_) => "spotnet",
            Self::Stardist(_) => "stardist",
            Self::StructureTensor(_) => "structure_tensor",
            Self::SubtractReferenceChannel(_) => "subtract_reference_channel",
            Self::Threshold(_) => "threshold",
            Self::TraceFilaments(_) => "trace_filaments",
            Self::TrackKalman(_) => "track_kalman",
            Self::TrackLap(_) => "track_lap",
            Self::TrackNearestNeighbor(_) => "track_nearest_neighbor",
            Self::TrackOverlap(_) => "track_overlap",
            Self::TransformObjects(_) => "transform_objects",
            Self::TranslateImage(_) => "translate_image",
            Self::UNet(_) => "u_net",
            Self::Vesselness(_) => "vesselness",
            Self::Voronoi(_) => "voronoi",
            Self::Watershed(_) => "watershed",
            Self::WaveletSpots(_) => "wavelet_spots",
            Self::WeightedDeviation(_) => "weighted_deviation",
        }
    }

    /// The command named `key` (see [`Self::KEYS`]) with default settings.
    pub fn default_for_key(key: &str) -> Option<PipelineCommand> {
        match key {
            "ai_object_classifier" => Some(Self::AiObjectClassifier(
                AiObjectClassifierSettings::default(),
            )),
            "bandpass" => Some(Self::Bandpass(BandpassSettings::default())),
            "blur" => Some(Self::Blur(BlurSettings::default())),
            "cellpose" => Some(Self::Cellpose(CellposeSettings::default())),
            "classify_objects" => Some(Self::ClassifyObjects(ClassifyObjectsSettings::default())),
            "colocalize_objects" => {
                Some(Self::ColocalizeObjects(ColocalizeObjectsSettings::default()))
            }
            "color_deconvolution" => Some(Self::ColorDeconvolution(
                ColorDeconvolutionSettings::default(),
            )),
            "color_filter_command" => Some(Self::ColorFilterCommand(
                ColorFilterCommandSettings::default(),
            )),
            "color_to_grayscale" => {
                Some(Self::ColorToGrayscale(ColorToGrayscaleSettings::default()))
            }
            "connected_components" => Some(Self::ConnectedComponents(
                ConnectedComponentsSettings::default(),
            )),
            "difference_of_gaussians" => Some(Self::DifferenceOfGaussians(
                DifferenceOfGaussiansSettings::default(),
            )),
            "distance_transform" => {
                Some(Self::DistanceTransform(DistanceTransformSettings::default()))
            }
            "edge_detection_canny" => Some(Self::EdgeDetectionCanny(
                EdgeDetectionCannySettings::default(),
            )),
            "edge_detection_sobel" => Some(Self::EdgeDetectionSobel(
                EdgeDetectionSobelSettings::default(),
            )),
            "enhance_contrast" => Some(Self::EnhanceContrast(EnhanceContrastSettings::default())),
            "exclude_image" => Some(Self::ExcludeImage(ExcludeImageSettings::default())),
            "extract_objects" => Some(Self::ExtractObjects(ExtractObjectsSettings::default())),
            "fill_holes" => Some(Self::FillHoles(FillHolesSettings::default())),
            "fill_object_holes" => Some(Self::FillObjectHoles(FillObjectHolesSettings::default())),
            "find_maxima" => Some(Self::FindMaxima(FindMaximaSettings::default())),
            "gaussian_blur" => Some(Self::GaussianBlur(GaussianBlurSettings::default())),
            "grow_regions" => Some(Self::GrowRegions(GrowRegionsSettings::default())),
            "hessian" => Some(Self::Hessian(HessianSettings::default())),
            "illumination_correction" => Some(Self::IlluminationCorrection(
                IlluminationCorrectionSettings::default(),
            )),
            "image_cache" => Some(Self::ImageCache(ImageCacheSettings::default())),
            "image_math" => Some(Self::ImageMath(ImageMathSettings::default())),
            "intensity_transformation" => Some(Self::IntensityTransformation(
                IntensityTransformationSettings::default(),
            )),
            "laplacian" => Some(Self::Laplacian(LaplacianSettings::default())),
            "laplacian_of_gaussian" => Some(Self::LaplacianOfGaussian(
                LaplacianOfGaussianSettings::default(),
            )),
            "load_annotated_objects" => Some(Self::LoadAnnotatedObjects(
                LoadAnnotatedObjectsSettings::default(),
            )),
            "load_channel" => Some(Self::LoadChannel(LoadChannelSettings::default())),
            "measure_filament_tree" => Some(Self::MeasureFilamentTree(
                MeasureFilamentTreeSettings::default(),
            )),
            "measure_image_area_occupied" => Some(Self::MeasureImageAreaOccupied(
                MeasureImageAreaOccupiedSettings::default(),
            )),
            "measure_image_colocalization" => Some(Self::MeasureImageColocalization(
                MeasureImageColocalizationSettings::default(),
            )),
            "measure_image_intensity" => Some(Self::MeasureImageIntensity(
                MeasureImageIntensitySettings::default(),
            )),
            "measure_image_quality" => Some(Self::MeasureImageQuality(
                MeasureImageQualitySettings::default(),
            )),
            "measure_image_texture" => Some(Self::MeasureImageTexture(
                MeasureImageTextureSettings::default(),
            )),
            "measure_object_colocalization" => Some(Self::MeasureObjectColocalization(
                MeasureObjectColocalizationSettings::default(),
            )),
            "measure_object_distance_to_parent" => Some(Self::MeasureObjectDistanceToParent(
                MeasureObjectDistanceToParentSettings::default(),
            )),
            "measure_object_neighbors" => Some(Self::MeasureObjectNeighbors(
                MeasureObjectNeighborsSettings::default(),
            )),
            "measure_object_shape" => Some(Self::MeasureObjectShape(
                MeasureObjectShapeSettings::default(),
            )),
            "measure_object_sholl" => Some(Self::MeasureObjectSholl(
                MeasureObjectShollSettings::default(),
            )),
            "measure_object_skeleton" => Some(Self::MeasureObjectSkeleton(
                MeasureObjectSkeletonSettings::default(),
            )),
            "measure_object_texture" => Some(Self::MeasureObjectTexture(
                MeasureObjectTextureSettings::default(),
            )),
            "measure_track_motion" => Some(Self::MeasureTrackMotion(
                MeasureTrackMotionSettings::default(),
            )),
            "median_subtract" => Some(Self::MedianSubtract(MedianSubtractSettings::default())),
            "morphological_command" => Some(Self::MorphologicalCommand(
                MorphologicalCommandSettings::default(),
            )),
            "object_math" => Some(Self::ObjectMath(ObjectMathSettings::default())),
            "pixel_classifier" => Some(Self::PixelClassifier(PixelClassifierSettings::default())),
            "propagation" => Some(Self::Propagation(PropagationSettings::default())),
            "rank_filter" => Some(Self::RankFilter(RankFilterSettings::default())),
            "relate_objects" => Some(Self::RelateObjects(RelateObjectsSettings::default())),
            "rolling_ball" => Some(Self::RollingBall(RollingBallSettings::default())),
            "save_image" => Some(Self::SaveImage(SaveImageSettings::default())),
            "script" => Some(Self::Script(ScriptSettings::default())),
            "skeletonize_objects" => Some(Self::SkeletonizeObjects(
                SkeletonizeObjectsSettings::default(),
            )),
            "spotnet" => Some(Self::Spotnet(SpotnetSettings::default())),
            "stardist" => Some(Self::Stardist(StardistSettings::default())),
            "structure_tensor" => Some(Self::StructureTensor(StructureTensorSettings::default())),
            "subtract_reference_channel" => Some(Self::SubtractReferenceChannel(
                SubtractReferenceChannelSettings::default(),
            )),
            "threshold" => Some(Self::Threshold(ThresholdSettings::default())),
            "trace_filaments" => Some(Self::TraceFilaments(TraceFilamentsSettings::default())),
            "track_kalman" => Some(Self::TrackKalman(TrackKalmanSettings::default())),
            "track_lap" => Some(Self::TrackLap(TrackLapSettings::default())),
            "track_nearest_neighbor" => Some(Self::TrackNearestNeighbor(
                TrackNearestNeighborSettings::default(),
            )),
            "track_overlap" => Some(Self::TrackOverlap(TrackOverlapSettings::default())),
            "transform_objects" => {
                Some(Self::TransformObjects(TransformObjectsSettings::default()))
            }
            "translate_image" => Some(Self::TranslateImage(TranslateImageSettings::default())),
            "u_net" => Some(Self::UNet(UNetSettings::default())),
            "vesselness" => Some(Self::Vesselness(VesselnessSettings::default())),
            "voronoi" => Some(Self::Voronoi(VoronoiSettings::default())),
            "watershed" => Some(Self::Watershed(WatershedSettings::default())),
            "wavelet_spots" => Some(Self::WaveletSpots(WaveletSpotsSettings::default())),
            "weighted_deviation" => {
                Some(Self::WeightedDeviation(WeightedDeviationSettings::default()))
            }
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::AiObjectClassifier(_) => "AI Object Classifier",
            Self::Bandpass(_) => "Bandpass",
            Self::Blur(_) => "Blur",
            Self::Cellpose(_) => "AI Cellpose Segmentation",
            Self::ClassifyObjects(_) => "ClassifyObjects",
            Self::ColocalizeObjects(_) => "Colocalize Objects",
            Self::ColorDeconvolution(_) => "Color Deconvolution",
            Self::ColorFilterCommand(_) => "Color Filter",
            Self::ColorToGrayscale(_) => "Color to Grayscale",
            Self::ConnectedComponents(_) => "ConnectedComponents",
            Self::DifferenceOfGaussians(_) => "Difference of Gaussians",
            Self::DistanceTransform(_) => "DistanceTransform",
            Self::EdgeDetectionCanny(_) => "EdgeDetectionCanny",
            Self::EdgeDetectionSobel(_) => "EdgeDetectionSobel",
            Self::EnhanceContrast(_) => "EnhanceContrast",
            Self::ExcludeImage(_) => "Exclude Image",
            Self::ExtractObjects(_) => "ExtractObjects",
            Self::FillHoles(_) => "FillHoles",
            Self::FillObjectHoles(_) => "FillObjectHoles",
            Self::FindMaxima(_) => "Find Maxima",
            Self::GaussianBlur(_) => "GaussianBlur",
            Self::GrowRegions(_) => "Grow Regions",
            Self::Hessian(_) => "Hessian",
            Self::IlluminationCorrection(_) => "IlluminationCorrection",
            Self::ImageCache(_) => "ImageCache",
            Self::ImageMath(_) => "ImageMath",
            Self::IntensityTransformation(_) => "IntensityTransformation",
            Self::Laplacian(_) => "Laplacian",
            Self::LaplacianOfGaussian(_) => "Laplacian of Gaussian",
            Self::LoadAnnotatedObjects(_) => "LoadAnnotatedObjects",
            Self::LoadChannel(_) => "LoadChannel",
            Self::MeasureFilamentTree(_) => "Measure Filament Tree",
            Self::MeasureImageAreaOccupied(_) => "Measure Image Area Occupied",
            Self::MeasureImageColocalization(_) => "Measure Image Colocalization",
            Self::MeasureImageIntensity(_) => "Measure Image Intensity",
            Self::MeasureImageQuality(_) => "Measure Image Quality",
            Self::MeasureImageTexture(_) => "Measure Image Texture",
            Self::MeasureObjectColocalization(_) => "Measure Object Colocalization",
            Self::MeasureObjectDistanceToParent(_) => "Measure Object Distance To Parent",
            Self::MeasureObjectNeighbors(_) => "Measure Object Neighbors",
            Self::MeasureObjectShape(_) => "Measure Object Shape",
            Self::MeasureObjectSholl(_) => "Measure Object Sholl",
            Self::MeasureObjectSkeleton(_) => "Measure Object Skeleton",
            Self::MeasureObjectTexture(_) => "Measure Object Texture",
            Self::MeasureTrackMotion(_) => "Measure Track Motion",
            Self::MedianSubtract(_) => "MedianSubtract",
            Self::MorphologicalCommand(_) => "MorphologicalCommand",
            Self::ObjectMath(_) => "ObjectMath",
            Self::PixelClassifier(_) => "AI Pixel Classifier",
            Self::Propagation(_) => "Propagation",
            Self::RankFilter(_) => "RankFilter",
            Self::RelateObjects(_) => "Relate Objects",
            Self::RollingBall(_) => "Rolling Ball",
            Self::SaveImage(_) => "SaveImage",
            Self::Script(_) => "Script",
            Self::SkeletonizeObjects(_) => "Skeletonize Objects",
            Self::Spotnet(_) => "AI SpotNet Spot Detection",
            Self::Stardist(_) => "AI Stardist Segmentation",
            Self::StructureTensor(_) => "StructureTensor",
            Self::SubtractReferenceChannel(_) => "Subtract Reference Channel",
            Self::Threshold(_) => "Threshold",
            Self::TraceFilaments(_) => "Trace Filaments",
            Self::TrackKalman(_) => "Track Kalman",
            Self::TrackLap(_) => "Track LAP",
            Self::TrackNearestNeighbor(_) => "TrackNearestNeighbor",
            Self::TrackOverlap(_) => "Track Overlap",
            Self::TransformObjects(_) => "TransformObjects",
            Self::TranslateImage(_) => "Translate Image",
            Self::UNet(_) => "AI UNet Segmentation",
            Self::Vesselness(_) => "Vesselness",
            Self::Voronoi(_) => "Voronoi",
            Self::Watershed(_) => "Watershed",
            Self::WaveletSpots(_) => "Wavelet Spots",
            Self::WeightedDeviation(_) => "WeightedDeviation",
        }
    }

    /// Whether this command runs on volumes (3D) too - `#[cmdsmeta(volumes =
    /// true)]`. Every other command works on planes (2D) only.
    pub fn supports_volumes(&self) -> bool {
        false
    }

    pub fn category(&self) -> &CommandCategory {
        match self {
            Self::AiObjectClassifier(_) => &CommandCategory::Object,
            Self::Bandpass(_) => &CommandCategory::Preprocess,
            Self::Blur(_) => &CommandCategory::Preprocess,
            Self::Cellpose(_) => &CommandCategory::Segment,
            Self::ClassifyObjects(_) => &CommandCategory::Object,
            Self::ColocalizeObjects(_) => &CommandCategory::Object,
            Self::ColorDeconvolution(_) => &CommandCategory::Preprocess,
            Self::ColorFilterCommand(_) => &CommandCategory::Preprocess,
            Self::ColorToGrayscale(_) => &CommandCategory::Preprocess,
            Self::ConnectedComponents(_) => &CommandCategory::InstanceSegmentation,
            Self::DifferenceOfGaussians(_) => &CommandCategory::Preprocess,
            Self::DistanceTransform(_) => &CommandCategory::Preprocess,
            Self::EdgeDetectionCanny(_) => &CommandCategory::Preprocess,
            Self::EdgeDetectionSobel(_) => &CommandCategory::Preprocess,
            Self::EnhanceContrast(_) => &CommandCategory::Preprocess,
            Self::ExcludeImage(_) => &CommandCategory::Measure,
            Self::ExtractObjects(_) => &CommandCategory::Extract,
            Self::FillHoles(_) => &CommandCategory::InstanceSegmentation,
            Self::FillObjectHoles(_) => &CommandCategory::Extract,
            Self::FindMaxima(_) => &CommandCategory::Segment,
            Self::GaussianBlur(_) => &CommandCategory::Preprocess,
            Self::GrowRegions(_) => &CommandCategory::Object,
            Self::Hessian(_) => &CommandCategory::Preprocess,
            Self::IlluminationCorrection(_) => &CommandCategory::Preprocess,
            Self::ImageCache(_) => &CommandCategory::Utility,
            Self::ImageMath(_) => &CommandCategory::Preprocess,
            Self::IntensityTransformation(_) => &CommandCategory::Preprocess,
            Self::Laplacian(_) => &CommandCategory::Preprocess,
            Self::LaplacianOfGaussian(_) => &CommandCategory::Preprocess,
            Self::LoadAnnotatedObjects(_) => &CommandCategory::Object,
            Self::LoadChannel(_) => &CommandCategory::Preprocess,
            Self::MeasureFilamentTree(_) => &CommandCategory::Measure,
            Self::MeasureImageAreaOccupied(_) => &CommandCategory::Measure,
            Self::MeasureImageColocalization(_) => &CommandCategory::Measure,
            Self::MeasureImageIntensity(_) => &CommandCategory::Measure,
            Self::MeasureImageQuality(_) => &CommandCategory::Measure,
            Self::MeasureImageTexture(_) => &CommandCategory::Measure,
            Self::MeasureObjectColocalization(_) => &CommandCategory::Measure,
            Self::MeasureObjectDistanceToParent(_) => &CommandCategory::Measure,
            Self::MeasureObjectNeighbors(_) => &CommandCategory::Measure,
            Self::MeasureObjectShape(_) => &CommandCategory::Measure,
            Self::MeasureObjectSholl(_) => &CommandCategory::Measure,
            Self::MeasureObjectSkeleton(_) => &CommandCategory::Measure,
            Self::MeasureObjectTexture(_) => &CommandCategory::Measure,
            Self::MeasureTrackMotion(_) => &CommandCategory::Dataset,
            Self::MedianSubtract(_) => &CommandCategory::Preprocess,
            Self::MorphologicalCommand(_) => &CommandCategory::Preprocess,
            Self::ObjectMath(_) => &CommandCategory::Object,
            Self::PixelClassifier(_) => &CommandCategory::Segment,
            Self::Propagation(_) => &CommandCategory::Object,
            Self::RankFilter(_) => &CommandCategory::Preprocess,
            Self::RelateObjects(_) => &CommandCategory::Object,
            Self::RollingBall(_) => &CommandCategory::Preprocess,
            Self::SaveImage(_) => &CommandCategory::Utility,
            Self::Script(_) => &CommandCategory::Utility,
            Self::SkeletonizeObjects(_) => &CommandCategory::Object,
            Self::Spotnet(_) => &CommandCategory::Segment,
            Self::Stardist(_) => &CommandCategory::Segment,
            Self::StructureTensor(_) => &CommandCategory::Preprocess,
            Self::SubtractReferenceChannel(_) => &CommandCategory::Preprocess,
            Self::Threshold(_) => &CommandCategory::Segment,
            Self::TraceFilaments(_) => &CommandCategory::Object,
            Self::TrackKalman(_) => &CommandCategory::Dataset,
            Self::TrackLap(_) => &CommandCategory::Dataset,
            Self::TrackNearestNeighbor(_) => &CommandCategory::Dataset,
            Self::TrackOverlap(_) => &CommandCategory::Dataset,
            Self::TransformObjects(_) => &CommandCategory::Object,
            Self::TranslateImage(_) => &CommandCategory::Preprocess,
            Self::UNet(_) => &CommandCategory::Segment,
            Self::Vesselness(_) => &CommandCategory::Preprocess,
            Self::Voronoi(_) => &CommandCategory::Object,
            Self::Watershed(_) => &CommandCategory::InstanceSegmentation,
            Self::WaveletSpots(_) => &CommandCategory::Preprocess,
            Self::WeightedDeviation(_) => &CommandCategory::Preprocess,
        }
    }

    /// Every category this command works in, its home (`category`) first:
    /// the picker lists it under each, the step's role picks one
    /// (see `step_roles`).
    pub fn categories(&self) -> &'static [CommandCategory] {
        match self {
            Self::AiObjectClassifier(_) => &[CommandCategory::Object],
            Self::Bandpass(_) => &[CommandCategory::Preprocess],
            Self::Blur(_) => &[CommandCategory::Preprocess],
            Self::Cellpose(_) => &[CommandCategory::Segment],
            Self::ClassifyObjects(_) => &[CommandCategory::Object],
            Self::ColocalizeObjects(_) => &[CommandCategory::Object],
            Self::ColorDeconvolution(_) => &[CommandCategory::Preprocess],
            Self::ColorFilterCommand(_) => &[CommandCategory::Preprocess],
            Self::ColorToGrayscale(_) => &[CommandCategory::Preprocess],
            Self::ConnectedComponents(_) => &[CommandCategory::InstanceSegmentation],
            Self::DifferenceOfGaussians(_) => &[CommandCategory::Preprocess],
            Self::DistanceTransform(_) => &[CommandCategory::Preprocess],
            Self::EdgeDetectionCanny(_) => &[CommandCategory::Preprocess],
            Self::EdgeDetectionSobel(_) => &[CommandCategory::Preprocess],
            Self::EnhanceContrast(_) => &[CommandCategory::Preprocess],
            Self::ExcludeImage(_) => &[CommandCategory::Measure],
            Self::ExtractObjects(_) => &[CommandCategory::Extract],
            Self::FillHoles(_) => &[CommandCategory::InstanceSegmentation],
            Self::FillObjectHoles(_) => &[CommandCategory::Extract],
            Self::FindMaxima(_) => &[CommandCategory::Segment],
            Self::GaussianBlur(_) => &[CommandCategory::Preprocess],
            Self::GrowRegions(_) => &[CommandCategory::Object],
            Self::Hessian(_) => &[CommandCategory::Preprocess],
            Self::IlluminationCorrection(_) => &[CommandCategory::Preprocess],
            Self::ImageCache(_) => &[CommandCategory::Utility],
            Self::ImageMath(_) => &[CommandCategory::Preprocess],
            Self::IntensityTransformation(_) => &[CommandCategory::Preprocess],
            Self::Laplacian(_) => &[CommandCategory::Preprocess],
            Self::LaplacianOfGaussian(_) => &[CommandCategory::Preprocess],
            Self::LoadAnnotatedObjects(_) => &[CommandCategory::Object],
            Self::LoadChannel(_) => &[CommandCategory::Preprocess],
            Self::MeasureFilamentTree(_) => &[CommandCategory::Measure],
            Self::MeasureImageAreaOccupied(_) => &[CommandCategory::Measure],
            Self::MeasureImageColocalization(_) => &[CommandCategory::Measure],
            Self::MeasureImageIntensity(_) => &[CommandCategory::Measure],
            Self::MeasureImageQuality(_) => &[CommandCategory::Measure],
            Self::MeasureImageTexture(_) => &[CommandCategory::Measure],
            Self::MeasureObjectColocalization(_) => &[CommandCategory::Measure],
            Self::MeasureObjectDistanceToParent(_) => &[CommandCategory::Measure],
            Self::MeasureObjectNeighbors(_) => &[CommandCategory::Measure],
            Self::MeasureObjectShape(_) => &[CommandCategory::Measure],
            Self::MeasureObjectSholl(_) => &[CommandCategory::Measure],
            Self::MeasureObjectSkeleton(_) => &[CommandCategory::Measure],
            Self::MeasureObjectTexture(_) => &[CommandCategory::Measure],
            Self::MeasureTrackMotion(_) => &[CommandCategory::Dataset],
            Self::MedianSubtract(_) => &[CommandCategory::Preprocess],
            Self::MorphologicalCommand(_) => &[
                CommandCategory::Preprocess,
                CommandCategory::InstanceSegmentation,
            ],
            Self::ObjectMath(_) => &[CommandCategory::Object],
            Self::PixelClassifier(_) => &[CommandCategory::Segment],
            Self::Propagation(_) => &[CommandCategory::Object],
            Self::RankFilter(_) => &[CommandCategory::Preprocess],
            Self::RelateObjects(_) => &[CommandCategory::Object],
            Self::RollingBall(_) => &[CommandCategory::Preprocess],
            Self::SaveImage(_) => &[CommandCategory::Utility],
            Self::Script(_) => &[CommandCategory::Utility],
            Self::SkeletonizeObjects(_) => &[CommandCategory::Object],
            Self::Spotnet(_) => &[CommandCategory::Segment],
            Self::Stardist(_) => &[CommandCategory::Segment],
            Self::StructureTensor(_) => &[CommandCategory::Preprocess],
            Self::SubtractReferenceChannel(_) => &[CommandCategory::Preprocess],
            Self::Threshold(_) => &[CommandCategory::Segment],
            Self::TraceFilaments(_) => &[CommandCategory::Object],
            Self::TrackKalman(_) => &[CommandCategory::Dataset],
            Self::TrackLap(_) => &[CommandCategory::Dataset],
            Self::TrackNearestNeighbor(_) => &[CommandCategory::Dataset],
            Self::TrackOverlap(_) => &[CommandCategory::Dataset],
            Self::TransformObjects(_) => &[CommandCategory::Object],
            Self::TranslateImage(_) => &[CommandCategory::Preprocess],
            Self::UNet(_) => &[CommandCategory::Segment],
            Self::Vesselness(_) => &[CommandCategory::Preprocess],
            Self::Voronoi(_) => &[CommandCategory::Object],
            Self::Watershed(_) => &[CommandCategory::InstanceSegmentation],
            Self::WaveletSpots(_) => &[CommandCategory::Preprocess],
            Self::WeightedDeviation(_) => &[CommandCategory::Preprocess],
        }
    }

    /// Categories that may be inserted immediately after this command.
    pub fn allowed_next(&self) -> &'static [CommandCategory] {
        match self {
            Self::AiObjectClassifier(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Bandpass(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::Blur(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::Cellpose(_) => &[CommandCategory::Extract],
            Self::ClassifyObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::ColocalizeObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::ColorDeconvolution(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::ColorFilterCommand(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::ColorToGrayscale(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::ConnectedComponents(_) => &[
                CommandCategory::InstanceSegmentation,
                CommandCategory::Extract,
            ],
            Self::DifferenceOfGaussians(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::DistanceTransform(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::EdgeDetectionCanny(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::EdgeDetectionSobel(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::EnhanceContrast(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::ExcludeImage(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::ExtractObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::FillHoles(_) => &[CommandCategory::InstanceSegmentation],
            Self::FillObjectHoles(_) => &[CommandCategory::Extract],
            Self::FindMaxima(_) => &[CommandCategory::Extract],
            Self::GaussianBlur(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::GrowRegions(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Hessian(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::IlluminationCorrection(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::ImageCache(_) => &[
                CommandCategory::Preprocess,
                CommandCategory::Segment,
                CommandCategory::InstanceSegmentation,
                CommandCategory::Extract,
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::ImageMath(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::IntensityTransformation(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::Laplacian(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::LaplacianOfGaussian(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::LoadAnnotatedObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::LoadChannel(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::MeasureFilamentTree(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureImageAreaOccupied(_) => {
                &[CommandCategory::Measure, CommandCategory::Dataset]
            }
            Self::MeasureImageColocalization(_) => {
                &[CommandCategory::Measure, CommandCategory::Dataset]
            }
            Self::MeasureImageIntensity(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureImageQuality(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureImageTexture(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureObjectColocalization(_) => {
                &[CommandCategory::Measure, CommandCategory::Dataset]
            }
            Self::MeasureObjectDistanceToParent(_) => {
                &[CommandCategory::Measure, CommandCategory::Dataset]
            }
            Self::MeasureObjectNeighbors(_) => {
                &[CommandCategory::Measure, CommandCategory::Dataset]
            }
            Self::MeasureObjectShape(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureObjectSholl(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureObjectSkeleton(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureObjectTexture(_) => &[CommandCategory::Measure, CommandCategory::Dataset],
            Self::MeasureTrackMotion(_) => &[CommandCategory::Dataset],
            Self::MedianSubtract(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::MorphologicalCommand(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::ObjectMath(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::PixelClassifier(_) => &[CommandCategory::InstanceSegmentation],
            Self::Propagation(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::RankFilter(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::RelateObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::RollingBall(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::SaveImage(_) => &[
                CommandCategory::Preprocess,
                CommandCategory::Segment,
                CommandCategory::InstanceSegmentation,
                CommandCategory::Extract,
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Script(_) => &[
                CommandCategory::Preprocess,
                CommandCategory::Segment,
                CommandCategory::InstanceSegmentation,
                CommandCategory::Extract,
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::SkeletonizeObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Spotnet(_) => &[CommandCategory::Extract],
            Self::Stardist(_) => &[CommandCategory::Extract],
            Self::StructureTensor(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::SubtractReferenceChannel(_) => {
                &[CommandCategory::Segment, CommandCategory::Preprocess]
            }
            Self::Threshold(_) => &[CommandCategory::InstanceSegmentation],
            Self::TraceFilaments(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::TrackKalman(_) => &[CommandCategory::Dataset],
            Self::TrackLap(_) => &[CommandCategory::Dataset],
            Self::TrackNearestNeighbor(_) => &[CommandCategory::Dataset],
            Self::TrackOverlap(_) => &[CommandCategory::Dataset],
            Self::TransformObjects(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::TranslateImage(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::UNet(_) => &[CommandCategory::InstanceSegmentation],
            Self::Vesselness(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::Voronoi(_) => &[
                CommandCategory::Object,
                CommandCategory::Measure,
                CommandCategory::Dataset,
            ],
            Self::Watershed(_) => &[CommandCategory::Extract],
            Self::WaveletSpots(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
            Self::WeightedDeviation(_) => &[CommandCategory::Segment, CommandCategory::Preprocess],
        }
    }

    pub fn to_parameters(&self) -> Vec<ParameterDef> {
        match self {
            Self::AiObjectClassifier(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "Path to a trained object classifier model, saved from the AI training dialog.".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::EVANALYZER_TRAINED_AI_MODELS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_mapping".to_string(), display_name: "Segmentation Mapping".to_string(), description: "Maps the model's predicted classes to this project's object classes.".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.segmentation_mapping.iter().map(|__item| [vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "Object class predicted by the classifier model.".to_string(), value: __item.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ModelClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "The project's own object class objects predicted as `object_class`\nare assigned.".to_string(), value: __item.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat()).collect(), default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "input_classes".to_string(), display_name: "Input Classes".to_string(), description: "Restrict classification to objects that already carry one of these classes\n\nOnly ROIs that have been assigned at least one of the listed classes by a prior\npipeline step will be evaluated by the model.\nLeave empty to select the objects by their segmentation class only.\nWith neither input classes nor a segmentation class the step does nothing.".to_string(), value: _s.input_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.input_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "match_handling".to_string(), display_name: "Match Handling".to_string(), description: "What to do with object class labels after prediction\n\n- **AddOutputClassIfMatch** - append the mapped class alongside the object's existing classes.\n- **ReclassifyIfMatch** - clear every class the object carries and assign only the mapped class.".to_string(), value: match _s.match_handling { ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::AddOutputClassIfMatch => "Add class on match".to_string(), ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch => "Reclassify on match".to_string() }, param_type: ParamType::Dropdown, options: vec!["Add class on match".to_string(), "Reclassify on match".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectAiObjectClassifierAiClassifyMatchHandlingSettings :: ReclassifyIfMatch) { ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::AddOutputClassIfMatch => "Add class on match".to_string(), ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch => "Reclassify on match".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["add_output_class_if_match", "reclassify_if_match"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_certainty".to_string(), display_name: "Min Certainty".to_string(), description: "Objects the model is less sure about than this are left as they are (0 = off).\nThe certainty is the share of trees (random forest) or neighbours (KNN) voting for the class, or the probability of the class (MLP).".to_string(), value: format!("{}", _s.min_certainty), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Bandpass(_s) => [vec![ParameterDef { name: "sigma_small".to_string(), display_name: "Sigma Small".to_string(), description: "σ of the narrower Gaussian: details finer than about this are\nsmoothed away (noise). 0: no smoothing.".to_string(), value: format!("{}", _s.sigma_small), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10000.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "sigma_large".to_string(), display_name: "Sigma Large".to_string(), description: "σ of the wider Gaussian, subtracted: structures coarser than about\nthis are removed (uneven background). Must be larger than\n`sigma_small`; 0: nothing removed.".to_string(), value: format!("{}", _s.sigma_large), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (15.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit both σ are expressed in.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["sigma_small", "sigma_large"], section: String::new() }]].concat(),
            Self::Blur(_s) => vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel size".to_string(), description: "The size of the blur matrix.\n\nMust be an odd number (e.g., 3, 5, 7)".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Spinner, options: vec![], min: 3.0f32, max: 27.0f32, step: 2.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::Cellpose(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "The Cellpose-SAM model file (EVAnalyzer's `.safetensors`, converted\nonce from Cellpose's own, e.g. `cpsam_v2`).".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::NN_MODEL_EXTENSIONS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The class assigned to pixels of every detected object. All other\npixels are assigned `SegmentationClass::BACKGROUND`.".to_string(), value: format!("{}", _s.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass (1)).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "input_channels".to_string(), display_name: "Input Channels".to_string(), description: "Number of input channels the model expects. The grayscale image goes in\nchannel 0; any further channels are zero-filled. Cellpose-SAM's\npatch-embedding convolution only has weights for up to 3 input\nchannels: `2` (cytoplasm + optional nucleus) is standard, `1` is for\nsingle-channel exports.".to_string(), value: format!("{}", _s.input_channels), param_type: ParamType::Dropdown, options: vec!["1".to_string(), "2".to_string(), "3".to_string()], min: 1.0f32, max: 3.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "probability_threshold".to_string(), display_name: "Probability Threshold".to_string(), description: "Cell probability above which a pixel takes part in the flow dynamics and\ncan be assigned to an object. The raw cell-probability logits are passed\nthrough a sigmoid first, so this is a probability in `[0, 1]` (Cellpose's\ndefault logit threshold of `0` corresponds to `0.5`).".to_string(), value: format!("{}", _s.probability_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "flow_iterations".to_string(), display_name: "Flow Iterations".to_string(), description: "Number of Euler integration steps used to follow the flow field. Higher\nvalues let pixels of large cells reach their sink at the cost of runtime;\nCellpose's default is `200`.".to_string(), value: format!("{}", _s.flow_iterations), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (200i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_object_size".to_string(), display_name: "Min Object Size".to_string(), description: "Minimum object size, in pixels. After the dynamics, any instance smaller\nthan this is removed (its pixels become background). `0` disables the filter.".to_string(), value: format!("{}", _s.min_object_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (15i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_resize".to_string(), display_name: "Max Resize".to_string(), description: "Longest image side, in pixels, the image is scaled down to before\nsegmentation; the masks are scaled back up to the original size\nafterwards. Smaller values make large cells look like the cell sizes\nthe model was trained on and are faster. The scale is taken from the\nfull image, so every tile is scaled the same. `0` keeps the full\nresolution (the Cellpose web demo uses `1000`).".to_string(), value: format!("{}", _s.max_resize), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "flow_threshold".to_string(), display_name: "Flow Threshold".to_string(), description: "Flow error threshold: an object whose shape doesn't match the flows\nthe model predicted (mean squared error above this value) is removed.\nIncrease to keep more objects, decrease to keep only clean ones. `0`\ndisables the check (Cellpose's default is `0.4`).".to_string(), value: format!("{}", _s.flow_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.4f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "cellpose_postprocessing".to_string(), display_name: "Cellpose Postprocessing".to_string(), description: "Build the objects from the flows exactly like Cellpose does: pixels\nfollow the interpolated flows, an object only starts where more than\n10 pixels end up together, and pixels that reach no such spot become\nbackground. Off, every spot any pixel ends up at starts an object,\nwhich can join touching cells. Cellpose also fills the holes inside\neach object - add a Fill Object Holes step after this one for that.".to_string(), value: format!("{}", _s.cellpose_postprocessing), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "replicate_gray_channel".to_string(), display_name: "Replicate Gray Channel".to_string(), description: "Copy the gray image into every input channel instead of filling the\nextra channels with zeros. With `input_channels = 3` this matches\nCellpose run on an RGB image whose channels are (nearly) equal.".to_string(), value: format!("{}", _s.replicate_gray_channel), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalization".to_string(), display_name: "Normalization".to_string(), description: "How the image is scaled before the model sees it: by default the\ntile's 1st and 99th percentile become 0 and 1, as Cellpose does.".to_string(), value: match _s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, param_type: ParamType::Dropdown, options: vec!["Model Default".to_string(), "Percentile".to_string(), "Off".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationInputNormalizationInputNormalizationSettings :: ModelDefault) { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["model_default", "percentile", "off"], unit_of: &[], section: String::new() }], match &_s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => vec![], AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { low, high } => [vec![ParameterDef { name: "normalization.low".to_string(), display_name: "Low".to_string(), description: "The percentile that becomes 0.".to_string(), value: format!("{}", low), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalization.high".to_string(), display_name: "High".to_string(), description: "The percentile that becomes 1.".to_string(), value: format!("{}", high), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (99.8f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => vec![] }].concat(),
            Self::ClassifyObjects(_s) => [vec![ParameterDef { name: "origin_segmentation".to_string(), display_name: "Origin Segmentation".to_string(), description: "Apply only to objects with this given segmentation class\n\nThe segmentation class value is assigned to each pixel in the image\nafter a Threshold, Pixel classifier or AI classifier.\nLeave empty to select the objects by their input classes only.\nWith input classes too, an object must match both. Alone it also\nselects objects without a class left - the way to bring objects an\nearlier step removed back.".to_string(), value: _s.origin_segmentation.iter().map(|c| c.as_u32().to_string()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiSegClass, options: (0u32..33u32).map(|__idx| if _s.origin_segmentation.iter().any(|c| c.as_u32() == __idx) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<SegmentationClass>::new()).iter().map(|c| c.as_u32().to_string()).collect::<Vec<_>>().join(","), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "input_classes".to_string(), display_name: "Input Classes".to_string(), description: "Restrict classification to objects that already carry one of these classes\n\nOnly ROIs that have been assigned at least one of the listed classes by a prior\npipeline step will be evaluated against the morphological and intensity criteria below.\nLeave empty to select the objects by their segmentation class only.\nWith neither input classes nor a segmentation class the step does nothing.".to_string(), value: _s.input_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.input_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "match_handling".to_string(), display_name: "Match Handling".to_string(), description: "What to do with object class labels after criteria evaluation\n\nControls whether the output class is added or existing classes are removed,\nand whether the action is triggered on a criteria **match** or a **non-match**:\n\n- **AddOutputClassIfMatch** - append the output class to objects that pass the criteria.\n- **AddOutputClassIfNotMatch** - append the output class to objects that fail the criteria.\n- **RemoveInputClassIfMatch / NotMatch** - strip all input classes from matching / non-matching objects.\n- **RemoveOutputClassIfMatch / NotMatch** - strip the output class from matching / non-matching objects.\n- **RemoveAllClassesIfMatch / NotMatch** - clear every class label from matching / non-matching objects.\n\nWith no criterion set (every range at its default, edge touching\nallowed, no intensity filter, `overlapping_with` Unset) every object\nmatches - except for the three remove-on-match operations, where then\nnothing matches and nothing is removed.".to_string(), value: match _s.match_handling { ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch => "Add class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfNotMatch => "Add class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfMatch => "Remove class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfNotMatch => "Remove class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfMatch => "Remove output class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfNotMatch => "Remove output class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch => "Remove objects matching criteria".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfNotMatch => "Keep objects matching criteria".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch => "Reclassify on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfNotMatch => "Reclassify on mismatch".to_string() }, param_type: ParamType::Dropdown, options: vec!["Add class on match".to_string(), "Add class on mismatch".to_string(), "Remove output class on match".to_string(), "Remove output class on mismatch".to_string(), "Remove objects matching criteria".to_string(), "Keep objects matching criteria".to_string(), "Reclassify on match".to_string(), "Reclassify on mismatch".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectClassifyObjectsClassifyMatchHandlingSettings :: RemoveAllClassesIfNotMatch) { ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch => "Add class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfNotMatch => "Add class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfMatch => "Remove class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfNotMatch => "Remove class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfMatch => "Remove output class on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfNotMatch => "Remove output class on mismatch".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch => "Remove objects matching criteria".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfNotMatch => "Keep objects matching criteria".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch => "Reclassify on match".to_string(), ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfNotMatch => "Reclassify on mismatch".to_string() }, advanced: false, option_advanced: vec![true, true, true, true, true, false, false, false], option_keys: &["add_output_class_if_match", "add_output_class_if_not_match", "remove_output_class_if_match", "remove_output_class_if_not_match", "remove_all_classes_if_match", "remove_all_classes_if_not_match", "reclassify_if_match", "reclassify_if_not_match"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Tag".to_string(), description: "Class label assigned to (or removed from) objects by the chosen operation\n\nUsed as the target class for `AddOutputClass*` and `RemoveOutputClass*` operations.\nHas no effect when the selected operation only manipulates input classes or clears all classes.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "overlapping_with".to_string(), display_name: "Intersecting With".to_string(), description: "Additional criterion: the object must intersect an object carrying this class\n\nIf unset (the default) this filter is not applied - with a\nremove-on-match operation and no other criterion the step then\nremoves nothing: how a module switches an optional removal off\n(e.g. spots on tetraspecks, for images without them). When set, an object only\nsatisfies the overall criteria if it also overlaps at least one object carrying this\nclass by at least `min_intersection_size`. Combine with e.g.\n`RemoveAllClassesIfMatch` to drop objects that intersect another class's objects,\nor `AddOutputClassIfMatch` to tag objects that do.\nUnset with no other criterion set: the remove-on-match operations remove nothing.".to_string(), value: _s.overlapping_with.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_intersection_size".to_string(), display_name: "Min Intersection Size".to_string(), description: "Minimum intersection size with an `overlapping_with` object, in `size_unit`\n\nAn area in 2D (px², nm² or µm²), a volume in 3D (px³, nm³ or µm³).\nHas no effect while `overlapping_with` is Unset.".to_string(), value: format!("{}", _s.min_intersection_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "size_unit".to_string(), display_name: "Size Unit".to_string(), description: "Unit to use for object extraction".to_string(), value: match _s.size_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_intersection_size", "min_size", "max_size", "min_feret", "max_feret"], section: String::new() }], vec![ParameterDef { name: "min_size".to_string(), display_name: "Min Size".to_string(), description: "Minimum size\n\nMinimum size of the object in the selected unit: its area in 2D\n(px², nm² or µm²), its volume in 3D (px³, nm³ or µm³).".to_string(), value: format!("{}", _s.min_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_size".to_string(), display_name: "Max Size".to_string(), description: "Maximum size\n\nMaximum size of the object in the selected unit: its area in 2D\n(px², nm² or µm²), its volume in 3D (px³, nm³ or µm³).".to_string(), value: format!("{}", _s.max_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2147483648.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_circularity".to_string(), display_name: "Min Circularity".to_string(), description: "Circularity range: 0 = elongated, 1 = perfect circle\n\nCircularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.\nA circle is the mathematically perfect shape for maximizing area while minimizing perimeter.\nIt is calculated with `4*Pi*AreaSize / Perimeter^2`".to_string(), value: format!("{}", _s.min_circularity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_circularity".to_string(), display_name: "Max Circularity".to_string(), description: "Circularity range: 0 = elongated, 1 = perfect circle\n\nCircularity (sometimes called Isoperimetric Quotient) measures how efficiently a shape encloses its area relative to the length of its perimeter.\nA circle is the mathematically perfect shape for maximizing area while minimizing perimeter.\nIt is calculated with `4*Pi*AreaSize / Perimeter^2`".to_string(), value: format!("{}", _s.max_circularity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_solidity".to_string(), display_name: "Min Solidity".to_string(), description: "Minimum Solidity/Compactness: 0 = hollow, 1 = perfect convex\n\nSolidity is a structural metric used in shape analysis to measure how \"solid\" or compact an object is.\nIt compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,\noften visualized as a rubber band stretched around the shape).\n\nSolidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.\nSolidity < 1.0: The object has irregular boundaries, deep \"bays,\" protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.".to_string(), value: format!("{}", _s.min_solidity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_solidity".to_string(), display_name: "Max Solidity".to_string(), description: "Maximum Solidity/Compactness: 0 = hollow, 1 = perfect convex\n\nSolidity is a structural metric used in shape analysis to measure how \"solid\" or compact an object is.\nIt compares the actual area of an object to the area of its Convex Hull (the smallest convex polygon that can completely enclose the object,\noften visualized as a rubber band stretched around the shape).\n\nSolidity = 1.0: The object is perfectly convex (e.g., a perfect circle, a solid square, or an ellipse). It has no holes, indentations, or deep recesses.\nSolidity < 1.0: The object has irregular boundaries, deep \"bays,\" protrusions, or internal holes. The lower the value, the more jagged or structurally fragmented the object is.".to_string(), value: format!("{}", _s.max_solidity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_aspect_ratio".to_string(), display_name: "Min Aspect Ratio".to_string(), description: "Minimum proportional relationship between an object's width and its height\n\nThis value is calculated by the object bounding box with and height and is defined with `a = with/height`.\nThe value is without unit in the range of 0 to MAX_F32".to_string(), value: format!("{}", _s.min_aspect_ratio), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_aspect_ratio".to_string(), display_name: "Max Aspect Ratio".to_string(), description: "Maximum proportional relationship between an object's width and its height\n\nThis value is calculated by the object bounding box with and height and is defined with `a = with/height`.\nThe value is without unit in the range of 0 to MAX_F32".to_string(), value: format!("{}", _s.max_aspect_ratio), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2147483648.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_eccentricity".to_string(), display_name: "Min Eccentricity".to_string(), description: "Eccentricity: 0 = perfect circle, 1 = line\n\nEccentricity is a metric that measures how much a shape deviates from being a perfect circle.\nIt imagines the shape as an ellipse and measures how far apart its focal points are.\nIt is calculated with `sqrt(1-(b/a)^2)`".to_string(), value: format!("{}", _s.min_eccentricity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_eccentricity".to_string(), display_name: "Max Eccentricity".to_string(), description: "Eccentricity: 0 = perfect circle, 1 = line\n\nEccentricity is a metric that measures how much a shape deviates from being a perfect circle.\nIt imagines the shape as an ellipse and measures how far apart its focal points are.\nIt is calculated with `sqrt(1-(b/a)^2)`".to_string(), value: format!("{}", _s.max_eccentricity), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_feret".to_string(), display_name: "Min Feret".to_string(), description: "Minimum Feret diameter in the selected unit (px or nm)\n\nThe Feret diameter is the longest distance across the object at any\nangle, as a slide caliper measures it. Use it to filter out noise or\nto pick structures by their length rather than their area.".to_string(), value: format!("{}", _s.min_feret), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_feret".to_string(), display_name: "Max Feret".to_string(), description: "Maximum Feret diameter in the selected unit (px or nm)\n\nThe Feret diameter is the longest distance across the object at any\nangle, as a slide caliper measures it.".to_string(), value: format!("{}", _s.max_feret), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2147483648.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "allow_edge_touching".to_string(), display_name: "Allow Edge Touching".to_string(), description: "Whether object can touch image edge".to_string(), value: format!("{}", _s.allow_edge_touching), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "intensity_filters".to_string(), display_name: "Intensity Filters".to_string(), description: "Intensity criteria, e.g. \"average in channel 1 brighter than 1200\"\n\nAll filters must match (logical AND), like every other criterion of\nthis command. Combine an `Above` and a `Below` filter on the same\nchannel and metric to select an intensity range. Empty: no intensity\ncriterion.".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.intensity_filters.iter().map(|__item| [vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "Image channel whose intensity is compared (0-based)\n\nAn object without a measurement for this channel (the image has no\nsuch channel) never matches.".to_string(), value: __item.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx (0)).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "metric".to_string(), display_name: "Metric".to_string(), description: "Intensity statistic of the object to compare".to_string(), value: match __item.metric { ObjectClassifyObjectsIntensityMetricSettings::Avg => "Average".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Sum => "Sum".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Min => "Minimum".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Max => "Maximum".to_string() }, param_type: ParamType::Dropdown, options: vec!["Average".to_string(), "Sum".to_string(), "Minimum".to_string(), "Maximum".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectClassifyObjectsIntensityMetricSettings :: Avg) { ObjectClassifyObjectsIntensityMetricSettings::Avg => "Average".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Sum => "Sum".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Min => "Minimum".to_string(), ObjectClassifyObjectsIntensityMetricSettings::Max => "Maximum".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["avg", "sum", "min", "max"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "comparison".to_string(), display_name: "Comparison".to_string(), description: "Whether the object must be brighter or darker than the threshold".to_string(), value: match __item.comparison { ObjectClassifyObjectsIntensityComparisonSettings::Above => "Brighter than".to_string(), ObjectClassifyObjectsIntensityComparisonSettings::Below => "Darker than".to_string() }, param_type: ParamType::Dropdown, options: vec!["Brighter than".to_string(), "Darker than".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectClassifyObjectsIntensityComparisonSettings :: Above) { ObjectClassifyObjectsIntensityComparisonSettings::Above => "Brighter than".to_string(), ObjectClassifyObjectsIntensityComparisonSettings::Below => "Darker than".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["above", "below"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold".to_string(), display_name: "Threshold".to_string(), description: "Intensity threshold, in `unit`\n\nFor `Sum` this is the summed intensity of all object pixels, so it\nscales with the object's area.".to_string(), value: format!("{}", __item.threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2147483648.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of `threshold`\n\nbit: gray value, 0 - 255/65535 (as in ImageJ/Fiji)\n%: 0 - 100.0\nrel: 0 - 1.0".to_string(), value: match __item.unit { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, param_type: ParamType::PixelUnits, options: vec!["bit".to_string(), "%".to_string(), "rel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (PixelUnits :: Bit) { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat()).collect(), default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ColocalizeObjects(_s) => [vec![ParameterDef { name: "classes_to_coloc".to_string(), display_name: "Colocalize".to_string(), description: "The classes whose objects must overlap (e.g. the ch1 and the ch2\nspots): each object overlapping an object of every other class\nrecords them as its partners - listed and counted in the results.\n\nEach overlap counts on its own: with A, B and C, an A object\ncolocalizes when it overlaps a B object and a C object - also when\nthe B and the C object lie in different parts of it and don't touch\neach other. It doesn't mean all three share an area; that is the\noverlap region (\"Overlap regions as\").".to_string(), value: _s.classes_to_coloc.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.classes_to_coloc.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "all_combinations".to_string(), display_name: "All combinations".to_string(), description: "Record every pair that overlaps, also of objects that don't overlap\nan object of each class: one step with A, B and C shows A∩B, A∩C,\nB∩C and A∩B∩C in the results' partner columns. Off: only the objects\noverlapping every other class record partners. \"As\" and the overlap\nregions always need every class.".to_string(), value: format!("{}", _s.all_combinations), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_classes".to_string(), display_name: "But not".to_string(), description: "Classes an object must NOT overlap to be considered colocalized.\n\nExclude_classes is a blocklist — \"even if an object matches everything else, throw it out if it also touches one of these classes.\"\nConcretely: you're looking for objects that overlap every class in classes_to_coloc (say Class 1 and Class 2).\nWithout exclude_classes, any object satisfying that gets recorded as colocalized.\nWith exclude_classes: an object that overlaps 1 and 2 but also touches Class 3 gets dropped entirely - no colocalization recorded for it at all, even though it passed the 1-and-2 check.\nSo it's a \"match A and B, but not C\" filter\n\nExample: \"cells colocalizing with both a nucleus stain and a membrane stain, but exclude any that also overlap a dead-cell marker.\"".to_string(), value: _s.exclude_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.exclude_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_coloc_size".to_string(), display_name: "By at least".to_string(), description: "Minimum overlap to count objects as coloc - an area in 2D, a volume in 3D".to_string(), value: format!("{}", _s.min_coloc_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "size_unit".to_string(), display_name: "Size Unit".to_string(), description: "Size unit for the minimum coloc size".to_string(), value: match _s.size_unit { SizeUnitsRel::NanoMeter => "nm".to_string(), SizeUnitsRel::MicroMeter => "µm".to_string(), SizeUnitsRel::Pixels => "px".to_string(), SizeUnitsRel::Percent => "%".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string(), "%".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnitsRel :: Pixels) { SizeUnitsRel::NanoMeter => "nm".to_string(), SizeUnitsRel::MicroMeter => "µm".to_string(), SizeUnitsRel::Pixels => "px".to_string(), SizeUnitsRel::Percent => "%".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px", "%"], unit_of: &["min_coloc_size"], section: String::new() }], vec![ParameterDef { name: "multiplicity".to_string(), display_name: "Partners".to_string(), description: "Which overlapping objects count as partners.".to_string(), value: match _s.multiplicity { ObjectColocObjectsColocMultiplicitySettings::ManyToMany => "All partners".to_string(), ObjectColocObjectsColocMultiplicitySettings::OneToOne => "Only the best-overlapping partner".to_string(), ObjectColocObjectsColocMultiplicitySettings::MultiFor(_) => "Several partners only for selected classes".to_string() }, param_type: ParamType::Dropdown, options: vec!["All partners".to_string(), "Only the best-overlapping partner".to_string(), "Several partners only for selected classes".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectColocObjectsColocMultiplicitySettings :: ManyToMany) { ObjectColocObjectsColocMultiplicitySettings::ManyToMany => "All partners".to_string(), ObjectColocObjectsColocMultiplicitySettings::OneToOne => "Only the best-overlapping partner".to_string(), ObjectColocObjectsColocMultiplicitySettings::MultiFor(_) => "Several partners only for selected classes".to_string() }, advanced: false, option_advanced: vec![false, false, true], option_keys: &["many_to_many", "one_to_one", "multi_for"], unit_of: &[], section: String::new() }], match &_s.multiplicity { ObjectColocObjectsColocMultiplicitySettings::ManyToMany => vec![], ObjectColocObjectsColocMultiplicitySettings::OneToOne => vec![], ObjectColocObjectsColocMultiplicitySettings::MultiFor(__inner) => vec![ParameterDef { name: "multiplicity.0".to_string(), display_name: "Several partners only for selected classes".to_string(), description: "Only objects of these classes may have more than one partner; every\nother class in `classes_to_coloc` is capped to its best-overlapping\none. E.g. with `classes_to_coloc: [Cell, Spot]` and `MultiFor([Cell])`,\na cell can have any number of spots, but each spot one cell (the one\nit overlaps most). Kept for older pipelines - Relate Objects links\nspots to cells.".to_string(), value: __inner.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if __inner.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "class_for_overlapping_areas".to_string(), display_name: "Overlap regions as".to_string(), description: "Class of the overlapping area if needed\n\nIf defined the overlapping coloc area is added as new object and labeled with this class.\nIt is the area all the objects share (A∩B∩C with three classes) - only\nmade where they really do: an A object overlapping a B and a C object\nthat don't touch each other is colocalized, but gets no overlap\nregion.".to_string(), value: _s.class_for_overlapping_areas.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "mark_objects_of".to_string(), display_name: "Mark objects of".to_string(), description: "Optional: the objects of this class that colocalize also get the\nclass below (e.g. the ch1 spots overlapping a ch2 spot). `Unset`:\nthe colocalizing objects of every class.".to_string(), value: _s.mark_objects_of.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "mark_as".to_string(), display_name: "As".to_string(), description: "Optional: the class the colocalizing objects get (e.g. \"ch1 with\nch2\") - to count them per image or relate them to cells. `Unset`:\nonly the partners are recorded.\n\nMarked: the object overlaps an object of every other class, each on\nits own - not \"all of them share an area\" (see \"Colocalize\").".to_string(), value: _s.mark_as.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ColorDeconvolution(_s) => [vec![ParameterDef { name: "stains".to_string(), display_name: "Stains".to_string(), description: "The stains on the slide.".to_string(), value: match _s.stains { FiltersColorDeconvolutionStainVectorsSettings::HDab => "H-DAB".to_string(), FiltersColorDeconvolutionStainVectorsSettings::HE => "H&E".to_string(), FiltersColorDeconvolutionStainVectorsSettings::HEDab => "H-E-DAB".to_string(), FiltersColorDeconvolutionStainVectorsSettings::Custom { .. } => "Custom".to_string() }, param_type: ParamType::Dropdown, options: vec!["H-DAB".to_string(), "H&E".to_string(), "H-E-DAB".to_string(), "Custom".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersColorDeconvolutionStainVectorsSettings :: HDab) { FiltersColorDeconvolutionStainVectorsSettings::HDab => "H-DAB".to_string(), FiltersColorDeconvolutionStainVectorsSettings::HE => "H&E".to_string(), FiltersColorDeconvolutionStainVectorsSettings::HEDab => "H-E-DAB".to_string(), FiltersColorDeconvolutionStainVectorsSettings::Custom { .. } => "Custom".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["h_dab", "h_e", "h_e_dab", "custom"], unit_of: &[], section: String::new() }], match &_s.stains { FiltersColorDeconvolutionStainVectorsSettings::HDab => vec![], FiltersColorDeconvolutionStainVectorsSettings::HE => vec![], FiltersColorDeconvolutionStainVectorsSettings::HEDab => vec![], FiltersColorDeconvolutionStainVectorsSettings::Custom { stain_1_red, stain_1_green, stain_1_blue, stain_2_red, stain_2_green, stain_2_blue, stain_3_red, stain_3_green, stain_3_blue } => [vec![ParameterDef { name: "stains.stain_1_red".to_string(), display_name: "Stain 1 Red".to_string(), description: "".to_string(), value: format!("{}", stain_1_red), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.65f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_1_green".to_string(), display_name: "Stain 1 Green".to_string(), description: "".to_string(), value: format!("{}", stain_1_green), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.704f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_1_blue".to_string(), display_name: "Stain 1 Blue".to_string(), description: "".to_string(), value: format!("{}", stain_1_blue), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.286f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_2_red".to_string(), display_name: "Stain 2 Red".to_string(), description: "".to_string(), value: format!("{}", stain_2_red), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.268f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_2_green".to_string(), display_name: "Stain 2 Green".to_string(), description: "".to_string(), value: format!("{}", stain_2_green), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.57f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_2_blue".to_string(), display_name: "Stain 2 Blue".to_string(), description: "".to_string(), value: format!("{}", stain_2_blue), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.776f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_3_red".to_string(), display_name: "Stain 3 Red".to_string(), description: "".to_string(), value: format!("{}", stain_3_red), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_3_green".to_string(), display_name: "Stain 3 Green".to_string(), description: "".to_string(), value: format!("{}", stain_3_green), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stains.stain_3_blue".to_string(), display_name: "Stain 3 Blue".to_string(), description: "".to_string(), value: format!("{}", stain_3_blue), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }, vec![ParameterDef { name: "output".to_string(), display_name: "Keep".to_string(), description: "The stain the step keeps.".to_string(), value: match _s.output { FiltersColorDeconvolutionStainOutputSettings::Stain1 => "Stain 1 (Hematoxylin)".to_string(), FiltersColorDeconvolutionStainOutputSettings::Stain2 => "Stain 2 (DAB / Eosin)".to_string(), FiltersColorDeconvolutionStainOutputSettings::Stain3 => "Stain 3 (DAB in H-E-DAB / residual)".to_string() }, param_type: ParamType::Dropdown, options: vec!["Stain 1 (Hematoxylin)".to_string(), "Stain 2 (DAB / Eosin)".to_string(), "Stain 3 (DAB in H-E-DAB / residual)".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersColorDeconvolutionStainOutputSettings :: Stain1) { FiltersColorDeconvolutionStainOutputSettings::Stain1 => "Stain 1 (Hematoxylin)".to_string(), FiltersColorDeconvolutionStainOutputSettings::Stain2 => "Stain 2 (DAB / Eosin)".to_string(), FiltersColorDeconvolutionStainOutputSettings::Stain3 => "Stain 3 (DAB in H-E-DAB / residual)".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["stain1", "stain2", "stain3"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "background".to_string(), display_name: "Background (white)".to_string(), description: "The brightness of empty glass (no tissue), 0-255 whatever the image's\nbit depth - lower it when the scanner's background isn't pure white.".to_string(), value: format!("{}", _s.background), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 255.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (255.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ColorFilterCommand(_s) => [vec![ParameterDef { name: "range.min_h".to_string(), display_name: "Min. Hue".to_string(), description: "Minimum Hue angle in degrees [0.0, 360.0].".to_string(), value: format!("{}", _s.range.min_h), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 360.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "range.max_h".to_string(), display_name: "Max. Hue".to_string(), description: "Maximum Hue angle in degrees [0.0, 360.0].".to_string(), value: format!("{}", _s.range.max_h), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 360.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (360.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "range.min_s".to_string(), display_name: "Min. Sat.".to_string(), description: "Minimum Saturation normalized [0.0, 1.0].".to_string(), value: format!("{}", _s.range.min_s), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "range.max_s".to_string(), display_name: "Max. Sat.".to_string(), description: "Maximum Saturation normalized [0.0, 1.0].".to_string(), value: format!("{}", _s.range.max_s), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "range.min_v".to_string(), display_name: "Min. Brightness".to_string(), description: "Minimum Value (Brightness) normalized [0.0, 1.0].".to_string(), value: format!("{}", _s.range.min_v), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "range.max_v".to_string(), display_name: "Max. Brightness".to_string(), description: "Maximum Value (Brightness) normalized [0.0, 1.0].".to_string(), value: format!("{}", _s.range.max_v), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ColorToGrayscale(_s) => vec![ParameterDef { name: "method".to_string(), display_name: "Method".to_string(), description: "How the red, green and blue of a pixel become one gray value.".to_string(), value: match _s.method { FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness => "Brightness".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Red => "Red".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Green => "Green".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Blue => "Blue".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Average => "Average".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Maximum => "Maximum".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Darkness => "Darkness".to_string() }, param_type: ParamType::Dropdown, options: vec!["Brightness".to_string(), "Red".to_string(), "Green".to_string(), "Blue".to_string(), "Average".to_string(), "Maximum".to_string(), "Darkness".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersColorToGrayscaleGrayscaleMethodSettings :: Brightness) { FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness => "Brightness".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Red => "Red".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Green => "Green".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Blue => "Blue".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Average => "Average".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Maximum => "Maximum".to_string(), FiltersColorToGrayscaleGrayscaleMethodSettings::Darkness => "Darkness".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false], option_keys: &["brightness", "red", "green", "blue", "average", "maximum", "darkness"], unit_of: &[], section: String::new() }],
            Self::ConnectedComponents(_s) => vec![ParameterDef { name: "min_size".to_string(), display_name: "Min Size".to_string(), description: "Minimum object size, in pixels, an object must have to be kept.\n\nAfter labeling, connected components with a pixel count below this\nthreshold are discarded (their pixels are reset to background) and\nthe remaining object IDs are re-compacted to a contiguous range.\nUseful for suppressing noise/speckle artifacts before they reach\ndownstream measurement or classification steps. A value of 0 (the\ndefault) disables filtering.".to_string(), value: format!("{}", _s.min_size), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::DifferenceOfGaussians(_s) => [vec![ParameterDef { name: "sigma".to_string(), display_name: "Sigma".to_string(), description: "The scale σ of the spots to enhance (the narrower Gaussian; the\nwider one is 1.6 σ); as a guide, σ ≈\nspot radius / √2 (1.4 for spots of 4 px). Smaller details count as\nnoise, larger ones as background.".to_string(), value: format!("{}", _s.sigma), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 1000.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit `sigma` is expressed in.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["sigma"], section: String::new() }]].concat(),
            Self::DistanceTransform(_s) => [vec![ParameterDef { name: "threshold".to_string(), display_name: "Threshold".to_string(), description: "Values less than or equal to this are treated as background (distance = 0).".to_string(), value: format!("{}", _s.threshold), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "edges_are_background".to_string(), display_name: "Edges Are Background".to_string(), description: "If true, the pixels outside the image boundary are treated as background.".to_string(), value: format!("{}", _s.edges_are_background), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::EdgeDetectionCanny(_s) => [vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "Size of the Gaussian smoothing kernel.\n\nMust be an odd number (e.g., 3, 5). Larger values reduce\nnoise but can blur fine edge details.".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (usize::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold_min".to_string(), display_name: "Threshold Min".to_string(), description: "Lower bound for hysteresis thresholding [0.0, 1.0].\n\nEdges with a gradient intensity below this value are discarded.".to_string(), value: format!("{}", _s.threshold_min), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold_max".to_string(), display_name: "Threshold Max".to_string(), description: "Upper bound for hysteresis thresholding [0.0, 1.0].\n\nEdges with a gradient intensity above this value are considered\n\"strong\" and are automatically preserved.".to_string(), value: format!("{}", _s.threshold_max), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::EdgeDetectionSobel(_s) => vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "The size of the Sobel operator window.\n\nTypically 3. Larger values (5, 7) provide a more smoothed\ngradient but result in \"thicker\" edges. Must be an odd number.".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (usize::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::EnhanceContrast(_s) => [vec![ParameterDef { name: "saturated_pixels".to_string(), display_name: "Saturated Pixels".to_string(), description: "Percentage of pixels to \"clip\" from the top and bottom of the histogram.\n\nIn percent (0 - 100), split evenly between the darkest and the\nbrightest pixels, like ImageJ: 0.35 clips 0.175 % at each end. A small\nvalue (ImageJ's default is 0.35) ignores hot/dead pixels that would\notherwise prevent effective contrast stretching.".to_string(), value: format!("{}", _s.saturated_pixels), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalize".to_string(), display_name: "Normalize".to_string(), description: "Whether to linearly stretch the remaining pixel intensities to fill\nthe full [0.0, 1.0] range.".to_string(), value: format!("{}", _s.normalize), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "equalize_histogram".to_string(), display_name: "Equalize Histogram".to_string(), description: "Whether to apply Histogram Equalization.\n\nThis redistributes pixel intensities to achieve a uniform distribution,\nwhich is highly effective for images with low contrast but high noise.".to_string(), value: format!("{}", _s.equalize_histogram), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ExcludeImage(_s) => [vec![ParameterDef { name: "exclude_when".to_string(), display_name: "Exclude When".to_string(), description: "Excluded when one rule is met, or only when all of them are.".to_string(), value: match _s.exclude_when { MeasureExcludeImageExcludeWhenSettings::AnyRule => "Any Rule".to_string(), MeasureExcludeImageExcludeWhenSettings::AllRules => "All Rules".to_string() }, param_type: ParamType::Dropdown, options: vec!["Any Rule".to_string(), "All Rules".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureExcludeImageExcludeWhenSettings::default()) { MeasureExcludeImageExcludeWhenSettings::AnyRule => "Any Rule".to_string(), MeasureExcludeImageExcludeWhenSettings::AllRules => "All Rules".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["any_rule", "all_rules"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "rules".to_string(), display_name: "Rules".to_string(), description: "The rules: a measurement below or above a value.".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.rules.iter().map(|__item| [vec![ParameterDef { name: "measurement".to_string(), display_name: "Measurement".to_string(), description: "The measurement, made by an earlier step.".to_string(), value: __item.measurement.clone(), param_type: ParamType::Measurement, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "comparison".to_string(), display_name: "Comparison".to_string(), description: "Met when the measurement is below or above the value.".to_string(), value: match __item.comparison { MeasureExcludeImageRuleComparisonSettings::Below => "Below".to_string(), MeasureExcludeImageRuleComparisonSettings::Above => "Above".to_string() }, param_type: ParamType::Dropdown, options: vec!["Below".to_string(), "Above".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureExcludeImageRuleComparisonSettings::default()) { MeasureExcludeImageRuleComparisonSettings::Below => "Below".to_string(), MeasureExcludeImageRuleComparisonSettings::Above => "Above".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["below", "above"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "value".to_string(), display_name: "Value".to_string(), description: "The value, in the measurement's unit.".to_string(), value: format!("{}", __item.value), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f64::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat()).collect(), default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ExtractObjects(_s) => [vec![ParameterDef { name: "max_objects_before_fail".to_string(), display_name: "Max Objects Before Fail".to_string(), description: "Maximum allowed ROIs to extract.\n\nIf this limit is exceeded the pipeline fails.\nThis is a protection against memory overload.".to_string(), value: format!("{}", _s.max_objects_before_fail), param_type: ParamType::Label, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (100000i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "class_mapping".to_string(), display_name: "Class Mapping".to_string(), description: "Which object class the objects of a segmentation class get.\n\nWithout an entry, a segmentation class's objects get the project class\nwith the same number - what the Threshold's class choice means. Inside\na module, map to one of the module's own classes to keep the\nobjects internal to the module.".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.class_mapping.iter().map(|__item| [vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The segmentation class, as set by Threshold, Pixel classifier, ...".to_string(), value: format!("{}", __item.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass::default()).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "The object class its objects get: a project class, or inside a\nmodule one of the module's own classes.".to_string(), value: __item.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat()).collect(), default_value: String::new(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::FillHoles(_s) => vec![],
            Self::FillObjectHoles(_s) => vec![],
            Self::FindMaxima(_s) => [vec![ParameterDef { name: "radius".to_string(), display_name: "Radius".to_string(), description: "A pixel is a maximum only if no pixel within this radius is brighter.\nAbout half the spot diameter: smaller finds several maxima per spot,\nlarger merges neighbouring spots into one.".to_string(), value: format!("{}", _s.radius), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "radius_unit".to_string(), display_name: "Radius Unit".to_string(), description: "Unit `radius` is expressed in.".to_string(), value: match _s.radius_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["radius"], section: String::new() }], vec![ParameterDef { name: "cutoff".to_string(), display_name: "Cutoff".to_string(), description: "How the quality cut-off is chosen. A maximum's quality is the image's\nvalue at it.\n\nManual: maxima above `min_quality` are kept.\nOtsu: Otsu's method on the qualities of all maxima of the image\nsplits spots from noise peaks.\nNoise: maxima more than `noise_factor` times the image's noise above\nits background are kept - the same factor fits every exposure.\n\nWith Otsu and Noise `min_quality` stays the lowest cut-off, so an\nimage without spots doesn't turn its noise into spots.".to_string(), value: match _s.cutoff { SegmentationFindMaximaMaximaCutoffSettings::Manual => "Manual".to_string(), SegmentationFindMaximaMaximaCutoffSettings::Otsu => "Otsu".to_string(), SegmentationFindMaximaMaximaCutoffSettings::Noise { .. } => "Noise".to_string() }, param_type: ParamType::Dropdown, options: vec!["Manual".to_string(), "Otsu".to_string(), "Noise".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationFindMaximaMaximaCutoffSettings :: Manual) { SegmentationFindMaximaMaximaCutoffSettings::Manual => "Manual".to_string(), SegmentationFindMaximaMaximaCutoffSettings::Otsu => "Otsu".to_string(), SegmentationFindMaximaMaximaCutoffSettings::Noise { .. } => "Noise".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["manual", "otsu", "noise"], unit_of: &[], section: String::new() }], match &_s.cutoff { SegmentationFindMaximaMaximaCutoffSettings::Manual => vec![], SegmentationFindMaximaMaximaCutoffSettings::Otsu => vec![], SegmentationFindMaximaMaximaCutoffSettings::Noise { noise_factor } => vec![ParameterDef { name: "cutoff.noise_factor".to_string(), display_name: "Noise Factor".to_string(), description: "How many times the noise a maximum must lie above the\nbackground: 3 keeps few noise peaks, 5 hardly any; lower finds\nfainter spots and more noise.".to_string(), value: format!("{}", noise_factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (3.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "min_quality".to_string(), display_name: "Min Quality".to_string(), description: "Maxima with a quality at or below this value are dropped (with Otsu\nand Noise: the lowest cut-off).".to_string(), value: format!("{}", _s.min_quality), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "quality_unit".to_string(), display_name: "Quality Unit".to_string(), description: "Unit used for `min_quality`.\n\nbit: 0 - 255/65535\n%: 0 - 100.0\nrel: 0 - 1.0".to_string(), value: match _s.quality_unit { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, param_type: ParamType::PixelUnits, options: vec!["bit".to_string(), "%".to_string(), "rel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (PixelUnits :: Bit) { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "inside_segmentation".to_string(), display_name: "Inside Segmentation".to_string(), description: "Only maxima on pixels of the current segmentation (any class, e.g.\nfrom a Threshold before) count. Brighter pixels outside it still\nsuppress maxima within the radius.".to_string(), value: format!("{}", _s.inside_segmentation), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_at_edges".to_string(), display_name: "Exclude At Edges".to_string(), description: "Drop maxima closer to the image border than the radius.".to_string(), value: format!("{}", _s.exclude_at_edges), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The segmentation class the maxima get.".to_string(), value: format!("{}", _s.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass::default()).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::GaussianBlur(_s) => [vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "The size of the blur matrix.\n\nMust be an odd number (e.g., 3, 5, 7).".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Spinner, options: vec![], min: 3.0f32, max: 49.0f32, step: 2.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "sigma".to_string(), display_name: "Sigma".to_string(), description: "The standard deviation of the Gaussian kernel.\n\nHigher values create a more significant blur effect.\n$$N \\approx 6\\sigma + 1$$".to_string(), value: format!("{}", _s.sigma), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 8.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.34f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::GrowRegions(_s) => [vec![ParameterDef { name: "seeds".to_string(), display_name: "Seeds".to_string(), description: "Objects carrying this class are the seeds (e.g. the maxima of Find\nMaxima after Extract Objects, or nuclei): each grows into one region.".to_string(), value: _s.seeds.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "growth_channel".to_string(), display_name: "Growth Channel".to_string(), description: "The image the regions grow through: the pipeline's image at this\nstep (e.g. after a background subtraction), an image channel (the raw\nspot or nucleus stain) or a memory slot.".to_string(), value: match _s.growth_channel { ObjectGrowRegionsGrowChannelSettings::PipelineStep => "Pipeline Step".to_string(), ObjectGrowRegionsGrowChannelSettings::ImageChannel(_) => "Image Channel".to_string(), ObjectGrowRegionsGrowChannelSettings::Memory(_) => "Memory".to_string() }, param_type: ParamType::Dropdown, options: vec!["Pipeline Step".to_string(), "Image Channel".to_string(), "Memory".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsGrowChannelSettings :: PipelineStep) { ObjectGrowRegionsGrowChannelSettings::PipelineStep => "Pipeline Step".to_string(), ObjectGrowRegionsGrowChannelSettings::ImageChannel(_) => "Image Channel".to_string(), ObjectGrowRegionsGrowChannelSettings::Memory(_) => "Memory".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["pipeline_step", "image_channel", "memory"], unit_of: &[], section: String::new() }], match &_s.growth_channel { ObjectGrowRegionsGrowChannelSettings::PipelineStep => vec![], ObjectGrowRegionsGrowChannelSettings::ImageChannel(__inner) => vec![ParameterDef { name: "growth_channel.0".to_string(), display_name: "Image Channel".to_string(), description: "An image channel as it was read.".to_string(), value: __inner.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], ObjectGrowRegionsGrowChannelSettings::Memory(__inner) => vec![ParameterDef { name: "growth_channel.0".to_string(), display_name: "Memory".to_string(), description: "A memory slot as it is at this step (stored by Image Cache).".to_string(), value: ImageAddress::Memory({ let __m: &MemoryId = __inner; *__m }).to_param_value(), param_type: ParamType::ImageAddress, options: { let (kind, nr) = ImageAddress::Memory({ let __m: &MemoryId = __inner; *__m }).param_parts(); vec![kind.to_string(), nr.to_string(), "memory".to_string()] }, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "smoothing".to_string(), display_name: "Smoothing".to_string(), description: "Smooths the growth channel before growing (noisy images): the\ngrowth order, stop level, background and noise then come from the\nsmoothed pixels. The regions' intensities are still measured on the\nraw channel.".to_string(), value: match _s.smoothing { ObjectGrowRegionsSmoothingSettings::None => "None".to_string(), ObjectGrowRegionsSmoothingSettings::Gaussian { .. } => "Gaussian".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Gaussian".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsSmoothingSettings::default()) { ObjectGrowRegionsSmoothingSettings::None => "None".to_string(), ObjectGrowRegionsSmoothingSettings::Gaussian { .. } => "Gaussian".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["none", "gaussian"], unit_of: &[], section: String::new() }], match &_s.smoothing { ObjectGrowRegionsSmoothingSettings::None => vec![], ObjectGrowRegionsSmoothingSettings::Gaussian { sigma, unit } => [vec![ParameterDef { name: "smoothing.sigma".to_string(), display_name: "Sigma".to_string(), description: "The standard deviation of the Gaussian.".to_string(), value: format!("{}", sigma), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "smoothing.unit".to_string(), display_name: "Unit".to_string(), description: "Unit of `sigma`.".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["sigma"], section: String::new() }]].concat() }, vec![ParameterDef { name: "objects_are".to_string(), display_name: "Objects Are".to_string(), description: "Bright: objects brighter than their background (fluorescence).\nDark: objects darker than their background (brightfield, stains) -\neverything below then counts the other way round.".to_string(), value: match _s.objects_are { ObjectGrowRegionsPolaritySettings::Bright => "Bright".to_string(), ObjectGrowRegionsPolaritySettings::Dark => "Dark".to_string() }, param_type: ParamType::Dropdown, options: vec!["Bright".to_string(), "Dark".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsPolaritySettings :: Bright) { ObjectGrowRegionsPolaritySettings::Bright => "Bright".to_string(), ObjectGrowRegionsPolaritySettings::Dark => "Dark".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["bright", "dark"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "order".to_string(), display_name: "Order".to_string(), description: "Which neighbouring pixel joins a region next.\n\nIntensity: the brightest - a region spreads downhill from its peak.\nFor objects with a bright centre that fades out (spots, blobs).\nSimilarity: the one closest to the seed's value (the median of the\nseed's pixels) - a region covers what looks like its seed. For evenly\nbright objects (nuclei, organelles); larger seeds give a steadier\nvalue than a single pixel.".to_string(), value: match _s.order { ObjectGrowRegionsGrowthOrderSettings::Intensity => "Intensity".to_string(), ObjectGrowRegionsGrowthOrderSettings::Similarity => "Similarity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Intensity".to_string(), "Similarity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsGrowthOrderSettings :: Intensity) { ObjectGrowRegionsGrowthOrderSettings::Intensity => "Intensity".to_string(), ObjectGrowRegionsGrowthOrderSettings::Similarity => "Similarity".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["intensity", "similarity"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stop".to_string(), display_name: "Stop".to_string(), description: "Which pixels may join a region (the seed's own pixels always\nbelong to it).\n\nRelative, Noise: the background is the median of the pixels just\nbeyond `max_distance` around the seed (2 px wide ring), the noise\ntheir median absolute deviation × 1.4826.".to_string(), value: match _s.stop { ObjectGrowRegionsStopRuleSettings::Relative { .. } => "Relative".to_string(), ObjectGrowRegionsStopRuleSettings::Tolerance { .. } => "Tolerance".to_string(), ObjectGrowRegionsStopRuleSettings::Threshold { .. } => "Threshold".to_string(), ObjectGrowRegionsStopRuleSettings::Noise { .. } => "Noise".to_string() }, param_type: ParamType::Dropdown, options: vec!["Relative".to_string(), "Tolerance".to_string(), "Threshold".to_string(), "Noise".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsStopRuleSettings::default()) { ObjectGrowRegionsStopRuleSettings::Relative { .. } => "Relative".to_string(), ObjectGrowRegionsStopRuleSettings::Tolerance { .. } => "Tolerance".to_string(), ObjectGrowRegionsStopRuleSettings::Threshold { .. } => "Threshold".to_string(), ObjectGrowRegionsStopRuleSettings::Noise { .. } => "Noise".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["relative", "tolerance", "threshold", "noise"], unit_of: &[], section: String::new() }], match &_s.stop { ObjectGrowRegionsStopRuleSettings::Relative { fraction } => vec![ParameterDef { name: "stop.fraction".to_string(), display_name: "Fraction".to_string(), description: "The level between the background (0) and the seed (1).".to_string(), value: format!("{}", fraction), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], ObjectGrowRegionsStopRuleSettings::Tolerance { tolerance, unit } => [vec![ParameterDef { name: "stop.tolerance".to_string(), display_name: "Tolerance".to_string(), description: "How far a pixel may lie from the peak or seed value.".to_string(), value: format!("{}", tolerance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (10.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stop.unit".to_string(), display_name: "Unit".to_string(), description: "Unit of `tolerance` (bit: 0 - 255/65535, %: 0 - 100, rel: 0 - 1).".to_string(), value: match unit { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, param_type: ParamType::PixelUnits, options: vec!["bit".to_string(), "%".to_string(), "rel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (PixelUnits :: Bit) { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), ObjectGrowRegionsStopRuleSettings::Threshold { level, unit } => [vec![ParameterDef { name: "stop.level".to_string(), display_name: "Level".to_string(), description: "The level a pixel must lie above.".to_string(), value: format!("{}", level), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "stop.unit".to_string(), display_name: "Unit".to_string(), description: "Unit of `level` (bit: 0 - 255/65535, %: 0 - 100, rel: 0 - 1).".to_string(), value: match unit { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, param_type: ParamType::PixelUnits, options: vec!["bit".to_string(), "%".to_string(), "rel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (PixelUnits :: Bit) { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), ObjectGrowRegionsStopRuleSettings::Noise { noise_factor } => vec![ParameterDef { name: "stop.noise_factor".to_string(), display_name: "Noise Factor".to_string(), description: "How many times the noise a pixel must lie above the background.".to_string(), value: format!("{}", noise_factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (3.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "max_distance".to_string(), display_name: "Max Distance".to_string(), description: "How far a region reaches at most from its seed (from the nearest\nseed pixel). Also where the background is measured: a little more\nthan the largest object's radius.".to_string(), value: format!("{}", _s.max_distance), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (10.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "distance_unit".to_string(), display_name: "Distance Unit".to_string(), description: "Unit of `max_distance`.".to_string(), value: match _s.distance_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["max_distance"], section: String::new() }], vec![ParameterDef { name: "when_regions_meet".to_string(), display_name: "When Regions Meet".to_string(), description: "What happens where regions of different seeds meet.".to_string(), value: match _s.when_regions_meet { ObjectGrowRegionsMeetingSettings::Separate => "Separate".to_string(), ObjectGrowRegionsMeetingSettings::Overlap => "Overlap".to_string(), ObjectGrowRegionsMeetingSettings::Merge { .. } => "Merge".to_string() }, param_type: ParamType::Dropdown, options: vec!["Separate".to_string(), "Overlap".to_string(), "Merge".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectGrowRegionsMeetingSettings::default()) { ObjectGrowRegionsMeetingSettings::Separate => "Separate".to_string(), ObjectGrowRegionsMeetingSettings::Overlap => "Overlap".to_string(), ObjectGrowRegionsMeetingSettings::Merge { .. } => "Merge".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["separate", "overlap", "merge"], unit_of: &[], section: String::new() }], match &_s.when_regions_meet { ObjectGrowRegionsMeetingSettings::Separate => vec![], ObjectGrowRegionsMeetingSettings::Overlap => vec![], ObjectGrowRegionsMeetingSettings::Merge { max_valley } => vec![ParameterDef { name: "when_regions_meet.max_valley".to_string(), display_name: "Max Valley".to_string(), description: "The deepest valley merged, as a part of the dimmer region's\ncontrast (peak - background): 0.2 merges regions whose border\nlies at most 20 % below the dimmer peak. Two objects only\ntouching at their stop level never merge below 1 - the stop\nfraction.".to_string(), value: format!("{}", max_valley), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.2f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "mask".to_string(), display_name: "Mask".to_string(), description: "Regions only grow into pixels of objects carrying this class (e.g.\nthe thresholded cells). `Unset`: everywhere.".to_string(), value: _s.mask.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "The class the grown regions get.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_at_edges".to_string(), display_name: "Exclude At Edges".to_string(), description: "Discard regions that touch the image border.".to_string(), value: format!("{}", _s.exclude_at_edges), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Hessian(_s) => vec![ParameterDef { name: "mode".to_string(), display_name: "Mode".to_string(), description: "Determines which component of the Hessian matrix structure to extract.\n\nDepending on the mode, this can highlight interest points (blobs)\nor directional features (ridges).".to_string(), value: match _s.mode { FiltersHessianHessianModeSettings::Determinant => "Determinant".to_string(), FiltersHessianHessianModeSettings::EigenvaluesX => "Eigenvalues X".to_string(), FiltersHessianHessianModeSettings::EigenvaluesY => "Eigenvalues Y".to_string() }, param_type: ParamType::Dropdown, options: vec!["Determinant".to_string(), "Eigenvalues X".to_string(), "Eigenvalues Y".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersHessianHessianModeSettings::default()) { FiltersHessianHessianModeSettings::Determinant => "Determinant".to_string(), FiltersHessianHessianModeSettings::EigenvaluesX => "Eigenvalues X".to_string(), FiltersHessianHessianModeSettings::EigenvaluesY => "Eigenvalues Y".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["determinant", "eigenvalues_x", "eigenvalues_y"], unit_of: &[], section: String::new() }],
            Self::IlluminationCorrection(_s) => [vec![ParameterDef { name: "method".to_string(), display_name: "Method".to_string(), description: "How the illumination field is estimated from the image.".to_string(), value: match _s.method { FiltersIlluminationCorrectionCorrectionMethodSettings::Regular => "Regular".to_string(), FiltersIlluminationCorrectionCorrectionMethodSettings::Background => "Background".to_string() }, param_type: ParamType::Dropdown, options: vec!["Regular".to_string(), "Background".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersIlluminationCorrectionCorrectionMethodSettings::default()) { FiltersIlluminationCorrectionCorrectionMethodSettings::Regular => "Regular".to_string(), FiltersIlluminationCorrectionCorrectionMethodSettings::Background => "Background".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["regular", "background"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "block_size".to_string(), display_name: "Block Size".to_string(), description: "Block size, in pixels, used to reduce the image to a coarse\nillumination estimate before smoothing. Should be larger than the\nlargest foreground object, so objects are averaged/eroded away and\nonly the slow-varying illumination trend survives.".to_string(), value: format!("{}", _s.block_size), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 2000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (60usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "smoothing".to_string(), display_name: "Smoothing".to_string(), description: "Smoothing applied to the block-reduced field to remove blockiness.".to_string(), value: match _s.smoothing { FiltersIlluminationCorrectionSmoothingMethodSettings::None => "None".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { .. } => "Gaussian".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::Median { .. } => "Median".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial => "Fit Polynomial".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Gaussian".to_string(), "Median".to_string(), "Fit Polynomial".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersIlluminationCorrectionSmoothingMethodSettings::default()) { FiltersIlluminationCorrectionSmoothingMethodSettings::None => "None".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { .. } => "Gaussian".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::Median { .. } => "Median".to_string(), FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial => "Fit Polynomial".to_string() }, advanced: true, option_advanced: vec![false, false, false, false], option_keys: &["none", "gaussian", "median", "fit_polynomial"], unit_of: &[], section: String::new() }], match &_s.smoothing { FiltersIlluminationCorrectionSmoothingMethodSettings::None => vec![], FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { sigma } => vec![ParameterDef { name: "smoothing.sigma".to_string(), display_name: "Sigma".to_string(), description: "Standard deviation, in block-grid units.".to_string(), value: format!("{}", sigma), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 20.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], FiltersIlluminationCorrectionSmoothingMethodSettings::Median { radius } => vec![ParameterDef { name: "smoothing.radius".to_string(), display_name: "Radius".to_string(), description: "Neighborhood radius, in block-grid units.".to_string(), value: format!("{}", radius), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 20.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial => vec![] }, vec![ParameterDef { name: "apply_method".to_string(), display_name: "Apply Method".to_string(), description: "How the field is combined with the original image.".to_string(), value: match _s.apply_method { FiltersIlluminationCorrectionApplyMethodSettings::Divide => "Divide".to_string(), FiltersIlluminationCorrectionApplyMethodSettings::Subtract => "Subtract".to_string() }, param_type: ParamType::Dropdown, options: vec!["Divide".to_string(), "Subtract".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersIlluminationCorrectionApplyMethodSettings::default()) { FiltersIlluminationCorrectionApplyMethodSettings::Divide => "Divide".to_string(), FiltersIlluminationCorrectionApplyMethodSettings::Subtract => "Subtract".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["divide", "subtract"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "rescale".to_string(), display_name: "Rescale".to_string(), description: "Stretch the corrected image's intensities to fill the full\n`[0.0, 1.0]` range afterward - guards against `Divide` pushing\npreviously-dim regions above `1.0`.".to_string(), value: format!("{}", _s.rescale), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ImageCache(_s) => [vec![ParameterDef { name: "mode".to_string(), display_name: "Mode".to_string(), description: "Whether to save the current state to the cache or load a state from it.".to_string(), value: match _s.mode { MathImageCacheImageCacheModeSettings::Store => "Store".to_string(), MathImageCacheImageCacheModeSettings::Load => "Load".to_string() }, param_type: ParamType::Dropdown, options: vec!["Store".to_string(), "Load".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathImageCacheImageCacheModeSettings::default()) { MathImageCacheImageCacheModeSettings::Store => "Store".to_string(), MathImageCacheImageCacheModeSettings::Load => "Load".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["store", "load"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "address".to_string(), display_name: "Address".to_string(), description: "The unique identifier or memory slot where the image is stored.".to_string(), value: _s.address.to_param_value(), param_type: ParamType::ImageAddress, options: { let (kind, nr) = _s.address.param_parts(); vec![kind.to_string(), nr.to_string()] }, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageAddress::default()).to_param_value(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::ImageMath(_s) => [vec![ParameterDef { name: "operand".to_string(), display_name: "Operand".to_string(), description: "The specific mathematical or logical operator to apply.".to_string(), value: match _s.operand { MathImageMathOperandSettings::None => "None".to_string(), MathImageMathOperandSettings::Invert => "Invert".to_string(), MathImageMathOperandSettings::Add => "Add".to_string(), MathImageMathOperandSettings::Subtract => "Subtract".to_string(), MathImageMathOperandSettings::Multiply => "Multiply".to_string(), MathImageMathOperandSettings::Divide => "Divide".to_string(), MathImageMathOperandSettings::And => "And".to_string(), MathImageMathOperandSettings::Or => "Or".to_string(), MathImageMathOperandSettings::Xor => "Xor".to_string(), MathImageMathOperandSettings::Min => "Min".to_string(), MathImageMathOperandSettings::Max => "Max".to_string(), MathImageMathOperandSettings::Average => "Average".to_string(), MathImageMathOperandSettings::DifferenceType => "Difference Type".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Invert".to_string(), "Add".to_string(), "Subtract".to_string(), "Multiply".to_string(), "Divide".to_string(), "And".to_string(), "Or".to_string(), "Xor".to_string(), "Min".to_string(), "Max".to_string(), "Average".to_string(), "Difference Type".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathImageMathOperandSettings::default()) { MathImageMathOperandSettings::None => "None".to_string(), MathImageMathOperandSettings::Invert => "Invert".to_string(), MathImageMathOperandSettings::Add => "Add".to_string(), MathImageMathOperandSettings::Subtract => "Subtract".to_string(), MathImageMathOperandSettings::Multiply => "Multiply".to_string(), MathImageMathOperandSettings::Divide => "Divide".to_string(), MathImageMathOperandSettings::And => "And".to_string(), MathImageMathOperandSettings::Or => "Or".to_string(), MathImageMathOperandSettings::Xor => "Xor".to_string(), MathImageMathOperandSettings::Min => "Min".to_string(), MathImageMathOperandSettings::Max => "Max".to_string(), MathImageMathOperandSettings::Average => "Average".to_string(), MathImageMathOperandSettings::DifferenceType => "Difference Type".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false, false, false, false, false, false, false], option_keys: &["none", "invert", "add", "subtract", "multiply", "divide", "and", "or", "xor", "min", "max", "average", "difference_type"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "second_image_address".to_string(), display_name: "Second Image Address".to_string(), description: "The second image to use for the operation.".to_string(), value: _s.second_image_address.to_param_value(), param_type: ParamType::ImageAddress, options: { let (kind, nr) = _s.second_image_address.param_parts(); vec![kind.to_string(), nr.to_string()] }, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageAddress::default()).to_param_value(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "swap_operands".to_string(), display_name: "Swap Operands".to_string(), description: "If false, the calculation is `(Current Image OP Cached Image)`.\nIf true, the calculation is `(Cached Image OP Current Image)`.\n\nThis is critical for non-commutative operations like Subtraction or Division.".to_string(), value: format!("{}", _s.swap_operands), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::IntensityTransformation(_s) => [vec![ParameterDef { name: "mode".to_string(), display_name: "Mode".to_string(), description: "Determines whether to use automated enhancement or user-defined values.".to_string(), value: match _s.mode { FiltersIntensityTransformIntensityTransformModeSettings::Automatic => "Automatic".to_string(), FiltersIntensityTransformIntensityTransformModeSettings::Manual => "Manual".to_string() }, param_type: ParamType::Dropdown, options: vec!["Automatic".to_string(), "Manual".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersIntensityTransformIntensityTransformModeSettings::default()) { FiltersIntensityTransformIntensityTransformModeSettings::Automatic => "Automatic".to_string(), FiltersIntensityTransformIntensityTransformModeSettings::Manual => "Manual".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["automatic", "manual"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "contrast".to_string(), display_name: "Contrast".to_string(), description: "Contrast multiplier (gain).\n\nOnly active in manual mode.\nValues > 1.0 increase contrast, while values < 1.0 decrease it.".to_string(), value: format!("{}", _s.contrast), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "brightness".to_string(), display_name: "Brightness".to_string(), description: "Brightness offset (bias).\n\nOnly active in manual mode.\nPositive values brighten the image, negative values darken it.".to_string(), value: format!("{}", _s.brightness), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Laplacian(_s) => vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "The size of the discrete Laplacian aperture.\n\nTypically 3. Larger sizes (5, 7) approximate the Laplacian of Gaussian (LoG)\nmore closely but are more computationally expensive. Must be an odd number.".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Dropdown, options: vec!["3".to_string(), "5".to_string(), "7".to_string()], min: 3.0f32, max: 7.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::LaplacianOfGaussian(_s) => [vec![ParameterDef { name: "sigma".to_string(), display_name: "Sigma".to_string(), description: "The scale σ of the spots to enhance (Lindeberg's `t = σ²`). A\nGaussian spot of standard deviation σ responds most; as a guide, σ ≈\nspot radius / √2 (1.4 for spots of 4 px). Smaller details count as\nnoise, larger ones as background.".to_string(), value: format!("{}", _s.sigma), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 1000.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit `sigma` is expressed in.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["sigma"], section: String::new() }]].concat(),
            Self::LoadAnnotatedObjects(_s) => [vec![ParameterDef { name: "input_classes".to_string(), display_name: "Input Classes".to_string(), description: "Only load annotations carrying at least one of these classes.\n\nLeave empty to load every annotated object of the image.".to_string(), value: _s.input_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.input_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "Class added to every loaded object, so later steps can select them.\nSet to `Unset` to add none.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "keep_annotated_classes".to_string(), display_name: "Keep Annotated Classes".to_string(), description: "Keep the classes the objects were given while annotating.\n\nTurn off to start from `output_class` alone.".to_string(), value: format!("{}", _s.keep_annotated_classes), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (false)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "use_on".to_string(), display_name: "Use on".to_string(), description: "On which planes an annotation is used: where it was drawn, or on\nevery plane (and time point) - e.g. a region outlined once.".to_string(), value: match _s.use_on { ObjectLoadAnnotatedObjectsAnnotationUseSettings::OwnPlane => "Its own plane".to_string(), ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlane => "Every plane".to_string(), ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlaneAndTimePoint => "Every plane and time point".to_string() }, param_type: ParamType::Dropdown, options: vec!["Its own plane".to_string(), "Every plane".to_string(), "Every plane and time point".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectLoadAnnotatedObjectsAnnotationUseSettings :: OwnPlane) { ObjectLoadAnnotatedObjectsAnnotationUseSettings::OwnPlane => "Its own plane".to_string(), ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlane => "Every plane".to_string(), ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlaneAndTimePoint => "Every plane and time point".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["own_plane", "every_plane", "every_plane_and_time_point"], unit_of: &[], section: String::new() }]].concat(),
            Self::LoadChannel(_s) => [vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The image channel to load.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "projection".to_string(), display_name: "Projection".to_string(), description: "Optional z projection setting\n\nIf set to Auto the global z-projection setting from the project is used.\nIf not Auto the image channel is loaded with the given z-projection settings.".to_string(), value: match _s.projection { MathLoadChannelChannelZProjectionSettings::Auto => "Auto".to_string(), MathLoadChannelChannelZProjectionSettings::None => "None".to_string(), MathLoadChannelChannelZProjectionSettings::MaxIntensity => "Max Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::MinIntensity => "Min Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::AvgIntensity => "Avg Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::SumIntensity => "Sum Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::TakeTheMiddle => "Take The Middle".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "None".to_string(), "Max Intensity".to_string(), "Min Intensity".to_string(), "Avg Intensity".to_string(), "Sum Intensity".to_string(), "Take The Middle".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathLoadChannelChannelZProjectionSettings :: Auto) { MathLoadChannelChannelZProjectionSettings::Auto => "Auto".to_string(), MathLoadChannelChannelZProjectionSettings::None => "None".to_string(), MathLoadChannelChannelZProjectionSettings::MaxIntensity => "Max Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::MinIntensity => "Min Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::AvgIntensity => "Avg Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::SumIntensity => "Sum Intensity".to_string(), MathLoadChannelChannelZProjectionSettings::TakeTheMiddle => "Take The Middle".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false], option_keys: &["auto", "none", "max_intensity", "min_intensity", "avg_intensity", "sum_intensity", "take_the_middle"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "z_index".to_string(), display_name: "Z Index".to_string(), description: "With projection None: the z-plane loaded (0 = the first).".to_string(), value: format!("{}", _s.z_index), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureFilamentTree(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"tree_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segments".to_string(), display_name: "Segments".to_string(), description: "The segments measured (Trace Filaments' output class).".to_string(), value: _s.segments.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "somata".to_string(), display_name: "Somata".to_string(), description: "The somata (Trace Filaments' seeds): the per-neuron values go on them.".to_string(), value: _s.somata.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureImageAreaOccupied(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"area_occupied_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "The objects whose area is measured.".to_string(), value: _s.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureImageColocalization(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"coloc_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel_a".to_string(), display_name: "Channel A".to_string(), description: "The first channel (A).".to_string(), value: _s.channel_a.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel_b".to_string(), display_name: "Channel B".to_string(), description: "The second channel (B).".to_string(), value: _s.channel_b.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx (1)).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold_percent".to_string(), display_name: "Threshold (% of maximum)".to_string(), description: "A pixel counts for Manders, the overlap and RWC when it is brighter\nthan this percentage of its channel's maximum (in the image).".to_string(), value: format!("{}", _s.threshold_percent), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (15.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "costes".to_string(), display_name: "Costes thresholds".to_string(), description: "Manders with Costes' automatic thresholds, and how they are found.".to_string(), value: match _s.costes { MeasureColocalizationCostesMethodSettings::Off => "Off".to_string(), MeasureColocalizationCostesMethodSettings::Faster => "Faster".to_string(), MeasureColocalizationCostesMethodSettings::Fast => "Fast".to_string(), MeasureColocalizationCostesMethodSettings::Accurate => "Accurate".to_string() }, param_type: ParamType::Dropdown, options: vec!["Off".to_string(), "Faster".to_string(), "Fast".to_string(), "Accurate".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureColocalizationCostesMethodSettings :: Faster) { MeasureColocalizationCostesMethodSettings::Off => "Off".to_string(), MeasureColocalizationCostesMethodSettings::Faster => "Faster".to_string(), MeasureColocalizationCostesMethodSettings::Fast => "Fast".to_string(), MeasureColocalizationCostesMethodSettings::Accurate => "Accurate".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["off", "faster", "fast", "accurate"], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureImageIntensity(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"intensity_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel to measure.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureImageQuality(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"quality_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel to measure.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureImageTexture(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"texture_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel measured.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "scale".to_string(), display_name: "Scale [px]".to_string(), description: "How far apart the two pixels of a pair are, in pixels - about the\nsize of the texture's grain.".to_string(), value: format!("{}", _s.scale), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (3u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "gray_levels".to_string(), display_name: "Gray levels".to_string(), description: "The gray levels the 8-bit values are rescaled to (2 to 256): fewer\nare faster and less noisy, more see finer differences.".to_string(), value: format!("{}", _s.gray_levels), param_type: ParamType::Spinner, options: vec![], min: 2.0f32, max: 256.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (256u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "directions".to_string(), display_name: "Directions".to_string(), description: "One value per feature (the mean of the directions) or one per\ndirection.".to_string(), value: match _s.directions { MeasureTextureTextureDirectionsSettings::Mean => "Mean of the directions".to_string(), MeasureTextureTextureDirectionsSettings::Each => "Each direction".to_string() }, param_type: ParamType::Dropdown, options: vec!["Mean of the directions".to_string(), "Each direction".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureTextureTextureDirectionsSettings :: Mean) { MeasureTextureTextureDirectionsSettings::Mean => "Mean of the directions".to_string(), MeasureTextureTextureDirectionsSettings::Each => "Each direction".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["mean", "each"], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectColocalization(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"object_coloc_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The objects measured.".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel_a".to_string(), display_name: "Channel A".to_string(), description: "The first channel (A).".to_string(), value: _s.channel_a.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel_b".to_string(), display_name: "Channel B".to_string(), description: "The second channel (B).".to_string(), value: _s.channel_b.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx (1)).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold_percent".to_string(), display_name: "Threshold (% of maximum)".to_string(), description: "A pixel counts for Manders, the overlap and RWC when it is brighter\nthan this percentage of its channel's maximum (in the object).".to_string(), value: format!("{}", _s.threshold_percent), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (15.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "costes".to_string(), display_name: "Costes thresholds".to_string(), description: "Manders with Costes' automatic thresholds (the whole image's), and\nhow they are found.".to_string(), value: match _s.costes { MeasureColocalizationCostesMethodSettings::Off => "Off".to_string(), MeasureColocalizationCostesMethodSettings::Faster => "Faster".to_string(), MeasureColocalizationCostesMethodSettings::Fast => "Fast".to_string(), MeasureColocalizationCostesMethodSettings::Accurate => "Accurate".to_string() }, param_type: ParamType::Dropdown, options: vec!["Off".to_string(), "Faster".to_string(), "Fast".to_string(), "Accurate".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureColocalizationCostesMethodSettings :: Faster) { MeasureColocalizationCostesMethodSettings::Off => "Off".to_string(), MeasureColocalizationCostesMethodSettings::Faster => "Faster".to_string(), MeasureColocalizationCostesMethodSettings::Fast => "Fast".to_string(), MeasureColocalizationCostesMethodSettings::Accurate => "Accurate".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["off", "faster", "fast", "accurate"], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectDistanceToParent(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"parent_distance_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "children".to_string(), display_name: "Children".to_string(), description: "The children measured (e.g. spots).".to_string(), value: _s.children.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "parent_class".to_string(), display_name: "Parent".to_string(), description: "The class of their parent (as linked by Relate Objects, e.g. Cell).".to_string(), value: _s.parent_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectNeighbors(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"neighbors_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The objects measured.".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "neighbors".to_string(), display_name: "Neighbors".to_string(), description: "The objects that count as neighbours (unset: the measured objects\nthemselves).".to_string(), value: _s.neighbors.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "method".to_string(), display_name: "Neighbors are".to_string(), description: "Which objects count as neighbours.".to_string(), value: match _s.method { MeasureObjectNeighborsNeighborMethodSettings::ExpandUntilAdjacent => "Expand until adjacent".to_string(), MeasureObjectNeighborsNeighborMethodSettings::Adjacent => "Adjacent".to_string(), MeasureObjectNeighborsNeighborMethodSettings::WithinDistance => "Within a distance".to_string() }, param_type: ParamType::Dropdown, options: vec!["Expand until adjacent".to_string(), "Adjacent".to_string(), "Within a distance".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureObjectNeighborsNeighborMethodSettings :: ExpandUntilAdjacent) { MeasureObjectNeighborsNeighborMethodSettings::ExpandUntilAdjacent => "Expand until adjacent".to_string(), MeasureObjectNeighborsNeighborMethodSettings::Adjacent => "Adjacent".to_string(), MeasureObjectNeighborsNeighborMethodSettings::WithinDistance => "Within a distance".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["expand_until_adjacent", "adjacent", "within_distance"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "distance".to_string(), display_name: "Distance [px]".to_string(), description: "With \"Within a distance\": how far, in pixels.".to_string(), value: format!("{}", _s.distance), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (5u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectShape(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"shape_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The objects measured.".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectSholl(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"sholl_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The skeletons measured (the skeleton class of Skeletonize Objects).".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "centre_from".to_string(), display_name: "Centre From".to_string(), description: "The class of the centres (e.g. the somata), linked to the skeletons\nas their parents by Relate Objects: the circles are around its\ncentroid. Unset: around the skeleton's own centroid.".to_string(), value: _s.centre_from.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "ring_step".to_string(), display_name: "Ring Step".to_string(), description: "The distance between two circles.".to_string(), value: format!("{}", _s.ring_step), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (10.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "first_radius".to_string(), display_name: "First Radius".to_string(), description: "The radius of the first circle. 0: one step.".to_string(), value: format!("{}", _s.first_radius), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "last_radius".to_string(), display_name: "Last Radius".to_string(), description: "The radius of the last circle. 0: up to the farthest skeleton pixel.\nSet it to compare neurons at the same radii.".to_string(), value: format!("{}", _s.last_radius), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of the radii and the step.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["ring_step", "first_radius", "last_radius"], section: String::new() }]].concat(),
            Self::MeasureObjectSkeleton(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"skeleton_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The skeletons measured (the skeleton class of Skeletonize Objects).".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "diameter_from".to_string(), display_name: "Diameter From".to_string(), description: "The class of the objects the skeletons were made of (e.g. the\nneurites), linked to them as their parents by Relate Objects: the\ndiameter is twice the distance from the skeleton to their outline.\nUnset: no diameter.".to_string(), value: _s.diameter_from.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureObjectTexture(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"object_texture_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The objects measured.".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel measured.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "scale".to_string(), display_name: "Scale [px]".to_string(), description: "How far apart the two pixels of a pair are, in pixels - about the\nsize of the texture's grain.".to_string(), value: format!("{}", _s.scale), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (3u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "gray_levels".to_string(), display_name: "Gray levels".to_string(), description: "The gray levels the 8-bit values are rescaled to (2 to 256): fewer\nare faster and less noisy, more see finer differences.".to_string(), value: format!("{}", _s.gray_levels), param_type: ParamType::Spinner, options: vec![], min: 2.0f32, max: 256.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (256u32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "directions".to_string(), display_name: "Directions".to_string(), description: "One value per feature (the mean of the directions) or one per\ndirection.".to_string(), value: match _s.directions { MeasureTextureTextureDirectionsSettings::Mean => "Mean of the directions".to_string(), MeasureTextureTextureDirectionsSettings::Each => "Each direction".to_string() }, param_type: ParamType::Dropdown, options: vec!["Mean of the directions".to_string(), "Each direction".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MeasureTextureTextureDirectionsSettings :: Mean) { MeasureTextureTextureDirectionsSettings::Mean => "Mean of the directions".to_string(), MeasureTextureTextureDirectionsSettings::Each => "Each direction".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["mean", "each"], unit_of: &[], section: String::new() }]].concat(),
            Self::MeasureTrackMotion(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "The step's ID, unique in the project - its values' keys start with\nit (\"motion_01/...\").".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "objects".to_string(), display_name: "Objects".to_string(), description: "The tracked objects measured (a tracking step must come before).".to_string(), value: _s.objects.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_step".to_string(), display_name: "Min Step".to_string(), description: "Steps shorter than this are joined with the next ones before the\nturning angle is taken - jitter of the centre isn't turning. The\npath and speeds use every step.".to_string(), value: format!("{}", _s.min_step), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of the minimum step.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_step"], section: String::new() }], vec![ParameterDef { name: "average_over".to_string(), display_name: "Average Over".to_string(), description: "The average path (for VAP, STR, WOB, ALH, BCF): each position is\nthe mean of the positions this many time points before and after it.".to_string(), value: format!("{}", _s.average_over), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "drift_reference".to_string(), display_name: "Drift Reference".to_string(), description: "Objects that don't move by themselves (e.g. immotile cells, beads),\ntracked too: their median step is the image's drift and is taken\naway first. Unset: no drift correction.".to_string(), value: _s.drift_reference.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::MedianSubtract(_s) => vec![ParameterDef { name: "radius".to_string(), display_name: "Radius".to_string(), description: "The radius of the neighborhood used to estimate the background.\n\nFeatures smaller than this radius will be preserved, while\nlarger structures will be treated as background and removed.".to_string(), value: format!("{}", _s.radius), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f64::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::MorphologicalCommand(_s) => [vec![ParameterDef { name: "op".to_string(), display_name: "Op".to_string(), description: "The transformation type (e.g., Dilate, Erode).".to_string(), value: match _s.op { MorphologyMorphologicalTransformationMorphOpsSettings::Dilate => "Dilate".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Erode => "Erode".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Open => "Open".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Close => "Close".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Gradient => "Gradient".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::WhiteTopHat => "White Top Hat".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::BlackTopHat => "Black Top Hat".to_string() }, param_type: ParamType::Dropdown, options: vec!["Dilate".to_string(), "Erode".to_string(), "Open".to_string(), "Close".to_string(), "Gradient".to_string(), "White Top Hat".to_string(), "Black Top Hat".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MorphologyMorphologicalTransformationMorphOpsSettings::default()) { MorphologyMorphologicalTransformationMorphOpsSettings::Dilate => "Dilate".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Erode => "Erode".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Open => "Open".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Close => "Close".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::Gradient => "Gradient".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::WhiteTopHat => "White Top Hat".to_string(), MorphologyMorphologicalTransformationMorphOpsSettings::BlackTopHat => "Black Top Hat".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false], option_keys: &["dilate", "erode", "open", "close", "gradient", "white_top_hat", "black_top_hat"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "kernel_shape".to_string(), display_name: "Kernel Shape".to_string(), description: "The shape of the structuring element.".to_string(), value: match _s.kernel_shape { MorphologyMorphologicalTransformationKernelShapesSettings::Disk => "Disk".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse => "Ellipse".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Square => "Square".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Rectangle => "Rectangle".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Diamond => "Diamond".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Octagon => "Octagon".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Star => "Star".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Cross => "Cross".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineHorizontal => "Line Horizontal".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineVertical => "Line Vertical".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal45 => "Line Diagonal 45".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135 => "Line Diagonal 135".to_string() }, param_type: ParamType::Dropdown, options: vec!["Disk".to_string(), "Ellipse".to_string(), "Square".to_string(), "Rectangle".to_string(), "Diamond".to_string(), "Octagon".to_string(), "Star".to_string(), "Cross".to_string(), "Line Horizontal".to_string(), "Line Vertical".to_string(), "Line Diagonal 45".to_string(), "Line Diagonal 135".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MorphologyMorphologicalTransformationKernelShapesSettings::default()) { MorphologyMorphologicalTransformationKernelShapesSettings::Disk => "Disk".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse => "Ellipse".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Square => "Square".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Rectangle => "Rectangle".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Diamond => "Diamond".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Octagon => "Octagon".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Star => "Star".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::Cross => "Cross".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineHorizontal => "Line Horizontal".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineVertical => "Line Vertical".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal45 => "Line Diagonal 45".to_string(), MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135 => "Line Diagonal 135".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false, false, false, false, false, false], option_keys: &["disk", "ellipse", "square", "rectangle", "diamond", "octagon", "star", "cross", "line_horizontal", "line_vertical", "line_diagonal45", "line_diagonal135"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "size".to_string(), display_name: "Size".to_string(), description: "The size of the structuring element: a radius, or a width and height.".to_string(), value: match _s.size { MorphologyMorphologicalTransformationKernelSizingSettings::Radius { .. } => "Radius".to_string(), MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize { .. } => "Kernel Size".to_string() }, param_type: ParamType::Dropdown, options: vec!["Radius".to_string(), "Kernel Size".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MorphologyMorphologicalTransformationKernelSizingSettings::default()) { MorphologyMorphologicalTransformationKernelSizingSettings::Radius { .. } => "Radius".to_string(), MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize { .. } => "Kernel Size".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["radius", "kernel_size"], unit_of: &[], section: String::new() }], match &_s.size { MorphologyMorphologicalTransformationKernelSizingSettings::Radius { radius } => vec![ParameterDef { name: "size.radius".to_string(), display_name: "Radius".to_string(), description: "How far the kernel reaches from its centre pixel, in pixels.\n0 is the centre pixel alone.".to_string(), value: format!("{}", radius), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 2048.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (1usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize { width, height } => [vec![ParameterDef { name: "size.width".to_string(), display_name: "Width".to_string(), description: "The width in pixels. Must be an odd number (1, 3, 5, ...), so\nthe kernel has a centre pixel - an even size would shift objects.".to_string(), value: format!("{}", width), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 4097.0f32, step: 2.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "size.height".to_string(), display_name: "Height".to_string(), description: "The height in pixels, an odd number like the width.".to_string(), value: format!("{}", height), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 4097.0f32, step: 2.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }].concat(),
            Self::ObjectMath(_s) => [vec![ParameterDef { name: "operation".to_string(), display_name: "Operation".to_string(), description: "Boolean set operation to apply".to_string(), value: match _s.operation { ObjectObjectMathObjectSetOperationSettings::And => "And".to_string(), ObjectObjectMathObjectSetOperationSettings::Or => "Or".to_string(), ObjectObjectMathObjectSetOperationSettings::Xor => "Xor".to_string(), ObjectObjectMathObjectSetOperationSettings::Subtract => "Subtract".to_string() }, param_type: ParamType::Dropdown, options: vec!["And".to_string(), "Or".to_string(), "Xor".to_string(), "Subtract".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectObjectMathObjectSetOperationSettings::default()) { ObjectObjectMathObjectSetOperationSettings::And => "And".to_string(), ObjectObjectMathObjectSetOperationSettings::Or => "Or".to_string(), ObjectObjectMathObjectSetOperationSettings::Xor => "Xor".to_string(), ObjectObjectMathObjectSetOperationSettings::Subtract => "Subtract".to_string() }, advanced: false, option_advanced: vec![false, false, false, false], option_keys: &["and", "or", "xor", "subtract"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "input_class".to_string(), display_name: "Input Class".to_string(), description: "ROIs carrying this class are the left-hand operand (\"A\").".to_string(), value: _s.input_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "other_class".to_string(), display_name: "Other Class".to_string(), description: "ROIs carrying this class are the right-hand operand (\"B\").".to_string(), value: _s.other_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "other_filter_classes".to_string(), display_name: "Other Filter Classes".to_string(), description: "Optional additional label filters applied to `other_class` objects.\n\nOnly `other_class` objects that carry all listed classes are used.".to_string(), value: _s.other_filter_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.other_filter_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "size_unit".to_string(), display_name: "Size Unit".to_string(), description: "Size unit for `min_overlap_size`".to_string(), value: match _s.size_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: true, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_overlap_size"], section: String::new() }], vec![ParameterDef { name: "min_overlap_size".to_string(), display_name: "Min Overlap Size".to_string(), description: "Minimum overlap before an `other_class` object is treated as a partner\nof an input object; objects overlapping less than this are ignored.\nAn area in 2D, a volume in 3D.".to_string(), value: format!("{}", _s.min_overlap_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "If unset, the result replaces the input object in place.\n\nIf set, a new object carrying this class is created for each input object instead,\nleaving the input object untouched.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "keep_unmatched".to_string(), display_name: "Keep Unmatched".to_string(), description: "When an input object has no qualifying overlapping partner: keep it unchanged in\nthe output (true), or drop it entirely - no output for it at all - (false).\n\nNote this is a policy override, not the literal mathematical result: e.g. for\n`And`, the true result of \"A and nothing\" is empty, but `keep_unmatched = true`\nstill leaves A untouched rather than emitting a zero-area object.\n\nAn input object that has partners but whose result is empty is not \"unmatched\":\nthe result is empty, so there is nothing to keep regardless of this setting - no\noutput object is created, and in place the input object is removed. Unlike\nCellProfiler, which keeps zero-area objects to keep its label numbers one-to-one,\nnone are kept here, as they would leak NaN/zero measurements into statistics.".to_string(), value: format!("{}", _s.keep_unmatched), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::PixelClassifier(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "Path to a trained pixel classifier model, saved from the AI training dialog.".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::EVANALYZER_TRAINED_AI_MODELS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_mapping".to_string(), display_name: "Segmentation Mapping".to_string(), description: "Maps the model's predicted classes to this project's segmentation classes.".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.segmentation_mapping.iter().map(|__item| [vec![ParameterDef { name: "model_class".to_string(), display_name: "Model Class".to_string(), description: "The class the classifier model predicts.".to_string(), value: format!("{}", __item.model_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (ModelSegmentationClass::default()).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The project's own segmentation class pixels predicted as\n`model_class` are written as.".to_string(), value: format!("{}", __item.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass::default()).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat()).collect(), default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_certainty".to_string(), display_name: "Min Certainty".to_string(), description: "Pixels the model is less sure about than this become background (0 = off).\nThe certainty is the share of trees (random forest) or neighbours (KNN) voting for the class, or the probability of the class (MLP).".to_string(), value: format!("{}", _s.min_certainty), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Propagation(_s) => [vec![ParameterDef { name: "seeds".to_string(), display_name: "Seeds".to_string(), description: "Objects carrying this class are the seeds (e.g. nuclei): each grows\ninto one region.".to_string(), value: _s.seeds.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "growth_channel".to_string(), display_name: "Growth Channel".to_string(), description: "The channel the regions grow through (e.g. the cell or membrane\nstain).".to_string(), value: _s.growth_channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "mask".to_string(), display_name: "Mask".to_string(), description: "Regions only cover pixels of objects carrying this class (e.g. the\nthresholded cell stain). `Unset`: the whole image.".to_string(), value: _s.mask.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "regularization".to_string(), display_name: "Regularization".to_string(), description: "How much plain distance counts against the change in brightness\n(λ): larger values split more by distance, `0` by brightness only.".to_string(), value: format!("{}", _s.regularization), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.05f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "The class the grown regions get.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_at_edges".to_string(), display_name: "Exclude At Edges".to_string(), description: "Discard regions that touch the image border.".to_string(), value: format!("{}", _s.exclude_at_edges), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::RankFilter(_s) => [vec![ParameterDef { name: "radius".to_string(), display_name: "Radius".to_string(), description: "The circular radius of the neighborhood to consider.\n\nA radius of 1.0 roughly corresponds to a 3x3 square, while larger\nvalues increase the effect's strength and computational cost.".to_string(), value: format!("{}", _s.radius), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f64::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "filter_type".to_string(), display_name: "Filter Type".to_string(), description: "The specific ranking algorithm to apply to the neighborhood.".to_string(), value: match _s.filter_type { FiltersRankFilterRankFilterTypeSettings::Median => "Median".to_string(), FiltersRankFilterRankFilterTypeSettings::Min => "Min".to_string(), FiltersRankFilterRankFilterTypeSettings::Max => "Max".to_string(), FiltersRankFilterRankFilterTypeSettings::Mean => "Mean".to_string(), FiltersRankFilterRankFilterTypeSettings::Outliers(_) => "Outliers".to_string() }, param_type: ParamType::Dropdown, options: vec!["Median".to_string(), "Min".to_string(), "Max".to_string(), "Mean".to_string(), "Outliers".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersRankFilterRankFilterTypeSettings::default()) { FiltersRankFilterRankFilterTypeSettings::Median => "Median".to_string(), FiltersRankFilterRankFilterTypeSettings::Min => "Min".to_string(), FiltersRankFilterRankFilterTypeSettings::Max => "Max".to_string(), FiltersRankFilterRankFilterTypeSettings::Mean => "Mean".to_string(), FiltersRankFilterRankFilterTypeSettings::Outliers(_) => "Outliers".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false], option_keys: &["median", "min", "max", "mean", "outliers"], unit_of: &[], section: String::new() }], match &_s.filter_type { FiltersRankFilterRankFilterTypeSettings::Median => vec![], FiltersRankFilterRankFilterTypeSettings::Min => vec![], FiltersRankFilterRankFilterTypeSettings::Max => vec![], FiltersRankFilterRankFilterTypeSettings::Mean => vec![], FiltersRankFilterRankFilterTypeSettings::Outliers(__inner) => vec![ParameterDef { name: "filter_type.0".to_string(), display_name: "Outliers".to_string(), description: "Replaces a pixel only if it deviates from the neighborhood median\nby more than the specified threshold.".to_string(), value: format!("{}", __inner), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }].concat(),
            Self::RelateObjects(_s) => [vec![ParameterDef { name: "child_classes".to_string(), display_name: "Children".to_string(), description: "The objects to link to a parent (e.g. spots).".to_string(), value: _s.child_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.child_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "parent_classes".to_string(), display_name: "Parents".to_string(), description: "The classes of the objects they belong to (e.g. Cell); a child gets\nat most one parent of each.".to_string(), value: _s.parent_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.parent_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "rule".to_string(), display_name: "A child belongs to the parent if".to_string(), description: "How a child is matched to a parent.".to_string(), value: match _s.rule { ObjectRelateObjectsRelateRuleSettings::CentreInside => "Its centre is in the parent".to_string(), ObjectRelateObjectsRelateRuleSettings::LargestOverlap => "It overlaps the parent most".to_string() }, param_type: ParamType::Dropdown, options: vec!["Its centre is in the parent".to_string(), "It overlaps the parent most".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectRelateObjectsRelateRuleSettings :: CentreInside) { ObjectRelateObjectsRelateRuleSettings::CentreInside => "Its centre is in the parent".to_string(), ObjectRelateObjectsRelateRuleSettings::LargestOverlap => "It overlaps the parent most".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["centre_inside", "largest_overlap"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "remove_without_parent".to_string(), display_name: "Remove children without a parent".to_string(), description: "Remove the children that don't get a parent of every parent class\n(e.g. keep only the spots inside cells).".to_string(), value: format!("{}", _s.remove_without_parent), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::RollingBall(_s) => [vec![ParameterDef { name: "radius".to_string(), display_name: "Radius".to_string(), description: "The radius of the ball or paraboloid in pixels.\n\nThis should be at least as large as the radius of the largest\nobject in the image that is not part of the background.".to_string(), value: format!("{}", _s.radius), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 64.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (4.0f64)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "ball_type".to_string(), display_name: "Ball Type".to_string(), description: "The geometric shape of the rolling structural element.".to_string(), value: match _s.ball_type { FiltersRollingBallBallTypeSettings::Ball => "Ball".to_string(), FiltersRollingBallBallTypeSettings::Paraboloid => "Paraboloid".to_string() }, param_type: ParamType::Dropdown, options: vec!["Ball".to_string(), "Paraboloid".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersRollingBallBallTypeSettings::default()) { FiltersRollingBallBallTypeSettings::Ball => "Ball".to_string(), FiltersRollingBallBallTypeSettings::Paraboloid => "Paraboloid".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["ball", "paraboloid"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "pre_smooth".to_string(), display_name: "Pre Smooth".to_string(), description: "".to_string(), value: format!("{}", _s.pre_smooth), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::SaveImage(_s) => [vec![ParameterDef { name: "name".to_string(), display_name: "Name".to_string(), description: "Name the image should be stord under".to_string(), value: _s.name.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "source".to_string(), display_name: "Source".to_string(), description: "Which image from the pipeline should be stored".to_string(), value: match _s.source { MathSaveImageImageSourceSettings::Image => "Image".to_string(), MathSaveImageImageSourceSettings::InstanceMap => "Instance Map".to_string(), MathSaveImageImageSourceSettings::SegmentationMask => "Segmentation Mask".to_string() }, param_type: ParamType::Dropdown, options: vec!["Image".to_string(), "Instance Map".to_string(), "Segmentation Mask".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSaveImageImageSourceSettings :: Image) { MathSaveImageImageSourceSettings::Image => "Image".to_string(), MathSaveImageImageSourceSettings::InstanceMap => "Instance Map".to_string(), MathSaveImageImageSourceSettings::SegmentationMask => "Segmentation Mask".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["image", "instance_map", "segmentation_mask"], unit_of: &[], section: String::new() }]].concat(),
            Self::Script(_s) => vec![ParameterDef { name: "source".to_string(), display_name: "Source".to_string(), description: "Script source code".to_string(), value: _s.source.clone(), param_type: ParamType::Script, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String :: from ("import evanalyzer as eva\n\nsize = eva.param(3)\neva.gaussian_blur(kernel_size=size)\n")).clone(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }],
            Self::SkeletonizeObjects(_s) => [vec![ParameterDef { name: "input_class".to_string(), display_name: "Input Class".to_string(), description: "Objects carrying this class are skeletonized (e.g. the thresholded\nneurites).".to_string(), value: _s.input_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "skeleton_class".to_string(), display_name: "Skeleton Class".to_string(), description: "The class the skeletons get (one per input object).".to_string(), value: _s.skeleton_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "branch_point_class".to_string(), display_name: "Branch Point Class".to_string(), description: "The class the branch points get (one 1-pixel object each). Unset:\nnone are created.".to_string(), value: _s.branch_point_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "end_point_class".to_string(), display_name: "End Point Class".to_string(), description: "The class the end points get (one 1-pixel object each). Unset: none\nare created.".to_string(), value: _s.end_point_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_branch_length".to_string(), display_name: "Min Branch Length".to_string(), description: "Side branches shorter than this (from their end point to the branch\npoint) are removed - the spurs a ragged outline leaves. 0: none are\nremoved.".to_string(), value: format!("{}", _s.min_branch_length), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (5.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "length_unit".to_string(), display_name: "Length Unit".to_string(), description: "Unit `min_branch_length` is expressed in.".to_string(), value: match _s.length_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_branch_length"], section: String::new() }]].concat(),
            Self::Spotnet(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "The SpotNet model file (EVAnalyzer's `.safetensors`), trained in the app.".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::NN_MODEL_EXTENSIONS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The class every found spot gets. All other pixels are assigned\n`SegmentationClass::BACKGROUND`.".to_string(), value: format!("{}", _s.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass (1)).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "threshold".to_string(), display_name: "Threshold".to_string(), description: "A peak of the spot probability counts as a spot from this on: lower\nfinds fainter spots and more wrong ones.".to_string(), value: format!("{}", _s.threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "reference".to_string(), display_name: "Reference".to_string(), description: "The second input of a model trained with a reference channel; none\nfor a model of the spot channel alone.".to_string(), value: match _s.reference { AiSegmentationSpotnetSpotReferenceSettings::None => "None".to_string(), AiSegmentationSpotnetSpotReferenceSettings::Channel { .. } => "Channel".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Channel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationSpotnetSpotReferenceSettings :: None) { AiSegmentationSpotnetSpotReferenceSettings::None => "None".to_string(), AiSegmentationSpotnetSpotReferenceSettings::Channel { .. } => "Channel".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["none", "channel"], unit_of: &[], section: String::new() }], match &_s.reference { AiSegmentationSpotnetSpotReferenceSettings::None => vec![], AiSegmentationSpotnetSpotReferenceSettings::Channel { channel } => vec![ParameterDef { name: "reference.channel".to_string(), display_name: "Channel".to_string(), description: "The channel showing only the structures (as it was read).".to_string(), value: channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "piece_size".to_string(), display_name: "Piece Size".to_string(), description: "How large the pieces are that a large tile runs through the network\nin: smaller ones take less RAM, larger ones are faster.".to_string(), value: match _s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "Fixed".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationPieceSizePieceSizeSettings :: Auto) { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["auto", "fixed"], unit_of: &[], section: String::new() }], match &_s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => vec![], AiSegmentationPieceSizePieceSizeSettings::Fixed { side } => vec![ParameterDef { name: "piece_size.side".to_string(), display_name: "Side".to_string(), description: "Pixels per side of a piece.".to_string(), value: format!("{}", side), param_type: ParamType::Spinner, options: vec![], min: 256.0f32, max: 4096.0f32, step: 256.0000f32, groups: vec![], default_value: format!("{}", (1024i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "normalization".to_string(), display_name: "Normalization".to_string(), description: "How the image is scaled before the model sees it: by default each\nchannel's 1st and 99.8th percentile of the tile become 0 and 1, as\nthe model was trained.".to_string(), value: match _s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, param_type: ParamType::Dropdown, options: vec!["Model Default".to_string(), "Percentile".to_string(), "Off".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationInputNormalizationInputNormalizationSettings :: ModelDefault) { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["model_default", "percentile", "off"], unit_of: &[], section: String::new() }], match &_s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => vec![], AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { low, high } => [vec![ParameterDef { name: "normalization.low".to_string(), display_name: "Low".to_string(), description: "The percentile that becomes 0.".to_string(), value: format!("{}", low), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalization.high".to_string(), display_name: "High".to_string(), description: "The percentile that becomes 1.".to_string(), value: format!("{}", high), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (99.8f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => vec![] }].concat(),
            Self::Stardist(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "The StarDist model file (EVAnalyzer's `.safetensors`).".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::NN_MODEL_EXTENSIONS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The class assigned to pixels of every detected object. All other\npixels are assigned `SegmentationClass::BACKGROUND`.".to_string(), value: format!("{}", _s.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass (1)).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "probability_threshold".to_string(), display_name: "Probability Threshold".to_string(), description: "Probability above which a grid cell is considered a candidate object center.".to_string(), value: format!("{}", _s.probability_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "nms_threshold".to_string(), display_name: "Nms Threshold".to_string(), description: "Pixel-overlap ratio (intersection / union) above which a lower-scoring\ncandidate polygon is suppressed in favor of an overlapping higher-scoring one.".to_string(), value: format!("{}", _s.nms_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.3f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "piece_size".to_string(), display_name: "Piece Size".to_string(), description: "How large the pieces are that a large tile runs through the network\nin: smaller ones take less RAM, larger ones are faster.".to_string(), value: match _s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "Fixed".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationPieceSizePieceSizeSettings :: Auto) { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["auto", "fixed"], unit_of: &[], section: String::new() }], match &_s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => vec![], AiSegmentationPieceSizePieceSizeSettings::Fixed { side } => vec![ParameterDef { name: "piece_size.side".to_string(), display_name: "Side".to_string(), description: "Pixels per side of a piece.".to_string(), value: format!("{}", side), param_type: ParamType::Spinner, options: vec![], min: 256.0f32, max: 4096.0f32, step: 256.0000f32, groups: vec![], default_value: format!("{}", (1024i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "normalization".to_string(), display_name: "Normalization".to_string(), description: "How the image is scaled before the model sees it: by default the\ntile's 1st and 99.8th percentile become 0 and 1, as StarDist's\nmodels were trained.".to_string(), value: match _s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, param_type: ParamType::Dropdown, options: vec!["Model Default".to_string(), "Percentile".to_string(), "Off".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationInputNormalizationInputNormalizationSettings :: ModelDefault) { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["model_default", "percentile", "off"], unit_of: &[], section: String::new() }], match &_s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => vec![], AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { low, high } => [vec![ParameterDef { name: "normalization.low".to_string(), display_name: "Low".to_string(), description: "The percentile that becomes 0.".to_string(), value: format!("{}", low), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalization.high".to_string(), display_name: "High".to_string(), description: "The percentile that becomes 1.".to_string(), value: format!("{}", high), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (99.8f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => vec![] }].concat(),
            Self::StructureTensor(_s) => [vec![ParameterDef { name: "mode".to_string(), display_name: "Mode".to_string(), description: "The mathematical output to be produced by the algorithm.".to_string(), value: match _s.mode { FiltersStructureTensorTensorModeSettings::EigenvaluesX => "Eigenvalues X".to_string(), FiltersStructureTensorTensorModeSettings::EigenvaluesY => "Eigenvalues Y".to_string(), FiltersStructureTensorTensorModeSettings::Coherence => "Coherence".to_string() }, param_type: ParamType::Dropdown, options: vec!["Eigenvalues X".to_string(), "Eigenvalues Y".to_string(), "Coherence".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersStructureTensorTensorModeSettings::default()) { FiltersStructureTensorTensorModeSettings::EigenvaluesX => "Eigenvalues X".to_string(), FiltersStructureTensorTensorModeSettings::EigenvaluesY => "Eigenvalues Y".to_string(), FiltersStructureTensorTensorModeSettings::Coherence => "Coherence".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["eigenvalues_x", "eigenvalues_y", "coherence"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "The size of the integration window used to average the local gradients.\n\nLarger windows provide more stability against noise but reduce\nspatial resolution.".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (usize::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "sigma".to_string(), display_name: "Sigma".to_string(), description: "The standard deviation for the Gaussian weighting of the integration window.\n\nControls the spatial \"reach\" of the neighborhood analysis.".to_string(), value: format!("{}", _s.sigma), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::SubtractReferenceChannel(_s) => [vec![ParameterDef { name: "target".to_string(), display_name: "Target".to_string(), description: "Image to correct: the current pipeline image, or a channel.".to_string(), value: match _s.target { MathSubtractReferenceChannelTargetSourceSettings::CurrentImage => "Current Image".to_string(), MathSubtractReferenceChannelTargetSourceSettings::Channel { .. } => "Channel".to_string() }, param_type: ParamType::Dropdown, options: vec!["Current Image".to_string(), "Channel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelTargetSourceSettings::default()) { MathSubtractReferenceChannelTargetSourceSettings::CurrentImage => "Current Image".to_string(), MathSubtractReferenceChannelTargetSourceSettings::Channel { .. } => "Channel".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["current_image", "channel"], unit_of: &[], section: String::new() }], match &_s.target { MathSubtractReferenceChannelTargetSourceSettings::CurrentImage => vec![], MathSubtractReferenceChannelTargetSourceSettings::Channel { channel } => vec![ParameterDef { name: "target.channel".to_string(), display_name: "Channel".to_string(), description: "The channel to correct.".to_string(), value: channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "reference_channel".to_string(), display_name: "Reference Channel".to_string(), description: "Channel containing only the signal to remove.".to_string(), value: _s.reference_channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx (1)).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output".to_string(), display_name: "Output".to_string(), description: "Output: the residual, or the scaled aligned reference (for\ninspection).".to_string(), value: match _s.output { MathSubtractReferenceChannelOutputImageSettings::Residual => "Residual".to_string(), MathSubtractReferenceChannelOutputImageSettings::ScaledReference => "Scaled Reference".to_string(), MathSubtractReferenceChannelOutputImageSettings::Significance => "Significance".to_string() }, param_type: ParamType::Dropdown, options: vec!["Residual".to_string(), "Scaled Reference".to_string(), "Significance".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelOutputImageSettings :: Residual) { MathSubtractReferenceChannelOutputImageSettings::Residual => "Residual".to_string(), MathSubtractReferenceChannelOutputImageSettings::ScaledReference => "Scaled Reference".to_string(), MathSubtractReferenceChannelOutputImageSettings::Significance => "Significance".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["residual", "scaled_reference", "significance"], unit_of: &[], section: String::new() }], ParameterDef::in_section([vec![ParameterDef { name: "alignment".to_string(), display_name: "Alignment".to_string(), description: "How the reference is shifted onto the target.".to_string(), value: match _s.alignment { MathSubtractReferenceChannelAlignmentSettings::Auto { .. } => "Auto".to_string(), MathSubtractReferenceChannelAlignmentSettings::Fixed { .. } => "Fixed".to_string(), MathSubtractReferenceChannelAlignmentSettings::None => "None".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "Fixed".to_string(), "None".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelAlignmentSettings::default()) { MathSubtractReferenceChannelAlignmentSettings::Auto { .. } => "Auto".to_string(), MathSubtractReferenceChannelAlignmentSettings::Fixed { .. } => "Fixed".to_string(), MathSubtractReferenceChannelAlignmentSettings::None => "None".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["auto", "fixed", "none"], unit_of: &[], section: String::new() }], match &_s.alignment { MathSubtractReferenceChannelAlignmentSettings::Auto { max_shift, min_quality, fallback_dx, fallback_dy } => [vec![ParameterDef { name: "alignment.max_shift".to_string(), display_name: "Max Shift".to_string(), description: "Larger shifts (px) are not believed: the fallback is used.".to_string(), value: format!("{}", max_shift), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (5.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "alignment.min_quality".to_string(), display_name: "Min Quality".to_string(), description: "Below this quality (0 - 1) the fallback is used.".to_string(), value: format!("{}", min_quality), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.3f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "alignment.fallback_dx".to_string(), display_name: "Fallback Dx".to_string(), description: "Shift right (+) used when the estimate isn't believed (px).".to_string(), value: format!("{}", fallback_dx), param_type: ParamType::Spinner, options: vec![], min: -100.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "alignment.fallback_dy".to_string(), display_name: "Fallback Dy".to_string(), description: "Shift down (+) used when the estimate isn't believed (px).".to_string(), value: format!("{}", fallback_dy), param_type: ParamType::Spinner, options: vec![], min: -100.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), MathSubtractReferenceChannelAlignmentSettings::Fixed { dx, dy } => [vec![ParameterDef { name: "alignment.dx".to_string(), display_name: "Dx".to_string(), description: "Shift right (+) or left (−) in pixels.".to_string(), value: format!("{}", dx), param_type: ParamType::Spinner, options: vec![], min: -100.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "alignment.dy".to_string(), display_name: "Dy".to_string(), description: "Shift down (+) or up (−) in pixels.".to_string(), value: format!("{}", dy), param_type: ParamType::Spinner, options: vec![], min: -100.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), MathSubtractReferenceChannelAlignmentSettings::None => vec![] }].concat(), "Alignment"), ParameterDef::in_section(vec![ParameterDef { name: "interpolation".to_string(), display_name: "Interpolation".to_string(), description: "Interpolation for the shift.".to_string(), value: match _s.interpolation { MathSubtractReferenceChannelShiftInterpolationSettings::Cubic => "Cubic".to_string(), MathSubtractReferenceChannelShiftInterpolationSettings::Linear => "Linear".to_string() }, param_type: ParamType::Dropdown, options: vec!["Cubic".to_string(), "Linear".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelShiftInterpolationSettings :: Cubic) { MathSubtractReferenceChannelShiftInterpolationSettings::Cubic => "Cubic".to_string(), MathSubtractReferenceChannelShiftInterpolationSettings::Linear => "Linear".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["cubic", "linear"], unit_of: &[], section: String::new() }], "Alignment"), ParameterDef::in_section([vec![ParameterDef { name: "background".to_string(), display_name: "Background".to_string(), description: "Slowly varying background, removed from both channels.".to_string(), value: match _s.background { MathSubtractReferenceChannelBackgroundSettings::Median { .. } => "Median".to_string(), MathSubtractReferenceChannelBackgroundSettings::RollingBall { .. } => "Rolling Ball".to_string(), MathSubtractReferenceChannelBackgroundSettings::None => "None".to_string() }, param_type: ParamType::Dropdown, options: vec!["Median".to_string(), "Rolling Ball".to_string(), "None".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelBackgroundSettings::default()) { MathSubtractReferenceChannelBackgroundSettings::Median { .. } => "Median".to_string(), MathSubtractReferenceChannelBackgroundSettings::RollingBall { .. } => "Rolling Ball".to_string(), MathSubtractReferenceChannelBackgroundSettings::None => "None".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["median", "rolling_ball", "none"], unit_of: &[], section: String::new() }], match &_s.background { MathSubtractReferenceChannelBackgroundSettings::Median { radius } => vec![ParameterDef { name: "background.radius".to_string(), display_name: "Radius".to_string(), description: "Radius (px): a little larger than the structures.".to_string(), value: format!("{}", radius), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 200.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (30.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], MathSubtractReferenceChannelBackgroundSettings::RollingBall { radius } => vec![ParameterDef { name: "background.radius".to_string(), display_name: "Radius".to_string(), description: "Radius of the ball (px).".to_string(), value: format!("{}", radius), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 200.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (30.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], MathSubtractReferenceChannelBackgroundSettings::None => vec![] }].concat(), "Background & smoothing"), ParameterDef::in_section(vec![ParameterDef { name: "smoothing_sigma".to_string(), display_name: "Smoothing Sigma".to_string(), description: "Gaussian smoothing (σ, px) applied identically to both channels (0 =\noff).".to_string(), value: format!("{}", _s.smoothing_sigma), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 20.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Background & smoothing"), ParameterDef::in_section([vec![ParameterDef { name: "sharpness".to_string(), display_name: "Sharpness".to_string(), description: "How the sharper channel is blurred to the other's sharpness before\nthe fit: by the extra blurs set below, or estimated per image.".to_string(), value: match _s.sharpness { MathSubtractReferenceChannelSharpnessSettings::Manual => "Manual".to_string(), MathSubtractReferenceChannelSharpnessSettings::Auto { .. } => "Auto".to_string() }, param_type: ParamType::Dropdown, options: vec!["Manual".to_string(), "Auto".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelSharpnessSettings :: Manual) { MathSubtractReferenceChannelSharpnessSettings::Manual => "Manual".to_string(), MathSubtractReferenceChannelSharpnessSettings::Auto { .. } => "Auto".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["manual", "auto"], unit_of: &[], section: String::new() }], match &_s.sharpness { MathSubtractReferenceChannelSharpnessSettings::Manual => vec![], MathSubtractReferenceChannelSharpnessSettings::Auto { max_sigma } => vec![ParameterDef { name: "sharpness.max_sigma".to_string(), display_name: "Max Sigma".to_string(), description: "Larger differences (σ, px) are not believed: the extra blurs set\nby hand are used.".to_string(), value: format!("{}", max_sigma), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 20.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (3.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }].concat(), "Background & smoothing"), ParameterDef::in_section(vec![ParameterDef { name: "target_extra_sigma".to_string(), display_name: "Target Extra Sigma".to_string(), description: "Extra blur (σ, px) for the target if it is sharper than the\nreference (0 = off). With Sharpness Auto: used when no estimate is\nmade.".to_string(), value: format!("{}", _s.target_extra_sigma), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 20.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Background & smoothing"), ParameterDef::in_section(vec![ParameterDef { name: "reference_extra_sigma".to_string(), display_name: "Reference Extra Sigma".to_string(), description: "Extra blur (σ, px) for the reference if it is sharper than the\ntarget (0 = off). With Sharpness Auto: used when no estimate is\nmade.".to_string(), value: format!("{}", _s.reference_extra_sigma), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 20.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Background & smoothing"), ParameterDef::in_section([vec![ParameterDef { name: "camera_offset".to_string(), display_name: "Camera Offset".to_string(), description: "Camera offset subtracted from target and reference before anything\nelse.".to_string(), value: match _s.camera_offset { MathSubtractReferenceChannelCameraOffsetSettings::None => "None".to_string(), MathSubtractReferenceChannelCameraOffsetSettings::Manual { .. } => "Manual".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Manual".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelCameraOffsetSettings::default()) { MathSubtractReferenceChannelCameraOffsetSettings::None => "None".to_string(), MathSubtractReferenceChannelCameraOffsetSettings::Manual { .. } => "Manual".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["none", "manual"], unit_of: &[], section: String::new() }], match &_s.camera_offset { MathSubtractReferenceChannelCameraOffsetSettings::None => vec![], MathSubtractReferenceChannelCameraOffsetSettings::Manual { target, reference } => [vec![ParameterDef { name: "camera_offset.target".to_string(), display_name: "Target".to_string(), description: "Offset of the target.".to_string(), value: format!("{}", target), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (100.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "camera_offset.reference".to_string(), display_name: "Reference".to_string(), description: "Offset of the reference.".to_string(), value: format!("{}", reference), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (100.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }].concat(), "Background & smoothing"), ParameterDef::in_section([vec![ParameterDef { name: "saturation".to_string(), display_name: "Saturation".to_string(), description: "Pixels at or above this level (in either channel) are left out of\nall estimates - and their neighbours as far as the blurs and the\nshift reach.".to_string(), value: match _s.saturation { MathSubtractReferenceChannelSaturationSettings::Auto => "Auto".to_string(), MathSubtractReferenceChannelSaturationSettings::Manual { .. } => "Manual".to_string(), MathSubtractReferenceChannelSaturationSettings::Off => "Off".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "Manual".to_string(), "Off".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelSaturationSettings::default()) { MathSubtractReferenceChannelSaturationSettings::Auto => "Auto".to_string(), MathSubtractReferenceChannelSaturationSettings::Manual { .. } => "Manual".to_string(), MathSubtractReferenceChannelSaturationSettings::Off => "Off".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["auto", "manual", "off"], unit_of: &[], section: String::new() }], match &_s.saturation { MathSubtractReferenceChannelSaturationSettings::Auto => vec![], MathSubtractReferenceChannelSaturationSettings::Manual { level } => vec![ParameterDef { name: "saturation.level".to_string(), display_name: "Level".to_string(), description: "Pixels at or above this gray value are saturated (camera counts,\ne.g. 4000 of a 12-bit camera's 4095; on float images as stored).".to_string(), value: format!("{}", level), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000000000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (65535.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], MathSubtractReferenceChannelSaturationSettings::Off => vec![] }].concat(), "Background & smoothing"), ParameterDef::in_section([vec![ParameterDef { name: "factor".to_string(), display_name: "Factor".to_string(), description: "How the scale factor `a` is set.".to_string(), value: match _s.factor { MathSubtractReferenceChannelFactorSettings::RobustFit { .. } => "Robust Fit".to_string(), MathSubtractReferenceChannelFactorSettings::Fixed { .. } => "Fixed".to_string(), MathSubtractReferenceChannelFactorSettings::ExposureRatio { .. } => "Exposure Ratio".to_string() }, param_type: ParamType::Dropdown, options: vec!["Robust Fit".to_string(), "Fixed".to_string(), "Exposure Ratio".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelFactorSettings::default()) { MathSubtractReferenceChannelFactorSettings::RobustFit { .. } => "Robust Fit".to_string(), MathSubtractReferenceChannelFactorSettings::Fixed { .. } => "Fixed".to_string(), MathSubtractReferenceChannelFactorSettings::ExposureRatio { .. } => "Exposure Ratio".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["robust_fit", "fixed", "exposure_ratio"], unit_of: &[], section: String::new() }], match &_s.factor { MathSubtractReferenceChannelFactorSettings::RobustFit { noise_factor, min_percentile, outlier_k, fit_offset, max_uncertainty, fallback, min_value, max_value } => [vec![ParameterDef { name: "factor.noise_factor".to_string(), display_name: "Noise Factor".to_string(), description: "Fit pixels: reference above its median + this × its noise.".to_string(), value: format!("{}", noise_factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (4.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.min_percentile".to_string(), display_name: "Min Percentile".to_string(), description: "Fit pixels: reference also above this percentile.".to_string(), value: format!("{}", min_percentile), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (50.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.outlier_k".to_string(), display_name: "Outlier K".to_string(), description: "Pixels this many times the noise above the line (EVs) or below\nit (dots in the reference only) are left out.".to_string(), value: format!("{}", outlier_k), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 100.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (3.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.fit_offset".to_string(), display_name: "Fit Offset".to_string(), description: "Fit the offset `b` too; otherwise the line goes through 0.".to_string(), value: format!("{}", fit_offset), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.max_uncertainty".to_string(), display_name: "Max Uncertainty".to_string(), description: "The fit is used when its uncertainty moves the subtracted signal\nat the reference's bright pixels (99th percentile of the fit\npixels) by less than this many times the noise; otherwise the\nfallback. Unlike R² it accepts a precise factor of about 0\n(nothing of the reference in the target). Real images: 0.01 -\n0.05.".to_string(), value: format!("{}", max_uncertainty), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.25f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.fallback".to_string(), display_name: "Fallback".to_string(), description: "The factor used when the fit fails (0 = subtract nothing).".to_string(), value: format!("{}", fallback), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.min_value".to_string(), display_name: "Min Value".to_string(), description: "A fitted factor below this uses the fallback.".to_string(), value: format!("{}", min_value), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.max_value".to_string(), display_name: "Max Value".to_string(), description: "A fitted factor above this uses the fallback.".to_string(), value: format!("{}", max_value), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (100.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), MathSubtractReferenceChannelFactorSettings::Fixed { factor } => vec![ParameterDef { name: "factor.factor".to_string(), display_name: "Factor".to_string(), description: "The factor `a`. (Not named `value`: the generated settings code\nhas a parameter of that name.)".to_string(), value: format!("{}", factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], MathSubtractReferenceChannelFactorSettings::ExposureRatio { calibration, exposure_target_ms, exposure_reference_ms } => [vec![ParameterDef { name: "factor.calibration".to_string(), display_name: "Calibration".to_string(), description: "The factor at equal exposure times.".to_string(), value: format!("{}", calibration), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.exposure_target_ms".to_string(), display_name: "Exposure Target Ms".to_string(), description: "Exposure time of the target (ms).".to_string(), value: format!("{}", exposure_target_ms), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (100.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "factor.exposure_reference_ms".to_string(), display_name: "Exposure Reference Ms".to_string(), description: "Exposure time of the reference (ms).".to_string(), value: format!("{}", exposure_reference_ms), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1000000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (100.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }].concat(), "Factor"), ParameterDef::in_section(vec![ParameterDef { name: "factor_scale".to_string(), display_name: "Factor Scale".to_string(), description: "Multiplies `a` after it is set (fine tuning, 1 = unchanged).".to_string(), value: format!("{}", _s.factor_scale), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Factor"), ParameterDef::in_section(vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "Names the step's measurements (factor, shift, …) in the results.".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Factor"), ParameterDef::in_section(vec![ParameterDef { name: "estimation_scope".to_string(), display_name: "Estimation Scope".to_string(), description: "Area the estimates (shift, factor) are computed over.".to_string(), value: match _s.estimation_scope { MathSubtractReferenceChannelEstimationScopeSettings::Image => "Image".to_string(), MathSubtractReferenceChannelEstimationScopeSettings::Tile => "Tile".to_string() }, param_type: ParamType::Dropdown, options: vec!["Image".to_string(), "Tile".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (MathSubtractReferenceChannelEstimationScopeSettings :: Image) { MathSubtractReferenceChannelEstimationScopeSettings::Image => "Image".to_string(), MathSubtractReferenceChannelEstimationScopeSettings::Tile => "Tile".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["image", "tile"], unit_of: &[], section: String::new() }], "Factor"), ParameterDef::in_section(vec![ParameterDef { name: "edge_tolerance".to_string(), display_name: "Edge Tolerance".to_string(), description: "Local maximum of the reference over this radius (px) before\nsubtracting; tolerates a small leftover shift or edge mismatch (0 =\noff).".to_string(), value: format!("{}", _s.edge_tolerance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Factor"), ParameterDef::in_section(vec![ParameterDef { name: "only_brighter_reference".to_string(), display_name: "Only Brighter Reference".to_string(), description: "Subtract only where the reference is brighter than its background\n(after the background is removed): dark lines or holes in the\nreference (cracks, gaps) subtract nothing instead of brightening the\nresult. Off: the reference's dips are subtracted too. Needs a\nbackground removal - without one the reference is never below 0.".to_string(), value: format!("{}", _s.only_brighter_reference), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Subtraction"), ParameterDef::in_section(vec![ParameterDef { name: "clip_negative".to_string(), display_name: "Clip Negative".to_string(), description: "Set negative residual values to 0.".to_string(), value: format!("{}", _s.clip_negative), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], "Subtraction")].concat(),
            Self::Threshold(_s) => [vec![ParameterDef { name: "id".to_string(), display_name: "ID".to_string(), description: "Names the step's measurements (the thresholds used) in the results.\nEmpty (a threshold a script or another command runs): nothing is\nmeasured.".to_string(), value: _s.id.clone(), param_type: ParamType::Text, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (String::default()).clone(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "thresholds".to_string(), display_name: "Thresholds".to_string(), description: "A list of thresholding layers. Overlapping ranges are resolved\nby the order of the vector (last-in priority).".to_string(), value: String::new(), param_type: ParamType::Group, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: _s.thresholds.iter().map(|__item| [vec![ParameterDef { name: "method".to_string(), display_name: "Method".to_string(), description: "The algorithm to use (Manual or Automatic).".to_string(), value: match __item.method { SegmentationThresholdThresholdMethodSettings::None => "None".to_string(), SegmentationThresholdThresholdMethodSettings::Manual => "Manual".to_string(), SegmentationThresholdThresholdMethodSettings::Li => "Li".to_string(), SegmentationThresholdThresholdMethodSettings::MinError => "Min Error".to_string(), SegmentationThresholdThresholdMethodSettings::MinErrorImageJ => "Min Error ImageJ".to_string(), SegmentationThresholdThresholdMethodSettings::Triangle => "Triangle".to_string(), SegmentationThresholdThresholdMethodSettings::Moments => "Moments".to_string(), SegmentationThresholdThresholdMethodSettings::Huang => "Huang".to_string(), SegmentationThresholdThresholdMethodSettings::Intermodes => "Intermodes".to_string(), SegmentationThresholdThresholdMethodSettings::IsoData => "Iso Data".to_string(), SegmentationThresholdThresholdMethodSettings::MaxEntropy => "Max Entropy".to_string(), SegmentationThresholdThresholdMethodSettings::Mean => "Mean".to_string(), SegmentationThresholdThresholdMethodSettings::Minimum => "Minimum".to_string(), SegmentationThresholdThresholdMethodSettings::Otsu { .. } => "Otsu".to_string(), SegmentationThresholdThresholdMethodSettings::Percentile => "Percentile".to_string(), SegmentationThresholdThresholdMethodSettings::RenyiEntropy => "Renyi Entropy".to_string(), SegmentationThresholdThresholdMethodSettings::Shanbhag => "Shanbhag".to_string(), SegmentationThresholdThresholdMethodSettings::Yen => "Yen".to_string(), SegmentationThresholdThresholdMethodSettings::RobustBackground { .. } => "Robust Background".to_string() }, param_type: ParamType::Dropdown, options: vec!["None".to_string(), "Manual".to_string(), "Li".to_string(), "Min Error".to_string(), "Min Error ImageJ".to_string(), "Triangle".to_string(), "Moments".to_string(), "Huang".to_string(), "Intermodes".to_string(), "Iso Data".to_string(), "Max Entropy".to_string(), "Mean".to_string(), "Minimum".to_string(), "Otsu".to_string(), "Percentile".to_string(), "Renyi Entropy".to_string(), "Shanbhag".to_string(), "Yen".to_string(), "Robust Background".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationThresholdThresholdMethodSettings :: Manual) { SegmentationThresholdThresholdMethodSettings::None => "None".to_string(), SegmentationThresholdThresholdMethodSettings::Manual => "Manual".to_string(), SegmentationThresholdThresholdMethodSettings::Li => "Li".to_string(), SegmentationThresholdThresholdMethodSettings::MinError => "Min Error".to_string(), SegmentationThresholdThresholdMethodSettings::MinErrorImageJ => "Min Error ImageJ".to_string(), SegmentationThresholdThresholdMethodSettings::Triangle => "Triangle".to_string(), SegmentationThresholdThresholdMethodSettings::Moments => "Moments".to_string(), SegmentationThresholdThresholdMethodSettings::Huang => "Huang".to_string(), SegmentationThresholdThresholdMethodSettings::Intermodes => "Intermodes".to_string(), SegmentationThresholdThresholdMethodSettings::IsoData => "Iso Data".to_string(), SegmentationThresholdThresholdMethodSettings::MaxEntropy => "Max Entropy".to_string(), SegmentationThresholdThresholdMethodSettings::Mean => "Mean".to_string(), SegmentationThresholdThresholdMethodSettings::Minimum => "Minimum".to_string(), SegmentationThresholdThresholdMethodSettings::Otsu { .. } => "Otsu".to_string(), SegmentationThresholdThresholdMethodSettings::Percentile => "Percentile".to_string(), SegmentationThresholdThresholdMethodSettings::RenyiEntropy => "Renyi Entropy".to_string(), SegmentationThresholdThresholdMethodSettings::Shanbhag => "Shanbhag".to_string(), SegmentationThresholdThresholdMethodSettings::Yen => "Yen".to_string(), SegmentationThresholdThresholdMethodSettings::RobustBackground { .. } => "Robust Background".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false], option_keys: &["none", "manual", "li", "min_error", "min_error_image_j", "triangle", "moments", "huang", "intermodes", "iso_data", "max_entropy", "mean", "minimum", "otsu", "percentile", "renyi_entropy", "shanbhag", "yen", "robust_background"], unit_of: &[], section: String::new() }], match &__item.method { SegmentationThresholdThresholdMethodSettings::None => vec![], SegmentationThresholdThresholdMethodSettings::Manual => vec![], SegmentationThresholdThresholdMethodSettings::Li => vec![], SegmentationThresholdThresholdMethodSettings::MinError => vec![], SegmentationThresholdThresholdMethodSettings::MinErrorImageJ => vec![], SegmentationThresholdThresholdMethodSettings::Triangle => vec![], SegmentationThresholdThresholdMethodSettings::Moments => vec![], SegmentationThresholdThresholdMethodSettings::Huang => vec![], SegmentationThresholdThresholdMethodSettings::Intermodes => vec![], SegmentationThresholdThresholdMethodSettings::IsoData => vec![], SegmentationThresholdThresholdMethodSettings::MaxEntropy => vec![], SegmentationThresholdThresholdMethodSettings::Mean => vec![], SegmentationThresholdThresholdMethodSettings::Minimum => vec![], SegmentationThresholdThresholdMethodSettings::Otsu { classes } => [vec![ParameterDef { name: "method.classes".to_string(), display_name: "Classes".to_string(), description: "".to_string(), value: match classes { SegmentationThresholdOtsuClassesSettings::Two => "Two".to_string(), SegmentationThresholdOtsuClassesSettings::Three { .. } => "Three".to_string() }, param_type: ParamType::Dropdown, options: vec!["Two".to_string(), "Three".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationThresholdOtsuClassesSettings :: Two) { SegmentationThresholdOtsuClassesSettings::Two => "Two".to_string(), SegmentationThresholdOtsuClassesSettings::Three { .. } => "Three".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["two", "three"], unit_of: &[], section: String::new() }], match &classes { SegmentationThresholdOtsuClassesSettings::Two => vec![], SegmentationThresholdOtsuClassesSettings::Three { middle_class } => vec![ParameterDef { name: "method.classes.middle_class".to_string(), display_name: "Middle Class".to_string(), description: "".to_string(), value: match middle_class { SegmentationThresholdOtsuMiddleClassSettings::Foreground => "Foreground".to_string(), SegmentationThresholdOtsuMiddleClassSettings::Background => "Background".to_string() }, param_type: ParamType::Dropdown, options: vec!["Foreground".to_string(), "Background".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationThresholdOtsuMiddleClassSettings :: Background) { SegmentationThresholdOtsuMiddleClassSettings::Foreground => "Foreground".to_string(), SegmentationThresholdOtsuMiddleClassSettings::Background => "Background".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["foreground", "background"], unit_of: &[], section: String::new() }] }].concat(), SegmentationThresholdThresholdMethodSettings::Percentile => vec![], SegmentationThresholdThresholdMethodSettings::RenyiEntropy => vec![], SegmentationThresholdThresholdMethodSettings::Shanbhag => vec![], SegmentationThresholdThresholdMethodSettings::Yen => vec![], SegmentationThresholdThresholdMethodSettings::RobustBackground { lower_outlier_fraction, upper_outlier_fraction, averaging_method, deviations_above_average } => [vec![ParameterDef { name: "method.lower_outlier_fraction".to_string(), display_name: "Lower Outlier Fraction".to_string(), description: "".to_string(), value: format!("{}", lower_outlier_fraction), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.05f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "method.upper_outlier_fraction".to_string(), display_name: "Upper Outlier Fraction".to_string(), description: "".to_string(), value: format!("{}", upper_outlier_fraction), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.05f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "method.averaging_method".to_string(), display_name: "Averaging Method".to_string(), description: "".to_string(), value: match averaging_method { SegmentationThresholdAveragingSettings::Mean => "Mean".to_string(), SegmentationThresholdAveragingSettings::Median => "Median".to_string() }, param_type: ParamType::Dropdown, options: vec!["Mean".to_string(), "Median".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationThresholdAveragingSettings :: Mean) { SegmentationThresholdAveragingSettings::Mean => "Mean".to_string(), SegmentationThresholdAveragingSettings::Median => "Median".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["mean", "median"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "method.deviations_above_average".to_string(), display_name: "Deviations Above Average".to_string(), description: "".to_string(), value: format!("{}", deviations_above_average), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }, vec![ParameterDef { name: "min_threshold".to_string(), display_name: "Min Threshold".to_string(), description: "The lower intensity bound. Used directly in `Manual` mode, or as a\nfloor for auto-methods.".to_string(), value: format!("{}", __item.min_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_threshold".to_string(), display_name: "Max Threshold".to_string(), description: "The upper intensity bound. Used directly in `Manual` mode, or as a\nceiling for auto-methods.".to_string(), value: format!("{}", __item.max_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (65535.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit used for the threshold value.\n\nbit: 0 - 255/65535\n%: 0 - 100.0\nrel: 0 - 1.0".to_string(), value: match __item.unit { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, param_type: ParamType::PixelUnits, options: vec!["bit".to_string(), "%".to_string(), "rel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (PixelUnits :: Bit) { PixelUnits::Bit => "bit".to_string(), PixelUnits::Percent => "%".to_string(), PixelUnits::Relative => "rel".to_string() }, advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The classification ID assigned to pixels falling within this threshold range.".to_string(), value: format!("{}", __item.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass::default()).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "value_source".to_string(), display_name: "Value Source".to_string(), description: "Defines which image should be taken for calculating the threhold value.\n\nThis is the source which is used to calculate the threshold value.\nThe value itself is applied to the actual image the pipeline stands.".to_string(), value: match __item.value_source { SegmentationThresholdThresholdValueSourceSettings::ActualImage => "Actual Image".to_string(), SegmentationThresholdThresholdValueSourceSettings::RawImage => "Raw Image".to_string(), SegmentationThresholdThresholdValueSourceSettings::Memory(_) => "Memory".to_string() }, param_type: ParamType::Dropdown, options: vec!["Actual Image".to_string(), "Raw Image".to_string(), "Memory".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationThresholdThresholdValueSourceSettings :: ActualImage) { SegmentationThresholdThresholdValueSourceSettings::ActualImage => "Actual Image".to_string(), SegmentationThresholdThresholdValueSourceSettings::RawImage => "Raw Image".to_string(), SegmentationThresholdThresholdValueSourceSettings::Memory(_) => "Memory".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["actual_image", "raw_image", "memory"], unit_of: &[], section: String::new() }], match &__item.value_source { SegmentationThresholdThresholdValueSourceSettings::ActualImage => vec![], SegmentationThresholdThresholdValueSourceSettings::RawImage => vec![], SegmentationThresholdThresholdValueSourceSettings::Memory(__inner) => vec![ParameterDef { name: "value_source.0".to_string(), display_name: "Memory".to_string(), description: "Calculate the threshold from a user-defined snapshot stored earlier in\nthe pipeline (e.g. via the `ImageCache` command), addressed by\n`MemoryId`.".to_string(), value: ImageAddress::Memory({ let __m: &MemoryId = __inner; *__m }).to_param_value(), param_type: ParamType::ImageAddress, options: { let (kind, nr) = ImageAddress::Memory({ let __m: &MemoryId = __inner; *__m }).param_parts(); vec![kind.to_string(), nr.to_string(), "memory".to_string()] }, min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }].concat()).collect(), default_value: String::new(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TraceFilaments(_s) => [vec![ParameterDef { name: "seeds".to_string(), display_name: "Seeds".to_string(), description: "The somata: each the root of one tree.".to_string(), value: _s.seeds.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "targets".to_string(), display_name: "Targets".to_string(), description: "The tips to reach (e.g. the end points of Skeletonize Objects).".to_string(), value: _s.targets.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "The class the segments get.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel the neurites are in (their stain).".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "follow_fibres".to_string(), display_name: "Follow Fibres".to_string(), description: "Follow tube-shaped structures (vesselness of the channel at the\nfibre widths) - else the brightness alone, which also follows blobs\nand debris.".to_string(), value: format!("{}", _s.follow_fibres), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (true)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_width".to_string(), display_name: "Min Width".to_string(), description: "The thinnest fibres to follow.".to_string(), value: format!("{}", _s.min_width), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 1000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_width".to_string(), display_name: "Max Width".to_string(), description: "The widest fibres to follow.".to_string(), value: format!("{}", _s.max_width), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 1000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (6.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_reach".to_string(), display_name: "Max Reach".to_string(), description: "How far from its soma a tip may be: the search window (soma box grown\nby this) - its RAM grows with its area (about 25 bytes per pixel,\na window per thread).".to_string(), value: format!("{}", _s.max_reach), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 100000.0f32, step: 10.0000f32, groups: vec![], default_value: format!("{}", (300.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_branch_length".to_string(), display_name: "Min Branch Length".to_string(), description: "Side branches shorter than this are removed.".to_string(), value: format!("{}", _s.min_branch_length), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (5.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of the widths, the reach and the branch length.".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_width", "max_width", "max_reach", "min_branch_length"], section: String::new() }]].concat(),
            Self::TrackKalman(_s) => [vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "Object class to track.".to_string(), value: _s.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of the distances (e.g. pixels, nm).".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits::default()) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["initial_max_distance", "max_distance", "max_gap_distance", "position_noise", "velocity_noise"], section: String::new() }], vec![ParameterDef { name: "initial_max_distance".to_string(), display_name: "Initial Max Distance".to_string(), description: "How far a new track's second object may be from its first - the\nfastest an object moves per frame.".to_string(), value: format!("{}", _s.initial_max_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (15000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_distance".to_string(), display_name: "Max Distance".to_string(), description: "How far an object may be from where its track predicts it - also\nthe farthest a merge or split partner may be.".to_string(), value: format!("{}", _s.max_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (5000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_gap_frames".to_string(), display_name: "Max Gap Frames".to_string(), description: "How many frames in a row an object may be missing and its track\nstill continue. 0: no gap closing.".to_string(), value: format!("{}", _s.max_gap_frames), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_gap_distance".to_string(), display_name: "Max Gap Distance".to_string(), description: "How far an object may be from where its track predicts it after a\ngap.".to_string(), value: format!("{}", _s.max_gap_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (10000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "position_noise".to_string(), display_name: "Position Noise".to_string(), description: "How exactly an object's position is known (its standard deviation)\n- the larger, the more the predictions follow the velocity rather\nthan the last position.".to_string(), value: format!("{}", _s.position_noise), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 10.0000f32, groups: vec![], default_value: format!("{}", (200.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "velocity_noise".to_string(), display_name: "Velocity Noise".to_string(), description: "How much the velocity changes from one frame to the next (standard\ndeviation) - the larger, the faster a track follows a turn.".to_string(), value: format!("{}", _s.velocity_noise), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 10.0000f32, groups: vec![], default_value: format!("{}", (1000.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merging".to_string(), display_name: "Merging".to_string(), description: "Detect two objects merging into one (e.g. vesicle fusion).".to_string(), value: format!("{}", _s.merging), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "splitting".to_string(), display_name: "Splitting".to_string(), description: "Detect one object splitting into two (e.g. a vesicle budding off).".to_string(), value: format!("{}", _s.splitting), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merge_split_amount".to_string(), display_name: "Merge Split Amount".to_string(), description: "What a merge adds up and a split divides.".to_string(), value: match _s.merge_split_amount { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Area".to_string(), "Intensity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (LibsLinkingMergeSplitAmountSettings :: Intensity) { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["area", "intensity"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel of the intensity, if `merge_split_amount` is the\nintensity.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TrackLap(_s) => [vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "Object class to track.".to_string(), value: _s.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit of the distances (e.g. pixels, nm).".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits::default()) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["max_distance", "max_gap_distance"], section: String::new() }], vec![ParameterDef { name: "max_distance".to_string(), display_name: "Max Distance".to_string(), description: "How far an object may move from one frame to the next - also the\nfarthest a merge or split partner may be.".to_string(), value: format!("{}", _s.max_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (10000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_gap_frames".to_string(), display_name: "Max Gap Frames".to_string(), description: "How many frames in a row an object may be missing and its track\nstill continue. 0: no gap closing.".to_string(), value: format!("{}", _s.max_gap_frames), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_gap_distance".to_string(), display_name: "Max Gap Distance".to_string(), description: "How far an object may move while it is missing.".to_string(), value: format!("{}", _s.max_gap_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (15000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merging".to_string(), display_name: "Merging".to_string(), description: "Detect two objects merging into one (e.g. vesicle fusion).".to_string(), value: format!("{}", _s.merging), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "splitting".to_string(), display_name: "Splitting".to_string(), description: "Detect one object splitting into two (e.g. cell division).".to_string(), value: format!("{}", _s.splitting), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merge_split_amount".to_string(), display_name: "Merge Split Amount".to_string(), description: "What a merge adds up and a split divides.".to_string(), value: match _s.merge_split_amount { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Area".to_string(), "Intensity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (LibsLinkingMergeSplitAmountSettings :: Area) { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["area", "intensity"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel of the intensity, if `merge_split_amount` is the\nintensity.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TrackNearestNeighbor(_s) => [vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "Object class to track.".to_string(), value: _s.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit in which `max_distance` is expressed (e.g. pixels, nm).".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits::default()) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["max_distance"], section: String::new() }], vec![ParameterDef { name: "max_distance".to_string(), display_name: "Max Distance".to_string(), description: "How far an object may move from one frame to the next.\n\nFarther apart, it starts a new track.".to_string(), value: format!("{}", _s.max_distance), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 0.0f32, step: 100.0000f32, groups: vec![], default_value: format!("{}", (10000.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TrackOverlap(_s) => [vec![ParameterDef { name: "object_class".to_string(), display_name: "Object Class".to_string(), description: "Object class to track.".to_string(), value: _s.object_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_overlap".to_string(), display_name: "Min Overlap".to_string(), description: "How much two objects must overlap to be linked: intersection over\nunion, from 0 to 1 (1: the same mask). For a merge or split, the\npart of the smaller object inside the bigger one.".to_string(), value: format!("{}", _s.min_overlap), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.3f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_gap_frames".to_string(), display_name: "Max Gap Frames".to_string(), description: "How many frames in a row an object may be missing and its track\nstill continue. 0: no gap closing.".to_string(), value: format!("{}", _s.max_gap_frames), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 100.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merging".to_string(), display_name: "Merging".to_string(), description: "Detect two objects merging into one.".to_string(), value: format!("{}", _s.merging), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "splitting".to_string(), display_name: "Splitting".to_string(), description: "Detect one object splitting into two (e.g. cell division).".to_string(), value: format!("{}", _s.splitting), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "merge_split_amount".to_string(), display_name: "Merge Split Amount".to_string(), description: "What a merge adds up and a split divides.".to_string(), value: match _s.merge_split_amount { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Area".to_string(), "Intensity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (LibsLinkingMergeSplitAmountSettings :: Area) { LibsLinkingMergeSplitAmountSettings::Area => "Area".to_string(), LibsLinkingMergeSplitAmountSettings::Intensity => "Intensity".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["area", "intensity"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "channel".to_string(), display_name: "Channel".to_string(), description: "The channel of the intensity, if `merge_split_amount` is the\nintensity.".to_string(), value: _s.channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TransformObjects(_s) => [vec![ParameterDef { name: "function".to_string(), display_name: "Function".to_string(), description: "Geometric transform applied to each input object".to_string(), value: match _s.function { ObjectTransformObjectsTransformFunctionSettings::Scale { .. } => "Scale".to_string(), ObjectTransformObjectsTransformFunctionSettings::SnapArea { .. } => "Snap Area".to_string(), ObjectTransformObjectsTransformFunctionSettings::MinCircle { .. } => "Min Circle".to_string(), ObjectTransformObjectsTransformFunctionSettings::DrawCircle { .. } => "Draw Circle".to_string(), ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { .. } => "Fitting Ellipse".to_string(), ObjectTransformObjectsTransformFunctionSettings::Expand { .. } => "Expand".to_string(), ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap { .. } => "Expand Without Overlap".to_string(), ObjectTransformObjectsTransformFunctionSettings::Shrink { .. } => "Shrink".to_string(), ObjectTransformObjectsTransformFunctionSettings::BoundingBox { .. } => "Bounding Box".to_string(), ObjectTransformObjectsTransformFunctionSettings::Split { .. } => "Split".to_string(), ObjectTransformObjectsTransformFunctionSettings::Span { .. } => "Span".to_string() }, param_type: ParamType::Dropdown, options: vec!["Scale".to_string(), "Snap Area".to_string(), "Min Circle".to_string(), "Draw Circle".to_string(), "Fitting Ellipse".to_string(), "Expand".to_string(), "Expand Without Overlap".to_string(), "Shrink".to_string(), "Bounding Box".to_string(), "Split".to_string(), "Span".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsTransformFunctionSettings::default()) { ObjectTransformObjectsTransformFunctionSettings::Scale { .. } => "Scale".to_string(), ObjectTransformObjectsTransformFunctionSettings::SnapArea { .. } => "Snap Area".to_string(), ObjectTransformObjectsTransformFunctionSettings::MinCircle { .. } => "Min Circle".to_string(), ObjectTransformObjectsTransformFunctionSettings::DrawCircle { .. } => "Draw Circle".to_string(), ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { .. } => "Fitting Ellipse".to_string(), ObjectTransformObjectsTransformFunctionSettings::Expand { .. } => "Expand".to_string(), ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap { .. } => "Expand Without Overlap".to_string(), ObjectTransformObjectsTransformFunctionSettings::Shrink { .. } => "Shrink".to_string(), ObjectTransformObjectsTransformFunctionSettings::BoundingBox { .. } => "Bounding Box".to_string(), ObjectTransformObjectsTransformFunctionSettings::Split { .. } => "Split".to_string(), ObjectTransformObjectsTransformFunctionSettings::Span { .. } => "Span".to_string() }, advanced: false, option_advanced: vec![false, false, false, false, false, false, false, false, false, false, false], option_keys: &["scale", "snap_area", "min_circle", "draw_circle", "fitting_ellipse", "expand", "expand_without_overlap", "shrink", "bounding_box", "split", "span"], unit_of: &[], section: String::new() }], match &_s.function { ObjectTransformObjectsTransformFunctionSettings::Scale { factor } => vec![ParameterDef { name: "function.factor".to_string(), display_name: "Factor".to_string(), description: "Unitless scale factor".to_string(), value: format!("{}", factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], ObjectTransformObjectsTransformFunctionSettings::SnapArea { extra_size, unit } => [vec![ParameterDef { name: "function.extra_size".to_string(), display_name: "Extra Size".to_string(), description: "Size added on top of the object's bounding-box diameter".to_string(), value: format!("{}", extra_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `extra_size` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["extra_size"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::MinCircle { min_diameter, unit } => [vec![ParameterDef { name: "function.min_diameter".to_string(), display_name: "Min Diameter".to_string(), description: "Minimum circle diameter".to_string(), value: format!("{}", min_diameter), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `min_diameter` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_diameter"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::DrawCircle { diameter, unit } => [vec![ParameterDef { name: "function.diameter".to_string(), display_name: "Diameter".to_string(), description: "Circle diameter (0 = use the object's bounding box)".to_string(), value: format!("{}", diameter), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `diameter` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["diameter"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { scale } => vec![ParameterDef { name: "function.scale".to_string(), display_name: "Scale".to_string(), description: "Unitless scale factor for the fitted ellipse".to_string(), value: format!("{}", scale), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], ObjectTransformObjectsTransformFunctionSettings::Expand { margin, unit } => [vec![ParameterDef { name: "function.margin".to_string(), display_name: "Margin".to_string(), description: "Margin added on every side of the mask's contour".to_string(), value: format!("{}", margin), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `margin` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["margin"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap { margin, unit } => [vec![ParameterDef { name: "function.margin".to_string(), display_name: "Margin".to_string(), description: "How far the objects grow at most".to_string(), value: format!("{}", margin), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `margin` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["margin"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::Shrink { margin, unit } => [vec![ParameterDef { name: "function.margin".to_string(), display_name: "Margin".to_string(), description: "Margin removed from every side of the mask's contour".to_string(), value: format!("{}", margin), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `margin` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["margin"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::BoundingBox { margin, unit } => [vec![ParameterDef { name: "function.margin".to_string(), display_name: "Margin".to_string(), description: "Margin added on every side of the bounding box".to_string(), value: format!("{}", margin), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `margin` is expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["margin"], section: String::new() }]].concat(), ObjectTransformObjectsTransformFunctionSettings::Split { direction, shape, count, placement } => [vec![ParameterDef { name: "function.direction".to_string(), display_name: "Direction".to_string(), description: "Columns: strips side by side (cut along x); Rows: strips one above the other".to_string(), value: match direction { ObjectTransformObjectsSplitDirectionSettings::Columns => "Columns".to_string(), ObjectTransformObjectsSplitDirectionSettings::Rows => "Rows".to_string() }, param_type: ParamType::Dropdown, options: vec!["Columns".to_string(), "Rows".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSplitDirectionSettings :: Columns) { ObjectTransformObjectsSplitDirectionSettings::Columns => "Columns".to_string(), ObjectTransformObjectsSplitDirectionSettings::Rows => "Rows".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["columns", "rows"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.shape".to_string(), display_name: "Shape".to_string(), description: "Box: straight cuts across the bounding box; Four corners: cuts that lean with the object's sides".to_string(), value: match shape { ObjectTransformObjectsSplitShapeSettings::Box => "Box".to_string(), ObjectTransformObjectsSplitShapeSettings::FourCorners => "Four Corners".to_string() }, param_type: ParamType::Dropdown, options: vec!["Box".to_string(), "Four Corners".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSplitShapeSettings :: Box) { ObjectTransformObjectsSplitShapeSettings::Box => "Box".to_string(), ObjectTransformObjectsSplitShapeSettings::FourCorners => "Four Corners".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["box", "four_corners"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.count".to_string(), display_name: "Count".to_string(), description: "How many parts: a fixed number, or found in the image".to_string(), value: match count { ObjectTransformObjectsSplitCountSettings::Manual { .. } => "Manual".to_string(), ObjectTransformObjectsSplitCountSettings::Auto { .. } => "Auto".to_string() }, param_type: ParamType::Dropdown, options: vec!["Manual".to_string(), "Auto".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSplitCountSettings::default()) { ObjectTransformObjectsSplitCountSettings::Manual { .. } => "Manual".to_string(), ObjectTransformObjectsSplitCountSettings::Auto { .. } => "Auto".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["manual", "auto"], unit_of: &[], section: String::new() }], match &count { ObjectTransformObjectsSplitCountSettings::Manual { parts } => vec![ParameterDef { name: "function.count.parts".to_string(), display_name: "Parts".to_string(), description: "".to_string(), value: format!("{}", parts), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], ObjectTransformObjectsSplitCountSettings::Auto { channel, min_parts, max_parts } => [vec![ParameterDef { name: "function.count.channel".to_string(), display_name: "Channel".to_string(), description: "The channel whose pattern is looked at".to_string(), value: channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.count.min_parts".to_string(), display_name: "Min Parts".to_string(), description: "".to_string(), value: format!("{}", min_parts), param_type: ParamType::Spinner, options: vec![], min: 2.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (2usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.count.max_parts".to_string(), display_name: "Max Parts".to_string(), description: "".to_string(), value: format!("{}", max_parts), param_type: ParamType::Spinner, options: vec![], min: 2.0f32, max: 1000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (24usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat() }, vec![ParameterDef { name: "function.placement".to_string(), display_name: "Placement".to_string(), description: "Where the cuts go: evenly from the object's edge, or shifted to fit a channel's pattern".to_string(), value: match placement { ObjectTransformObjectsSplitPlacementSettings::Even => "Even".to_string(), ObjectTransformObjectsSplitPlacementSettings::FitToChannel { .. } => "Fit To Channel".to_string() }, param_type: ParamType::Dropdown, options: vec!["Even".to_string(), "Fit To Channel".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSplitPlacementSettings::default()) { ObjectTransformObjectsSplitPlacementSettings::Even => "Even".to_string(), ObjectTransformObjectsSplitPlacementSettings::FitToChannel { .. } => "Fit To Channel".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["even", "fit_to_channel"], unit_of: &[], section: String::new() }], match &placement { ObjectTransformObjectsSplitPlacementSettings::Even => vec![], ObjectTransformObjectsSplitPlacementSettings::FitToChannel { channel } => vec![ParameterDef { name: "function.placement.channel".to_string(), display_name: "Channel".to_string(), description: "The channel whose pattern the parts are fitted to".to_string(), value: channel.to_string(), param_type: ParamType::ImageChannel, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ImageChannelIdx::default()).to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }].concat(), ObjectTransformObjectsTransformFunctionSettings::Span { direction, reach_class, missing_side, gap, margin, unit } => [vec![ParameterDef { name: "function.direction".to_string(), display_name: "Direction".to_string(), description: "Columns: reaches left and right; Rows: reaches up and down".to_string(), value: match direction { ObjectTransformObjectsSplitDirectionSettings::Columns => "Columns".to_string(), ObjectTransformObjectsSplitDirectionSettings::Rows => "Rows".to_string() }, param_type: ParamType::Dropdown, options: vec!["Columns".to_string(), "Rows".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSplitDirectionSettings :: Columns) { ObjectTransformObjectsSplitDirectionSettings::Columns => "Columns".to_string(), ObjectTransformObjectsSplitDirectionSettings::Rows => "Rows".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["columns", "rows"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.reach_class".to_string(), display_name: "Reach Class".to_string(), description: "The objects the area reaches to (e.g. the ladders)".to_string(), value: reach_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.missing_side".to_string(), display_name: "Missing Side".to_string(), description: "A side without an object to reach: the object's own edge, or no area at all".to_string(), value: match missing_side { ObjectTransformObjectsSpanMissingSideSettings::OwnEdge => "Own Edge".to_string(), ObjectTransformObjectsSpanMissingSideSettings::Remove => "Remove".to_string() }, param_type: ParamType::Dropdown, options: vec!["Own Edge".to_string(), "Remove".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (ObjectTransformObjectsSpanMissingSideSettings :: OwnEdge) { ObjectTransformObjectsSpanMissingSideSettings::OwnEdge => "Own Edge".to_string(), ObjectTransformObjectsSpanMissingSideSettings::Remove => "Remove".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["own_edge", "remove"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.gap".to_string(), display_name: "Gap".to_string(), description: "Space left free in front of a reached object".to_string(), value: format!("{}", gap), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.margin".to_string(), display_name: "Margin".to_string(), description: "Added to both long edges (above and below for Columns)".to_string(), value: format!("{}", margin), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "function.unit".to_string(), display_name: "Unit".to_string(), description: "Unit `gap` and `margin` are expressed in".to_string(), value: match unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: NanoMeter) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["gap", "margin"], section: String::new() }]].concat() }, vec![ParameterDef { name: "input_class".to_string(), display_name: "Input Class".to_string(), description: "ROIs carrying this class are the input to the transform".to_string(), value: _s.input_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "If unset, the transformed shape replaces the input object in place.\n\nIf set, a new object carrying this class is created for each transformed input object instead,\nleaving the input object untouched.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass :: Unset).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::TranslateImage(_s) => [vec![ParameterDef { name: "dy".to_string(), display_name: "Dy".to_string(), description: "Shift down (+) or up (−) in pixels; fractions allowed.".to_string(), value: format!("{}", _s.dy), param_type: ParamType::Spinner, options: vec![], min: -1000.0f32, max: 1000.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f64)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "dx".to_string(), display_name: "Dx".to_string(), description: "Shift right (+) or left (−) in pixels; fractions allowed.".to_string(), value: format!("{}", _s.dx), param_type: ParamType::Spinner, options: vec![], min: -1000.0f32, max: 1000.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (0.0f64)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "interpolation".to_string(), display_name: "Interpolation".to_string(), description: "How pixel values between grid positions are computed.".to_string(), value: match _s.interpolation { SpatialTransformTranslateImageInterpolationSettings::Nearest => "Nearest".to_string(), SpatialTransformTranslateImageInterpolationSettings::Linear => "Linear".to_string(), SpatialTransformTranslateImageInterpolationSettings::Cubic => "Cubic".to_string() }, param_type: ParamType::Dropdown, options: vec!["Nearest".to_string(), "Linear".to_string(), "Cubic".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SpatialTransformTranslateImageInterpolationSettings :: Linear) { SpatialTransformTranslateImageInterpolationSettings::Nearest => "Nearest".to_string(), SpatialTransformTranslateImageInterpolationSettings::Linear => "Linear".to_string(), SpatialTransformTranslateImageInterpolationSettings::Cubic => "Cubic".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["nearest", "linear", "cubic"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "padding".to_string(), display_name: "Padding".to_string(), description: "What fills the strip that the shift empties at the image edge.".to_string(), value: match _s.padding { SpatialTransformTranslateImagePaddingSettings::Replicate => "Replicate".to_string(), SpatialTransformTranslateImagePaddingSettings::Reflect => "Reflect".to_string(), SpatialTransformTranslateImagePaddingSettings::Constant => "Constant".to_string() }, param_type: ParamType::Dropdown, options: vec!["Replicate".to_string(), "Reflect".to_string(), "Constant".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SpatialTransformTranslateImagePaddingSettings :: Replicate) { SpatialTransformTranslateImagePaddingSettings::Replicate => "Replicate".to_string(), SpatialTransformTranslateImagePaddingSettings::Reflect => "Reflect".to_string(), SpatialTransformTranslateImagePaddingSettings::Constant => "Constant".to_string() }, advanced: false, option_advanced: vec![false, false, false], option_keys: &["replicate", "reflect", "constant"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "pad_value".to_string(), display_name: "Pad Value".to_string(), description: "Fill value for padding = Constant.".to_string(), value: format!("{}", _s.pad_value), param_type: ParamType::Spinner, options: vec![], min: -65535.0f32, max: 65535.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::UNet(_s) => [vec![ParameterDef { name: "model_path".to_string(), display_name: "Model Path".to_string(), description: "The U-Net model file (EVAnalyzer's `.safetensors`).".to_string(), value: _s.model_path.display().to_string(), param_type: ParamType::FilePath, options: vec![crate::NN_MODEL_EXTENSIONS.to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (PathBuf::default()).display().to_string(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "segmentation_class".to_string(), display_name: "Segmentation Class".to_string(), description: "The class assigned to pixels whose predicted probability reaches\n`probability_threshold`. All other pixels are assigned `SegmentationClass::BACKGROUND`.".to_string(), value: format!("{}", _s.segmentation_class.as_u32()), param_type: ParamType::SegClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (SegmentationClass (1)).as_u32()), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "probability_threshold".to_string(), display_name: "Probability Threshold".to_string(), description: "Probability above which a pixel is classified as foreground.".to_string(), value: format!("{}", _s.probability_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_mode".to_string(), display_name: "Output Mode".to_string(), description: "How to interpret the model output when it has more than one channel.\nIgnored for single-channel outputs.".to_string(), value: match _s.output_mode { AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses => "Softmax Classes".to_string(), AiSegmentationUnetUNetOutputModeSettings::IndependentChannels => "Independent Channels".to_string() }, param_type: ParamType::Dropdown, options: vec!["Softmax Classes".to_string(), "Independent Channels".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationUnetUNetOutputModeSettings :: SoftmaxClasses) { AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses => "Softmax Classes".to_string(), AiSegmentationUnetUNetOutputModeSettings::IndependentChannels => "Independent Channels".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["softmax_classes", "independent_channels"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "foreground_channel".to_string(), display_name: "Foreground Channel".to_string(), description: "Index of the channel holding the foreground probability, used only\nwhen the model output has more than one channel. Out-of-range values\nare clamped to the last available channel.\n\n* For `SoftmaxClasses`, this is typically the last channel (e.g. `1`\nfor a 2-class background/foreground head).\n* For `IndependentChannels`, this is whichever channel the model\ndedicates to the foreground mask — commonly `0` for boundary-aware\nmodels, which conventionally output mask before boundary.".to_string(), value: format!("{}", _s.foreground_channel), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 16.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (1i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "boundary_channel".to_string(), display_name: "Boundary Channel".to_string(), description: "Index of an optional **boundary** channel for boundary-aware models\n(e.g. bioimage.io's `affable-shark` / NucleiSegmentationBoundaryModel,\nwhich outputs mask in channel 0 and boundary in channel 1). Set to `-1`\nto disable.\n\nWhen enabled, a pixel is classified as foreground only where the\nforeground probability reaches `probability_threshold` **and** the\nboundary probability stays below `boundary_threshold`. This carves the\npredicted boundaries out as thin gaps, so a following `ConnectedComponents`\nseparates touching objects directly — which is the whole point of a\nboundary model and the only way to split nuclei a plain mask merges.".to_string(), value: format!("{}", _s.boundary_channel), param_type: ParamType::Spinner, options: vec![], min: -1.0f32, max: 16.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (-1i32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "boundary_threshold".to_string(), display_name: "Boundary Threshold".to_string(), description: "Boundary probability at or above which a pixel is treated as an object\nboundary and excluded from the foreground. Only used when\n`boundary_channel` is enabled (>= 0). Lower values cut wider gaps\n(separate more aggressively); higher values cut thinner gaps.".to_string(), value: format!("{}", _s.boundary_threshold), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0100f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "piece_size".to_string(), display_name: "Piece Size".to_string(), description: "How large the pieces are that a large tile runs through the network\nin: smaller ones take less RAM, larger ones are faster.".to_string(), value: match _s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, param_type: ParamType::Dropdown, options: vec!["Auto".to_string(), "Fixed".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationPieceSizePieceSizeSettings :: Auto) { AiSegmentationPieceSizePieceSizeSettings::Auto => "Auto".to_string(), AiSegmentationPieceSizePieceSizeSettings::Fixed { .. } => "Fixed".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["auto", "fixed"], unit_of: &[], section: String::new() }], match &_s.piece_size { AiSegmentationPieceSizePieceSizeSettings::Auto => vec![], AiSegmentationPieceSizePieceSizeSettings::Fixed { side } => vec![ParameterDef { name: "piece_size.side".to_string(), display_name: "Side".to_string(), description: "Pixels per side of a piece.".to_string(), value: format!("{}", side), param_type: ParamType::Spinner, options: vec![], min: 256.0f32, max: 4096.0f32, step: 256.0000f32, groups: vec![], default_value: format!("{}", (1024i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }] }, vec![ParameterDef { name: "normalization".to_string(), display_name: "Normalization".to_string(), description: "How the image is scaled before the model sees it: by default as the\nmodel file says (e.g. zero mean, unit variance over the tile).".to_string(), value: match _s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, param_type: ParamType::Dropdown, options: vec!["Model Default".to_string(), "Percentile".to_string(), "Off".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (AiSegmentationInputNormalizationInputNormalizationSettings :: ModelDefault) { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => "Model Default".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { .. } => "Percentile".to_string(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => "Off".to_string() }, advanced: true, option_advanced: vec![false, false, false], option_keys: &["model_default", "percentile", "off"], unit_of: &[], section: String::new() }], match &_s.normalization { AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => vec![], AiSegmentationInputNormalizationInputNormalizationSettings::Percentile { low, high } => [vec![ParameterDef { name: "normalization.low".to_string(), display_name: "Low".to_string(), description: "The percentile that becomes 0.".to_string(), value: format!("{}", low), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (1.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "normalization.high".to_string(), display_name: "High".to_string(), description: "The percentile that becomes 1.".to_string(), value: format!("{}", high), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100.0f32, step: 0.1000f32, groups: vec![], default_value: format!("{}", (99.8f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(), AiSegmentationInputNormalizationInputNormalizationSettings::Off => vec![] }].concat(),
            Self::Vesselness(_s) => [vec![ParameterDef { name: "min_width".to_string(), display_name: "Min Width".to_string(), description: "The width of the thinnest lines to find.".to_string(), value: format!("{}", _s.min_width), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 1000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (2.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "max_width".to_string(), display_name: "Max Width".to_string(), description: "The width of the widest lines to find.".to_string(), value: format!("{}", _s.max_width), param_type: ParamType::Spinner, options: vec![], min: 0.5f32, max: 1000.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (6.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "width_steps".to_string(), display_name: "Width Steps".to_string(), description: "How many widths between the thinnest and the widest are tried\n(spaced evenly on a log scale). More: steadier response over the\nwidths, slower.".to_string(), value: format!("{}", _s.width_steps), param_type: ParamType::Spinner, options: vec![], min: 1.0f32, max: 10.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "width_unit".to_string(), display_name: "Width Unit".to_string(), description: "Unit the widths are expressed in.".to_string(), value: match _s.width_unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["min_width", "max_width"], section: String::new() }], vec![ParameterDef { name: "polarity".to_string(), display_name: "Polarity".to_string(), description: "Bright lines on a dark background (fluorescence) or dark lines on a\nbright one (brightfield).".to_string(), value: match _s.polarity { FiltersVesselnessLinePolaritySettings::Bright => "Bright".to_string(), FiltersVesselnessLinePolaritySettings::Dark => "Dark".to_string() }, param_type: ParamType::Dropdown, options: vec!["Bright".to_string(), "Dark".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersVesselnessLinePolaritySettings :: Bright) { FiltersVesselnessLinePolaritySettings::Bright => "Bright".to_string(), FiltersVesselnessLinePolaritySettings::Dark => "Dark".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["bright", "dark"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "blob_suppression".to_string(), display_name: "Blob Suppression".to_string(), description: "How strongly blobs are suppressed (Frangi's β): lower suppresses\nmore, so only clearly elongated structures stay.".to_string(), value: format!("{}", _s.blob_suppression), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 5.0f32, step: 0.0500f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "noise_level".to_string(), display_name: "Noise Level".to_string(), description: "Structures much weaker than this count as noise (Frangi's c, on the\nrelative 0..1 scale of the image's second derivatives). 0:\nautomatic - half the strongest structure in the image (on a whole\nslide: in each tile).".to_string(), value: format!("{}", _s.noise_level), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 1.0f32, step: 0.0010f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Voronoi(_s) => [vec![ParameterDef { name: "centers".to_string(), display_name: "Centers".to_string(), description: "Object class whose instances act as Voronoi seed points.".to_string(), value: _s.centers.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "center_filter_classes".to_string(), display_name: "Center Filter Classes".to_string(), description: "Additional label filters applied to center objects before tessellation.\n\nOnly center objects that carry all listed classes pass the filter.\nLeave empty to include all objects of `centers`.".to_string(), value: _s.center_filter_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.center_filter_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "mask".to_string(), display_name: "Mask".to_string(), description: "Object class used to spatially constrain the Voronoi areas.\n\nEach computed Voronoi region is intersected with the union of all mask objects,\ndiscarding pixels that fall outside the mask. Set to `Unset` to expand\nto the full image boundary instead.".to_string(), value: _s.mask.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "mask_filter_classes".to_string(), display_name: "Mask Filter Classes".to_string(), description: "Additional label filters applied to mask objects.\n\nOnly mask objects that carry all listed classes pass the filter.\nLeave empty to include all objects of `mask`.".to_string(), value: _s.mask_filter_classes.iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), param_type: ParamType::MultiObjClass, options: (0u32..33u32).map(|__idx| if _s.mask_filter_classes.iter().any(|c| c.to_u32() == Some(__idx)) { "1".to_string() } else { "0".to_string() }).collect::<Vec<_>>(), min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (Vec::<ObjectClass>::new()).iter().filter(|c| **c != ObjectClass::Unset).map(|c| c.to_text()).collect::<Vec<_>>().join(","), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output_class".to_string(), display_name: "Output Class".to_string(), description: "Object class assigned to the resulting Voronoi region ROIs.".to_string(), value: _s.output_class.to_text(), param_type: ParamType::ObjClass, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: (ObjectClass::default()).to_text(), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "unit".to_string(), display_name: "Unit".to_string(), description: "Unit in which `max_radius` is expressed (e.g. pixels, nm, µm).".to_string(), value: match _s.unit { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, param_type: ParamType::SizeUnits, options: vec!["nm".to_string(), "µm".to_string(), "px".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SizeUnits :: Pixels) { SizeUnits::NanoMeter => "nm".to_string(), SizeUnits::MicroMeter => "µm".to_string(), SizeUnits::Pixels => "px".to_string() }, advanced: false, option_advanced: vec![], option_keys: &["nm", "um", "px"], unit_of: &["max_radius"], section: String::new() }], vec![ParameterDef { name: "max_radius".to_string(), display_name: "Max Radius".to_string(), description: "Maximum expansion radius for a Voronoi region.\n\nPixels farther than this distance from the nearest seed center are excluded\nfrom the region. Use `0` or a negative value to disable the limit.".to_string(), value: format!("{}", _s.max_radius), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_areas_at_the_edges".to_string(), display_name: "Exclude Areas At The Edges".to_string(), description: "Discard Voronoi regions that touch the image border.".to_string(), value: format!("{}", _s.exclude_areas_at_the_edges), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "exclude_areas_with_no_center".to_string(), display_name: "Exclude Areas With No Center".to_string(), description: "Discard Voronoi regions whose originating center object was filtered out or missing.".to_string(), value: format!("{}", _s.exclude_areas_with_no_center), param_type: ParamType::Toggle, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (bool::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
            Self::Watershed(_s) => [vec![ParameterDef { name: "maximum_finder_tolerance".to_string(), display_name: "Maximum Finder Tolerance".to_string(), description: "Prominence tolerance for the maximum finder, in pixels of distance -\n**or**, when `seed_source == Intensity`, the maxima-suppression\nradius in pixels, derived from the typical object diameter (the\ndisk-shaped local-maximum search footprint is `max(1, this - 0.5)`).\nSame field, two meanings depending on which surface seeds come from -\nboth are fundamentally a spatial scale over the *seed-finding*\nsurface, only the surface itself changes.\n\nFor `DistanceMap`: a local maximum of the distance map is treated as\na separate object only if it protrudes more than this value above\nthe ridge connecting it to a higher maximum. This is ImageJ's\n\"prominence\"/\"noise tolerance\" parameter.\n\n* **Low values**: more sensitive; may over-segment ragged objects.\n* **High values**: more robust; may fail to split genuinely touching objects.\n\nImageJ's default of `0.5` works well for most distance maps; raise it if a\nsingle object is being split into several pieces.".to_string(), value: format!("{}", _s.maximum_finder_tolerance), param_type: ParamType::Spinner, options: vec![], min: 0.1f32, max: 20.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (0.5f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "smoothing_sigma".to_string(), display_name: "Smoothing Sigma".to_string(), description: "Standard deviation (px) of an optional Gaussian blur applied *before*\nseed-finding, to the surface `seed_source` seeds from - the distance\nmap for `DistanceMap`, or the grayscale intensity image for\n`Intensity` (smoothing the intensity image keeps noise from creating\nspurious brightness peaks, each of which would become its own seed).\n`0` disables it. The watershed *flood*\nalways runs on the (unsmoothed-by-this-field) distance map either way.\n\nImageJ's `trueEdmHeight` correction already handles ordinary ragged mask\nboundaries, so this is rarely needed for `DistanceMap`; for extremely\nnoisy AI masks a value of `1.0`–`2.0` can further suppress spurious maxima.".to_string(), value: format!("{}", _s.smoothing_sigma), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 10.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (0.0f32)), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "min_object_size".to_string(), display_name: "Min Object Size".to_string(), description: "Minimum object size, in pixels. After segmentation, any object smaller than\nthis is removed (its pixels become background). `0` disables the filter.\n\nUse it to drop tiny fragments left by very ragged masks.".to_string(), value: format!("{}", _s.min_object_size), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 100000.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (0i32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "seed_source".to_string(), display_name: "Seed Source".to_string(), description: "What surface local maxima are seeded from. The watershed *flood*\nitself is unaffected either way - it always runs on the distance\nmap (the \"Shape\" watershed: boundaries follow the objects' geometry\neven when the seeds come from brightness).\n\n`DistanceMap` (default) emulates ImageJ's watershed implementation:\nseeds and flood both come from the distance map. `Intensity` instead\nfinds seeds as local maxima of the (optionally smoothed) grayscale\nimage, restricted to each object's own footprint (\"Intensity\"\nunclumping) - the fix for diffusely-connected regions whose *shape*\nhas no separate peaks but whose *brightness* clearly does.".to_string(), value: match _s.seed_source { SegmentationWatershedSeedSourceSettings::DistanceMap => "Distance Map".to_string(), SegmentationWatershedSeedSourceSettings::Intensity => "Intensity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Distance Map".to_string(), "Intensity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (SegmentationWatershedSeedSourceSettings :: DistanceMap) { SegmentationWatershedSeedSourceSettings::DistanceMap => "Distance Map".to_string(), SegmentationWatershedSeedSourceSettings::Intensity => "Intensity".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["distance_map", "intensity"], unit_of: &[], section: String::new() }]].concat(),
            Self::WaveletSpots(_s) => [vec![ParameterDef { name: "levels".to_string(), display_name: "Levels".to_string(), description: "How many levels are computed: level i holds details of about 2^i\npixels, so 3 suits spots up to about 8 px.".to_string(), value: format!("{}", _s.levels), param_type: ParamType::Dropdown, options: vec!["2".to_string(), "3".to_string(), "4".to_string(), "5".to_string()], min: 2.0f32, max: 5.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (3usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "first_level".to_string(), display_name: "First Level".to_string(), description: "The finest level that is combined; the levels below are skipped.\nLevel 1 is mostly noise: 2 gives fewer false spots for spots of 4 px\nand more. At most `levels`.".to_string(), value: format!("{}", _s.first_level), param_type: ParamType::Dropdown, options: vec!["1".to_string(), "2".to_string(), "3".to_string(), "4".to_string(), "5".to_string()], min: 1.0f32, max: 5.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (1usize)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "noise_factor".to_string(), display_name: "Noise Factor".to_string(), description: "A level counts at a pixel only where it is at least this many times\nits noise; 3 in the paper.".to_string(), value: format!("{}", _s.noise_factor), param_type: ParamType::Spinner, options: vec![], min: 0.0f32, max: 20.0f32, step: 0.5000f32, groups: vec![], default_value: format!("{}", (3.0f32)), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "noise".to_string(), display_name: "Noise".to_string(), description: "How the noise of each level is estimated.".to_string(), value: match _s.noise { FiltersWaveletSpotsWaveletNoiseSettings::PerLevel => "Per Level".to_string(), FiltersWaveletSpotsWaveletNoiseSettings::FinestLevel => "Finest Level".to_string() }, param_type: ParamType::Dropdown, options: vec!["Per Level".to_string(), "Finest Level".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersWaveletSpotsWaveletNoiseSettings :: PerLevel) { FiltersWaveletSpotsWaveletNoiseSettings::PerLevel => "Per Level".to_string(), FiltersWaveletSpotsWaveletNoiseSettings::FinestLevel => "Finest Level".to_string() }, advanced: true, option_advanced: vec![false, false], option_keys: &["per_level", "finest_level"], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "output".to_string(), display_name: "Output".to_string(), description: "The unit of the result.".to_string(), value: match _s.output { FiltersWaveletSpotsWaveletOutputSettings::Product => "Product".to_string(), FiltersWaveletSpotsWaveletOutputSettings::Intensity => "Intensity".to_string() }, param_type: ParamType::Dropdown, options: vec!["Product".to_string(), "Intensity".to_string()], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: match (FiltersWaveletSpotsWaveletOutputSettings :: Product) { FiltersWaveletSpotsWaveletOutputSettings::Product => "Product".to_string(), FiltersWaveletSpotsWaveletOutputSettings::Intensity => "Intensity".to_string() }, advanced: false, option_advanced: vec![false, false], option_keys: &["product", "intensity"], unit_of: &[], section: String::new() }]].concat(),
            Self::WeightedDeviation(_s) => [vec![ParameterDef { name: "kernel_size".to_string(), display_name: "Kernel Size".to_string(), description: "The size of the local neighborhood window.\n\nMust be an odd number. Larger windows capture broader texture\nvariations but increase computational load.".to_string(), value: format!("{}", _s.kernel_size), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (usize::default())), advanced: false, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }], vec![ParameterDef { name: "sigma".to_string(), display_name: "Sigma".to_string(), description: "The standard deviation for the Gaussian weighting function.\n\nDefines the \"softness\" of the neighborhood boundaries. A larger\nsigma includes more of the surrounding context in the deviation calculation.".to_string(), value: format!("{}", _s.sigma), param_type: ParamType::Number, options: vec![], min: 0.0f32, max: 0.0f32, step: 1.0000f32, groups: vec![], default_value: format!("{}", (f32::default())), advanced: true, option_advanced: vec![], option_keys: &[], unit_of: &[], section: String::new() }]].concat(),
        }
    }

    pub fn to_summary(&self) -> String {
        match self {
            Self::AiObjectClassifier(s) => format!("Min Certainty: {:.3}", s.min_certainty),
            Self::Bandpass(s) => format!(
                "Sigma Small: {:.3} · Sigma Large: {:.3}",
                s.sigma_small, s.sigma_large
            ),
            Self::Blur(s) => format!("Kernel size: {:.3}", s.kernel_size),
            Self::Cellpose(_) => String::new(),
            Self::ClassifyObjects(s) => format!(
                "Min Size: {:.3} · Min Eccentricity: {:.3} · Max Eccentricity: {:.3} · Allow Edge Touching: {}",
                s.min_size, s.min_eccentricity, s.max_eccentricity, s.allow_edge_touching
            ),
            Self::ColocalizeObjects(_) => String::new(),
            Self::ColorDeconvolution(s) => format!(
                "Stains: {} · Keep: {}",
                match s.stains {
                    FiltersColorDeconvolutionStainVectorsSettings::HDab => "H-DAB".to_string(),
                    FiltersColorDeconvolutionStainVectorsSettings::HE => "H&E".to_string(),
                    FiltersColorDeconvolutionStainVectorsSettings::HEDab => "H-E-DAB".to_string(),
                    FiltersColorDeconvolutionStainVectorsSettings::Custom { .. } =>
                        "Custom".to_string(),
                },
                match s.output {
                    FiltersColorDeconvolutionStainOutputSettings::Stain1 =>
                        "Stain 1 (Hematoxylin)".to_string(),
                    FiltersColorDeconvolutionStainOutputSettings::Stain2 =>
                        "Stain 2 (DAB / Eosin)".to_string(),
                    FiltersColorDeconvolutionStainOutputSettings::Stain3 =>
                        "Stain 3 (DAB in H-E-DAB / residual)".to_string(),
                }
            ),
            Self::ColorFilterCommand(s) => format!("Max. Hue: {:.3}", s.range.max_h),
            Self::ColorToGrayscale(s) => format!(
                "Method: {}",
                match s.method {
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness =>
                        "Brightness".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Red => "Red".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Green => "Green".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Blue => "Blue".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Average =>
                        "Average".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Maximum =>
                        "Maximum".to_string(),
                    FiltersColorToGrayscaleGrayscaleMethodSettings::Darkness =>
                        "Darkness".to_string(),
                }
            ),
            Self::ConnectedComponents(s) => format!("Min Size: {:.3}", s.min_size),
            Self::DifferenceOfGaussians(s) => format!("Sigma: {:.3}", s.sigma),
            Self::DistanceTransform(_) => String::new(),
            Self::EdgeDetectionCanny(_) => String::new(),
            Self::EdgeDetectionSobel(_) => String::new(),
            Self::EnhanceContrast(_) => String::new(),
            Self::ExcludeImage(s) => format!(
                "Exclude When: {}",
                match s.exclude_when {
                    MeasureExcludeImageExcludeWhenSettings::AnyRule => "Any Rule".to_string(),
                    MeasureExcludeImageExcludeWhenSettings::AllRules => "All Rules".to_string(),
                }
            ),
            Self::ExtractObjects(_) => String::new(),
            Self::FillHoles(_) => String::new(),
            Self::FillObjectHoles(_) => String::new(),
            Self::FindMaxima(s) => format!(
                "Radius: {:.3} · Cutoff: {} · Min Quality: {:.3}",
                s.radius,
                match s.cutoff {
                    SegmentationFindMaximaMaximaCutoffSettings::Manual => "Manual".to_string(),
                    SegmentationFindMaximaMaximaCutoffSettings::Otsu => "Otsu".to_string(),
                    SegmentationFindMaximaMaximaCutoffSettings::Noise { .. } => "Noise".to_string(),
                },
                s.min_quality
            ),
            Self::GaussianBlur(s) => {
                format!("Kernel Size: {:.3} · Sigma: {:.3}", s.kernel_size, s.sigma)
            }
            Self::GrowRegions(s) => format!(
                "Growth Channel: {} · Order: {} · Stop: {} · Max Distance: {:.3}",
                match s.growth_channel {
                    ObjectGrowRegionsGrowChannelSettings::PipelineStep =>
                        "Pipeline Step".to_string(),
                    ObjectGrowRegionsGrowChannelSettings::ImageChannel(_) =>
                        "Image Channel".to_string(),
                    ObjectGrowRegionsGrowChannelSettings::Memory(_) => "Memory".to_string(),
                },
                match s.order {
                    ObjectGrowRegionsGrowthOrderSettings::Intensity => "Intensity".to_string(),
                    ObjectGrowRegionsGrowthOrderSettings::Similarity => "Similarity".to_string(),
                },
                match s.stop {
                    ObjectGrowRegionsStopRuleSettings::Relative { .. } => "Relative".to_string(),
                    ObjectGrowRegionsStopRuleSettings::Tolerance { .. } => "Tolerance".to_string(),
                    ObjectGrowRegionsStopRuleSettings::Threshold { .. } => "Threshold".to_string(),
                    ObjectGrowRegionsStopRuleSettings::Noise { .. } => "Noise".to_string(),
                },
                s.max_distance
            ),
            Self::Hessian(_) => String::new(),
            Self::IlluminationCorrection(_) => String::new(),
            Self::ImageCache(_) => String::new(),
            Self::ImageMath(_) => String::new(),
            Self::IntensityTransformation(_) => String::new(),
            Self::Laplacian(s) => format!("Kernel Size: {:.3}", s.kernel_size),
            Self::LaplacianOfGaussian(s) => format!("Sigma: {:.3}", s.sigma),
            Self::LoadAnnotatedObjects(_) => String::new(),
            Self::LoadChannel(_) => String::new(),
            Self::MeasureFilamentTree(s) => format!("ID: {}", s.id),
            Self::MeasureImageAreaOccupied(s) => format!("ID: {}", s.id),
            Self::MeasureImageColocalization(s) => format!("ID: {}", s.id),
            Self::MeasureImageIntensity(s) => format!("ID: {}", s.id),
            Self::MeasureImageQuality(s) => format!("ID: {}", s.id),
            Self::MeasureImageTexture(s) => format!("ID: {} · Scale [px]: {:.3}", s.id, s.scale),
            Self::MeasureObjectColocalization(s) => format!("ID: {}", s.id),
            Self::MeasureObjectDistanceToParent(s) => format!("ID: {}", s.id),
            Self::MeasureObjectNeighbors(s) => format!("ID: {}", s.id),
            Self::MeasureObjectShape(s) => format!("ID: {}", s.id),
            Self::MeasureObjectSholl(s) => format!("ID: {} · Ring Step: {:.3}", s.id, s.ring_step),
            Self::MeasureObjectSkeleton(s) => format!("ID: {}", s.id),
            Self::MeasureObjectTexture(s) => format!("ID: {} · Scale [px]: {:.3}", s.id, s.scale),
            Self::MeasureTrackMotion(s) => {
                format!("ID: {} · Average Over: {:.3}", s.id, s.average_over)
            }
            Self::MedianSubtract(_) => String::new(),
            Self::MorphologicalCommand(s) => format!(
                "Kernel Shape: {} · Size: {}",
                match s.kernel_shape {
                    MorphologyMorphologicalTransformationKernelShapesSettings::Disk =>
                        "Disk".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse =>
                        "Ellipse".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Square =>
                        "Square".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Rectangle =>
                        "Rectangle".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Diamond =>
                        "Diamond".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Octagon =>
                        "Octagon".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Star =>
                        "Star".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::Cross =>
                        "Cross".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::LineHorizontal =>
                        "Line Horizontal".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::LineVertical =>
                        "Line Vertical".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal45 =>
                        "Line Diagonal 45".to_string(),
                    MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135 =>
                        "Line Diagonal 135".to_string(),
                },
                match s.size {
                    MorphologyMorphologicalTransformationKernelSizingSettings::Radius {
                        ..
                    } => "Radius".to_string(),
                    MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
                        ..
                    } => "Kernel Size".to_string(),
                }
            ),
            Self::ObjectMath(s) => format!(
                "Operation: {}",
                match s.operation {
                    ObjectObjectMathObjectSetOperationSettings::And => "And".to_string(),
                    ObjectObjectMathObjectSetOperationSettings::Or => "Or".to_string(),
                    ObjectObjectMathObjectSetOperationSettings::Xor => "Xor".to_string(),
                    ObjectObjectMathObjectSetOperationSettings::Subtract => "Subtract".to_string(),
                }
            ),
            Self::PixelClassifier(s) => format!("Min Certainty: {:.3}", s.min_certainty),
            Self::Propagation(_) => String::new(),
            Self::RankFilter(_) => String::new(),
            Self::RelateObjects(_) => String::new(),
            Self::RollingBall(_) => String::new(),
            Self::SaveImage(_) => String::new(),
            Self::Script(_) => String::new(),
            Self::SkeletonizeObjects(s) => format!("Min Branch Length: {:.3}", s.min_branch_length),
            Self::Spotnet(s) => format!("Threshold: {:.3}", s.threshold),
            Self::Stardist(_) => String::new(),
            Self::StructureTensor(_) => String::new(),
            Self::SubtractReferenceChannel(s) => format!(
                "Alignment: {} · Factor: {}",
                match s.alignment {
                    MathSubtractReferenceChannelAlignmentSettings::Auto { .. } =>
                        "Auto".to_string(),
                    MathSubtractReferenceChannelAlignmentSettings::Fixed { .. } =>
                        "Fixed".to_string(),
                    MathSubtractReferenceChannelAlignmentSettings::None => "None".to_string(),
                },
                match s.factor {
                    MathSubtractReferenceChannelFactorSettings::RobustFit { .. } =>
                        "Robust Fit".to_string(),
                    MathSubtractReferenceChannelFactorSettings::Fixed { .. } => "Fixed".to_string(),
                    MathSubtractReferenceChannelFactorSettings::ExposureRatio { .. } =>
                        "Exposure Ratio".to_string(),
                }
            ),
            Self::Threshold(_) => String::new(),
            Self::TraceFilaments(s) => format!("Max Reach: {:.3}", s.max_reach),
            Self::TrackKalman(_) => String::new(),
            Self::TrackLap(_) => String::new(),
            Self::TrackNearestNeighbor(_) => String::new(),
            Self::TrackOverlap(_) => String::new(),
            Self::TransformObjects(s) => format!(
                "Function: {}",
                match s.function {
                    ObjectTransformObjectsTransformFunctionSettings::Scale { .. } =>
                        "Scale".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::SnapArea { .. } =>
                        "Snap Area".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::MinCircle { .. } =>
                        "Min Circle".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::DrawCircle { .. } =>
                        "Draw Circle".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { .. } =>
                        "Fitting Ellipse".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::Expand { .. } =>
                        "Expand".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap {
                        ..
                    } => "Expand Without Overlap".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::Shrink { .. } =>
                        "Shrink".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::BoundingBox { .. } =>
                        "Bounding Box".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::Split { .. } =>
                        "Split".to_string(),
                    ObjectTransformObjectsTransformFunctionSettings::Span { .. } =>
                        "Span".to_string(),
                }
            ),
            Self::TranslateImage(s) => format!("Dy: {:.3} · Dx: {:.3}", s.dy, s.dx),
            Self::UNet(_) => String::new(),
            Self::Vesselness(s) => format!(
                "Min Width: {:.3} · Max Width: {:.3}",
                s.min_width, s.max_width
            ),
            Self::Voronoi(_) => String::new(),
            Self::Watershed(_) => String::new(),
            Self::WaveletSpots(s) => format!("Levels: {:.3}", s.levels),
            Self::WeightedDeviation(_) => String::new(),
        }
    }

    /// Every object class this command creates, reads or filters on.
    /// Segmentation classes count as the object class Extract Objects turns
    /// them into. `Unset`, a module's `Local` classes, Background, the
    /// manual-annotation marker and
    /// `ModelClass`/`ModelSegmentationClass` fields (a trained model's own
    /// class IDs) are left out - they never name a class of the project.
    pub fn object_classes(&self) -> Vec<ObjectClass> {
        let mut classes = self.all_object_classes();
        classes.retain(|c| {
            !matches!(c, ObjectClass::Unset | ObjectClass::Local(_))
                && *c != ObjectClass::BACKGROUND
                && c.to_u32() != Some(SegmentationClass::MANUAL_ANNOTATED.0)
        });
        classes
    }

    /// A measurement step's ID - unique in the project, its
    /// measurements' keys start with it. `None`: no measurement step.
    pub fn measurement_id(&self) -> Option<&str> {
        match self {
            Self::MeasureFilamentTree(s) => Some(s.id.as_str()),
            Self::MeasureImageAreaOccupied(s) => Some(s.id.as_str()),
            Self::MeasureImageColocalization(s) => Some(s.id.as_str()),
            Self::MeasureImageIntensity(s) => Some(s.id.as_str()),
            Self::MeasureImageQuality(s) => Some(s.id.as_str()),
            Self::MeasureImageTexture(s) => Some(s.id.as_str()),
            Self::MeasureObjectColocalization(s) => Some(s.id.as_str()),
            Self::MeasureObjectDistanceToParent(s) => Some(s.id.as_str()),
            Self::MeasureObjectNeighbors(s) => Some(s.id.as_str()),
            Self::MeasureObjectShape(s) => Some(s.id.as_str()),
            Self::MeasureObjectSholl(s) => Some(s.id.as_str()),
            Self::MeasureObjectSkeleton(s) => Some(s.id.as_str()),
            Self::MeasureObjectTexture(s) => Some(s.id.as_str()),
            Self::MeasureTrackMotion(s) => Some(s.id.as_str()),
            Self::SubtractReferenceChannel(s) => Some(s.id.as_str()),
            Self::Threshold(s) => Some(s.id.as_str()),
            _ => None,
        }
    }

    /// [`Self::measurement_id`] to change.
    pub fn measurement_id_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::MeasureFilamentTree(s) => Some(&mut s.id),
            Self::MeasureImageAreaOccupied(s) => Some(&mut s.id),
            Self::MeasureImageColocalization(s) => Some(&mut s.id),
            Self::MeasureImageIntensity(s) => Some(&mut s.id),
            Self::MeasureImageQuality(s) => Some(&mut s.id),
            Self::MeasureImageTexture(s) => Some(&mut s.id),
            Self::MeasureObjectColocalization(s) => Some(&mut s.id),
            Self::MeasureObjectDistanceToParent(s) => Some(&mut s.id),
            Self::MeasureObjectNeighbors(s) => Some(&mut s.id),
            Self::MeasureObjectShape(s) => Some(&mut s.id),
            Self::MeasureObjectSholl(s) => Some(&mut s.id),
            Self::MeasureObjectSkeleton(s) => Some(&mut s.id),
            Self::MeasureObjectTexture(s) => Some(&mut s.id),
            Self::MeasureTrackMotion(s) => Some(&mut s.id),
            Self::SubtractReferenceChannel(s) => Some(&mut s.id),
            Self::Threshold(s) => Some(&mut s.id),
            _ => None,
        }
    }

    /// How a new name of this measurement step starts ("pearson" ->
    /// "pearson_01").
    pub fn measurement_id_prefix(&self) -> Option<&'static str> {
        match self {
            Self::MeasureFilamentTree(_) => Some("tree"),
            Self::MeasureImageAreaOccupied(_) => Some("area_occupied"),
            Self::MeasureImageColocalization(_) => Some("coloc"),
            Self::MeasureImageIntensity(_) => Some("intensity"),
            Self::MeasureImageQuality(_) => Some("quality"),
            Self::MeasureImageTexture(_) => Some("texture"),
            Self::MeasureObjectColocalization(_) => Some("object_coloc"),
            Self::MeasureObjectDistanceToParent(_) => Some("parent_distance"),
            Self::MeasureObjectNeighbors(_) => Some("neighbors"),
            Self::MeasureObjectShape(_) => Some("shape"),
            Self::MeasureObjectSholl(_) => Some("sholl"),
            Self::MeasureObjectSkeleton(_) => Some("skeleton"),
            Self::MeasureObjectTexture(_) => Some("object_texture"),
            Self::MeasureTrackMotion(_) => Some("motion"),
            Self::SubtractReferenceChannel(_) => Some("reference"),
            Self::Threshold(_) => Some("threshold"),
            _ => None,
        }
    }

    /// The module local classes (`ObjectClass::Local`) this command
    /// uses - only allowed inside a module.
    pub fn local_classes(&self) -> Vec<ObjectClass> {
        let mut classes = self.all_object_classes();
        classes.retain(|c| matches!(c, ObjectClass::Local(_)));
        classes
    }

    fn all_object_classes(&self) -> Vec<ObjectClass> {
        let mut classes: Vec<ObjectClass> = Vec::new();
        match self {
            Self::AiObjectClassifier(s) => {
                for item0 in s.segmentation_mapping.iter() {
                    classes.push(item0.output_class);
                }
                classes.extend(
                    s.origin_segmentation
                        .iter()
                        .copied()
                        .map(ObjectClass::from_segmentation_class),
                );
                classes.extend(s.input_classes.iter().copied());
            }
            Self::Bandpass(_) => {}
            Self::Blur(_) => {}
            Self::Cellpose(s) => {
                classes.push(ObjectClass::from_segmentation_class(s.segmentation_class));
            }
            Self::ClassifyObjects(s) => {
                classes.extend(
                    s.origin_segmentation
                        .iter()
                        .copied()
                        .map(ObjectClass::from_segmentation_class),
                );
                classes.extend(s.input_classes.iter().copied());
                classes.push(s.output_class);
                classes.push(s.overlapping_with);
            }
            Self::ColocalizeObjects(s) => {
                classes.extend(s.classes_to_coloc.iter().copied());
                classes.extend(s.exclude_classes.iter().copied());
                if let ObjectColocObjectsColocMultiplicitySettings::MultiFor(payload0) =
                    &s.multiplicity
                {
                    classes.extend(payload0.iter().copied());
                }
                classes.push(s.class_for_overlapping_areas);
                classes.push(s.mark_objects_of);
                classes.push(s.mark_as);
                classes.extend(s.filter_classes.iter().copied());
            }
            Self::ColorDeconvolution(_) => {}
            Self::ColorFilterCommand(_) => {}
            Self::ColorToGrayscale(_) => {}
            Self::ConnectedComponents(_) => {}
            Self::DifferenceOfGaussians(_) => {}
            Self::DistanceTransform(_) => {}
            Self::EdgeDetectionCanny(_) => {}
            Self::EdgeDetectionSobel(_) => {}
            Self::EnhanceContrast(_) => {}
            Self::ExcludeImage(_) => {}
            Self::ExtractObjects(s) => {
                for item0 in s.class_mapping.iter() {
                    classes.push(ObjectClass::from_segmentation_class(
                        item0.segmentation_class,
                    ));
                    classes.push(item0.object_class);
                }
            }
            Self::FillHoles(_) => {}
            Self::FillObjectHoles(_) => {}
            Self::FindMaxima(s) => {
                classes.push(ObjectClass::from_segmentation_class(s.segmentation_class));
            }
            Self::GaussianBlur(_) => {}
            Self::GrowRegions(s) => {
                classes.push(s.seeds);
                classes.push(s.mask);
                classes.push(s.output_class);
            }
            Self::Hessian(_) => {}
            Self::IlluminationCorrection(_) => {}
            Self::ImageCache(_) => {}
            Self::ImageMath(_) => {}
            Self::IntensityTransformation(_) => {}
            Self::Laplacian(_) => {}
            Self::LaplacianOfGaussian(_) => {}
            Self::LoadAnnotatedObjects(s) => {
                classes.extend(s.input_classes.iter().copied());
                classes.push(s.output_class);
            }
            Self::LoadChannel(_) => {}
            Self::MeasureFilamentTree(s) => {
                classes.push(s.segments);
                classes.push(s.somata);
            }
            Self::MeasureImageAreaOccupied(s) => {
                classes.push(s.object_class);
            }
            Self::MeasureImageColocalization(_) => {}
            Self::MeasureImageIntensity(_) => {}
            Self::MeasureImageQuality(_) => {}
            Self::MeasureImageTexture(_) => {}
            Self::MeasureObjectColocalization(s) => {
                classes.push(s.objects);
            }
            Self::MeasureObjectDistanceToParent(s) => {
                classes.push(s.children);
                classes.push(s.parent_class);
            }
            Self::MeasureObjectNeighbors(s) => {
                classes.push(s.objects);
                classes.push(s.neighbors);
            }
            Self::MeasureObjectShape(s) => {
                classes.push(s.objects);
            }
            Self::MeasureObjectSholl(s) => {
                classes.push(s.objects);
                classes.push(s.centre_from);
            }
            Self::MeasureObjectSkeleton(s) => {
                classes.push(s.objects);
                classes.push(s.diameter_from);
            }
            Self::MeasureObjectTexture(s) => {
                classes.push(s.objects);
            }
            Self::MeasureTrackMotion(s) => {
                classes.push(s.objects);
                classes.push(s.drift_reference);
            }
            Self::MedianSubtract(_) => {}
            Self::MorphologicalCommand(_) => {}
            Self::ObjectMath(s) => {
                classes.push(s.input_class);
                classes.push(s.other_class);
                classes.extend(s.other_filter_classes.iter().copied());
                classes.push(s.output_class);
            }
            Self::PixelClassifier(s) => {
                for item0 in s.segmentation_mapping.iter() {
                    classes.push(ObjectClass::from_segmentation_class(
                        item0.segmentation_class,
                    ));
                }
            }
            Self::Propagation(s) => {
                classes.push(s.seeds);
                classes.push(s.mask);
                classes.push(s.output_class);
            }
            Self::RankFilter(_) => {}
            Self::RelateObjects(s) => {
                classes.extend(s.child_classes.iter().copied());
                classes.extend(s.parent_classes.iter().copied());
            }
            Self::RollingBall(_) => {}
            Self::SaveImage(_) => {}
            Self::Script(_) => {}
            Self::SkeletonizeObjects(s) => {
                classes.push(s.input_class);
                classes.push(s.skeleton_class);
                classes.push(s.branch_point_class);
                classes.push(s.end_point_class);
            }
            Self::Spotnet(s) => {
                classes.push(ObjectClass::from_segmentation_class(s.segmentation_class));
            }
            Self::Stardist(s) => {
                classes.push(ObjectClass::from_segmentation_class(s.segmentation_class));
            }
            Self::StructureTensor(_) => {}
            Self::SubtractReferenceChannel(_) => {}
            Self::Threshold(s) => {
                for item0 in s.thresholds.iter() {
                    classes.push(ObjectClass::from_segmentation_class(
                        item0.segmentation_class,
                    ));
                }
            }
            Self::TraceFilaments(s) => {
                classes.push(s.seeds);
                classes.push(s.targets);
                classes.push(s.output_class);
            }
            Self::TrackKalman(s) => {
                classes.push(s.object_class);
            }
            Self::TrackLap(s) => {
                classes.push(s.object_class);
            }
            Self::TrackNearestNeighbor(s) => {
                classes.push(s.object_class);
            }
            Self::TrackOverlap(s) => {
                classes.push(s.object_class);
            }
            Self::TransformObjects(s) => {
                if let ObjectTransformObjectsTransformFunctionSettings::Span {
                    reach_class: reach_class0,
                    ..
                } = &s.function
                {
                    classes.push(*reach_class0);
                }
                classes.push(s.input_class);
                classes.push(s.output_class);
            }
            Self::TranslateImage(_) => {}
            Self::UNet(s) => {
                classes.push(ObjectClass::from_segmentation_class(s.segmentation_class));
            }
            Self::Vesselness(_) => {}
            Self::Voronoi(s) => {
                classes.push(s.centers);
                classes.extend(s.center_filter_classes.iter().copied());
                classes.push(s.mask);
                classes.extend(s.mask_filter_classes.iter().copied());
                classes.push(s.output_class);
            }
            Self::Watershed(_) => {}
            Self::WaveletSpots(_) => {}
            Self::WeightedDeviation(_) => {}
        }
        classes
    }

    pub fn apply_param_change(&mut self, param_name: &str, value: &str) {
        match self {
            Self::AiObjectClassifier(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if let Some(rest) = param_name.strip_prefix("segmentation_mapping.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.segmentation_mapping.get_mut(_idx)
                {
                    if nested_name == "object_class"
                        && let Some(v) = ObjectClass::from_text(value)
                    {
                        item.object_class = v;
                    }
                    if nested_name == "output_class"
                        && let Some(v) = ObjectClass::from_text(value)
                    {
                        item.output_class = v;
                    }
                }
                if param_name == "input_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.input_classes.contains(&id) {
                            s.input_classes.retain(|c| *c != id);
                        } else {
                            s.input_classes.push(id);
                        }
                    } else {
                        s.input_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "match_handling" {
                    s.match_handling = match value { "Add class on match" => ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::AddOutputClassIfMatch, "Reclassify on match" => ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch, _ => (s.match_handling).clone() };
                }
                if param_name == "min_certainty"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_certainty = v;
                }
            }
            Self::Bandpass(s) => {
                if param_name == "sigma_small"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma_small = v;
                }
                if param_name == "sigma_large"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma_large = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::Blur(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
            }
            Self::Cellpose(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if param_name == "segmentation_class"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.segmentation_class = SegmentationClass(v);
                }
                if param_name == "input_channels"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.input_channels = v;
                }
                if param_name == "probability_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.probability_threshold = v;
                }
                if param_name == "flow_iterations"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.flow_iterations = v;
                }
                if param_name == "min_object_size"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.min_object_size = v;
                }
                if param_name == "max_resize"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.max_resize = v;
                }
                if param_name == "flow_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.flow_threshold = v;
                }
                if param_name == "cellpose_postprocessing" {
                    s.cellpose_postprocessing = value == "true";
                }
                if param_name == "replicate_gray_channel" {
                    s.replicate_gray_channel = value == "true";
                }
                if param_name == "normalization" {
                    s.normalization = match value {
                        "Model Default" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
                        }
                        "Percentile" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                                low: 1.0f32,
                                high: 99.8f32,
                            }
                        }
                        "Off" => AiSegmentationInputNormalizationInputNormalizationSettings::Off,
                        _ => (s.normalization).clone(),
                    };
                }
                if let AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                    ref mut low,
                    ref mut high,
                } = s.normalization
                {
                    if param_name == "normalization.low"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *low = v;
                    }
                    if param_name == "normalization.high"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *high = v;
                    }
                }
            }
            Self::ClassifyObjects(s) => {
                if param_name == "origin_segmentation" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(|x| x.trim().parse::<u32>().ok())
                    {
                        if s.origin_segmentation.iter().any(|c| c.as_u32() == id) {
                            s.origin_segmentation.retain(|c| c.as_u32() != id);
                        } else {
                            s.origin_segmentation.push(SegmentationClass(id));
                        }
                    } else {
                        s.origin_segmentation = value
                            .split(',')
                            .filter(|x| !x.is_empty())
                            .filter_map(|x| x.trim().parse::<u32>().ok())
                            .map(SegmentationClass)
                            .collect();
                    }
                }
                if param_name == "input_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.input_classes.contains(&id) {
                            s.input_classes.retain(|c| *c != id);
                        } else {
                            s.input_classes.push(id);
                        }
                    } else {
                        s.input_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "match_handling" {
                    s.match_handling = match value { "Add class on match" => ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch, "Add class on mismatch" => ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfNotMatch, "Remove class on match" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfMatch, "Remove class on mismatch" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfNotMatch, "Remove output class on match" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfMatch, "Remove output class on mismatch" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfNotMatch, "Remove objects matching criteria" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch, "Keep objects matching criteria" => ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfNotMatch, "Reclassify on match" => ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch, "Reclassify on mismatch" => ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfNotMatch, _ => (s.match_handling).clone() };
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "overlapping_with"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.overlapping_with = v;
                }
                if param_name == "min_intersection_size"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_intersection_size = v;
                }
                if param_name == "size_unit" {
                    s.size_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "min_size"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_size = v;
                }
                if param_name == "max_size"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_size = v;
                }
                if param_name == "min_circularity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_circularity = v;
                }
                if param_name == "max_circularity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_circularity = v;
                }
                if param_name == "min_solidity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_solidity = v;
                }
                if param_name == "max_solidity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_solidity = v;
                }
                if param_name == "min_aspect_ratio"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_aspect_ratio = v;
                }
                if param_name == "max_aspect_ratio"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_aspect_ratio = v;
                }
                if param_name == "min_eccentricity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_eccentricity = v;
                }
                if param_name == "max_eccentricity"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_eccentricity = v;
                }
                if param_name == "min_feret"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_feret = v;
                }
                if param_name == "max_feret"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_feret = v;
                }
                if param_name == "allow_edge_touching" {
                    s.allow_edge_touching = value == "true";
                }
                if let Some(rest) = param_name.strip_prefix("intensity_filters.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.intensity_filters.get_mut(_idx)
                {
                    if nested_name == "channel"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        item.channel = ImageChannelIdx(v);
                    }
                    if nested_name == "metric" {
                        item.metric = match value {
                            "Average" => ObjectClassifyObjectsIntensityMetricSettings::Avg,
                            "Sum" => ObjectClassifyObjectsIntensityMetricSettings::Sum,
                            "Minimum" => ObjectClassifyObjectsIntensityMetricSettings::Min,
                            "Maximum" => ObjectClassifyObjectsIntensityMetricSettings::Max,
                            _ => (item.metric).clone(),
                        };
                    }
                    if nested_name == "comparison" {
                        item.comparison = match value {
                            "Brighter than" => {
                                ObjectClassifyObjectsIntensityComparisonSettings::Above
                            }
                            "Darker than" => {
                                ObjectClassifyObjectsIntensityComparisonSettings::Below
                            }
                            _ => (item.comparison).clone(),
                        };
                    }
                    if nested_name == "threshold"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        item.threshold = v;
                    }
                    if nested_name == "unit" {
                        item.unit = match value {
                            "bit" => PixelUnits::Bit,
                            "%" => PixelUnits::Percent,
                            _ => PixelUnits::Relative,
                        };
                    }
                }
            }
            Self::ColocalizeObjects(s) => {
                if param_name == "classes_to_coloc" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.classes_to_coloc.contains(&id) {
                            s.classes_to_coloc.retain(|c| *c != id);
                        } else {
                            s.classes_to_coloc.push(id);
                        }
                    } else {
                        s.classes_to_coloc = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "all_combinations" {
                    s.all_combinations = value == "true";
                }
                if param_name == "exclude_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.exclude_classes.contains(&id) {
                            s.exclude_classes.retain(|c| *c != id);
                        } else {
                            s.exclude_classes.push(id);
                        }
                    } else {
                        s.exclude_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "min_coloc_size"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_coloc_size = v;
                }
                if param_name == "size_unit" {
                    s.size_unit = match value {
                        "nm" => SizeUnitsRel::NanoMeter,
                        "µm" | "um" => SizeUnitsRel::MicroMeter,
                        "%" => SizeUnitsRel::Percent,
                        _ => SizeUnitsRel::Pixels,
                    };
                }
                if param_name == "multiplicity" {
                    s.multiplicity = match value {
                        "All partners" => ObjectColocObjectsColocMultiplicitySettings::ManyToMany,
                        "Only the best-overlapping partner" => {
                            ObjectColocObjectsColocMultiplicitySettings::OneToOne
                        }
                        "Several partners only for selected classes" => {
                            ObjectColocObjectsColocMultiplicitySettings::MultiFor(vec![])
                        }
                        _ => (s.multiplicity).clone(),
                    };
                }
                if let ObjectColocObjectsColocMultiplicitySettings::MultiFor(ref mut __inner) =
                    s.multiplicity
                    && param_name == "multiplicity.0"
                {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if __inner.contains(&id) {
                            __inner.retain(|c| *c != id);
                        } else {
                            __inner.push(id);
                        }
                    } else {
                        *__inner = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }

                if param_name == "class_for_overlapping_areas"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.class_for_overlapping_areas = v;
                }
                if param_name == "mark_objects_of"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.mark_objects_of = v;
                }
                if param_name == "mark_as"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.mark_as = v;
                }
            }
            Self::ColorDeconvolution(s) => {
                if param_name == "stains" {
                    s.stains = match value {
                        "H-DAB" => FiltersColorDeconvolutionStainVectorsSettings::HDab,
                        "H&E" => FiltersColorDeconvolutionStainVectorsSettings::HE,
                        "H-E-DAB" => FiltersColorDeconvolutionStainVectorsSettings::HEDab,
                        "Custom" => FiltersColorDeconvolutionStainVectorsSettings::Custom {
                            stain_1_red: 0.65f32,
                            stain_1_green: 0.704f32,
                            stain_1_blue: 0.286f32,
                            stain_2_red: 0.268f32,
                            stain_2_green: 0.57f32,
                            stain_2_blue: 0.776f32,
                            stain_3_red: 0.0f32,
                            stain_3_green: 0.0f32,
                            stain_3_blue: 0.0f32,
                        },
                        _ => (s.stains).clone(),
                    };
                }
                if let FiltersColorDeconvolutionStainVectorsSettings::Custom {
                    ref mut stain_1_red,
                    ref mut stain_1_green,
                    ref mut stain_1_blue,
                    ref mut stain_2_red,
                    ref mut stain_2_green,
                    ref mut stain_2_blue,
                    ref mut stain_3_red,
                    ref mut stain_3_green,
                    ref mut stain_3_blue,
                } = s.stains
                {
                    if param_name == "stains.stain_1_red"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_1_red = v;
                    }
                    if param_name == "stains.stain_1_green"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_1_green = v;
                    }
                    if param_name == "stains.stain_1_blue"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_1_blue = v;
                    }
                    if param_name == "stains.stain_2_red"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_2_red = v;
                    }
                    if param_name == "stains.stain_2_green"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_2_green = v;
                    }
                    if param_name == "stains.stain_2_blue"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_2_blue = v;
                    }
                    if param_name == "stains.stain_3_red"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_3_red = v;
                    }
                    if param_name == "stains.stain_3_green"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_3_green = v;
                    }
                    if param_name == "stains.stain_3_blue"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *stain_3_blue = v;
                    }
                }

                if param_name == "output" {
                    s.output = match value {
                        "Stain 1 (Hematoxylin)" => {
                            FiltersColorDeconvolutionStainOutputSettings::Stain1
                        }
                        "Stain 2 (DAB / Eosin)" => {
                            FiltersColorDeconvolutionStainOutputSettings::Stain2
                        }
                        "Stain 3 (DAB in H-E-DAB / residual)" => {
                            FiltersColorDeconvolutionStainOutputSettings::Stain3
                        }
                        _ => (s.output).clone(),
                    };
                }
                if param_name == "background"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.background = v;
                }
            }
            Self::ColorFilterCommand(s) => {
                if param_name == "range.min_h"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.min_h = v;
                }
                if param_name == "range.max_h"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.max_h = v;
                }
                if param_name == "range.min_s"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.min_s = v;
                }
                if param_name == "range.max_s"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.max_s = v;
                }
                if param_name == "range.min_v"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.min_v = v;
                }
                if param_name == "range.max_v"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.range.max_v = v;
                }
            }
            Self::ColorToGrayscale(s) => {
                if param_name == "method" {
                    s.method = match value {
                        "Brightness" => FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness,
                        "Red" => FiltersColorToGrayscaleGrayscaleMethodSettings::Red,
                        "Green" => FiltersColorToGrayscaleGrayscaleMethodSettings::Green,
                        "Blue" => FiltersColorToGrayscaleGrayscaleMethodSettings::Blue,
                        "Average" => FiltersColorToGrayscaleGrayscaleMethodSettings::Average,
                        "Maximum" => FiltersColorToGrayscaleGrayscaleMethodSettings::Maximum,
                        "Darkness" => FiltersColorToGrayscaleGrayscaleMethodSettings::Darkness,
                        _ => (s.method).clone(),
                    };
                }
            }
            Self::ConnectedComponents(s) => {
                if param_name == "min_size"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.min_size = v;
                }
            }
            Self::DifferenceOfGaussians(s) => {
                if param_name == "sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::DistanceTransform(s) => {
                if param_name == "threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold = v;
                }
                if param_name == "edges_are_background" {
                    s.edges_are_background = value == "true";
                }
            }
            Self::EdgeDetectionCanny(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
                if param_name == "threshold_min"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold_min = v;
                }
                if param_name == "threshold_max"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold_max = v;
                }
            }
            Self::EdgeDetectionSobel(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
            }
            Self::EnhanceContrast(s) => {
                if param_name == "saturated_pixels"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.saturated_pixels = v;
                }
                if param_name == "normalize" {
                    s.normalize = value == "true";
                }
                if param_name == "equalize_histogram" {
                    s.equalize_histogram = value == "true";
                }
            }
            Self::ExcludeImage(s) => {
                if param_name == "exclude_when" {
                    s.exclude_when = match value {
                        "Any Rule" => MeasureExcludeImageExcludeWhenSettings::AnyRule,
                        "All Rules" => MeasureExcludeImageExcludeWhenSettings::AllRules,
                        _ => (s.exclude_when).clone(),
                    };
                }
                if let Some(rest) = param_name.strip_prefix("rules.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.rules.get_mut(_idx)
                {
                    if nested_name == "measurement" {
                        item.measurement = value.to_string();
                    }
                    if nested_name == "comparison" {
                        item.comparison = match value {
                            "Below" => MeasureExcludeImageRuleComparisonSettings::Below,
                            "Above" => MeasureExcludeImageRuleComparisonSettings::Above,
                            _ => (item.comparison).clone(),
                        };
                    }
                    if nested_name == "value"
                        && let Ok(v) = value.parse::<f64>()
                    {
                        item.value = v;
                    }
                }
            }
            Self::ExtractObjects(s) => {
                if param_name == "max_objects_before_fail"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.max_objects_before_fail = v;
                }
                if let Some(rest) = param_name.strip_prefix("class_mapping.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.class_mapping.get_mut(_idx)
                {
                    if nested_name == "segmentation_class"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        item.segmentation_class = SegmentationClass(v);
                    }
                    if nested_name == "object_class"
                        && let Some(v) = ObjectClass::from_text(value)
                    {
                        item.object_class = v;
                    }
                }
            }
            Self::FillHoles(_) => {}
            Self::FillObjectHoles(_) => {}
            Self::FindMaxima(s) => {
                if param_name == "radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.radius = v;
                }
                if param_name == "radius_unit" {
                    s.radius_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "cutoff" {
                    s.cutoff = match value {
                        "Manual" => SegmentationFindMaximaMaximaCutoffSettings::Manual,
                        "Otsu" => SegmentationFindMaximaMaximaCutoffSettings::Otsu,
                        "Noise" => SegmentationFindMaximaMaximaCutoffSettings::Noise {
                            noise_factor: 3.0f32,
                        },
                        _ => (s.cutoff).clone(),
                    };
                }
                if let SegmentationFindMaximaMaximaCutoffSettings::Noise {
                    ref mut noise_factor,
                } = s.cutoff
                    && param_name == "cutoff.noise_factor"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *noise_factor = v;
                }

                if param_name == "min_quality"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_quality = v;
                }
                if param_name == "quality_unit" {
                    s.quality_unit = match value {
                        "bit" => PixelUnits::Bit,
                        "%" => PixelUnits::Percent,
                        _ => PixelUnits::Relative,
                    };
                }
                if param_name == "inside_segmentation" {
                    s.inside_segmentation = value == "true";
                }
                if param_name == "exclude_at_edges" {
                    s.exclude_at_edges = value == "true";
                }
                if param_name == "segmentation_class"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.segmentation_class = SegmentationClass(v);
                }
            }
            Self::GaussianBlur(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
                if param_name == "sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma = v;
                }
            }
            Self::GrowRegions(s) => {
                if param_name == "seeds"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.seeds = v;
                }
                if param_name == "growth_channel" {
                    s.growth_channel = match value {
                        "Pipeline Step" => ObjectGrowRegionsGrowChannelSettings::PipelineStep,
                        "Image Channel" => ObjectGrowRegionsGrowChannelSettings::ImageChannel(
                            ImageChannelIdx::default(),
                        ),
                        "Memory" => {
                            ObjectGrowRegionsGrowChannelSettings::Memory(MemoryId::default())
                        }
                        _ => (s.growth_channel).clone(),
                    };
                }
                if let ObjectGrowRegionsGrowChannelSettings::ImageChannel(ref mut __inner) =
                    s.growth_channel
                    && param_name == "growth_channel.0"
                    && let Ok(v) = value.parse::<u32>()
                {
                    *__inner = ImageChannelIdx(v);
                }
                if let ObjectGrowRegionsGrowChannelSettings::Memory(ref mut __inner) =
                    s.growth_channel
                    && param_name == "growth_channel.0"
                    && let Some(ImageAddress::Memory(v)) = ImageAddress::from_param_value(value)
                {
                    *__inner = v;
                }

                if param_name == "smoothing" {
                    s.smoothing = match value {
                        "None" => ObjectGrowRegionsSmoothingSettings::None,
                        "Gaussian" => ObjectGrowRegionsSmoothingSettings::Gaussian {
                            sigma: 1.0f32,
                            unit: SizeUnits::Pixels,
                        },
                        _ => (s.smoothing).clone(),
                    };
                }
                if let ObjectGrowRegionsSmoothingSettings::Gaussian {
                    ref mut sigma,
                    ref mut unit,
                } = s.smoothing
                {
                    if param_name == "smoothing.sigma"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *sigma = v;
                    }
                    if param_name == "smoothing.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }

                if param_name == "objects_are" {
                    s.objects_are = match value {
                        "Bright" => ObjectGrowRegionsPolaritySettings::Bright,
                        "Dark" => ObjectGrowRegionsPolaritySettings::Dark,
                        _ => (s.objects_are).clone(),
                    };
                }
                if param_name == "order" {
                    s.order = match value {
                        "Intensity" => ObjectGrowRegionsGrowthOrderSettings::Intensity,
                        "Similarity" => ObjectGrowRegionsGrowthOrderSettings::Similarity,
                        _ => (s.order).clone(),
                    };
                }
                if param_name == "stop" {
                    s.stop = match value {
                        "Relative" => {
                            ObjectGrowRegionsStopRuleSettings::Relative { fraction: 0.5f32 }
                        }
                        "Tolerance" => ObjectGrowRegionsStopRuleSettings::Tolerance {
                            tolerance: 10.0f32,
                            unit: PixelUnits::Bit,
                        },
                        "Threshold" => ObjectGrowRegionsStopRuleSettings::Threshold {
                            level: 0.0f32,
                            unit: PixelUnits::Bit,
                        },
                        "Noise" => ObjectGrowRegionsStopRuleSettings::Noise {
                            noise_factor: 3.0f32,
                        },
                        _ => (s.stop).clone(),
                    };
                }
                if let ObjectGrowRegionsStopRuleSettings::Relative { ref mut fraction } = s.stop
                    && param_name == "stop.fraction"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *fraction = v;
                }
                if let ObjectGrowRegionsStopRuleSettings::Tolerance {
                    ref mut tolerance,
                    ref mut unit,
                } = s.stop
                {
                    if param_name == "stop.tolerance"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *tolerance = v;
                    }
                    if param_name == "stop.unit" {
                        *unit = match value {
                            "bit" => PixelUnits::Bit,
                            "%" => PixelUnits::Percent,
                            _ => PixelUnits::Relative,
                        };
                    }
                }
                if let ObjectGrowRegionsStopRuleSettings::Threshold {
                    ref mut level,
                    ref mut unit,
                } = s.stop
                {
                    if param_name == "stop.level"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *level = v;
                    }
                    if param_name == "stop.unit" {
                        *unit = match value {
                            "bit" => PixelUnits::Bit,
                            "%" => PixelUnits::Percent,
                            _ => PixelUnits::Relative,
                        };
                    }
                }
                if let ObjectGrowRegionsStopRuleSettings::Noise {
                    ref mut noise_factor,
                } = s.stop
                    && param_name == "stop.noise_factor"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *noise_factor = v;
                }

                if param_name == "max_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_distance = v;
                }
                if param_name == "distance_unit" {
                    s.distance_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "when_regions_meet" {
                    s.when_regions_meet = match value {
                        "Separate" => ObjectGrowRegionsMeetingSettings::Separate,
                        "Overlap" => ObjectGrowRegionsMeetingSettings::Overlap,
                        "Merge" => ObjectGrowRegionsMeetingSettings::Merge { max_valley: 0.2f32 },
                        _ => (s.when_regions_meet).clone(),
                    };
                }
                if let ObjectGrowRegionsMeetingSettings::Merge { ref mut max_valley } =
                    s.when_regions_meet
                    && param_name == "when_regions_meet.max_valley"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *max_valley = v;
                }

                if param_name == "mask"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.mask = v;
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "exclude_at_edges" {
                    s.exclude_at_edges = value == "true";
                }
            }
            Self::Hessian(s) => {
                if param_name == "mode" {
                    s.mode = match value {
                        "Determinant" => FiltersHessianHessianModeSettings::Determinant,
                        "Eigenvalues X" => FiltersHessianHessianModeSettings::EigenvaluesX,
                        "Eigenvalues Y" => FiltersHessianHessianModeSettings::EigenvaluesY,
                        _ => (s.mode).clone(),
                    };
                }
            }
            Self::IlluminationCorrection(s) => {
                if param_name == "method" {
                    s.method = match value {
                        "Regular" => FiltersIlluminationCorrectionCorrectionMethodSettings::Regular,
                        "Background" => {
                            FiltersIlluminationCorrectionCorrectionMethodSettings::Background
                        }
                        _ => (s.method).clone(),
                    };
                }
                if param_name == "block_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.block_size = v;
                }
                if param_name == "smoothing" {
                    s.smoothing = match value {
                        "None" => FiltersIlluminationCorrectionSmoothingMethodSettings::None,
                        "Gaussian" => {
                            FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian {
                                sigma: 2.0f32,
                            }
                        }
                        "Median" => FiltersIlluminationCorrectionSmoothingMethodSettings::Median {
                            radius: 2usize,
                        },
                        "Fit Polynomial" => {
                            FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial
                        }
                        _ => (s.smoothing).clone(),
                    };
                }
                if let FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian {
                    ref mut sigma,
                } = s.smoothing
                    && param_name == "smoothing.sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *sigma = v;
                }
                if let FiltersIlluminationCorrectionSmoothingMethodSettings::Median {
                    ref mut radius,
                } = s.smoothing
                    && param_name == "smoothing.radius"
                    && let Ok(v) = value.parse::<usize>()
                {
                    *radius = v;
                }

                if param_name == "apply_method" {
                    s.apply_method = match value {
                        "Divide" => FiltersIlluminationCorrectionApplyMethodSettings::Divide,
                        "Subtract" => FiltersIlluminationCorrectionApplyMethodSettings::Subtract,
                        _ => (s.apply_method).clone(),
                    };
                }
                if param_name == "rescale" {
                    s.rescale = value == "true";
                }
            }
            Self::ImageCache(s) => {
                if param_name == "mode" {
                    s.mode = match value {
                        "Store" => MathImageCacheImageCacheModeSettings::Store,
                        "Load" => MathImageCacheImageCacheModeSettings::Load,
                        _ => (s.mode).clone(),
                    };
                }
                if param_name == "address"
                    && let Some(v) = ImageAddress::from_param_value(value)
                {
                    s.address = v;
                }
            }
            Self::ImageMath(s) => {
                if param_name == "operand" {
                    s.operand = match value {
                        "None" => MathImageMathOperandSettings::None,
                        "Invert" => MathImageMathOperandSettings::Invert,
                        "Add" => MathImageMathOperandSettings::Add,
                        "Subtract" => MathImageMathOperandSettings::Subtract,
                        "Multiply" => MathImageMathOperandSettings::Multiply,
                        "Divide" => MathImageMathOperandSettings::Divide,
                        "And" => MathImageMathOperandSettings::And,
                        "Or" => MathImageMathOperandSettings::Or,
                        "Xor" => MathImageMathOperandSettings::Xor,
                        "Min" => MathImageMathOperandSettings::Min,
                        "Max" => MathImageMathOperandSettings::Max,
                        "Average" => MathImageMathOperandSettings::Average,
                        "Difference Type" => MathImageMathOperandSettings::DifferenceType,
                        _ => (s.operand).clone(),
                    };
                }
                if param_name == "second_image_address"
                    && let Some(v) = ImageAddress::from_param_value(value)
                {
                    s.second_image_address = v;
                }
                if param_name == "swap_operands" {
                    s.swap_operands = value == "true";
                }
            }
            Self::IntensityTransformation(s) => {
                if param_name == "mode" {
                    s.mode = match value {
                        "Automatic" => {
                            FiltersIntensityTransformIntensityTransformModeSettings::Automatic
                        }
                        "Manual" => FiltersIntensityTransformIntensityTransformModeSettings::Manual,
                        _ => (s.mode).clone(),
                    };
                }
                if param_name == "contrast"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.contrast = v;
                }
                if param_name == "brightness"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.brightness = v;
                }
            }
            Self::Laplacian(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
            }
            Self::LaplacianOfGaussian(s) => {
                if param_name == "sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::LoadAnnotatedObjects(s) => {
                if param_name == "input_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.input_classes.contains(&id) {
                            s.input_classes.retain(|c| *c != id);
                        } else {
                            s.input_classes.push(id);
                        }
                    } else {
                        s.input_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "keep_annotated_classes" {
                    s.keep_annotated_classes = value == "true";
                }
                if param_name == "use_on" {
                    s.use_on = match value {
                        "Its own plane" => {
                            ObjectLoadAnnotatedObjectsAnnotationUseSettings::OwnPlane
                        }
                        "Every plane" => {
                            ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlane
                        }
                        "Every plane and time point" => {
                            ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlaneAndTimePoint
                        }
                        _ => (s.use_on).clone(),
                    };
                }
            }
            Self::LoadChannel(s) => {
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
                if param_name == "projection" {
                    s.projection = match value {
                        "Auto" => MathLoadChannelChannelZProjectionSettings::Auto,
                        "None" => MathLoadChannelChannelZProjectionSettings::None,
                        "Max Intensity" => MathLoadChannelChannelZProjectionSettings::MaxIntensity,
                        "Min Intensity" => MathLoadChannelChannelZProjectionSettings::MinIntensity,
                        "Avg Intensity" => MathLoadChannelChannelZProjectionSettings::AvgIntensity,
                        "Sum Intensity" => MathLoadChannelChannelZProjectionSettings::SumIntensity,
                        "Take The Middle" => {
                            MathLoadChannelChannelZProjectionSettings::TakeTheMiddle
                        }
                        _ => (s.projection).clone(),
                    };
                }
                if param_name == "z_index"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.z_index = v;
                }
            }
            Self::MeasureFilamentTree(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "segments"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.segments = v;
                }
                if param_name == "somata"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.somata = v;
                }
            }
            Self::MeasureImageAreaOccupied(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "object_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.object_class = v;
                }
            }
            Self::MeasureImageColocalization(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "channel_a"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel_a = ImageChannelIdx(v);
                }
                if param_name == "channel_b"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel_b = ImageChannelIdx(v);
                }
                if param_name == "threshold_percent"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold_percent = v;
                }
                if param_name == "costes" {
                    s.costes = match value {
                        "Off" => MeasureColocalizationCostesMethodSettings::Off,
                        "Faster" => MeasureColocalizationCostesMethodSettings::Faster,
                        "Fast" => MeasureColocalizationCostesMethodSettings::Fast,
                        "Accurate" => MeasureColocalizationCostesMethodSettings::Accurate,
                        _ => (s.costes).clone(),
                    };
                }
            }
            Self::MeasureImageIntensity(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
            }
            Self::MeasureImageQuality(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
            }
            Self::MeasureImageTexture(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
                if param_name == "scale"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.scale = v;
                }
                if param_name == "gray_levels"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.gray_levels = v;
                }
                if param_name == "directions" {
                    s.directions = match value {
                        "Mean of the directions" => MeasureTextureTextureDirectionsSettings::Mean,
                        "Each direction" => MeasureTextureTextureDirectionsSettings::Each,
                        _ => (s.directions).clone(),
                    };
                }
            }
            Self::MeasureObjectColocalization(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "channel_a"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel_a = ImageChannelIdx(v);
                }
                if param_name == "channel_b"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel_b = ImageChannelIdx(v);
                }
                if param_name == "threshold_percent"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold_percent = v;
                }
                if param_name == "costes" {
                    s.costes = match value {
                        "Off" => MeasureColocalizationCostesMethodSettings::Off,
                        "Faster" => MeasureColocalizationCostesMethodSettings::Faster,
                        "Fast" => MeasureColocalizationCostesMethodSettings::Fast,
                        "Accurate" => MeasureColocalizationCostesMethodSettings::Accurate,
                        _ => (s.costes).clone(),
                    };
                }
            }
            Self::MeasureObjectDistanceToParent(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "children"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.children = v;
                }
                if param_name == "parent_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.parent_class = v;
                }
            }
            Self::MeasureObjectNeighbors(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "neighbors"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.neighbors = v;
                }
                if param_name == "method" {
                    s.method = match value {
                        "Expand until adjacent" => {
                            MeasureObjectNeighborsNeighborMethodSettings::ExpandUntilAdjacent
                        }
                        "Adjacent" => MeasureObjectNeighborsNeighborMethodSettings::Adjacent,
                        "Within a distance" => {
                            MeasureObjectNeighborsNeighborMethodSettings::WithinDistance
                        }
                        _ => (s.method).clone(),
                    };
                }
                if param_name == "distance"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.distance = v;
                }
            }
            Self::MeasureObjectShape(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
            }
            Self::MeasureObjectSholl(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "centre_from"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.centre_from = v;
                }
                if param_name == "ring_step"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.ring_step = v;
                }
                if param_name == "first_radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.first_radius = v;
                }
                if param_name == "last_radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.last_radius = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::MeasureObjectSkeleton(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "diameter_from"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.diameter_from = v;
                }
            }
            Self::MeasureObjectTexture(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
                if param_name == "scale"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.scale = v;
                }
                if param_name == "gray_levels"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.gray_levels = v;
                }
                if param_name == "directions" {
                    s.directions = match value {
                        "Mean of the directions" => MeasureTextureTextureDirectionsSettings::Mean,
                        "Each direction" => MeasureTextureTextureDirectionsSettings::Each,
                        _ => (s.directions).clone(),
                    };
                }
            }
            Self::MeasureTrackMotion(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "objects"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.objects = v;
                }
                if param_name == "min_step"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_step = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "average_over"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.average_over = v;
                }
                if param_name == "drift_reference"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.drift_reference = v;
                }
            }
            Self::MedianSubtract(s) => {
                if param_name == "radius"
                    && let Ok(v) = value.parse::<f64>()
                {
                    s.radius = v;
                }
            }
            Self::MorphologicalCommand(s) => {
                if param_name == "op" {
                    s.op = match value {
                        "Dilate" => MorphologyMorphologicalTransformationMorphOpsSettings::Dilate,
                        "Erode" => MorphologyMorphologicalTransformationMorphOpsSettings::Erode,
                        "Open" => MorphologyMorphologicalTransformationMorphOpsSettings::Open,
                        "Close" => MorphologyMorphologicalTransformationMorphOpsSettings::Close,
                        "Gradient" => {
                            MorphologyMorphologicalTransformationMorphOpsSettings::Gradient
                        }
                        "White Top Hat" => {
                            MorphologyMorphologicalTransformationMorphOpsSettings::WhiteTopHat
                        }
                        "Black Top Hat" => {
                            MorphologyMorphologicalTransformationMorphOpsSettings::BlackTopHat
                        }
                        _ => (s.op).clone(),
                    };
                }
                if param_name == "kernel_shape" {
                    s.kernel_shape = match value { "Disk" => MorphologyMorphologicalTransformationKernelShapesSettings::Disk, "Ellipse" => MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse, "Square" => MorphologyMorphologicalTransformationKernelShapesSettings::Square, "Rectangle" => MorphologyMorphologicalTransformationKernelShapesSettings::Rectangle, "Diamond" => MorphologyMorphologicalTransformationKernelShapesSettings::Diamond, "Octagon" => MorphologyMorphologicalTransformationKernelShapesSettings::Octagon, "Star" => MorphologyMorphologicalTransformationKernelShapesSettings::Star, "Cross" => MorphologyMorphologicalTransformationKernelShapesSettings::Cross, "Line Horizontal" => MorphologyMorphologicalTransformationKernelShapesSettings::LineHorizontal, "Line Vertical" => MorphologyMorphologicalTransformationKernelShapesSettings::LineVertical, "Line Diagonal 45" => MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal45, "Line Diagonal 135" => MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135, _ => (s.kernel_shape).clone() };
                }
                if param_name == "size" {
                    s.size = match value {
                        "Radius" => {
                            MorphologyMorphologicalTransformationKernelSizingSettings::Radius {
                                radius: 1usize,
                            }
                        }
                        "Kernel Size" => {
                            MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
                                width: 3usize,
                                height: 3usize,
                            }
                        }
                        _ => (s.size).clone(),
                    };
                }
                if let MorphologyMorphologicalTransformationKernelSizingSettings::Radius {
                    ref mut radius,
                } = s.size
                    && param_name == "size.radius"
                    && let Ok(v) = value.parse::<usize>()
                {
                    *radius = v;
                }
                if let MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
                    ref mut width,
                    ref mut height,
                } = s.size
                {
                    if param_name == "size.width"
                        && let Ok(v) = value.parse::<usize>()
                    {
                        *width = v;
                    }
                    if param_name == "size.height"
                        && let Ok(v) = value.parse::<usize>()
                    {
                        *height = v;
                    }
                }
            }
            Self::ObjectMath(s) => {
                if param_name == "operation" {
                    s.operation = match value {
                        "And" => ObjectObjectMathObjectSetOperationSettings::And,
                        "Or" => ObjectObjectMathObjectSetOperationSettings::Or,
                        "Xor" => ObjectObjectMathObjectSetOperationSettings::Xor,
                        "Subtract" => ObjectObjectMathObjectSetOperationSettings::Subtract,
                        _ => (s.operation).clone(),
                    };
                }
                if param_name == "input_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.input_class = v;
                }
                if param_name == "other_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.other_class = v;
                }
                if param_name == "other_filter_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.other_filter_classes.contains(&id) {
                            s.other_filter_classes.retain(|c| *c != id);
                        } else {
                            s.other_filter_classes.push(id);
                        }
                    } else {
                        s.other_filter_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "size_unit" {
                    s.size_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "min_overlap_size"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_overlap_size = v;
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "keep_unmatched" {
                    s.keep_unmatched = value == "true";
                }
            }
            Self::PixelClassifier(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if let Some(rest) = param_name.strip_prefix("segmentation_mapping.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.segmentation_mapping.get_mut(_idx)
                {
                    if nested_name == "model_class"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        item.model_class = SegmentationClass(v);
                    }
                    if nested_name == "segmentation_class"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        item.segmentation_class = SegmentationClass(v);
                    }
                }
                if param_name == "min_certainty"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_certainty = v;
                }
            }
            Self::Propagation(s) => {
                if param_name == "seeds"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.seeds = v;
                }
                if param_name == "growth_channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.growth_channel = ImageChannelIdx(v);
                }
                if param_name == "mask"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.mask = v;
                }
                if param_name == "regularization"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.regularization = v;
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "exclude_at_edges" {
                    s.exclude_at_edges = value == "true";
                }
            }
            Self::RankFilter(s) => {
                if param_name == "radius"
                    && let Ok(v) = value.parse::<f64>()
                {
                    s.radius = v;
                }
                if param_name == "filter_type" {
                    s.filter_type = match value {
                        "Median" => FiltersRankFilterRankFilterTypeSettings::Median,
                        "Min" => FiltersRankFilterRankFilterTypeSettings::Min,
                        "Max" => FiltersRankFilterRankFilterTypeSettings::Max,
                        "Mean" => FiltersRankFilterRankFilterTypeSettings::Mean,
                        "Outliers" => {
                            FiltersRankFilterRankFilterTypeSettings::Outliers(f32::default())
                        }
                        _ => (s.filter_type).clone(),
                    };
                }
                if let FiltersRankFilterRankFilterTypeSettings::Outliers(ref mut __inner) =
                    s.filter_type
                    && param_name == "filter_type.0"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *__inner = v;
                }
            }
            Self::RelateObjects(s) => {
                if param_name == "child_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.child_classes.contains(&id) {
                            s.child_classes.retain(|c| *c != id);
                        } else {
                            s.child_classes.push(id);
                        }
                    } else {
                        s.child_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "parent_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.parent_classes.contains(&id) {
                            s.parent_classes.retain(|c| *c != id);
                        } else {
                            s.parent_classes.push(id);
                        }
                    } else {
                        s.parent_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "rule" {
                    s.rule = match value {
                        "Its centre is in the parent" => {
                            ObjectRelateObjectsRelateRuleSettings::CentreInside
                        }
                        "It overlaps the parent most" => {
                            ObjectRelateObjectsRelateRuleSettings::LargestOverlap
                        }
                        _ => (s.rule).clone(),
                    };
                }
                if param_name == "remove_without_parent" {
                    s.remove_without_parent = value == "true";
                }
            }
            Self::RollingBall(s) => {
                if param_name == "radius"
                    && let Ok(v) = value.parse::<f64>()
                {
                    s.radius = v;
                }
                if param_name == "ball_type" {
                    s.ball_type = match value {
                        "Ball" => FiltersRollingBallBallTypeSettings::Ball,
                        "Paraboloid" => FiltersRollingBallBallTypeSettings::Paraboloid,
                        _ => (s.ball_type).clone(),
                    };
                }
                if param_name == "pre_smooth" {
                    s.pre_smooth = value == "true";
                }
            }
            Self::SaveImage(s) => {
                if param_name == "name" {
                    s.name = value.to_string();
                }
                if param_name == "source" {
                    s.source = match value {
                        "Image" => MathSaveImageImageSourceSettings::Image,
                        "Instance Map" => MathSaveImageImageSourceSettings::InstanceMap,
                        "Segmentation Mask" => MathSaveImageImageSourceSettings::SegmentationMask,
                        _ => (s.source).clone(),
                    };
                }
            }
            Self::Script(s) => {
                if param_name == "source" {
                    s.source = value.to_string();
                }
            }
            Self::SkeletonizeObjects(s) => {
                if param_name == "input_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.input_class = v;
                }
                if param_name == "skeleton_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.skeleton_class = v;
                }
                if param_name == "branch_point_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.branch_point_class = v;
                }
                if param_name == "end_point_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.end_point_class = v;
                }
                if param_name == "min_branch_length"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_branch_length = v;
                }
                if param_name == "length_unit" {
                    s.length_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::Spotnet(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if param_name == "segmentation_class"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.segmentation_class = SegmentationClass(v);
                }
                if param_name == "threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.threshold = v;
                }
                if param_name == "reference" {
                    s.reference = match value {
                        "None" => AiSegmentationSpotnetSpotReferenceSettings::None,
                        "Channel" => AiSegmentationSpotnetSpotReferenceSettings::Channel {
                            channel: ImageChannelIdx::default(),
                        },
                        _ => (s.reference).clone(),
                    };
                }
                if let AiSegmentationSpotnetSpotReferenceSettings::Channel { ref mut channel } =
                    s.reference
                    && param_name == "reference.channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    *channel = ImageChannelIdx(v);
                }

                if param_name == "piece_size" {
                    s.piece_size = match value {
                        "Auto" => AiSegmentationPieceSizePieceSizeSettings::Auto,
                        "Fixed" => {
                            AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 1024i32 }
                        }
                        _ => (s.piece_size).clone(),
                    };
                }
                if let AiSegmentationPieceSizePieceSizeSettings::Fixed { ref mut side } =
                    s.piece_size
                    && param_name == "piece_size.side"
                    && let Ok(v) = value.parse::<i32>()
                {
                    *side = v;
                }

                if param_name == "normalization" {
                    s.normalization = match value {
                        "Model Default" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
                        }
                        "Percentile" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                                low: 1.0f32,
                                high: 99.8f32,
                            }
                        }
                        "Off" => AiSegmentationInputNormalizationInputNormalizationSettings::Off,
                        _ => (s.normalization).clone(),
                    };
                }
                if let AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                    ref mut low,
                    ref mut high,
                } = s.normalization
                {
                    if param_name == "normalization.low"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *low = v;
                    }
                    if param_name == "normalization.high"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *high = v;
                    }
                }
            }
            Self::Stardist(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if param_name == "segmentation_class"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.segmentation_class = SegmentationClass(v);
                }
                if param_name == "probability_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.probability_threshold = v;
                }
                if param_name == "nms_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.nms_threshold = v;
                }
                if param_name == "piece_size" {
                    s.piece_size = match value {
                        "Auto" => AiSegmentationPieceSizePieceSizeSettings::Auto,
                        "Fixed" => {
                            AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 1024i32 }
                        }
                        _ => (s.piece_size).clone(),
                    };
                }
                if let AiSegmentationPieceSizePieceSizeSettings::Fixed { ref mut side } =
                    s.piece_size
                    && param_name == "piece_size.side"
                    && let Ok(v) = value.parse::<i32>()
                {
                    *side = v;
                }

                if param_name == "normalization" {
                    s.normalization = match value {
                        "Model Default" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
                        }
                        "Percentile" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                                low: 1.0f32,
                                high: 99.8f32,
                            }
                        }
                        "Off" => AiSegmentationInputNormalizationInputNormalizationSettings::Off,
                        _ => (s.normalization).clone(),
                    };
                }
                if let AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                    ref mut low,
                    ref mut high,
                } = s.normalization
                {
                    if param_name == "normalization.low"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *low = v;
                    }
                    if param_name == "normalization.high"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *high = v;
                    }
                }
            }
            Self::StructureTensor(s) => {
                if param_name == "mode" {
                    s.mode = match value {
                        "Eigenvalues X" => FiltersStructureTensorTensorModeSettings::EigenvaluesX,
                        "Eigenvalues Y" => FiltersStructureTensorTensorModeSettings::EigenvaluesY,
                        "Coherence" => FiltersStructureTensorTensorModeSettings::Coherence,
                        _ => (s.mode).clone(),
                    };
                }
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
                if param_name == "sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma = v;
                }
            }
            Self::SubtractReferenceChannel(s) => {
                if param_name == "target" {
                    s.target = match value {
                        "Current Image" => {
                            MathSubtractReferenceChannelTargetSourceSettings::CurrentImage
                        }
                        "Channel" => MathSubtractReferenceChannelTargetSourceSettings::Channel {
                            channel: ImageChannelIdx::default(),
                        },
                        _ => (s.target).clone(),
                    };
                }
                if let MathSubtractReferenceChannelTargetSourceSettings::Channel { ref mut channel } =
                    s.target
                    && param_name == "target.channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    *channel = ImageChannelIdx(v);
                }

                if param_name == "reference_channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.reference_channel = ImageChannelIdx(v);
                }
                if param_name == "output" {
                    s.output = match value {
                        "Residual" => MathSubtractReferenceChannelOutputImageSettings::Residual,
                        "Scaled Reference" => {
                            MathSubtractReferenceChannelOutputImageSettings::ScaledReference
                        }
                        "Significance" => {
                            MathSubtractReferenceChannelOutputImageSettings::Significance
                        }
                        _ => (s.output).clone(),
                    };
                }
                if param_name == "alignment" {
                    s.alignment = match value {
                        "Auto" => MathSubtractReferenceChannelAlignmentSettings::Auto {
                            max_shift: 5.0f32,
                            min_quality: 0.3f32,
                            fallback_dx: 0.0f32,
                            fallback_dy: 0.0f32,
                        },
                        "Fixed" => MathSubtractReferenceChannelAlignmentSettings::Fixed {
                            dx: 0.0f32,
                            dy: 0.0f32,
                        },
                        "None" => MathSubtractReferenceChannelAlignmentSettings::None,
                        _ => (s.alignment).clone(),
                    };
                }
                if let MathSubtractReferenceChannelAlignmentSettings::Auto {
                    ref mut max_shift,
                    ref mut min_quality,
                    ref mut fallback_dx,
                    ref mut fallback_dy,
                } = s.alignment
                {
                    if param_name == "alignment.max_shift"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *max_shift = v;
                    }
                    if param_name == "alignment.min_quality"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *min_quality = v;
                    }
                    if param_name == "alignment.fallback_dx"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *fallback_dx = v;
                    }
                    if param_name == "alignment.fallback_dy"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *fallback_dy = v;
                    }
                }
                if let MathSubtractReferenceChannelAlignmentSettings::Fixed {
                    ref mut dx,
                    ref mut dy,
                } = s.alignment
                {
                    if param_name == "alignment.dx"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *dx = v;
                    }
                    if param_name == "alignment.dy"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *dy = v;
                    }
                }

                if param_name == "interpolation" {
                    s.interpolation = match value {
                        "Cubic" => MathSubtractReferenceChannelShiftInterpolationSettings::Cubic,
                        "Linear" => MathSubtractReferenceChannelShiftInterpolationSettings::Linear,
                        _ => (s.interpolation).clone(),
                    };
                }
                if param_name == "background" {
                    s.background = match value {
                        "Median" => MathSubtractReferenceChannelBackgroundSettings::Median {
                            radius: 30.0f32,
                        },
                        "Rolling Ball" => {
                            MathSubtractReferenceChannelBackgroundSettings::RollingBall {
                                radius: 30.0f32,
                            }
                        }
                        "None" => MathSubtractReferenceChannelBackgroundSettings::None,
                        _ => (s.background).clone(),
                    };
                }
                if let MathSubtractReferenceChannelBackgroundSettings::Median { ref mut radius } =
                    s.background
                    && param_name == "background.radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *radius = v;
                }
                if let MathSubtractReferenceChannelBackgroundSettings::RollingBall {
                    ref mut radius,
                } = s.background
                    && param_name == "background.radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *radius = v;
                }

                if param_name == "smoothing_sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.smoothing_sigma = v;
                }
                if param_name == "sharpness" {
                    s.sharpness = match value {
                        "Manual" => MathSubtractReferenceChannelSharpnessSettings::Manual,
                        "Auto" => MathSubtractReferenceChannelSharpnessSettings::Auto {
                            max_sigma: 3.0f32,
                        },
                        _ => (s.sharpness).clone(),
                    };
                }
                if let MathSubtractReferenceChannelSharpnessSettings::Auto { ref mut max_sigma } =
                    s.sharpness
                    && param_name == "sharpness.max_sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *max_sigma = v;
                }

                if param_name == "target_extra_sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.target_extra_sigma = v;
                }
                if param_name == "reference_extra_sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.reference_extra_sigma = v;
                }
                if param_name == "camera_offset" {
                    s.camera_offset = match value {
                        "None" => MathSubtractReferenceChannelCameraOffsetSettings::None,
                        "Manual" => MathSubtractReferenceChannelCameraOffsetSettings::Manual {
                            target: 100.0f32,
                            reference: 100.0f32,
                        },
                        _ => (s.camera_offset).clone(),
                    };
                }
                if let MathSubtractReferenceChannelCameraOffsetSettings::Manual {
                    ref mut target,
                    ref mut reference,
                } = s.camera_offset
                {
                    if param_name == "camera_offset.target"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *target = v;
                    }
                    if param_name == "camera_offset.reference"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *reference = v;
                    }
                }

                if param_name == "saturation" {
                    s.saturation = match value {
                        "Auto" => MathSubtractReferenceChannelSaturationSettings::Auto,
                        "Manual" => MathSubtractReferenceChannelSaturationSettings::Manual {
                            level: 65535.0f32,
                        },
                        "Off" => MathSubtractReferenceChannelSaturationSettings::Off,
                        _ => (s.saturation).clone(),
                    };
                }
                if let MathSubtractReferenceChannelSaturationSettings::Manual { ref mut level } =
                    s.saturation
                    && param_name == "saturation.level"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *level = v;
                }

                if param_name == "factor" {
                    s.factor = match value {
                        "Robust Fit" => MathSubtractReferenceChannelFactorSettings::RobustFit {
                            noise_factor: 4.0f32,
                            min_percentile: 50.0f32,
                            outlier_k: 3.0f32,
                            fit_offset: true,
                            max_uncertainty: 0.25f32,
                            fallback: 0.0f32,
                            min_value: 0.0f32,
                            max_value: 100.0f32,
                        },
                        "Fixed" => {
                            MathSubtractReferenceChannelFactorSettings::Fixed { factor: 1.0f32 }
                        }
                        "Exposure Ratio" => {
                            MathSubtractReferenceChannelFactorSettings::ExposureRatio {
                                calibration: 1.0f32,
                                exposure_target_ms: 100.0f32,
                                exposure_reference_ms: 100.0f32,
                            }
                        }
                        _ => (s.factor).clone(),
                    };
                }
                if let MathSubtractReferenceChannelFactorSettings::RobustFit {
                    ref mut noise_factor,
                    ref mut min_percentile,
                    ref mut outlier_k,
                    ref mut fit_offset,
                    ref mut max_uncertainty,
                    ref mut fallback,
                    ref mut min_value,
                    ref mut max_value,
                } = s.factor
                {
                    if param_name == "factor.noise_factor"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *noise_factor = v;
                    }
                    if param_name == "factor.min_percentile"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *min_percentile = v;
                    }
                    if param_name == "factor.outlier_k"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *outlier_k = v;
                    }
                    if param_name == "factor.fit_offset" {
                        *fit_offset = value == "true";
                    }
                    if param_name == "factor.max_uncertainty"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *max_uncertainty = v;
                    }
                    if param_name == "factor.fallback"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *fallback = v;
                    }
                    if param_name == "factor.min_value"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *min_value = v;
                    }
                    if param_name == "factor.max_value"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *max_value = v;
                    }
                }
                if let MathSubtractReferenceChannelFactorSettings::Fixed { ref mut factor } =
                    s.factor
                    && param_name == "factor.factor"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *factor = v;
                }
                if let MathSubtractReferenceChannelFactorSettings::ExposureRatio {
                    ref mut calibration,
                    ref mut exposure_target_ms,
                    ref mut exposure_reference_ms,
                } = s.factor
                {
                    if param_name == "factor.calibration"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *calibration = v;
                    }
                    if param_name == "factor.exposure_target_ms"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *exposure_target_ms = v;
                    }
                    if param_name == "factor.exposure_reference_ms"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *exposure_reference_ms = v;
                    }
                }

                if param_name == "factor_scale"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.factor_scale = v;
                }
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if param_name == "estimation_scope" {
                    s.estimation_scope = match value {
                        "Image" => MathSubtractReferenceChannelEstimationScopeSettings::Image,
                        "Tile" => MathSubtractReferenceChannelEstimationScopeSettings::Tile,
                        _ => (s.estimation_scope).clone(),
                    };
                }
                if param_name == "edge_tolerance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.edge_tolerance = v;
                }
                if param_name == "only_brighter_reference" {
                    s.only_brighter_reference = value == "true";
                }
                if param_name == "clip_negative" {
                    s.clip_negative = value == "true";
                }
            }
            Self::Threshold(s) => {
                if param_name == "id" {
                    s.id = value.to_string();
                }
                if let Some(rest) = param_name.strip_prefix("thresholds.")
                    && let Some((_i, nested_name)) = rest.split_once('.')
                    && let Ok(_idx) = _i.parse::<usize>()
                    && let Some(item) = s.thresholds.get_mut(_idx)
                {
                    if nested_name == "method" {
                        item.method = match value {
                            "None" => SegmentationThresholdThresholdMethodSettings::None,
                            "Manual" => SegmentationThresholdThresholdMethodSettings::Manual,
                            "Li" => SegmentationThresholdThresholdMethodSettings::Li,
                            "Min Error" => SegmentationThresholdThresholdMethodSettings::MinError,
                            "Min Error ImageJ" => {
                                SegmentationThresholdThresholdMethodSettings::MinErrorImageJ
                            }
                            "Triangle" => SegmentationThresholdThresholdMethodSettings::Triangle,
                            "Moments" => SegmentationThresholdThresholdMethodSettings::Moments,
                            "Huang" => SegmentationThresholdThresholdMethodSettings::Huang,
                            "Intermodes" => {
                                SegmentationThresholdThresholdMethodSettings::Intermodes
                            }
                            "Iso Data" => SegmentationThresholdThresholdMethodSettings::IsoData,
                            "Max Entropy" => {
                                SegmentationThresholdThresholdMethodSettings::MaxEntropy
                            }
                            "Mean" => SegmentationThresholdThresholdMethodSettings::Mean,
                            "Minimum" => SegmentationThresholdThresholdMethodSettings::Minimum,
                            "Otsu" => SegmentationThresholdThresholdMethodSettings::Otsu {
                                classes: SegmentationThresholdOtsuClassesSettings::Two,
                            },
                            "Percentile" => {
                                SegmentationThresholdThresholdMethodSettings::Percentile
                            }
                            "Renyi Entropy" => {
                                SegmentationThresholdThresholdMethodSettings::RenyiEntropy
                            }
                            "Shanbhag" => SegmentationThresholdThresholdMethodSettings::Shanbhag,
                            "Yen" => SegmentationThresholdThresholdMethodSettings::Yen,
                            "Robust Background" => {
                                SegmentationThresholdThresholdMethodSettings::RobustBackground {
                                    lower_outlier_fraction: 0.05f32,
                                    upper_outlier_fraction: 0.05f32,
                                    averaging_method: SegmentationThresholdAveragingSettings::Mean,
                                    deviations_above_average: 2.0f32,
                                }
                            }
                            _ => (item.method).clone(),
                        };
                    }
                    if let SegmentationThresholdThresholdMethodSettings::Otsu { ref mut classes } =
                        item.method
                    {
                        if nested_name == "method.classes" {
                            *classes = match value {
                                "Two" => SegmentationThresholdOtsuClassesSettings::Two,
                                "Three" => SegmentationThresholdOtsuClassesSettings::Three {
                                    middle_class:
                                        SegmentationThresholdOtsuMiddleClassSettings::Background,
                                },
                                _ => (*classes).clone(),
                            };
                        }
                        if let SegmentationThresholdOtsuClassesSettings::Three {
                            ref mut middle_class,
                        } = *classes
                            && nested_name == "method.classes.middle_class"
                        {
                            *middle_class = match value {
                                "Foreground" => {
                                    SegmentationThresholdOtsuMiddleClassSettings::Foreground
                                }
                                "Background" => {
                                    SegmentationThresholdOtsuMiddleClassSettings::Background
                                }
                                _ => (*middle_class).clone(),
                            };
                        }
                    }
                    if let SegmentationThresholdThresholdMethodSettings::RobustBackground {
                        ref mut lower_outlier_fraction,
                        ref mut upper_outlier_fraction,
                        ref mut averaging_method,
                        ref mut deviations_above_average,
                    } = item.method
                    {
                        if nested_name == "method.lower_outlier_fraction"
                            && let Ok(v) = value.parse::<f32>()
                        {
                            *lower_outlier_fraction = v;
                        }
                        if nested_name == "method.upper_outlier_fraction"
                            && let Ok(v) = value.parse::<f32>()
                        {
                            *upper_outlier_fraction = v;
                        }
                        if nested_name == "method.averaging_method" {
                            *averaging_method = match value {
                                "Mean" => SegmentationThresholdAveragingSettings::Mean,
                                "Median" => SegmentationThresholdAveragingSettings::Median,
                                _ => (*averaging_method).clone(),
                            };
                        }
                        if nested_name == "method.deviations_above_average"
                            && let Ok(v) = value.parse::<f32>()
                        {
                            *deviations_above_average = v;
                        }
                    }

                    if nested_name == "min_threshold"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        item.min_threshold = v;
                    }
                    if nested_name == "max_threshold"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        item.max_threshold = v;
                    }
                    if nested_name == "unit" {
                        item.unit = match value {
                            "bit" => PixelUnits::Bit,
                            "%" => PixelUnits::Percent,
                            _ => PixelUnits::Relative,
                        };
                    }
                    if nested_name == "segmentation_class"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        item.segmentation_class = SegmentationClass(v);
                    }
                    if nested_name == "value_source" {
                        item.value_source = match value {
                            "Actual Image" => {
                                SegmentationThresholdThresholdValueSourceSettings::ActualImage
                            }
                            "Raw Image" => {
                                SegmentationThresholdThresholdValueSourceSettings::RawImage
                            }
                            "Memory" => SegmentationThresholdThresholdValueSourceSettings::Memory(
                                MemoryId::default(),
                            ),
                            _ => (item.value_source).clone(),
                        };
                    }
                    if let SegmentationThresholdThresholdValueSourceSettings::Memory(
                        ref mut __inner,
                    ) = item.value_source
                        && nested_name == "value_source.0"
                        && let Some(ImageAddress::Memory(v)) = ImageAddress::from_param_value(value)
                    {
                        *__inner = v;
                    }
                }
            }
            Self::TraceFilaments(s) => {
                if param_name == "seeds"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.seeds = v;
                }
                if param_name == "targets"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.targets = v;
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
                if param_name == "follow_fibres" {
                    s.follow_fibres = value == "true";
                }
                if param_name == "min_width"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_width = v;
                }
                if param_name == "max_width"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_width = v;
                }
                if param_name == "max_reach"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_reach = v;
                }
                if param_name == "min_branch_length"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_branch_length = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
            }
            Self::TrackKalman(s) => {
                if param_name == "object_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.object_class = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "initial_max_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.initial_max_distance = v;
                }
                if param_name == "max_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_distance = v;
                }
                if param_name == "max_gap_frames"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.max_gap_frames = v;
                }
                if param_name == "max_gap_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_gap_distance = v;
                }
                if param_name == "position_noise"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.position_noise = v;
                }
                if param_name == "velocity_noise"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.velocity_noise = v;
                }
                if param_name == "merging" {
                    s.merging = value == "true";
                }
                if param_name == "splitting" {
                    s.splitting = value == "true";
                }
                if param_name == "merge_split_amount" {
                    s.merge_split_amount = match value {
                        "Area" => LibsLinkingMergeSplitAmountSettings::Area,
                        "Intensity" => LibsLinkingMergeSplitAmountSettings::Intensity,
                        _ => (s.merge_split_amount).clone(),
                    };
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
            }
            Self::TrackLap(s) => {
                if param_name == "object_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.object_class = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "max_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_distance = v;
                }
                if param_name == "max_gap_frames"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.max_gap_frames = v;
                }
                if param_name == "max_gap_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_gap_distance = v;
                }
                if param_name == "merging" {
                    s.merging = value == "true";
                }
                if param_name == "splitting" {
                    s.splitting = value == "true";
                }
                if param_name == "merge_split_amount" {
                    s.merge_split_amount = match value {
                        "Area" => LibsLinkingMergeSplitAmountSettings::Area,
                        "Intensity" => LibsLinkingMergeSplitAmountSettings::Intensity,
                        _ => (s.merge_split_amount).clone(),
                    };
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
            }
            Self::TrackNearestNeighbor(s) => {
                if param_name == "object_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.object_class = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "max_distance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_distance = v;
                }
            }
            Self::TrackOverlap(s) => {
                if param_name == "object_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.object_class = v;
                }
                if param_name == "min_overlap"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_overlap = v;
                }
                if param_name == "max_gap_frames"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.max_gap_frames = v;
                }
                if param_name == "merging" {
                    s.merging = value == "true";
                }
                if param_name == "splitting" {
                    s.splitting = value == "true";
                }
                if param_name == "merge_split_amount" {
                    s.merge_split_amount = match value {
                        "Area" => LibsLinkingMergeSplitAmountSettings::Area,
                        "Intensity" => LibsLinkingMergeSplitAmountSettings::Intensity,
                        _ => (s.merge_split_amount).clone(),
                    };
                }
                if param_name == "channel"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.channel = ImageChannelIdx(v);
                }
            }
            Self::TransformObjects(s) => {
                if param_name == "function" {
                    s.function = match value {
                        "Scale" => ObjectTransformObjectsTransformFunctionSettings::Scale {
                            factor: 1.0f32,
                        },
                        "Snap Area" => ObjectTransformObjectsTransformFunctionSettings::SnapArea {
                            extra_size: 0.0f32,
                            unit: SizeUnits::NanoMeter,
                        },
                        "Min Circle" => {
                            ObjectTransformObjectsTransformFunctionSettings::MinCircle {
                                min_diameter: 0.0f32,
                                unit: SizeUnits::NanoMeter,
                            }
                        }
                        "Draw Circle" => {
                            ObjectTransformObjectsTransformFunctionSettings::DrawCircle {
                                diameter: 0.0f32,
                                unit: SizeUnits::NanoMeter,
                            }
                        }
                        "Fitting Ellipse" => {
                            ObjectTransformObjectsTransformFunctionSettings::FittingEllipse {
                                scale: 1.0f32,
                            }
                        }
                        "Expand" => ObjectTransformObjectsTransformFunctionSettings::Expand {
                            margin: 0.0f32,
                            unit: SizeUnits::NanoMeter,
                        },
                        "Expand Without Overlap" => {
                            ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap {
                                margin: 0.0f32,
                                unit: SizeUnits::NanoMeter,
                            }
                        }
                        "Shrink" => ObjectTransformObjectsTransformFunctionSettings::Shrink {
                            margin: 0.0f32,
                            unit: SizeUnits::NanoMeter,
                        },
                        "Bounding Box" => {
                            ObjectTransformObjectsTransformFunctionSettings::BoundingBox {
                                margin: 0.0f32,
                                unit: SizeUnits::NanoMeter,
                            }
                        }
                        "Split" => ObjectTransformObjectsTransformFunctionSettings::Split {
                            direction: ObjectTransformObjectsSplitDirectionSettings::Columns,
                            shape: ObjectTransformObjectsSplitShapeSettings::Box,
                            count: ObjectTransformObjectsSplitCountSettings::default(),
                            placement: ObjectTransformObjectsSplitPlacementSettings::default(),
                        },
                        "Span" => ObjectTransformObjectsTransformFunctionSettings::Span {
                            direction: ObjectTransformObjectsSplitDirectionSettings::Columns,
                            reach_class: ObjectClass::default(),
                            missing_side: ObjectTransformObjectsSpanMissingSideSettings::OwnEdge,
                            gap: 0.0f32,
                            margin: 0.0f32,
                            unit: SizeUnits::NanoMeter,
                        },
                        _ => (s.function).clone(),
                    };
                }
                if let ObjectTransformObjectsTransformFunctionSettings::Scale { ref mut factor } =
                    s.function
                    && param_name == "function.factor"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *factor = v;
                }
                if let ObjectTransformObjectsTransformFunctionSettings::SnapArea {
                    ref mut extra_size,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.extra_size"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *extra_size = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::MinCircle {
                    ref mut min_diameter,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.min_diameter"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *min_diameter = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::DrawCircle {
                    ref mut diameter,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.diameter"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *diameter = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::FittingEllipse {
                    ref mut scale,
                } = s.function
                    && param_name == "function.scale"
                    && let Ok(v) = value.parse::<f32>()
                {
                    *scale = v;
                }
                if let ObjectTransformObjectsTransformFunctionSettings::Expand {
                    ref mut margin,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.margin"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *margin = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap {
                    ref mut margin,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.margin"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *margin = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::Shrink {
                    ref mut margin,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.margin"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *margin = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::BoundingBox {
                    ref mut margin,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.margin"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *margin = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::Split {
                    ref mut direction,
                    ref mut shape,
                    ref mut count,
                    ref mut placement,
                } = s.function
                {
                    if param_name == "function.direction" {
                        *direction = match value {
                            "Columns" => ObjectTransformObjectsSplitDirectionSettings::Columns,
                            "Rows" => ObjectTransformObjectsSplitDirectionSettings::Rows,
                            _ => (*direction).clone(),
                        };
                    }
                    if param_name == "function.shape" {
                        *shape = match value {
                            "Box" => ObjectTransformObjectsSplitShapeSettings::Box,
                            "Four Corners" => ObjectTransformObjectsSplitShapeSettings::FourCorners,
                            _ => (*shape).clone(),
                        };
                    }
                    if param_name == "function.count" {
                        *count = match value {
                            "Manual" => {
                                ObjectTransformObjectsSplitCountSettings::Manual { parts: 2usize }
                            }
                            "Auto" => ObjectTransformObjectsSplitCountSettings::Auto {
                                channel: ImageChannelIdx::default(),
                                min_parts: 2usize,
                                max_parts: 24usize,
                            },
                            _ => (*count).clone(),
                        };
                    }
                    if let ObjectTransformObjectsSplitCountSettings::Manual { ref mut parts } =
                        *count
                        && param_name == "function.count.parts"
                        && let Ok(v) = value.parse::<usize>()
                    {
                        *parts = v;
                    }
                    if let ObjectTransformObjectsSplitCountSettings::Auto {
                        ref mut channel,
                        ref mut min_parts,
                        ref mut max_parts,
                    } = *count
                    {
                        if param_name == "function.count.channel"
                            && let Ok(v) = value.parse::<u32>()
                        {
                            *channel = ImageChannelIdx(v);
                        }
                        if param_name == "function.count.min_parts"
                            && let Ok(v) = value.parse::<usize>()
                        {
                            *min_parts = v;
                        }
                        if param_name == "function.count.max_parts"
                            && let Ok(v) = value.parse::<usize>()
                        {
                            *max_parts = v;
                        }
                    }

                    if param_name == "function.placement" {
                        *placement = match value {
                            "Even" => ObjectTransformObjectsSplitPlacementSettings::Even,
                            "Fit To Channel" => {
                                ObjectTransformObjectsSplitPlacementSettings::FitToChannel {
                                    channel: ImageChannelIdx::default(),
                                }
                            }
                            _ => (*placement).clone(),
                        };
                    }
                    if let ObjectTransformObjectsSplitPlacementSettings::FitToChannel {
                        ref mut channel,
                    } = *placement
                        && param_name == "function.placement.channel"
                        && let Ok(v) = value.parse::<u32>()
                    {
                        *channel = ImageChannelIdx(v);
                    }
                }
                if let ObjectTransformObjectsTransformFunctionSettings::Span {
                    ref mut direction,
                    ref mut reach_class,
                    ref mut missing_side,
                    ref mut gap,
                    ref mut margin,
                    ref mut unit,
                } = s.function
                {
                    if param_name == "function.direction" {
                        *direction = match value {
                            "Columns" => ObjectTransformObjectsSplitDirectionSettings::Columns,
                            "Rows" => ObjectTransformObjectsSplitDirectionSettings::Rows,
                            _ => (*direction).clone(),
                        };
                    }
                    if param_name == "function.reach_class"
                        && let Some(v) = ObjectClass::from_text(value)
                    {
                        *reach_class = v;
                    }
                    if param_name == "function.missing_side" {
                        *missing_side = match value {
                            "Own Edge" => ObjectTransformObjectsSpanMissingSideSettings::OwnEdge,
                            "Remove" => ObjectTransformObjectsSpanMissingSideSettings::Remove,
                            _ => (*missing_side).clone(),
                        };
                    }
                    if param_name == "function.gap"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *gap = v;
                    }
                    if param_name == "function.margin"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *margin = v;
                    }
                    if param_name == "function.unit" {
                        *unit = match value {
                            "nm" => SizeUnits::NanoMeter,
                            "µm" | "um" => SizeUnits::MicroMeter,
                            _ => SizeUnits::Pixels,
                        };
                    }
                }

                if param_name == "input_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.input_class = v;
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
            }
            Self::TranslateImage(s) => {
                if param_name == "dy"
                    && let Ok(v) = value.parse::<f64>()
                {
                    s.dy = v;
                }
                if param_name == "dx"
                    && let Ok(v) = value.parse::<f64>()
                {
                    s.dx = v;
                }
                if param_name == "interpolation" {
                    s.interpolation = match value {
                        "Nearest" => SpatialTransformTranslateImageInterpolationSettings::Nearest,
                        "Linear" => SpatialTransformTranslateImageInterpolationSettings::Linear,
                        "Cubic" => SpatialTransformTranslateImageInterpolationSettings::Cubic,
                        _ => (s.interpolation).clone(),
                    };
                }
                if param_name == "padding" {
                    s.padding = match value {
                        "Replicate" => SpatialTransformTranslateImagePaddingSettings::Replicate,
                        "Reflect" => SpatialTransformTranslateImagePaddingSettings::Reflect,
                        "Constant" => SpatialTransformTranslateImagePaddingSettings::Constant,
                        _ => (s.padding).clone(),
                    };
                }
                if param_name == "pad_value"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.pad_value = v;
                }
            }
            Self::UNet(s) => {
                if param_name == "model_path" {
                    s.model_path = std::path::PathBuf::from(value);
                }
                if param_name == "segmentation_class"
                    && let Ok(v) = value.parse::<u32>()
                {
                    s.segmentation_class = SegmentationClass(v);
                }
                if param_name == "probability_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.probability_threshold = v;
                }
                if param_name == "output_mode" {
                    s.output_mode = match value {
                        "Softmax Classes" => {
                            AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses
                        }
                        "Independent Channels" => {
                            AiSegmentationUnetUNetOutputModeSettings::IndependentChannels
                        }
                        _ => (s.output_mode).clone(),
                    };
                }
                if param_name == "foreground_channel"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.foreground_channel = v;
                }
                if param_name == "boundary_channel"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.boundary_channel = v;
                }
                if param_name == "boundary_threshold"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.boundary_threshold = v;
                }
                if param_name == "piece_size" {
                    s.piece_size = match value {
                        "Auto" => AiSegmentationPieceSizePieceSizeSettings::Auto,
                        "Fixed" => {
                            AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 1024i32 }
                        }
                        _ => (s.piece_size).clone(),
                    };
                }
                if let AiSegmentationPieceSizePieceSizeSettings::Fixed { ref mut side } =
                    s.piece_size
                    && param_name == "piece_size.side"
                    && let Ok(v) = value.parse::<i32>()
                {
                    *side = v;
                }

                if param_name == "normalization" {
                    s.normalization = match value {
                        "Model Default" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault
                        }
                        "Percentile" => {
                            AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                                low: 1.0f32,
                                high: 99.8f32,
                            }
                        }
                        "Off" => AiSegmentationInputNormalizationInputNormalizationSettings::Off,
                        _ => (s.normalization).clone(),
                    };
                }
                if let AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                    ref mut low,
                    ref mut high,
                } = s.normalization
                {
                    if param_name == "normalization.low"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *low = v;
                    }
                    if param_name == "normalization.high"
                        && let Ok(v) = value.parse::<f32>()
                    {
                        *high = v;
                    }
                }
            }
            Self::Vesselness(s) => {
                if param_name == "min_width"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.min_width = v;
                }
                if param_name == "max_width"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_width = v;
                }
                if param_name == "width_steps"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.width_steps = v;
                }
                if param_name == "width_unit" {
                    s.width_unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "polarity" {
                    s.polarity = match value {
                        "Bright" => FiltersVesselnessLinePolaritySettings::Bright,
                        "Dark" => FiltersVesselnessLinePolaritySettings::Dark,
                        _ => (s.polarity).clone(),
                    };
                }
                if param_name == "blob_suppression"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.blob_suppression = v;
                }
                if param_name == "noise_level"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.noise_level = v;
                }
            }
            Self::Voronoi(s) => {
                if param_name == "centers"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.centers = v;
                }
                if param_name == "center_filter_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.center_filter_classes.contains(&id) {
                            s.center_filter_classes.retain(|c| *c != id);
                        } else {
                            s.center_filter_classes.push(id);
                        }
                    } else {
                        s.center_filter_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "mask"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.mask = v;
                }
                if param_name == "mask_filter_classes" {
                    if let Some(id) = value
                        .strip_prefix("toggle:")
                        .and_then(ObjectClass::from_text)
                    {
                        if s.mask_filter_classes.contains(&id) {
                            s.mask_filter_classes.retain(|c| *c != id);
                        } else {
                            s.mask_filter_classes.push(id);
                        }
                    } else {
                        s.mask_filter_classes = value
                            .split(',')
                            .filter(|x| !x.trim().is_empty())
                            .filter_map(ObjectClass::from_text)
                            .filter(|c| *c != ObjectClass::Unset)
                            .collect();
                    }
                }
                if param_name == "output_class"
                    && let Some(v) = ObjectClass::from_text(value)
                {
                    s.output_class = v;
                }
                if param_name == "unit" {
                    s.unit = match value {
                        "nm" => SizeUnits::NanoMeter,
                        "µm" | "um" => SizeUnits::MicroMeter,
                        _ => SizeUnits::Pixels,
                    };
                }
                if param_name == "max_radius"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.max_radius = v;
                }
                if param_name == "exclude_areas_at_the_edges" {
                    s.exclude_areas_at_the_edges = value == "true";
                }
                if param_name == "exclude_areas_with_no_center" {
                    s.exclude_areas_with_no_center = value == "true";
                }
            }
            Self::Watershed(s) => {
                if param_name == "maximum_finder_tolerance"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.maximum_finder_tolerance = v;
                }
                if param_name == "smoothing_sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.smoothing_sigma = v;
                }
                if param_name == "min_object_size"
                    && let Ok(v) = value.parse::<i32>()
                {
                    s.min_object_size = v;
                }
                if param_name == "seed_source" {
                    s.seed_source = match value {
                        "Distance Map" => SegmentationWatershedSeedSourceSettings::DistanceMap,
                        "Intensity" => SegmentationWatershedSeedSourceSettings::Intensity,
                        _ => (s.seed_source).clone(),
                    };
                }
            }
            Self::WaveletSpots(s) => {
                if param_name == "levels"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.levels = v;
                }
                if param_name == "first_level"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.first_level = v;
                }
                if param_name == "noise_factor"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.noise_factor = v;
                }
                if param_name == "noise" {
                    s.noise = match value {
                        "Per Level" => FiltersWaveletSpotsWaveletNoiseSettings::PerLevel,
                        "Finest Level" => FiltersWaveletSpotsWaveletNoiseSettings::FinestLevel,
                        _ => (s.noise).clone(),
                    };
                }
                if param_name == "output" {
                    s.output = match value {
                        "Product" => FiltersWaveletSpotsWaveletOutputSettings::Product,
                        "Intensity" => FiltersWaveletSpotsWaveletOutputSettings::Intensity,
                        _ => (s.output).clone(),
                    };
                }
            }
            Self::WeightedDeviation(s) => {
                if param_name == "kernel_size"
                    && let Ok(v) = value.parse::<usize>()
                {
                    s.kernel_size = v;
                }
                if param_name == "sigma"
                    && let Ok(v) = value.parse::<f32>()
                {
                    s.sigma = v;
                }
            }
        }
    }

    pub fn add_group_item(&mut self, param_name: &str) {
        match self {
            Self::AiObjectClassifier(s) => {
                if param_name == "segmentation_mapping" {
                    if let Some(last) = s.segmentation_mapping.last().cloned() {
                        s.segmentation_mapping.push(last);
                    } else {
                        s.segmentation_mapping
                            .push(ClassificationMappingSettings::default());
                    }
                }
            }
            Self::Bandpass(_) => {}
            Self::Blur(_) => {}
            Self::Cellpose(_) => {}
            Self::ClassifyObjects(s) => {
                if param_name == "intensity_filters" {
                    if let Some(last) = s.intensity_filters.last().cloned() {
                        s.intensity_filters.push(last);
                    } else {
                        s.intensity_filters.push(IntensityFilterSettings::default());
                    }
                }
            }
            Self::ColocalizeObjects(_) => {}
            Self::ColorDeconvolution(_) => {}
            Self::ColorFilterCommand(_) => {}
            Self::ColorToGrayscale(_) => {}
            Self::ConnectedComponents(_) => {}
            Self::DifferenceOfGaussians(_) => {}
            Self::DistanceTransform(_) => {}
            Self::EdgeDetectionCanny(_) => {}
            Self::EdgeDetectionSobel(_) => {}
            Self::EnhanceContrast(_) => {}
            Self::ExcludeImage(s) => {
                if param_name == "rules" {
                    if let Some(last) = s.rules.last().cloned() {
                        s.rules.push(last);
                    } else {
                        s.rules.push(ExcludeRuleSettings::default());
                    }
                }
            }
            Self::ExtractObjects(s) => {
                if param_name == "class_mapping" {
                    if let Some(last) = s.class_mapping.last().cloned() {
                        s.class_mapping.push(last);
                    } else {
                        s.class_mapping.push(ExtractClassMappingSettings::default());
                    }
                }
            }
            Self::FillHoles(_) => {}
            Self::FillObjectHoles(_) => {}
            Self::FindMaxima(_) => {}
            Self::GaussianBlur(_) => {}
            Self::GrowRegions(_) => {}
            Self::Hessian(_) => {}
            Self::IlluminationCorrection(_) => {}
            Self::ImageCache(_) => {}
            Self::ImageMath(_) => {}
            Self::IntensityTransformation(_) => {}
            Self::Laplacian(_) => {}
            Self::LaplacianOfGaussian(_) => {}
            Self::LoadAnnotatedObjects(_) => {}
            Self::LoadChannel(_) => {}
            Self::MeasureFilamentTree(_) => {}
            Self::MeasureImageAreaOccupied(_) => {}
            Self::MeasureImageColocalization(_) => {}
            Self::MeasureImageIntensity(_) => {}
            Self::MeasureImageQuality(_) => {}
            Self::MeasureImageTexture(_) => {}
            Self::MeasureObjectColocalization(_) => {}
            Self::MeasureObjectDistanceToParent(_) => {}
            Self::MeasureObjectNeighbors(_) => {}
            Self::MeasureObjectShape(_) => {}
            Self::MeasureObjectSholl(_) => {}
            Self::MeasureObjectSkeleton(_) => {}
            Self::MeasureObjectTexture(_) => {}
            Self::MeasureTrackMotion(_) => {}
            Self::MedianSubtract(_) => {}
            Self::MorphologicalCommand(_) => {}
            Self::ObjectMath(_) => {}
            Self::PixelClassifier(s) => {
                if param_name == "segmentation_mapping" {
                    if let Some(last) = s.segmentation_mapping.last().cloned() {
                        s.segmentation_mapping.push(last);
                    } else {
                        s.segmentation_mapping
                            .push(SegmentationMappingSettings::default());
                    }
                }
            }
            Self::Propagation(_) => {}
            Self::RankFilter(_) => {}
            Self::RelateObjects(_) => {}
            Self::RollingBall(_) => {}
            Self::SaveImage(_) => {}
            Self::Script(_) => {}
            Self::SkeletonizeObjects(_) => {}
            Self::Spotnet(_) => {}
            Self::Stardist(_) => {}
            Self::StructureTensor(_) => {}
            Self::SubtractReferenceChannel(_) => {}
            Self::Threshold(s) => {
                if param_name == "thresholds" {
                    if let Some(last) = s.thresholds.last().cloned() {
                        s.thresholds.push(last);
                    } else {
                        s.thresholds.push(ThresholdEntrySettings::default());
                    }
                }
            }
            Self::TraceFilaments(_) => {}
            Self::TrackKalman(_) => {}
            Self::TrackLap(_) => {}
            Self::TrackNearestNeighbor(_) => {}
            Self::TrackOverlap(_) => {}
            Self::TransformObjects(_) => {}
            Self::TranslateImage(_) => {}
            Self::UNet(_) => {}
            Self::Vesselness(_) => {}
            Self::Voronoi(_) => {}
            Self::Watershed(_) => {}
            Self::WaveletSpots(_) => {}
            Self::WeightedDeviation(_) => {}
        }
    }

    pub fn remove_group_item(&mut self, param_name: &str, idx: usize) {
        match self {
            Self::AiObjectClassifier(s) => {
                if param_name == "segmentation_mapping" && idx < s.segmentation_mapping.len() {
                    s.segmentation_mapping.remove(idx);
                }
            }
            Self::Bandpass(_) => {}
            Self::Blur(_) => {}
            Self::Cellpose(_) => {}
            Self::ClassifyObjects(s) => {
                if param_name == "intensity_filters" && idx < s.intensity_filters.len() {
                    s.intensity_filters.remove(idx);
                }
            }
            Self::ColocalizeObjects(_) => {}
            Self::ColorDeconvolution(_) => {}
            Self::ColorFilterCommand(_) => {}
            Self::ColorToGrayscale(_) => {}
            Self::ConnectedComponents(_) => {}
            Self::DifferenceOfGaussians(_) => {}
            Self::DistanceTransform(_) => {}
            Self::EdgeDetectionCanny(_) => {}
            Self::EdgeDetectionSobel(_) => {}
            Self::EnhanceContrast(_) => {}
            Self::ExcludeImage(s) => {
                if param_name == "rules" && idx < s.rules.len() {
                    s.rules.remove(idx);
                }
            }
            Self::ExtractObjects(s) => {
                if param_name == "class_mapping" && idx < s.class_mapping.len() {
                    s.class_mapping.remove(idx);
                }
            }
            Self::FillHoles(_) => {}
            Self::FillObjectHoles(_) => {}
            Self::FindMaxima(_) => {}
            Self::GaussianBlur(_) => {}
            Self::GrowRegions(_) => {}
            Self::Hessian(_) => {}
            Self::IlluminationCorrection(_) => {}
            Self::ImageCache(_) => {}
            Self::ImageMath(_) => {}
            Self::IntensityTransformation(_) => {}
            Self::Laplacian(_) => {}
            Self::LaplacianOfGaussian(_) => {}
            Self::LoadAnnotatedObjects(_) => {}
            Self::LoadChannel(_) => {}
            Self::MeasureFilamentTree(_) => {}
            Self::MeasureImageAreaOccupied(_) => {}
            Self::MeasureImageColocalization(_) => {}
            Self::MeasureImageIntensity(_) => {}
            Self::MeasureImageQuality(_) => {}
            Self::MeasureImageTexture(_) => {}
            Self::MeasureObjectColocalization(_) => {}
            Self::MeasureObjectDistanceToParent(_) => {}
            Self::MeasureObjectNeighbors(_) => {}
            Self::MeasureObjectShape(_) => {}
            Self::MeasureObjectSholl(_) => {}
            Self::MeasureObjectSkeleton(_) => {}
            Self::MeasureObjectTexture(_) => {}
            Self::MeasureTrackMotion(_) => {}
            Self::MedianSubtract(_) => {}
            Self::MorphologicalCommand(_) => {}
            Self::ObjectMath(_) => {}
            Self::PixelClassifier(s) => {
                if param_name == "segmentation_mapping" && idx < s.segmentation_mapping.len() {
                    s.segmentation_mapping.remove(idx);
                }
            }
            Self::Propagation(_) => {}
            Self::RankFilter(_) => {}
            Self::RelateObjects(_) => {}
            Self::RollingBall(_) => {}
            Self::SaveImage(_) => {}
            Self::Script(_) => {}
            Self::SkeletonizeObjects(_) => {}
            Self::Spotnet(_) => {}
            Self::Stardist(_) => {}
            Self::StructureTensor(_) => {}
            Self::SubtractReferenceChannel(_) => {}
            Self::Threshold(s) => {
                if param_name == "thresholds" && idx < s.thresholds.len() {
                    s.thresholds.remove(idx);
                }
            }
            Self::TraceFilaments(_) => {}
            Self::TrackKalman(_) => {}
            Self::TrackLap(_) => {}
            Self::TrackNearestNeighbor(_) => {}
            Self::TrackOverlap(_) => {}
            Self::TransformObjects(_) => {}
            Self::TranslateImage(_) => {}
            Self::UNet(_) => {}
            Self::Vesselness(_) => {}
            Self::Voronoi(_) => {}
            Self::Watershed(_) => {}
            Self::WaveletSpots(_) => {}
            Self::WeightedDeviation(_) => {}
        }
    }
}
