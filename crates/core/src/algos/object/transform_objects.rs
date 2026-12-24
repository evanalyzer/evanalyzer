//! # Object Transform Module
//!
//! Provides functionality for reshaping Regions of Interest (ROIs): scaling them, snapping a
//! circle around them, replacing them with a fitted ellipse or their bounding box, cutting
//! them into equal parts (evenly or fitted to a channel's pattern), or spanning the
//! four-cornered area from them to the nearest objects of a class on either side.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-05-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! ## Overview
//! This module implements geometric transforms that change an object's shape and/or size while
//! keeping its bounding-box center fixed. Depending on the configured output class, the
//! transformed shape either replaces the input object in place or is added as a new, separate object.
//!
use crate::ImageDimensionality;
use crate::image::ImageSize;
use crate::pipeline::pipeline_cache::GlobalPipelineCache;
use crate::utils::size_units::SizeUnitsExt;
use crate::{
    algos::{ExecutionScope, ImageAlgorithm},
    image::PixelSizes,
    object::{Object, ObjectInit, TransformedGeometry},
};
use evanalyzer_cfg::core_types::{
    CitationMetadata, ImageChannelIdx, InternalErrors, ObjectClass, ObjectId, SizeUnits,
};
use macros::CommandsMeta;

/// Each variant carries only the parameters it actually uses, so there's no shared field whose
/// meaning shifts depending on which function is selected (e.g. a "factor" that's a unitless
/// multiplier for `Scale` but a length in `size_unit` for `SnapArea`).
#[derive(CommandsMeta)]
pub enum TransformFunction {
    /// Scale the object by the given scale factor.
    ///
    /// Shape keeps and center of the object keeps the same, it is just shrinked or expanded.
    Scale {
        /// Unitless scale factor
        #[cmdsmeta(default = 1.0, min = 0.0, max = 65535.0, step = 1.0)]
        factor: f32,
    },

    /// Draws a circle around the object which is `extra_size` bigger than the object's bounding box.
    SnapArea {
        /// Size added on top of the object's bounding-box diameter
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        extra_size: f32,
        /// Unit `extra_size` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "extra_size")]
        unit: SizeUnits,
    },

    /// Draws a circle around the object's bounding box, with `min_diameter` as the minimum diameter.
    MinCircle {
        /// Minimum circle diameter
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        min_diameter: f32,
        /// Unit `min_diameter` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "min_diameter")]
        unit: SizeUnits,
    },

    /// Draws a circle with exactly `diameter` as diameter around the object.
    ///
    /// If `diameter` is 0, the object's bounding box is used as the diameter instead.
    DrawCircle {
        /// Circle diameter (0 = use the object's bounding box)
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        diameter: f32,
        /// Unit `diameter` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "diameter")]
        unit: SizeUnits,
    },

    /// Replaces the object with the ellipse fitted to its mask.
    FittingEllipse {
        /// Unitless scale factor for the fitted ellipse
        #[cmdsmeta(default = 1.0, min = 0.0, max = 65535.0, step = 1.0)]
        scale: f32,
    },

    /// Grows the object outward by `margin`, following its actual contour (standard flat
    /// dilation with a disk structuring element) - unlike `Scale`, irregular shapes
    /// grow by a uniform margin instead of being stretched proportionally.
    Expand {
        /// Margin added on every side of the mask's contour
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        margin: f32,
        /// Unit `margin` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "margin")]
        unit: SizeUnits,
    },

    /// Grows the objects outward by `margin` without growing into each other: every
    /// background pixel within `margin` of an object goes to the nearest object, so
    /// neighbouring objects split the space between them instead of overlapping.
    /// With a large margin the objects grow until they touch.
    ExpandWithoutOverlap {
        /// How far the objects grow at most
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        margin: f32,
        /// Unit `margin` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "margin")]
        unit: SizeUnits,
    },

    /// Shrinks the object inward by `margin`, following its actual contour (standard flat
    /// erosion with a disk structuring element).
    Shrink {
        /// Margin removed from every side of the mask's contour
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        margin: f32,
        /// Unit `margin` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "margin")]
        unit: SizeUnits,
    },

    /// Replaces the object with its filled bounding box, grown by `margin` on every side
    /// (clipped to the image) - e.g. a rectangular area around a band or a lane.
    BoundingBox {
        /// Margin added on every side of the bounding box
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        margin: f32,
        /// Unit `margin` is expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "margin")]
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
    Split {
        /// Columns: strips side by side (cut along x); Rows: strips one above the other
        #[cmdsmeta(default = SplitDirection::Columns)]
        direction: SplitDirection,
        /// Box: straight cuts across the bounding box; Four corners: cuts that lean with the object's sides
        #[cmdsmeta(default = SplitShape::Box)]
        shape: SplitShape,
        /// How many parts: a fixed number, or found in the image
        count: SplitCount,
        /// Where the cuts go: evenly from the object's edge, or shifted to fit a channel's pattern
        placement: SplitPlacement,
    },

    /// Replaces the object with the four-cornered area from it to the nearest object of
    /// `reach_class` on either side - e.g. a blot's band row into the area from ladder to
    /// ladder, following the blot when it is tilted:
    ///
    /// - The two short edges are the facing sides of the nearest `reach_class` object on
    ///   each side (one beside the object, within its extent across): a straight line
    ///   fitted to that side over the reached object's whole length, so a leaning ladder
    ///   gives a leaning edge, placed `gap` in front of its pixels.
    /// - The two long edges are parallel lines square to the reached objects' mean lean
    ///   that hold all of the object's pixels, grown by `margin`. A band row's own outline
    ///   (smears, weak lanes) says little about a tilt, the reached objects do. With no
    ///   object reached, they are the thinnest such strip (within 45°) instead.
    ///
    /// A side without such an object takes the object's own outermost pixel there (at the
    /// other side's lean, else square to the long edges), or removes the object - see
    /// `missing_side`. An untilted object without objects to reach gives its bounding box
    /// grown by `margin` across.
    Span {
        /// Columns: reaches left and right; Rows: reaches up and down
        #[cmdsmeta(default = SplitDirection::Columns)]
        direction: SplitDirection,
        /// The objects the area reaches to (e.g. the ladders)
        reach_class: ObjectClass,
        /// A side without an object to reach: the object's own edge, or no area at all
        #[cmdsmeta(default = SpanMissingSide::OwnEdge)]
        missing_side: SpanMissingSide,
        /// Space left free in front of a reached object
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        gap: f32,
        /// Added to both long edges (above and below for Columns)
        #[cmdsmeta(default = 0.0, min = 0.0, max = 65535.0, step = 1.0)]
        margin: f32,
        /// Unit `gap` and `margin` are expressed in
        #[cmdsmeta(default = SizeUnits::NanoMeter)]
        #[cmdsmeta(unit_of = "gap, margin")]
        unit: SizeUnits,
    },
}

/// What [`TransformFunction::Span`] does on a side without an object to reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanMissingSide {
    /// The area ends at the object's own outermost pixel on that side.
    OwnEdge,
    /// The object gives no area (in place: it is removed).
    Remove,
}

/// Where [`TransformFunction::Split`] puts its cuts.
#[derive(Debug, Clone, Copy, PartialEq, CommandsMeta)]
pub enum SplitPlacement {
    /// The parts side by side from the object's edge: the box divided evenly.
    Even,
    /// The parts keep their width, the whole row of them is shifted by up to
    /// half a part to where `channel`'s bright content sits in the middle of
    /// the parts and the dark gaps at the cuts (see [`fit_split_shift`]) -
    /// e.g. lanes that don't start right at the area's edge. A part shifted
    /// over the object's edge is cut there; the strip left over at the other
    /// edge belongs to no part. A flat channel keeps the even cuts.
    FitToChannel {
        /// The channel whose pattern the parts are fitted to
        channel: ImageChannelIdx,
    },
}

/// What [`TransformFunction::Split`] divides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitShape {
    /// The object's bounding box: the cuts are straight lines across it (along y for
    /// Columns).
    Box,
    /// The object's four corners - e.g. an area from Span on a tilted blot: the first and
    /// last edge along the direction (top and bottom for Columns) are divided into equal
    /// shares, and each cut joins the points the same share along both, so the cuts lean
    /// from the one side's lean to the other's. The corners are the object's outermost
    /// pixels towards its four corners; an object that isn't close to four-cornered (its
    /// area more than 10 % off theirs) is divided as a Box instead. Placement and Auto
    /// count read the channel along the same leaning strips.
    FourCorners,
}

/// How [`TransformFunction::Split`] cuts an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    /// Strips side by side, cut along x (e.g. vertical lanes).
    Columns,
    /// Strips one above the other, cut along y.
    Rows,
}

/// How many parts [`TransformFunction::Split`] cuts an object into.
#[derive(Debug, Clone, Copy, PartialEq, CommandsMeta)]
pub enum SplitCount {
    /// Always this many parts.
    Manual {
        #[cmdsmeta(default = 2, min = 1, max = 1000, step = 1)]
        parts: usize,
    },
    /// The number of parts that fits the object's repeating pattern in `channel` best:
    /// the channel's mean per column (per row for Rows) inside the object is a profile,
    /// and of `min_parts`..=`max_parts` the count whose part width repeats in it most
    /// clearly wins (see [`auto_split_count`]). For regular strips with visible gaps
    /// between them; with empty or touching parts (e.g. many blots) use Manual.
    Auto {
        /// The channel whose pattern is looked at
        channel: ImageChannelIdx,
        #[cmdsmeta(default = 2, min = 2, max = 1000, step = 1)]
        min_parts: usize,
        #[cmdsmeta(default = 24, min = 2, max = 1000, step = 1)]
        max_parts: usize,
    },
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
#[derive(CommandsMeta)]
#[cmdsmeta(category = "object")]
pub struct TransformObjects {
    /// Geometric transform applied to each input object
    #[cmdsmeta(summary = true)]
    pub function: TransformFunction,

    /// ROIs carrying this class are the input to the transform
    pub input_class: ObjectClass,

    /// If unset, the transformed shape replaces the input object in place.
    ///
    /// If set, a new object carrying this class is created for each transformed input object instead,
    /// leaving the input object untouched.
    #[cmdsmeta(default = ObjectClass::Unset)]
    pub output_class: ObjectClass,
}

impl ImageAlgorithm for TransformObjects {
    fn execute(
        &self,
        ctx: &mut crate::pipeline::pipeline_context::PipelineContext,
        cache: &mut crate::pipeline::pipeline_cache::GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        if self.input_class == ObjectClass::Unset {
            return Ok(());
        }

        let image_size = ctx.full_image_size();
        let px_sizes = ctx.pixel_sizes().clone();

        // Same decision for every matching object, so it's hoisted out of the loop.
        let replace_in_place =
            self.output_class == ObjectClass::Unset || self.output_class == self.input_class;

        let target_ids: Vec<ObjectId> = cache
            .object_cache
            .iter()
            .filter(|(_, object)| object.is_of(&self.input_class, ctx.scope))
            .map(|(id, _)| id.clone())
            .collect();

        let mut new_objects: Vec<Object> = Vec::new();
        let mut to_remove: Vec<ObjectId> = Vec::new();

        // Expanding without overlap decides every object's new pixels together.
        let mut grown = match &self.function {
            TransformFunction::ExpandWithoutOverlap { margin, unit } => {
                // Not whole pixels: a fractional distance counts (2.5 px reaches
                // the diagonal neighbours 2 px over and 1 px up).
                let margin = unit.length_px(*margin, &px_sizes) as f64;
                let (ids, objects): (Vec<ObjectId>, Vec<&Object>) = target_ids
                    .iter()
                    .filter_map(|id| cache.object_cache.get(id).map(|o| (id.clone(), o)))
                    .unzip();
                ids.into_iter()
                    .zip(expand_without_overlap(&objects, margin, image_size))
                    .collect()
            }
            _ => std::collections::HashMap::new(),
        };

        // The objects a span may reach, their facing sides worked out once.
        let reachable: Vec<ReachEdges> = match &self.function {
            TransformFunction::Span {
                direction,
                reach_class,
                ..
            } if *reach_class != ObjectClass::Unset => cache
                .object_cache
                .iter()
                .filter(|(_, object)| object.is_of(reach_class, ctx.scope))
                .filter_map(|(id, object)| {
                    ReachEdges::of(id, object, *direction == SplitDirection::Columns)
                })
                .collect(),
            _ => Vec::new(),
        };

        for id in target_ids {
            let Some(object) = cache.object_cache.get(&id) else {
                continue;
            };
            if let TransformFunction::Split {
                direction,
                shape,
                count,
                placement,
            } = &self.function
            {
                let parts = split_geometries(
                    object, *direction, *shape, count, placement, cache, image_size,
                );
                let template = object.clone();
                for geometry in parts {
                    let mut part = if replace_in_place {
                        // The parts take the input's place: its classes and links.
                        let mut part = template.clone();
                        part.id = ObjectId::next();
                        apply_geometry(&mut part, geometry);
                        part
                    } else {
                        let mut part = new_object_from(&template, geometry);
                        part.add_object_class(self.output_class, ctx.scope)?;
                        part
                    };
                    part.intensities = part.measure_intensities(cache);
                    new_objects.push(part);
                }
                if replace_in_place {
                    to_remove.push(id);
                }
                continue;
            }
            let geometry = match (&self.function, grown.remove(&id)) {
                (_, Some(geometry)) => geometry,
                (
                    TransformFunction::Span {
                        direction,
                        missing_side,
                        gap,
                        margin,
                        unit,
                        ..
                    },
                    None,
                ) => {
                    let to_px = |v: f32| unit.length_px(v, &px_sizes) as f64;
                    span_geometry(
                        object,
                        &id,
                        *direction == SplitDirection::Columns,
                        &reachable,
                        *missing_side,
                        to_px(*gap),
                        to_px(*margin),
                        image_size,
                    )
                    // No area: removed like an empty transform.
                    .unwrap_or_default()
                }
                (_, None) => self.transform_geometry(object, image_size, &px_sizes),
            };
            // No pixels left: not an object, so nothing to create or measure.
            if geometry.area == 0 {
                if replace_in_place {
                    to_remove.push(id);
                }
                continue;
            }

            // Build the transformed shape as its own (not-yet-inserted) object so
            // intensities can be sampled against the *new* mask via
            // `measure_intensities` before mutating the cache - `cache` can't be
            // borrowed both mutably (to update the cached object) and immutably (to read
            // channel data) at the same time.
            let transformed = new_object_from(object, geometry.clone());
            let intensities = transformed.measure_intensities(cache);

            if replace_in_place {
                if let Some(object) = cache.object_cache.get_mut(&id) {
                    apply_geometry(object, geometry);
                    object.intensities = intensities;
                }
            } else {
                let mut new_object = transformed;
                new_object.intensities = intensities;
                new_object.add_object_class(self.output_class, ctx.scope)?;
                new_objects.push(new_object);
            }
        }

        for id in to_remove {
            cache.object_cache.remove(&id);
        }
        for object in new_objects {
            cache.object_cache.insert(object.id.clone(), object);
        }

        Ok(())
    }

    fn name(&self) -> &'static str {
        "Transform Objects"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        match self.function {
            // Nearest-object expansion, computed with the exact feature transform.
            TransformFunction::ExpandWithoutOverlap { .. } => vec![
                &CitationMetadata::DANMAYR,
                &CitationMetadata::CELLPROFILER,
                &CitationMetadata::MAURER_2003,
            ],
            _ => vec![&CitationMetadata::DANMAYR],
        }
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::WholeImage
    }
}

impl TransformObjects {
    /// Computes the transformed mask geometry for a single object according to `self.function`.
    fn transform_geometry(
        &self,
        object: &Object,
        image_size: ImageSize,
        px_sizes: &PixelSizes,
    ) -> TransformedGeometry {
        // Whole pixels, rounded down.
        let whole_px =
            |value: f32, unit: &SizeUnits| unit.length_px(value, px_sizes) as usize as f32;

        match &self.function {
            TransformFunction::Scale { factor } => {
                object.scaled_geometry(*factor, *factor, image_size)
            }
            TransformFunction::SnapArea { extra_size, unit } => {
                let extra = whole_px(*extra_size, unit);
                object.circle_geometry(bbox_max_dimension(object) + extra, image_size)
            }
            TransformFunction::MinCircle { min_diameter, unit } => {
                let min_diameter = whole_px(*min_diameter, unit);
                object.circle_geometry(bbox_max_dimension(object).max(min_diameter), image_size)
            }
            TransformFunction::DrawCircle { diameter, unit } => {
                let diameter = whole_px(*diameter, unit);
                let diameter = if diameter == 0.0 {
                    bbox_max_dimension(object)
                } else {
                    diameter
                };
                object.circle_geometry(diameter, image_size)
            }
            TransformFunction::FittingEllipse { scale } => {
                let scale = if *scale > 1.0 { *scale } else { 1.0 };
                object.fitting_ellipse_geometry(scale, image_size)
            }
            TransformFunction::Expand { margin, unit } => {
                let margin = whole_px(*margin, unit);
                object.dilated_geometry(margin, image_size)
            }
            TransformFunction::Shrink { margin, unit } => {
                let margin = whole_px(*margin, unit);
                object.eroded_geometry(margin, image_size)
            }
            TransformFunction::BoundingBox { margin, unit } => {
                let margin = whole_px(*margin, unit) as u32;
                object.bounding_box_geometry(margin, image_size)
            }
            // Many parts per object (`split_geometries`), handled in `execute`.
            TransformFunction::Split { .. } => unreachable!("split in execute"),
            // Needs the objects it reaches (`span_geometry`), handled in `execute`.
            TransformFunction::Span { .. } => unreachable!("span in execute"),
            // Decided for all objects together (`expand_without_overlap`).
            TransformFunction::ExpandWithoutOverlap { .. } => TransformedGeometry {
                bbox: object.bbox,
                mask_data: object.mask_data.clone(),
                area: object.area,
                touches_edge: object.touches_edge,
                sum_x: object.sum_x,
                sum_y: object.sum_y,
                sum_x2: object.sum_x2,
                sum_y2: object.sum_y2,
                sum_xy: object.sum_xy,
            },
        }
    }
}

/// Side length of the blocks `expand_without_overlap` works in (plus the
/// margin around each), so a whole slide never needs one raster of its size.
const EXPAND_BLOCK: usize = 2048;

/// The grown shape of each of `objects` (same order): every background
/// pixel - covered by none of them - within `margin` pixels (Euclidean) of
/// an object pixel goes to the object of the nearest such pixel
/// (`distance <= margin`). The nearest pixel comes from the exact Euclidean
/// feature transform, which resolves ties the same way as SciPy's
/// `distance_transform_edt` indices, so a pixel two objects are equally
/// near goes to a well-defined one. Where objects overlap, a pixel counts as
/// the later one's.
///
/// Worked out in blocks of `EXPAND_BLOCK`², each with `margin` around it:
/// the nearest object pixel of a pixel that is within `margin` of one lies
/// in that border, so a block decides its pixels exactly as the whole image
/// would.
fn expand_without_overlap(
    objects: &[&Object],
    margin: f64,
    image_size: ImageSize,
) -> Vec<TransformedGeometry> {
    expand_without_overlap_in_blocks(objects, margin, image_size, EXPAND_BLOCK)
}

/// [`expand_without_overlap`] in blocks of `block`² pixels.
fn expand_without_overlap_in_blocks(
    objects: &[&Object],
    margin: f64,
    image_size: ImageSize,
    block: usize,
) -> Vec<TransformedGeometry> {
    let (width, height) = (image_size.width, image_size.height);
    let mut added: Vec<Vec<(u32, u32)>> = vec![Vec::new(); objects.len()];
    if margin > 0.0 && width > 0 && height > 0 && !objects.is_empty() {
        let halo = margin.ceil() as usize;
        for by in (0..height).step_by(block) {
            for bx in (0..width).step_by(block) {
                let window = [bx, by, (bx + block).min(width), (by + block).min(height)];
                expand_block(objects, margin, halo, window, [width, height], &mut added);
            }
        }
    }
    objects
        .iter()
        .zip(added)
        .map(|(object, pixels)| grown_geometry(object, &pixels, image_size))
        .collect()
}

/// `expand_without_overlap` for the pixels of `block` (`[x0, y0, x1, y1)`):
/// adds each background pixel within `margin` to its nearest object's
/// `added` pixels.
fn expand_block(
    objects: &[&Object],
    margin: f64,
    halo: usize,
    block: [usize; 4],
    [width, height]: [usize; 2],
    added: &mut [Vec<(u32, u32)>],
) {
    use crate::algos::libs::feature_transform::nearest_features_by_row;
    let [bx0, by0, bx1, by1] = block;
    let (wx0, wy0) = (bx0.saturating_sub(halo), by0.saturating_sub(halo));
    let (wx1, wy1) = ((bx1 + halo).min(width), (by1 + halo).min(height));
    let (ww, wh) = (wx1 - wx0, wy1 - wy0);
    // The window's labels: object index + 1, 0 for the background.
    let mut labels = vec![0u32; ww * wh];
    let mut any = false;
    for (index, object) in objects.iter().enumerate() {
        let [ox0, oy0, ox1, oy1] = object.bbox.map(|v| v as usize);
        if ox1 < wx0 || oy1 < wy0 || ox0 >= wx1 || oy0 >= wy1 {
            continue;
        }
        let ow = ox1 - ox0 + 1;
        for y in oy0.max(wy0)..=oy1.min(wy1 - 1) {
            for x in ox0.max(wx0)..=ox1.min(wx1 - 1) {
                if object
                    .mask_data
                    .get((y - oy0) * ow + (x - ox0))
                    .is_some_and(|b| *b)
                {
                    labels[(y - wy0) * ww + (x - wx0)] = index as u32 + 1;
                    any = true;
                }
            }
        }
    }
    if !any {
        return;
    }
    // Only the block's rows are needed, not its border's: each as it is
    // worked out (no grid of nearest features).
    let is_feature = |x: usize, y: usize| labels[y * ww + x] != 0;
    nearest_features_by_row(ww, wh, by0 - wy0..by1 - wy0, is_feature, |ly, nearest| {
        let y = ly + wy0;
        let row_labels = &labels[ly * ww..(ly + 1) * ww];
        for x in bx0..bx1 {
            let lx = x - wx0;
            if row_labels[lx] != 0 {
                continue;
            }
            let [r, c] = nearest[lx];
            if r < 0 {
                continue;
            }
            let (dr, dc) = ((r as i64 - ly as i64) as f64, (c as i64 - lx as i64) as f64);
            if (dr * dr + dc * dc).sqrt() <= margin {
                let label = labels[r as usize * ww + c as usize];
                added[label as usize - 1].push((x as u32, y as u32));
            }
        }
    });
}

/// `object` with `added` pixels (outside it) set as well.
fn grown_geometry(
    object: &Object,
    added: &[(u32, u32)],
    image_size: ImageSize,
) -> TransformedGeometry {
    let [mut x0, mut y0, mut x1, mut y1] = object.bbox;
    for &(x, y) in added {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    use bitvec::field::BitField;
    let w = (x1 - x0 + 1) as usize;
    let mut mask =
        bitvec::vec::BitVec::<u64, bitvec::order::Lsb0>::repeat(false, w * (y1 - y0 + 1) as usize);
    let mut geometry = TransformedGeometry::default();
    let (max_x, max_y) = (image_size.width as u32 - 1, image_size.height as u32 - 1);
    // Whole numbers: the same sums in any order.
    let add = |geometry: &mut TransformedGeometry, x: u32, y: u32| {
        let (xu, yu) = (x as u64, y as u64);
        geometry.area += 1;
        geometry.sum_x += xu;
        geometry.sum_y += yu;
        geometry.sum_x2 += xu * xu;
        geometry.sum_y2 += yu * yu;
        geometry.sum_xy += xu * yu;
        geometry.touches_edge |= x == 0 || y == 0 || x == max_x || y == max_y;
    };
    // The object's own pixels a row at a time: copied, and read 64 bits at
    // a time (a mask shorter than its box: the rest is not set).
    let [ox0, oy0, ox1, oy1] = object.bbox;
    let ow = (ox1 - ox0 + 1) as usize;
    let own = &object.mask_data;
    for row in 0..(oy1 - oy0 + 1) as usize {
        let start = row * ow;
        if start >= own.len() {
            break;
        }
        let bits = &own[start..(start + ow).min(own.len())];
        let y = oy0 + row as u32;
        let to = (y - y0) as usize * w + (ox0 - x0) as usize;
        mask[to..to + bits.len()].copy_from_bitslice(bits);
        for (k, chunk) in bits.chunks(64).enumerate() {
            let mut word: u64 = chunk.load_le();
            while word != 0 {
                let x = ox0 + (k * 64) as u32 + word.trailing_zeros();
                word &= word - 1;
                add(&mut geometry, x, y);
            }
        }
    }
    for &(x, y) in added {
        mask.set((y - y0) as usize * w + (x - x0) as usize, true);
        add(&mut geometry, x, y);
    }
    geometry.touches_edge |= object.touches_edge;
    geometry.bbox = [x0, y0, x1, y1];
    geometry.mask_data = mask;
    geometry
}

/// Overwrites `object`'s geometry fields with `geometry` and recomputes the derived metrics
/// (perimeter, fitted ellipse) that depend on them.
fn apply_geometry(object: &mut Object, geometry: TransformedGeometry) {
    object.bbox = geometry.bbox;
    object.mask_data = geometry.mask_data;
    object.area = geometry.area;
    object.touches_edge = geometry.touches_edge;
    object.sum_x = geometry.sum_x;
    object.sum_y = geometry.sum_y;
    object.sum_x2 = geometry.sum_x2;
    object.sum_y2 = geometry.sum_y2;
    object.sum_xy = geometry.sum_xy;
    object.finalize_geometry();
}

/// A new object (new id, no classes or links) of `geometry`, with `source`'s
/// segmentation class and plane.
fn new_object_from(source: &Object, geometry: TransformedGeometry) -> Object {
    Object::new(ObjectInit {
        id: ObjectId::next(),
        segmentation_class: source.segmentation_class,
        plane: source.plane,
        bbox: geometry.bbox,
        area: geometry.area,
        mask_data: geometry.mask_data,
        touches_edge: geometry.touches_edge,
        sum_x: geometry.sum_x,
        sum_y: geometry.sum_y,
        sum_x2: geometry.sum_x2,
        sum_y2: geometry.sum_y2,
        sum_xy: geometry.sum_xy,
        ..Default::default()
    })
}

/// The parts of `object` cut by [`TransformFunction::Split`], in order along
/// `direction`; strips without pixels of the object give none.
fn split_geometries(
    object: &Object,
    direction: SplitDirection,
    shape: SplitShape,
    count: &SplitCount,
    placement: &SplitPlacement,
    cache: &GlobalPipelineCache,
    image_size: ImageSize,
) -> Vec<TransformedGeometry> {
    let [x0, y0, x1, y1] = object.bbox;
    let columns = direction == SplitDirection::Columns;
    let quad = match shape {
        SplitShape::Box => None,
        SplitShape::FourCorners => {
            let quad = Quad::of(object, columns);
            if quad.is_none() {
                log::warn!(
                    "Split: an object at {:?} is not four-cornered, it is divided as a box",
                    object.bbox
                );
            }
            quad
        }
    };
    let (start, extent) = match &quad {
        Some(quad) => (0, quad.extent),
        None if columns => (x0, (x1 - x0 + 1) as usize),
        None => (y0, (y1 - y0 + 1) as usize),
    };
    // Each pixel's place along the object, in pixels from its first edge.
    let place = |x: usize, y: usize| match &quad {
        Some(quad) => quad.place(x, y, columns),
        None if columns => (x - x0 as usize) as f64 + 0.5,
        None => (y - y0 as usize) as f64 + 0.5,
    };
    let profile =
        |channel: &ImageChannelIdx| object_profile(object, extent, &place, channel.0 as i32, cache);
    let parts = match count {
        SplitCount::Manual { parts } => *parts,
        SplitCount::Auto {
            channel,
            min_parts,
            max_parts,
        } => auto_split_count(&profile(channel), *min_parts, *max_parts),
    }
    // Never more parts than pixels to cut.
    .clamp(1, extent);
    let cuts: Vec<usize> = match placement {
        SplitPlacement::Even => (0..=parts).map(|k| k * extent / parts).collect(),
        SplitPlacement::FitToChannel { channel } => {
            let shift = fit_split_shift(&profile(channel), parts);
            let width = extent as f64 / parts as f64;
            (0..=parts)
                .map(|k| {
                    (shift as f64 + k as f64 * width)
                        .round()
                        .clamp(0.0, extent as f64) as usize
                })
                .collect()
        }
    };
    cuts.windows(2)
        .filter(|cut| cut[1] > cut[0])
        .map(|cut| match &quad {
            Some(quad) => quad.part_geometry(object, columns, cut[0], cut[1], image_size),
            None => {
                let (from, to) = (start + cut[0] as u32, start + cut[1] as u32 - 1);
                object.strip_geometry(columns, from, to, image_size)
            }
        })
        .filter(|geometry| geometry.area > 0)
        .collect()
}

/// The four corners [`SplitShape::FourCorners`] divides an object by, in
/// `(u, v)` (`u` along the split, `v` across), at the outer corners of the
/// corner pixels: `first` the edge at the lowest `v` (top for Columns),
/// `last` the one at the highest.
struct Quad {
    first: [(f64, f64); 2],
    last: [(f64, f64); 2],
    /// The mean length of the two edges, in pixels: how many pixels are cut.
    extent: usize,
}

/// `a × b` of two 2D vectors.
fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

impl Quad {
    /// The corners of `object`: of its pixels, the outermost towards each
    /// corner of its box (extremes of `u/W ± v/H`); `None` when the four
    /// corners' area is more than 10 % off the object's.
    fn of(object: &Object, columns: bool) -> Option<Self> {
        let lines = line_ranges(object, !columns);
        let [x0, y0, x1, y1] = object.bbox.map(f64::from);
        let (w, h) = if columns {
            (x1 - x0 + 1.0, y1 - y0 + 1.0)
        } else {
            (y1 - y0 + 1.0, x1 - x0 + 1.0)
        };
        let points = lines
            .iter()
            .flat_map(|&(v, lo, hi)| [(lo as f64, v as f64), (hi as f64, v as f64)]);
        let extreme = |score: &dyn Fn((f64, f64)) -> f64| {
            points
                .clone()
                .min_by(|a, b| score(*a).total_cmp(&score(*b)))
                .expect("an object has pixels")
        };
        let first_low = extreme(&|(u, v)| u / w + v / h);
        let last_high = extreme(&|(u, v)| -(u / w + v / h));
        let last_low = extreme(&|(u, v)| u / w - v / h);
        let first_high = extreme(&|(u, v)| -(u / w - v / h));
        let quad = Self {
            first: [
                (first_low.0 - 0.5, first_low.1 - 0.5),
                (first_high.0 + 0.5, first_high.1 - 0.5),
            ],
            last: [
                (last_low.0 - 0.5, last_low.1 + 0.5),
                (last_high.0 + 0.5, last_high.1 + 0.5),
            ],
            extent: 0,
        };
        // Shoelace over first low → first high → last high → last low.
        let ring = [quad.first[0], quad.first[1], quad.last[1], quad.last[0]];
        let area = (0..4)
            .map(|i| cross(ring[i], ring[(i + 1) % 4]))
            .sum::<f64>()
            .abs()
            / 2.0;
        let pixels = object.area as f64;
        if pixels == 0.0 || (area - pixels).abs() > 0.1 * pixels {
            return None;
        }
        let length =
            ((quad.first[1].0 - quad.first[0].0) + (quad.last[1].0 - quad.last[0].0)) / 2.0;
        (length >= 1.0).then_some(Self {
            extent: length.round() as usize,
            ..quad
        })
    }

    /// The share `f` (0 at the low side, 1 at the high side) of the line
    /// through the pixel centre `p` that joins `first(f)` and `last(f)`, the
    /// points `f` along the two edges: the root of
    /// `(p − first(f)) × (last(f) − first(f)) = 0`, quadratic in `f`
    /// (linear when the edges are as long).
    fn share(&self, p: (f64, f64)) -> f64 {
        let [f0, f1] = self.first;
        let [l0, l1] = self.last;
        let e = (f1.0 - f0.0, f1.1 - f0.1);
        let dd = ((l1.0 - l0.0) - e.0, (l1.1 - l0.1) - e.1);
        let d0 = (l0.0 - f0.0, l0.1 - f0.1);
        let q = (p.0 - f0.0, p.1 - f0.1);
        let a = -cross(e, dd);
        let b = cross(q, dd) - cross(e, d0);
        let c = cross(q, d0);
        let linear = if b == 0.0 { 0.0 } else { -c / b };
        if a.abs() <= 1e-12 * b.abs().max(1.0) {
            return linear;
        }
        let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
        let (r1, r2) = ((-b + disc) / (2.0 * a), (-b - disc) / (2.0 * a));
        if (r1 - linear).abs() <= (r2 - linear).abs() {
            r1
        } else {
            r2
        }
    }

    /// The pixel `(x, y)`'s place along the object in pixels from the low
    /// side, within `0..extent`.
    fn place(&self, x: usize, y: usize, columns: bool) -> f64 {
        let p = if columns {
            (x as f64, y as f64)
        } else {
            (y as f64, x as f64)
        };
        (self.share(p) * self.extent as f64).clamp(0.0, self.extent as f64 - 1e-9)
    }

    /// `object`'s pixels whose place is in `from..to`.
    fn part_geometry(
        &self,
        object: &Object,
        columns: bool,
        from: usize,
        to: usize,
        image_size: ImageSize,
    ) -> TransformedGeometry {
        // Only the pixels between the part's two cuts (and a pixel more).
        let along = |share: f64, edge: [(f64, f64); 2]| edge[0].0 + share * (edge[1].0 - edge[0].0);
        let (fa, fb) = (
            from as f64 / self.extent as f64,
            to as f64 / self.extent as f64,
        );
        let ends = [
            along(fa, self.first),
            along(fa, self.last),
            along(fb, self.first),
            along(fb, self.last),
        ];
        let u_lo = ends.iter().copied().fold(f64::MAX, f64::min) - 1.0;
        let u_hi = ends.iter().copied().fold(f64::MIN, f64::max) + 1.0;
        let [x0, y0, x1, y1] = object.bbox.map(|v| v as f32);
        let bbox_f = if columns {
            [x0.max(u_lo as f32), y0, x1.min(u_hi as f32), y1]
        } else {
            [x0, y0.max(u_lo as f32), x1, y1.min(u_hi as f32)]
        };
        crate::object::rasterize_geometry(bbox_f, image_size, object.touches_edge, |cx, cy| {
            let (x, y) = (cx as usize, cy as usize);
            if !object.is_part_of(x as u32, y as u32) {
                return false;
            }
            let place = self.place(x, y, columns);
            place >= from as f64 && place < to as f64
        })
    }
}

/// For each line of `object` (each column for `per_column`, else each row):
/// `(line, lo, hi)`, the first and last of its pixels on that line (rows for
/// a column, columns for a row). Lines without pixels are left out.
fn line_ranges(object: &Object, per_column: bool) -> Vec<(i64, i64, i64)> {
    let [x0, y0, x1, y1] = object.bbox;
    let w = (x1 - x0 + 1) as usize;
    let lines = if per_column { x1 - x0 + 1 } else { y1 - y0 + 1 } as usize;
    let mut ranges = vec![(i64::MAX, i64::MIN); lines];
    for row in 0..=(y1 - y0) as usize {
        let Some(bits) = object.mask_data.get(row * w..(row + 1) * w) else {
            break;
        };
        let y = y0 as i64 + row as i64;
        for col in bits.iter_ones() {
            let x = x0 as i64 + col as i64;
            let (line, at) = if per_column { (col, y) } else { (row, x) };
            let range = &mut ranges[line];
            *range = (range.0.min(at), range.1.max(at));
        }
    }
    let first = if per_column { x0 } else { y0 } as i64;
    ranges
        .into_iter()
        .enumerate()
        .filter(|(_, (lo, hi))| lo <= hi)
        .map(|(line, (lo, hi))| (first + line as i64, lo, hi))
        .collect()
}

/// The slope `d` of the least-squares line `u = c + d·v` through `points`
/// (`(v, u)`), at most 1 either way; 0 for points on one `v`.
fn fitted_slope(points: impl Iterator<Item = (f64, f64)> + Clone) -> f64 {
    let (mut n, mut sv, mut su) = (0.0f64, 0.0f64, 0.0f64);
    for (v, u) in points.clone() {
        n += 1.0;
        sv += v;
        su += u;
    }
    if n < 2.0 {
        return 0.0;
    }
    let (mv, mu) = (sv / n, su / n);
    let (mut cov, mut var) = (0.0f64, 0.0f64);
    for (v, u) in points {
        cov += (v - mv) * (u - mu);
        var += (v - mv) * (v - mv);
    }
    if var <= 0.0 {
        0.0
    } else {
        (cov / var).clamp(-1.0, 1.0)
    }
}

/// The slope `s` (|s| ≤ 1, i.e. within 45°) of the thinnest strip between two
/// parallel lines `v = t + s·u` that holds all `points` (`(u, v)`): the
/// strip's height `max(v − s·u) − min(v − s·u)` is convex in `s`, so a
/// golden-section search finds it. An untilted strip that is as thin keeps
/// `s = 0` exactly.
fn thinnest_slope(points: &[(f64, f64)]) -> f64 {
    let height = |s: f64| {
        let (lo, hi) = points
            .iter()
            .map(|(u, v)| v - s * u)
            .fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        hi - lo
    };
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    let (mut a, mut b) = (-1.0f64, 1.0f64);
    let (mut c, mut d) = (b - ratio * (b - a), a + ratio * (b - a));
    let (mut hc, mut hd) = (height(c), height(d));
    // 1e-12 of the width after ~60 steps.
    for _ in 0..60 {
        if hc <= hd {
            (b, d, hd) = (d, c, hc);
            c = b - ratio * (b - a);
            hc = height(c);
        } else {
            (a, c, hc) = (c, d, hd);
            d = a + ratio * (b - a);
            hd = height(d);
        }
    }
    let s = (a + b) / 2.0;
    if height(0.0) <= height(s) + 1e-9 {
        0.0
    } else {
        s
    }
}

/// An object [`TransformFunction::Span`] may reach: per line across the span
/// direction (each row for Columns) its first and last pixel along it, and the
/// lean of each of its two sides (`u = c + d·v`, fitted over its whole length).
struct ReachEdges {
    id: ObjectId,
    /// `(v, lo_u, hi_u)`.
    lines: Vec<(i64, i64, i64)>,
    /// Lean of the low side (faces a span on that side, e.g. a ladder's left side).
    lean_lo: f64,
    /// Lean of the high side.
    lean_hi: f64,
}

impl ReachEdges {
    fn of(id: &ObjectId, object: &Object, columns: bool) -> Option<Self> {
        let lines = line_ranges(object, !columns);
        if lines.is_empty() {
            return None;
        }
        let lean_lo = fitted_slope(lines.iter().map(|&(v, lo, _)| (v as f64, lo as f64)));
        let lean_hi = fitted_slope(lines.iter().map(|&(v, _, hi)| (v as f64, hi as f64)));
        Some(Self {
            id: id.clone(),
            lines,
            lean_lo,
            lean_hi,
        })
    }
}

/// One short edge of a span: the pixels `u − lean·v ≥ offset` (low side) or
/// `≤ offset` (high side) belong to it.
#[derive(Clone, Copy)]
struct SpanEdge {
    offset: f64,
    lean: f64,
}

/// The area of [`TransformFunction::Span`] for `object` (`columns`: reaching
/// along x), or `None` when a side has nothing to reach and `missing_side` is
/// `Remove`. Worked in `(u, v)`: `u` along the span, `v` across it.
#[allow(clippy::too_many_arguments)]
fn span_geometry(
    object: &Object,
    id: &ObjectId,
    columns: bool,
    reachable: &[ReachEdges],
    missing_side: SpanMissingSide,
    gap: f64,
    margin: f64,
    image_size: ImageSize,
) -> Option<TransformedGeometry> {
    // Each line along the span: the first and last pixel across it.
    let ranges = line_ranges(object, columns);
    if ranges.is_empty() {
        return Some(TransformedGeometry::default());
    }
    let points: Vec<(f64, f64)> = ranges
        .iter()
        .flat_map(|&(u, lo, hi)| [(u as f64, lo as f64), (u as f64, hi as f64)])
        .collect();
    let [x0, y0, x1, y1] = object.bbox.map(f64::from);
    let (u_mid, v_mid) = if columns {
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
    } else {
        ((y0 + y1) / 2.0, (x0 + x1) / 2.0)
    };
    // A reached object's facing side over its lines `v` that pass `keep`:
    // the offset `c` of `u = c + lean·v` just touching it (its last pixels
    // for a low-side object, its first for a high-side one).
    let facing = |reach: &ReachEdges, high_side: bool, keep: &dyn Fn(i64, i64) -> bool| {
        let lean = if high_side {
            reach.lean_lo
        } else {
            reach.lean_hi
        };
        let offsets = reach
            .lines
            .iter()
            .map(|&(v, lo, hi)| (v, if high_side { lo } else { hi }))
            .filter(|&(v, u)| keep(u, v))
            .map(|(v, u)| u as f64 - lean * v as f64);
        let offset = if high_side {
            offsets.fold(f64::NAN, f64::min)
        } else {
            offsets.fold(f64::NAN, f64::max)
        };
        (!offset.is_nan()).then_some((offset, lean))
    };

    // The nearest object on each side among those beside the object (lines
    // within its extent across): the one whose facing side, at the object's
    // middle, is closest to it.
    let (v_first, v_last) = if columns { (y0, y1) } else { (x0, x1) };
    let beside = |_: i64, v: i64| (v as f64) >= v_first - margin && (v as f64) <= v_last + margin;
    let (mut low, mut high): (Option<(f64, &ReachEdges)>, Option<(f64, &ReachEdges)>) =
        (None, None);
    for reach in reachable.iter().filter(|r| &r.id != id) {
        if let Some((offset, lean)) = facing(reach, false, &beside) {
            let at_mid = offset + lean * v_mid;
            if at_mid < u_mid && low.is_none_or(|(best, _)| at_mid > best) {
                low = Some((at_mid, reach));
            }
        }
        if let Some((offset, lean)) = facing(reach, true, &beside) {
            let at_mid = offset + lean * v_mid;
            if at_mid > u_mid && high.is_none_or(|(best, _)| at_mid < best) {
                high = Some((at_mid, reach));
            }
        }
    }
    let (low_reach, high_reach) = (low.map(|(_, r)| r), high.map(|(_, r)| r));
    if missing_side == SpanMissingSide::Remove && (low_reach.is_none() || high_reach.is_none()) {
        return None;
    }

    // The long edges `t_lo ≤ v − s·u ≤ t_hi`: square to the reached objects'
    // mean lean - the band row's own outline (smears, weak lanes) says
    // little about the tilt; without objects reached, its thinnest strip.
    let s = match (low_reach, high_reach) {
        (Some(l), Some(h)) => -(l.lean_hi + h.lean_lo) / 2.0,
        (Some(l), None) => -l.lean_hi,
        (None, Some(h)) => -h.lean_lo,
        (None, None) => thinnest_slope(&points),
    };
    let (t_lo, t_hi) = points
        .iter()
        .map(|(u, v)| v - s * u)
        .fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
    let (t_lo, t_hi) = (t_lo - margin, t_hi + margin);
    let in_strip = |u: i64, v: i64| {
        let t = v as f64 - s * u as f64;
        t >= t_lo - 1e-9 && t <= t_hi + 1e-9
    };
    // The short edges touch the reached objects inside the strip (beside
    // the object if none of their pixels are in it), `gap` in front.
    let edge_of = |reach: &ReachEdges, high_side: bool| {
        let (offset, lean) = facing(reach, high_side, &in_strip)
            .or_else(|| facing(reach, high_side, &beside))
            .expect("chosen for its lines beside the object");
        let step = 1.0 + gap;
        SpanEdge {
            offset: if high_side {
                offset - step
            } else {
                offset + step
            },
            lean,
        }
    };
    let low = low_reach.map(|r| edge_of(r, false));
    let high = high_reach.map(|r| edge_of(r, true));
    // A side with nothing to reach: the object's outermost pixel there, at
    // the other side's lean (else square to the long edges).
    let own_lean = low.or(high).map_or(-s, |e| e.lean);
    let own = |high_side: bool| {
        let offsets = points.iter().map(|(u, v)| u - own_lean * v);
        SpanEdge {
            offset: if high_side {
                offsets.fold(f64::MIN, f64::max)
            } else {
                offsets.fold(f64::MAX, f64::min)
            },
            lean: own_lean,
        }
    };
    let low = low.unwrap_or_else(|| own(false));
    let high = high.unwrap_or_else(|| own(true));

    // The corners: where the short edges `u = offset + lean·v` cross the long
    // ones `v = t + s·u`.
    let mut corners = Vec::with_capacity(4);
    for edge in [low, high] {
        let denominator = 1.0 - edge.lean * s;
        if denominator.abs() < 1e-6 {
            return Some(TransformedGeometry::default());
        }
        for t in [t_lo, t_hi] {
            let u = (edge.offset + edge.lean * t) / denominator;
            corners.push((u, t + s * u));
        }
    }
    let to_xy = |(u, v): (f64, f64)| if columns { (u, v) } else { (v, u) };
    let (mut bx0, mut by0, mut bx1, mut by1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for corner in corners {
        let (x, y) = to_xy(corner);
        (bx0, by0, bx1, by1) = (bx0.min(x), by0.min(y), bx1.max(x), by1.max(y));
    }
    let bbox_f = [bx0, by0, bx1, by1].map(|v| v as f32);
    Some(crate::object::rasterize_geometry(
        bbox_f,
        image_size,
        object.touches_edge,
        |cx, cy| {
            // Back from the pixel centre to its index.
            let (x, y) = (cx as f64 - 0.5, cy as f64 - 0.5);
            let (u, v) = if columns { (x, y) } else { (y, x) };
            let t = v - s * u;
            t >= t_lo - 1e-6
                && t <= t_hi + 1e-6
                && u - low.lean * v >= low.offset - 1e-6
                && u - high.lean * v <= high.offset + 1e-6
        },
    ))
}

/// The shift (in pixels, within half a part either way) of `parts` parts of
/// width `p = profile.len() / parts` that puts `profile`'s bright content in
/// the middle of the parts: from the phase of the profile's component that
/// repeats every `p` (its Fourier coefficient at `parts` repeats over the
/// profile) - where that component peaks is the middle of the bright content,
/// every part weighing in. A profile without that component (flat), or one
/// part, gives 0.
pub(crate) fn fit_split_shift(profile: &[f64], parts: usize) -> i64 {
    let len = profile.len();
    if parts < 2 || len < 2 * parts {
        return 0;
    }
    let width = len as f64 / parts as f64;
    let mean = profile.iter().sum::<f64>() / len as f64;
    let (mut sin, mut cos, mut spread) = (0.0f64, 0.0f64, 0.0f64);
    for (x, v) in profile.iter().enumerate() {
        // At the pixel's centre.
        let angle = std::f64::consts::TAU * (x as f64 + 0.5) / width;
        let v = v - mean;
        sin += v * angle.sin();
        cos += v * angle.cos();
        spread += v.abs();
    }
    if sin.hypot(cos) <= 1e-9 * spread.max(f64::MIN_POSITIVE) {
        return 0;
    }
    // Where the component peaks, within the first part; a part's middle is
    // half a part after its cut.
    let peak = sin.atan2(cos).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * width;
    let shift = (peak - width / 2.0).round() as i64;
    let half = (width / 2.0).floor() as i64;
    shift.clamp(-half, half)
}

/// The mean of `channel` per pixel of `place` (`len` of them; a pixel `(x, y)`
/// counts at `floor(place(x, y))`) over `object`'s pixels; 0 where it has none
/// (or no tile covers them). A pixel two tiles cover counts once, from the
/// first in key order.
fn object_profile(
    object: &Object,
    len: usize,
    place: &dyn Fn(usize, usize) -> f64,
    channel: i32,
    cache: &GlobalPipelineCache,
) -> Vec<f64> {
    use crate::pipeline::pipeline_cache::{channel_pixel_slice, sample_channel_pixel};
    let [x0, y0, x1, y1] = object.bbox.map(|v| v as usize);
    let width = x1 - x0 + 1;
    let (mut sums, mut counts) = (vec![0f64; len], vec![0u32; len]);
    let views = cache.resolve_channels_for_bbox(object.bbox, |c| c == channel);
    let tiles: Vec<(crate::ImageTile, bool, &[f32])> = views
        .iter()
        .filter_map(|((_, tile), rgb, container)| {
            Some((*tile, *rgb, channel_pixel_slice(container)?))
        })
        .collect();
    let covers = |t: &crate::ImageTile, x: usize, y: usize| {
        x >= t.offset_x && y >= t.offset_y && x < t.offset_x + t.width && y < t.offset_y + t.height
    };
    for (i, (tile, rgb, samples)) in tiles.iter().enumerate() {
        let (tx1, ty1) = (tile.offset_x + tile.width, tile.offset_y + tile.height);
        for y in y0.max(tile.offset_y)..=y1.min(ty1.saturating_sub(1)) {
            for x in x0.max(tile.offset_x)..=x1.min(tx1.saturating_sub(1)) {
                if !object
                    .mask_data
                    .get((y - y0) * width + (x - x0))
                    .is_some_and(|b| *b)
                    || tiles[..i].iter().any(|(t, _, _)| covers(t, x, y))
                {
                    continue;
                }
                let value = sample_channel_pixel(
                    *rgb,
                    samples,
                    (y - tile.offset_y) * tile.width + (x - tile.offset_x),
                );
                let at = (place(x, y) as usize).min(len - 1);
                sums[at] += f64::from(value);
                counts[at] += 1;
            }
        }
    }
    sums.iter()
        .zip(&counts)
        .map(|(sum, n)| if *n == 0 { 0.0 } else { sum / f64::from(*n) })
        .collect()
}

/// The part count of `min_parts..=max_parts` whose part width repeats in
/// `profile` most clearly: for `n` parts the part width is `p = len / n`,
/// and the score is the profile's autocorrelation at a shift of `p` minus
/// the one at `p / 2` - a pattern repeating every `p` matches itself one
/// part over and not half a part over, while for half the count (`2p`) the
/// half shift `p` matches too and for double the count the shift `p / 2`
/// does not. A third (a fifth, ...) of the count scores as high as the right
/// one - its half shift lands on a gap too - so of the counts scoring at
/// least `NEAR_BEST` of the best the largest wins (double the right count
/// and other wrong multiples score low). A flat profile gives `min_parts`.
pub(crate) fn auto_split_count(profile: &[f64], min_parts: usize, max_parts: usize) -> usize {
    let len = profile.len();
    let min_parts = min_parts.max(2);
    let max_parts = max_parts.max(min_parts).min(len / 2).max(min_parts);
    if len < 4 {
        return min_parts;
    }
    let mean = profile.iter().sum::<f64>() / len as f64;
    let centred: Vec<f64> = profile.iter().map(|v| v - mean).collect();
    let variance = centred.iter().map(|v| v * v).sum::<f64>() / len as f64;
    if variance <= f64::EPSILON * mean.abs().max(1.0) {
        return min_parts;
    }
    // Autocorrelation at a fractional shift (the shifted profile linearly
    // interpolated), summed over the overlap: a long shift, compared on
    // fewer pixels, weighs less.
    let correlation = |shift: f64| -> f64 {
        let whole = shift.floor() as usize;
        let frac = shift - whole as f64;
        if whole + 1 >= len {
            return 0.0;
        }
        let sum: f64 = (0..len - whole - 1)
            .map(|i| {
                let shifted = centred[i + whole] * (1.0 - frac) + centred[i + whole + 1] * frac;
                centred[i] * shifted
            })
            .sum();
        sum / len as f64 / variance
    };
    let scores: Vec<(usize, f64)> = (min_parts..=max_parts)
        .map(|parts| {
            let width = len as f64 / parts as f64;
            (parts, correlation(width) - correlation(width / 2.0))
        })
        .collect();
    let best = scores
        .iter()
        .map(|(_, score)| *score)
        .fold(f64::NEG_INFINITY, f64::max);
    if best <= 0.0 {
        return min_parts;
    }
    scores
        .iter()
        .rev()
        .find(|(_, score)| *score >= NEAR_BEST * best)
        .map_or(min_parts, |(parts, _)| *parts)
}

/// How close to the best score a larger part count has to come to win in
/// [`auto_split_count`].
const NEAR_BEST: f64 = 0.85;

/// The longer side of the object's bounding box, in pixels.
fn bbox_max_dimension(object: &Object) -> f32 {
    let [x_min, y_min, x_max, y_max] = object.bbox;
    (x_max - x_min + 1).max(y_max - y_min + 1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Point2d;
    use crate::image::{Image, ImageSize};
    use crate::pipeline::scope::Scope;
    use crate::{
        ImageContainer, ImagePlane, ImageTile, ManagedImage,
        pipeline::{
            pipeline::PipelineImageMeta,
            pipeline_cache::{GlobalImageMeta, GlobalPipelineCache},
            pipeline_context::PipelineContext,
        },
    };
    use bitvec::prelude::*;

    const CLASS_IN: ObjectClass = ObjectClass::Global(1);
    const CLASS_OUT: ObjectClass = ObjectClass::Global(2);
    const ID_A: u128 = 100_000;

    fn make_ctx(size: ImageSize) -> PipelineContext {
        make_ctx_with_pixel_size(size, 1.0)
    }

    /// Like `make_ctx`, with `px_size` nm per pixel in x and y.
    fn make_ctx_with_pixel_size(size: ImageSize, px_size: f32) -> PipelineContext {
        let img = Image::<f32, 1>::new(size, vec![0.0f32; size.width * size.height]).unwrap();
        let managed = ManagedImage {
            data: img,
            tile_offset: Point2d { x: 0, y: 0 },
            plane: None,
            dimensionality: ImageDimensionality::Planar,
        };
        PipelineContext::new_from_image(
            std::path::PathBuf::default(),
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
                    px_size_x: px_size,
                    px_size_y: px_size,
                    px_size_z: 1.0,
                },
            },
            ImageContainer::F32Gray(managed).into(),
        )
        .unwrap()
    }

    /// A filled square object, `side` pixels wide, with top-left corner at `(x, y)`.
    fn make_square_object(id: u128, x: u32, y: u32, side: u32, class: ObjectClass) -> Object {
        let area = (side * side) as usize;
        let mask_data = BitVec::<u64, Lsb0>::repeat(true, area);
        // The pixel sums the moments (fitted ellipse, centroid) come from.
        let (mut sum_x, mut sum_y, mut sum_x2, mut sum_y2, mut sum_xy) = (0, 0, 0, 0, 0);
        for py in y as u64..(y + side) as u64 {
            for px in x as u64..(x + side) as u64 {
                sum_x += px;
                sum_y += py;
                sum_x2 += px * px;
                sum_y2 += py * py;
                sum_xy += px * py;
            }
        }
        let mut object = Object::new(ObjectInit {
            id: ObjectId(id),
            bbox: [x, y, x + side - 1, y + side - 1],
            mask_data,
            area,
            sum_x,
            sum_y,
            sum_x2,
            sum_y2,
            sum_xy,
            plane: ImagePlane::default(),
            ..Default::default()
        });
        object.add_object_class(class, Scope::Global).unwrap();
        object
    }

    fn run(cmd: &TransformObjects, cache: &mut GlobalPipelineCache, image_size: ImageSize) {
        cmd.execute(&mut make_ctx(image_size), cache).unwrap();
    }

    /// Like `make_ctx`, but also registers a constant-value channel-0 image in
    /// `cache`, so intensity measurement has something real to sample.
    fn make_ctx_with_channel(
        size: ImageSize,
        cache: &mut GlobalPipelineCache,
        value: f32,
    ) -> PipelineContext {
        let ctx = make_ctx(size);
        let img = Image::<f32, 1>::new(size, vec![value; size.width * size.height]).unwrap();
        cache.image_meta = GlobalImageMeta {
            full_image_width: size,
            is_rgb: false,
            nr_of_bits: 8,
            pixel_sizes: PixelSizes {
                px_size_x: 1.0,
                px_size_y: 1.0,
                px_size_z: 1.0,
            },
        };
        cache.add_to_channel_cache(
            std::sync::Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: img,
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            0,
            ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );
        ctx
    }

    #[test]
    fn unset_input_class_is_noop() {
        let cmd = TransformObjects {
            function: TransformFunction::Scale { factor: 2.0 },
            input_class: ObjectClass::Unset,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 10, 10, 4, CLASS_IN);
        let original_bbox = object.bbox;
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(
            cache.object_cache.get(&ObjectId(ID_A)).unwrap().bbox,
            original_bbox
        );
    }

    #[test]
    fn scale_up_replaces_object_in_place() {
        let cmd = TransformObjects {
            function: TransformFunction::Scale { factor: 2.0 },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        // 4x4 square centered at (12, 12) -> scaled by 2 should roughly double to ~8x8.
        let object = make_square_object(ID_A, 10, 10, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(
            cache.object_cache.len(),
            1,
            "scale must not create a new object"
        );
        let scaled = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        let [x_min, y_min, x_max, y_max] = scaled.bbox;
        let width = x_max - x_min + 1;
        let height = y_max - y_min + 1;
        assert!((7..=9).contains(&width), "expected ~8px wide, got {width}");
        assert!(
            (7..=9).contains(&height),
            "expected ~8px tall, got {height}"
        );
        assert!(
            scaled.is_of(&CLASS_IN, Scope::Global),
            "class is unchanged by a geometric transform"
        );
    }

    #[test]
    fn scale_with_output_class_creates_new_object_and_keeps_original() {
        let cmd = TransformObjects {
            function: TransformFunction::Scale { factor: 2.0 },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 10, 10, 4, CLASS_IN);
        let original_bbox = object.bbox;
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(cache.object_cache.len(), 2, "a new object must be added");
        let original = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(
            original.bbox, original_bbox,
            "input object must stay untouched"
        );

        let transformed = cache
            .object_cache
            .values()
            .find(|r| r.is_of(&CLASS_OUT, Scope::Global))
            .expect("transformed object tagged with CLASS_OUT not found");
        assert_ne!(transformed.bbox, original_bbox);
    }

    #[test]
    fn draw_circle_with_zero_factor_uses_bounding_box() {
        let cmd = TransformObjects {
            function: TransformFunction::DrawCircle {
                diameter: 0.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 6, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let circle = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        let [x_min, y_min, x_max, y_max] = circle.bbox;
        let diameter = (x_max - x_min + 1).max(y_max - y_min + 1);
        // Diameter should track the original 6px bounding box, not collapse to ~0.
        assert!((5..=8).contains(&diameter), "got diameter {diameter}");
    }

    #[test]
    fn min_circle_never_shrinks_below_bounding_box() {
        let cmd = TransformObjects {
            function: TransformFunction::MinCircle {
                min_diameter: 1.0, // smaller than the 6px bounding box
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 6, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let circle = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        let [x_min, y_min, x_max, y_max] = circle.bbox;
        let diameter = (x_max - x_min + 1).max(y_max - y_min + 1);
        assert!(
            diameter >= 5,
            "min circle must not shrink below the bbox, got {diameter}"
        );
    }

    #[test]
    fn snap_area_grows_beyond_bounding_box() {
        let cmd = TransformObjects {
            function: TransformFunction::SnapArea {
                extra_size: 10.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let circle = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        let [x_min, y_min, x_max, y_max] = circle.bbox;
        let diameter = (x_max - x_min + 1).max(y_max - y_min + 1);
        // bbox diameter (4) + extra_size (10) = ~14
        assert!(
            diameter >= 12,
            "expected snap area to grow well beyond the bbox, got {diameter}"
        );
    }

    #[test]
    fn fitting_ellipse_replaces_square_with_round_shape() {
        let cmd = TransformObjects {
            function: TransformFunction::FittingEllipse { scale: 1.0 },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 8, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let ellipse_object = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        // The ellipse with the square's moments: a circle (no orientation),
        // variance (8² - 1) / 12 = 5.25 per axis, so the semi-axes are
        // sqrt(8 · 10.5) / 2 = 4.58 px. Centred on the square's centre
        // (24, 24): pixel centres up to 4.5 px away along the axes are in
        // (pixels 19..=28), the corners (3.5, 3.5 → 4.95 px) are cut.
        // Counted by hand: 68 pixels.
        assert_eq!(ellipse_object.area, 68);
        assert_eq!(
            ellipse_object.bbox,
            [19, 19, 28, 28],
            "centred on the square"
        );
        assert!(!ellipse_object.is_part_of(20, 20), "corner cut");
        assert!(ellipse_object.is_part_of(19, 24), "side bulges out");
    }

    #[test]
    fn transformed_object_clipped_at_image_edge_touches_edge() {
        let cmd = TransformObjects {
            function: TransformFunction::Scale { factor: 5.0 },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        // Small image: scaling by 5 will push the shape past the image bounds.
        let object = make_square_object(ID_A, 4, 4, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 20,
                height: 20,
            },
        );

        let scaled = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert!(scaled.touches_edge);
        assert!(
            scaled.bbox[2] <= 19 && scaled.bbox[3] <= 19,
            "mask must stay inside the image"
        );
    }

    #[test]
    fn expand_grows_mask_by_margin_following_the_contour() {
        let cmd = TransformObjects {
            function: TransformFunction::Expand {
                margin: 2.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        // 4x4 square at (20,20) -> bbox [20,20,23,23].
        let object = make_square_object(ID_A, 20, 20, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let expanded = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(
            expanded.bbox,
            [18, 18, 25, 25],
            "a disk margin of 2 must grow the bbox by exactly 2 on every side"
        );
        assert!(
            expanded.area > 16,
            "expanded area must exceed the original 4x4=16"
        );
    }

    #[test]
    fn shrink_shrinks_mask_by_margin_following_the_contour() {
        let cmd = TransformObjects {
            function: TransformFunction::Shrink {
                margin: 2.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        // 8x8 square at (20,20) -> bbox [20,20,27,27].
        let object = make_square_object(ID_A, 20, 20, 8, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let shrunk = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(
            shrunk.bbox,
            [22, 22, 25, 25],
            "a disk margin of 2 must shrink the bbox by exactly 2 on every side"
        );
        assert!(shrunk.area > 0 && shrunk.area <= 16);
    }

    #[test]
    fn shrink_past_the_whole_mask_leaves_nothing() {
        let cmd = TransformObjects {
            function: TransformFunction::Shrink {
                margin: 10.0, // bigger than the 4x4 square itself
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert!(
            cache.object_cache.get(&ObjectId(ID_A)).is_none(),
            "an object shrunk to nothing must be removed, not kept with area 0"
        );
    }

    #[test]
    fn shrink_past_the_whole_mask_creates_no_output_object() {
        let cmd = TransformObjects {
            function: TransformFunction::Shrink {
                margin: 10.0, // bigger than the 4x4 square itself
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(cache.object_cache.len(), 1, "no empty output object");
        assert_eq!(
            cache.object_cache.get(&ObjectId(ID_A)).unwrap().area,
            16,
            "the input object stays untouched"
        );
    }

    #[test]
    fn transform_recomputes_intensities_after_geometry_change() {
        // Regression test: applying a geometric transform must resample intensities
        // against the *new* mask - leaving stale (or, for a brand-new output object,
        // entirely empty/default) intensities was a dormant bug shared by every
        // TransformFunction variant, the same class of bug fixed for Voronoi.
        const CHANNEL: i32 = 0;
        const VALUE: f32 = 7.0;
        let cmd = TransformObjects {
            function: TransformFunction::Scale { factor: 2.0 },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 10, 10, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        let mut ctx = make_ctx_with_channel(
            ImageSize {
                width: 100,
                height: 100,
            },
            &mut cache,
            VALUE,
        );
        cmd.execute(&mut ctx, &mut cache).unwrap();

        let transformed = cache
            .object_cache
            .values()
            .find(|r| r.is_of(&CLASS_OUT, Scope::Global))
            .expect("transformed object not found");
        let intensity = transformed
            .intensities
            .get(&CHANNEL)
            .expect("transformed object must have measured intensities, not be left empty");
        assert_eq!(
            intensity.sum_intensity,
            transformed.area as f64 * VALUE as f64
        );
    }

    /// One case of `tests/expand_objects.json`.
    #[derive(serde::Deserialize)]
    struct ExpandCase {
        name: String,
        width: usize,
        height: usize,
        distance: f64,
        labels: Vec<u32>,
        expanded: Vec<u32>,
    }

    /// An object per label of a label image, with the label as its id.
    fn objects_from_labels(labels: &[u32], width: usize) -> Vec<Object> {
        let max = labels.iter().copied().max().unwrap_or(0);
        (1..=max)
            .filter_map(|label| {
                let pixels: Vec<(u32, u32)> = (0..labels.len())
                    .filter(|&p| labels[p] == label)
                    .map(|p| ((p % width) as u32, (p / width) as u32))
                    .collect();
                let x0 = pixels.iter().map(|p| p.0).min()?;
                let y0 = pixels.iter().map(|p| p.1).min()?;
                let x1 = pixels.iter().map(|p| p.0).max()?;
                let y1 = pixels.iter().map(|p| p.1).max()?;
                let w = (x1 - x0 + 1) as usize;
                let mut mask = BitVec::<u64, Lsb0>::repeat(false, w * (y1 - y0 + 1) as usize);
                for (x, y) in &pixels {
                    mask.set((y - y0) as usize * w + (x - x0) as usize, true);
                }
                Some(Object::new(ObjectInit {
                    id: ObjectId(label as u128),
                    bbox: [x0, y0, x1, y1],
                    area: pixels.len(),
                    mask_data: mask,
                    ..Default::default()
                }))
            })
            .collect()
    }

    /// Paints `geometries` (in order) into a label image, object i as `ids[i]`.
    fn paint(
        geometries: &[TransformedGeometry],
        ids: &[u32],
        width: usize,
        height: usize,
    ) -> Vec<u32> {
        let mut out = vec![0u32; width * height];
        for (geometry, id) in geometries.iter().zip(ids) {
            let [x0, y0, x1, y1] = geometry.bbox.map(|v| v as usize);
            let w = x1 - x0 + 1;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if geometry.mask_data[(y - y0) * w + (x - x0)] {
                        out[y * width + x] = *id;
                    }
                }
            }
        }
        out
    }

    /// The same pixels as the reference (fixture from
    /// `tests/expand_objects.json`) - also when worked out in
    /// small blocks, so the blocks' borders change nothing.
    #[test]
    fn expanding_without_overlap_matches_reference() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/expand_objects.json");
        let cases: Vec<ExpandCase> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(cases.len(), 12);
        for case in &cases {
            let objects = objects_from_labels(&case.labels, case.width);
            let refs: Vec<&Object> = objects.iter().collect();
            let ids: Vec<u32> = objects.iter().map(|o| o.id.0 as u32).collect();
            let size = ImageSize {
                width: case.width,
                height: case.height,
            };
            for block in [EXPAND_BLOCK, 7] {
                let grown = expand_without_overlap_in_blocks(&refs, case.distance, size, block);
                let got = paint(&grown, &ids, case.width, case.height);
                let wrong = (0..got.len())
                    .filter(|&p| got[p] != case.expanded[p])
                    .count();
                assert_eq!(
                    wrong, 0,
                    "{} (blocks of {block}): {wrong} pixels differ",
                    case.name
                );
                for (geometry, object) in grown.iter().zip(&objects) {
                    assert_eq!(
                        geometry.area,
                        geometry.mask_data.count_ones(),
                        "{}",
                        case.name
                    );
                    assert!(geometry.area >= object.area);
                }
            }
        }
    }

    /// Random label images - touching objects (equally near pixels between
    /// them), objects on the image's and the blocks' edges - grow the same
    /// in small blocks (each pass over its rows only) as in one block of the
    /// whole image: the same box, pixels, sums and edge flag.
    #[test]
    fn expanding_in_small_blocks_gives_the_whole_images_result() {
        let mut seed = 21u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for case in 0..12 {
            let (width, height) = (20 + next() % 50, 15 + next() % 40);
            let mut labels = vec![0u32; width * height];
            for label in 1..=(3 + next() % 12) as u32 {
                // Boxes and their corners anywhere, also on the edges: they
                // touch and cover each other.
                let (x0, y0) = (next() % width, next() % height);
                let (w, h) = (1 + next() % 9, 1 + next() % 9);
                for y in y0..(y0 + h).min(height) {
                    for x in x0..(x0 + w).min(width) {
                        if next() % 5 != 0 {
                            labels[y * width + x] = label;
                        }
                    }
                }
            }
            let objects = objects_from_labels(&labels, width);
            let refs: Vec<&Object> = objects.iter().collect();
            let size = ImageSize { width, height };
            for margin in [1.0, 2.5, 6.0, 11.3] {
                let whole = expand_without_overlap_in_blocks(&refs, margin, size, EXPAND_BLOCK);
                for block in [4, 5, 8, 13] {
                    let blocks = expand_without_overlap_in_blocks(&refs, margin, size, block);
                    for (a, b) in whole.iter().zip(&blocks) {
                        let what = format!("case {case} margin {margin} block {block}");
                        assert_eq!(a.bbox, b.bbox, "{what}");
                        assert_eq!(a.mask_data, b.mask_data, "{what}");
                        assert_eq!(
                            (a.area, a.sum_x, a.sum_y, a.sum_x2, a.sum_y2, a.sum_xy),
                            (b.area, b.sum_x, b.sum_y, b.sum_x2, b.sum_y2, b.sum_xy),
                            "{what}"
                        );
                        assert_eq!(a.touches_edge, b.touches_edge, "{what}");
                    }
                }
            }
        }
    }

    /// Through the step: neighbours stop each other, the objects are
    /// replaced in place and measured again.
    #[test]
    fn expand_without_overlap_replaces_the_objects_grown() {
        // Two points 6 px apart on a row, grown by 4 px: they meet halfway.
        let size = ImageSize {
            width: 20,
            height: 5,
        };
        let mut labels = vec![0u32; 100];
        labels[2 * 20 + 7] = 1;
        labels[2 * 20 + 13] = 2;
        let mut cache = GlobalPipelineCache::default();
        for mut object in objects_from_labels(&labels, 20) {
            object.add_object_class(CLASS_IN, Scope::Global).unwrap();
            cache.object_cache.insert(object.id.clone(), object);
        }
        let step = TransformObjects {
            function: TransformFunction::ExpandWithoutOverlap {
                margin: 4.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        step.execute(&mut make_ctx(size), &mut cache).unwrap();
        let a = cache.object_cache.get(&ObjectId(1)).unwrap();
        let b = cache.object_cache.get(&ObjectId(2)).unwrap();
        assert!(
            a.overlaps(b).is_none(),
            "neighbours don't grow into each other"
        );
        // On the row: a takes 8..=10 (and 3..=6), b 11/12..; the pixel at
        // 10 is 3 from a and 3 from b - SciPy's tie goes to a.
        assert!(a.is_part_of(10, 2) && !b.is_part_of(10, 2));
        assert!(b.is_part_of(11, 2) && !a.is_part_of(11, 2));
        assert!(a.is_part_of(3, 2) && !a.is_part_of(2, 2));
        assert_eq!(a.bbox[0], 3);
    }

    /// Expand Without Overlap in nanometres: the margin is divided by the
    /// pixel size - 4 nm at 2 nm per pixel is 2 px, so a single pixel grows
    /// into the pixels at most 2 px away: dx² + dy² <= 4 holds for
    /// 1 + 4 (distance 1) + 4 (√2) + 4 (distance 2) = 13 pixels, a 5 x 5 box.
    #[test]
    fn expand_without_overlap_converts_nanometres_with_the_pixel_size() {
        let size = ImageSize {
            width: 20,
            height: 20,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 10, 10, 1, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let step = TransformObjects {
            function: TransformFunction::ExpandWithoutOverlap {
                margin: 4.0,
                unit: SizeUnits::NanoMeter,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        step.execute(&mut make_ctx_with_pixel_size(size, 2.0), &mut cache)
            .unwrap();
        let grown = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(grown.area, 13);
        assert_eq!(grown.bbox, [8, 8, 12, 12]);
        assert!(grown.is_part_of(12, 10) && !grown.is_part_of(12, 11));
    }

    /// A margin of 0 grows nothing: the objects keep their pixels.
    #[test]
    fn expand_without_overlap_by_zero_keeps_the_objects() {
        let size = ImageSize {
            width: 20,
            height: 20,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 5, 6, 3, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let step = TransformObjects {
            function: TransformFunction::ExpandWithoutOverlap {
                margin: 0.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        run(&step, &mut cache, size);
        let copy = cache
            .object_cache
            .values()
            .find(|o| o.is_of(&CLASS_OUT, Scope::Global))
            .expect("a new object of the output class");
        assert_eq!(copy.area, 9);
        assert_eq!(copy.bbox, [5, 6, 7, 8]);
    }

    /// Expand Without Overlap cites the nearest-object expansion
    /// (CellProfiler) and the feature transform (Maurer 2003) besides the
    /// tool; the other transforms only the tool.
    #[test]
    fn expand_without_overlap_cites_its_methods() {
        let keys = |function| {
            TransformObjects {
                function,
                input_class: CLASS_IN,
                output_class: ObjectClass::Unset,
            }
            .cite()
            .iter()
            .map(|c| c.cite_key)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(TransformFunction::ExpandWithoutOverlap {
                margin: 1.0,
                unit: SizeUnits::Pixels,
            }),
            [
                CitationMetadata::DANMAYR.cite_key,
                CitationMetadata::CELLPROFILER.cite_key,
                CitationMetadata::MAURER_2003.cite_key,
            ]
        );
        assert_eq!(
            keys(TransformFunction::Scale { factor: 2.0 }),
            [CitationMetadata::DANMAYR.cite_key]
        );
    }

    /// Draw Circle with a diameter draws a circle of that diameter, not of
    /// the object's box: 10 px around a single pixel is a disk of radius 5 -
    /// 10 or 11 px across (depending on where the centre falls in the
    /// pixel grid) and about π · 5² ≈ 78.5 pixels.
    #[test]
    fn bounding_box_replaces_the_object_with_its_box_grown_by_the_margin() {
        let cmd = TransformObjects {
            function: TransformFunction::BoundingBox {
                margin: 3.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        let mut cache = GlobalPipelineCache::default();
        // An L: a 6x6 box with only its left column and bottom row set.
        let mut object = make_square_object(ID_A, 20, 30, 6, CLASS_IN);
        for y in 0..5 {
            for x in 1..6 {
                object.mask_data.set(y * 6 + x, false);
            }
        }
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        let boxed: Vec<&Object> = cache
            .object_cache
            .values()
            .filter(|o| o.is_of(&CLASS_OUT, Scope::Global))
            .collect();
        assert_eq!(boxed.len(), 1);
        let boxed = boxed[0];
        assert_eq!(boxed.bbox, [17, 27, 28, 38]);
        assert_eq!(boxed.area, 12 * 12);
        assert!(boxed.mask_data.all());
        assert!(!boxed.touches_edge);
        // The moments are the box's: its centroid is the box's centre.
        let (mut sx, mut sy, mut sx2, mut sy2, mut sxy) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for y in 27u64..=38 {
            for x in 17u64..=28 {
                (sx, sy, sx2, sy2, sxy) = (sx + x, sy + y, sx2 + x * x, sy2 + y * y, sxy + x * y);
            }
        }
        assert_eq!(
            [
                boxed.sum_x,
                boxed.sum_y,
                boxed.sum_x2,
                boxed.sum_y2,
                boxed.sum_xy
            ],
            [sx, sy, sx2, sy2, sxy]
        );
        // The input object stays as it was.
        let input = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(input.bbox, [20, 30, 25, 35]);
        assert_eq!(input.mask_data.count_ones(), 11);
    }

    #[test]
    fn bounding_box_is_clipped_to_the_image_and_then_touches_its_edge() {
        let cmd = TransformObjects {
            function: TransformFunction::BoundingBox {
                margin: 5.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 2, 14, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 20,
                height: 20,
            },
        );

        let boxed = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(boxed.bbox, [0, 9, 10, 19]);
        assert_eq!(boxed.area, 11 * 11);
        assert!(boxed.touches_edge);
    }

    #[test]
    fn bounding_box_margin_in_nanometres_follows_the_pixel_size() {
        let cmd = TransformObjects {
            function: TransformFunction::BoundingBox {
                margin: 1000.0,
                unit: SizeUnits::NanoMeter,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 40, 40, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let size = ImageSize {
            width: 100,
            height: 100,
        };
        // 250 nm per pixel: 1000 nm are 4 px.
        cmd.execute(&mut make_ctx_with_pixel_size(size, 250.0), &mut cache)
            .unwrap();

        let boxed = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        assert_eq!(boxed.bbox, [36, 36, 47, 47]);
    }

    /// A filled box object of `w` x `h` at (`x`, `y`).
    fn make_box_object(id: u128, x: u32, y: u32, w: u32, h: u32, class: ObjectClass) -> Object {
        let mut object = make_square_object(id, x, y, 1, class);
        let boxed = Object::new(ObjectInit {
            bbox: [x, y, x + w - 1, y + h - 1],
            ..Default::default()
        })
        .bounding_box_geometry(
            0,
            ImageSize {
                width: 10_000,
                height: 10_000,
            },
        );
        apply_geometry(&mut object, boxed);
        object
    }

    fn split(
        direction: SplitDirection,
        count: SplitCount,
        output_class: ObjectClass,
    ) -> TransformObjects {
        TransformObjects {
            function: TransformFunction::Split {
                direction,
                shape: SplitShape::Box,
                count,
                placement: SplitPlacement::Even,
            },
            input_class: CLASS_IN,
            output_class,
        }
    }

    /// The objects of `class`, sorted by their box.
    fn boxes_of(cache: &GlobalPipelineCache, class: ObjectClass) -> Vec<([u32; 4], usize)> {
        let mut boxes: Vec<([u32; 4], usize)> = cache
            .object_cache
            .values()
            .filter(|o| o.is_of(&class, Scope::Global))
            .map(|o| (o.bbox, o.area))
            .collect();
        boxes.sort();
        boxes
    }

    #[test]
    fn split_cuts_the_box_into_columns_of_the_same_width() {
        let mut cache = GlobalPipelineCache::default();
        let object = make_box_object(ID_A, 10, 20, 10, 4, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = split(
            SplitDirection::Columns,
            SplitCount::Manual { parts: 3 },
            ObjectClass::Unset,
        );

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        // 10 px into 3: 3, 3, 4 (the rest goes to the later parts).
        assert_eq!(
            boxes_of(&cache, CLASS_IN),
            vec![
                ([10, 20, 12, 23], 12),
                ([13, 20, 15, 23], 12),
                ([16, 20, 19, 23], 16)
            ]
        );
        assert!(
            cache.object_cache.get(&ObjectId(ID_A)).is_none(),
            "the parts replace it"
        );
        // Each part's moments are its own pixels'.
        let part = cache
            .object_cache
            .values()
            .find(|o| o.bbox[0] == 16)
            .unwrap();
        assert_eq!(part.sum_x, (16..=19).sum::<u64>() * 4);
        assert_eq!(part.sum_y, (20..=23).sum::<u64>() * 4);
    }

    #[test]
    fn split_into_rows_with_an_output_class_keeps_the_input() {
        let mut cache = GlobalPipelineCache::default();
        let object = make_box_object(ID_A, 5, 0, 3, 8, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = split(
            SplitDirection::Rows,
            SplitCount::Manual { parts: 2 },
            CLASS_OUT,
        );

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(
            boxes_of(&cache, CLASS_OUT),
            vec![([5, 0, 7, 3], 12), ([5, 4, 7, 7], 12)]
        );
        assert_eq!(boxes_of(&cache, CLASS_IN), vec![([5, 0, 7, 7], 24)]);
    }

    #[test]
    fn split_gives_no_part_for_a_strip_without_pixels_and_tight_boxes() {
        let mut cache = GlobalPipelineCache::default();
        // Two 2 x 2 blocks at x 0-1 and 4-5 of one 6 x 4 object, rows 0-1 only.
        let mut object = make_box_object(ID_A, 0, 0, 6, 4, CLASS_IN);
        for y in 0..4 {
            for x in 0..6 {
                object
                    .mask_data
                    .set(y * 6 + x, y < 2 && !(2..4).contains(&x));
            }
        }
        object.area = 8;
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = split(
            SplitDirection::Columns,
            SplitCount::Manual { parts: 3 },
            ObjectClass::Unset,
        );

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );

        assert_eq!(
            boxes_of(&cache, CLASS_IN),
            vec![([0, 0, 1, 1], 4), ([4, 0, 5, 1], 4)]
        );
    }

    #[test]
    fn split_never_cuts_more_parts_than_pixels() {
        let mut cache = GlobalPipelineCache::default();
        let object = make_box_object(ID_A, 0, 0, 3, 2, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = split(
            SplitDirection::Columns,
            SplitCount::Manual { parts: 50 },
            ObjectClass::Unset,
        );

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 10,
                height: 10,
            },
        );

        assert_eq!(
            boxes_of(&cache, CLASS_IN),
            vec![([0, 0, 0, 1], 2), ([1, 0, 1, 1], 2), ([2, 0, 2, 1], 2)]
        );
    }

    /// A profile of `parts` bright strips with gaps between them (each part
    /// `lane` bright then `gap` dark), plus noise; `dim`: strips of 40-100
    /// instead of all 100.
    fn striped_profile(parts: usize, lane: usize, gap: usize, seed: u64, dim: bool) -> Vec<f64> {
        let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut noise = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 20.0
        };
        let mut profile = Vec::new();
        for _ in 0..parts {
            // Half the gap before the strip, half after: a part is centred on its strip.
            profile.extend((0..gap / 2).map(|_| 10.0 + noise()));
            // Strips of random brightness 40-100 (`noise` is -10..10).
            let bright = if dim { 70.0 + 3.0 * noise() } else { 100.0 };
            profile.extend((0..lane).map(|_| bright + noise()));
            profile.extend((0..gap - gap / 2).map(|_| 10.0 + noise()));
        }
        profile
    }

    /// Strips of the same brightness: always the right count. Strips of
    /// random brightness 40-100 over a background of 10: 4 of 120 cases get a
    /// third of the count (a known limit - with few strips, the dim ones
    /// blur the repeat; Manual is the setting for such images).
    #[test]
    fn auto_split_count_finds_the_number_of_strips() {
        let mut dim_misses = Vec::new();
        for parts in 2..=16 {
            for (lane, gap) in [(20, 8), (31, 5), (12, 12), (40, 20)] {
                for (seed, dim) in [(0, false), (1, false), (2, true), (3, true)] {
                    let profile = striped_profile(parts, lane, gap, seed, dim);
                    let found = auto_split_count(&profile, 2, 24);
                    let case =
                        format!("{parts} strips of {lane} + gap {gap}, seed {seed}: {found}");
                    match dim {
                        false => assert_eq!(found, parts, "{case}"),
                        true if found != parts => dim_misses.push(case),
                        true => {}
                    }
                }
            }
        }
        assert!(dim_misses.len() <= 4, "{dim_misses:#?}");
    }

    /// `parts` bright strips of `lane` px with dark gaps of `gap`, starting
    /// `offset` px into a profile of `parts * (lane + gap)` px (wrapping
    /// round at its end), plus noise.
    fn offset_profile(parts: usize, lane: usize, gap: usize, offset: usize, seed: u64) -> Vec<f64> {
        let pitch = lane + gap;
        let len = parts * pitch;
        let mut state = seed.wrapping_add(7);
        (0..len)
            .map(|x| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let noise = ((state >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 10.0;
                // A part is centred on its strip: half the gap before it.
                let within = (x + len - offset) % pitch;
                let bright = within >= gap / 2 && within < gap / 2 + lane;
                if bright { 100.0 + noise } else { 10.0 + noise }
            })
            .collect()
    }

    #[test]
    fn the_fit_finds_how_far_the_strips_are_shifted() {
        for (lane, gap) in [(30, 10), (24, 16), (36, 4)] {
            let pitch = (lane + gap) as i64;
            for offset in [0usize, 3, 9, 15, 25, 31, 37] {
                for parts in [3, 6, 9] {
                    let profile = offset_profile(parts, lane, gap, offset, offset as u64);
                    let shift = fit_split_shift(&profile, parts);
                    // The same grid: the offset, or the offset a part back.
                    let expected = if offset as i64 > pitch / 2 {
                        offset as i64 - pitch
                    } else {
                        offset as i64
                    };
                    assert!(
                        (shift - expected).abs() <= 1,
                        "{parts} strips of {lane} + {gap} at {offset}: {shift}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_fit_keeps_even_cuts_without_a_pattern() {
        assert_eq!(fit_split_shift(&[5.0; 200], 5), 0);
        assert_eq!(fit_split_shift(&offset_profile(4, 30, 10, 12, 1), 1), 0);
        assert_eq!(fit_split_shift(&[1.0, 2.0, 3.0], 2), 0);
    }

    #[test]
    fn split_fitted_to_a_channel_shifts_the_parts_and_cuts_the_end_one() {
        // 6 lanes, 24 px bright and 6 dark, the first starting 15 px into a
        // 180 px wide area (x 20..=199): even cuts go through the lanes.
        let size = ImageSize {
            width: 240,
            height: 40,
        };
        let mut cache = GlobalPipelineCache::default();
        let pixels: Vec<f32> = (0..size.width * size.height)
            .map(|i| {
                let x = (i % size.width) as i64 - 20 - 15;
                if x.rem_euclid(30) >= 3 && x.rem_euclid(30) < 27 {
                    200.0
                } else {
                    20.0
                }
            })
            .collect();
        let mut ctx = make_ctx(size);
        cache.add_to_channel_cache(
            std::sync::Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::<f32, 1>::new(size, pixels).unwrap(),
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            0,
            ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );
        let object = make_box_object(ID_A, 20, 5, 180, 30, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = TransformObjects {
            function: TransformFunction::Split {
                direction: SplitDirection::Columns,
                shape: SplitShape::Box,
                count: SplitCount::Manual { parts: 6 },
                placement: SplitPlacement::FitToChannel {
                    channel: ImageChannelIdx(0),
                },
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };

        cmd.execute(&mut ctx, &mut cache).unwrap();

        let parts: Vec<[u32; 4]> = boxes_of(&cache, CLASS_OUT)
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        // Shifted by 15: whole parts of 30 from x 35, the last cut at the
        // area's edge; x 20..=34 belongs to no part.
        assert_eq!(
            parts,
            vec![
                [35, 5, 64, 34],
                [65, 5, 94, 34],
                [95, 5, 124, 34],
                [125, 5, 154, 34],
                [155, 5, 184, 34],
                [185, 5, 199, 34],
            ]
        );
    }

    #[test]
    fn auto_split_count_stays_in_its_range() {
        let profile = striped_profile(10, 20, 8, 1, false);
        for (min, max) in [(2, 6), (12, 24), (4, 4)] {
            let count = auto_split_count(&profile, min, max);
            assert!((min..=max).contains(&count), "{count} not in {min}..={max}");
        }
        // Flat or too short: the smallest count.
        assert_eq!(auto_split_count(&[5.0; 100], 3, 24), 3);
        assert_eq!(auto_split_count(&[1.0, 9.0, 1.0], 2, 24), 2);
    }

    #[test]
    fn split_auto_finds_the_lanes_of_a_channel() {
        // 7 vertical lanes, 18 px wide with 6 px gaps, in a 168 x 40 area.
        let size = ImageSize {
            width: 200,
            height: 60,
        };
        let mut cache = GlobalPipelineCache::default();
        let pixels: Vec<f32> = (0..size.width * size.height)
            .map(|i| {
                let x = i % size.width;
                let in_area = (10..178).contains(&x);
                if in_area && (x - 10) % 24 >= 3 && (x - 10) % 24 < 21 {
                    200.0
                } else {
                    20.0
                }
            })
            .collect();
        let mut ctx = make_ctx(size);
        cache.add_to_channel_cache(
            std::sync::Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::<f32, 1>::new(size, pixels).unwrap(),
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            0,
            ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: size.width,
                height: size.height,
            },
        );
        let object = make_box_object(ID_A, 10, 10, 168, 40, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        let cmd = split(
            SplitDirection::Columns,
            SplitCount::Auto {
                channel: ImageChannelIdx(0),
                min_parts: 2,
                max_parts: 24,
            },
            CLASS_OUT,
        );

        cmd.execute(&mut ctx, &mut cache).unwrap();

        let lanes = boxes_of(&cache, CLASS_OUT);
        assert_eq!(lanes.len(), 7);
        assert_eq!(lanes[0].0, [10, 10, 33, 49]);
        // Each lane's intensity is measured on its own pixels: 18 of 24 columns bright.
        let lane = cache
            .object_cache
            .values()
            .find(|o| o.bbox[0] == 34)
            .unwrap();
        let mean = lane.intensities.get(&0).unwrap().avg_intensity;
        assert!(
            (mean - (18.0 * 200.0 + 6.0 * 20.0) / 24.0).abs() < 1e-3,
            "mean {mean}"
        );
    }

    const CLASS_REACH: ObjectClass = ObjectClass::Global(3);

    fn span(missing_side: SpanMissingSide, gap: f32, margin: f32) -> TransformObjects {
        TransformObjects {
            function: TransformFunction::Span {
                direction: SplitDirection::Columns,
                reach_class: CLASS_REACH,
                missing_side,
                gap,
                margin,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        }
    }

    /// Label image of `width`×`height` with each `(label, pixel test)` painted.
    fn labels_of(
        width: usize,
        height: usize,
        painted: &[(u32, &dyn Fn(usize, usize) -> bool)],
    ) -> Vec<u32> {
        let mut labels = vec![0u32; width * height];
        for (label, inside) in painted {
            for y in 0..height {
                for x in 0..width {
                    if inside(x, y) {
                        labels[y * width + x] = *label;
                    }
                }
            }
        }
        labels
    }

    /// The objects of `labels`, label 1 as `CLASS_IN`, the others `CLASS_REACH`.
    fn cache_of(labels: &[u32], width: usize) -> GlobalPipelineCache {
        let mut cache = GlobalPipelineCache::default();
        for mut object in objects_from_labels(labels, width) {
            let class = if object.id == ObjectId(1) {
                CLASS_IN
            } else {
                CLASS_REACH
            };
            object.add_object_class(class, Scope::Global).unwrap();
            cache.object_cache.insert(object.id.clone(), object);
        }
        cache
    }

    /// A band row between two ladders, a third ladder further left.
    fn straight_blot(right_ladder: bool) -> Vec<u32> {
        labels_of(
            100,
            60,
            &[
                (1, &|x, y| (30..=69).contains(&x) && (20..=29).contains(&y)),
                (2, &|x, y| (10..=14).contains(&x) && (5..=55).contains(&y)),
                (3, &|x, y| {
                    right_ladder && (85..=89).contains(&x) && (5..=55).contains(&y)
                }),
                (4, &|x, y| x <= 3 && (5..=55).contains(&y)),
            ],
        )
    }

    const BLOT_SIZE: ImageSize = ImageSize {
        width: 100,
        height: 60,
    };

    #[test]
    fn span_reaches_from_the_nearest_object_to_the_nearest_on_the_other_side() {
        let mut cache = cache_of(&straight_blot(true), 100);

        run(
            &span(SpanMissingSide::OwnEdge, 2.0, 3.0),
            &mut cache,
            BLOT_SIZE,
        );

        // From 2 px after the left ladder (x 14) to 2 px before the right one
        // (x 85), the band's rows 20..=29 grown by 3 - not to the far ladder.
        assert_eq!(
            boxes_of(&cache, CLASS_OUT),
            vec![([17, 17, 82, 32], 66 * 16)]
        );
        assert!(
            cache.object_cache.get(&ObjectId(1)).is_some(),
            "with an output class the input stays"
        );
    }

    #[test]
    fn span_without_an_object_on_one_side_ends_at_its_own_edge_or_is_removed() {
        let mut cache = cache_of(&straight_blot(false), 100);
        run(
            &span(SpanMissingSide::OwnEdge, 2.0, 3.0),
            &mut cache,
            BLOT_SIZE,
        );
        // The band's own last column, x 69.
        assert_eq!(
            boxes_of(&cache, CLASS_OUT),
            vec![([17, 17, 69, 32], 53 * 16)]
        );

        let mut cache = cache_of(&straight_blot(false), 100);
        run(
            &span(SpanMissingSide::Remove, 2.0, 3.0),
            &mut cache,
            BLOT_SIZE,
        );
        assert!(boxes_of(&cache, CLASS_OUT).is_empty());
    }

    #[test]
    fn span_without_objects_to_reach_is_the_box_grown_across_in_place() {
        let mut cache = cache_of(&straight_blot(true), 100);
        let mut cmd = span(SpanMissingSide::OwnEdge, 2.0, 3.0);
        if let TransformFunction::Span { reach_class, .. } = &mut cmd.function {
            *reach_class = ObjectClass::Unset;
        }
        cmd.output_class = ObjectClass::Unset;

        run(&cmd, &mut cache, BLOT_SIZE);

        assert_eq!(
            boxes_of(&cache, CLASS_IN),
            vec![([30, 17, 69, 32], 40 * 16)]
        );
    }

    #[test]
    fn span_in_rows_reaches_up_and_down() {
        let labels = labels_of(
            60,
            100,
            &[
                (1, &|x, y| (20..=29).contains(&x) && (30..=69).contains(&y)),
                (2, &|x, y| (5..=55).contains(&x) && (10..=14).contains(&y)),
                (3, &|x, y| (5..=55).contains(&x) && (85..=89).contains(&y)),
            ],
        );
        let mut cache = cache_of(&labels, 60);
        let mut cmd = span(SpanMissingSide::OwnEdge, 2.0, 3.0);
        if let TransformFunction::Span { direction, .. } = &mut cmd.function {
            *direction = SplitDirection::Rows;
        }

        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 60,
                height: 100,
            },
        );

        assert_eq!(
            boxes_of(&cache, CLASS_OUT),
            vec![([17, 17, 32, 82], 16 * 66)]
        );
    }

    #[test]
    fn span_between_upright_objects_stays_untilted_whatever_the_band_row_shape() {
        // The band row falls 1 px every 10 (its outline: smears, weaker
        // lanes), the ladders stand upright: the long edges go square to
        // the ladders, not along the outline.
        let labels = labels_of(
            100,
            60,
            &[
                (1, &|x, y| {
                    (30..=69).contains(&x) && (15 + (x - 30) / 10..=25 + (x - 30) / 10).contains(&y)
                }),
                (2, &|x, y| (10..=14).contains(&x) && (5..=55).contains(&y)),
                (3, &|x, y| (85..=89).contains(&x) && (5..=55).contains(&y)),
            ],
        );
        let mut cache = cache_of(&labels, 100);

        run(
            &span(SpanMissingSide::OwnEdge, 0.0, 0.0),
            &mut cache,
            BLOT_SIZE,
        );

        assert_eq!(
            boxes_of(&cache, CLASS_OUT),
            vec![([15, 15, 84, 28], 70 * 14)]
        );
    }

    #[test]
    fn span_follows_a_tilted_band_row_and_leaning_ladders() {
        // Turned by ~11°: the band row falls 1 px every 5, the ladders lean
        // 1 px left every 5 down.
        let band_top = |x: usize| (40.0 + 0.2 * (x as f64 - 50.0)).round() as usize;
        let left_edge = |y: usize| (30.0 - 0.2 * (y as f64 - 60.0)).round() as usize;
        let right_edge = |y: usize| (170.0 - 0.2 * (y as f64 - 60.0)).round() as usize;
        let labels = labels_of(
            200,
            120,
            &[
                (1, &|x, y| {
                    (50..=150).contains(&x) && (band_top(x)..=band_top(x) + 11).contains(&y)
                }),
                (2, &|x, y| {
                    (10..=110).contains(&y) && (left_edge(y) - 6..=left_edge(y)).contains(&x)
                }),
                (3, &|x, y| {
                    (10..=110).contains(&y) && (right_edge(y)..=right_edge(y) + 6).contains(&x)
                }),
            ],
        );
        let mut cache = cache_of(&labels, 200);

        run(
            &span(SpanMissingSide::OwnEdge, 0.0, 0.0),
            &mut cache,
            ImageSize {
                width: 200,
                height: 120,
            },
        );

        let spans: Vec<&Object> = cache
            .object_cache
            .values()
            .filter(|o| o.is_of(&CLASS_OUT, Scope::Global))
            .collect();
        assert_eq!(spans.len(), 1);
        let area = spans[0];
        let mut rows: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
        let mut tops: std::collections::BTreeMap<usize, usize> = Default::default();
        for y in 0..120 {
            for x in 0..200 {
                if !area.is_part_of(x as u32, y as u32) {
                    continue;
                }
                assert_ne!(labels[y * 200 + x], 2, "({x}, {y}) is on the left ladder");
                assert_ne!(labels[y * 200 + x], 3, "({x}, {y}) is on the right ladder");
                let row = rows.entry(y).or_insert((x, x));
                *row = (row.0.min(x), row.1.max(x));
                tops.entry(x).or_insert(y);
            }
        }
        for (i, label) in labels.iter().enumerate() {
            if *label == 1 {
                assert!(
                    area.is_part_of((i % 200) as u32, (i / 200) as u32),
                    "the band row stays inside"
                );
            }
        }
        // The long edges follow the band row's slope.
        for x in 50..=150 {
            let top = tops[&x] as i64;
            assert!(
                (top - band_top(x) as i64).abs() <= 1,
                "column {x}: top {top}, band {}",
                band_top(x)
            );
        }
        // Right after the left ladder where the strip meets it, right before
        // the right one.
        let (left, _) = rows[&41];
        assert!(
            (left as i64 - (left_edge(41) + 1) as i64).abs() <= 1,
            "left {left}"
        );
        let (_, right) = rows[&69];
        assert!(
            (right as i64 - (right_edge(69) - 1) as i64).abs() <= 1,
            "right {right}"
        );
    }

    /// Split of the `CLASS_IN` objects in `cache` with `shape`, `placement`, into `CLASS_OUT`.
    fn split_shaped(
        cache: &mut GlobalPipelineCache,
        direction: SplitDirection,
        shape: SplitShape,
        parts: usize,
        placement: SplitPlacement,
        size: ImageSize,
    ) -> Vec<([u32; 4], usize)> {
        let cmd = TransformObjects {
            function: TransformFunction::Split {
                direction,
                shape,
                count: SplitCount::Manual { parts },
                placement,
            },
            input_class: CLASS_IN,
            output_class: CLASS_OUT,
        };
        cmd.execute(&mut make_ctx(size), cache).unwrap();
        boxes_of(cache, CLASS_OUT)
    }

    #[test]
    fn four_corners_of_a_box_cut_exactly_like_the_box() {
        let size = ImageSize {
            width: 200,
            height: 200,
        };
        for (w, h, parts) in [(10, 4, 3), (37, 9, 5), (100, 30, 9), (7, 7, 7), (13, 50, 4)] {
            for direction in [SplitDirection::Columns, SplitDirection::Rows] {
                let cut = |shape| {
                    let mut cache = GlobalPipelineCache::default();
                    let object = make_box_object(ID_A, 20, 30, w, h, CLASS_IN);
                    cache.object_cache.insert(object.id.clone(), object);
                    split_shaped(
                        &mut cache,
                        direction,
                        shape,
                        parts,
                        SplitPlacement::Even,
                        size,
                    )
                };
                assert_eq!(
                    cut(SplitShape::FourCorners),
                    cut(SplitShape::Box),
                    "{w}x{h} into {parts} {direction:?}"
                );
            }
        }
    }

    /// A 100 px wide, 40 px high area whose sides lean 1 px left every 5 down
    /// (top row y 20 starts at x 30).
    fn leaning_area() -> Vec<u32> {
        let left = |y: usize| (30.0 - 0.2 * (y as f64 - 20.0)).round() as usize;
        labels_of(
            200,
            80,
            &[(1, &|x, y| {
                (20..=59).contains(&y) && (left(y)..left(y) + 100).contains(&x)
            })],
        )
    }

    const LEANING_SIZE: ImageSize = ImageSize {
        width: 200,
        height: 80,
    };

    #[test]
    fn four_corners_cut_lean_with_the_sides() {
        let labels = leaning_area();
        let mut cache = cache_of(&labels, 200);
        split_shaped(
            &mut cache,
            SplitDirection::Columns,
            SplitShape::FourCorners,
            4,
            SplitPlacement::Even,
            LEANING_SIZE,
        );
        let mut parts: Vec<&Object> = cache
            .object_cache
            .values()
            .filter(|o| o.is_of(&CLASS_OUT, Scope::Global))
            .collect();
        parts.sort_by_key(|o| o.bbox[0]);
        assert_eq!(parts.len(), 4);
        for (k, part) in parts.iter().enumerate() {
            assert!(
                (part.area as i64 - 1000).abs() <= 40,
                "part {k}: {} px",
                part.area
            );
            // Every row: 25 px, starting 25·k after the area's left side.
            for y in [20usize, 39, 59] {
                let xs: Vec<usize> = (0..200)
                    .filter(|&x| part.is_part_of(x as u32, y as u32))
                    .collect();
                let left = (30.0 - 0.2 * (y as f64 - 20.0)).round() as i64;
                assert!(
                    (xs[0] as i64 - (left + 25 * k as i64)).abs() <= 1,
                    "part {k} row {y} starts at {}",
                    xs[0]
                );
                assert!((xs.len() as i64 - 25).abs() <= 1, "part {k} row {y}");
            }
        }
    }

    #[test]
    fn four_corners_of_an_object_that_has_more_corners_cut_like_the_box() {
        // An L: the four corners' area is far off the object's.
        let labels = labels_of(
            100,
            60,
            &[(1, &|x, y| {
                (10..=69).contains(&x) && (10..=49).contains(&y) && !(x >= 40 && y >= 30)
            })],
        );
        let cut = |shape| {
            let mut cache = cache_of(&labels, 100);
            split_shaped(
                &mut cache,
                SplitDirection::Columns,
                shape,
                3,
                SplitPlacement::Even,
                BLOT_SIZE,
            )
        };
        assert_eq!(cut(SplitShape::FourCorners), cut(SplitShape::Box));
    }

    #[test]
    fn four_corners_fit_the_parts_to_leaning_lanes() {
        // Lanes leaning with the area, 25 px apart, 19 px bright, the first
        // starting 5 px into the area: even cuts go through them.
        let mut cache = cache_of(&leaning_area(), 200);
        let pixels: Vec<f32> = (0..LEANING_SIZE.width * LEANING_SIZE.height)
            .map(|i| {
                let (x, y) = (i % LEANING_SIZE.width, i / LEANING_SIZE.width);
                let left = (30.0 - 0.2 * (y as f64 - 20.0)).round() as i64;
                let at = (x as i64 - left - 5).rem_euclid(25);
                if (3..22).contains(&at) { 200.0 } else { 20.0 }
            })
            .collect();
        cache.add_to_channel_cache(
            std::sync::Arc::new(ImageContainer::F32Gray(ManagedImage {
                data: Image::<f32, 1>::new(LEANING_SIZE, pixels).unwrap(),
                tile_offset: Point2d { x: 0, y: 0 },
                plane: None,
                dimensionality: ImageDimensionality::Planar,
            })),
            0,
            ImageTile {
                offset_x: 0,
                offset_y: 0,
                width: LEANING_SIZE.width,
                height: LEANING_SIZE.height,
            },
        );

        split_shaped(
            &mut cache,
            SplitDirection::Columns,
            SplitShape::FourCorners,
            4,
            SplitPlacement::FitToChannel {
                channel: ImageChannelIdx(0),
            },
            LEANING_SIZE,
        );

        let mut parts: Vec<&Object> = cache
            .object_cache
            .values()
            .filter(|o| o.is_of(&CLASS_OUT, Scope::Global))
            .collect();
        parts.sort_by_key(|o| o.bbox[0]);
        // Shifted by 5: three whole parts and the last cut at the area's end.
        assert_eq!(parts.len(), 4);
        for y in [20usize, 59] {
            let left = (30.0 - 0.2 * (y as f64 - 20.0)).round() as i64;
            let start = (0..200)
                .find(|&x| parts[1].is_part_of(x as u32, y as u32))
                .unwrap() as i64;
            assert!(
                (start - (left + 30)).abs() <= 1,
                "row {y}: part 1 starts at {start}"
            );
        }
    }

    #[test]
    fn draw_circle_with_a_diameter_uses_it() {
        let cmd = TransformObjects {
            function: TransformFunction::DrawCircle {
                diameter: 10.0,
                unit: SizeUnits::Pixels,
            },
            input_class: CLASS_IN,
            output_class: ObjectClass::Unset,
        };
        let mut cache = GlobalPipelineCache::default();
        let object = make_square_object(ID_A, 20, 20, 1, CLASS_IN);
        cache.object_cache.insert(object.id.clone(), object);
        run(
            &cmd,
            &mut cache,
            ImageSize {
                width: 100,
                height: 100,
            },
        );
        let circle = cache.object_cache.get(&ObjectId(ID_A)).unwrap();
        let [x_min, y_min, x_max, y_max] = circle.bbox;
        let (w, h) = (x_max - x_min + 1, y_max - y_min + 1);
        assert!((10..=11).contains(&w) && w == h, "{w} x {h}");
        assert!((76..=81).contains(&circle.area), "area {}", circle.area);
    }

    /// Speed and peak RAM of Expand Without Overlap: a 9 x 9 object every
    /// 40 px on a `BENCH_SIZE`² image (default 8192: 42,025 objects), grown
    /// by `BENCH_MARGIN` px (default 8) - release, one per process:
    /// `cargo test --release -p evanalyzer_core --lib bench_expand_without_overlap -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_expand_without_overlap() {
        let env = |name: &str, default: usize| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let (size, margin) = (env("BENCH_SIZE", 8192), env("BENCH_MARGIN", 8));
        let mut objects = Vec::new();
        let mut id = 1u128;
        for y in (0..size.saturating_sub(9)).step_by(40) {
            for x in (0..size.saturating_sub(9)).step_by(40) {
                objects.push(Object::new(ObjectInit {
                    id: ObjectId(id),
                    bbox: [x as u32, y as u32, x as u32 + 8, y as u32 + 8],
                    area: 81,
                    mask_data: BitVec::<u64, Lsb0>::repeat(true, 81),
                    ..Default::default()
                }));
                id += 1;
            }
        }
        let refs: Vec<&Object> = objects.iter().collect();
        let image = ImageSize {
            width: size,
            height: size,
        };
        let start = std::time::Instant::now();
        let grown = expand_without_overlap(&refs, margin as f64, image);
        let elapsed = start.elapsed();
        let hwm = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM"))
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let area: usize = grown.iter().map(|g| g.area).sum();
        eprintln!(
            "BENCH expand without overlap: {} objects on {size}², margin {margin}: {elapsed:?}, {area} px, {hwm}",
            objects.len()
        );
    }
}
