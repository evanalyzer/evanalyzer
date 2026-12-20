//! # Channel windows
//!
//! Reads a rectangle of a channel - or of an image the tile pass kept
//! ([`CacheAddress::Kept`]) - out of its tiles in the cache, for whole-image
//! commands that work window by window around objects (Grow Regions) and
//! never hold the whole image. Trace Filaments and Propagation still have
//! their own copies.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::pipeline::pipeline_cache::{
    CacheAddress, GlobalPipelineCache, KeptImage, channel_pixel_slice, sample_channel_pixel,
};
use evanalyzer_cfg::core_types::{ImageTile, InternalErrors};
use std::collections::HashMap;

/// `[x0, y0, x1, y1)` in image pixels.
pub(crate) type Rect = [usize; 4];

/// Which image a [`ChannelWindow`] reads.
#[derive(Clone, Copy)]
enum Source {
    Channel(i32),
    Kept(KeptImage),
}

impl Source {
    fn address(self, tile: ImageTile) -> CacheAddress {
        match self {
            Source::Channel(channel) => CacheAddress::Channel((channel, tile)),
            Source::Kept(id) => CacheAddress::Kept((id, tile)),
        }
    }
}

/// A channel's (or kept image's) tiles in the cache and the part of the
/// image they cover (the whole image in a run, the visible part in a
/// preview) - no pixels: a window reads its own, one tile at a time.
pub(crate) struct ChannelWindow {
    command: &'static str,
    source: Source,
    tiles: Vec<ImageTile>,
    /// The tiles by the grid cells they cover (cell: the largest tile's
    /// size), so a small window doesn't look at every tile of a slide.
    cells: HashMap<(usize, usize), Vec<u32>>,
    cell: (usize, usize),
    pub extent: Rect,
}

impl ChannelWindow {
    /// The tiles of `channel`; `command` names the command in the error
    /// when the image has no such channel.
    pub fn of(
        cache: &GlobalPipelineCache,
        channel: i32,
        command: &'static str,
    ) -> Result<Self, InternalErrors> {
        let tiles: Vec<ImageTile> = cache
            .channel_keys()
            .filter(|(c, _)| *c == channel)
            .map(|(_, tile)| tile)
            .collect();
        Self::over(Source::Channel(channel), tiles, command)
    }

    /// The tiles of the image the tile pass kept as `id`; `command` names
    /// the command in the error when there are none.
    pub fn kept(
        cache: &GlobalPipelineCache,
        id: KeptImage,
        command: &'static str,
    ) -> Result<Self, InternalErrors> {
        let tiles: Vec<ImageTile> = cache
            .image_cache
            .keys()
            .filter_map(|key| match key {
                CacheAddress::Kept((kept, tile)) if kept == id => Some(tile),
                _ => None,
            })
            .collect();
        Self::over(Source::Kept(id), tiles, command)
    }

    fn over(
        source: Source,
        tiles: Vec<ImageTile>,
        command: &'static str,
    ) -> Result<Self, InternalErrors> {
        if tiles.is_empty() {
            return Err(missing(command, source));
        }
        let extent = [
            tiles.iter().map(|t| t.offset_x).min().unwrap_or(0),
            tiles.iter().map(|t| t.offset_y).min().unwrap_or(0),
            tiles
                .iter()
                .map(|t| t.offset_x + t.width)
                .max()
                .unwrap_or(0),
            tiles
                .iter()
                .map(|t| t.offset_y + t.height)
                .max()
                .unwrap_or(0),
        ];
        let cell = (
            tiles.iter().map(|t| t.width).max().unwrap_or(1).max(1),
            tiles.iter().map(|t| t.height).max().unwrap_or(1).max(1),
        );
        let mut cells: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
        for (i, t) in tiles.iter().enumerate() {
            if t.width == 0 || t.height == 0 {
                continue;
            }
            for cy in t.offset_y / cell.1..=(t.offset_y + t.height - 1) / cell.1 {
                for cx in t.offset_x / cell.0..=(t.offset_x + t.width - 1) / cell.0 {
                    cells.entry((cx, cy)).or_default().push(i as u32);
                }
            }
        }
        Ok(Self {
            command,
            source,
            tiles,
            cells,
            cell,
            extent,
        })
    }

    /// The indices of the tiles meeting `rect`, in order.
    fn tiles_in(&self, [x0, y0, x1, y1]: Rect) -> Vec<usize> {
        let mut found = Vec::new();
        if x0 >= x1 || y0 >= y1 {
            return found;
        }
        for cy in y0 / self.cell.1..=(y1 - 1) / self.cell.1 {
            for cx in x0 / self.cell.0..=(x1 - 1) / self.cell.0 {
                if let Some(ids) = self.cells.get(&(cx, cy)) {
                    found.extend(ids.iter().map(|&i| i as usize));
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The normalized (0..1) values of `rect`, row by row (NaN where no
    /// tile was read or the pixel isn't a number).
    pub fn read(
        &self,
        cache: &GlobalPipelineCache,
        rect: Rect,
    ) -> Result<Vec<f32>, InternalErrors> {
        let [x0, y0, x1, y1] = rect;
        let width = x1.saturating_sub(x0);
        let mut values = vec![f32::NAN; width * y1.saturating_sub(y0)];
        for i in self.tiles_in(rect) {
            let tile = &self.tiles[i];
            let (tx0, ty0) = (tile.offset_x.max(x0), tile.offset_y.max(y0));
            let (tx1, ty1) = (
                (tile.offset_x + tile.width).min(x1),
                (tile.offset_y + tile.height).min(y1),
            );
            if tx0 >= tx1 || ty0 >= ty1 {
                continue;
            }
            let container = cache
                .image_cache
                .get(&self.source.address(*tile))
                .ok_or_else(|| missing(self.command, self.source))?;
            let rgb = matches!(*container, crate::image::ImageContainer::F32Rgb(_));
            let slice = channel_pixel_slice(&container).unwrap_or_default();
            let len = if rgb { slice.len() / 3 } else { slice.len() };
            for y in ty0..ty1 {
                for x in tx0..tx1 {
                    let sample = (y - tile.offset_y) * tile.width + (x - tile.offset_x);
                    if sample >= len {
                        break;
                    }
                    values[(y - y0) * width + (x - x0)] = sample_channel_pixel(rgb, slice, sample);
                }
            }
        }
        Ok(values)
    }
}

fn missing(command: &str, source: Source) -> InternalErrors {
    InternalErrors::InvalidArgument(match source {
        Source::Channel(channel) => format!("{command}: the image has no channel {channel}"),
        Source::Kept(_) => format!("{command}: the image of its step was not kept"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, ImageContainer, ImageSize, ManagedImage};
    use std::sync::Arc;

    fn tile(offset_x: usize, offset_y: usize, width: usize, height: usize) -> ImageTile {
        ImageTile {
            offset_x,
            offset_y,
            width,
            height,
        }
    }

    fn gray(width: usize, height: usize, values: Vec<f32>) -> Arc<ImageContainer> {
        Arc::new(ImageContainer::F32Gray(ManagedImage {
            data: Image::new(ImageSize { width, height }, values).unwrap(),
            tile_offset: Default::default(),
            plane: None,
            dimensionality: Default::default(),
        }))
    }

    /// Channel 0 of a 4 x 2 image in two 2 x 2 tiles: pixel (x, y) is
    /// x + 10 y.
    fn two_tiles() -> GlobalPipelineCache {
        let mut cache = GlobalPipelineCache::default();
        cache.add_to_channel_cache(gray(2, 2, vec![0.0, 1.0, 10.0, 11.0]), 0, tile(0, 0, 2, 2));
        cache.add_to_channel_cache(gray(2, 2, vec![2.0, 3.0, 12.0, 13.0]), 0, tile(2, 0, 2, 2));
        cache
    }

    /// A window across both tiles reads each pixel from its tile; outside
    /// every tile is NaN.
    #[test]
    fn a_window_reads_across_tiles_and_nan_outside() {
        let cache = two_tiles();
        let window = ChannelWindow::of(&cache, 0, "Test").unwrap();
        assert_eq!(window.extent, [0, 0, 4, 2]);
        assert_eq!(
            window.read(&cache, [1, 0, 4, 2]).unwrap(),
            vec![1.0, 2.0, 3.0, 11.0, 12.0, 13.0]
        );
        let below = window.read(&cache, [3, 1, 5, 3]).unwrap();
        assert_eq!(below[0], 13.0);
        assert!(below[1..].iter().all(|v| v.is_nan()), "{below:?}");
        // An empty window reads nothing.
        assert!(window.read(&cache, [2, 0, 2, 2]).unwrap().is_empty());
        assert!(window.tiles_in([2, 0, 2, 2]).is_empty());
        assert_eq!(window.tiles_in([0, 0, 4, 2]), vec![0, 1]);
    }

    /// No tile of the channel: an error naming the command and channel.
    #[test]
    fn a_missing_channel_is_an_error_naming_the_command() {
        let cache = two_tiles();
        let err = ChannelWindow::of(&cache, 3, "Grow regions")
            .err()
            .unwrap()
            .to_string();
        assert!(
            err.contains("Grow regions: the image has no channel 3"),
            "{err}"
        );
        let err = ChannelWindow::kept(&cache, KeptImage(1), "Grow regions")
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("the image of its step was not kept"), "{err}");
    }

    /// A kept image is read like a channel; a colour tile as the mean of
    /// its colours.
    #[test]
    fn a_kept_colour_image_reads_as_the_mean_of_its_colours() {
        let mut cache = GlobalPipelineCache::default();
        let rgb = Arc::new(ImageContainer::F32Rgb(ManagedImage {
            data: Image::new(
                ImageSize {
                    width: 2,
                    height: 1,
                },
                vec![0.0, 0.3, 0.6, 0.9, 0.9, 0.9],
            )
            .unwrap(),
            tile_offset: Default::default(),
            plane: None,
            dimensionality: Default::default(),
        }));
        cache
            .image_cache
            .insert(CacheAddress::Kept((KeptImage(4), tile(5, 7, 2, 1))), rgb);
        let window = ChannelWindow::kept(&cache, KeptImage(4), "Test").unwrap();
        assert_eq!(window.extent, [5, 7, 7, 8]);
        let values = window.read(&cache, [5, 7, 7, 8]).unwrap();
        assert!((values[0] - 0.3).abs() < 1e-6, "{values:?}");
        assert!((values[1] - 0.9).abs() < 1e-6, "{values:?}");
    }

    /// A tile whose image is shorter than the tile says reads NaN for the
    /// pixels it lacks; an empty tile covers nothing.
    #[test]
    fn a_short_tile_image_leaves_nan_and_an_empty_tile_is_skipped() {
        let mut cache = GlobalPipelineCache::default();
        cache.image_cache.insert(
            CacheAddress::Kept((KeptImage(1), tile(0, 0, 2, 2))),
            gray(2, 1, vec![5.0, 6.0]),
        );
        cache.image_cache.insert(
            CacheAddress::Kept((KeptImage(1), tile(2, 0, 0, 0))),
            gray(1, 1, vec![9.0]),
        );
        let window = ChannelWindow::kept(&cache, KeptImage(1), "Test").unwrap();
        let values = window.read(&cache, [0, 0, 2, 2]).unwrap();
        assert_eq!(&values[..2], &[5.0, 6.0]);
        assert!(values[2].is_nan() && values[3].is_nan(), "{values:?}");
    }
}
