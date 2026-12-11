//! # colors
//!
//! matplotlib's colour specs: `"C0"`…`"C9"` (the tab10 cycle), the
//! one-letter colours, `"tab:…"`, CSS names, `#rgb[a]` / `#rrggbb[aa]`,
//! grey levels as text (`"0.5"`), RGB(A) tuples and `"none"`.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::host::NativeError;
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub(crate) const BLACK: Rgba = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub(crate) const WHITE: Rgba = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub(crate) const NONE: Rgba = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    pub(crate) fn hex(u: u32) -> Rgba {
        Rgba {
            r: f64::from((u >> 16) & 0xff) / 255.0,
            g: f64::from((u >> 8) & 0xff) / 255.0,
            b: f64::from(u & 0xff) / 255.0,
            a: 1.0,
        }
    }

    pub(crate) fn grey(level: f64) -> Rgba {
        Rgba {
            r: level,
            g: level,
            b: level,
            a: 1.0,
        }
    }

    /// `#rrggbb` like matplotlib's `to_hex`.
    pub(crate) fn to_hex(self) -> String {
        let c = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b))
    }

    /// `other` when this colour is `none` (an outline-only patch shows its edge).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn or_else(self, other: Option<Rgba>) -> Rgba {
        match other {
            Some(o) if self.a <= 0.0 => o,
            _ => self,
        }
    }

    /// With `alpha` (when given) replacing the colour's own.
    pub(crate) fn with_alpha(self, alpha: Option<f64>) -> Rgba {
        match alpha {
            Some(a) => Rgba { a, ..self },
            None => self,
        }
    }
}

/// The default property cycle (tab10).
pub(crate) const CYCLE: [u32; 10] = [
    0x1f77b4, 0xff7f0e, 0x2ca02c, 0xd62728, 0x9467bd, 0x8c564b, 0xe377c2, 0x7f7f7f, 0xbcbd22,
    0x17becf,
];

pub(crate) fn cycle(i: usize) -> Rgba {
    Rgba::hex(CYCLE[i % CYCLE.len()])
}

const TAB: [(&str, u32); 10] = [
    ("blue", 0x1f77b4),
    ("orange", 0xff7f0e),
    ("green", 0x2ca02c),
    ("red", 0xd62728),
    ("purple", 0x9467bd),
    ("brown", 0x8c564b),
    ("pink", 0xe377c2),
    ("gray", 0x7f7f7f),
    ("olive", 0xbcbd22),
    ("cyan", 0x17becf),
];

/// CSS4 colour names (the ones scripts use; the full list of the CSS
/// spec).
const CSS: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

/// The one-letter colours of format strings and `color="r"`.
pub(crate) fn letter(c: char) -> Option<Rgba> {
    let (r, g, b) = match c {
        'b' => (0.0, 0.0, 1.0),
        'g' => (0.0, 0.5, 0.0),
        'r' => (1.0, 0.0, 0.0),
        'c' => (0.0, 0.75, 0.75),
        'm' => (0.75, 0.0, 0.75),
        'y' => (0.75, 0.75, 0.0),
        'k' => (0.0, 0.0, 0.0),
        'w' => (1.0, 1.0, 1.0),
        _ => return None,
    };
    Some(Rgba { r, g, b, a: 1.0 })
}

fn invalid(v: &Value) -> NativeError {
    NativeError::value_error(format!(
        "{} is not a valid color value.",
        crate::format::repr(v)
    ))
}

/// A colour from text.
pub(crate) fn parse_text(s: &str) -> Option<Rgba> {
    let t = s.trim();
    let lower = t.to_ascii_lowercase();
    if lower == "none" {
        return Some(Rgba::NONE);
    }
    if let Some(n) = lower.strip_prefix('c')
        && n.len() == 1
        && let Some(d) = n.chars().next().and_then(|c| c.to_digit(10))
    {
        return Some(cycle(d as usize));
    }
    if t.chars().count() == 1 {
        return letter(t.chars().next()?);
    }
    if let Some(name) = lower.strip_prefix("tab:") {
        return TAB
            .iter()
            .find(|(n, _)| *n == name || (name == "grey" && *n == "gray"))
            .map(|(_, h)| Rgba::hex(*h));
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let digits: Vec<u32> = hex.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
        let pair = |i: usize| f64::from(digits[i] * 16 + digits[i + 1]) / 255.0;
        let single = |i: usize| f64::from(digits[i] * 17) / 255.0;
        return match digits.len() {
            3 => Some(Rgba {
                r: single(0),
                g: single(1),
                b: single(2),
                a: 1.0,
            }),
            4 => Some(Rgba {
                r: single(0),
                g: single(1),
                b: single(2),
                a: single(3),
            }),
            6 => Some(Rgba {
                r: pair(0),
                g: pair(2),
                b: pair(4),
                a: 1.0,
            }),
            8 => Some(Rgba {
                r: pair(0),
                g: pair(2),
                b: pair(4),
                a: pair(6),
            }),
            _ => None,
        };
    }
    if let Ok(level) = t.parse::<f64>() {
        return (0.0..=1.0).contains(&level).then(|| Rgba::grey(level));
    }
    CSS.iter()
        .find(|(n, _)| *n == lower)
        .map(|(_, h)| Rgba::hex(*h))
}

/// A colour argument.
pub(crate) fn parse(v: &Value) -> Result<Rgba, NativeError> {
    match v {
        Value::Str(s) => parse_text(s).ok_or_else(|| invalid(v)),
        Value::Tuple(_) | Value::List(_) => {
            let items: Vec<f64> = match v {
                Value::Tuple(t) => t.iter().map(Value::as_f64).collect::<Option<_>>(),
                Value::List(l) => l.borrow().iter().map(Value::as_f64).collect::<Option<_>>(),
                _ => None,
            }
            .ok_or_else(|| invalid(v))?;
            if !(3..=4).contains(&items.len()) || items.iter().any(|x| !(0.0..=1.0).contains(x)) {
                return Err(invalid(v));
            }
            Ok(Rgba {
                r: items[0],
                g: items[1],
                b: items[2],
                a: items.get(3).copied().unwrap_or(1.0),
            })
        }
        _ => Err(invalid(v)),
    }
}

/// Whether a value is one colour (not a list of colours).
pub(crate) fn is_color(v: &Value) -> bool {
    match v {
        Value::Str(s) => parse_text(s).is_some(),
        Value::Tuple(t) => (3..=4).contains(&t.len()) && t.iter().all(|x| x.as_f64().is_some()),
        _ => false,
    }
}
