// Copyright 2026 Joachim Danmayr.
// Licensed under the PolyForm Noncommercial License 1.0.0.

// @generated - do not edit by hand
use crate::algos::*;
#[allow(unused_imports)]
use crate::dataset::*;
use evanalyzer_cfg::settings::pipeline_command_settings::*;

// ============ ENUM FROM IMPLS ============

impl From<ObjectAiObjectClassifierAiClassifyMatchHandlingSettings> for AiClassifyMatchHandling {
    fn from(_s: ObjectAiObjectClassifierAiClassifyMatchHandlingSettings) -> Self {
        match _s {
            ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::AddOutputClassIfMatch => {
                AiClassifyMatchHandling::AddOutputClassIfMatch
            }
            ObjectAiObjectClassifierAiClassifyMatchHandlingSettings::ReclassifyIfMatch => {
                AiClassifyMatchHandling::ReclassifyIfMatch
            }
        }
    }
}

impl From<MathSubtractReferenceChannelAlignmentSettings> for Alignment {
    fn from(_s: MathSubtractReferenceChannelAlignmentSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelAlignmentSettings::Auto {
                max_shift,
                min_quality,
                fallback_dx,
                fallback_dy,
            } => Alignment::Auto {
                max_shift: max_shift.clamp(0.0, 100.0),
                min_quality: min_quality.clamp(0.0, 1.0),
                fallback_dx: fallback_dx.clamp(-100.0, 100.0),
                fallback_dy: fallback_dy.clamp(-100.0, 100.0),
            },
            MathSubtractReferenceChannelAlignmentSettings::Fixed { dx, dy } => Alignment::Fixed {
                dx: dx.clamp(-100.0, 100.0),
                dy: dy.clamp(-100.0, 100.0),
            },
            MathSubtractReferenceChannelAlignmentSettings::None => Alignment::None,
        }
    }
}

impl From<ObjectLoadAnnotatedObjectsAnnotationUseSettings> for AnnotationUse {
    fn from(_s: ObjectLoadAnnotatedObjectsAnnotationUseSettings) -> Self {
        match _s {
            ObjectLoadAnnotatedObjectsAnnotationUseSettings::OwnPlane => AnnotationUse::OwnPlane,
            ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlane => {
                AnnotationUse::EveryPlane
            }
            ObjectLoadAnnotatedObjectsAnnotationUseSettings::EveryPlaneAndTimePoint => {
                AnnotationUse::EveryPlaneAndTimePoint
            }
        }
    }
}

impl From<FiltersIlluminationCorrectionApplyMethodSettings> for ApplyMethod {
    fn from(_s: FiltersIlluminationCorrectionApplyMethodSettings) -> Self {
        match _s {
            FiltersIlluminationCorrectionApplyMethodSettings::Divide => ApplyMethod::Divide,
            FiltersIlluminationCorrectionApplyMethodSettings::Subtract => ApplyMethod::Subtract,
        }
    }
}

impl From<SegmentationThresholdAveragingSettings> for Averaging {
    fn from(_s: SegmentationThresholdAveragingSettings) -> Self {
        match _s {
            SegmentationThresholdAveragingSettings::Mean => Averaging::Mean,
            SegmentationThresholdAveragingSettings::Median => Averaging::Median,
        }
    }
}

impl From<MathSubtractReferenceChannelBackgroundSettings> for Background {
    fn from(_s: MathSubtractReferenceChannelBackgroundSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelBackgroundSettings::Median { radius } => {
                Background::Median {
                    radius: radius.clamp(1.0, 200.0),
                }
            }
            MathSubtractReferenceChannelBackgroundSettings::RollingBall { radius } => {
                Background::RollingBall {
                    radius: radius.clamp(1.0, 200.0),
                }
            }
            MathSubtractReferenceChannelBackgroundSettings::None => Background::None,
        }
    }
}

impl From<FiltersRollingBallBallTypeSettings> for BallType {
    fn from(_s: FiltersRollingBallBallTypeSettings) -> Self {
        match _s {
            FiltersRollingBallBallTypeSettings::Ball => BallType::Ball,
            FiltersRollingBallBallTypeSettings::Paraboloid => BallType::Paraboloid,
        }
    }
}

impl From<MathSubtractReferenceChannelCameraOffsetSettings> for CameraOffset {
    fn from(_s: MathSubtractReferenceChannelCameraOffsetSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelCameraOffsetSettings::None => CameraOffset::None,
            MathSubtractReferenceChannelCameraOffsetSettings::Manual { target, reference } => {
                CameraOffset::Manual {
                    target: target.clamp(0.0, 65535.0),
                    reference: reference.clamp(0.0, 65535.0),
                }
            }
        }
    }
}

impl From<MathLoadChannelChannelZProjectionSettings> for ChannelZProjection {
    fn from(_s: MathLoadChannelChannelZProjectionSettings) -> Self {
        match _s {
            MathLoadChannelChannelZProjectionSettings::Auto => ChannelZProjection::Auto,
            MathLoadChannelChannelZProjectionSettings::None => ChannelZProjection::None,
            MathLoadChannelChannelZProjectionSettings::MaxIntensity => {
                ChannelZProjection::MaxIntensity
            }
            MathLoadChannelChannelZProjectionSettings::MinIntensity => {
                ChannelZProjection::MinIntensity
            }
            MathLoadChannelChannelZProjectionSettings::AvgIntensity => {
                ChannelZProjection::AvgIntensity
            }
            MathLoadChannelChannelZProjectionSettings::SumIntensity => {
                ChannelZProjection::SumIntensity
            }
            MathLoadChannelChannelZProjectionSettings::TakeTheMiddle => {
                ChannelZProjection::TakeTheMiddle
            }
        }
    }
}

impl From<ObjectClassifyObjectsClassifyMatchHandlingSettings> for ClassifyMatchHandling {
    fn from(_s: ObjectClassifyObjectsClassifyMatchHandlingSettings) -> Self {
        match _s {
            ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfMatch => {
                ClassifyMatchHandling::AddOutputClassIfMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::AddOutputClassIfNotMatch => {
                ClassifyMatchHandling::AddOutputClassIfNotMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfMatch => {
                ClassifyMatchHandling::RemoveInputClassIfMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveInputClassIfNotMatch => {
                ClassifyMatchHandling::RemoveInputClassIfNotMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfMatch => {
                ClassifyMatchHandling::RemoveOutputClassIfMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveOutputClassIfNotMatch => {
                ClassifyMatchHandling::RemoveOutputClassIfNotMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfMatch => {
                ClassifyMatchHandling::RemoveAllClassesIfMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::RemoveAllClassesIfNotMatch => {
                ClassifyMatchHandling::RemoveAllClassesIfNotMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfMatch => {
                ClassifyMatchHandling::ReclassifyIfMatch
            }
            ObjectClassifyObjectsClassifyMatchHandlingSettings::ReclassifyIfNotMatch => {
                ClassifyMatchHandling::ReclassifyIfNotMatch
            }
        }
    }
}

impl From<ObjectColocObjectsColocMultiplicitySettings> for ColocMultiplicity {
    fn from(_s: ObjectColocObjectsColocMultiplicitySettings) -> Self {
        match _s {
            ObjectColocObjectsColocMultiplicitySettings::ManyToMany => {
                ColocMultiplicity::ManyToMany
            }
            ObjectColocObjectsColocMultiplicitySettings::OneToOne => ColocMultiplicity::OneToOne,
            ObjectColocObjectsColocMultiplicitySettings::MultiFor(v) => {
                ColocMultiplicity::MultiFor(v)
            }
        }
    }
}

impl From<FiltersIlluminationCorrectionCorrectionMethodSettings> for CorrectionMethod {
    fn from(_s: FiltersIlluminationCorrectionCorrectionMethodSettings) -> Self {
        match _s {
            FiltersIlluminationCorrectionCorrectionMethodSettings::Regular => {
                CorrectionMethod::Regular
            }
            FiltersIlluminationCorrectionCorrectionMethodSettings::Background => {
                CorrectionMethod::Background
            }
        }
    }
}

impl From<MeasureColocalizationCostesMethodSettings> for CostesMethod {
    fn from(_s: MeasureColocalizationCostesMethodSettings) -> Self {
        match _s {
            MeasureColocalizationCostesMethodSettings::Off => CostesMethod::Off,
            MeasureColocalizationCostesMethodSettings::Faster => CostesMethod::Faster,
            MeasureColocalizationCostesMethodSettings::Fast => CostesMethod::Fast,
            MeasureColocalizationCostesMethodSettings::Accurate => CostesMethod::Accurate,
        }
    }
}

impl From<MathSubtractReferenceChannelEstimationScopeSettings> for EstimationScope {
    fn from(_s: MathSubtractReferenceChannelEstimationScopeSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelEstimationScopeSettings::Image => EstimationScope::Image,
            MathSubtractReferenceChannelEstimationScopeSettings::Tile => EstimationScope::Tile,
        }
    }
}

impl From<MeasureExcludeImageExcludeWhenSettings> for ExcludeWhen {
    fn from(_s: MeasureExcludeImageExcludeWhenSettings) -> Self {
        match _s {
            MeasureExcludeImageExcludeWhenSettings::AnyRule => ExcludeWhen::AnyRule,
            MeasureExcludeImageExcludeWhenSettings::AllRules => ExcludeWhen::AllRules,
        }
    }
}

impl From<MathSubtractReferenceChannelFactorSettings> for Factor {
    fn from(_s: MathSubtractReferenceChannelFactorSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelFactorSettings::RobustFit {
                noise_factor,
                min_percentile,
                outlier_k,
                fit_offset,
                max_uncertainty,
                fallback,
                min_value,
                max_value,
            } => Factor::RobustFit {
                noise_factor: noise_factor.clamp(0.0, 100.0),
                min_percentile: min_percentile.clamp(0.0, 100.0),
                outlier_k: outlier_k.clamp(0.5, 100.0),
                fit_offset,
                max_uncertainty: max_uncertainty.clamp(0.01, 10.0),
                fallback: fallback.clamp(0.0, 1000.0),
                min_value: min_value.clamp(0.0, 1000.0),
                max_value: max_value.clamp(0.0, 1000.0),
            },
            MathSubtractReferenceChannelFactorSettings::Fixed { factor } => Factor::Fixed {
                factor: factor.clamp(0.0, 1000.0),
            },
            MathSubtractReferenceChannelFactorSettings::ExposureRatio {
                calibration,
                exposure_target_ms,
                exposure_reference_ms,
            } => Factor::ExposureRatio {
                calibration: calibration.clamp(0.0, 1000.0),
                exposure_target_ms: exposure_target_ms.clamp(0.001, 1000000.0),
                exposure_reference_ms: exposure_reference_ms.clamp(0.001, 1000000.0),
            },
        }
    }
}

impl From<FiltersColorToGrayscaleGrayscaleMethodSettings> for GrayscaleMethod {
    fn from(_s: FiltersColorToGrayscaleGrayscaleMethodSettings) -> Self {
        match _s {
            FiltersColorToGrayscaleGrayscaleMethodSettings::Brightness => {
                GrayscaleMethod::Brightness
            }
            FiltersColorToGrayscaleGrayscaleMethodSettings::Red => GrayscaleMethod::Red,
            FiltersColorToGrayscaleGrayscaleMethodSettings::Green => GrayscaleMethod::Green,
            FiltersColorToGrayscaleGrayscaleMethodSettings::Blue => GrayscaleMethod::Blue,
            FiltersColorToGrayscaleGrayscaleMethodSettings::Average => GrayscaleMethod::Average,
            FiltersColorToGrayscaleGrayscaleMethodSettings::Maximum => GrayscaleMethod::Maximum,
            FiltersColorToGrayscaleGrayscaleMethodSettings::Darkness => GrayscaleMethod::Darkness,
        }
    }
}

impl From<ObjectGrowRegionsGrowChannelSettings> for GrowChannel {
    fn from(_s: ObjectGrowRegionsGrowChannelSettings) -> Self {
        match _s {
            ObjectGrowRegionsGrowChannelSettings::PipelineStep => GrowChannel::PipelineStep,
            ObjectGrowRegionsGrowChannelSettings::ImageChannel(v) => GrowChannel::ImageChannel(v),
            ObjectGrowRegionsGrowChannelSettings::Memory(v) => GrowChannel::Memory(v),
        }
    }
}

impl From<ObjectGrowRegionsGrowthOrderSettings> for GrowthOrder {
    fn from(_s: ObjectGrowRegionsGrowthOrderSettings) -> Self {
        match _s {
            ObjectGrowRegionsGrowthOrderSettings::Intensity => GrowthOrder::Intensity,
            ObjectGrowRegionsGrowthOrderSettings::Similarity => GrowthOrder::Similarity,
        }
    }
}

impl From<FiltersHessianHessianModeSettings> for HessianMode {
    fn from(_s: FiltersHessianHessianModeSettings) -> Self {
        match _s {
            FiltersHessianHessianModeSettings::Determinant => HessianMode::Determinant,
            FiltersHessianHessianModeSettings::EigenvaluesX => HessianMode::EigenvaluesX,
            FiltersHessianHessianModeSettings::EigenvaluesY => HessianMode::EigenvaluesY,
        }
    }
}

impl From<MathImageCacheImageCacheModeSettings> for ImageCacheMode {
    fn from(_s: MathImageCacheImageCacheModeSettings) -> Self {
        match _s {
            MathImageCacheImageCacheModeSettings::Store => ImageCacheMode::Store,
            MathImageCacheImageCacheModeSettings::Load => ImageCacheMode::Load,
        }
    }
}

impl From<MathSaveImageImageSourceSettings> for ImageSource {
    fn from(_s: MathSaveImageImageSourceSettings) -> Self {
        match _s {
            MathSaveImageImageSourceSettings::Image => ImageSource::Image,
            MathSaveImageImageSourceSettings::InstanceMap => ImageSource::InstanceMap,
            MathSaveImageImageSourceSettings::SegmentationMask => ImageSource::SegmentationMask,
        }
    }
}

impl From<AiSegmentationInputNormalizationInputNormalizationSettings> for InputNormalization {
    fn from(_s: AiSegmentationInputNormalizationInputNormalizationSettings) -> Self {
        match _s {
            AiSegmentationInputNormalizationInputNormalizationSettings::ModelDefault => {
                InputNormalization::ModelDefault
            }
            AiSegmentationInputNormalizationInputNormalizationSettings::Percentile {
                low,
                high,
            } => InputNormalization::Percentile {
                low: low.clamp(0.0, 100.0),
                high: high.clamp(0.0, 100.0),
            },
            AiSegmentationInputNormalizationInputNormalizationSettings::Off => {
                InputNormalization::Off
            }
        }
    }
}

impl From<ObjectClassifyObjectsIntensityComparisonSettings> for IntensityComparison {
    fn from(_s: ObjectClassifyObjectsIntensityComparisonSettings) -> Self {
        match _s {
            ObjectClassifyObjectsIntensityComparisonSettings::Above => IntensityComparison::Above,
            ObjectClassifyObjectsIntensityComparisonSettings::Below => IntensityComparison::Below,
        }
    }
}

impl From<ObjectClassifyObjectsIntensityMetricSettings> for IntensityMetric {
    fn from(_s: ObjectClassifyObjectsIntensityMetricSettings) -> Self {
        match _s {
            ObjectClassifyObjectsIntensityMetricSettings::Avg => IntensityMetric::Avg,
            ObjectClassifyObjectsIntensityMetricSettings::Sum => IntensityMetric::Sum,
            ObjectClassifyObjectsIntensityMetricSettings::Min => IntensityMetric::Min,
            ObjectClassifyObjectsIntensityMetricSettings::Max => IntensityMetric::Max,
        }
    }
}

impl From<FiltersIntensityTransformIntensityTransformModeSettings> for IntensityTransformMode {
    fn from(_s: FiltersIntensityTransformIntensityTransformModeSettings) -> Self {
        match _s {
            FiltersIntensityTransformIntensityTransformModeSettings::Automatic => {
                IntensityTransformMode::Automatic
            }
            FiltersIntensityTransformIntensityTransformModeSettings::Manual => {
                IntensityTransformMode::Manual
            }
        }
    }
}

impl From<SpatialTransformTranslateImageInterpolationSettings> for Interpolation {
    fn from(_s: SpatialTransformTranslateImageInterpolationSettings) -> Self {
        match _s {
            SpatialTransformTranslateImageInterpolationSettings::Nearest => Interpolation::Nearest,
            SpatialTransformTranslateImageInterpolationSettings::Linear => Interpolation::Linear,
            SpatialTransformTranslateImageInterpolationSettings::Cubic => Interpolation::Cubic,
        }
    }
}

impl From<MorphologyMorphologicalTransformationKernelShapesSettings> for KernelShapes {
    fn from(_s: MorphologyMorphologicalTransformationKernelShapesSettings) -> Self {
        match _s {
            MorphologyMorphologicalTransformationKernelShapesSettings::Disk => KernelShapes::Disk,
            MorphologyMorphologicalTransformationKernelShapesSettings::Ellipse => {
                KernelShapes::Ellipse
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::Square => {
                KernelShapes::Square
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::Rectangle => {
                KernelShapes::Rectangle
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::Diamond => {
                KernelShapes::Diamond
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::Octagon => {
                KernelShapes::Octagon
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::Star => KernelShapes::Star,
            MorphologyMorphologicalTransformationKernelShapesSettings::Cross => KernelShapes::Cross,
            MorphologyMorphologicalTransformationKernelShapesSettings::LineHorizontal => {
                KernelShapes::LineHorizontal
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::LineVertical => {
                KernelShapes::LineVertical
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal45 => {
                KernelShapes::LineDiagonal45
            }
            MorphologyMorphologicalTransformationKernelShapesSettings::LineDiagonal135 => {
                KernelShapes::LineDiagonal135
            }
        }
    }
}

impl From<MorphologyMorphologicalTransformationKernelSizingSettings> for KernelSizing {
    fn from(_s: MorphologyMorphologicalTransformationKernelSizingSettings) -> Self {
        match _s {
            MorphologyMorphologicalTransformationKernelSizingSettings::Radius { radius } => {
                KernelSizing::Radius { radius }
            }
            MorphologyMorphologicalTransformationKernelSizingSettings::KernelSize {
                width,
                height,
            } => KernelSizing::KernelSize { width, height },
        }
    }
}

impl From<FiltersVesselnessLinePolaritySettings> for LinePolarity {
    fn from(_s: FiltersVesselnessLinePolaritySettings) -> Self {
        match _s {
            FiltersVesselnessLinePolaritySettings::Bright => LinePolarity::Bright,
            FiltersVesselnessLinePolaritySettings::Dark => LinePolarity::Dark,
        }
    }
}

impl From<SegmentationFindMaximaMaximaCutoffSettings> for MaximaCutoff {
    fn from(_s: SegmentationFindMaximaMaximaCutoffSettings) -> Self {
        match _s {
            SegmentationFindMaximaMaximaCutoffSettings::Manual => MaximaCutoff::Manual,
            SegmentationFindMaximaMaximaCutoffSettings::Otsu => MaximaCutoff::Otsu,
            SegmentationFindMaximaMaximaCutoffSettings::Noise { noise_factor } => {
                MaximaCutoff::Noise {
                    noise_factor: noise_factor.clamp(0.0, 100.0),
                }
            }
        }
    }
}

impl From<ObjectGrowRegionsMeetingSettings> for Meeting {
    fn from(_s: ObjectGrowRegionsMeetingSettings) -> Self {
        match _s {
            ObjectGrowRegionsMeetingSettings::Separate => Meeting::Separate,
            ObjectGrowRegionsMeetingSettings::Overlap => Meeting::Overlap,
            ObjectGrowRegionsMeetingSettings::Merge { max_valley } => Meeting::Merge {
                max_valley: max_valley.clamp(0.0, 1.0),
            },
        }
    }
}

impl From<LibsLinkingMergeSplitAmountSettings> for MergeSplitAmount {
    fn from(_s: LibsLinkingMergeSplitAmountSettings) -> Self {
        match _s {
            LibsLinkingMergeSplitAmountSettings::Area => MergeSplitAmount::Area,
            LibsLinkingMergeSplitAmountSettings::Intensity => MergeSplitAmount::Intensity,
        }
    }
}

impl From<MorphologyMorphologicalTransformationMorphOpsSettings> for MorphOps {
    fn from(_s: MorphologyMorphologicalTransformationMorphOpsSettings) -> Self {
        match _s {
            MorphologyMorphologicalTransformationMorphOpsSettings::Dilate => MorphOps::Dilate,
            MorphologyMorphologicalTransformationMorphOpsSettings::Erode => MorphOps::Erode,
            MorphologyMorphologicalTransformationMorphOpsSettings::Open => MorphOps::Open,
            MorphologyMorphologicalTransformationMorphOpsSettings::Close => MorphOps::Close,
            MorphologyMorphologicalTransformationMorphOpsSettings::Gradient => MorphOps::Gradient,
            MorphologyMorphologicalTransformationMorphOpsSettings::WhiteTopHat => {
                MorphOps::WhiteTopHat
            }
            MorphologyMorphologicalTransformationMorphOpsSettings::BlackTopHat => {
                MorphOps::BlackTopHat
            }
        }
    }
}

impl From<MeasureObjectNeighborsNeighborMethodSettings> for NeighborMethod {
    fn from(_s: MeasureObjectNeighborsNeighborMethodSettings) -> Self {
        match _s {
            MeasureObjectNeighborsNeighborMethodSettings::ExpandUntilAdjacent => {
                NeighborMethod::ExpandUntilAdjacent
            }
            MeasureObjectNeighborsNeighborMethodSettings::Adjacent => NeighborMethod::Adjacent,
            MeasureObjectNeighborsNeighborMethodSettings::WithinDistance => {
                NeighborMethod::WithinDistance
            }
        }
    }
}

impl From<ObjectObjectMathObjectSetOperationSettings> for ObjectSetOperation {
    fn from(_s: ObjectObjectMathObjectSetOperationSettings) -> Self {
        match _s {
            ObjectObjectMathObjectSetOperationSettings::And => ObjectSetOperation::And,
            ObjectObjectMathObjectSetOperationSettings::Or => ObjectSetOperation::Or,
            ObjectObjectMathObjectSetOperationSettings::Xor => ObjectSetOperation::Xor,
            ObjectObjectMathObjectSetOperationSettings::Subtract => ObjectSetOperation::Subtract,
        }
    }
}

impl From<MathImageMathOperandSettings> for Operand {
    fn from(_s: MathImageMathOperandSettings) -> Self {
        match _s {
            MathImageMathOperandSettings::None => Operand::None,
            MathImageMathOperandSettings::Invert => Operand::Invert,
            MathImageMathOperandSettings::Add => Operand::Add,
            MathImageMathOperandSettings::Subtract => Operand::Subtract,
            MathImageMathOperandSettings::Multiply => Operand::Multiply,
            MathImageMathOperandSettings::Divide => Operand::Divide,
            MathImageMathOperandSettings::And => Operand::And,
            MathImageMathOperandSettings::Or => Operand::Or,
            MathImageMathOperandSettings::Xor => Operand::Xor,
            MathImageMathOperandSettings::Min => Operand::Min,
            MathImageMathOperandSettings::Max => Operand::Max,
            MathImageMathOperandSettings::Average => Operand::Average,
            MathImageMathOperandSettings::DifferenceType => Operand::DifferenceType,
        }
    }
}

impl From<SegmentationThresholdOtsuClassesSettings> for OtsuClasses {
    fn from(_s: SegmentationThresholdOtsuClassesSettings) -> Self {
        match _s {
            SegmentationThresholdOtsuClassesSettings::Two => OtsuClasses::Two,
            SegmentationThresholdOtsuClassesSettings::Three { middle_class } => {
                OtsuClasses::Three {
                    middle_class: OtsuMiddleClass::from(middle_class),
                }
            }
        }
    }
}

impl From<SegmentationThresholdOtsuMiddleClassSettings> for OtsuMiddleClass {
    fn from(_s: SegmentationThresholdOtsuMiddleClassSettings) -> Self {
        match _s {
            SegmentationThresholdOtsuMiddleClassSettings::Foreground => OtsuMiddleClass::Foreground,
            SegmentationThresholdOtsuMiddleClassSettings::Background => OtsuMiddleClass::Background,
        }
    }
}

impl From<MathSubtractReferenceChannelOutputImageSettings> for OutputImage {
    fn from(_s: MathSubtractReferenceChannelOutputImageSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelOutputImageSettings::Residual => OutputImage::Residual,
            MathSubtractReferenceChannelOutputImageSettings::ScaledReference => {
                OutputImage::ScaledReference
            }
            MathSubtractReferenceChannelOutputImageSettings::Significance => {
                OutputImage::Significance
            }
        }
    }
}

impl From<SpatialTransformTranslateImagePaddingSettings> for Padding {
    fn from(_s: SpatialTransformTranslateImagePaddingSettings) -> Self {
        match _s {
            SpatialTransformTranslateImagePaddingSettings::Replicate => Padding::Replicate,
            SpatialTransformTranslateImagePaddingSettings::Reflect => Padding::Reflect,
            SpatialTransformTranslateImagePaddingSettings::Constant => Padding::Constant,
        }
    }
}

impl From<AiSegmentationPieceSizePieceSizeSettings> for PieceSize {
    fn from(_s: AiSegmentationPieceSizePieceSizeSettings) -> Self {
        match _s {
            AiSegmentationPieceSizePieceSizeSettings::Auto => PieceSize::Auto,
            AiSegmentationPieceSizePieceSizeSettings::Fixed { side } => PieceSize::Fixed { side },
        }
    }
}

impl From<ObjectGrowRegionsPolaritySettings> for Polarity {
    fn from(_s: ObjectGrowRegionsPolaritySettings) -> Self {
        match _s {
            ObjectGrowRegionsPolaritySettings::Bright => Polarity::Bright,
            ObjectGrowRegionsPolaritySettings::Dark => Polarity::Dark,
        }
    }
}

impl From<FiltersRankFilterRankFilterTypeSettings> for RankFilterType {
    fn from(_s: FiltersRankFilterRankFilterTypeSettings) -> Self {
        match _s {
            FiltersRankFilterRankFilterTypeSettings::Median => RankFilterType::Median,
            FiltersRankFilterRankFilterTypeSettings::Min => RankFilterType::Min,
            FiltersRankFilterRankFilterTypeSettings::Max => RankFilterType::Max,
            FiltersRankFilterRankFilterTypeSettings::Mean => RankFilterType::Mean,
            FiltersRankFilterRankFilterTypeSettings::Outliers(v) => RankFilterType::Outliers(v),
        }
    }
}

impl From<ObjectRelateObjectsRelateRuleSettings> for RelateRule {
    fn from(_s: ObjectRelateObjectsRelateRuleSettings) -> Self {
        match _s {
            ObjectRelateObjectsRelateRuleSettings::CentreInside => RelateRule::CentreInside,
            ObjectRelateObjectsRelateRuleSettings::LargestOverlap => RelateRule::LargestOverlap,
        }
    }
}

impl From<MeasureExcludeImageRuleComparisonSettings> for RuleComparison {
    fn from(_s: MeasureExcludeImageRuleComparisonSettings) -> Self {
        match _s {
            MeasureExcludeImageRuleComparisonSettings::Below => RuleComparison::Below,
            MeasureExcludeImageRuleComparisonSettings::Above => RuleComparison::Above,
        }
    }
}

impl From<MathSubtractReferenceChannelSaturationSettings> for Saturation {
    fn from(_s: MathSubtractReferenceChannelSaturationSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelSaturationSettings::Auto => Saturation::Auto,
            MathSubtractReferenceChannelSaturationSettings::Manual { level } => {
                Saturation::Manual {
                    level: level.clamp(0.0, 1000000000.0),
                }
            }
            MathSubtractReferenceChannelSaturationSettings::Off => Saturation::Off,
        }
    }
}

impl From<SegmentationWatershedSeedSourceSettings> for SeedSource {
    fn from(_s: SegmentationWatershedSeedSourceSettings) -> Self {
        match _s {
            SegmentationWatershedSeedSourceSettings::DistanceMap => SeedSource::DistanceMap,
            SegmentationWatershedSeedSourceSettings::Intensity => SeedSource::Intensity,
        }
    }
}

impl From<MathSubtractReferenceChannelSharpnessSettings> for Sharpness {
    fn from(_s: MathSubtractReferenceChannelSharpnessSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelSharpnessSettings::Manual => Sharpness::Manual,
            MathSubtractReferenceChannelSharpnessSettings::Auto { max_sigma } => Sharpness::Auto {
                max_sigma: max_sigma.clamp(0.5, 20.0),
            },
        }
    }
}

impl From<MathSubtractReferenceChannelShiftInterpolationSettings> for ShiftInterpolation {
    fn from(_s: MathSubtractReferenceChannelShiftInterpolationSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelShiftInterpolationSettings::Cubic => {
                ShiftInterpolation::Cubic
            }
            MathSubtractReferenceChannelShiftInterpolationSettings::Linear => {
                ShiftInterpolation::Linear
            }
        }
    }
}

impl From<ObjectGrowRegionsSmoothingSettings> for Smoothing {
    fn from(_s: ObjectGrowRegionsSmoothingSettings) -> Self {
        match _s {
            ObjectGrowRegionsSmoothingSettings::None => Smoothing::None,
            ObjectGrowRegionsSmoothingSettings::Gaussian { sigma, unit } => Smoothing::Gaussian {
                sigma: crate::utils::size_units::clamp_size(sigma, 0.1, 100.0, unit),
                unit,
            },
        }
    }
}

impl From<FiltersIlluminationCorrectionSmoothingMethodSettings> for SmoothingMethod {
    fn from(_s: FiltersIlluminationCorrectionSmoothingMethodSettings) -> Self {
        match _s {
            FiltersIlluminationCorrectionSmoothingMethodSettings::None => SmoothingMethod::None,
            FiltersIlluminationCorrectionSmoothingMethodSettings::Gaussian { sigma } => {
                SmoothingMethod::Gaussian {
                    sigma: sigma.clamp(0.1, 20.0),
                }
            }
            FiltersIlluminationCorrectionSmoothingMethodSettings::Median { radius } => {
                SmoothingMethod::Median { radius }
            }
            FiltersIlluminationCorrectionSmoothingMethodSettings::FitPolynomial => {
                SmoothingMethod::FitPolynomial
            }
        }
    }
}

impl From<ObjectTransformObjectsSpanMissingSideSettings> for SpanMissingSide {
    fn from(_s: ObjectTransformObjectsSpanMissingSideSettings) -> Self {
        match _s {
            ObjectTransformObjectsSpanMissingSideSettings::OwnEdge => SpanMissingSide::OwnEdge,
            ObjectTransformObjectsSpanMissingSideSettings::Remove => SpanMissingSide::Remove,
        }
    }
}

impl From<ObjectTransformObjectsSplitCountSettings> for SplitCount {
    fn from(_s: ObjectTransformObjectsSplitCountSettings) -> Self {
        match _s {
            ObjectTransformObjectsSplitCountSettings::Manual { parts } => {
                SplitCount::Manual { parts }
            }
            ObjectTransformObjectsSplitCountSettings::Auto {
                channel,
                min_parts,
                max_parts,
            } => SplitCount::Auto {
                channel,
                min_parts,
                max_parts,
            },
        }
    }
}

impl From<ObjectTransformObjectsSplitDirectionSettings> for SplitDirection {
    fn from(_s: ObjectTransformObjectsSplitDirectionSettings) -> Self {
        match _s {
            ObjectTransformObjectsSplitDirectionSettings::Columns => SplitDirection::Columns,
            ObjectTransformObjectsSplitDirectionSettings::Rows => SplitDirection::Rows,
        }
    }
}

impl From<ObjectTransformObjectsSplitPlacementSettings> for SplitPlacement {
    fn from(_s: ObjectTransformObjectsSplitPlacementSettings) -> Self {
        match _s {
            ObjectTransformObjectsSplitPlacementSettings::Even => SplitPlacement::Even,
            ObjectTransformObjectsSplitPlacementSettings::FitToChannel { channel } => {
                SplitPlacement::FitToChannel { channel }
            }
        }
    }
}

impl From<ObjectTransformObjectsSplitShapeSettings> for SplitShape {
    fn from(_s: ObjectTransformObjectsSplitShapeSettings) -> Self {
        match _s {
            ObjectTransformObjectsSplitShapeSettings::Box => SplitShape::Box,
            ObjectTransformObjectsSplitShapeSettings::FourCorners => SplitShape::FourCorners,
        }
    }
}

impl From<AiSegmentationSpotnetSpotReferenceSettings> for SpotReference {
    fn from(_s: AiSegmentationSpotnetSpotReferenceSettings) -> Self {
        match _s {
            AiSegmentationSpotnetSpotReferenceSettings::None => SpotReference::None,
            AiSegmentationSpotnetSpotReferenceSettings::Channel { channel } => {
                SpotReference::Channel { channel }
            }
        }
    }
}

impl From<FiltersColorDeconvolutionStainOutputSettings> for StainOutput {
    fn from(_s: FiltersColorDeconvolutionStainOutputSettings) -> Self {
        match _s {
            FiltersColorDeconvolutionStainOutputSettings::Stain1 => StainOutput::Stain1,
            FiltersColorDeconvolutionStainOutputSettings::Stain2 => StainOutput::Stain2,
            FiltersColorDeconvolutionStainOutputSettings::Stain3 => StainOutput::Stain3,
        }
    }
}

impl From<FiltersColorDeconvolutionStainVectorsSettings> for StainVectors {
    fn from(_s: FiltersColorDeconvolutionStainVectorsSettings) -> Self {
        match _s {
            FiltersColorDeconvolutionStainVectorsSettings::HDab => StainVectors::HDab,
            FiltersColorDeconvolutionStainVectorsSettings::HE => StainVectors::HE,
            FiltersColorDeconvolutionStainVectorsSettings::HEDab => StainVectors::HEDab,
            FiltersColorDeconvolutionStainVectorsSettings::Custom {
                stain_1_red,
                stain_1_green,
                stain_1_blue,
                stain_2_red,
                stain_2_green,
                stain_2_blue,
                stain_3_red,
                stain_3_green,
                stain_3_blue,
            } => StainVectors::Custom {
                stain_1_red: stain_1_red.clamp(0.0, 1.0),
                stain_1_green: stain_1_green.clamp(0.0, 1.0),
                stain_1_blue: stain_1_blue.clamp(0.0, 1.0),
                stain_2_red: stain_2_red.clamp(0.0, 1.0),
                stain_2_green: stain_2_green.clamp(0.0, 1.0),
                stain_2_blue: stain_2_blue.clamp(0.0, 1.0),
                stain_3_red: stain_3_red.clamp(0.0, 1.0),
                stain_3_green: stain_3_green.clamp(0.0, 1.0),
                stain_3_blue: stain_3_blue.clamp(0.0, 1.0),
            },
        }
    }
}

impl From<ObjectGrowRegionsStopRuleSettings> for StopRule {
    fn from(_s: ObjectGrowRegionsStopRuleSettings) -> Self {
        match _s {
            ObjectGrowRegionsStopRuleSettings::Relative { fraction } => StopRule::Relative {
                fraction: fraction.clamp(0.0, 1.0),
            },
            ObjectGrowRegionsStopRuleSettings::Tolerance { tolerance, unit } => {
                StopRule::Tolerance {
                    tolerance: tolerance.clamp(0.0, 65535.0),
                    unit,
                }
            }
            ObjectGrowRegionsStopRuleSettings::Threshold { level, unit } => StopRule::Threshold {
                level: level.clamp(0.0, 65535.0),
                unit,
            },
            ObjectGrowRegionsStopRuleSettings::Noise { noise_factor } => StopRule::Noise {
                noise_factor: noise_factor.clamp(0.0, 100.0),
            },
        }
    }
}

impl From<MathSubtractReferenceChannelTargetSourceSettings> for TargetSource {
    fn from(_s: MathSubtractReferenceChannelTargetSourceSettings) -> Self {
        match _s {
            MathSubtractReferenceChannelTargetSourceSettings::CurrentImage => {
                TargetSource::CurrentImage
            }
            MathSubtractReferenceChannelTargetSourceSettings::Channel { channel } => {
                TargetSource::Channel { channel }
            }
        }
    }
}

impl From<FiltersStructureTensorTensorModeSettings> for TensorMode {
    fn from(_s: FiltersStructureTensorTensorModeSettings) -> Self {
        match _s {
            FiltersStructureTensorTensorModeSettings::EigenvaluesX => TensorMode::EigenvaluesX,
            FiltersStructureTensorTensorModeSettings::EigenvaluesY => TensorMode::EigenvaluesY,
            FiltersStructureTensorTensorModeSettings::Coherence => TensorMode::Coherence,
        }
    }
}

impl From<MeasureTextureTextureDirectionsSettings> for TextureDirections {
    fn from(_s: MeasureTextureTextureDirectionsSettings) -> Self {
        match _s {
            MeasureTextureTextureDirectionsSettings::Mean => TextureDirections::Mean,
            MeasureTextureTextureDirectionsSettings::Each => TextureDirections::Each,
        }
    }
}

impl From<SegmentationThresholdThresholdMethodSettings> for ThresholdMethod {
    fn from(_s: SegmentationThresholdThresholdMethodSettings) -> Self {
        match _s {
            SegmentationThresholdThresholdMethodSettings::None => ThresholdMethod::None,
            SegmentationThresholdThresholdMethodSettings::Manual => ThresholdMethod::Manual,
            SegmentationThresholdThresholdMethodSettings::Li => ThresholdMethod::Li,
            SegmentationThresholdThresholdMethodSettings::MinError => ThresholdMethod::MinError,
            SegmentationThresholdThresholdMethodSettings::MinErrorImageJ => {
                ThresholdMethod::MinErrorImageJ
            }
            SegmentationThresholdThresholdMethodSettings::Triangle => ThresholdMethod::Triangle,
            SegmentationThresholdThresholdMethodSettings::Moments => ThresholdMethod::Moments,
            SegmentationThresholdThresholdMethodSettings::Huang => ThresholdMethod::Huang,
            SegmentationThresholdThresholdMethodSettings::Intermodes => ThresholdMethod::Intermodes,
            SegmentationThresholdThresholdMethodSettings::IsoData => ThresholdMethod::IsoData,
            SegmentationThresholdThresholdMethodSettings::MaxEntropy => ThresholdMethod::MaxEntropy,
            SegmentationThresholdThresholdMethodSettings::Mean => ThresholdMethod::Mean,
            SegmentationThresholdThresholdMethodSettings::Minimum => ThresholdMethod::Minimum,
            SegmentationThresholdThresholdMethodSettings::Otsu { classes } => {
                ThresholdMethod::Otsu {
                    classes: OtsuClasses::from(classes),
                }
            }
            SegmentationThresholdThresholdMethodSettings::Percentile => ThresholdMethod::Percentile,
            SegmentationThresholdThresholdMethodSettings::RenyiEntropy => {
                ThresholdMethod::RenyiEntropy
            }
            SegmentationThresholdThresholdMethodSettings::Shanbhag => ThresholdMethod::Shanbhag,
            SegmentationThresholdThresholdMethodSettings::Yen => ThresholdMethod::Yen,
            SegmentationThresholdThresholdMethodSettings::RobustBackground {
                lower_outlier_fraction,
                upper_outlier_fraction,
                averaging_method,
                deviations_above_average,
            } => ThresholdMethod::RobustBackground {
                lower_outlier_fraction,
                upper_outlier_fraction,
                averaging_method: Averaging::from(averaging_method),
                deviations_above_average,
            },
        }
    }
}

impl From<SegmentationThresholdThresholdValueSourceSettings> for ThresholdValueSource {
    fn from(_s: SegmentationThresholdThresholdValueSourceSettings) -> Self {
        match _s {
            SegmentationThresholdThresholdValueSourceSettings::ActualImage => {
                ThresholdValueSource::ActualImage
            }
            SegmentationThresholdThresholdValueSourceSettings::RawImage => {
                ThresholdValueSource::RawImage
            }
            SegmentationThresholdThresholdValueSourceSettings::Memory(v) => {
                ThresholdValueSource::Memory(v)
            }
        }
    }
}

impl From<ObjectTransformObjectsTransformFunctionSettings> for TransformFunction {
    fn from(_s: ObjectTransformObjectsTransformFunctionSettings) -> Self {
        match _s {
            ObjectTransformObjectsTransformFunctionSettings::Scale { factor } => {
                TransformFunction::Scale {
                    factor: factor.clamp(0.0, 65535.0),
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::SnapArea { extra_size, unit } => {
                TransformFunction::SnapArea {
                    extra_size: crate::utils::size_units::clamp_size(
                        extra_size, 0.0, 65535.0, unit,
                    ),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::MinCircle { min_diameter, unit } => {
                TransformFunction::MinCircle {
                    min_diameter: crate::utils::size_units::clamp_size(
                        min_diameter,
                        0.0,
                        65535.0,
                        unit,
                    ),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::DrawCircle { diameter, unit } => {
                TransformFunction::DrawCircle {
                    diameter: crate::utils::size_units::clamp_size(diameter, 0.0, 65535.0, unit),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::FittingEllipse { scale } => {
                TransformFunction::FittingEllipse {
                    scale: scale.clamp(0.0, 65535.0),
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::Expand { margin, unit } => {
                TransformFunction::Expand {
                    margin: crate::utils::size_units::clamp_size(margin, 0.0, 65535.0, unit),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::ExpandWithoutOverlap {
                margin,
                unit,
            } => TransformFunction::ExpandWithoutOverlap {
                margin: crate::utils::size_units::clamp_size(margin, 0.0, 65535.0, unit),
                unit,
            },
            ObjectTransformObjectsTransformFunctionSettings::Shrink { margin, unit } => {
                TransformFunction::Shrink {
                    margin: crate::utils::size_units::clamp_size(margin, 0.0, 65535.0, unit),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::BoundingBox { margin, unit } => {
                TransformFunction::BoundingBox {
                    margin: crate::utils::size_units::clamp_size(margin, 0.0, 65535.0, unit),
                    unit,
                }
            }
            ObjectTransformObjectsTransformFunctionSettings::Split {
                direction,
                shape,
                count,
                placement,
            } => TransformFunction::Split {
                direction: SplitDirection::from(direction),
                shape: SplitShape::from(shape),
                count: SplitCount::from(count),
                placement: SplitPlacement::from(placement),
            },
            ObjectTransformObjectsTransformFunctionSettings::Span {
                direction,
                reach_class,
                missing_side,
                gap,
                margin,
                unit,
            } => TransformFunction::Span {
                direction: SplitDirection::from(direction),
                reach_class,
                missing_side: SpanMissingSide::from(missing_side),
                gap: crate::utils::size_units::clamp_size(gap, 0.0, 65535.0, unit),
                margin: crate::utils::size_units::clamp_size(margin, 0.0, 65535.0, unit),
                unit,
            },
        }
    }
}

impl From<AiSegmentationUnetUNetOutputModeSettings> for UNetOutputMode {
    fn from(_s: AiSegmentationUnetUNetOutputModeSettings) -> Self {
        match _s {
            AiSegmentationUnetUNetOutputModeSettings::SoftmaxClasses => {
                UNetOutputMode::SoftmaxClasses
            }
            AiSegmentationUnetUNetOutputModeSettings::IndependentChannels => {
                UNetOutputMode::IndependentChannels
            }
        }
    }
}

impl From<FiltersWaveletSpotsWaveletNoiseSettings> for WaveletNoise {
    fn from(_s: FiltersWaveletSpotsWaveletNoiseSettings) -> Self {
        match _s {
            FiltersWaveletSpotsWaveletNoiseSettings::PerLevel => WaveletNoise::PerLevel,
            FiltersWaveletSpotsWaveletNoiseSettings::FinestLevel => WaveletNoise::FinestLevel,
        }
    }
}

impl From<FiltersWaveletSpotsWaveletOutputSettings> for WaveletOutput {
    fn from(_s: FiltersWaveletSpotsWaveletOutputSettings) -> Self {
        match _s {
            FiltersWaveletSpotsWaveletOutputSettings::Product => WaveletOutput::Product,
            FiltersWaveletSpotsWaveletOutputSettings::Intensity => WaveletOutput::Intensity,
        }
    }
}

// ============ STRUCT FROM IMPLS ============

impl From<AiObjectClassifierSettings> for AiObjectClassifier {
    fn from(_s: AiObjectClassifierSettings) -> Self {
        AiObjectClassifier {
            model_path: _s.model_path,
            segmentation_mapping: _s
                .segmentation_mapping
                .into_iter()
                .map(|v| v.into())
                .collect(),
            origin_segmentation: _s.origin_segmentation,
            input_classes: _s.input_classes,
            match_handling: AiClassifyMatchHandling::from(_s.match_handling),
            min_certainty: _s.min_certainty.clamp(0.0, 1.0),
        }
    }
}

impl From<BandpassSettings> for Bandpass {
    fn from(_s: BandpassSettings) -> Self {
        Bandpass {
            sigma_small: crate::utils::size_units::clamp_size(
                _s.sigma_small,
                0.0,
                10000.0,
                _s.unit,
            ),
            sigma_large: crate::utils::size_units::clamp_size(
                _s.sigma_large,
                0.0,
                10000.0,
                _s.unit,
            ),
            unit: _s.unit,
        }
    }
}

impl From<BlurSettings> for Blur {
    fn from(_s: BlurSettings) -> Self {
        Blur {
            kernel_size: _s.kernel_size,
        }
    }
}

impl From<CellposeSettings> for Cellpose {
    fn from(_s: CellposeSettings) -> Self {
        Cellpose {
            model_path: _s.model_path,
            segmentation_class: _s.segmentation_class,
            input_channels: _s.input_channels,
            probability_threshold: _s.probability_threshold.clamp(0.0, 1.0),
            flow_iterations: _s.flow_iterations,
            min_object_size: _s.min_object_size,
            max_resize: _s.max_resize,
            flow_threshold: _s.flow_threshold.clamp(0.0, 10.0),
            cellpose_postprocessing: _s.cellpose_postprocessing,
            replicate_gray_channel: _s.replicate_gray_channel,
            normalization: InputNormalization::from(_s.normalization),
        }
    }
}

impl From<ClassificationMappingSettings> for ClassificationMapping {
    fn from(_s: ClassificationMappingSettings) -> Self {
        ClassificationMapping {
            object_class: _s.object_class,
            output_class: _s.output_class,
        }
    }
}

impl From<ClassifyObjectsSettings> for ClassifyObjects {
    fn from(_s: ClassifyObjectsSettings) -> Self {
        ClassifyObjects {
            origin_segmentation: _s.origin_segmentation,
            input_classes: _s.input_classes,
            match_handling: ClassifyMatchHandling::from(_s.match_handling),
            output_class: _s.output_class,
            overlapping_with: _s.overlapping_with,
            min_intersection_size: crate::utils::size_units::clamp_size(
                _s.min_intersection_size,
                0.0,
                2147483600.0,
                _s.size_unit,
            ),
            size_unit: _s.size_unit,
            min_size: crate::utils::size_units::clamp_size(
                _s.min_size,
                0.0,
                2147483600.0,
                _s.size_unit,
            ),
            max_size: crate::utils::size_units::clamp_size(
                _s.max_size,
                0.0,
                2147483600.0,
                _s.size_unit,
            ),
            min_circularity: _s.min_circularity.clamp(0.0, 1.0),
            max_circularity: _s.max_circularity.clamp(0.0, 1.0),
            min_solidity: _s.min_solidity.clamp(0.0, 1.0),
            max_solidity: _s.max_solidity.clamp(0.0, 1.0),
            min_aspect_ratio: _s.min_aspect_ratio.clamp(0.0, 2147483600.0),
            max_aspect_ratio: _s.max_aspect_ratio.clamp(0.0, 2147483600.0),
            min_eccentricity: _s.min_eccentricity.clamp(0.0, 1.0),
            max_eccentricity: _s.max_eccentricity.clamp(0.0, 1.0),
            min_feret: crate::utils::size_units::clamp_size(
                _s.min_feret,
                0.0,
                2147483600.0,
                _s.size_unit,
            ),
            max_feret: crate::utils::size_units::clamp_size(
                _s.max_feret,
                0.0,
                2147483600.0,
                _s.size_unit,
            ),
            allow_edge_touching: _s.allow_edge_touching,
            intensity_filters: _s.intensity_filters.into_iter().map(|v| v.into()).collect(),
        }
    }
}

impl From<ColocalizeObjectsSettings> for ColocalizeObjects {
    fn from(_s: ColocalizeObjectsSettings) -> Self {
        ColocalizeObjects {
            classes_to_coloc: _s.classes_to_coloc,
            all_combinations: _s.all_combinations,
            exclude_classes: _s.exclude_classes,
            min_coloc_size: _s.min_coloc_size,
            size_unit: _s.size_unit,
            multiplicity: ColocMultiplicity::from(_s.multiplicity),
            class_for_overlapping_areas: _s.class_for_overlapping_areas,
            mark_objects_of: _s.mark_objects_of,
            mark_as: _s.mark_as,
            filter_classes: _s.filter_classes,
        }
    }
}

impl From<ColorDeconvolutionSettings> for ColorDeconvolution {
    fn from(_s: ColorDeconvolutionSettings) -> Self {
        ColorDeconvolution {
            stains: StainVectors::from(_s.stains),
            output: StainOutput::from(_s.output),
            background: _s.background.clamp(1.0, 255.0),
        }
    }
}

impl From<ColorFilterCommandSettings> for ColorFilterCommand {
    fn from(_s: ColorFilterCommandSettings) -> Self {
        ColorFilterCommand {
            range: HsvRange::from(_s.range),
        }
    }
}

impl From<ColorToGrayscaleSettings> for ColorToGrayscale {
    fn from(_s: ColorToGrayscaleSettings) -> Self {
        ColorToGrayscale {
            method: GrayscaleMethod::from(_s.method),
        }
    }
}

impl From<ConnectedComponentsSettings> for ConnectedComponents {
    fn from(_s: ConnectedComponentsSettings) -> Self {
        ConnectedComponents {
            min_size: _s.min_size,
        }
    }
}

impl From<DifferenceOfGaussiansSettings> for DifferenceOfGaussians {
    fn from(_s: DifferenceOfGaussiansSettings) -> Self {
        DifferenceOfGaussians {
            sigma: crate::utils::size_units::clamp_size(_s.sigma, 0.1, 1000.0, _s.unit),
            unit: _s.unit,
        }
    }
}

impl From<DistanceTransformSettings> for DistanceTransform {
    fn from(_s: DistanceTransformSettings) -> Self {
        DistanceTransform {
            threshold: _s.threshold,
            edges_are_background: _s.edges_are_background,
        }
    }
}

impl From<EdgeDetectionCannySettings> for EdgeDetectionCanny {
    fn from(_s: EdgeDetectionCannySettings) -> Self {
        EdgeDetectionCanny {
            kernel_size: _s.kernel_size,
            threshold_min: _s.threshold_min,
            threshold_max: _s.threshold_max,
        }
    }
}

impl From<EdgeDetectionSobelSettings> for EdgeDetectionSobel {
    fn from(_s: EdgeDetectionSobelSettings) -> Self {
        EdgeDetectionSobel {
            kernel_size: _s.kernel_size,
        }
    }
}

impl From<EnhanceContrastSettings> for EnhanceContrast {
    fn from(_s: EnhanceContrastSettings) -> Self {
        EnhanceContrast {
            saturated_pixels: _s.saturated_pixels,
            normalize: _s.normalize,
            equalize_histogram: _s.equalize_histogram,
        }
    }
}

impl From<ExcludeImageSettings> for ExcludeImage {
    fn from(_s: ExcludeImageSettings) -> Self {
        ExcludeImage {
            exclude_when: ExcludeWhen::from(_s.exclude_when),
            rules: _s.rules.into_iter().map(|v| v.into()).collect(),
        }
    }
}

impl From<ExcludeRuleSettings> for ExcludeRule {
    fn from(_s: ExcludeRuleSettings) -> Self {
        ExcludeRule {
            measurement: _s.measurement,
            comparison: RuleComparison::from(_s.comparison),
            value: _s.value,
        }
    }
}

impl From<ExtractClassMappingSettings> for ExtractClassMapping {
    fn from(_s: ExtractClassMappingSettings) -> Self {
        ExtractClassMapping {
            segmentation_class: _s.segmentation_class,
            object_class: _s.object_class,
        }
    }
}

impl From<ExtractObjectsSettings> for ExtractObjects {
    fn from(_s: ExtractObjectsSettings) -> Self {
        ExtractObjects {
            max_objects_before_fail: _s.max_objects_before_fail,
            class_mapping: _s.class_mapping.into_iter().map(|v| v.into()).collect(),
        }
    }
}

impl From<FillHolesSettings> for FillHoles {
    fn from(_s: FillHolesSettings) -> Self {
        FillHoles {}
    }
}

impl From<FillObjectHolesSettings> for FillObjectHoles {
    fn from(_s: FillObjectHolesSettings) -> Self {
        FillObjectHoles {}
    }
}

impl From<FindMaximaSettings> for FindMaxima {
    fn from(_s: FindMaximaSettings) -> Self {
        FindMaxima {
            radius: crate::utils::size_units::clamp_size(_s.radius, 1.0, 1000.0, _s.radius_unit),
            radius_unit: _s.radius_unit,
            cutoff: MaximaCutoff::from(_s.cutoff),
            min_quality: _s.min_quality.clamp(0.0, 65535.0),
            quality_unit: _s.quality_unit,
            inside_segmentation: _s.inside_segmentation,
            exclude_at_edges: _s.exclude_at_edges,
            segmentation_class: _s.segmentation_class,
        }
    }
}

impl From<GaussianBlurSettings> for GaussianBlur {
    fn from(_s: GaussianBlurSettings) -> Self {
        GaussianBlur {
            kernel_size: _s.kernel_size,
            sigma: _s.sigma.clamp(0.1, 8.0),
        }
    }
}

impl From<GrowRegionsSettings> for GrowRegions {
    fn from(_s: GrowRegionsSettings) -> Self {
        GrowRegions {
            seeds: _s.seeds,
            growth_channel: GrowChannel::from(_s.growth_channel),
            smoothing: Smoothing::from(_s.smoothing),
            objects_are: Polarity::from(_s.objects_are),
            order: GrowthOrder::from(_s.order),
            stop: StopRule::from(_s.stop),
            max_distance: crate::utils::size_units::clamp_size(
                _s.max_distance,
                1.0,
                1000.0,
                _s.distance_unit,
            ),
            distance_unit: _s.distance_unit,
            when_regions_meet: Meeting::from(_s.when_regions_meet),
            mask: _s.mask,
            output_class: _s.output_class,
            exclude_at_edges: _s.exclude_at_edges,
        }
    }
}

impl From<HessianSettings> for Hessian {
    fn from(_s: HessianSettings) -> Self {
        Hessian {
            mode: HessianMode::from(_s.mode),
        }
    }
}

impl From<HsvRangeSettings> for HsvRange {
    fn from(_s: HsvRangeSettings) -> Self {
        HsvRange {
            min_h: _s.min_h.clamp(0.0, 360.0),
            max_h: _s.max_h.clamp(0.0, 360.0),
            min_s: _s.min_s.clamp(0.0, 1.0),
            max_s: _s.max_s.clamp(0.0, 1.0),
            min_v: _s.min_v.clamp(0.0, 1.0),
            max_v: _s.max_v.clamp(0.0, 1.0),
        }
    }
}

impl From<IlluminationCorrectionSettings> for IlluminationCorrection {
    fn from(_s: IlluminationCorrectionSettings) -> Self {
        IlluminationCorrection {
            method: CorrectionMethod::from(_s.method),
            block_size: _s.block_size,
            smoothing: SmoothingMethod::from(_s.smoothing),
            apply_method: ApplyMethod::from(_s.apply_method),
            rescale: _s.rescale,
        }
    }
}

impl From<ImageCacheSettings> for ImageCache {
    fn from(_s: ImageCacheSettings) -> Self {
        ImageCache {
            mode: ImageCacheMode::from(_s.mode),
            address: _s.address,
        }
    }
}

impl From<ImageMathSettings> for ImageMath {
    fn from(_s: ImageMathSettings) -> Self {
        ImageMath {
            operand: Operand::from(_s.operand),
            second_image_address: _s.second_image_address,
            swap_operands: _s.swap_operands,
        }
    }
}

impl From<IntensityFilterSettings> for IntensityFilter {
    fn from(_s: IntensityFilterSettings) -> Self {
        IntensityFilter {
            channel: _s.channel,
            metric: IntensityMetric::from(_s.metric),
            comparison: IntensityComparison::from(_s.comparison),
            threshold: _s.threshold.clamp(0.0, 2147483600.0),
            unit: _s.unit,
        }
    }
}

impl From<IntensityTransformationSettings> for IntensityTransformation {
    fn from(_s: IntensityTransformationSettings) -> Self {
        IntensityTransformation {
            mode: IntensityTransformMode::from(_s.mode),
            contrast: _s.contrast,
            brightness: _s.brightness,
        }
    }
}

impl From<LaplacianSettings> for Laplacian {
    fn from(_s: LaplacianSettings) -> Self {
        Laplacian {
            kernel_size: _s.kernel_size,
        }
    }
}

impl From<LaplacianOfGaussianSettings> for LaplacianOfGaussian {
    fn from(_s: LaplacianOfGaussianSettings) -> Self {
        LaplacianOfGaussian {
            sigma: crate::utils::size_units::clamp_size(_s.sigma, 0.1, 1000.0, _s.unit),
            unit: _s.unit,
        }
    }
}

impl From<LoadAnnotatedObjectsSettings> for LoadAnnotatedObjects {
    fn from(_s: LoadAnnotatedObjectsSettings) -> Self {
        LoadAnnotatedObjects {
            input_classes: _s.input_classes,
            output_class: _s.output_class,
            keep_annotated_classes: _s.keep_annotated_classes,
            use_on: AnnotationUse::from(_s.use_on),
        }
    }
}

impl From<LoadChannelSettings> for LoadChannel {
    fn from(_s: LoadChannelSettings) -> Self {
        LoadChannel {
            channel: _s.channel,
            projection: ChannelZProjection::from(_s.projection),
            z_index: _s.z_index,
        }
    }
}

impl From<MeasureFilamentTreeSettings> for MeasureFilamentTree {
    fn from(_s: MeasureFilamentTreeSettings) -> Self {
        MeasureFilamentTree {
            id: _s.id,
            segments: _s.segments,
            somata: _s.somata,
        }
    }
}

impl From<MeasureImageAreaOccupiedSettings> for MeasureImageAreaOccupied {
    fn from(_s: MeasureImageAreaOccupiedSettings) -> Self {
        MeasureImageAreaOccupied {
            id: _s.id,
            object_class: _s.object_class,
        }
    }
}

impl From<MeasureImageColocalizationSettings> for MeasureImageColocalization {
    fn from(_s: MeasureImageColocalizationSettings) -> Self {
        MeasureImageColocalization {
            id: _s.id,
            channel_a: _s.channel_a,
            channel_b: _s.channel_b,
            threshold_percent: _s.threshold_percent.clamp(0.0, 100.0),
            costes: CostesMethod::from(_s.costes),
        }
    }
}

impl From<MeasureImageIntensitySettings> for MeasureImageIntensity {
    fn from(_s: MeasureImageIntensitySettings) -> Self {
        MeasureImageIntensity {
            id: _s.id,
            channel: _s.channel,
        }
    }
}

impl From<MeasureImageQualitySettings> for MeasureImageQuality {
    fn from(_s: MeasureImageQualitySettings) -> Self {
        MeasureImageQuality {
            id: _s.id,
            channel: _s.channel,
        }
    }
}

impl From<MeasureImageTextureSettings> for MeasureImageTexture {
    fn from(_s: MeasureImageTextureSettings) -> Self {
        MeasureImageTexture {
            id: _s.id,
            channel: _s.channel,
            scale: _s.scale,
            gray_levels: _s.gray_levels,
            directions: TextureDirections::from(_s.directions),
        }
    }
}

impl From<MeasureObjectColocalizationSettings> for MeasureObjectColocalization {
    fn from(_s: MeasureObjectColocalizationSettings) -> Self {
        MeasureObjectColocalization {
            id: _s.id,
            objects: _s.objects,
            channel_a: _s.channel_a,
            channel_b: _s.channel_b,
            threshold_percent: _s.threshold_percent.clamp(0.0, 100.0),
            costes: CostesMethod::from(_s.costes),
        }
    }
}

impl From<MeasureObjectDistanceToParentSettings> for MeasureObjectDistanceToParent {
    fn from(_s: MeasureObjectDistanceToParentSettings) -> Self {
        MeasureObjectDistanceToParent {
            id: _s.id,
            children: _s.children,
            parent_class: _s.parent_class,
        }
    }
}

impl From<MeasureObjectNeighborsSettings> for MeasureObjectNeighbors {
    fn from(_s: MeasureObjectNeighborsSettings) -> Self {
        MeasureObjectNeighbors {
            id: _s.id,
            objects: _s.objects,
            neighbors: _s.neighbors,
            method: NeighborMethod::from(_s.method),
            distance: _s.distance,
        }
    }
}

impl From<MeasureObjectShapeSettings> for MeasureObjectShape {
    fn from(_s: MeasureObjectShapeSettings) -> Self {
        MeasureObjectShape {
            id: _s.id,
            objects: _s.objects,
        }
    }
}

impl From<MeasureObjectShollSettings> for MeasureObjectSholl {
    fn from(_s: MeasureObjectShollSettings) -> Self {
        MeasureObjectSholl {
            id: _s.id,
            objects: _s.objects,
            centre_from: _s.centre_from,
            ring_step: crate::utils::size_units::clamp_size(_s.ring_step, 0.1, 100000.0, _s.unit),
            first_radius: crate::utils::size_units::clamp_size(
                _s.first_radius,
                0.0,
                100000.0,
                _s.unit,
            ),
            last_radius: crate::utils::size_units::clamp_size(
                _s.last_radius,
                0.0,
                100000.0,
                _s.unit,
            ),
            unit: _s.unit,
        }
    }
}

impl From<MeasureObjectSkeletonSettings> for MeasureObjectSkeleton {
    fn from(_s: MeasureObjectSkeletonSettings) -> Self {
        MeasureObjectSkeleton {
            id: _s.id,
            objects: _s.objects,
            diameter_from: _s.diameter_from,
        }
    }
}

impl From<MeasureObjectTextureSettings> for MeasureObjectTexture {
    fn from(_s: MeasureObjectTextureSettings) -> Self {
        MeasureObjectTexture {
            id: _s.id,
            objects: _s.objects,
            channel: _s.channel,
            scale: _s.scale,
            gray_levels: _s.gray_levels,
            directions: TextureDirections::from(_s.directions),
        }
    }
}

impl From<MeasureTrackMotionSettings> for MeasureTrackMotion {
    fn from(_s: MeasureTrackMotionSettings) -> Self {
        MeasureTrackMotion {
            id: _s.id,
            objects: _s.objects,
            min_step: crate::utils::size_units::clamp_size(_s.min_step, 0.0, 100000.0, _s.unit),
            unit: _s.unit,
            average_over: _s.average_over,
            drift_reference: _s.drift_reference,
        }
    }
}

impl From<MedianSubtractSettings> for MedianSubtract {
    fn from(_s: MedianSubtractSettings) -> Self {
        MedianSubtract { radius: _s.radius }
    }
}

impl From<MorphologicalCommandSettings> for MorphologicalCommand {
    fn from(_s: MorphologicalCommandSettings) -> Self {
        MorphologicalCommand {
            op: MorphOps::from(_s.op),
            kernel_shape: KernelShapes::from(_s.kernel_shape),
            size: KernelSizing::from(_s.size),
        }
    }
}

impl From<ObjectMathSettings> for ObjectMath {
    fn from(_s: ObjectMathSettings) -> Self {
        ObjectMath {
            operation: ObjectSetOperation::from(_s.operation),
            input_class: _s.input_class,
            other_class: _s.other_class,
            other_filter_classes: _s.other_filter_classes,
            size_unit: _s.size_unit,
            min_overlap_size: _s.min_overlap_size,
            output_class: _s.output_class,
            keep_unmatched: _s.keep_unmatched,
        }
    }
}

impl From<PixelClassifierSettings> for PixelClassifier {
    fn from(_s: PixelClassifierSettings) -> Self {
        PixelClassifier {
            model_path: _s.model_path,
            segmentation_mapping: _s
                .segmentation_mapping
                .into_iter()
                .map(|v| v.into())
                .collect(),
            min_certainty: _s.min_certainty.clamp(0.0, 1.0),
        }
    }
}

impl From<PropagationSettings> for Propagation {
    fn from(_s: PropagationSettings) -> Self {
        Propagation {
            seeds: _s.seeds,
            growth_channel: _s.growth_channel,
            mask: _s.mask,
            regularization: _s.regularization.max(0.0),
            output_class: _s.output_class,
            exclude_at_edges: _s.exclude_at_edges,
        }
    }
}

impl From<RankFilterSettings> for RankFilter {
    fn from(_s: RankFilterSettings) -> Self {
        RankFilter {
            radius: _s.radius,
            filter_type: RankFilterType::from(_s.filter_type),
        }
    }
}

impl From<RelateObjectsSettings> for RelateObjects {
    fn from(_s: RelateObjectsSettings) -> Self {
        RelateObjects {
            child_classes: _s.child_classes,
            parent_classes: _s.parent_classes,
            rule: RelateRule::from(_s.rule),
            remove_without_parent: _s.remove_without_parent,
        }
    }
}

impl From<RollingBallSettings> for RollingBall {
    fn from(_s: RollingBallSettings) -> Self {
        RollingBall {
            radius: _s.radius.clamp(1.0, 64.0),
            ball_type: BallType::from(_s.ball_type),
            pre_smooth: _s.pre_smooth,
        }
    }
}

impl From<SaveImageSettings> for SaveImage {
    fn from(_s: SaveImageSettings) -> Self {
        SaveImage {
            name: _s.name,
            source: ImageSource::from(_s.source),
        }
    }
}

impl From<ScriptSettings> for Script {
    fn from(_s: ScriptSettings) -> Self {
        Script {
            source: _s.source,
            values: _s.values,
        }
    }
}

impl From<SegmentationMappingSettings> for SegmentationMapping {
    fn from(_s: SegmentationMappingSettings) -> Self {
        SegmentationMapping {
            model_class: _s.model_class,
            segmentation_class: _s.segmentation_class,
        }
    }
}

impl From<SkeletonizeObjectsSettings> for SkeletonizeObjects {
    fn from(_s: SkeletonizeObjectsSettings) -> Self {
        SkeletonizeObjects {
            input_class: _s.input_class,
            skeleton_class: _s.skeleton_class,
            branch_point_class: _s.branch_point_class,
            end_point_class: _s.end_point_class,
            min_branch_length: crate::utils::size_units::clamp_size(
                _s.min_branch_length,
                0.0,
                100000.0,
                _s.length_unit,
            ),
            length_unit: _s.length_unit,
        }
    }
}

impl From<SpotnetSettings> for Spotnet {
    fn from(_s: SpotnetSettings) -> Self {
        Spotnet {
            model_path: _s.model_path,
            segmentation_class: _s.segmentation_class,
            threshold: _s.threshold.clamp(0.0, 1.0),
            reference: SpotReference::from(_s.reference),
            piece_size: PieceSize::from(_s.piece_size),
            normalization: InputNormalization::from(_s.normalization),
        }
    }
}

impl From<StardistSettings> for Stardist {
    fn from(_s: StardistSettings) -> Self {
        Stardist {
            model_path: _s.model_path,
            segmentation_class: _s.segmentation_class,
            probability_threshold: _s.probability_threshold.clamp(0.0, 1.0),
            nms_threshold: _s.nms_threshold.clamp(0.0, 1.0),
            piece_size: PieceSize::from(_s.piece_size),
            normalization: InputNormalization::from(_s.normalization),
        }
    }
}

impl From<StructureTensorSettings> for StructureTensor {
    fn from(_s: StructureTensorSettings) -> Self {
        StructureTensor {
            mode: TensorMode::from(_s.mode),
            kernel_size: _s.kernel_size,
            sigma: _s.sigma,
        }
    }
}

impl From<SubtractReferenceChannelSettings> for SubtractReferenceChannel {
    fn from(_s: SubtractReferenceChannelSettings) -> Self {
        SubtractReferenceChannel {
            target: TargetSource::from(_s.target),
            reference_channel: _s.reference_channel,
            output: OutputImage::from(_s.output),
            alignment: Alignment::from(_s.alignment),
            interpolation: ShiftInterpolation::from(_s.interpolation),
            background: Background::from(_s.background),
            smoothing_sigma: _s.smoothing_sigma.clamp(0.0, 20.0),
            sharpness: Sharpness::from(_s.sharpness),
            target_extra_sigma: _s.target_extra_sigma.clamp(0.0, 20.0),
            reference_extra_sigma: _s.reference_extra_sigma.clamp(0.0, 20.0),
            camera_offset: CameraOffset::from(_s.camera_offset),
            saturation: Saturation::from(_s.saturation),
            factor: Factor::from(_s.factor),
            factor_scale: _s.factor_scale.clamp(0.0, 100.0),
            id: _s.id,
            estimation_scope: EstimationScope::from(_s.estimation_scope),
            edge_tolerance: _s.edge_tolerance.clamp(0.0, 10.0),
            only_brighter_reference: _s.only_brighter_reference,
            clip_negative: _s.clip_negative,
        }
    }
}

impl From<ThresholdSettings> for Threshold {
    fn from(_s: ThresholdSettings) -> Self {
        Threshold {
            id: _s.id,
            thresholds: _s.thresholds.into_iter().map(|v| v.into()).collect(),
        }
    }
}

impl From<ThresholdEntrySettings> for ThresholdEntry {
    fn from(_s: ThresholdEntrySettings) -> Self {
        ThresholdEntry {
            method: ThresholdMethod::from(_s.method),
            min_threshold: _s.min_threshold.clamp(0.0, 65535.0),
            max_threshold: _s.max_threshold.clamp(0.0, 65535.0),
            unit: _s.unit,
            segmentation_class: _s.segmentation_class,
            value_source: ThresholdValueSource::from(_s.value_source),
        }
    }
}

impl From<TraceFilamentsSettings> for TraceFilaments {
    fn from(_s: TraceFilamentsSettings) -> Self {
        TraceFilaments {
            seeds: _s.seeds,
            targets: _s.targets,
            output_class: _s.output_class,
            channel: _s.channel,
            follow_fibres: _s.follow_fibres,
            min_width: crate::utils::size_units::clamp_size(_s.min_width, 0.5, 1000.0, _s.unit),
            max_width: crate::utils::size_units::clamp_size(_s.max_width, 0.5, 1000.0, _s.unit),
            max_reach: crate::utils::size_units::clamp_size(_s.max_reach, 1.0, 100000.0, _s.unit),
            min_branch_length: crate::utils::size_units::clamp_size(
                _s.min_branch_length,
                0.0,
                100000.0,
                _s.unit,
            ),
            unit: _s.unit,
        }
    }
}

impl From<TrackKalmanSettings> for TrackKalman {
    fn from(_s: TrackKalmanSettings) -> Self {
        TrackKalman {
            object_class: _s.object_class,
            unit: _s.unit,
            initial_max_distance: _s.initial_max_distance.max(0.0),
            max_distance: _s.max_distance.max(0.0),
            max_gap_frames: _s.max_gap_frames,
            max_gap_distance: _s.max_gap_distance.max(0.0),
            position_noise: _s.position_noise.max(0.0),
            velocity_noise: _s.velocity_noise.max(0.0),
            merging: _s.merging,
            splitting: _s.splitting,
            merge_split_amount: MergeSplitAmount::from(_s.merge_split_amount),
            channel: _s.channel,
        }
    }
}

impl From<TrackLapSettings> for TrackLap {
    fn from(_s: TrackLapSettings) -> Self {
        TrackLap {
            object_class: _s.object_class,
            unit: _s.unit,
            max_distance: _s.max_distance.max(0.0),
            max_gap_frames: _s.max_gap_frames,
            max_gap_distance: _s.max_gap_distance.max(0.0),
            merging: _s.merging,
            splitting: _s.splitting,
            merge_split_amount: MergeSplitAmount::from(_s.merge_split_amount),
            channel: _s.channel,
        }
    }
}

impl From<TrackNearestNeighborSettings> for TrackNearestNeighbor {
    fn from(_s: TrackNearestNeighborSettings) -> Self {
        TrackNearestNeighbor {
            object_class: _s.object_class,
            unit: _s.unit,
            max_distance: _s.max_distance.max(0.0),
        }
    }
}

impl From<TrackOverlapSettings> for TrackOverlap {
    fn from(_s: TrackOverlapSettings) -> Self {
        TrackOverlap {
            object_class: _s.object_class,
            min_overlap: _s.min_overlap.clamp(0.01, 1.0),
            max_gap_frames: _s.max_gap_frames,
            merging: _s.merging,
            splitting: _s.splitting,
            merge_split_amount: MergeSplitAmount::from(_s.merge_split_amount),
            channel: _s.channel,
        }
    }
}

impl From<TransformObjectsSettings> for TransformObjects {
    fn from(_s: TransformObjectsSettings) -> Self {
        TransformObjects {
            function: TransformFunction::from(_s.function),
            input_class: _s.input_class,
            output_class: _s.output_class,
        }
    }
}

impl From<TranslateImageSettings> for TranslateImage {
    fn from(_s: TranslateImageSettings) -> Self {
        TranslateImage {
            dy: _s.dy.clamp(-1000.0, 1000.0),
            dx: _s.dx.clamp(-1000.0, 1000.0),
            interpolation: Interpolation::from(_s.interpolation),
            padding: Padding::from(_s.padding),
            pad_value: _s.pad_value.clamp(-65535.0, 65535.0),
        }
    }
}

impl From<UNetSettings> for UNet {
    fn from(_s: UNetSettings) -> Self {
        UNet {
            model_path: _s.model_path,
            segmentation_class: _s.segmentation_class,
            probability_threshold: _s.probability_threshold.clamp(0.0, 1.0),
            output_mode: UNetOutputMode::from(_s.output_mode),
            foreground_channel: _s.foreground_channel,
            boundary_channel: _s.boundary_channel,
            boundary_threshold: _s.boundary_threshold.clamp(0.0, 1.0),
            piece_size: PieceSize::from(_s.piece_size),
            normalization: InputNormalization::from(_s.normalization),
        }
    }
}

impl From<VesselnessSettings> for Vesselness {
    fn from(_s: VesselnessSettings) -> Self {
        Vesselness {
            min_width: crate::utils::size_units::clamp_size(
                _s.min_width,
                0.5,
                1000.0,
                _s.width_unit,
            ),
            max_width: crate::utils::size_units::clamp_size(
                _s.max_width,
                0.5,
                1000.0,
                _s.width_unit,
            ),
            width_steps: _s.width_steps,
            width_unit: _s.width_unit,
            polarity: LinePolarity::from(_s.polarity),
            blob_suppression: _s.blob_suppression.clamp(0.05, 5.0),
            noise_level: _s.noise_level.clamp(0.0, 1.0),
        }
    }
}

impl From<VoronoiSettings> for Voronoi {
    fn from(_s: VoronoiSettings) -> Self {
        Voronoi {
            centers: _s.centers,
            center_filter_classes: _s.center_filter_classes,
            mask: _s.mask,
            mask_filter_classes: _s.mask_filter_classes,
            output_class: _s.output_class,
            unit: _s.unit,
            max_radius: _s.max_radius,
            exclude_areas_at_the_edges: _s.exclude_areas_at_the_edges,
            exclude_areas_with_no_center: _s.exclude_areas_with_no_center,
        }
    }
}

impl From<WatershedSettings> for Watershed {
    fn from(_s: WatershedSettings) -> Self {
        Watershed {
            maximum_finder_tolerance: _s.maximum_finder_tolerance.clamp(0.1, 20.0),
            smoothing_sigma: _s.smoothing_sigma.clamp(0.0, 10.0),
            min_object_size: _s.min_object_size,
            seed_source: SeedSource::from(_s.seed_source),
        }
    }
}

impl From<WaveletSpotsSettings> for WaveletSpots {
    fn from(_s: WaveletSpotsSettings) -> Self {
        WaveletSpots {
            levels: _s.levels,
            first_level: _s.first_level,
            noise_factor: _s.noise_factor.clamp(0.0, 20.0),
            noise: WaveletNoise::from(_s.noise),
            output: WaveletOutput::from(_s.output),
        }
    }
}

impl From<WeightedDeviationSettings> for WeightedDeviation {
    fn from(_s: WeightedDeviationSettings) -> Self {
        WeightedDeviation {
            kernel_size: _s.kernel_size,
            sigma: _s.sigma,
        }
    }
}

// ============ INTO ALGORITHM ============

use crate::job::pipeline_step::PipelineStep;
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::pipeline_command::PipelineCommand;

/// The step `cmd` configures, ready to run.
pub fn into_pipeline_step(cmd: PipelineCommand) -> Result<PipelineStep, InternalErrors> {
    match cmd {
        PipelineCommand::AiObjectClassifier(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::AiObjectClassifier::from(settings),
        ))),
        PipelineCommand::Bandpass(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Bandpass::from(settings),
        ))),
        PipelineCommand::Blur(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Blur::from(settings),
        ))),
        PipelineCommand::Cellpose(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Cellpose::from(settings),
        ))),
        PipelineCommand::ClassifyObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ClassifyObjects::from(settings),
        ))),
        PipelineCommand::ColocalizeObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ColocalizeObjects::from(settings),
        ))),
        PipelineCommand::ColorDeconvolution(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ColorDeconvolution::from(settings),
        ))),
        PipelineCommand::ColorFilterCommand(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ColorFilterCommand::from(settings),
        ))),
        PipelineCommand::ColorToGrayscale(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ColorToGrayscale::from(settings),
        ))),
        PipelineCommand::ConnectedComponents(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ConnectedComponents::from(settings),
        ))),
        PipelineCommand::DifferenceOfGaussians(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::DifferenceOfGaussians::from(settings),
        ))),
        PipelineCommand::DistanceTransform(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::DistanceTransform::from(settings),
        ))),
        PipelineCommand::EdgeDetectionCanny(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::EdgeDetectionCanny::from(settings),
        ))),
        PipelineCommand::EdgeDetectionSobel(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::EdgeDetectionSobel::from(settings),
        ))),
        PipelineCommand::EnhanceContrast(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::EnhanceContrast::from(settings),
        ))),
        PipelineCommand::ExcludeImage(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ExcludeImage::from(settings),
        ))),
        PipelineCommand::ExtractObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ExtractObjects::from(settings),
        ))),
        PipelineCommand::FillHoles(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::FillHoles::from(settings),
        ))),
        PipelineCommand::FillObjectHoles(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::FillObjectHoles::from(settings),
        ))),
        PipelineCommand::FindMaxima(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::FindMaxima::from(settings),
        ))),
        PipelineCommand::GaussianBlur(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::GaussianBlur::from(settings),
        ))),
        PipelineCommand::GrowRegions(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::GrowRegions::from(settings),
        ))),
        PipelineCommand::Hessian(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Hessian::from(settings),
        ))),
        PipelineCommand::IlluminationCorrection(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::IlluminationCorrection::from(settings),
        ))),
        PipelineCommand::ImageCache(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ImageCache::from(settings),
        ))),
        PipelineCommand::ImageMath(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ImageMath::from(settings),
        ))),
        PipelineCommand::IntensityTransformation(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::IntensityTransformation::from(settings),
        ))),
        PipelineCommand::Laplacian(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Laplacian::from(settings),
        ))),
        PipelineCommand::LaplacianOfGaussian(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::LaplacianOfGaussian::from(settings),
        ))),
        PipelineCommand::LoadAnnotatedObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::LoadAnnotatedObjects::from(settings),
        ))),
        PipelineCommand::LoadChannel(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::LoadChannel::from(settings),
        ))),
        PipelineCommand::MeasureFilamentTree(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureFilamentTree::from(settings),
        ))),
        PipelineCommand::MeasureImageAreaOccupied(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureImageAreaOccupied::from(settings),
        ))),
        PipelineCommand::MeasureImageColocalization(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureImageColocalization::from(settings),
        ))),
        PipelineCommand::MeasureImageIntensity(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureImageIntensity::from(settings),
        ))),
        PipelineCommand::MeasureImageQuality(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureImageQuality::from(settings),
        ))),
        PipelineCommand::MeasureImageTexture(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureImageTexture::from(settings),
        ))),
        PipelineCommand::MeasureObjectColocalization(settings) => Ok(PipelineStep::Image(
            Box::new(crate::algos::MeasureObjectColocalization::from(settings)),
        )),
        PipelineCommand::MeasureObjectDistanceToParent(settings) => Ok(PipelineStep::Image(
            Box::new(crate::algos::MeasureObjectDistanceToParent::from(settings)),
        )),
        PipelineCommand::MeasureObjectNeighbors(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureObjectNeighbors::from(settings),
        ))),
        PipelineCommand::MeasureObjectShape(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureObjectShape::from(settings),
        ))),
        PipelineCommand::MeasureObjectSholl(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureObjectSholl::from(settings),
        ))),
        PipelineCommand::MeasureObjectSkeleton(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureObjectSkeleton::from(settings),
        ))),
        PipelineCommand::MeasureObjectTexture(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MeasureObjectTexture::from(settings),
        ))),
        PipelineCommand::MeasureTrackMotion(settings) => Ok(PipelineStep::Dataset(Box::new(
            crate::dataset::MeasureTrackMotion::from(settings),
        ))),
        PipelineCommand::MedianSubtract(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MedianSubtract::from(settings),
        ))),
        PipelineCommand::MorphologicalCommand(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::MorphologicalCommand::from(settings),
        ))),
        PipelineCommand::ObjectMath(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::ObjectMath::from(settings),
        ))),
        PipelineCommand::PixelClassifier(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::PixelClassifier::from(settings),
        ))),
        PipelineCommand::Propagation(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Propagation::from(settings),
        ))),
        PipelineCommand::RankFilter(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::RankFilter::from(settings),
        ))),
        PipelineCommand::RelateObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::RelateObjects::from(settings),
        ))),
        PipelineCommand::RollingBall(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::RollingBall::from(settings),
        ))),
        PipelineCommand::SaveImage(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::SaveImage::from(settings),
        ))),
        PipelineCommand::Script(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Script::from(settings),
        ))),
        PipelineCommand::SkeletonizeObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::SkeletonizeObjects::from(settings),
        ))),
        PipelineCommand::Spotnet(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Spotnet::from(settings),
        ))),
        PipelineCommand::Stardist(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Stardist::from(settings),
        ))),
        PipelineCommand::StructureTensor(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::StructureTensor::from(settings),
        ))),
        PipelineCommand::SubtractReferenceChannel(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::SubtractReferenceChannel::from(settings),
        ))),
        PipelineCommand::Threshold(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Threshold::from(settings),
        ))),
        PipelineCommand::TraceFilaments(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::TraceFilaments::from(settings),
        ))),
        PipelineCommand::TrackKalman(settings) => Ok(PipelineStep::Dataset(Box::new(
            crate::dataset::TrackKalman::from(settings),
        ))),
        PipelineCommand::TrackLap(settings) => Ok(PipelineStep::Dataset(Box::new(
            crate::dataset::TrackLap::from(settings),
        ))),
        PipelineCommand::TrackNearestNeighbor(settings) => Ok(PipelineStep::Dataset(Box::new(
            crate::dataset::TrackNearestNeighbor::from(settings),
        ))),
        PipelineCommand::TrackOverlap(settings) => Ok(PipelineStep::Dataset(Box::new(
            crate::dataset::TrackOverlap::from(settings),
        ))),
        PipelineCommand::TransformObjects(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::TransformObjects::from(settings),
        ))),
        PipelineCommand::TranslateImage(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::TranslateImage::from(settings),
        ))),
        PipelineCommand::UNet(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::UNet::from(settings),
        ))),
        PipelineCommand::Vesselness(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Vesselness::from(settings),
        ))),
        PipelineCommand::Voronoi(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Voronoi::from(settings),
        ))),
        PipelineCommand::Watershed(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::Watershed::from(settings),
        ))),
        PipelineCommand::WaveletSpots(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::WaveletSpots::from(settings),
        ))),
        PipelineCommand::WeightedDeviation(settings) => Ok(PipelineStep::Image(Box::new(
            crate::algos::WeightedDeviation::from(settings),
        ))),
    }
}

/// The image step `cmd` configures - an error for a dataset step, which
/// doesn't run per image.
pub fn into_algorithm(cmd: PipelineCommand) -> Result<Box<dyn ImageAlgorithm>, InternalErrors> {
    match into_pipeline_step(cmd)? {
        PipelineStep::Image(algo) => Ok(algo),
        PipelineStep::Dataset(algo) => Err(InternalErrors::InvalidArgument(format!(
            "{} is a dataset step: it runs once after all images, not per image",
            algo.name()
        ))),
    }
}
