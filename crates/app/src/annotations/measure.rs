//! # annotation_measure
//!
//! Measuring manual annotations on their image - drawn, copied or imported
//! ones alike: every channel under each mask, at full resolution, through
//! the backend's [`ImageSource`] (this computer's files or the server's).
//! What to read and the pixel math are core's ([`measure_on_planes`], the
//! same as for training an object classifier); here only reading them.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-10-19
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::images::{ImageChannel, ImageSource, TileRequest};
use evanalyzer_cfg::core_types::{InternalErrors, ZProjection};
use evanalyzer_cfg::settings::object_settings::ObjectMetricSettings;
use evanalyzer_core::Image;
use evanalyzer_core::{ImageContainer, ManagedImage, measure_on_planes};
use std::sync::Arc;

/// Measures `objects` (annotations of `series`) on `source`, each on its own
/// image - its plane, or the z-projection it was drawn on, of its frame:
/// replaces their intensities. Reads only the regions
/// with annotations, one at a time.
pub fn measure_on_source(
    source: &dyn ImageSource,
    series: i32,
    objects: &mut [ObjectMetricSettings],
) -> Result<(), InternalErrors> {
    if objects.is_empty() {
        return Ok(());
    }
    let full = source
        .meta()
        .series
        .get(&series)
        .and_then(|s| s.resolutions.get(&0))
        .ok_or_else(|| InternalErrors::Generic(format!("The image has no series {series}")))?;
    let sums = measure_on_planes(
        objects,
        full.width as usize,
        full.height as usize,
        |z_projection, z, t, tile| {
            source
                .read_tile(&TileRequest {
                    series,
                    resolution_idx: 0,
                    z_projection,
                    // A projection over every plane, as the pipeline reads it.
                    z_range: (z_projection == ZProjection::None).then_some(z..=z),
                    t_stack: t,
                    tile,
                })
                .map(as_analyses_read)
        },
    )?;
    for (object, sum) in objects.iter_mut().zip(sums) {
        object.intensities = sum.finish_settings();
    }
    Ok(())
}

/// A colour image as analyses read it. The viewer's source reads it split
/// (red, green and blue as channels 0-2, each flagged `is_rgb`), analyses
/// as one colour channel 0. Measured, that channel is the image's gray
/// value (R + G + B) / 3, as in a pipeline, the AI training and the object
/// card; so an annotation's channel 0 means the same as a detected
/// object's, not its red. Anything else is returned as it is.
fn as_analyses_read(channels: Vec<ImageChannel>) -> Vec<ImageChannel> {
    let [r, g, b] = channels.as_slice() else {
        return channels;
    };
    if !(r.is_rgb && g.is_rgb && b.is_rgb) || (r.c_stack, g.c_stack, b.c_stack) != (0, 1, 2) {
        return channels;
    }
    let (
        ImageContainer::F32Gray(red),
        ImageContainer::F32Gray(green),
        ImageContainer::F32Gray(blue),
    ) = (r.image.as_ref(), g.image.as_ref(), b.image.as_ref())
    else {
        return channels;
    };
    if red.size() != green.size() || red.size() != blue.size() {
        return channels;
    }
    let mut rgb = Vec::with_capacity(red.as_slice().len() * 3);
    for ((&r, &g), &b) in red
        .as_slice()
        .iter()
        .zip(green.as_slice())
        .zip(blue.as_slice())
    {
        rgb.extend_from_slice(&[r, g, b]);
    }
    let Ok(data) = Image::<f32, 3>::new(red.size(), rgb) else {
        return channels;
    };
    vec![ImageChannel {
        image: Arc::new(ImageContainer::F32Rgb(ManagedImage {
            data,
            tile_offset: red.tile_offset,
            plane: red.plane,
            dimensionality: red.dimensionality,
        })),
        color: r.color,
        is_visible: r.is_visible,
        c_stack: 0,
        name: r.name.clone(),
        is_rgb: true,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::local::open_image_source;
    use bitvec::prelude::*;
    use evanalyzer_cfg::core_types::ImagePlane;
    use evanalyzer_cfg::core_types::ImageTile;
    use evanalyzer_core::ChannelTile;
    use evanalyzer_core::ImageSize;

    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/slice_Z0_C0_T0.tif"
        ))
    }

    #[test]
    fn an_annotation_is_measured_on_its_own_pixels_of_the_image() {
        let source = open_image_source(&fixture()).unwrap();
        let full = source.meta().series[&0].resolutions[&0].clone();
        let (w, h) = (full.width as usize, full.height as usize);
        // The whole image at once, for the expected values.
        let whole = source
            .read_tile(&TileRequest {
                series: 0,
                resolution_idx: 0,
                z_projection: ZProjection::None,
                z_range: Some(0..=0),
                t_stack: 0,
                tile: ImageTile {
                    offset_x: 0,
                    offset_y: 0,
                    width: w,
                    height: h,
                },
            })
            .unwrap();

        // A plus-shaped 3x3 mask somewhere inside, and a 1-pixel object.
        let plus = bitvec![u64, Lsb0; 0, 1, 0, 1, 1, 1, 0, 1, 0];
        let (x, y) = ((w / 3) as u32, (h / 2) as u32);
        let shapes = [
            (plus, [x, y, x + 2, y + 2]),
            (bitvec![u64, Lsb0; 1], [5, 7, 5, 7]),
        ];
        let mut annotations: Vec<ObjectMetricSettings> = shapes
            .iter()
            .map(|(mask, bbox)| {
                evanalyzer_core::Object::from_mask_geometry(
                    &ImageSize {
                        width: w,
                        height: h,
                    },
                    mask.clone(),
                    *bbox,
                    ImagePlane { z: 0, c: 0, t: 0 },
                    evanalyzer_core::ObjectClasses::new(),
                )
                .to_object_settings()
            })
            .collect();
        measure_on_source(&source, 0, &mut annotations).unwrap();

        for ((mask, bbox), measured) in shapes.iter().zip(&annotations) {
            assert!(!measured.intensities.is_empty());
            let width = (bbox[2] - bbox[0] + 1) as usize;
            for channel in &whole {
                let expected_tile = ChannelTile::from_container(
                    channel.c_stack,
                    ImageTile {
                        offset_x: 0,
                        offset_y: 0,
                        width: w,
                        height: h,
                    },
                    &channel.image,
                )
                .unwrap();
                let values: Vec<f64> = mask
                    .iter()
                    .by_vals()
                    .enumerate()
                    .filter(|(_, set)| *set)
                    .map(|(i, _)| {
                        let px = bbox[0] as usize + i % width;
                        let py = bbox[1] as usize + i / width;
                        evanalyzer_core::sample_channel_pixel(
                            expected_tile.is_rgb,
                            expected_tile.samples,
                            py * w + px,
                        ) as f64
                    })
                    .collect();
                let got = &measured.intensities[&channel.c_stack];
                let sum: f64 = values.iter().sum();
                assert!((got.sum_intensity - sum).abs() < 1e-6);
                assert_eq!(
                    got.min_intensity,
                    values.iter().cloned().fold(f64::MAX, f64::min)
                );
                assert_eq!(
                    got.max_intensity,
                    values.iter().cloned().fold(f64::MIN, f64::max)
                );
                assert!((got.avg_intensity - sum / values.len() as f64).abs() < 1e-9);
            }
        }
        assert!(
            measure_on_source(&source, 7, &mut annotations).is_err(),
            "no series 7"
        );
    }

    /// The fixture image, with every tile request it gets recorded - and
    /// failed instead of read if `fail`.
    struct Recording {
        inner: evanalyzer_core::ImageReader,
        requests: std::sync::Mutex<Vec<TileRequest>>,
        fail: bool,
    }

    impl Recording {
        fn new(fail: bool) -> Self {
            Self {
                inner: open_image_source(&fixture()).unwrap(),
                requests: Default::default(),
                fail,
            }
        }

        fn requests(&self) -> Vec<TileRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl ImageSource for Recording {
        fn meta(&self) -> &crate::images::ImageMeta {
            self.inner.meta()
        }
        fn read_tile(
            &self,
            req: &TileRequest,
        ) -> Result<Vec<crate::images::ImageChannel>, InternalErrors> {
            self.requests.lock().unwrap().push(req.clone());
            if self.fail {
                return Err(InternalErrors::Io("tile unreadable".into()));
            }
            self.inner.read_tile(req)
        }
    }

    /// A 2x2 annotation at (10, 10) on plane 0 of frame 0.
    fn square(source: &dyn ImageSource) -> ObjectMetricSettings {
        let full = &source.meta().series[&0].resolutions[&0];
        evanalyzer_core::Object::from_mask_geometry(
            &ImageSize {
                width: full.width as usize,
                height: full.height as usize,
            },
            bitvec![u64, Lsb0; 1, 1, 1, 1],
            [10, 10, 11, 11],
            ImagePlane { z: 0, c: 0, t: 0 },
            evanalyzer_core::ObjectClasses::new(),
        )
        .to_object_settings()
    }

    /// An object's intensities, comparable.
    fn json(object: &ObjectMetricSettings) -> serde_json::Value {
        serde_json::to_value(&object.intensities).unwrap()
    }

    #[test]
    fn nothing_to_measure_reads_nothing_even_for_a_missing_series() {
        let source = Recording::new(false);

        measure_on_source(&source, 7, &mut []).unwrap();

        assert!(source.requests().is_empty());
    }

    #[test]
    fn a_plane_annotation_reads_only_its_own_plane_at_full_resolution() {
        let source = Recording::new(false);
        let mut objects = vec![square(&source)];

        measure_on_source(&source, 0, &mut objects).unwrap();

        let requests = source.requests();
        assert!(!requests.is_empty());
        for req in &requests {
            assert_eq!(
                (req.series, req.resolution_idx, req.t_stack),
                (0, 0, 0),
                "{req:?}"
            );
            assert_eq!(req.z_projection, ZProjection::None);
            assert_eq!(req.z_range, Some(0..=0));
            // Only the region around the annotation, not the whole image.
            let tile = &req.tile;
            assert!(tile.offset_x <= 10 && tile.offset_x + tile.width > 11);
            assert!(tile.offset_y <= 10 && tile.offset_y + tile.height > 11);
        }
        assert!(!objects[0].intensities.is_empty());
    }

    #[test]
    fn an_annotation_drawn_on_a_projection_reads_the_projection_over_every_plane() {
        let source = Recording::new(false);
        let mut object = square(&source);
        object.z_projection = ZProjection::MaxIntensity;
        let mut objects = vec![object];

        measure_on_source(&source, 0, &mut objects).unwrap();

        let requests = source.requests();
        assert!(!requests.is_empty());
        for req in &requests {
            assert_eq!(req.z_projection, ZProjection::MaxIntensity);
            assert_eq!(req.z_range, None, "no plane range for a projection");
        }
        // One plane only: its maximum projection is the plane itself.
        let mut on_plane = vec![square(&source)];
        measure_on_source(&source, 0, &mut on_plane).unwrap();
        assert_eq!(json(&objects[0]), json(&on_plane[0]));
    }

    #[test]
    fn an_unreadable_tile_is_an_error_and_keeps_the_old_intensities() {
        let source = Recording::new(true);
        let mut objects = vec![square(&source)];
        let before = json(&objects[0]);

        let result = measure_on_source(&source, 0, &mut objects);

        assert!(
            matches!(&result, Err(InternalErrors::Io(text)) if text == "tile unreadable"),
            "{result:?}"
        );
        assert_eq!(json(&objects[0]), before);
    }

    #[test]
    fn a_missing_series_is_named_in_the_error() {
        let source = Recording::new(false);
        let mut objects = vec![square(&source)];

        let result = measure_on_source(&source, 3, &mut objects);

        assert!(
            matches!(&result, Err(InternalErrors::Generic(text)) if text == "The image has no series 3"),
            "{result:?}"
        );
        assert!(source.requests().is_empty());
    }

    /// What measuring a drawn annotation costs on a large image: time per
    /// annotation (opened image reused, as the app does) for a small, a
    /// medium and a large shape, and the RAM it takes. Run with:
    ///   EVANALYZER_BENCH_SLIDE=/path/slide.tif cargo test --release -p evanalyzer_app \\
    ///     --lib bench_measure_drawn -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_measure_drawn() {
        use std::time::Instant;
        let path = PathBuf::from(std::env::var("EVANALYZER_BENCH_SLIDE").unwrap());
        let source = open_image_source(&path).unwrap();
        let full = source.meta().series[&0].resolutions[&0].clone();
        let (w, h) = (full.width as usize, full.height as usize);
        let rss = || {
            std::fs::read_to_string("/proc/self/status")
                .unwrap()
                .lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
                .unwrap_or(0)
                / 1024
        };
        println!("image {w} x {h}, RSS at start {} MB", rss());
        for side in [40u32, 400, 2000] {
            let mut times = Vec::new();
            for i in 0..5u32 {
                // A filled circle at a new place each time (no cache help).
                let (x0, y0) = (1000 + i * 7000, 1000 + i * 5000);
                let r = side as f64 / 2.0;
                let mask: BitVec<u64, Lsb0> = (0..side * side)
                    .map(|k| {
                        let (x, y) = ((k % side) as f64 + 0.5 - r, (k / side) as f64 + 0.5 - r);
                        x * x + y * y <= r * r
                    })
                    .collect();
                let mut objects = vec![
                    evanalyzer_core::Object::from_mask_geometry(
                        &ImageSize {
                            width: w,
                            height: h,
                        },
                        mask,
                        [x0, y0, x0 + side - 1, y0 + side - 1],
                        ImagePlane { z: 0, c: 0, t: 0 },
                        evanalyzer_core::ObjectClasses::new(),
                    )
                    .to_object_settings(),
                ];
                let start = Instant::now();
                measure_on_source(&source, 0, &mut objects).unwrap();
                times.push(start.elapsed().as_secs_f64() * 1000.0);
                if i == 4 {
                    // The read alone, for comparison.
                    let start = Instant::now();
                    let region = ImageTile {
                        offset_x: x0 as usize,
                        offset_y: y0 as usize,
                        width: side as usize,
                        height: side as usize,
                    };
                    let _ = source
                        .read_tile(&TileRequest {
                            series: 0,
                            resolution_idx: 0,
                            z_projection: ZProjection::None,
                            z_range: Some(0..=0),
                            t_stack: 0,
                            tile: region,
                        })
                        .unwrap();
                    println!(
                        "      read alone: {:.1} ms",
                        start.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{side:>5} px shape: median {:.1} ms (min {:.1}, max {:.1}), RSS {} MB",
                times[2],
                times[0],
                times[4],
                rss()
            );
        }
    }

    /// A colour annotation is measured as analyses measure it: one channel
    /// 0, the gray value - the same values as on the image read packed (as
    /// the pipeline and the AI training read it), not red/green/blue.
    #[test]
    fn a_colour_annotation_is_measured_as_its_gray_value_like_in_analyses() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("rgb.tif");
        image::RgbImage::from_fn(32, 24, |x, y| {
            image::Rgb([(x * 8) as u8, (y * 10) as u8, ((x + y) * 3) as u8])
        })
        .save(&path)
        .unwrap();
        let split = open_image_source(&path).unwrap();
        assert!(
            split.meta().series[&0].resolutions[&0].is_rgb,
            "the test image is a colour image"
        );
        let packed =
            evanalyzer_core::ImageReader::new(&path, evanalyzer_core::ReadMode::Default).unwrap();

        let mut on_split = vec![square(&split)];
        let mut on_packed = on_split.clone();
        measure_on_source(&split, 0, &mut on_split).unwrap();
        measure_on_source(&packed, 0, &mut on_packed).unwrap();

        assert_eq!(
            on_split[0].intensities.keys().copied().collect::<Vec<_>>(),
            vec![0],
            "one channel, as analyses measure a colour image"
        );
        assert_eq!(json(&on_split[0]), json(&on_packed[0]));
    }
}
