//! # label_tiff
//!
//! Writes a label image as a TIFF, piece by piece - a whole slide is never
//! in RAM at once. One file per image, whatever its size: a small one in
//! strips (what every reader opens, ImageJ's own too), a large one in tiles
//! (viewers read only the part shown), as BigTIFF where it could pass 4 GB.
//! Deflate compressed; 16-bit, or 32-bit where the labels need it.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-28
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use evanalyzer_cfg::core_types::InternalErrors;
use std::io::{BufWriter, Write};
use std::path::Path;
use tiff::encoder::compression::{CompressionAlgorithm, Deflate, DeflateLevel};
use tiff::encoder::{TiffEncoder, TiffKind};
use tiff::tags::{
    CompressionMethod, PhotometricInterpretation, PlanarConfiguration, SampleFormat, Tag,
};

/// Up to this side an image is written in strips, above in tiles.
const STRIPS_UP_TO: u32 = 8192;
const STRIP_ROWS: u32 = 256;
const TILE_SIDE: u32 = 512;
/// The most uncompressed pixel bytes a classic TIFF is used for (its
/// offsets end at 4 GiB; the rest is for its tables).
const CLASSIC_UP_TO: u64 = 3_900_000_000;

/// How an image is cut into pieces: strips (as wide as the image) or tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pieces {
    pub width: u32,
    pub height: u32,
    pub piece_width: u32,
    pub piece_height: u32,
    tiled: bool,
}

impl Pieces {
    pub(super) fn new(width: u32, height: u32) -> Self {
        let tiled = width.max(height) > STRIPS_UP_TO;
        Self {
            width,
            height,
            piece_width: if tiled { TILE_SIDE } else { width },
            piece_height: if tiled { TILE_SIDE } else { STRIP_ROWS },
            tiled,
        }
    }

    pub(super) fn columns(&self) -> u32 {
        self.width.div_ceil(self.piece_width)
    }

    fn rows(&self) -> u32 {
        self.height.div_ceil(self.piece_height)
    }
}

/// Fills the piece (column, row) - all 0 when called, `piece_width` labels
/// a row; returns whether it set any.
pub(super) type FillPiece<'a> =
    dyn FnMut((u32, u32), &mut [u32]) -> Result<bool, InternalErrors> + 'a;

/// Writes the label image to `path`: its pieces from `fill`, left to right,
/// top to bottom. `wide`: 32-bit labels, else 16-bit.
pub(super) fn write(
    path: &Path,
    pieces: Pieces,
    wide: bool,
    fill: &mut FillPiece,
) -> Result<(), InternalErrors> {
    let failed = |e: &dyn std::fmt::Display| {
        InternalErrors::Io(format!("Could not write {}: {e}", path.display()))
    };
    let mut file = BufWriter::new(std::fs::File::create(path).map_err(|e| failed(&e))?);
    let bytes = pieces.width as u64 * pieces.height as u64 * if wide { 4 } else { 2 };
    if bytes > CLASSIC_UP_TO {
        let encoder = TiffEncoder::new_big(&mut file).map_err(|e| failed(&e))?;
        write_pieces(encoder, pieces, wide, true, fill, &failed)?;
    } else {
        let encoder = TiffEncoder::new(&mut file).map_err(|e| failed(&e))?;
        write_pieces(encoder, pieces, wide, false, fill, &failed)?;
    }
    file.flush().map_err(|e| failed(&e))
}

fn write_pieces<W: Write + std::io::Seek, K: TiffKind>(
    mut encoder: TiffEncoder<W, K>,
    pieces: Pieces,
    wide: bool,
    big: bool,
    fill: &mut FillPiece,
    failed: &dyn Fn(&dyn std::fmt::Display) -> InternalErrors,
) -> Result<(), InternalErrors> {
    let mut directory = encoder.image_directory().map_err(|e| failed(&e))?;
    let (piece_width, piece_height) = (pieces.piece_width as usize, pieces.piece_height as usize);
    let count = pieces.columns() as usize * pieces.rows() as usize;
    let mut offsets: Vec<u64> = Vec::with_capacity(count);
    let mut sizes: Vec<u32> = Vec::with_capacity(count);
    let mut labels = vec![0u32; piece_width * piece_height.min(pieces.height as usize).max(1)];
    if pieces.tiled {
        labels.resize(piece_width * piece_height, 0);
    }
    let mut raw: Vec<u8> = Vec::new();
    let mut packed: Vec<u8> = Vec::new();
    // Most of a slide is background: its piece is compressed once.
    let mut empty: Option<(usize, Vec<u8>)> = None;
    let mut dirty = false;
    for row in 0..pieces.rows() {
        // The last strip ends with the image, a tile is always whole.
        let rows = match pieces.tiled {
            true => piece_height,
            false => piece_height.min((pieces.height - row * pieces.piece_height) as usize),
        };
        for column in 0..pieces.columns() {
            if dirty {
                labels.fill(0);
            }
            dirty = fill((column, row), &mut labels)?;
            let used = &labels[..piece_width * rows];
            let bytes = match &empty {
                Some((of_rows, bytes)) if !dirty && *of_rows == rows => bytes,
                _ => {
                    raw.clear();
                    match wide {
                        true => raw.extend(used.iter().flat_map(|label| label.to_ne_bytes())),
                        false => {
                            raw.extend(used.iter().flat_map(|label| (*label as u16).to_ne_bytes()))
                        }
                    }
                    packed.clear();
                    Deflate::with_level(DeflateLevel::Fast)
                        .write_to(&mut packed, &raw)
                        .map_err(|e| failed(&e))?;
                    if !dirty {
                        empty = Some((rows, packed.clone()));
                    }
                    &packed
                }
            };
            offsets.push(directory.write_data(&bytes[..]).map_err(|e| failed(&e))?);
            sizes.push(bytes.len() as u32);
        }
    }

    let (offsets_tag, sizes_tag) = match pieces.tiled {
        true => (Tag::TileOffsets, Tag::TileByteCounts),
        false => (Tag::StripOffsets, Tag::StripByteCounts),
    };
    let mut tags = || -> tiff::TiffResult<()> {
        directory.write_tag(Tag::ImageWidth, pieces.width)?;
        directory.write_tag(Tag::ImageLength, pieces.height)?;
        directory.write_tag(Tag::BitsPerSample, if wide { 32u16 } else { 16 })?;
        directory.write_tag(Tag::SamplesPerPixel, 1u16)?;
        directory.write_tag(Tag::SampleFormat, &[SampleFormat::Uint][..])?;
        directory.write_tag(Tag::Compression, CompressionMethod::Deflate)?;
        directory.write_tag(
            Tag::PhotometricInterpretation,
            PhotometricInterpretation::BlackIsZero,
        )?;
        directory.write_tag(Tag::PlanarConfiguration, PlanarConfiguration::Chunky)?;
        if pieces.tiled {
            directory.write_tag(Tag::TileWidth, pieces.piece_width)?;
            directory.write_tag(Tag::TileLength, pieces.piece_height)?;
        } else {
            directory.write_tag(Tag::RowsPerStrip, pieces.piece_height)?;
        }
        if big {
            directory.write_tag(offsets_tag, &offsets[..])?;
        } else {
            let offsets: Vec<u32> = offsets.iter().map(|offset| *offset as u32).collect();
            directory.write_tag(offsets_tag, &offsets[..])?;
        }
        directory.write_tag(sizes_tag, &sizes[..])
    };
    tags().map_err(|e| failed(&e))?;
    directory.finish().map_err(|e| failed(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiff::decoder::{Decoder, DecodingResult, Limits};

    /// The label at (x, y) of the test images: background but for a
    /// diagonal band.
    fn label(x: u32, y: u32) -> u32 {
        if (x + y) % 700 < 40 {
            1 + (x + y) / 700
        } else {
            0
        }
    }

    fn round_trip(width: u32, height: u32, wide: bool, add: u32) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels.tif");
        let pieces = Pieces::new(width, height);
        write(&path, pieces, wide, &mut |(column, row), labels| {
            let mut any = false;
            for (i, to) in labels.iter_mut().enumerate() {
                assert_eq!(*to, 0, "a piece starts empty");
                let x = column * pieces.piece_width + i as u32 % pieces.piece_width;
                let y = row * pieces.piece_height + i as u32 / pieces.piece_width;
                if x < width && y < height && label(x, y) > 0 {
                    *to = label(x, y) + add;
                    any = true;
                }
            }
            Ok(any)
        })
        .unwrap();
        let mut decoder = Decoder::new(std::fs::File::open(&path).unwrap())
            .unwrap()
            .with_limits(Limits::unlimited());
        assert_eq!(decoder.dimensions().unwrap(), (width, height));
        let read: Vec<u32> = match decoder.read_image().unwrap() {
            DecodingResult::U16(labels) if !wide => labels.into_iter().map(u32::from).collect(),
            DecodingResult::U32(labels) if wide => labels,
            _ => panic!("another pixel type"),
        };
        assert_eq!(read.len(), width as usize * height as usize);
        for (i, read) in read.iter().enumerate() {
            let (x, y) = (i as u32 % width, i as u32 / width);
            let wanted = label(x, y);
            assert_eq!(
                *read,
                if wanted > 0 { wanted + add } else { 0 },
                "at {x}, {y}"
            );
        }
    }

    #[test]
    fn small_images_in_strips_and_large_ones_in_tiles_read_back() {
        assert!(!Pieces::new(8192, 8192).tiled);
        assert!(Pieces::new(8193, 10).tiled);
        round_trip(1, 1, false, 0);
        round_trip(300, 700, false, 0);
        round_trip(300, 256, true, 100_000);
        round_trip(9000, 1100, false, 0);
        round_trip(700, 8200, true, 100_000);
    }
}
