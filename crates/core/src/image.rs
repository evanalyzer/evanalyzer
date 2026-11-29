//! # image
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

#[cfg(test)]
mod image_debug;

mod image_container;
mod image_meta;
mod image_ome_parser;
mod image_pixels;
mod image_reader;

#[cfg(test)]
pub use self::image_debug::ImageDebugExt;

pub use self::image_container::F32Gray;
pub use self::image_container::F32Rgb;
pub use self::image_container::ImageContainer;
pub use self::image_container::ImageTypeMarker;
pub use self::image_container::ManagedImage;
pub use self::image_meta::*;
pub use self::image_pixels::{Image, ImageSize};
pub use self::image_reader::ImageChannel;
pub use self::image_reader::ImageReader;
pub use self::image_reader::ReadMode;
pub use self::image_reader::supported_image_formats;
