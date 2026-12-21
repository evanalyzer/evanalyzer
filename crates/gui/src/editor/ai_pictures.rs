//! # ai_pictures
//!
//! Pictures of the image for the AI assistant (design canvas "AI assistant:
//! image region capture"): a region the user drags in the viewer, or the
//! whole view, taken from what the viewer shows - the channels in their
//! colours and contrast, the objects on top if asked - at most one picture
//! pixel per image pixel (never magnified) and [`MAX_SIDE`] pixels long.
//! What the picture can't show (where it lies, the pixel size, the
//! channels) goes along as text: [`facts`].
//!
//! Taken when added, so a chip keeps what was shown then; nothing is kept
//! once the chat is gone.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-19
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use image::ImageEncoder;
use slint::{Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

/// Most pictures one question takes.
pub(crate) const MAX_PICTURES: usize = 4;

/// The longest side of a picture in pixels: more costs tokens and the
/// models shrink it anyway.
pub(crate) const MAX_SIDE: u32 = 1024;

/// The chip's thumbnail box (twice its size on screen, for sharp HiDPI).
const THUMB_W: u32 = 112;
const THUMB_H: u32 = 84;

/// What the viewer shows: the image layer and the objects layer, each with
/// the part of the image it covers (`[x, y, w, h]` in image pixels).
pub(crate) struct Shown<'a> {
    pub image: &'a SharedPixelBuffer<Rgb8Pixel>,
    pub image_rect: [f32; 4],
    pub objects: Option<(&'a SharedPixelBuffer<Rgba8Pixel>, [f32; 4])>,
}

/// A picture taken: RGB, 8 bits a channel, row by row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Taken {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// The picture's size for `region` (image pixels): as many pixels as the
/// shown layer has there, at most one per image pixel, the longer side at
/// most [`MAX_SIDE`].
pub(crate) fn picture_size(region_w: f32, region_h: f32, layer_scale: f32) -> (u32, u32) {
    let scale = layer_scale.clamp(f32::EPSILON, 1.0);
    let (w, h) = (region_w * scale, region_h * scale);
    let fit = (MAX_SIDE as f32 / w.max(h)).min(1.0);
    (
        ((w * fit).round() as u32).max(1),
        ((h * fit).round() as u32).max(1),
    )
}

/// `region` (`[x, y, w, h]` in image pixels) as `shown`, each picture pixel
/// the shown pixel at its centre, the objects blended on top. `None` for an
/// empty region or nothing shown.
pub(crate) fn take(shown: &Shown<'_>, region: [f32; 4]) -> Option<Taken> {
    let [rx, ry, rw, rh] = region;
    let [ix, iy, iw, ih] = shown.image_rect;
    let (bw, bh) = (shown.image.width(), shown.image.height());
    if rw < 1.0 || rh < 1.0 || iw <= 0.0 || ih <= 0.0 || bw == 0 || bh == 0 {
        return None;
    }
    let (width, height) = picture_size(rw, rh, bw as f32 / iw);
    let image = shown.image.as_slice();
    let objects = shown
        .objects
        .filter(|(o, [_, _, w, h])| o.width() > 0 && o.height() > 0 && *w > 0.0 && *h > 0.0);
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for py in 0..height {
        let y = ry + (py as f32 + 0.5) * rh / height as f32;
        for px in 0..width {
            let x = rx + (px as f32 + 0.5) * rw / width as f32;
            let mut out = sample(image, bw, bh, [ix, iy, iw, ih], x, y)
                .map_or([0.0; 3], |p| [p.r as f32, p.g as f32, p.b as f32]);
            if let Some((layer, rect)) = objects
                && let Some(o) = sample(layer.as_slice(), layer.width(), layer.height(), rect, x, y)
            {
                let a = o.a as f32 / 255.0;
                for (c, v) in out.iter_mut().zip([o.r, o.g, o.b]) {
                    *c = *c * (1.0 - a) + v as f32 * a;
                }
            }
            rgb.extend(out.map(|c| c.round().clamp(0.0, 255.0) as u8));
        }
    }
    Some(Taken { width, height, rgb })
}

/// The pixel of a `w` x `h` layer covering `rect` (image pixels) at image
/// point (`x`, `y`); `None` outside it.
fn sample<P: Copy>(pixels: &[P], w: u32, h: u32, rect: [f32; 4], x: f32, y: f32) -> Option<P> {
    let [rx, ry, rw, rh] = rect;
    let bx = (x - rx) * w as f32 / rw;
    let by = (y - ry) * h as f32 / rh;
    if bx < 0.0 || by < 0.0 || bx >= w as f32 || by >= h as f32 {
        return None;
    }
    pixels.get(by as usize * w as usize + bx as usize).copied()
}

impl Taken {
    /// As PNG.
    pub(crate) fn png(&self) -> Result<Vec<u8>, String> {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &self.rgb,
                self.width,
                self.height,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| format!("The picture couldn't be made: {e}"))?;
        Ok(png)
    }

    /// Shrunk into the chip's thumbnail box, its proportions kept.
    pub(crate) fn thumbnail(&self) -> SharedPixelBuffer<Rgb8Pixel> {
        let fit = (THUMB_W as f32 / self.width as f32)
            .min(THUMB_H as f32 / self.height as f32)
            .min(1.0);
        let w = ((self.width as f32 * fit).round() as u32).max(1);
        let h = ((self.height as f32 * fit).round() as u32).max(1);
        let mut thumb = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        let out = thumb.make_mut_slice();
        for y in 0..h {
            let sy = ((y as f32 + 0.5) / fit) as u32;
            for x in 0..w {
                let sx = ((x as f32 + 0.5) / fit) as u32;
                let i =
                    (sy.min(self.height - 1) * self.width + sx.min(self.width - 1)) as usize * 3;
                out[(y * w + x) as usize] = Rgb8Pixel {
                    r: self.rgb[i],
                    g: self.rgb[i + 1],
                    b: self.rgb[i + 2],
                };
            }
        }
        thumb
    }
}

/// What the model is told about a picture.
pub(crate) struct Facts<'a> {
    /// The image's file name.
    pub file: &'a str,
    pub image_w: u64,
    pub image_h: u64,
    /// `[x, y, w, h]` in image pixels, whole pixels.
    pub region: [u32; 4],
    pub whole_view: bool,
    pub picture: (u32, u32),
    /// The pixel size in nm (x, y); `None` if unknown.
    pub pixel_nm: Option<(f32, f32)>,
    /// The channels shown: name and display colour.
    pub channels: Vec<(String, [f32; 3])>,
    pub rgb_image: bool,
    /// E.g. "16 bit"; empty if unknown.
    pub pixel_type: &'a str,
    pub objects: bool,
}

/// The facts as lines for the model.
pub(crate) fn facts(f: &Facts<'_>) -> String {
    let [x, y, w, h] = f.region;
    let mut lines = vec![format!(
        "image {}, {} × {} px",
        f.file, f.image_w, f.image_h
    )];
    lines.push(if f.whole_view {
        format!("the view: x {x}, y {y}, {w} × {h} px of the image")
    } else {
        format!("region x {x}, y {y}, {w} × {h} px of the image")
    });
    let (pw, _) = f.picture;
    let per = w as f32 / pw.max(1) as f32;
    lines.push(if per > 1.005 {
        format!(
            "picture {} × {} px: 1 picture pixel = {per:.2} image pixels",
            f.picture.0, f.picture.1
        )
    } else {
        format!(
            "picture {} × {} px: 1 picture pixel = 1 image pixel",
            f.picture.0, f.picture.1
        )
    });
    if let Some((nx, ny)) = f.pixel_nm {
        lines.push(format!(
            "pixel size {} µm, region {} × {} µm",
            round_um(nx / 1000.0),
            round_um(w as f32 * nx / 1000.0),
            round_um(h as f32 * ny / 1000.0)
        ));
    } else {
        lines.push("pixel size unknown".into());
    }
    if f.rgb_image {
        lines.push("colour image (RGB), shown in its own colours".into());
    } else if !f.channels.is_empty() {
        let shown: Vec<String> = f
            .channels
            .iter()
            .map(|(name, color)| format!("{name} ({})", color_word(*color)))
            .collect();
        lines.push(format!("channels shown: {}", shown.join(", ")));
    }
    if !f.pixel_type.is_empty() {
        lines.push(format!("pixel type {}", f.pixel_type));
    }
    lines.push(if f.objects {
        "objects drawn on top in their class colours".into()
    } else {
        "objects not drawn".into()
    });
    lines.join("\n")
}

/// A short line under the chip's name: "412 × 300 px".
pub(crate) fn chip_line(region: [u32; 4], objects: bool) -> String {
    let [_, _, w, h] = region;
    if objects {
        format!("{w} × {h} px + objects")
    } else {
        format!("{w} × {h} px")
    }
}

/// µm with three significant digits ("0.325", "134", "12.4").
fn round_um(v: f32) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else if v >= 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

/// A colour as a word: "blue", "magenta", "white"; else its hex.
fn color_word([r, g, b]: [f32; 3]) -> String {
    let on = |c: f32| c > 0.5;
    let off = |c: f32| c < 0.25;
    let word = match (on(r), on(g), on(b)) {
        (true, true, true) => Some("white"),
        (true, false, false) if off(g) && off(b) => Some("red"),
        (false, true, false) if off(r) && off(b) => Some("green"),
        (false, false, true) if off(r) && off(g) => Some("blue"),
        (true, true, false) if off(b) => Some("yellow"),
        (true, false, true) if off(g) => Some("magenta"),
        (false, true, true) if off(r) => Some("cyan"),
        _ => None,
    };
    word.map(str::to_string).unwrap_or_else(|| {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02X}{:02X}{:02X}", byte(r), byte(g), byte(b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(w: u32, h: u32, f: impl Fn(u32, u32) -> Rgb8Pixel) -> SharedPixelBuffer<Rgb8Pixel> {
        let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        let s = buf.make_mut_slice();
        for y in 0..h {
            for x in 0..w {
                s[(y * w + x) as usize] = f(x, y);
            }
        }
        buf
    }

    /// A region of a shown layer that has one pixel per image pixel comes
    /// out pixel for pixel.
    #[test]
    fn a_native_layer_is_cropped_pixel_for_pixel() {
        let image = layer(100, 80, |x, y| Rgb8Pixel {
            r: x as u8,
            g: y as u8,
            b: 7,
        });
        let shown = Shown {
            image: &image,
            image_rect: [50.0, 20.0, 100.0, 80.0],
            objects: None,
        };
        let taken = take(&shown, [60.0, 30.0, 10.0, 5.0]).unwrap();
        assert_eq!((taken.width, taken.height), (10, 5));
        // Image pixel (60, 30) is layer pixel (10, 10).
        assert_eq!(&taken.rgb[..3], &[10, 10, 7]);
        let last = taken.rgb.len() - 3;
        assert_eq!(&taken.rgb[last..], &[19, 14, 7]);
    }

    /// A magnified layer (screen pixels) gives image pixels, never more; a
    /// shrunk one (a pyramid level) its own pixels.
    #[test]
    fn a_picture_is_never_magnified_and_at_most_max_side_long() {
        assert_eq!(picture_size(200.0, 100.0, 7.5), (200, 100));
        assert_eq!(picture_size(200.0, 100.0, 0.25), (50, 25));
        assert_eq!(picture_size(4096.0, 2048.0, 1.0), (MAX_SIDE, MAX_SIDE / 2));
        assert_eq!(picture_size(0.4, 0.4, 1.0), (1, 1));
    }

    /// The objects layer is blended over the image by its alpha; outside
    /// the shown layer the picture is black.
    #[test]
    fn objects_are_blended_on_top_and_nothing_shown_is_black() {
        let image = layer(10, 10, |_, _| Rgb8Pixel {
            r: 100,
            g: 100,
            b: 100,
        });
        let mut objects = SharedPixelBuffer::<Rgba8Pixel>::new(20, 20);
        objects.make_mut_slice()[0] = Rgba8Pixel {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        };
        // The objects layer at screen resolution: 2 pixels per image pixel.
        let shown = Shown {
            image: &image,
            image_rect: [0.0, 0.0, 10.0, 10.0],
            objects: Some((&objects, [0.0, 0.0, 10.0, 10.0])),
        };
        let taken = take(&shown, [0.0, 0.0, 12.0, 2.0]).unwrap();
        assert_eq!((taken.width, taken.height), (12, 2));
        // (0.5, 0.5) lies on object pixel (1, 1): transparent there.
        assert_eq!(&taken.rgb[..3], &[100, 100, 100]);
        // Right of the image: black.
        assert_eq!(&taken.rgb[11 * 3..12 * 3], &[0, 0, 0]);
        let shown = Shown {
            objects: Some((&objects, [0.0, 0.0, 20.0, 20.0])),
            ..shown
        };
        let taken = take(&shown, [0.0, 0.0, 2.0, 2.0]).unwrap();
        assert_eq!(&taken.rgb[..3], &[255, 0, 0]);
        assert!(take(&shown, [0.0, 0.0, 0.5, 4.0]).is_none());
    }

    #[test]
    fn a_picture_makes_a_png_and_a_thumbnail_in_proportion() {
        let taken = Taken {
            width: 400,
            height: 100,
            rgb: vec![9; 400 * 100 * 3],
        };
        let png = taken.png().unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let thumb = taken.thumbnail();
        assert_eq!((thumb.width(), thumb.height()), (THUMB_W, 28));
        assert_eq!(thumb.as_slice()[0], Rgb8Pixel { r: 9, g: 9, b: 9 });
    }

    #[test]
    fn facts_tell_place_scale_size_and_channels() {
        let text = facts(&Facts {
            file: "B04_s2.tif",
            image_w: 2048,
            image_h: 2048,
            region: [1210, 640, 412, 300],
            whole_view: false,
            picture: (412, 300),
            pixel_nm: Some((325.0, 325.0)),
            channels: vec![
                ("DAPI".into(), [0.0, 0.3, 1.0]),
                ("GFP".into(), [0.0, 1.0, 0.0]),
                ("Cy5".into(), [0.6, 0.4, 0.2]),
            ],
            rgb_image: false,
            pixel_type: "16 bit",
            objects: false,
        });
        assert_eq!(
            text,
            "image B04_s2.tif, 2048 × 2048 px\n\
             region x 1210, y 640, 412 × 300 px of the image\n\
             picture 412 × 300 px: 1 picture pixel = 1 image pixel\n\
             pixel size 0.325 µm, region 134 × 97.5 µm\n\
             channels shown: DAPI (#004DFF), GFP (green), Cy5 (#996633)\n\
             pixel type 16 bit\n\
             objects not drawn"
        );
        let shrunk = facts(&Facts {
            file: "a.tif",
            image_w: 8000,
            image_h: 6000,
            region: [0, 0, 8000, 6000],
            whole_view: true,
            picture: (1024, 768),
            pixel_nm: None,
            channels: Vec::new(),
            rgb_image: true,
            pixel_type: "",
            objects: true,
        });
        assert!(
            shrunk.contains("the view: x 0, y 0, 8000 × 6000 px"),
            "{shrunk}"
        );
        assert!(
            shrunk.contains("1 picture pixel = 7.81 image pixels"),
            "{shrunk}"
        );
        assert!(shrunk.contains("pixel size unknown"));
        assert!(shrunk.contains("colour image (RGB)"));
        assert!(shrunk.contains("objects drawn on top"));
    }
}
