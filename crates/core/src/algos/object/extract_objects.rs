//! # object
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-02-03
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::ImageDimensionality;
use crate::image::ImageSize;
use crate::image::Point2d;
use crate::object::ObjectClasses;
use crate::pipeline::scope::Scope;
use crate::{
    ImagePlane,
    algos::{ExecutionScope, ImageAlgorithm},
    object::{Intensity, Object, ObjectInit},
    pipeline::{
        pipeline_cache::{GlobalPipelineCache, channel_pixel_slice, sample_channel_pixel},
        pipeline_context::PipelineContext,
    },
};
use bitvec::{order::Lsb0, vec::BitVec};
use evanalyzer_cfg::core_types::{
    CitationMetadata, InternalErrors, ObjectClass, ObjectId, SegmentationClass,
};
use indexmap::IndexMap;
use macros::CommandsMeta;
use std::sync::Arc;

/// Represents a bounded object extracted from a labeled image.
/// A command to extract spatial statistics and bounding boxes from labeled objects.
#[derive(CommandsMeta)]
#[cmdsmeta(category = "extract", next = "object")]
pub struct ExtractObjects {
    /// Maximum allowed ROIs to extract.
    ///
    /// If this limit is exceeded the pipeline fails.
    /// This is a protection against memory overload.
    #[cmdsmeta(
        default = 100000,
        min = 100000,
        max = 100000,
        step = 1,
        optional = true,
        visibility = Advanced
    )]
    pub max_objects_before_fail: i32,

    /// Which object class the objects of a segmentation class get.
    ///
    /// Without an entry, a segmentation class's objects get the project class
    /// with the same number - what the Threshold's class choice means. Inside
    /// a module, map to one of the module's own classes to keep the
    /// objects internal to the module.
    #[cmdsmeta(optional, display_name = "Class Mapping", visibility = Advanced)]
    pub class_mapping: Vec<ExtractClassMapping>,
}

/// The object class the objects of one segmentation class get.
#[derive(CommandsMeta)]
pub struct ExtractClassMapping {
    /// The segmentation class, as set by Threshold, Pixel classifier, ...
    #[cmdsmeta(summary = true)]
    pub segmentation_class: SegmentationClass,

    /// The object class its objects get: a project class, or inside a
    /// module one of the module's own classes.
    pub object_class: ObjectClass,
}

impl ExtractObjects {
    /// The object class the objects of `segmentation_class` get - see
    /// [`Self::class_mapping`].
    fn object_class_for(&self, segmentation_class: SegmentationClass) -> ObjectClass {
        self.class_mapping
            .iter()
            .find(|m| m.segmentation_class == segmentation_class)
            .map_or_else(
                || ObjectClass::from_segmentation_class(segmentation_class),
                |m| m.object_class,
            )
    }
}

impl ImageAlgorithm for ExtractObjects {
    /// Extracts object data from a U32Label image.
    ///
    /// The process performs a single-pass scan ($O(N)$) to minimize CPU overhead:
    /// 1. **Extent Tracking**: For every non-zero pixel, the algorithm updates the
    ///    running min/max coordinates for that specific Label ID.
    /// 2. **Area Calculation**: Increments the pixel count for each unique ID.
    /// 3. **object Finalization**: Converts tracked extents into width/height dimensions.
    ///
    /// # Errors
    /// Returns [`InternalErrors::FormatMismatch`] if the input image is not U32Label.
    fn execute(
        &self,
        ctx: &mut PipelineContext,
        cache: &mut GlobalPipelineCache,
    ) -> Result<(), InternalErrors> {
        let tile = ctx.image_meta.image_tile_info;
        let scope = ctx.scope;
        let size = ctx.get_image_size();
        let (w, h) = (size.width, size.height);

        // Semantic Labels (Pixel Class which defines which pixel belongs to which class)
        let segmentation_slice = ctx.get_segmentation_map()?.as_slice();

        // Instance IDs (Each individual object gets its own instance id)
        let instance_map_slice = ctx.get_instance_map()?.as_slice();

        // ConnectedComponents emits dense, contiguous instance ids (1..=max_id), so every
        // per-object accumulator can be indexed by id with a flat Vec. This avoids the
        // per-pixel HashMap lookups and id bookkeeping the previous version paid for.
        let max_id = instance_map_slice.iter().copied().max().unwrap_or(0) as usize;
        if max_id == 0 {
            return Ok(()); // no objects in this tile
        }

        // Dense re-indexing guarantees every id in 1..=max_id has at least one pixel.
        let object_count = max_id;
        if object_count > self.max_objects_before_fail as usize {
            return Err(InternalErrors::TooManyObjects(format!(
                "Detected {} objects, limit is {}. Adjust upstream filter parameters to reduce noise.",
                object_count, self.max_objects_before_fail
            )));
        }

        // Hoist loop-invariant lookups out of the per-pixel hot path. In particular
        // resolving the channel views allocates a Vec, so doing it once per pixel
        // would dominate the runtime.
        let tile_offset = ctx.get_image_tile_offset();
        let full_image_size = ctx.full_image_size();
        let plane = ctx.get_image_plane().unwrap_or(ImagePlane {
            z: -1,
            c: -1,
            t: -1,
        });

        // Resolve each channel's pixel slice once. The previous per-pixel path
        // re-matched the container type for every pixel — loop-invariant per channel.
        // Channel images are loaded for this exact tile (see `prepare_pipeline_cache`),
        // so they share the tile's own pixel grid 1:1 with the label/instance maps -
        // no resolution scaling against `full_image_size` applies here, the channel
        // index is identical to the label map's `row + x`.
        let channel_views = cache.resolve_channel_views();
        let n_ch = channel_views.len();
        // Pass 2 (below) only needs the channel ids, not the pixel slices - pulling
        // them out as an owned Vec lets this borrow of `cache` end after pass 1, so
        // `cache.object_cache.extend(..)` can borrow `cache` mutably afterwards.
        let channel_ids: Vec<i32> = channel_views.iter().map(|(idx, _, _)| idx.0).collect();
        // `resolve_channel_views` now hands back an owned `Arc<ImageContainer>` per
        // channel (it has to - see its own doc comment), not a borrowed `&[f32]`
        // slice directly. Resolve the actual slices once here, borrowing from the
        // `Arc`s that `channel_views` keeps alive for the rest of this function -
        // still outside the hot per-pixel loop below, so nothing re-matches the
        // container type per pixel the way the comment above already guards against.
        let channel_slices: Vec<(bool, &[f32])> = channel_views
            .iter()
            .map(|(_, is_rgb, container)| {
                (*is_rgb, channel_pixel_slice(container).unwrap_or_default())
            })
            .collect();
        let n_obj = max_id + 1;

        // Struct-of-arrays accumulators. Pass 1 only ever touches these small, contiguous
        // arrays (indexed by instance id) instead of the large `Object` struct and its
        // per-object intensity IndexMap — far better cache behaviour on the hot per-pixel
        // path. The full `Object`s are assembled once, in pass 2.
        let mut area = vec![0usize; n_obj];
        let mut bbox = vec![[u32::MAX, u32::MAX, 0u32, 0u32]; n_obj];
        let mut sum_x = vec![0u64; n_obj];
        let mut sum_y = vec![0u64; n_obj];
        let mut sum_x2 = vec![0u64; n_obj];
        let mut sum_y2 = vec![0u64; n_obj];
        let mut sum_xy = vec![0u64; n_obj];
        let mut seg_class = vec![0u32; n_obj];
        let mut touches_edge = vec![false; n_obj];

        // Per-(object, channel) intensity accumulators, indexed `id * n_ch + ci`.
        // Only sum / min / max are kept; mean (avg) is derived as sum / area in pass 2.
        // No per-pixel value storage here - pass 2 collects one object's values at a
        // time for its spread (median, quartiles, ...), in buffers reused across objects.
        let mut i_sum = vec![0f64; n_obj * n_ch];
        let mut i_min = vec![f64::MAX; n_obj * n_ch];
        let mut i_max = vec![f64::MIN; n_obj * n_ch];

        // --- Pass 1: accumulate per-object area, moments, intensities and bbox ---
        let edge_x = full_image_size.width.saturating_sub(1);
        let edge_y = full_image_size.height.saturating_sub(1);
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let id = instance_map_slice[row + x] as usize;
                if id == 0 {
                    continue;
                }

                let x_abs = x + tile_offset.x;
                let y_abs = y + tile_offset.y;

                seg_class[id] = segmentation_slice[row + x];

                // Sample intensity for each pre-resolved channel.
                let sample = row + x;
                let base = id * n_ch;
                for (ci, (is_rgb, slice)) in channel_slices.iter().enumerate() {
                    let val = sample_channel_pixel(*is_rgb, slice, sample) as f64;
                    let k = base + ci;
                    i_sum[k] += val;
                    if val < i_min[k] {
                        i_min[k] = val;
                    }
                    if val > i_max[k] {
                        i_max[k] = val;
                    }
                }

                // Moments (for centroid / ellipse) use absolute coordinates.
                area[id] += 1;
                sum_x[id] += x_abs as u64;
                sum_y[id] += y_abs as u64;
                sum_x2[id] += (x_abs * x_abs) as u64;
                sum_y2[id] += (y_abs * y_abs) as u64;
                sum_xy[id] += (x_abs * y_abs) as u64;

                if x_abs == 0 || y_abs == 0 || x_abs == edge_x || y_abs == edge_y {
                    touches_edge[id] = true;
                }

                let b = &mut bbox[id];
                b[0] = b[0].min(x_abs as u32); // x_min
                b[1] = b[1].min(y_abs as u32); // y_min
                b[2] = b[2].max(x_abs as u32); // x_max
                b[3] = b[3].max(y_abs as u32); // y_max
            }
        }

        // --- Pass 2: assemble each object (mask, intensities, geometry) ---
        // Kept single-threaded on purpose: the pipeline parallelizes across images (one
        // core per image), so adding threads here would oversubscribe the CPU.
        // One object's pixel values per channel, for its intensity distribution.
        let mut values: Vec<Vec<f32>> = vec![Vec::new(); n_ch];
        cache
            .object_cache
            .extend((1..=max_id).filter(|&id| area[id] != 0).map(|id| {
                let bb = bbox[id];
                let rw = (bb[2] - bb[0] + 1) as usize;
                let rh = (bb[3] - bb[1] + 1) as usize;

                // Build the bbox-relative bitmask by re-scanning only the bbox window,
                // collecting the object's pixel values on the way.
                let mut mask = BitVec::<u64, Lsb0>::repeat(false, rw * rh);
                for channel in values.iter_mut() {
                    channel.clear();
                }
                for ry in 0..rh {
                    for rx in 0..rw {
                        // Convert bbox-local coords to tile-local for slice indexing.
                        let tile_x = rx + bb[0] as usize - tile_offset.x;
                        let tile_y = ry + bb[1] as usize - tile_offset.y;
                        let sample = tile_y * w + tile_x;
                        if instance_map_slice[sample] == id as u32 {
                            mask.set(ry * rw + rx, true);
                            for ((is_rgb, slice), channel) in
                                channel_slices.iter().zip(values.iter_mut())
                            {
                                channel.push(sample_channel_pixel(*is_rgb, slice, sample));
                            }
                        }
                    }
                }

                // Per-channel intensity stats from the SoA accumulators (mean = sum / area,
                // every pixel contributes one sample per channel), the spread from the
                // values collected above.
                let base = id * n_ch;
                let n = area[id] as f64;
                let mut intensities = IndexMap::with_capacity(n_ch);
                for (ci, &ch_idx) in channel_ids.iter().enumerate() {
                    let k = base + ci;
                    let mut intensity = Intensity {
                        sum_intensity: i_sum[k],
                        min_intensity: i_min[k],
                        max_intensity: i_max[k],
                        avg_intensity: i_sum[k] / n,
                        ..Default::default()
                    };
                    intensity.set_spread(&mut values[ci]);
                    intensities.insert(ch_idx, intensity);
                }

                // The object class, so Classify Objects isn't mandatory - local
                // ones put the object in the scope of the module running this.
                let segmentation_class = SegmentationClass(seg_class[id]);
                let object_class = self.object_class_for(segmentation_class);

                // `Object::new` finalizes geometry (perimeter/ellipse) from the mask and moments.
                let object = Object::new(ObjectInit {
                    id: ObjectId::next(),
                    segmentation_class,
                    object_class: if object_class == ObjectClass::Unset {
                        ObjectClasses::new()
                    } else {
                        ObjectClasses::from([object_class])
                    },
                    scope: scope.of_class(&object_class),
                    bbox: bb,
                    mask_data: mask,
                    area: area[id],
                    touches_edge: touches_edge[id],
                    sum_x: sum_x[id],
                    sum_y: sum_y[id],
                    sum_x2: sum_x2[id],
                    sum_y2: sum_y2[id],
                    sum_xy: sum_xy[id],
                    intensities,
                    plane,
                    source_tile: tile,
                    ..Default::default()
                });

                (object.id.clone(), object)
            }));

        Ok(())
    }

    fn name(&self) -> &'static str {
        "Extract Objects"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        vec![&CitationMetadata::DANMAYR]
    }

    fn execution_scope(&self) -> ExecutionScope {
        ExecutionScope::Tile
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::image::{Image, ImageSize};
    use crate::{
        F32Gray, ImagePlane, ImageTile,
        image::{ManagedImage, PixelSizes},
    };
    use bitvec::slice::BitSlice;
    // Adjust imports based on your internal project structure

    #[test]
    fn test_extract_objects_full_validation() {
        let size = ImageSize {
            width: 10,
            height: 10,
        };
        let mut ctx = PipelineContext::new_test::<F32Gray>(size).unwrap();
        let mut cache = GlobalPipelineCache::default();

        // 1. Setup Mock Data
        // Create an Intensity Image (f32)
        let mut intensity = vec![0.0f32; 100];
        // Create a Semantic Label Image (u32)
        let mut labels = vec![0u32; 100];
        // Create an Instance Class Image (u32) - This is what ExtractObjects iterates on
        let mut classes = vec![0u32; 100];

        // Define Object 1: A 2x2 square in the middle
        // Positions: (4,4), (4,5), (5,4), (5,5)
        for y in 4..6 {
            for x in 4..6 {
                let idx = y * 10 + x;
                intensity[idx] = 10.0; // Mean should be 10.0
                labels[idx] = 1; // Semantic: Type A
                classes[idx] = 1; // Instance ID: 1
            }
        }

        // Define Object 2: A single pixel touching the edge
        intensity[0] = 5.0;
        labels[0] = 2; // Semantic: Type B
        classes[0] = 2; // Instance ID: 2

        // Load data into context (assuming your API allows this)
        ctx.image = Arc::new(crate::image::ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(
                ImageSize {
                    width: 10,
                    height: 10,
                },
                intensity.to_vec(),
            )
            .expect("Failed to create test image"),
            tile_offset: Point2d { x: 0, y: 0 },
            plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
            dimensionality: ImageDimensionality::Planar,
        }));

        ctx.segmentation_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(
                ImageSize {
                    width: 10,
                    height: 10,
                },
                labels.to_vec(),
            )
            .expect("Failed to create test image"),
        ));

        ctx.instance_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(
                ImageSize {
                    width: 10,
                    height: 10,
                },
                classes.to_vec(),
            )
            .expect("Failed to create test image"),
        ));

        cache.add_to_channel_cache(ctx.image.clone(), 0, ImageTile::default());

        // 2. Execute Algorithm
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![],
        };
        extractor
            .execute(&mut ctx, &mut cache)
            .expect("Extraction failed");

        let mut objects: Vec<&Object> = cache.object_cache.values().collect();
        // Sort by area (ascending) so the single-pixel edge object is [0] and
        // the 2×2 square is [1]. Sorting by ObjectId is unsafe because UUIDv7
        // is time-based and interleaves with IDs from parallel tests.
        objects.sort_by_key(|r| r.area);
        assert_eq!(objects.len(), 2);

        // 3. Assertions for Object 1 (The 2x2 Square) — larger area, index 1
        let object1 = objects[1];

        assert_eq!(object1.area, 4);
        assert_eq!(object1.bbox, [4, 4, 5, 5]); // [min_x, min_y, max_x, max_y]
        assert_eq!(object1.intensities.get(&0).unwrap().sum_intensity, 40.0);
        assert_eq!(object1.intensities.get(&0).unwrap().max_intensity, 10.0);
        assert_eq!(object1.segmentation_class, SegmentationClass(1));
        assert!(!object1.touches_edge);

        // Test Centroid
        let (cx, cy) = object1.get_centroid();
        assert_eq!(cx, 4.5);
        assert_eq!(cy, 4.5);

        // Test Ellipse (A square should have equal major/minor)
        let ellipse = object1.get_ellipse();
        assert!(ellipse.major > 0.0);
        assert!((ellipse.major - ellipse.minor).abs() < 0.001); // Symmetry check
        assert_eq!(ellipse.eccentricity, 0.0); // Square is circle-like in moments

        // 4. Assertions for Object 2 (The Edge Pixel) - lower ObjectId, index 0
        let object2 = objects[0];
        assert!(object2.touches_edge);
        assert_eq!(object2.area, 1);

        // 5. Test Compressed Mask for Object 1
        // object 1 is 2x2. Mask data should have bits set for a 2x2 area.
        // bitset_size = (2*2 + 63) / 64 = 1.
        assert_eq!(object1.mask_data.len(), 4);
        assert!(object1.mask_data[0]);
        assert!(object1.mask_data[1]);
        assert!(object1.mask_data[2]);
        assert!(object1.mask_data[3]);
    }

    /// Each extracted object's intensities match the reference (fixture from
    /// `tests/object_intensity.json`).
    #[test]
    fn extracted_intensities_match_reference() {
        use crate::object::intensities::tests::{assert_matches_reference, reference_cases};
        let mut compared = 0;
        for case in reference_cases() {
            let size = ImageSize {
                width: case.width,
                height: case.height,
            };
            let mut ctx = PipelineContext::new_test::<F32Gray>(size).unwrap();
            let mut cache = GlobalPipelineCache::default();
            ctx.image = Arc::new(crate::image::ImageContainer::F32Gray(ManagedImage {
                data: Image::<f32, 1>::new(size, case.image.to_vec()).unwrap(),
                tile_offset: Point2d { x: 0, y: 0 },
                plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
                dimensionality: ImageDimensionality::Planar,
            }));
            let semantic: Vec<u32> = case.labels.iter().map(|&l| u32::from(l > 0)).collect();
            ctx.segmentation_map = Some(std::sync::Arc::new(
                Image::<u32, 1>::new(size, semantic.to_vec()).unwrap(),
            ));
            ctx.instance_map = Some(std::sync::Arc::new(
                Image::<u32, 1>::new(size, case.labels.to_vec()).unwrap(),
            ));
            cache.add_to_channel_cache(ctx.image.clone(), 0, ImageTile::default());
            ExtractObjects {
                max_objects_before_fail: 100_000,
                class_mapping: vec![],
            }
            .execute(&mut ctx, &mut cache)
            .unwrap();
            for object in cache.object_cache.values() {
                // The label at the object's first pixel.
                let first = object.mask_data.first_one().unwrap();
                let width = (object.bbox[2] - object.bbox[0] + 1) as usize;
                let x = object.bbox[0] as usize + first % width;
                let y = object.bbox[1] as usize + first / width;
                let label = case.labels[y * case.width + x] as usize;
                assert_matches_reference(&object.intensities[&0], &case, label);
                compared += 1;
            }
        }
        assert_eq!(compared, 57);
    }

    #[test]
    fn test_extract_objects_with_tile_offset() {
        // Setup: Full image 50x60, Tile 15x20 at offset 10x15
        let full_size = ImageSize {
            width: 50,
            height: 60,
        };
        let tile_size = ImageSize {
            width: 15,
            height: 20,
        };
        let offset = Point2d { x: 10, y: 15 };

        let mut ctx =
            PipelineContext::new_test_with_offset::<F32Gray>(tile_size, full_size, offset).unwrap();
        let mut cache = GlobalPipelineCache::default();

        // Define a 1x1 object at the very top-left of this tile (local 0,0)
        // Global coordinates should be (10+0, 15+0) = (10, 15)
        let mut classes = vec![0u32; 15 * 20];
        classes[0] = 3; // Instance ID 3

        let mut intensity = vec![1.0f32; 15 * 20];
        intensity[0] = 50.0; // Value at local (0,0)

        // Mock ImageContainer in Context
        ctx.image = Arc::new(crate::image::ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(tile_size, intensity.to_vec()).unwrap(),
            tile_offset: offset,
            plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
            dimensionality: ImageDimensionality::Planar,
        }));

        ctx.instance_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(tile_size, classes.to_vec()).unwrap(),
        ));

        // Semantic labels are required by the logic
        let labels = vec![1u32; 15 * 20];
        ctx.segmentation_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(tile_size, labels.to_vec()).unwrap(),
        ));

        cache.add_to_channel_cache(ctx.image.clone(), 0, ImageTile::default());

        // Execute
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![],
        };
        extractor
            .execute(&mut ctx, &mut cache)
            .expect("Extraction failed");

        // Assertions - only one object was created
        assert_eq!(cache.object_cache.len(), 1);
        let object = cache
            .object_cache
            .values()
            .next()
            .expect("object not found");

        // The bounding box should be in GLOBAL coordinates
        assert_eq!(object.bbox, [10, 15, 10, 15]);

        // Centroid should be the global coordinate (10.0, 15.0)
        let (cx, cy) = object.get_centroid();
        assert_eq!(cx, 10.0);
        assert_eq!(cy, 15.0);

        // Intensity check
        assert_eq!(object.intensities.get(&0).unwrap().sum_intensity, 50.0);
    }

    #[test]
    fn test_extract_objects_samples_correct_pixel_per_object_in_a_multi_tile_image() {
        // Regression test: when the full image is larger than the current tile (the
        // whole-slide-image / multi-tile case), intensity sampling must use the tile's
        // own pixel grid directly - not scale coordinates by tile_size/full_image_size,
        // which truncates to 0 for any real multi-tile image and made every object
        // sample channel pixel 0 regardless of its actual position.
        let full_size = ImageSize {
            width: 50,
            height: 60,
        };
        let tile_size = ImageSize {
            width: 15,
            height: 20,
        };
        let offset = Point2d { x: 10, y: 15 };

        let mut ctx =
            PipelineContext::new_test_with_offset::<F32Gray>(tile_size, full_size, offset).unwrap();
        let mut cache = GlobalPipelineCache::default();

        // Two objects at different tile-local positions, each with a distinct intensity.
        let mut classes = vec![0u32; 15 * 20];
        classes[0] = 1; // local (0,0)
        classes[5 * 15 + 7] = 2; // local (7,5)

        let mut intensity = vec![0.0f32; 15 * 20];
        intensity[0] = 10.0;
        intensity[5 * 15 + 7] = 99.0;

        ctx.image = Arc::new(crate::image::ImageContainer::F32Gray(ManagedImage {
            data: Image::<f32, 1>::new(tile_size, intensity.to_vec()).unwrap(),
            tile_offset: offset,
            plane: Some(ImagePlane { z: 0, c: 0, t: 0 }),
            dimensionality: ImageDimensionality::Planar,
        }));

        ctx.instance_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(tile_size, classes.to_vec()).unwrap(),
        ));
        let labels = vec![1u32; 15 * 20];
        ctx.segmentation_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(tile_size, labels.to_vec()).unwrap(),
        ));

        cache.add_to_channel_cache(ctx.image.clone(), 0, ImageTile::default());

        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![],
        };
        extractor
            .execute(&mut ctx, &mut cache)
            .expect("Extraction failed");

        assert_eq!(cache.object_cache.len(), 2);
        let mut objects: Vec<&Object> = cache.object_cache.values().collect();
        objects.sort_by_key(|r| r.intensities.get(&0).unwrap().sum_intensity as i64);

        assert_eq!(objects[0].intensities.get(&0).unwrap().sum_intensity, 10.0);
        assert_eq!(
            objects[1].intensities.get(&0).unwrap().sum_intensity,
            99.0,
            "second object must sample its own pixel, not object 1's"
        );
    }

    #[test]
    fn test_name() {
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![],
        };
        let name = extractor.name();
        assert_eq!(name, "Extract Objects");
    }

    // ---- Class mapping ----

    /// A context with two objects: a 2×2 square of segmentation class 1 and
    /// a single pixel of segmentation class 2.
    fn two_segmentation_classes() -> PipelineContext {
        let size = ImageSize {
            width: 10,
            height: 10,
        };
        let mut ctx = PipelineContext::new_test::<F32Gray>(size).unwrap();
        let mut labels = vec![0u32; 100];
        let mut instances = vec![0u32; 100];
        for idx in [44, 45, 54, 55] {
            labels[idx] = 1;
            instances[idx] = 1;
        }
        labels[0] = 2;
        instances[0] = 2;
        ctx.segmentation_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(size, labels.to_vec()).unwrap(),
        ));
        ctx.instance_map = Some(std::sync::Arc::new(
            Image::<u32, 1>::new(size, instances.to_vec()).unwrap(),
        ));
        ctx
    }

    /// The objects `extractor` extracts in `scope`, by segmentation class.
    fn extract_in(extractor: &ExtractObjects, scope: Scope) -> Vec<Object> {
        let mut ctx = two_segmentation_classes();
        ctx.scope = scope;
        let mut cache = GlobalPipelineCache::default();
        cache.add_to_channel_cache(ctx.image.clone(), 0, ImageTile::default());
        extractor.execute(&mut ctx, &mut cache).unwrap();
        let mut objects: Vec<Object> = cache.object_cache.into_iter().map(|(_, o)| o).collect();
        objects.sort_by_key(|o| o.segmentation_class);
        objects
    }

    fn mapping(segmentation_class: u32, object_class: ObjectClass) -> ExtractClassMapping {
        ExtractClassMapping {
            segmentation_class: SegmentationClass(segmentation_class),
            object_class,
        }
    }

    #[test]
    fn without_a_mapping_objects_get_the_project_class_of_their_segmentation_class() {
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![],
        };
        let objects = extract_in(&extractor, Scope::Global);
        assert!(objects[0].is_of(&ObjectClass::Global(1), Scope::Global));
        assert!(objects[1].is_of(&ObjectClass::Global(2), Scope::Global));
    }

    #[test]
    fn mapped_classes_are_used_and_local_ones_keep_the_objects_in_the_modules_scope() {
        let module = Scope::Scoped(crate::pipeline::scope::ScopeId(3));
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            // Segmentation class 1 internal, 2 a result.
            class_mapping: vec![
                mapping(1, ObjectClass::Local(1)),
                mapping(2, ObjectClass::Global(7)),
            ],
        };
        let objects = extract_in(&extractor, module);

        assert_eq!(objects[0].scope(), module);
        assert!(objects[0].is_of(&ObjectClass::Local(1), module));
        assert_eq!(objects[1].scope(), Scope::Global);
        assert!(objects[1].is_of(&ObjectClass::Global(7), module));
    }

    #[test]
    fn a_segmentation_class_mapped_to_no_class_gives_objects_without_class() {
        let extractor = ExtractObjects {
            max_objects_before_fail: 100_000,
            class_mapping: vec![mapping(2, ObjectClass::Unset)],
        };
        let objects = extract_in(&extractor, Scope::Global);
        assert!(
            objects[0].is_of(&ObjectClass::Global(1), Scope::Global),
            "unmapped"
        );
        assert!(objects[1].object_classes().is_empty());
    }
}
