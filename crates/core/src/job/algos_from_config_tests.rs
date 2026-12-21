//! # algos_from_config_tests
//!
//! Tests for `algos_from_config.rs`, kept in a *separate* file rather than a
//! nested `#[cfg(test)] mod tests` inside that file - `algos_from_config.rs`
//! is a real generated-code output (`crates/cfg/build/pipeline_commands_generator.rs`
//! writes it via a whole-file `write_if_changed`, keyed off changes anywhere
//! under `crates/core/src/algos`), so anything appended directly into it
//! would be silently wiped the next time that generator runs. This file is
//! untouched by the generator and still gets full access to `algos_from_config`'s
//! private items because it's a sibling module under the same parent (`job`).
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-07-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
use super::algos_from_config::into_algorithm;
use crate::algos::*;
use evanalyzer_cfg::core_types::{
    ImageAddress, ObjectClass, PixelUnits, SegmentationClass, SizeUnits, SizeUnitsRel,
};
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;
use evanalyzer_cfg::settings::pipeline_command_settings::*;
use std::path::PathBuf;

// ---- Enum conversions --------------------------------------------

#[test]
fn ball_type_ball_setting_converts_to_balltype_ball() {
    let result: BallType = FiltersRollingBallBallTypeSettings::Ball.into();
    assert!(result == BallType::Ball);
}

#[test]
fn ball_type_paraboloid_setting_converts_to_balltype_paraboloid() {
    let result: BallType = FiltersRollingBallBallTypeSettings::Paraboloid.into();
    assert!(result == BallType::Paraboloid);
}

#[test]
fn classify_match_handling_first_variant_converts() {
    let result: ClassifyMatchHandling =
        ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch.into();
    assert!(matches!(
        result,
        ClassifyMatchHandling::AddOutputClassIfMatch
    ));
}

#[test]
fn classify_match_handling_middle_variant_converts() {
    let result: ClassifyMatchHandling =
        ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch.into();
    assert!(matches!(
        result,
        ClassifyMatchHandling::RemoveAllClassesIfMatch
    ));
}

#[test]
fn classify_match_handling_last_variant_converts() {
    let result: ClassifyMatchHandling =
        ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfNotMatch.into();
    assert!(matches!(
        result,
        ClassifyMatchHandling::ReclassifyIfNotMatch
    ));
}

#[test]
fn hessian_mode_determinant_setting_converts() {
    let result: HessianMode = FiltersHessianHessianModeSettings::Determinant.into();
    assert_eq!(result, HessianMode::Determinant);
}

#[test]
fn hessian_mode_eigenvaluesx_setting_converts() {
    let result: HessianMode = FiltersHessianHessianModeSettings::EigenvaluesX.into();
    assert_eq!(result, HessianMode::EigenvaluesX);
}

#[test]
fn hessian_mode_eigenvaluesy_setting_converts() {
    let result: HessianMode = FiltersHessianHessianModeSettings::EigenvaluesY.into();
    assert_eq!(result, HessianMode::EigenvaluesY);
}

#[test]
fn image_cache_mode_store_setting_converts() {
    let result: ImageCacheMode = MathImageCacheImageCacheModeSettings::Store.into();
    assert!(matches!(result, ImageCacheMode::Store));
}

#[test]
fn image_cache_mode_load_setting_converts() {
    let result: ImageCacheMode = MathImageCacheImageCacheModeSettings::Load.into();
    assert!(matches!(result, ImageCacheMode::Load));
}

#[test]
fn image_source_image_setting_converts() {
    let result: ImageSource = MathSaveImageImageSourceSettings::Image.into();
    assert!(result == ImageSource::Image);
}

#[test]
fn image_source_instance_map_setting_converts() {
    let result: ImageSource = MathSaveImageImageSourceSettings::InstanceMap.into();
    assert!(result == ImageSource::InstanceMap);
}

#[test]
fn image_source_segmentation_mask_setting_converts() {
    let result: ImageSource = MathSaveImageImageSourceSettings::SegmentationMask.into();
    assert!(result == ImageSource::SegmentationMask);
}

#[test]
fn intensity_transform_mode_automatic_setting_converts() {
    let result: IntensityTransformMode =
        FiltersIntensityTransformIntensityTransformModeSettings::Automatic.into();
    assert_eq!(result, IntensityTransformMode::Automatic);
}

#[test]
fn intensity_transform_mode_manual_setting_converts() {
    let result: IntensityTransformMode =
        FiltersIntensityTransformIntensityTransformModeSettings::Manual.into();
    assert_eq!(result, IntensityTransformMode::Manual);
}

#[test]
fn kernel_shapes_square_setting_converts() {
    let result: KernelShapes =
        MorphologyMorphologicalTransformationKernelShapesSettings::Square.into();
    assert!(matches!(result, KernelShapes::Square));
}

#[test]
fn kernel_shapes_diagonal_line_setting_converts() {
    let result: KernelShapes =
        MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135.into();
    assert!(matches!(result, KernelShapes::LineDiagonal135));
}

#[test]
fn kernel_shapes_ellipse_setting_converts() {
    let result: KernelShapes =
        MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse.into();
    assert!(matches!(result, KernelShapes::Ellipse));
}

#[test]
fn kernel_shapes_cross_setting_converts() {
    let result: KernelShapes =
        MorphologyMorphologicalTransformationKernelShapesSettings::Cross.into();
    assert!(matches!(result, KernelShapes::Cross));
}

#[test]
fn morph_ops_dilate_setting_converts() {
    let result: MorphOps = MorphologyMorphologicalTransformationMorphOpsSettings::Dilate.into();
    assert!(matches!(result, MorphOps::Dilate));
}

#[test]
fn morph_ops_erode_setting_converts() {
    let result: MorphOps = MorphologyMorphologicalTransformationMorphOpsSettings::Erode.into();
    assert!(matches!(result, MorphOps::Erode));
}

#[test]
fn morph_ops_open_setting_converts() {
    let result: MorphOps = MorphologyMorphologicalTransformationMorphOpsSettings::Open.into();
    assert!(matches!(result, MorphOps::Open));
}

#[test]
fn morph_ops_close_setting_converts() {
    let result: MorphOps = MorphologyMorphologicalTransformationMorphOpsSettings::Close.into();
    assert!(matches!(result, MorphOps::Close));
}

#[test]
fn operand_none_setting_converts() {
    let result: Operand = MathImageMathOperandSettings::None.into();
    assert_eq!(result, Operand::None);
}

#[test]
fn operand_subtract_setting_converts() {
    let result: Operand = MathImageMathOperandSettings::Subtract.into();
    assert_eq!(result, Operand::Subtract);
}

#[test]
fn operand_difference_type_setting_converts() {
    let result: Operand = MathImageMathOperandSettings::DifferenceType.into();
    assert_eq!(result, Operand::DifferenceType);
}

#[test]
fn rank_filter_type_median_setting_converts() {
    let result: RankFilterType = FiltersRankFilterRankFilterTypeSettings::Median.into();
    assert_eq!(result, RankFilterType::Median);
}

#[test]
fn rank_filter_type_mean_setting_converts() {
    let result: RankFilterType = FiltersRankFilterRankFilterTypeSettings::Mean.into();
    assert_eq!(result, RankFilterType::Mean);
}

#[test]
fn rank_filter_type_outliers_setting_converts_and_preserves_value() {
    let result: RankFilterType = FiltersRankFilterRankFilterTypeSettings::Outliers(3.5).into();
    assert_eq!(result, RankFilterType::Outliers(3.5));
}

#[test]
fn object_set_operation_and_setting_converts() {
    let result: ObjectSetOperation = ObjectObjectMathObjectSetOperationSettings::And.into();
    assert!(matches!(result, ObjectSetOperation::And));
}

#[test]
fn object_set_operation_or_setting_converts() {
    let result: ObjectSetOperation = ObjectObjectMathObjectSetOperationSettings::Or.into();
    assert!(matches!(result, ObjectSetOperation::Or));
}

#[test]
fn object_set_operation_xor_setting_converts() {
    let result: ObjectSetOperation = ObjectObjectMathObjectSetOperationSettings::Xor.into();
    assert!(matches!(result, ObjectSetOperation::Xor));
}

#[test]
fn object_set_operation_subtract_setting_converts() {
    let result: ObjectSetOperation = ObjectObjectMathObjectSetOperationSettings::Subtract.into();
    assert!(matches!(result, ObjectSetOperation::Subtract));
}

#[test]
fn tensor_mode_eigenvaluesx_setting_converts() {
    let result: TensorMode = FiltersStructureTensorTensorModeSettings::EigenvaluesX.into();
    assert!(matches!(result, TensorMode::EigenvaluesX));
}

#[test]
fn tensor_mode_eigenvaluesy_setting_converts() {
    let result: TensorMode = FiltersStructureTensorTensorModeSettings::EigenvaluesY.into();
    assert!(matches!(result, TensorMode::EigenvaluesY));
}

#[test]
fn tensor_mode_coherence_setting_converts() {
    let result: TensorMode = FiltersStructureTensorTensorModeSettings::Coherence.into();
    assert!(matches!(result, TensorMode::Coherence));
}

#[test]
fn threshold_method_none_setting_converts() {
    let result: ThresholdMethod = SegmentationThresholdThresholdMethodSettings::None.into();
    assert!(matches!(result, ThresholdMethod::None));
}

#[test]
fn threshold_method_otsu_setting_converts() {
    let result: ThresholdMethod = SegmentationThresholdThresholdMethodSettings::Otsu {
        classes: SegmentationThresholdOtsuClassesSettings::Two,
    }
    .into();
    assert!(matches!(
        result,
        ThresholdMethod::Otsu {
            classes: OtsuClasses::Two
        }
    ));
}

#[test]
fn threshold_method_otsu_three_class_setting_converts() {
    let result: ThresholdMethod = SegmentationThresholdThresholdMethodSettings::Otsu {
        classes: SegmentationThresholdOtsuClassesSettings::Three {
            middle_class: SegmentationThresholdOtsuMiddleClassSettings::Foreground,
        },
    }
    .into();
    assert!(matches!(
        result,
        ThresholdMethod::Otsu {
            classes: OtsuClasses::Three {
                middle_class: OtsuMiddleClass::Foreground
            }
        }
    ));
}

#[test]
fn threshold_method_yen_setting_converts() {
    let result: ThresholdMethod = SegmentationThresholdThresholdMethodSettings::Yen.into();
    assert!(matches!(result, ThresholdMethod::Yen));
}

#[test]
fn transform_function_scale_setting_converts_and_clamps_factor() {
    let result: TransformFunction =
        ObjectTransformObjectsTransformFunctionSettings::Scale { factor: 999999.0 }.into();
    match result {
        TransformFunction::Scale { factor } => assert_eq!(factor, 65535.0),
        _ => panic!("expected Scale variant"),
    }
}

#[test]
fn transform_function_scale_setting_clamps_negative_factor_to_zero() {
    let result: TransformFunction =
        ObjectTransformObjectsTransformFunctionSettings::Scale { factor: -10.0 }.into();
    match result {
        TransformFunction::Scale { factor } => assert_eq!(factor, 0.0),
        _ => panic!("expected Scale variant"),
    }
}

#[test]
fn transform_function_snap_area_setting_converts_and_carries_unit() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::SnapArea {
        extra_size: 12.0,
        unit: SizeUnits::Pixels,
    }
    .into();
    match result {
        TransformFunction::SnapArea { extra_size, unit } => {
            assert_eq!(extra_size, 12.0);
            assert_eq!(unit, SizeUnits::Pixels);
        }
        _ => panic!("expected SnapArea variant"),
    }
}

#[test]
fn transform_function_min_circle_setting_converts() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::MinCircle {
        min_diameter: 5.0,
        unit: SizeUnits::NanoMeter,
    }
    .into();
    match result {
        TransformFunction::MinCircle { min_diameter, unit } => {
            assert_eq!(min_diameter, 5.0);
            assert_eq!(unit, SizeUnits::NanoMeter);
        }
        _ => panic!("expected MinCircle variant"),
    }
}

#[test]
fn kernel_sizes_up_to_a_tile_across_are_kept() {
    let radius: KernelSizing =
        MorphologyMorphologicalTransformationKernelSizingSettings::Radius { radius: 2048 }.into();
    assert!(matches!(radius, KernelSizing::Radius { radius: 2048 }));
    let size: KernelSizing =
        MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
            width: 4097,
            height: 1,
        }
        .into();
    assert!(matches!(
        size,
        KernelSizing::KernelSize {
            width: 4097,
            height: 1
        }
    ));
}

#[test]
fn transform_function_bounding_box_setting_converts_and_carries_unit() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::BoundingBox {
        margin: 7.0,
        unit: SizeUnits::Pixels,
    }
    .into();
    match result {
        TransformFunction::BoundingBox { margin, unit } => {
            assert_eq!(margin, 7.0);
            assert_eq!(unit, SizeUnits::Pixels);
        }
        _ => panic!("expected BoundingBox variant"),
    }
}

#[test]
fn transform_function_split_setting_converts_direction_and_count() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::Split {
        direction: ObjectTransformObjectsSplitDirectionSettings::Rows,
        shape: ObjectTransformObjectsSplitShapeSettings::FourCorners,
        count: ObjectTransformObjectsSplitCountSettings::Auto {
            channel: evanalyzer_cfg::core_types::ImageChannelIdx(2),
            min_parts: 3,
            max_parts: 12,
        },
        placement: ObjectTransformObjectsSplitPlacementSettings::FitToChannel {
            channel: evanalyzer_cfg::core_types::ImageChannelIdx(1),
        },
    }
    .into();
    match result {
        TransformFunction::Split {
            direction,
            shape,
            count,
            placement,
        } => {
            assert_eq!(shape, SplitShape::FourCorners);
            assert_eq!(
                placement,
                SplitPlacement::FitToChannel {
                    channel: evanalyzer_cfg::core_types::ImageChannelIdx(1)
                }
            );
            assert_eq!(direction, SplitDirection::Rows);
            assert_eq!(
                count,
                SplitCount::Auto {
                    channel: evanalyzer_cfg::core_types::ImageChannelIdx(2),
                    min_parts: 3,
                    max_parts: 12,
                }
            );
        }
        _ => panic!("expected Split variant"),
    }
}

#[test]
fn transform_function_span_setting_converts_every_field() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::Span {
        direction: ObjectTransformObjectsSplitDirectionSettings::Rows,
        reach_class: ObjectClass::Global(6),
        missing_side: ObjectTransformObjectsSpanMissingSideSettings::Remove,
        gap: 3.0,
        margin: 5.0,
        unit: SizeUnits::Pixels,
    }
    .into();
    match result {
        TransformFunction::Span {
            direction,
            reach_class,
            missing_side,
            gap,
            margin,
            unit,
        } => {
            assert_eq!(direction, SplitDirection::Rows);
            assert_eq!(reach_class, ObjectClass::Global(6));
            assert_eq!(missing_side, SpanMissingSide::Remove);
            assert_eq!((gap, margin), (3.0, 5.0));
            assert_eq!(unit, SizeUnits::Pixels);
        }
        _ => panic!("expected Span variant"),
    }
}

#[test]
fn split_count_defaults_to_two_manual_parts() {
    let result: SplitCount = ObjectTransformObjectsSplitCountSettings::default().into();
    assert_eq!(result, SplitCount::Manual { parts: 2 });
}

#[test]
fn transform_function_draw_circle_setting_converts() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::DrawCircle {
        diameter: 8.0,
        unit: SizeUnits::Pixels,
    }
    .into();
    match result {
        TransformFunction::DrawCircle { diameter, unit } => {
            assert_eq!(diameter, 8.0);
            assert_eq!(unit, SizeUnits::Pixels);
        }
        _ => panic!("expected DrawCircle variant"),
    }
}

#[test]
fn transform_function_fitting_ellipse_setting_converts() {
    let result: TransformFunction =
        ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { scale: 2.0 }.into();
    match result {
        TransformFunction::FittingEllipse { scale } => assert_eq!(scale, 2.0),
        _ => panic!("expected FittingEllipse variant"),
    }
}

#[test]
fn transform_function_expand_setting_converts() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::Expand {
        margin: 3.0,
        unit: SizeUnits::NanoMeter,
    }
    .into();
    match result {
        TransformFunction::Expand { margin, unit } => {
            assert_eq!(margin, 3.0);
            assert_eq!(unit, SizeUnits::NanoMeter);
        }
        _ => panic!("expected Expand variant"),
    }
}

#[test]
fn transform_function_shrink_setting_converts() {
    let result: TransformFunction = ObjectTransformObjectsTransformFunctionSettings::Shrink {
        margin: 4.0,
        unit: SizeUnits::Pixels,
    }
    .into();
    match result {
        TransformFunction::Shrink { margin, unit } => {
            assert_eq!(margin, 4.0);
            assert_eq!(unit, SizeUnits::Pixels);
        }
        _ => panic!("expected Shrink variant"),
    }
}

#[test]
fn unet_output_mode_softmax_classes_setting_converts() {
    let result: UNetOutputMode = AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses.into();
    assert!(matches!(result, UNetOutputMode::SoftmaxClasses));
}

#[test]
fn unet_output_mode_independent_channels_setting_converts() {
    let result: UNetOutputMode =
        AiSegmentationUnetUNetOutputModeSettings::IndependentChannels.into();
    assert!(matches!(result, UNetOutputMode::IndependentChannels));
}

// ---- Struct conversions --------------------------------------------

#[test]
fn blur_settings_convert_kernel_size() {
    let settings = BlurSettings { kernel_size: 9 };
    let result = Blur::from(settings);
    assert_eq!(result.kernel_size, 9);
}

#[test]
fn cellpose_settings_convert_fields_and_clamp_probability_threshold() {
    let settings = CellposeSettings {
        model_path: PathBuf::from("model.pt"),
        segmentation_class: SegmentationClass(7),
        input_channels: 3,
        probability_threshold: 1.5,
        flow_iterations: 100,
        min_object_size: 20,
        ..Default::default()
    };
    let result = Cellpose::from(settings);
    assert_eq!(result.model_path, PathBuf::from("model.pt"));
    assert_eq!(result.segmentation_class, SegmentationClass(7));
    assert_eq!(result.input_channels, 3);
    assert_eq!(result.probability_threshold, 1.0);
    assert_eq!(result.flow_iterations, 100);
    assert_eq!(result.min_object_size, 20);
}

#[test]
fn cellpose_settings_clamp_negative_probability_threshold_to_zero() {
    let settings = CellposeSettings {
        probability_threshold: -1.0,
        ..Default::default()
    };
    let result = Cellpose::from(settings);
    assert_eq!(result.probability_threshold, 0.0);
}

#[test]
fn classify_objects_settings_convert_identity_fields() {
    let settings = ClassifyObjectsSettings {
        origin_segmentation: vec![SegmentationClass(1), SegmentationClass(2)],
        input_classes: vec![ObjectClass::Global(3)],
        output_class: ObjectClass::Global(4),
        overlapping_with: ObjectClass::Global(5),
        allow_edge_touching: false,
        ..Default::default()
    };
    let result = ClassifyObjects::from(settings);
    assert_eq!(
        result.origin_segmentation,
        vec![SegmentationClass(1), SegmentationClass(2)]
    );
    assert_eq!(result.input_classes, vec![ObjectClass::Global(3)]);
    assert_eq!(result.output_class, ObjectClass::Global(4));
    assert_eq!(result.overlapping_with, ObjectClass::Global(5));
    assert!(!result.allow_edge_touching);
}

#[test]
fn classify_objects_settings_clamp_area_and_circularity_fields() {
    let settings = ClassifyObjectsSettings {
        min_size: -5.0,
        max_size: 9999999999.0,
        min_circularity: -0.5,
        max_circularity: 5.0,
        ..Default::default()
    };
    let result = ClassifyObjects::from(settings);
    assert_eq!(result.min_size, 0.0);
    assert_eq!(result.max_size, 2147483600.0);
    assert_eq!(result.min_circularity, 0.0);
    assert_eq!(result.max_circularity, 1.0);
}

#[test]
fn colocalization_settings_convert_all_fields() {
    let settings = ColocalizeObjectsSettings {
        classes_to_coloc: vec![ObjectClass::Global(1), ObjectClass::Global(2)],
        mark_objects_of: ObjectClass::Global(1),
        mark_as: ObjectClass::Global(5),
        all_combinations: true,
        filter_classes: vec![ObjectClass::Global(3)],
        class_for_overlapping_areas: ObjectClass::Global(9),
        exclude_classes: vec![ObjectClass::Global(4)],
        multiplicity: ObjectColocObjectsColocMultiplicitySettings::ManyToMany,
        size_unit: SizeUnitsRel::Pixels,
        min_coloc_size: 12.5,
    };
    let result = ColocalizeObjects::from(settings);
    assert_eq!(
        result.classes_to_coloc,
        vec![ObjectClass::Global(1), ObjectClass::Global(2)]
    );
    assert_eq!(result.mark_objects_of, ObjectClass::Global(1));
    assert!(result.all_combinations);
    assert_eq!(result.mark_as, ObjectClass::Global(5));
    assert_eq!(result.filter_classes, vec![ObjectClass::Global(3)]);
    assert_eq!(result.class_for_overlapping_areas, ObjectClass::Global(9));
    assert_eq!(result.exclude_classes, vec![ObjectClass::Global(4)]);
    assert_eq!(result.multiplicity, ColocMultiplicity::ManyToMany);
    assert_eq!(result.size_unit, SizeUnitsRel::Pixels);
    assert_eq!(result.min_coloc_size, 12.5);
}

#[test]
fn color_filter_command_settings_convert_nested_hsv_range() {
    let settings = ColorFilterCommandSettings {
        range: HsvRangeSettings {
            min_h: 1.0,
            max_h: 2.0,
            min_s: 0.3,
            max_s: 0.4,
            min_v: 0.5,
            max_v: 0.6,
        },
    };
    let result = ColorFilterCommand::from(settings);
    assert_eq!(result.range.min_h, 1.0);
    assert_eq!(result.range.max_h, 2.0);
    assert_eq!(result.range.min_s, 0.3);
    assert_eq!(result.range.max_s, 0.4);
    assert_eq!(result.range.min_v, 0.5);
    assert_eq!(result.range.max_v, 0.6);
}

/// Every field is clamped to its valid HSV domain (`[0, 360]` for hue,
/// `[0, 1]` for saturation/value) - see the fix in #29 for a color image
/// scratchpad bug this guards against.
#[test]
fn color_filter_command_settings_clamps_out_of_domain_max_hsv_values() {
    let settings = ColorFilterCommandSettings {
        range: HsvRangeSettings {
            min_h: -10.0,
            max_h: 400.0,
            min_s: -1.0,
            max_s: 4.0,
            min_v: -1.0,
            max_v: 6.0,
        },
    };
    let result = ColorFilterCommand::from(settings);
    assert_eq!(result.range.min_h, 0.0, "min_h is clamped to [0, 360]");
    assert_eq!(result.range.max_h, 360.0, "max_h is clamped to [0, 360]");
    assert_eq!(result.range.min_s, 0.0, "min_s is clamped to [0, 1]");
    assert_eq!(result.range.max_s, 1.0, "max_s is clamped to [0, 1]");
    assert_eq!(result.range.min_v, 0.0, "min_v is clamped to [0, 1]");
    assert_eq!(result.range.max_v, 1.0, "max_v is clamped to [0, 1]");
}

#[test]
fn connected_components_settings_convert_min_size_px() {
    let settings = ConnectedComponentsSettings { min_size: 42 };
    let result = ConnectedComponents::from(settings);
    assert_eq!(result.min_size, 42);
}

#[test]
fn distance_transform_settings_convert_fields() {
    let settings = DistanceTransformSettings {
        threshold: 0.75,
        edges_are_background: true,
    };
    let result = DistanceTransform::from(settings);
    assert_eq!(result.threshold, 0.75);
    assert!(result.edges_are_background);
}

#[test]
fn edge_detection_canny_settings_convert_fields() {
    let settings = EdgeDetectionCannySettings {
        kernel_size: 5,
        threshold_min: 0.1,
        threshold_max: 0.4,
    };
    let result = EdgeDetectionCanny::from(settings);
    assert_eq!(result.kernel_size, 5);
    assert_eq!(result.threshold_min, 0.1);
    assert_eq!(result.threshold_max, 0.4);
}

#[test]
fn edge_detection_sobel_settings_convert_kernel_size() {
    let settings = EdgeDetectionSobelSettings { kernel_size: 7 };
    let result = EdgeDetectionSobel::from(settings);
    assert_eq!(result.kernel_size, 7);
}

#[test]
fn enhance_contrast_settings_convert_fields() {
    let settings = EnhanceContrastSettings {
        saturated_pixels: 0.02,
        normalize: true,
        equalize_histogram: true,
    };
    let result = EnhanceContrast::from(settings);
    assert_eq!(result.saturated_pixels, 0.02);
    assert!(result.normalize);
    assert!(result.equalize_histogram);
}

#[test]
fn extract_objects_settings_convert_max_objects_before_fail() {
    let settings = ExtractObjectsSettings {
        max_objects_before_fail: 500,
        class_mapping: vec![],
    };
    let result = ExtractObjects::from(settings);
    assert_eq!(result.max_objects_before_fail, 500);
}

#[test]
fn gaussian_blur_settings_convert_kernel_size_and_clamp_sigma() {
    let settings = GaussianBlurSettings {
        kernel_size: 5,
        sigma: 100.0,
    };
    let result = GaussianBlur::from(settings);
    assert_eq!(result.kernel_size, 5);
    assert_eq!(result.sigma, 8.0);
}

#[test]
fn gaussian_blur_settings_clamp_low_sigma_to_minimum() {
    let settings = GaussianBlurSettings {
        kernel_size: 5,
        sigma: 0.0,
    };
    let result = GaussianBlur::from(settings);
    assert_eq!(result.sigma, 0.1);
}

#[test]
fn hessian_settings_convert_mode() {
    let settings = HessianSettings {
        mode: FiltersHessianHessianModeSettings::EigenvaluesY,
    };
    let result = Hessian::from(settings);
    assert_eq!(result.mode, HessianMode::EigenvaluesY);
}

#[test]
fn hsv_range_settings_convert_all_fields() {
    let settings = HsvRangeSettings {
        min_h: 10.0,
        max_h: 20.0,
        min_s: 0.1,
        max_s: 0.9,
        min_v: 0.2,
        max_v: 0.8,
    };
    let result = HsvRange::from(settings);
    assert_eq!(result.min_h, 10.0);
    assert_eq!(result.max_h, 20.0);
    assert_eq!(result.min_s, 0.1);
    assert_eq!(result.max_s, 0.9);
    assert_eq!(result.min_v, 0.2);
    assert_eq!(result.max_v, 0.8);
}

#[test]
fn image_cache_settings_convert_mode_and_address() {
    let settings = ImageCacheSettings {
        mode: MathImageCacheImageCacheModeSettings::Load,
        address: ImageAddress::Scratchpad,
    };
    let result = ImageCache::from(settings);
    assert!(matches!(result.mode, ImageCacheMode::Load));
    assert_eq!(result.address, ImageAddress::Scratchpad);
}

#[test]
fn image_math_settings_convert_all_fields() {
    let settings = ImageMathSettings {
        operand: MathImageMathOperandSettings::Multiply,
        second_image_address: ImageAddress::Channel(2),
        swap_operands: true,
    };
    let result = ImageMath::from(settings);
    assert_eq!(result.operand, Operand::Multiply);
    assert_eq!(result.second_image_address, ImageAddress::Channel(2));
    assert!(result.swap_operands);
}

#[test]
fn intensity_transformation_settings_convert_all_fields() {
    let settings = IntensityTransformationSettings {
        mode: FiltersIntensityTransformIntensityTransformModeSettings::Manual,
        contrast: 1.5,
        brightness: -0.2,
    };
    let result = IntensityTransformation::from(settings);
    assert_eq!(result.mode, IntensityTransformMode::Manual);
    assert_eq!(result.contrast, 1.5);
    assert_eq!(result.brightness, -0.2);
}

#[test]
fn laplacian_settings_convert_kernel_size() {
    let settings = LaplacianSettings { kernel_size: 3 };
    let result = Laplacian::from(settings);
    assert_eq!(result.kernel_size, 3);
}

#[test]
fn median_subtract_settings_convert_radius() {
    let settings = MedianSubtractSettings { radius: 15.0 };
    let result = MedianSubtract::from(settings);
    assert_eq!(result.radius, 15.0);
}

#[test]
fn morphological_command_settings_convert_all_fields() {
    let settings = MorphologicalCommandSettings {
        op: MorphologyMorphologicalTransformationMorphOpsSettings::Close,
        kernel_shape: MorphologyMorphologicalTransformationKernelShapesSettings::Cross,
        size: MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
            width: 5,
            height: 9,
        },
    };
    let result = MorphologicalCommand::from(settings);
    assert!(matches!(result.op, MorphOps::Close));
    assert!(matches!(
        result.size,
        KernelSizing::KernelSize {
            width: 5,
            height: 9
        }
    ));
    assert!(matches!(result.kernel_shape, KernelShapes::Cross));
}

#[test]
fn rank_filter_settings_convert_all_fields() {
    let settings = RankFilterSettings {
        radius: 2.5,
        filter_type: FiltersRankFilterRankFilterTypeSettings::Outliers(1.2),
    };
    let result = RankFilter::from(settings);
    assert_eq!(result.radius, 2.5);
    assert_eq!(result.filter_type, RankFilterType::Outliers(1.2));
}

#[test]
fn object_math_settings_convert_all_fields() {
    let settings = ObjectMathSettings {
        operation: ObjectObjectMathObjectSetOperationSettings::Subtract,
        input_class: ObjectClass::Global(1),
        other_class: ObjectClass::Global(2),
        other_filter_classes: vec![ObjectClass::Global(3)],
        size_unit: SizeUnits::Pixels,
        min_overlap_size: 4.0,
        output_class: ObjectClass::Global(5),
        keep_unmatched: false,
    };
    let result = ObjectMath::from(settings);
    assert!(matches!(result.operation, ObjectSetOperation::Subtract));
    assert_eq!(result.input_class, ObjectClass::Global(1));
    assert_eq!(result.other_class, ObjectClass::Global(2));
    assert_eq!(result.other_filter_classes, vec![ObjectClass::Global(3)]);
    assert_eq!(result.size_unit, SizeUnits::Pixels);
    assert_eq!(result.min_overlap_size, 4.0);
    assert_eq!(result.output_class, ObjectClass::Global(5));
    assert!(!result.keep_unmatched);
}

#[test]
fn rolling_ball_settings_convert_and_clamp_radius_to_max() {
    let settings = RollingBallSettings {
        radius: 999.0,
        ball_type: FiltersRollingBallBallTypeSettings::Paraboloid,
        pre_smooth: true,
    };
    let result = RollingBall::from(settings);
    assert_eq!(result.radius, 64.0);
    assert!(result.ball_type == BallType::Paraboloid);
    assert!(result.pre_smooth);
}

#[test]
fn rolling_ball_settings_clamp_radius_to_min() {
    let settings = RollingBallSettings {
        radius: 0.0,
        ..Default::default()
    };
    let result = RollingBall::from(settings);
    assert_eq!(result.radius, 1.0);
}

#[test]
fn save_image_settings_convert_all_fields() {
    let settings = SaveImageSettings {
        name: "output".to_string(),
        source: MathSaveImageImageSourceSettings::InstanceMap,
    };
    let result = SaveImage::from(settings);
    assert_eq!(result.name, "output");
    assert!(result.source == ImageSource::InstanceMap);
}

#[test]
fn stardist_settings_convert_and_clamp_thresholds() {
    let settings = StardistSettings {
        model_path: PathBuf::from("stardist.pt"),
        segmentation_class: SegmentationClass(3),
        probability_threshold: -0.5,
        nms_threshold: 2.0,
        piece_size: AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 99_999 },
        normalization: AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
            low: 2.0,
            high: 99.5,
        },
    };
    let result = Stardist::from(settings);
    assert_eq!(
        result.normalization,
        InputNormalization::Percentile {
            low: 2.0,
            high: 99.5
        }
    );
    assert_eq!(
        result.piece_size,
        PieceSize::Fixed { side: 99_999 },
        "clamped where used"
    );
    assert_eq!(result.model_path, PathBuf::from("stardist.pt"));
    assert_eq!(result.segmentation_class, SegmentationClass(3));
    assert_eq!(result.probability_threshold, 0.0);
    assert_eq!(result.nms_threshold, 1.0);
}

#[test]
fn structure_tensor_settings_convert_all_fields() {
    let settings = StructureTensorSettings {
        mode: FiltersStructureTensorTensorModeSettings::Coherence,
        kernel_size: 3,
        sigma: 1.5,
    };
    let result = StructureTensor::from(settings);
    assert!(matches!(result.mode, TensorMode::Coherence));
    assert_eq!(result.kernel_size, 3);
    assert_eq!(result.sigma, 1.5);
}

#[test]
fn threshold_settings_convert_vector_of_entries() {
    let settings = ThresholdSettings {
        id: String::new(),
        thresholds: vec![
            ThresholdEntrySettings {
                method: SegmentationThresholdThresholdMethodSettings::Otsu {
                    classes: SegmentationThresholdOtsuClassesSettings::Two,
                },
                ..Default::default()
            },
            ThresholdEntrySettings {
                method: SegmentationThresholdThresholdMethodSettings::Manual,
                ..Default::default()
            },
        ],
    };
    let result = Threshold::from(settings);
    assert_eq!(result.thresholds.len(), 2);
    assert!(matches!(
        result.thresholds[0].method,
        ThresholdMethod::Otsu {
            classes: OtsuClasses::Two
        }
    ));
    assert!(matches!(
        result.thresholds[1].method,
        ThresholdMethod::Manual
    ));
}

#[test]
fn threshold_entry_settings_convert_and_clamp_thresholds() {
    let settings = ThresholdEntrySettings {
        method: SegmentationThresholdThresholdMethodSettings::Manual,
        min_threshold: -10.0,
        max_threshold: 999999.0,
        unit: PixelUnits::Percent,
        segmentation_class: SegmentationClass(6),
        value_source: SegmentationThresholdThresholdValueSourceSettings::ActualImage,
    };
    let result = ThresholdEntry::from(settings);
    assert!(matches!(result.method, ThresholdMethod::Manual));
    assert_eq!(result.min_threshold, 0.0);
    assert_eq!(result.max_threshold, 65535.0);
    assert_eq!(result.unit, PixelUnits::Percent);
    assert_eq!(result.segmentation_class, SegmentationClass(6));
}

#[test]
fn transform_objects_settings_convert_all_fields() {
    let settings = TransformObjectsSettings {
        function: ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { scale: 1.2 },
        input_class: ObjectClass::Global(1),
        output_class: ObjectClass::Global(2),
    };
    let result = TransformObjects::from(settings);
    match result.function {
        TransformFunction::FittingEllipse { scale } => assert_eq!(scale, 1.2),
        _ => panic!("expected FittingEllipse variant"),
    }
    assert_eq!(result.input_class, ObjectClass::Global(1));
    assert_eq!(result.output_class, ObjectClass::Global(2));
}

#[test]
fn unet_settings_convert_and_clamp_probability_threshold() {
    let settings = UNetSettings {
        model_path: PathBuf::from("unet.pt"),
        segmentation_class: SegmentationClass(2),
        probability_threshold: 3.0,
        output_mode: AiSegmentationUnetUNetOutputModeSettings::IndependentChannels,
        foreground_channel: 1,
        boundary_channel: 0,
        boundary_threshold: -1.0,
        piece_size: AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 100 },
        normalization: AiSegmentationInputNormalizationInputNormalizationSettings::Off,
    };
    let result = UNet::from(settings);
    assert_eq!(result.normalization, InputNormalization::Off);
    assert_eq!(
        result.piece_size,
        PieceSize::Fixed { side: 100 },
        "clamped where used"
    );
    assert_eq!(result.model_path, PathBuf::from("unet.pt"));
    assert_eq!(result.segmentation_class, SegmentationClass(2));
    assert_eq!(result.probability_threshold, 1.0);
    assert!(matches!(
        result.output_mode,
        UNetOutputMode::IndependentChannels
    ));
    assert_eq!(result.foreground_channel, 1);
    assert_eq!(result.boundary_channel, 0);
    assert_eq!(result.boundary_threshold, 0.0);
}

#[test]
fn voronoi_settings_convert_all_fields() {
    let settings = VoronoiSettings {
        centers: ObjectClass::Global(1),
        center_filter_classes: vec![ObjectClass::Global(2)],
        mask: ObjectClass::Global(3),
        mask_filter_classes: vec![ObjectClass::Global(4)],
        output_class: ObjectClass::Global(5),
        unit: SizeUnits::Pixels,
        max_radius: 50.0,
        exclude_areas_at_the_edges: true,
        exclude_areas_with_no_center: true,
    };
    let result = Voronoi::from(settings);
    assert_eq!(result.centers, ObjectClass::Global(1));
    assert_eq!(result.center_filter_classes, vec![ObjectClass::Global(2)]);
    assert_eq!(result.mask, ObjectClass::Global(3));
    assert_eq!(result.mask_filter_classes, vec![ObjectClass::Global(4)]);
    assert_eq!(result.output_class, ObjectClass::Global(5));
    assert_eq!(result.unit, SizeUnits::Pixels);
    assert_eq!(result.max_radius, 50.0);
    assert!(result.exclude_areas_at_the_edges);
    assert!(result.exclude_areas_with_no_center);
}

#[test]
fn watershed_settings_convert_and_clamp_tolerance_and_sigma() {
    let settings = WatershedSettings {
        maximum_finder_tolerance: 0.0,
        smoothing_sigma: 999.0,
        min_object_size: 30,
        seed_source: SegmentationWatershedSeedSourceSettings::DistanceMap,
    };
    let result = Watershed::from(settings);
    assert_eq!(result.maximum_finder_tolerance, 0.1);
    assert_eq!(result.smoothing_sigma, 10.0);
    assert_eq!(result.min_object_size, 30);
}

#[test]
fn watershed_settings_clamp_tolerance_to_max() {
    let settings = WatershedSettings {
        maximum_finder_tolerance: 999.0,
        ..Default::default()
    };
    let result = Watershed::from(settings);
    assert_eq!(result.maximum_finder_tolerance, 20.0);
}

#[test]
fn weighted_deviation_settings_convert_all_fields() {
    let settings = WeightedDeviationSettings {
        kernel_size: 9,
        sigma: 3.0,
    };
    let result = WeightedDeviation::from(settings);
    assert_eq!(result.kernel_size, 9);
    assert_eq!(result.sigma, 3.0);
}

// ---- into_algorithm dispatch --------------------------------------------

#[test]
fn into_algorithm_blur_dispatches_to_blur_algorithm() {
    let result = into_algorithm(PipelineCommand::Blur(BlurSettings { kernel_size: 3 }))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Blur");
}

#[test]
fn into_algorithm_watershed_dispatches_to_watershed_algorithm() {
    let result = into_algorithm(PipelineCommand::Watershed(WatershedSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Watershed");
}

#[test]
fn into_algorithm_classify_objects_dispatches_to_classify_objects_algorithm() {
    let result = into_algorithm(PipelineCommand::ClassifyObjects(
        ClassifyObjectsSettings::default(),
    ))
    .expect("conversion should not fail");
    assert_eq!(result.name(), "Classify Objects");
}

#[test]
fn into_algorithm_threshold_dispatches_to_threshold_algorithm() {
    let result = into_algorithm(PipelineCommand::Threshold(ThresholdSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Threshold");
}

#[test]
fn into_algorithm_cellpose_dispatches_to_cellpose_algorithm_when_ai_enabled() {
    let result = into_algorithm(PipelineCommand::Cellpose(CellposeSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Cellpose");
}

#[test]
fn into_algorithm_stardist_dispatches_to_stardist_algorithm_when_ai_enabled() {
    let result = into_algorithm(PipelineCommand::Stardist(StardistSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Stardist");
}

#[test]
fn into_algorithm_unet_dispatches_to_unet_algorithm_when_ai_enabled() {
    let result = into_algorithm(PipelineCommand::UNet(UNetSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "UNet");
}

#[test]
fn into_algorithm_voronoi_dispatches_to_voronoi_algorithm() {
    let result = into_algorithm(PipelineCommand::Voronoi(VoronoiSettings::default()))
        .expect("conversion should not fail");
    assert_eq!(result.name(), "Voronoi");
}

#[test]
fn into_algorithm_dispatches_every_remaining_command_to_the_matching_algorithm() {
    // Table-driven so every `PipelineCommand` variant not already covered above
    // is checked against the exact `name()` its algorithm reports - several of
    // these deliberately don't match their settings type name 1:1 (e.g.
    // `ColorFilterCommand` -> "HsvColorFilter", `ConnectedComponents` ->
    // "Connected Components"), so a generic "does it convert" test wouldn't
    // catch a dispatch arm wired to the wrong algorithm.
    let cases: Vec<(PipelineCommand, &str)> = vec![
        (
            PipelineCommand::ColocalizeObjects(ColocalizeObjectsSettings::default()),
            "Colocalize Objects",
        ),
        (
            PipelineCommand::ColorFilterCommand(ColorFilterCommandSettings::default()),
            "HsvColorFilter",
        ),
        (
            PipelineCommand::ConnectedComponents(ConnectedComponentsSettings::default()),
            "Connected Components",
        ),
        (
            PipelineCommand::DistanceTransform(DistanceTransformSettings::default()),
            "Distance Transform",
        ),
        (
            PipelineCommand::EdgeDetectionCanny(EdgeDetectionCannySettings::default()),
            "Edge Detection Canny",
        ),
        (
            PipelineCommand::EdgeDetectionSobel(EdgeDetectionSobelSettings::default()),
            "Edge Detection Sobel",
        ),
        (
            PipelineCommand::EnhanceContrast(EnhanceContrastSettings::default()),
            "Enhance Contrast",
        ),
        (
            PipelineCommand::ExtractObjects(ExtractObjectsSettings::default()),
            "Extract Objects",
        ),
        (
            PipelineCommand::GaussianBlur(GaussianBlurSettings::default()),
            "Gaussian Blur",
        ),
        (
            PipelineCommand::Hessian(HessianSettings::default()),
            "Hessian",
        ),
        (
            PipelineCommand::ImageCache(ImageCacheSettings::default()),
            "Image Cache",
        ),
        (
            PipelineCommand::ImageMath(ImageMathSettings::default()),
            "Image Math",
        ),
        (
            PipelineCommand::IntensityTransformation(IntensityTransformationSettings::default()),
            "Intensity Transformation",
        ),
        (
            PipelineCommand::Laplacian(LaplacianSettings::default()),
            "Laplacian",
        ),
        (
            PipelineCommand::MedianSubtract(MedianSubtractSettings::default()),
            "Median Subtract",
        ),
        (
            PipelineCommand::MorphologicalCommand(MorphologicalCommandSettings::default()),
            "Morphological Transform",
        ),
        (
            PipelineCommand::ObjectMath(ObjectMathSettings::default()),
            "Object Math",
        ),
        (
            PipelineCommand::RankFilter(RankFilterSettings::default()),
            "Rank Filter",
        ),
        (
            PipelineCommand::RollingBall(RollingBallSettings::default()),
            "Rolling Ball",
        ),
        (
            PipelineCommand::SaveImage(SaveImageSettings::default()),
            "Save Image",
        ),
        (
            PipelineCommand::StructureTensor(StructureTensorSettings::default()),
            "Structure Tensor",
        ),
        (
            PipelineCommand::TransformObjects(TransformObjectsSettings::default()),
            "Transform Objects",
        ),
        (
            PipelineCommand::WeightedDeviation(WeightedDeviationSettings::default()),
            "Weighted Deviation",
        ),
    ];

    for (cmd, expected_name) in cases {
        let result = into_algorithm(cmd).unwrap_or_else(|e| {
            panic!("conversion for {expected_name} should not fail, got {e:?}")
        });
        assert_eq!(result.name(), expected_name);
    }
}

// ---- Citations ---------------------------------------------------

#[test]
fn every_command_cites_something() {
    // A command without its own method still cites EVAnalyzer
    // (`CitationMetadata::DANMAYR`), so the project citation export never
    // silently leaves a step out.
    use evanalyzer_cfg::settings::pipeline_command::{all_command_meta, default_command};
    let mut checked = 0;
    for meta in all_command_meta() {
        let command = default_command(meta.id).expect("every listed command has a default");
        let Ok(algo) = super::algos_from_config::into_pipeline_step(command) else {
            // Commands that need a trained model file can't be built from
            // their defaults.
            continue;
        };
        // The AI classifiers' method depends on the model file - see their `cite`.
        if ["AI Pixel Classifier", "AI Object Classifier"].contains(&meta.name) {
            assert!(algo.cite().is_empty(), "{} should cite nothing", meta.name);
        } else {
            assert!(!algo.cite().is_empty(), "{} has no citation", meta.name);
        }
        checked += 1;
    }
    assert!(
        checked + 3 >= all_command_meta().len(),
        "only {checked} commands could be built from their defaults"
    );
}

// ---- Remaining enum variants -------------------------------------

#[test]
fn ai_classify_match_handling_settings_convert_both_variants() {
    let add: AiClassifyMatchHandling =
        ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::AddOutputClassIfMatch.into();
    assert!(matches!(
        add,
        AiClassifyMatchHandling::AddOutputClassIfMatch
    ));
    let reclassify: AiClassifyMatchHandling =
        ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch.into();
    assert!(matches!(
        reclassify,
        AiClassifyMatchHandling::ReclassifyIfMatch
    ));
}

#[test]
fn illumination_correction_apply_and_correction_methods_convert_every_variant() {
    assert_eq!(
        ApplyMethod::from(FiltersIlluminationCorrectionApplyMethodSettings::Divide),
        ApplyMethod::Divide
    );
    assert_eq!(
        ApplyMethod::from(FiltersIlluminationCorrectionApplyMethodSettings::Subtract),
        ApplyMethod::Subtract
    );
    assert_eq!(
        CorrectionMethod::from(FiltersIlluminationCorrectionCorrectionMethodSettings::Regular),
        CorrectionMethod::Regular
    );
    assert_eq!(
        CorrectionMethod::from(FiltersIlluminationCorrectionCorrectionMethodSettings::Background),
        CorrectionMethod::Background
    );
}

#[test]
fn illumination_correction_smoothing_methods_convert_and_clamp_sigma() {
    assert_eq!(
        SmoothingMethod::from(FiltersIlluminationCorrectionSmoothingMethodSettings::None),
        SmoothingMethod::None
    );
    assert_eq!(
        SmoothingMethod::from(
            FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { sigma: 3.5 }
        ),
        SmoothingMethod::Gaussian { sigma: 3.5 }
    );
    assert_eq!(
        SmoothingMethod::from(
            FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { sigma: 100.0 }
        ),
        SmoothingMethod::Gaussian { sigma: 20.0 },
        "sigma above the schema range is clamped to its max"
    );
    assert_eq!(
        SmoothingMethod::from(
            FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { sigma: 0.0 }
        ),
        SmoothingMethod::Gaussian { sigma: 0.1 },
        "sigma below the schema range is clamped to its min"
    );
    assert_eq!(
        SmoothingMethod::from(
            FiltersIlluminationCorrectionSmoothingMethodSettings::Median { radius: 7 }
        ),
        SmoothingMethod::Median { radius: 7 }
    );
    assert_eq!(
        SmoothingMethod::from(FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial),
        SmoothingMethod::FitPolynomial
    );
}

#[test]
fn threshold_averaging_settings_convert_both_variants() {
    assert_eq!(
        Averaging::from(SegmentationThresholdAveragingSettings::Mean),
        Averaging::Mean
    );
    assert_eq!(
        Averaging::from(SegmentationThresholdAveragingSettings::Median),
        Averaging::Median
    );
}

#[test]
fn classify_match_handling_every_remaining_variant_converts() {
    use ObjectClassifyObjectsClassifyMatchHandlingSettings as S;
    let cases = [
        (S::AddOutputClassIfNotMatch, "AddOutputClassIfNotMatch"),
        (S::RemoveInputClassIfMatch, "RemoveInputClassIfMatch"),
        (S::RemoveInputClassIfNotMatch, "RemoveInputClassIfNotMatch"),
        (S::RemoveOutputClassIfMatch, "RemoveOutputClassIfMatch"),
        (
            S::RemoveOutputClassIfNotMatch,
            "RemoveOutputClassIfNotMatch",
        ),
        (S::RemoveAllClassesIfNotMatch, "RemoveAllClassesIfNotMatch"),
        (S::ReclassifyIfMatch, "ReclassifyIfMatch"),
    ];
    for (setting, name) in cases {
        let result = ClassifyMatchHandling::from(setting);
        let matched = match result {
            ClassifyMatchHandling::AddOutputClassIfNotMatch => "AddOutputClassIfNotMatch",
            ClassifyMatchHandling::RemoveInputClassIfMatch => "RemoveInputClassIfMatch",
            ClassifyMatchHandling::RemoveInputClassIfNotMatch => "RemoveInputClassIfNotMatch",
            ClassifyMatchHandling::RemoveOutputClassIfMatch => "RemoveOutputClassIfMatch",
            ClassifyMatchHandling::RemoveOutputClassIfNotMatch => "RemoveOutputClassIfNotMatch",
            ClassifyMatchHandling::RemoveAllClassesIfNotMatch => "RemoveAllClassesIfNotMatch",
            ClassifyMatchHandling::ReclassifyIfMatch => "ReclassifyIfMatch",
            _ => "other",
        };
        assert_eq!(matched, name);
    }
}

#[test]
fn coloc_multiplicity_settings_convert_every_variant_and_keep_multi_for_classes() {
    assert_eq!(
        ColocMultiplicity::from(ObjectColocObjectsColocMultiplicitySettings::OneToOne),
        ColocMultiplicity::OneToOne
    );
    assert_eq!(
        ColocMultiplicity::from(ObjectColocObjectsColocMultiplicitySettings::ManyToMany),
        ColocMultiplicity::ManyToMany
    );
    assert_eq!(
        ColocMultiplicity::from(ObjectColocObjectsColocMultiplicitySettings::MultiFor(vec![
            ObjectClass::Global(2),
            ObjectClass::Local(1),
        ])),
        ColocMultiplicity::MultiFor(vec![ObjectClass::Global(2), ObjectClass::Local(1)])
    );
}

#[test]
fn intensity_filter_settings_convert_metric_comparison_and_clamp_threshold() {
    use evanalyzer_cfg::core_types::ImageChannelIdx;
    let metrics = [
        ObjectClassifyObjectsIntensityMetricSettings::Avg,
        ObjectClassifyObjectsIntensityMetricSettings::Sum,
        ObjectClassifyObjectsIntensityMetricSettings::Min,
        ObjectClassifyObjectsIntensityMetricSettings::Max,
    ];
    for (i, metric) in metrics.into_iter().enumerate() {
        let comparison = if i % 2 == 0 {
            ObjectClassifyObjectsIntensityComparisonSettings::Above
        } else {
            ObjectClassifyObjectsIntensityComparisonSettings::Below
        };
        let filter = IntensityFilter::from(IntensityFilterSettings {
            channel: ImageChannelIdx(i as u32),
            metric,
            comparison,
            threshold: -5.0,
            unit: PixelUnits::Bit,
        });
        assert_eq!(filter.channel, ImageChannelIdx(i as u32));
        let metric_ok = matches!(
            (i, &filter.metric),
            (0, IntensityMetric::Avg)
                | (1, IntensityMetric::Sum)
                | (2, IntensityMetric::Min)
                | (3, IntensityMetric::Max)
        );
        assert!(metric_ok, "metric #{i} converted to the wrong variant");
        if i % 2 == 0 {
            assert!(matches!(filter.comparison, IntensityComparison::Above));
        } else {
            assert!(matches!(filter.comparison, IntensityComparison::Below));
        }
        assert_eq!(
            filter.threshold, 0.0,
            "a negative threshold is clamped to 0"
        );
        assert_eq!(filter.unit, PixelUnits::Bit);
    }
}

#[test]
fn operand_every_remaining_variant_converts() {
    use MathImageMathOperandSettings as S;
    let cases = [
        (S::Invert, Operand::Invert),
        (S::Add, Operand::Add),
        (S::Multiply, Operand::Multiply),
        (S::Divide, Operand::Divide),
        (S::And, Operand::And),
        (S::Or, Operand::Or),
        (S::Xor, Operand::Xor),
        (S::Min, Operand::Min),
        (S::Max, Operand::Max),
        (S::Average, Operand::Average),
    ];
    for (setting, expected) in cases {
        assert_eq!(Operand::from(setting), expected);
    }
}

#[test]
fn otsu_middle_class_settings_convert_both_variants() {
    assert_eq!(
        OtsuMiddleClass::from(SegmentationThresholdOtsuMiddleClassSettings::Foreground),
        OtsuMiddleClass::Foreground
    );
    assert_eq!(
        OtsuMiddleClass::from(SegmentationThresholdOtsuMiddleClassSettings::Background),
        OtsuMiddleClass::Background
    );
}

#[test]
fn rank_filter_type_min_and_max_settings_convert() {
    assert_eq!(
        RankFilterType::from(FiltersRankFilterRankFilterTypeSettings::Min),
        RankFilterType::Min
    );
    assert_eq!(
        RankFilterType::from(FiltersRankFilterRankFilterTypeSettings::Max),
        RankFilterType::Max
    );
}

#[test]
fn watershed_seed_source_settings_convert_both_variants() {
    assert!(
        SeedSource::from(SegmentationWatershedSeedSourceSettings::DistanceMap)
            == SeedSource::DistanceMap
    );
    assert!(
        SeedSource::from(SegmentationWatershedSeedSourceSettings::Intensity)
            == SeedSource::Intensity
    );
}

#[test]
fn threshold_method_every_remaining_variant_converts() {
    use SegmentationThresholdThresholdMethodSettings as S;
    let cases = [
        (S::Manual, ThresholdMethod::Manual),
        (S::Li, ThresholdMethod::Li),
        (S::MinError, ThresholdMethod::MinError),
        (S::MinErrorImageJ, ThresholdMethod::MinErrorImageJ),
        (S::Triangle, ThresholdMethod::Triangle),
        (S::Moments, ThresholdMethod::Moments),
        (S::Huang, ThresholdMethod::Huang),
        (S::Intermodes, ThresholdMethod::Intermodes),
        (S::IsoData, ThresholdMethod::IsoData),
        (S::MaxEntropy, ThresholdMethod::MaxEntropy),
        (S::Mean, ThresholdMethod::Mean),
        (S::Minimum, ThresholdMethod::Minimum),
        (S::Percentile, ThresholdMethod::Percentile),
        (S::RenyiEntropy, ThresholdMethod::RenyiEntropy),
        (S::Shanbhag, ThresholdMethod::Shanbhag),
    ];
    for (setting, expected) in cases {
        assert_eq!(ThresholdMethod::from(setting), expected);
    }
}

#[test]
fn threshold_method_robust_background_setting_carries_every_field() {
    let result = ThresholdMethod::from(
        SegmentationThresholdThresholdMethodSettings::RobustBackground {
            lower_outlier_fraction: 0.1,
            upper_outlier_fraction: 0.2,
            averaging_method: SegmentationThresholdAveragingSettings::Median,
            deviations_above_average: 3.0,
        },
    );
    assert_eq!(
        result,
        ThresholdMethod::RobustBackground {
            lower_outlier_fraction: 0.1,
            upper_outlier_fraction: 0.2,
            averaging_method: Averaging::Median,
            deviations_above_average: 3.0,
        }
    );
}

#[test]
fn threshold_value_source_settings_convert_every_variant() {
    use evanalyzer_cfg::core_types::MemoryId;
    assert_eq!(
        ThresholdValueSource::from(SegmentationThresholdThresholdValueSourceSettings::ActualImage),
        ThresholdValueSource::ActualImage
    );
    assert_eq!(
        ThresholdValueSource::from(SegmentationThresholdThresholdValueSourceSettings::RawImage),
        ThresholdValueSource::RawImage
    );
    assert_eq!(
        ThresholdValueSource::from(SegmentationThresholdThresholdValueSourceSettings::Memory(
            MemoryId::PipelineContext(3)
        )),
        ThresholdValueSource::Memory(MemoryId::PipelineContext(3))
    );
}

// ---- Remaining mapping structs (AI) ------------------------------

#[test]
fn classification_mapping_settings_convert_both_classes() {
    let mapping = ClassificationMapping::from(ClassificationMappingSettings {
        object_class: ObjectClass::Global(4),
        output_class: ObjectClass::Local(2),
    });
    assert_eq!(mapping.object_class, ObjectClass::Global(4));
    assert_eq!(mapping.output_class, ObjectClass::Local(2));
}

#[test]
fn segmentation_mapping_settings_convert_both_classes() {
    let mapping = SegmentationMapping::from(SegmentationMappingSettings {
        model_class: SegmentationClass(3),
        segmentation_class: SegmentationClass(7),
    });
    assert_eq!(mapping.model_class, SegmentationClass(3));
    assert_eq!(mapping.segmentation_class, SegmentationClass(7));
}

#[test]
fn ai_steps_saved_without_a_piece_size_get_auto() {
    let mut unet = serde_json::to_value(UNetSettings::default()).unwrap();
    unet.as_object_mut().unwrap().remove("pieceSize").unwrap();
    let unet: UNetSettings = serde_json::from_value(unet).unwrap();
    assert_eq!(
        unet.piece_size,
        AiSegmentationPieceSizePieceSizeSettings::Auto
    );
    let mut stardist = serde_json::to_value(StardistSettings::default()).unwrap();
    stardist
        .as_object_mut()
        .unwrap()
        .remove("pieceSize")
        .unwrap();
    let stardist: StardistSettings = serde_json::from_value(stardist).unwrap();
    assert_eq!(
        stardist.piece_size,
        AiSegmentationPieceSizePieceSizeSettings::Auto
    );
    let file =
        |value: &AiSegmentationPieceSizePieceSizeSettings| serde_json::to_value(value).unwrap();
    assert_eq!(
        file(&AiSegmentationPieceSizePieceSizeSettings::Auto),
        serde_json::json!({"type": "AUTO"})
    );
    assert_eq!(
        file(&AiSegmentationPieceSizePieceSizeSettings::Fixed { side: 1024 }),
        serde_json::json!({"type": "FIXED", "side": 1024})
    );
}

// ---- Enum conversions: every variant reaches its own ---------------

/// Each annotation use setting becomes the same annotation use.
#[test]
fn every_annotation_use_setting_converts_to_its_own_variant() {
    use ObjectLoadAnnotatedObjectsAnnotationUseSettings as S;
    assert!(matches!(
        AnnotationUse::from(S::OwnPlane),
        AnnotationUse::OwnPlane
    ));
    assert!(matches!(
        AnnotationUse::from(S::EveryPlane),
        AnnotationUse::EveryPlane
    ));
    assert!(matches!(
        AnnotationUse::from(S::EveryPlaneAndTimePoint),
        AnnotationUse::EveryPlaneAndTimePoint
    ));
}

/// Each z-projection setting of Load Image Channel becomes the same
/// projection.
#[test]
fn every_channel_z_projection_setting_converts_to_its_own_variant() {
    use MathLoadChannelChannelZProjectionSettings as S;
    assert!(matches!(
        ChannelZProjection::from(S::Auto),
        ChannelZProjection::Auto
    ));
    assert!(matches!(
        ChannelZProjection::from(S::None),
        ChannelZProjection::None
    ));
    assert!(matches!(
        ChannelZProjection::from(S::MaxIntensity),
        ChannelZProjection::MaxIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::MinIntensity),
        ChannelZProjection::MinIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::AvgIntensity),
        ChannelZProjection::AvgIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::SumIntensity),
        ChannelZProjection::SumIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::TakeTheMiddle),
        ChannelZProjection::TakeTheMiddle
    ));
}

/// Each Costes setting becomes the same Costes method.
#[test]
fn every_costes_method_setting_converts_to_its_own_variant() {
    use MeasureColocalizationCostesMethodSettings as S;
    assert!(matches!(CostesMethod::from(S::Off), CostesMethod::Off));
    assert!(matches!(
        CostesMethod::from(S::Faster),
        CostesMethod::Faster
    ));
    assert!(matches!(CostesMethod::from(S::Fast), CostesMethod::Fast));
    assert!(matches!(
        CostesMethod::from(S::Accurate),
        CostesMethod::Accurate
    ));
}

/// Exclude Image's "when" and rule comparison settings convert one to one.
#[test]
fn exclude_image_settings_convert_to_their_own_variants() {
    assert!(matches!(
        ExcludeWhen::from(MeasureExcludeImageExcludeWhenSettings::AnyRule),
        ExcludeWhen::AnyRule
    ));
    assert!(matches!(
        ExcludeWhen::from(MeasureExcludeImageExcludeWhenSettings::AllRules),
        ExcludeWhen::AllRules
    ));
    assert!(matches!(
        RuleComparison::from(MeasureExcludeImageRuleComparisonSettings::Below),
        RuleComparison::Below
    ));
    assert!(matches!(
        RuleComparison::from(MeasureExcludeImageRuleComparisonSettings::Above),
        RuleComparison::Above
    ));
}

/// Small choices convert one to one: line polarity, maxima cutoff,
/// relate rule, texture directions.
#[test]
fn two_way_settings_convert_to_their_own_variants() {
    assert!(matches!(
        LinePolarity::from(FiltersVesselnessLinePolaritySettings::Bright),
        LinePolarity::Bright
    ));
    assert!(matches!(
        LinePolarity::from(FiltersVesselnessLinePolaritySettings::Dark),
        LinePolarity::Dark
    ));
    assert!(matches!(
        MaximaCutoff::from(SegmentationFindMaximaMaximaCutoffSettings::Manual),
        MaximaCutoff::Manual
    ));
    assert!(matches!(
        MaximaCutoff::from(SegmentationFindMaximaMaximaCutoffSettings::Otsu),
        MaximaCutoff::Otsu
    ));
    assert!(matches!(
        MaximaCutoff::from(SegmentationFindMaximaMaximaCutoffSettings::Noise { noise_factor: 4.5 }),
        MaximaCutoff::Noise { noise_factor: 4.5 }
    ));
    assert!(matches!(
        RelateRule::from(ObjectRelateObjectsRelateRuleSettings::CentreInside),
        RelateRule::CentreInside
    ));
    assert!(matches!(
        RelateRule::from(ObjectRelateObjectsRelateRuleSettings::LargestOverlap),
        RelateRule::LargestOverlap
    ));
    assert!(matches!(
        TextureDirections::from(MeasureTextureTextureDirectionsSettings::Mean),
        TextureDirections::Mean
    ));
    assert!(matches!(
        TextureDirections::from(MeasureTextureTextureDirectionsSettings::Each),
        TextureDirections::Each
    ));
}

/// Each neighbour method setting becomes the same method.
#[test]
fn every_neighbor_method_setting_converts_to_its_own_variant() {
    use MeasureObjectNeighborsNeighborMethodSettings as S;
    assert!(matches!(
        NeighborMethod::from(S::ExpandUntilAdjacent),
        NeighborMethod::ExpandUntilAdjacent
    ));
    assert!(matches!(
        NeighborMethod::from(S::Adjacent),
        NeighborMethod::Adjacent
    ));
    assert!(matches!(
        NeighborMethod::from(S::WithinDistance),
        NeighborMethod::WithinDistance
    ));
}

/// Each stain output setting becomes the same stain.
#[test]
fn every_stain_output_setting_converts_to_its_own_variant() {
    use FiltersColorDeconvolutionStainOutputSettings as S;
    assert!(matches!(StainOutput::from(S::Stain1), StainOutput::Stain1));
    assert!(matches!(StainOutput::from(S::Stain2), StainOutput::Stain2));
    assert!(matches!(StainOutput::from(S::Stain3), StainOutput::Stain3));
}

/// The built-in stain vectors convert one to one; custom vectors keep
/// their values, each clamped to 0-1 (a stain's optical density share).
#[test]
fn stain_vector_settings_convert_and_custom_values_are_clamped_to_0_1() {
    use FiltersColorDeconvolutionStainVectorsSettings as S;
    assert!(matches!(StainVectors::from(S::HDab), StainVectors::HDab));
    assert!(matches!(StainVectors::from(S::HE), StainVectors::HE));
    assert!(matches!(StainVectors::from(S::HEDab), StainVectors::HEDab));
    let custom = StainVectors::from(S::Custom {
        stain_1_red: 0.25,
        stain_1_green: -0.5,
        stain_1_blue: 1.5,
        stain_2_red: 0.0,
        stain_2_green: 1.0,
        stain_2_blue: 0.75,
        stain_3_red: 2.0,
        stain_3_green: 0.1,
        stain_3_blue: -3.0,
    });
    let StainVectors::Custom {
        stain_1_red,
        stain_1_green,
        stain_1_blue,
        stain_2_red,
        stain_2_green,
        stain_2_blue,
        stain_3_red,
        stain_3_green,
        stain_3_blue,
    } = custom
    else {
        panic!("expected Custom");
    };
    assert_eq!([stain_1_red, stain_1_green, stain_1_blue], [0.25, 0.0, 1.0]);
    assert_eq!([stain_2_red, stain_2_green, stain_2_blue], [0.0, 1.0, 0.75]);
    assert_eq!([stain_3_red, stain_3_green, stain_3_blue], [1.0, 0.1, 0.0]);
}

/// Expand without overlap keeps its margin (clamped to 0-65535 px, in nm to
/// 1000 times as much) and unit.
#[test]
fn transform_function_expand_without_overlap_setting_converts_and_clamps_margin() {
    use SizeUnits::{MicroMeter, NanoMeter, Pixels};
    for (given, unit, expected) in [
        (3.0, NanoMeter, 3.0),
        (-1.0, NanoMeter, 0.0),
        (70_000.0, NanoMeter, 70_000.0),
        (70_000_000.0, NanoMeter, 65_535_000.0),
        (70_000.0, Pixels, 65_535.0),
        (70_000.0, MicroMeter, 65_535.0),
    ] {
        let settings = ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap {
            margin: given,
            unit,
        };
        match TransformFunction::from(settings) {
            TransformFunction::ExpandWithoutOverlap { margin, unit: kept } => {
                assert_eq!(margin, expected, "{given} {unit:?}");
                assert_eq!(kept, unit);
            }
            _ => panic!("expected ExpandWithoutOverlap"),
        }
    }
}

// ---- Enum conversions: variants and clamps not covered above ------

#[test]
fn alignment_fixed_clamps_shift_to_plus_minus_100() {
    let a: Alignment = MathSubtractReferenceChannelAlignmentSettings::Fixed {
        dx: 250.0,
        dy: -0.5,
    }
    .into();
    assert!(matches!(a, Alignment::Fixed { dx, dy } if dx == 100.0 && dy == -0.5));
    let a: Alignment =
        MathSubtractReferenceChannelAlignmentSettings::Fixed { dx: -1e6, dy: 1e6 }.into();
    assert!(matches!(a, Alignment::Fixed { dx, dy } if dx == -100.0 && dy == 100.0));
}

#[test]
fn background_rolling_ball_clamps_radius_and_none_converts() {
    let b: Background =
        MathSubtractReferenceChannelBackgroundSettings::RollingBall { radius: 0.1 }.into();
    assert!(matches!(b, Background::RollingBall { radius } if radius == 1.0));
    let b: Background =
        MathSubtractReferenceChannelBackgroundSettings::RollingBall { radius: 500.0 }.into();
    assert!(matches!(b, Background::RollingBall { radius } if radius == 200.0));
    let b: Background = MathSubtractReferenceChannelBackgroundSettings::None.into();
    assert!(matches!(b, Background::None));
}

#[test]
fn camera_offset_manual_clamps_both_offsets_to_16_bit() {
    let c: CameraOffset = MathSubtractReferenceChannelCameraOffsetSettings::Manual {
        target: -5.0,
        reference: 70_000.0,
    }
    .into();
    assert!(matches!(
        c,
        CameraOffset::Manual { target, reference } if target == 0.0 && reference == 65535.0
    ));
    let c: CameraOffset = MathSubtractReferenceChannelCameraOffsetSettings::Manual {
        target: 100.0,
        reference: 99.5,
    }
    .into();
    assert!(matches!(
        c,
        CameraOffset::Manual { target, reference } if target == 100.0 && reference == 99.5
    ));
}

#[test]
fn estimation_scope_tile_and_image_convert() {
    let s: EstimationScope = MathSubtractReferenceChannelEstimationScopeSettings::Tile.into();
    assert!(matches!(s, EstimationScope::Tile));
    let s: EstimationScope = MathSubtractReferenceChannelEstimationScopeSettings::Image.into();
    assert!(matches!(s, EstimationScope::Image));
}

#[test]
fn factor_fixed_and_exposure_ratio_clamp_their_values() {
    let f: Factor = MathSubtractReferenceChannelFactorSettings::Fixed { factor: 5000.0 }.into();
    assert!(matches!(f, Factor::Fixed { factor } if factor == 1000.0));
    let f: Factor = MathSubtractReferenceChannelFactorSettings::Fixed { factor: -1.0 }.into();
    assert!(matches!(f, Factor::Fixed { factor } if factor == 0.0));
    let f: Factor = MathSubtractReferenceChannelFactorSettings::ExposureRatio {
        calibration: 2.0,
        exposure_target_ms: 0.0,
        exposure_reference_ms: 2e6,
    }
    .into();
    assert!(matches!(
        f,
        Factor::ExposureRatio { calibration, exposure_target_ms, exposure_reference_ms }
            if calibration == 2.0
                && exposure_target_ms == 0.001
                && exposure_reference_ms == 1_000_000.0
    ));
}

#[test]
fn grayscale_method_every_channel_variant_converts() {
    use FiltersColorToGrayscaleGrayscaleMethodSettings as S;
    assert!(matches!(
        GrayscaleMethod::from(S::Red),
        GrayscaleMethod::Red
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Green),
        GrayscaleMethod::Green
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Blue),
        GrayscaleMethod::Blue
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Average),
        GrayscaleMethod::Average
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Maximum),
        GrayscaleMethod::Maximum
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Darkness),
        GrayscaleMethod::Darkness
    ));
    assert!(matches!(
        GrayscaleMethod::from(S::Brightness),
        GrayscaleMethod::Brightness
    ));
}

#[test]
fn growth_order_and_polarity_variants_convert() {
    assert!(matches!(
        GrowthOrder::from(ObjectGrowRegionsGrowthOrderSettings::Similarity),
        GrowthOrder::Similarity
    ));
    assert!(matches!(
        GrowthOrder::from(ObjectGrowRegionsGrowthOrderSettings::Intensity),
        GrowthOrder::Intensity
    ));
    assert!(matches!(
        Polarity::from(ObjectGrowRegionsPolaritySettings::Dark),
        Polarity::Dark
    ));
    assert!(matches!(
        Polarity::from(ObjectGrowRegionsPolaritySettings::Bright),
        Polarity::Bright
    ));
}

#[test]
fn interpolation_and_padding_every_variant_converts() {
    use SpatialTransformTranslateImageInterpolationSettings as I;
    use SpatialTransformTranslateImagePaddingSettings as P;
    assert!(matches!(
        Interpolation::from(I::Nearest),
        Interpolation::Nearest
    ));
    assert!(matches!(
        Interpolation::from(I::Linear),
        Interpolation::Linear
    ));
    assert!(matches!(
        Interpolation::from(I::Cubic),
        Interpolation::Cubic
    ));
    assert!(matches!(Padding::from(P::Replicate), Padding::Replicate));
    assert!(matches!(Padding::from(P::Reflect), Padding::Reflect));
    assert!(matches!(Padding::from(P::Constant), Padding::Constant));
}

#[test]
fn kernel_shapes_remaining_variants_convert() {
    use MorphologyMorphologicalTransformationKernelShapesSettings as S;
    assert!(matches!(KernelShapes::from(S::Disk), KernelShapes::Disk));
    assert!(matches!(
        KernelShapes::from(S::Rectangle),
        KernelShapes::Rectangle
    ));
    assert!(matches!(
        KernelShapes::from(S::Diamond),
        KernelShapes::Diamond
    ));
    assert!(matches!(
        KernelShapes::from(S::Octagon),
        KernelShapes::Octagon
    ));
    assert!(matches!(KernelShapes::from(S::Star), KernelShapes::Star));
    assert!(matches!(
        KernelShapes::from(S::LineHorizontal),
        KernelShapes::LineHorizontal
    ));
    assert!(matches!(
        KernelShapes::from(S::LineVertical),
        KernelShapes::LineVertical
    ));
    assert!(matches!(
        KernelShapes::from(S::LineDiagonal45),
        KernelShapes::LineDiagonal45
    ));
    assert!(matches!(
        KernelShapes::from(S::LineDiagonal135),
        KernelShapes::LineDiagonal135
    ));
}

#[test]
fn meeting_merge_clamps_valley_to_unit_range() {
    let m: Meeting = ObjectGrowRegionsMeetingSettings::Merge { max_valley: 3.0 }.into();
    assert!(matches!(m, Meeting::Merge { max_valley } if max_valley == 1.0));
    let m: Meeting = ObjectGrowRegionsMeetingSettings::Merge { max_valley: -3.0 }.into();
    assert!(matches!(m, Meeting::Merge { max_valley } if max_valley == 0.0));
    let m: Meeting = ObjectGrowRegionsMeetingSettings::Overlap.into();
    assert!(matches!(m, Meeting::Overlap));
    let m: Meeting = ObjectGrowRegionsMeetingSettings::Separate.into();
    assert!(matches!(m, Meeting::Separate));
}

#[test]
fn morph_ops_gradient_and_top_hats_convert() {
    use MorphologyMorphologicalTransformationMorphOpsSettings as S;
    assert!(matches!(MorphOps::from(S::Gradient), MorphOps::Gradient));
    assert!(matches!(
        MorphOps::from(S::WhiteTopHat),
        MorphOps::WhiteTopHat
    ));
    assert!(matches!(
        MorphOps::from(S::BlackTopHat),
        MorphOps::BlackTopHat
    ));
}

#[test]
fn output_image_every_variant_converts() {
    use MathSubtractReferenceChannelOutputImageSettings as S;
    assert!(matches!(
        OutputImage::from(S::Residual),
        OutputImage::Residual
    ));
    assert!(matches!(
        OutputImage::from(S::ScaledReference),
        OutputImage::ScaledReference
    ));
    assert!(matches!(
        OutputImage::from(S::Significance),
        OutputImage::Significance
    ));
}

#[test]
fn saturation_manual_clamps_level_and_off_converts() {
    use MathSubtractReferenceChannelSaturationSettings as S;
    assert!(matches!(
        Saturation::from(S::Manual { level: -2.0 }),
        Saturation::Manual { level } if level == 0.0
    ));
    assert!(matches!(
        Saturation::from(S::Manual { level: 4000.0 }),
        Saturation::Manual { level } if level == 4000.0
    ));
    assert!(matches!(Saturation::from(S::Off), Saturation::Off));
    assert!(matches!(Saturation::from(S::Auto), Saturation::Auto));
}

#[test]
fn sharpness_and_shift_interpolation_variants_convert() {
    let s: Sharpness =
        MathSubtractReferenceChannelSharpnessSettings::Auto { max_sigma: 0.0 }.into();
    assert!(matches!(s, Sharpness::Auto { max_sigma } if max_sigma == 0.5));
    let s: Sharpness =
        MathSubtractReferenceChannelSharpnessSettings::Auto { max_sigma: 99.0 }.into();
    assert!(matches!(s, Sharpness::Auto { max_sigma } if max_sigma == 20.0));
    let s: Sharpness = MathSubtractReferenceChannelSharpnessSettings::Manual.into();
    assert!(matches!(s, Sharpness::Manual));
    assert!(matches!(
        ShiftInterpolation::from(MathSubtractReferenceChannelShiftInterpolationSettings::Linear),
        ShiftInterpolation::Linear
    ));
    assert!(matches!(
        ShiftInterpolation::from(MathSubtractReferenceChannelShiftInterpolationSettings::Cubic),
        ShiftInterpolation::Cubic
    ));
}

#[test]
fn smoothing_gaussian_clamps_sigma_per_unit() {
    use SizeUnits::{NanoMeter, Pixels};
    for (sigma, unit, expected) in [
        (0.0, Pixels, 0.1),
        (500.0, Pixels, 100.0),
        (500.0, NanoMeter, 500.0),
        (2.5, Pixels, 2.5),
    ] {
        let s: Smoothing = ObjectGrowRegionsSmoothingSettings::Gaussian { sigma, unit }.into();
        match s {
            Smoothing::Gaussian {
                sigma: got,
                unit: kept,
            } => {
                assert_eq!(got, expected, "{sigma} {unit:?}");
                assert_eq!(kept, unit);
            }
            _ => panic!("expected Gaussian"),
        }
    }
    assert!(matches!(
        Smoothing::from(ObjectGrowRegionsSmoothingSettings::None),
        Smoothing::None
    ));
}

#[test]
fn stop_rule_every_variant_clamps_its_value() {
    use ObjectGrowRegionsStopRuleSettings as S;
    assert!(matches!(
        StopRule::from(S::Relative { fraction: 1.5 }),
        StopRule::Relative { fraction } if fraction == 1.0
    ));
    match StopRule::from(S::Tolerance {
        tolerance: 1e6,
        unit: PixelUnits::Percent,
    }) {
        StopRule::Tolerance { tolerance, unit } => {
            assert_eq!(tolerance, 65535.0);
            assert_eq!(unit, PixelUnits::Percent);
        }
        _ => panic!("expected Tolerance"),
    }
    match StopRule::from(S::Threshold {
        level: -4.0,
        unit: PixelUnits::Relative,
    }) {
        StopRule::Threshold { level, unit } => {
            assert_eq!(level, 0.0);
            assert_eq!(unit, PixelUnits::Relative);
        }
        _ => panic!("expected Threshold"),
    }
    assert!(matches!(
        StopRule::from(S::Noise { noise_factor: 300.0 }),
        StopRule::Noise { noise_factor } if noise_factor == 100.0
    ));
}

#[test]
fn channel_carrying_variants_keep_their_channel() {
    use evanalyzer_cfg::core_types::ImageChannelIdx;
    assert!(matches!(
        SplitPlacement::from(ObjectTransformObjectsSplitPlacementSettings::Even),
        SplitPlacement::Even
    ));
    assert!(matches!(
        SpotReference::from(AiSegmentationSpotnetSpotReferenceSettings::Channel {
            channel: ImageChannelIdx(3)
        }),
        SpotReference::Channel { channel } if channel == ImageChannelIdx(3)
    ));
    assert!(matches!(
        SpotReference::from(AiSegmentationSpotnetSpotReferenceSettings::None),
        SpotReference::None
    ));
    assert!(matches!(
        TargetSource::from(MathSubtractReferenceChannelTargetSourceSettings::Channel {
            channel: ImageChannelIdx(4)
        }),
        TargetSource::Channel { channel } if channel == ImageChannelIdx(4)
    ));
    assert!(matches!(
        TargetSource::from(MathSubtractReferenceChannelTargetSourceSettings::CurrentImage),
        TargetSource::CurrentImage
    ));
}

#[test]
fn wavelet_noise_and_output_variants_convert() {
    assert!(matches!(
        WaveletNoise::from(FiltersWaveletSpotsWaveletNoiseSettings::FinestLevel),
        WaveletNoise::FinestLevel
    ));
    assert!(matches!(
        WaveletNoise::from(FiltersWaveletSpotsWaveletNoiseSettings::PerLevel),
        WaveletNoise::PerLevel
    ));
    assert!(matches!(
        WaveletOutput::from(FiltersWaveletSpotsWaveletOutputSettings::Intensity),
        WaveletOutput::Intensity
    ));
    assert!(matches!(
        WaveletOutput::from(FiltersWaveletSpotsWaveletOutputSettings::Product),
        WaveletOutput::Product
    ));
}

#[test]
fn channel_z_projection_every_variant_converts() {
    use MathLoadChannelChannelZProjectionSettings as S;
    assert!(matches!(
        ChannelZProjection::from(S::Auto),
        ChannelZProjection::Auto
    ));
    assert!(matches!(
        ChannelZProjection::from(S::None),
        ChannelZProjection::None
    ));
    assert!(matches!(
        ChannelZProjection::from(S::MaxIntensity),
        ChannelZProjection::MaxIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::MinIntensity),
        ChannelZProjection::MinIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::AvgIntensity),
        ChannelZProjection::AvgIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::SumIntensity),
        ChannelZProjection::SumIntensity
    ));
    assert!(matches!(
        ChannelZProjection::from(S::TakeTheMiddle),
        ChannelZProjection::TakeTheMiddle
    ));
}
