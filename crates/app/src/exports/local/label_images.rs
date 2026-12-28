//! # label_images
//!
//! "Label images" (instance maps): a TIFF per image, plane and class in
//! the image's full size - 0 the background, an object's pixels its label
//! 1, 2, … from the top - and one table saying which label is which object.
//! Made from the objects' stored masks alone; the images aren't read.
//!
//! Where objects overlap the smaller one is on top. The rows of an image
//! are done in bands: only the objects of the band are in RAM.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::Output;
use super::drawn_images::{DrawnPlanes, image_planes};
use super::label_tiff::{self, Pieces};
use super::reused::Scratch;
use super::table::scope_images;
use crate::exports::naming;
use crate::exports::types::EntryReport;
use crate::results::{DrawnObject, LabelObject, LabelScope, ResultsSource};
use bitvec::prelude::{BitVec, Lsb0};
use evanalyzer_cfg::core_types::InternalErrors;
use evanalyzer_cfg::settings::export_settings::{
    ExportEntry, ExportSettings, LabelFiles, LabelImagesExport,
};
use evanalyzer_core::for_each_mask_run;
use std::collections::{BTreeMap, HashSet};
use std::io::{BufWriter, Write};
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Rows of an image worked on at once - a multiple of the pieces' rows.
const BAND_ROWS: u32 = 2048;
/// The longer side of the colour picture at most.
const PICTURE_SIDE: u32 = 4096;

/// Writes the label images of `labels` and their table.
pub(super) fn write(
    results: &dyn ResultsSource,
    export: &ExportSettings,
    labels: &LabelImagesExport,
    output: &Output,
    report: &mut EntryReport,
    cancel: &AtomicBool,
) -> Result<(), InternalErrors> {
    let (with_objects, masks) = results.label_classes()?;
    if !masks {
        return Err(InternalErrors::InvalidArgument(
            "these results don't hold the objects' masks - switch storing them on in the \
             Project settings and run the analysis again"
                .into(),
        ));
    }
    let class_names: BTreeMap<u32, String> = results
        .get_object_classes()?
        .into_iter()
        .map(|class| (class.id, class.name))
        .collect();
    let name_of = |id: u32| {
        let name = class_names.get(&id).cloned();
        name.unwrap_or_else(|| format!("class_{id}"))
    };
    let classes = labels.classes.clone().unwrap_or(with_objects);
    // The classes of each file, and what its name says of them.
    let files: Vec<(Vec<u32>, String)> = match labels.files {
        LabelFiles::Together => vec![(classes, String::new())],
        LabelFiles::PerClass => {
            let named: Vec<(u32, String)> = classes.iter().map(|id| (*id, name_of(*id))).collect();
            naming::unique_parts(&named)
                .into_iter()
                .map(|(id, part)| (vec![id], format!("_{part}")))
                .collect()
        }
    };

    let images = scope_images(results, labels.images, None)?;
    let parts = naming::unique_image_parts(&images);
    let all = results.get_planes()?;
    let planes = DrawnPlanes {
        z_stacks: super::plane_range(labels.planes.z),
        t_stacks: super::plane_range(labels.planes.t),
        by_z: all.iter().any(|p| p.z_stack != all[0].z_stack),
        by_t: all.iter().any(|p| p.t_stack != all[0].t_stack),
    };
    let name = naming::with_prefix(
        export,
        &naming::entry_names(&ExportEntry::LabelImages(labels.clone()))[0],
    );

    let scratch = Scratch::new(output)?;
    let table_path = scratch.dir.join("labels.csv");
    let failed = |e: std::io::Error| InternalErrors::Io(format!("Could not write {name}.csv: {e}"));
    let mut table = BufWriter::new(std::fs::File::create(&table_path).map_err(failed)?);
    writeln!(
        table,
        "image,class,object_id,{}{}label,file",
        if planes.by_t { "t," } else { "" },
        if planes.by_z { "z," } else { "" },
    )
    .map_err(failed)?;

    let mut counts = Counts::default();
    let mut unsized_images = 0;
    // `img` + class `A_B` and `img_A` + class `B`: the second gets `_2`.
    let mut used: HashSet<String> = HashSet::new();
    for image in &images {
        let Some((width, height)) = results
            .image_size(image)?
            .filter(|(width, height)| *width > 0 && *height > 0)
        else {
            unsized_images += 1;
            continue;
        };
        for (z, t) in image_planes(results, image, &planes)? {
            for (classes, class_part) in &files {
                let stem = format!(
                    "{name}_{}{class_part}{}",
                    parts[image],
                    naming::plane_suffix((z, t), planes.by_z, planes.by_t)
                );
                let stem = naming::free_name(&stem, |stem| used.contains(stem));
                used.insert(stem.clone());
                let file = output.file(&format!("{stem}.tif"));
                let scope = LabelScope {
                    rel_path: image,
                    plane: (z, t),
                    classes,
                };
                let count = results.count_label_objects(scope)?;
                if count > u32::MAX as u64 {
                    return Err(InternalErrors::InvalidArgument(format!(
                        "{image}: too many objects for a label image ({count})"
                    )));
                }
                let pieces = Pieces::new(width, height);
                let file_name = file.to_string_lossy().into_owned();
                let mut row = |object: &LabelObject, label: u32| -> Result<(), InternalErrors> {
                    let class = object
                        .object
                        .classes
                        .iter()
                        .find(|id| classes.contains(&(**id as u32)))
                        .map_or_else(String::new, |id| name_of(*id as u32));
                    write!(table, "{},{},{},", cell(image), cell(&class), object.id)
                        .and_then(|_| match planes.by_t {
                            true => write!(table, "{t},"),
                            false => Ok(()),
                        })
                        .and_then(|_| match planes.by_z {
                            true => write!(table, "{z},"),
                            false => Ok(()),
                        })
                        .and_then(|_| writeln!(table, "{label},{}", cell(&file_name)))
                        .map_err(failed)
                };
                let mut painter = Painter {
                    results,
                    scope,
                    pieces,
                    cancel,
                    row: &mut row,
                    band: None,
                    held: Vec::new(),
                    runs: Vec::new(),
                    columns: vec![Vec::new(); pieces.columns() as usize],
                    next_label: 1,
                    seen: BitVec::repeat(false, count as usize + 1),
                    written: 0,
                    without_mask: 0,
                    picture: labels.color_picture.then(|| Picture::new(width, height)),
                };
                label_tiff::write(
                    &scratch.dir.join("labels.tif"),
                    pieces,
                    count > u16::MAX as u64,
                    &mut |piece, to| painter.fill(piece, to),
                )?;
                counts.without_mask += painter.without_mask;
                counts.covered += painter.written - painter.seen.count_ones() as u64;
                let picture = painter.picture.take();
                scratch.take(Path::new("labels.tif"), &output.path(&file))?;
                report.files.push(file);
                if let Some(picture) = picture {
                    let file = output.file(&format!("{stem}.png"));
                    let path = scratch.dir.join("labels.png");
                    picture.pixels.save(&path).map_err(|e| {
                        InternalErrors::Io(format!("Could not write {}: {e}", file.display()))
                    })?;
                    scratch.take(Path::new("labels.png"), &output.path(&file))?;
                    report.files.push(file);
                }
            }
        }
    }
    table.flush().map_err(failed)?;
    drop(table);
    let file = output.file(&format!("{name}.csv"));
    scratch.take(Path::new("labels.csv"), &output.path(&file))?;
    report.files.push(file);
    report.files.sort();

    if counts.covered > 0 {
        report.notes.push(format!(
            "{} objects have no pixel in their label image: smaller ones cover them, or they \
             lie outside the image",
            counts.covered
        ));
    }
    if counts.without_mask > 0 {
        report.notes.push(format!(
            "{} objects have no stored mask - left out",
            counts.without_mask
        ));
    }
    if unsized_images > 0 {
        report.notes.push(format!(
            "{unsized_images} images have no size in these results - left out"
        ));
    }
    Ok(())
}

#[derive(Default)]
struct Counts {
    covered: u64,
    without_mask: u64,
}

/// `text` as a CSV cell: quoted where it has to be.
fn cell(text: &str) -> std::borrow::Cow<'_, str> {
    match text.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")).into(),
        false => text.into(),
    }
}

/// An object with pixels in the band being worked on.
struct Held {
    label: u32,
    /// Its pixels on this plane.
    area: u64,
    object: DrawnObject,
    /// Its runs in [`Painter::runs`].
    runs: Range<usize>,
}

/// Pixels `x` of row `y` that are an object's.
struct Run {
    y: u32,
    x: Range<u32>,
}

/// Fills the pieces of one label image, band by band.
struct Painter<'a> {
    results: &'a dyn ResultsSource,
    scope: LabelScope<'a>,
    pieces: Pieces,
    cancel: &'a AtomicBool,
    /// Writes an object's row of the table.
    row: &'a mut dyn FnMut(&LabelObject, u32) -> Result<(), InternalErrors>,
    band: Option<u32>,
    held: Vec<Held>,
    runs: Vec<Run>,
    /// Per column of pieces the `held` in it, the ones on top last.
    columns: Vec<Vec<u32>>,
    next_label: u64,
    /// The labels with a pixel in the image.
    seen: BitVec<u64, Lsb0>,
    written: u64,
    without_mask: u64,
    picture: Option<Picture>,
}

impl Painter<'_> {
    fn fill(&mut self, (column, row): (u32, u32), to: &mut [u32]) -> Result<bool, InternalErrors> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(InternalErrors::Cancelled);
        }
        let Pieces {
            piece_width,
            piece_height,
            width,
            height,
            ..
        } = self.pieces;
        let (left, top) = (column * piece_width, row * piece_height);
        let (right, bottom) = (
            (left + piece_width).min(width),
            (top + piece_height).min(height),
        );
        let band = top / BAND_ROWS;
        if self.band != Some(band) {
            self.load(band)?;
        }
        let mut any = false;
        for &i in &self.columns[column as usize] {
            let held = &self.held[i as usize];
            let runs = &self.runs[held.runs.clone()];
            let first = runs.partition_point(|run| run.y < top);
            for run in runs[first..].iter().take_while(|run| run.y < bottom) {
                let (from, end) = (run.x.start.max(left), run.x.end.min(right));
                if from < end {
                    let start = ((run.y - top) * piece_width) as usize;
                    to[start + (from - left) as usize..start + (end - left) as usize]
                        .fill(held.label);
                    any = true;
                }
            }
        }
        if any {
            let mut last = 0;
            for &label in to.iter() {
                if label != last {
                    last = label;
                    self.seen.set(label as usize, true);
                }
            }
            // The background isn't an object.
            self.seen.set(0, false);
            if let Some(picture) = &mut self.picture {
                picture.paint(to, piece_width, (left, top), (right, bottom));
            }
        }
        Ok(any)
    }

    /// Goes on to `band`: the objects that end above it go, those that start
    /// in it come (each is read once).
    fn load(&mut self, band: u32) -> Result<(), InternalErrors> {
        self.band = Some(band);
        let from = band * BAND_ROWS;
        let to = from.saturating_add(BAND_ROWS).min(self.pieces.height);
        self.held.retain(|held| held.object.bbox[3] >= from);
        // The last band also takes objects below the image: they are counted.
        let until = match to == self.pieces.height {
            true => u32::MAX,
            false => to,
        };
        let (held, row) = (&mut self.held, &mut self.row);
        let (next_label, written, without_mask) = (
            &mut self.next_label,
            &mut self.written,
            &mut self.without_mask,
        );
        let z = self.scope.plane.0;
        self.results.for_each_label_object(
            self.scope,
            (from, until),
            &mut |mut object: LabelObject| {
                let label = object.label.unwrap_or(*next_label) as u32;
                *next_label += 1;
                let Some(area) = area_on(&object.object, z) else {
                    *without_mask += 1;
                    return Ok(());
                };
                // A volume's object with a gap on this plane.
                if area == 0 {
                    return Ok(());
                }
                row(&object, label)?;
                *written += 1;
                object.object.classes = Vec::new();
                held.push(Held {
                    label,
                    area,
                    object: object.object,
                    runs: 0..0,
                });
                Ok(())
            },
        )?;
        // The smaller ones on top, of the same size the one numbered first.
        self.held
            .sort_unstable_by_key(|held| std::cmp::Reverse((held.area, held.label)));

        self.runs.clear();
        self.columns.iter_mut().for_each(Vec::clear);
        for (i, held) in self.held.iter_mut().enumerate() {
            let start = self.runs.len();
            push_runs(&held.object, z, from..to, self.pieces.width, &mut self.runs);
            held.runs = start..self.runs.len();
            let [left, _, right, _] = held.object.bbox;
            let last = (right / self.pieces.piece_width).min(self.pieces.columns() - 1);
            for column in left / self.pieces.piece_width..=last {
                self.columns[column as usize].push(i as u32);
            }
        }
        Ok(())
    }
}

/// The pixels of the box of `object`, and where those of plane `z` start in
/// its mask.
fn box_on(object: &DrawnObject, z: u32) -> Option<(usize, usize)> {
    let [x0, y0, x1, y1] = object.bbox;
    let pixels = (x1.checked_sub(x0)? as usize + 1) * (y1.checked_sub(y0)? as usize + 1);
    let start = match object.volume {
        (Some(zmin), Some(_)) => z.checked_sub(zmin)? as usize * pixels,
        _ => 0,
    };
    Some((pixels, start))
}

/// How many pixels `object` has on plane `z` - `None` without a mask that
/// fits its box.
fn area_on(object: &DrawnObject, z: u32) -> Option<u64> {
    let bytes = object.mask.as_deref().filter(|bytes| !bytes.is_empty())?;
    let (pixels, start) = box_on(object, z)?;
    let depth = object.volume.1.unwrap_or(1) as usize;
    let mut area = 0;
    let end = for_each_mask_run(bytes, |run| {
        let (from, to) = (run.start.max(start), run.end.min(start + pixels));
        area += to.saturating_sub(from) as u64;
        true
    })?;
    (end <= pixels * depth).then_some(area)
}

/// Adds the runs of `object` on plane `z` in the image's `rows`, row by row,
/// cut at the image's `width`.
fn push_runs(object: &DrawnObject, z: u32, rows: Range<u32>, width: u32, to: &mut Vec<Run>) {
    let (Some(bytes), Some((pixels, start))) = (object.mask.as_deref(), box_on(object, z)) else {
        return;
    };
    let [x0, y0, x1, _] = object.bbox;
    let box_width = (x1 - x0) as usize + 1;
    // The part of the mask in these rows.
    let from = start + rows.start.saturating_sub(y0) as usize * box_width;
    let end = start + (rows.end.saturating_sub(y0) as usize * box_width).min(pixels);
    for_each_mask_run(bytes, |run| {
        let (mut at, stop) = (run.start.max(from), run.end.min(end));
        while at < stop {
            let (y, x) = ((at - start) / box_width, (at - start) % box_width);
            let length = (box_width - x).min(stop - at);
            let left = x0 + x as u32;
            let right = (left + length as u32).min(width);
            if left < right {
                to.push(Run {
                    y: y0 + y as u32,
                    x: left..right,
                });
            }
            at += length;
        }
        run.end < end
    });
}

/// The colour picture: every `step`-th pixel of the label image, each label
/// in its own colour.
struct Picture {
    pixels: image::RgbImage,
    step: u32,
}

impl Picture {
    fn new(width: u32, height: u32) -> Self {
        let step = width.max(height).div_ceil(PICTURE_SIDE).max(1);
        Self {
            pixels: image::RgbImage::new(width.div_ceil(step), height.div_ceil(step)),
            step,
        }
    }

    /// Takes over the piece from (left, top) to (right, bottom).
    fn paint(
        &mut self,
        labels: &[u32],
        piece_width: u32,
        (left, top): (u32, u32),
        (right, bottom): (u32, u32),
    ) {
        let step = self.step;
        for y in top.div_ceil(step)..bottom.div_ceil(step) {
            let start = ((y * step - top) * piece_width) as usize;
            for x in left.div_ceil(step)..right.div_ceil(step) {
                let label = labels[start + (x * step - left) as usize];
                if label > 0 {
                    self.pixels.put_pixel(x, y, color(label));
                }
            }
        }
    }
}

/// A bright colour for `label`; labels following each other (neighbours,
/// mostly) get hues far apart.
fn color(label: u32) -> image::Rgb<u8> {
    let hue = (label as f64 * 0.618_033_988_749_895).fract() * 6.0;
    let floor = [0.15, 0.4, 0.0][label as usize % 3];
    let channel = |offset: f64| {
        let distance = ((hue + offset) % 6.0 - 3.0).abs() - 1.0;
        let value = floor + (1.0 - floor) * distance.clamp(0.0, 1.0);
        (value * 255.0).round() as u8
    };
    image::Rgb([channel(0.0), channel(4.0), channel(2.0)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(bbox: [u32; 4], volume: (Option<u32>, Option<u32>), runs: &[u8]) -> DrawnObject {
        DrawnObject {
            bbox,
            classes: Vec::new(),
            mask: Some(runs.to_vec()),
            volume,
        }
    }

    fn runs(object: &DrawnObject, z: u32, rows: Range<u32>, width: u32) -> Vec<(u32, Range<u32>)> {
        let mut found = Vec::new();
        push_runs(object, z, rows, width, &mut found);
        found.into_iter().map(|run| (run.y, run.x)).collect()
    }

    /// A 4 x 3 box at (10, 5): a run over a row's end is cut there, the rows
    /// asked for and the image's width bound it.
    #[test]
    fn runs_are_cut_at_the_rows_and_the_image() {
        let object = object([10, 5, 13, 7], (None, None), &[2, 4, 1, 5]);
        assert_eq!(area_on(&object, 0), Some(9));
        assert_eq!(
            runs(&object, 0, 0..100, 100),
            [(5, 12..14), (6, 10..12), (6, 13..14), (7, 10..14)]
        );
        assert_eq!(runs(&object, 0, 6..7, 100), [(6, 10..12), (6, 13..14)]);
        assert_eq!(runs(&object, 0, 0..5, 100), []);
        assert_eq!(runs(&object, 0, 7..9, 12), [(7, 10..12)]);
    }

    /// Of a volume's object only the part on the plane; a mask larger than
    /// the box isn't one.
    #[test]
    fn a_volumes_object_is_cut_at_the_plane() {
        // 2 x 1 on planes 3 and 4: the right pixel, then both.
        let volume = object([0, 0, 1, 0], (Some(3), Some(2)), &[1, 3]);
        assert_eq!(
            (area_on(&volume, 3), area_on(&volume, 4)),
            (Some(1), Some(2))
        );
        assert_eq!(runs(&volume, 3, 0..1, 9), [(0, 1..2)]);
        assert_eq!(runs(&volume, 4, 0..1, 9), [(0, 0..2)]);
        assert_eq!(area_on(&volume, 2), None);
        let too_long = object([0, 0, 1, 0], (None, None), &[1, 3]);
        assert_eq!(area_on(&too_long, 0), None);
    }

    #[test]
    fn labels_have_colours_of_their_own() {
        let colors: HashSet<[u8; 3]> = (1..=200).map(|label| color(label).0).collect();
        assert!(colors.len() > 190, "{}", colors.len());
        assert!(!colors.contains(&[0, 0, 0]), "not the background's");
    }

    #[test]
    fn cells_are_quoted_where_needed() {
        assert_eq!(cell("a b"), "a b");
        assert_eq!(cell("a,\"b\""), "\"a,\"\"b\"\"\"");
    }
}
