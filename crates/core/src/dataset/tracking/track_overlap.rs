//! # Track Overlap
//!
//! Links the objects of a time-lapse into tracks by how much their masks
//! overlap - for large objects that move less than their size from frame
//! to frame (e.g. cells), where no distance needs to be chosen.
//!
//! ## Overview
//! A link costs `1 - IoU` (intersection over union of the two masks); it
//! is possible from an IoU of `min_overlap` on. Merges and splits compare
//! the smaller object with the bigger one instead - a daughter covers at
//! most half of its mother, but nearly all of it lies inside her: their
//! cost is `1 - intersection / smaller area`, times the amount penalty of
//! Track LAP. The linking steps are those of
//! [`crate::dataset::libs::linking`]. Without stored masks, the bounding
//! boxes overlap instead.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-29
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::dataset::libs::linking::{
    self, GapOptions, JAQAMAN_2008, JONKER_1987, Linker, MergeSplitAmount,
};
use crate::dataset::{DatasetAlgorithm, DatasetContext};
use crate::storage::stored_object::StoredObject;
use evanalyzer_cfg::core_types::{CitationMetadata, ImageChannelIdx, InternalErrors, ObjectClass};
use macros::CommandsMeta;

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
#[derive(CommandsMeta)]
#[cmdsmeta(category = "dataset", display_name = "Track Overlap")]
pub struct TrackOverlap {
    /// Object class to track.
    pub object_class: ObjectClass,

    /// How much two objects must overlap to be linked: intersection over
    /// union, from 0 to 1 (1: the same mask). For a merge or split, the
    /// part of the smaller object inside the bigger one.
    #[cmdsmeta(default = 0.3, min = 0.01, max = 1.0, step = 0.05)]
    pub min_overlap: f32,

    /// How many frames in a row an object may be missing and its track
    /// still continue. 0: no gap closing.
    #[cmdsmeta(default = 2, min = 0, max = 100)]
    pub max_gap_frames: usize,

    /// Detect two objects merging into one.
    pub merging: bool,

    /// Detect one object splitting into two (e.g. cell division).
    pub splitting: bool,

    /// What a merge adds up and a split divides.
    #[cmdsmeta(default = MergeSplitAmount::Area, visibility = Advanced)]
    pub merge_split_amount: MergeSplitAmount,

    /// The channel of the intensity, if `merge_split_amount` is the
    /// intensity.
    #[cmdsmeta(visibility = Advanced)]
    pub channel: ImageChannelIdx,
}

impl DatasetAlgorithm for TrackOverlap {
    fn execute(&self, ctx: &mut DatasetContext) -> Result<(), InternalErrors> {
        if !(self.min_overlap > 0.0 && self.min_overlap <= 1.0) {
            return Err(InternalErrors::InvalidArgument(
                "Track Overlap: the minimum overlap must be greater than 0 and at most 1".into(),
            ));
        }
        let options = GapOptions {
            max_gap_frames: self.max_gap_frames as i32,
            merging: self.merging,
            splitting: self.splitting,
            amount: self.merge_split_amount.of(self.channel),
        };
        let linker = Overlap {
            min_overlap: self.min_overlap as f64,
        };
        linking::run(ctx, self.object_class, true, &options, |_| Ok(linker))
    }

    fn name(&self) -> &'static str {
        "Track Overlap"
    }

    fn cite(&self) -> Vec<&'static CitationMetadata> {
        vec![&JAQAMAN_2008, &JONKER_1987]
    }
}

/// Costs by overlap: `1 - IoU`.
#[derive(Clone, Copy)]
struct Overlap {
    min_overlap: f64,
}

impl Linker for Overlap {
    type State = ();

    fn start(&self, _: &StoredObject) {}
    fn extend(&self, _: &mut (), _: &StoredObject) {}

    fn search(&self, _: &(), last: &StoredObject, _: i32, _: bool) -> ((f64, f64), f64) {
        (last.centroid_px, self.extent(last))
    }

    fn cost(
        &self,
        _: &(),
        last: &StoredObject,
        _: i32,
        object: &StoredObject,
        _: bool,
    ) -> Option<f64> {
        let intersection = intersection(last, object) as f64;
        let union = area(last) + area(object) - intersection;
        let iou = if union > 0.0 {
            intersection / union
        } else {
            0.0
        };
        (iou >= self.min_overlap).then_some(1.0 - iou)
    }

    fn max_cost(&self, _: bool) -> f64 {
        1.0 - self.min_overlap
    }

    fn pair_cost(&self, a: &StoredObject, b: &StoredObject) -> Option<f64> {
        let smaller = area(a).min(area(b));
        let covered = if smaller > 0.0 {
            intersection(a, b) as f64 / smaller
        } else {
            0.0
        };
        (covered >= self.min_overlap).then_some(1.0 - covered)
    }

    fn pair_radius(&self, a: &StoredObject) -> f64 {
        self.extent(a)
    }

    /// From the centroid to the farthest corner of the box: every pixel of
    /// the object is that close.
    fn extent(&self, object: &StoredObject) -> f64 {
        let [x0, y0, x1, y1] = object.bbox_px;
        let (cx, cy) = object.centroid_px;
        let dx = (cx - x0 as f64).abs().max((x1 as f64 + 1.0 - cx).abs());
        let dy = (cy - y0 as f64).abs().max((y1 as f64 + 1.0 - cy).abs());
        dx.hypot(dy)
    }
}

/// The object's pixels: its mask's, else its box's.
fn area(object: &StoredObject) -> f64 {
    match &object.mask {
        Some(mask) => mask.count_ones() as f64,
        None => {
            let [x0, y0, x1, y1] = object.bbox_px;
            ((x1 - x0 + 1) as f64) * ((y1 - y0 + 1) as f64)
        }
    }
}

/// The pixels `a` and `b` share (boxes inclusive, masks row by row).
fn intersection(a: &StoredObject, b: &StoredObject) -> u64 {
    let [ax0, ay0, ax1, ay1] = a.bbox_px;
    let [bx0, by0, bx1, by1] = b.bbox_px;
    let (x0, y0, x1, y1) = (ax0.max(bx0), ay0.max(by0), ax1.min(bx1), ay1.min(by1));
    if x0 > x1 || y0 > y1 {
        return 0;
    }
    let set = |o: &StoredObject, x: u32, y: u32| match &o.mask {
        Some(mask) => {
            let [ox0, oy0, ox1, _] = o.bbox_px;
            let width = (ox1 - ox0 + 1) as usize;
            mask[(y - oy0) as usize * width + (x - ox0) as usize]
        }
        None => true,
    };
    let mut shared = 0;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if set(a, x, y) && set(b, x, y) {
                shared += 1;
            }
        }
    }
    shared
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::libs::linking::{stacks, track};
    use bitvec::prelude::*;
    use evanalyzer_cfg::core_types::ObjectId;

    /// A filled box, its mask stored.
    fn cell(id: u128, t: i32, bbox: [u32; 4]) -> StoredObject {
        let [x0, y0, x1, y1] = bbox;
        let len = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        StoredObject {
            id: ObjectId(id),
            image_rel_path: "a.tif".into(),
            t_stack: t,
            z_stack: 0,
            centroid_px: ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0),
            pixel_size_nm: None,
            track_id: None,
            bbox_px: bbox,
            area_px: len as u64,
            object_classes: vec![ObjectClass::Global(1)],
            intensity_mean: Vec::new(),
            mask: Some(BitVec::repeat(true, len)),
        }
    }

    fn tracks(objects: &[StoredObject], splitting: bool) -> Vec<(u64, Vec<u64>)> {
        let options = GapOptions {
            max_gap_frames: 1,
            merging: false,
            splitting,
            amount: MergeSplitAmount::Area.of(ImageChannelIdx(0)),
        };
        let linker = Overlap { min_overlap: 0.3 };
        let mut next_id = 1;
        let mut linked = Vec::new();
        for frames in stacks(objects).values() {
            linked.extend(track(&linker, objects, frames, &options, &mut next_id));
        }
        linked.sort_by_key(|l| l.object);
        linked
            .into_iter()
            .map(|l| (l.track_id, l.parent_track_ids))
            .collect()
    }

    #[test]
    fn the_masks_count_not_the_boxes() {
        // Two L-shaped objects whose boxes overlap but whose pixels don't.
        let mut a = cell(1, 0, [0, 0, 9, 9]);
        let mut b = cell(2, 1, [0, 0, 9, 9]);
        let (ma, mb) = (a.mask.as_mut().unwrap(), b.mask.as_mut().unwrap());
        for i in 0..100 {
            ma.set(i, i < 50);
            mb.set(i, i >= 50);
        }
        assert_eq!(intersection(&a, &b), 0);
        assert_eq!(area(&a), 50.0);
        assert_eq!(
            Overlap { min_overlap: 0.3 }.cost(&(), &a, 1, &b, false),
            None
        );
    }

    #[test]
    fn a_slowly_moving_cell_is_followed_and_a_new_one_starts_a_track() {
        let objects = [
            cell(1, 0, [0, 0, 9, 9]),
            cell(2, 1, [2, 0, 11, 9]), // IoU 80 / 120
            cell(3, 1, [50, 50, 59, 59]),
            cell(4, 2, [4, 0, 13, 9]),
        ];
        let ids: Vec<u64> = tracks(&objects, false).iter().map(|t| t.0).collect();
        assert_eq!(ids, [1, 1, 2, 1]);
    }

    #[test]
    fn a_dividing_cell_gets_two_daughters() {
        let objects = [
            cell(1, 0, [0, 0, 9, 9]),
            cell(2, 1, [0, 0, 9, 9]),
            cell(3, 2, [0, 0, 9, 4]),
            cell(4, 2, [0, 5, 9, 9]),
        ];
        let got = tracks(&objects, true);
        assert_eq!(got.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 1, 2, 3]);
        assert_eq!(got[2].1, [1]);
        assert_eq!(got[3].1, [1]);
    }

    fn command() -> TrackOverlap {
        TrackOverlap {
            object_class: ObjectClass::Global(1),
            min_overlap: 0.3,
            max_gap_frames: 1,
            merging: false,
            splitting: false,
            merge_split_amount: MergeSplitAmount::Area,
            channel: ImageChannelIdx(0),
        }
    }

    #[test]
    fn a_minimum_overlap_outside_0_to_1_is_refused() {
        let exporter = crate::MemoryExporter::default();
        for min_overlap in [0.0, -0.2, 1.01, f32::NAN] {
            use crate::PipelineResultExporter;
            let mut ctx = DatasetContext {
                store: exporter.dataset_store().unwrap(),
                progress: None,
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            };
            let mut tracker = command();
            tracker.min_overlap = min_overlap;
            let err = tracker.execute(&mut ctx).unwrap_err();
            assert!(
                matches!(err, InternalErrors::InvalidArgument(_)),
                "{min_overlap}: {err}"
            );
            assert!(err.to_string().contains("minimum overlap"), "{err}");
        }
    }

    #[test]
    fn the_command_cites_jaqaman_and_jonker() {
        let tracker = command();
        assert_eq!(tracker.name(), "Track Overlap");
        let keys: Vec<_> = tracker.cite().iter().map(|c| c.cite_key).collect();
        assert_eq!(keys, [JAQAMAN_2008.cite_key, JONKER_1987.cite_key]);
    }

    /// Without a mask the box counts; empty masks overlap nothing (no
    /// division by 0).
    #[test]
    fn boxes_count_without_a_mask_and_empty_masks_never_link() {
        let mut a = cell(1, 0, [0, 0, 3, 1]);
        let mut b = cell(2, 1, [2, 0, 5, 1]);
        a.mask = None;
        b.mask = None;
        assert_eq!(area(&a), 8.0);
        assert_eq!(intersection(&a, &b), 4);
        let linker = Overlap { min_overlap: 0.3 };
        // IoU 4 / 12.
        let cost = linker.cost(&(), &a, 1, &b, false).unwrap();
        assert!((cost - (1.0 - 4.0 / 12.0)).abs() < 1e-12, "{cost}");
        // The smaller one is half inside the other.
        assert_eq!(linker.pair_cost(&a, &b), Some(0.5));
        assert!((linker.max_cost(false) - 0.7).abs() < 1e-12);
        // Boxes apart: nothing shared.
        let far = cell(3, 1, [10, 10, 11, 11]);
        assert_eq!(intersection(&a, &far), 0);

        let mut empty_a = cell(4, 0, [0, 0, 1, 1]);
        let mut empty_b = cell(5, 1, [0, 0, 1, 1]);
        empty_a.mask.as_mut().unwrap().fill(false);
        empty_b.mask.as_mut().unwrap().fill(false);
        assert_eq!(linker.cost(&(), &empty_a, 1, &empty_b, false), None);
        assert_eq!(linker.pair_cost(&empty_a, &empty_b), None);
    }

    /// The search reaches from the centroid to the box's farthest corner.
    #[test]
    fn the_search_radius_is_the_farthest_corner_of_the_box() {
        let linker = Overlap { min_overlap: 0.3 };
        let object = cell(1, 0, [0, 0, 3, 1]); // centroid (1.5, 0.5)
        let ((cx, cy), radius) = linker.search(&(), &object, 0, false);
        assert_eq!((cx, cy), (1.5, 0.5));
        let expected = 2.5f64.hypot(1.5);
        assert!((radius - expected).abs() < 1e-12, "{radius}");
        assert_eq!(linker.pair_radius(&object), radius);
    }

    fn stored_cell(id: u128, t: i32, bbox: [u32; 4]) -> crate::object::Object {
        use crate::object::{Object, ObjectInit};
        use evanalyzer_cfg::core_types::ImagePlane;
        let [x0, y0, x1, y1] = bbox;
        let len = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        Object::new(ObjectInit {
            id: ObjectId(id),
            object_class: crate::object::ObjectClasses::from([ObjectClass::Global(1)]),
            area: len,
            bbox,
            mask_data: bitvec![u64, Lsb0; 1; len],
            plane: ImagePlane { z: 0, c: 0, t },
            ..Default::default()
        })
    }

    /// The whole command on a results database: a slowly moving cell is
    /// one track, a cell far away another.
    #[test]
    fn the_command_tracks_the_stored_objects_by_overlap() {
        use crate::pipeline::pipeline_cache::GlobalPipelineCache;
        use crate::storage::stored_object::ObjectFilter;
        use crate::{DuckDbExporter, PipelineResultExporter};
        let dir = tempfile::tempdir().unwrap();
        let exporter = DuckDbExporter::new(
            dir.path().join("results.evadb"),
            Default::default(),
            &Default::default(),
        )
        .unwrap();
        let mut cache = GlobalPipelineCache {
            image_rel_path: "a.tif".into(),
            ..Default::default()
        };
        cache.image_meta.nr_of_bits = 8;
        for object in [
            stored_cell(1, 0, [0, 0, 9, 9]),
            stored_cell(2, 1, [1, 0, 10, 9]),
            stored_cell(3, 2, [2, 0, 11, 9]),
            stored_cell(4, 0, [40, 40, 49, 49]),
        ] {
            cache.object_cache.insert(object.id.clone(), object);
        }
        exporter.export(&cache).unwrap();
        let store = exporter.dataset_store().unwrap();
        let mut ctx = DatasetContext {
            store,
            progress: None,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        command().execute(&mut ctx).unwrap();
        let mut tracks: Vec<_> = store
            .get_objects(&ObjectFilter::default())
            .unwrap()
            .into_iter()
            .map(|o| (o.id.0, o.track_id))
            .collect();
        tracks.sort();
        let moving = tracks[0].1;
        assert!(moving.is_some(), "{tracks:?}");
        assert_eq!(tracks[1].1, moving, "{tracks:?}");
        assert_eq!(tracks[2].1, moving, "{tracks:?}");
        assert!(tracks[3].1.is_some() && tracks[3].1 != moving, "{tracks:?}");
    }
}
