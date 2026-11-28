// # object_settings
//
// **Author:** Joachim Danmayr
// **Date:** 2026-02-06
//
// ## License
// Copyright 2026 Joachim Danmayr.
// Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::types::{
    classes::{ObjectClass, SegmentationClass},
    ids::{ObjectId, TrackId},
    image::{ImageDimensionality, ZProjection},
};
use bitvec::prelude::*;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[allow(dead_code)]
#[derive(Debug, Default, Serialize, Deserialize, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IntensitySettings {
    /// Sum of all pixel intensities in the object
    pub sum_intensity: f64,
    /// Minimum pixel intensity in the object
    pub min_intensity: f64,
    /// Maximum pixel intensity in the object
    pub max_intensity: f64,
    /// Average pixel intensity in the object
    #[serde(default)]
    pub avg_intensity: f64,
    /// How the pixel values spread (standard deviation) -
    /// none where not measured (an annotation stored before 2026-10-24).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub std_intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower_quartile_intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper_quartile_intensity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mad_intensity: Option<f64>,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrackSettings {
    pub id: TrackId,
    pub object_ids: Vec<ObjectId>,     // Ordered list of ROIs over time
    pub parent_track: Option<TrackId>, // If created by division
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectMetricSettings {
    // Global unique object ID
    pub id: ObjectId,

    // Semantic class after threshold
    pub segmentation_class: SegmentationClass,

    // Dedicated class after classify object - sorted: the same order in
    // every file.
    pub object_class: BTreeSet<ObjectClass>,

    // Excludes this object from AI classifier training even though it has an
    // `object_class` assigned (e.g. a bad/outlier annotation) - unlike
    // leaving `object_class` empty, the label is kept for display/manual
    // classification purposes, just not used as a training sample.
    #[serde(default)]
    pub exclude_from_training: bool,

    // Colocalization
    pub colocalized_with: IndexMap<ObjectClass, Vec<ObjectId>>,

    /// The objects this one belongs to, at most one per class: parent
    /// class -> parent object (set by Relate Objects).
    #[serde(default)]
    pub parents: IndexMap<ObjectClass, ObjectId>,

    // Tracking
    pub track: TrackSettings,

    // Are size
    pub area: usize,

    // Bounding box
    pub bbox: [u32; 4], // x_min, y_min, x_max, y_max

    #[schemars(with = "Vec<bool>")]
    pub mask_data: BitVec<u64, Lsb0>, // The mask data (relative to BBox)

    // True if it touches the edge
    pub touches_edge: bool,

    // Accumulators for moments & intensity
    pub sum_x: u64,
    pub sum_y: u64,
    pub sum_x2: u64,
    pub sum_y2: u64,
    pub sum_xy: u64,

    // Intensities
    pub intensities: IndexMap<i32, IntensitySettings>, // Intensity values for each image channel

    // Precomputed perimeter (pixels), filled from Object::get_perimeter so consumers
    // (e.g. the GUI object list) don't recompute the O(bbox area) boundary walk.
    #[serde(default)]
    pub perimeter: f32,

    // Image plane information. A manual annotation marks the object in every
    // channel: its `c_stack` is 0 and not used.
    pub z_stack: i32,
    pub c_stack: i32,
    pub t_stack: i32,

    /// The z-projection it was drawn on (a Max, Avg, ... view), measured on
    /// it - `None`: of plane `z_stack`. One drawn on a projection belongs to
    /// the projections of frame `t_stack` (`z_stack` is 0 and not used): it
    /// is shown in projection views and used by analyses on a z-projection
    /// only. An object of one plane is shown on that plane and in projection
    /// views, and used by analyses of that plane and on a z-projection.
    #[serde(default, skip_serializing_if = "is_one_plane")]
    pub z_projection: ZProjection,

    /// One plane (`z_stack`) or a volume of `depth` planes from `z_stack` on -
    /// then `bbox` is the box of every plane and `mask_data` covers them one
    /// after the other (z-major).
    #[serde(default)]
    pub dimensionality: ImageDimensionality,

    /// z moments of a volume, z counted from `z_stack` (0 for one plane).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sum_z: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sum_z2: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sum_xz: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sum_yz: u64,
}

impl ObjectMetricSettings {
    /// Whether it is one pixel (a spot marked with the Spot tool).
    pub fn is_point(&self) -> bool {
        self.bbox[0] == self.bbox[2] && self.bbox[1] == self.bbox[3]
    }

    /// The centre of its pixels on its (first) plane, `[x, y]` in image
    /// pixels with a pixel's centre at `+ 0.5` - of one pixel its centre,
    /// of an empty mask the box's.
    pub fn centre(&self) -> [f32; 2] {
        let [x0, y0, x1, y1] = self.bbox;
        let width = (x1 - x0 + 1) as usize;
        let plane = width * (y1 - y0 + 1) as usize;
        let (mut sx, mut sy, mut n) = (0u64, 0u64, 0u64);
        for i in self.mask_data.iter_ones().take_while(|&i| i < plane) {
            sx += (i % width) as u64;
            sy += (i / width) as u64;
            n += 1;
        }
        if n == 0 {
            return [
                (x0 + x1) as f32 / 2.0 + 0.5,
                (y0 + y1) as f32 / 2.0 + 0.5,
            ];
        }
        [
            x0 as f32 + sx as f32 / n as f32 + 0.5,
            y0 as f32 + sy as f32 / n as f32 + 0.5,
        ]
    }
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn is_one_plane(value: &ZProjection) -> bool {
    *value == ZProjection::None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(bbox: [u32; 4], bits: &[u8]) -> ObjectMetricSettings {
        ObjectMetricSettings {
            bbox,
            mask_data: bits.iter().map(|&b| b == 1).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_point_is_centred_on_its_pixel() {
        let point = shape([4, 7, 4, 7], &[1]);
        assert!(point.is_point());
        assert_eq!(point.centre(), [4.5, 7.5]);
    }

    #[test]
    fn a_shape_is_centred_on_its_pixels_not_its_box() {
        // 3x2 box at (10, 20), only the right column set.
        let right = shape([10, 20, 12, 21], &[0, 0, 1, 0, 0, 1]);
        assert!(!right.is_point());
        assert_eq!(right.centre(), [12.5, 21.0]);
        // Empty mask: the box's centre.
        assert_eq!(shape([10, 20, 12, 21], &[0; 6]).centre(), [11.5, 21.0]);
    }

    #[test]
    fn a_volume_is_centred_on_its_first_plane() {
        // 2x1 box, two planes: left pixel on plane 0, right one on plane 1.
        assert_eq!(shape([0, 0, 1, 0], &[1, 0, 0, 1]).centre(), [0.5, 0.5]);
    }

    #[test]
    fn an_object_of_one_plane_is_saved_without_a_projection() {
        let json = serde_json::to_value(ObjectMetricSettings::default()).unwrap();
        assert!(json.get("zProjection").is_none());
        let projected = ObjectMetricSettings {
            z_projection: ZProjection::AvgIntensity,
            ..Default::default()
        };
        let json = serde_json::to_value(&projected).unwrap();
        assert_eq!(json["zProjection"], "AvgIntensity");
        let back: ObjectMetricSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back.z_projection, ZProjection::AvgIntensity);
    }
}
