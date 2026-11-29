//! # annotation_plane
//!
//! Which plane an annotation (a stored object) belongs to.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-22
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::ZProjection;
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;

/// The plane of a stored object.
pub trait ObjectMetricSettingsExt {
    /// Whether this object (of one plane, or drawn on a z-projection - not a
    /// volume's) belongs to plane `z` of frame `t`, or (`z: None`) to the
    /// z-projection of frame `t`: what an analysis of that image uses, and
    /// what the viewer shows on it (see [`ObjectMetricSettings::z_projection`]).
    fn belongs_to(&self, z: Option<i32>, t: i32) -> bool;

    /// Whether it is one pixel (a spot marked with the Spot tool).
    fn is_point(&self) -> bool;

    /// The centre of its pixels on its (first) plane, `[x, y]` in image
    /// pixels with a pixel's centre at `+ 0.5` - of one pixel its centre,
    /// of an empty mask the box's.
    fn centre(&self) -> [f32; 2];
}

impl ObjectMetricSettingsExt for ObjectMetricSettings {
    fn belongs_to(&self, z: Option<i32>, t: i32) -> bool {
        self.t_stack == t
            && match z {
                None => true,
                Some(z) => self.z_projection == ZProjection::None && self.z_stack == z,
            }
    }

    fn is_point(&self) -> bool {
        self.bbox[0] == self.bbox[2] && self.bbox[1] == self.bbox[3]
    }

    fn centre(&self) -> [f32; 2] {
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
            return [(x0 + x1) as f32 / 2.0 + 0.5, (y0 + y1) as f32 / 2.0 + 0.5];
        }
        [
            x0 as f32 + sx as f32 / n as f32 + 0.5,
            y0 as f32 + sy as f32 / n as f32 + 0.5,
        ]
    }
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
    fn a_planes_object_belongs_to_its_plane_and_the_projections_of_its_frame() {
        let object = ObjectMetricSettings {
            z_stack: 3,
            t_stack: 1,
            ..Default::default()
        };
        assert!(object.belongs_to(Some(3), 1));
        assert!(object.belongs_to(None, 1));
        assert!(!object.belongs_to(Some(2), 1), "another plane");
        assert!(!object.belongs_to(Some(3), 0), "another frame");
        assert!(!object.belongs_to(None, 0), "a projection of another frame");
    }

    #[test]
    fn an_object_drawn_on_a_projection_belongs_to_the_projections_of_its_frame_only() {
        let object = ObjectMetricSettings {
            t_stack: 1,
            z_projection: ZProjection::MaxIntensity,
            ..Default::default()
        };
        assert!(object.belongs_to(None, 1));
        assert!(!object.belongs_to(Some(0), 1), "not plane 0, its unused z");
        assert!(!object.belongs_to(None, 2));
    }
}
