//! # render
//!
//! A laid-out figure as SVG in points, in matplotlib's drawing order
//! (z-order: patches 1, axis with grid 1.5, lines 2, spines 2.5, texts 3,
//! legend 5), data clipped to the axes box, markers as `<use>` of one
//! shape. The legend is laid out here too, `loc="best"` choosing the
//! first of matplotlib's places that covers the fewest data points.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::colors::Rgba;
use super::layout::{
    AxesLayout, Bbox, Decorations, FigureLayout, Placed, TICK_LEN, TickLabel, layout, place,
    suptitle_place, tight_figure_bbox,
};
use super::model::{
    Artist, AxesData, Coords, FigureData, HAlign, Handle, LegendSpec, Line, LineStyle, Marker,
    RcParams, Scatter, VAlign,
};
use super::text::{block, extent};
use std::fmt::Write;

const FONT: &str = "DejaVu Sans, Bitstream Vera Sans, sans-serif";

fn n(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let s = format!("{r:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct Svg {
    out: String,
    /// Figure height (points): y is flipped.
    h: f64,
    /// Shift of the crop (`bbox_inches="tight"`).
    dx: f64,
    dy: f64,
    ids: usize,
}

impl Svg {
    fn x(&self, x: f64) -> f64 {
        x - self.dx
    }

    fn y(&self, y: f64) -> f64 {
        self.h - (y - self.dy)
    }

    fn id(&mut self, prefix: &str) -> String {
        self.ids += 1;
        format!("{prefix}{}", self.ids)
    }

    fn paint(color: Rgba, alpha: Option<f64>, what: &str) -> String {
        let c = color.with_alpha(alpha);
        if c.a <= 0.0 {
            return format!(" {what}=\"none\"");
        }
        let mut s = format!(" {what}=\"{}\"", c.to_hex());
        if c.a < 1.0 {
            let _ = write!(s, " {what}-opacity=\"{}\"", n(c.a));
        }
        s
    }

    fn stroke(color: Rgba, alpha: Option<f64>, lw: f64, ls: LineStyle, cap: &str) -> String {
        let mut s = Self::paint(color, alpha, "stroke");
        let _ = write!(s, " stroke-width=\"{}\" stroke-linejoin=\"round\"", n(lw));
        match ls.dashes(lw) {
            Some(d) => {
                let d: Vec<String> = d.iter().map(|x| n(*x)).collect();
                let _ = write!(
                    s,
                    " stroke-dasharray=\"{}\" stroke-linecap=\"butt\"",
                    d.join(",")
                );
            }
            None => {
                let _ = write!(s, " stroke-linecap=\"{cap}\"");
            }
        }
        s
    }

    /// A polyline in points, broken where a point is missing.
    fn path(&self, pts: &[(f64, f64)]) -> String {
        let mut d = String::new();
        let mut pen = false;
        for (x, y) in pts {
            if !x.is_finite() || !y.is_finite() {
                pen = false;
                continue;
            }
            let _ = write!(
                d,
                "{}{} {} ",
                if pen { "L" } else { "M" },
                n(self.x(*x)),
                n(self.y(*y))
            );
            pen = true;
        }
        d
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba, lw: f64, cap: &str) {
        let _ = write!(
            self.out,
            "<path d=\"M{} {} L{} {}\" fill=\"none\"{}/>",
            n(self.x(x0)),
            n(self.y(y0)),
            n(self.x(x1)),
            n(self.y(y1)),
            Self::stroke(color, None, lw, LineStyle::Solid, cap)
        );
    }

    fn rect(&mut self, b: Bbox, face: Rgba, alpha: Option<f64>, edge: Option<(Rgba, f64)>) {
        // An empty bin's bar: nothing to see (and not a valid SVG shape).
        if edge.is_none() && (b.w() <= 0.0 || b.h() <= 0.0) {
            return;
        }
        let _ = write!(
            self.out,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}",
            n(self.x(b.x0)),
            n(self.y(b.y1)),
            n(b.w().max(0.0)),
            n(b.h().max(0.0)),
            Self::paint(face, alpha, "fill")
        );
        match edge {
            Some((c, lw)) if lw > 0.0 => {
                let _ = write!(
                    self.out,
                    "{}",
                    Self::stroke(c, alpha, lw, LineStyle::Solid, "butt")
                );
            }
            _ => {}
        }
        self.out.push_str("/>");
    }

    /// Text placed by [`place`]: drawn from its baseline origin.
    fn text(&mut self, p: &Placed, t: &str, size: f64, color: Rgba, rotation: f64) {
        let (x, y) = (self.x(p.origin.0), self.y(p.origin.1));
        let mut lines = t.split('\n').peekable();
        let first = lines.next().unwrap_or("");
        let rest: Vec<&str> = lines.collect();
        let tr = if rotation != 0.0 {
            format!(" transform=\"rotate({} {} {})\"", n(-rotation), n(x), n(y))
        } else {
            String::new()
        };
        // Several lines: the first line's baseline is that many lines up.
        let up = 1.2 * size * rest.len() as f64;
        let _ = write!(
            self.out,
            "<text x=\"{}\" y=\"{}\" font-family=\"{FONT}\" font-size=\"{}\"{}{}>",
            n(x),
            n(y - up),
            n(size),
            Self::paint(color, None, "fill"),
            tr
        );
        let _ = write!(self.out, "<tspan x=\"{}\">{}</tspan>", n(x), esc(first));
        for l in rest {
            let _ = write!(
                self.out,
                "<tspan x=\"{}\" dy=\"{}\">{}</tspan>",
                n(x),
                n(1.2 * size),
                esc(l)
            );
        }
        self.out.push_str("</text>");
    }

    fn tick_label(&mut self, p: &Placed, l: &TickLabel, size: f64, rotation: f64) {
        self.text(p, &l.text, size, Rgba::BLACK, rotation);
        if let Some(sup) = &l.sup {
            let w = extent(&l.text, size).w;
            let q = Placed {
                bbox: p.bbox,
                origin: (p.origin.0 + w, p.origin.1 + 0.36 * size),
            };
            self.text(&q, sup, 0.7 * size, Rgba::BLACK, rotation);
        }
    }
}

// ------------------------------------------------------------ markers

/// The marker outline in points around (0, 0), y up; `size` is
/// matplotlib's markersize.
fn marker_path(m: Marker, size: f64) -> String {
    let poly = |pts: &[(f64, f64)]| -> String {
        let mut d = String::new();
        for (i, (x, y)) in pts.iter().enumerate() {
            let _ = write!(d, "{}{} {} ", if i == 0 { "M" } else { "L" }, n(*x), n(-*y));
        }
        d.push('Z');
        d
    };
    let regular = |k: usize, r: f64, rot: f64| -> Vec<(f64, f64)> {
        (0..k)
            .map(|i| {
                let a = rot + std::f64::consts::TAU * i as f64 / k as f64;
                (r * a.sin(), r * a.cos())
            })
            .collect()
    };
    let h = size / 2.0;
    match m {
        Marker::Circle | Marker::Point | Marker::Pixel => {
            let r = match m {
                Marker::Point => h * 0.5,
                Marker::Pixel => 0.5,
                _ => h,
            };
            format!(
                "M{} 0 A{r} {r} 0 1 0 {} 0 A{r} {r} 0 1 0 {} 0 Z",
                n(-r),
                n(r),
                n(-r),
                r = n(r)
            )
        }
        Marker::Square => poly(&[(-h, -h), (h, -h), (h, h), (-h, h)]),
        Marker::TriangleUp => poly(&[(0.0, h), (-h, -h), (h, -h)]),
        Marker::TriangleDown => poly(&[(0.0, -h), (-h, h), (h, h)]),
        Marker::TriangleLeft => poly(&[(-h, 0.0), (h, h), (h, -h)]),
        Marker::TriangleRight => poly(&[(h, 0.0), (-h, -h), (-h, h)]),
        Marker::Diamond => {
            let d = h * std::f64::consts::SQRT_2;
            poly(&[(0.0, d), (-d, 0.0), (0.0, -d), (d, 0.0)])
        }
        Marker::ThinDiamond => {
            let d = h * std::f64::consts::SQRT_2;
            poly(&[(0.0, d), (-0.6 * d, 0.0), (0.0, -d), (0.6 * d, 0.0)])
        }
        Marker::Pentagon => poly(&regular(5, h, 0.0)),
        Marker::Hexagon => poly(&regular(6, h, 0.0)),
        Marker::Star => {
            let outer = regular(5, h, 0.0);
            let inner = regular(5, h * 0.381966, std::f64::consts::PI / 5.0);
            let pts: Vec<(f64, f64)> = outer
                .iter()
                .zip(&inner)
                .flat_map(|(o, i)| [*o, *i])
                .collect();
            poly(&pts)
        }
        Marker::Plus => format!("M{} 0 L{} 0 M0 {} L0 {}", n(-h), n(h), n(-h), n(h)),
        Marker::X => format!(
            "M{} {} L{} {} M{} {} L{} {}",
            n(-h),
            n(-h),
            n(h),
            n(h),
            n(-h),
            n(h),
            n(h),
            n(-h)
        ),
        Marker::VLine => format!("M0 {} L0 {}", n(-h), n(h)),
        Marker::HLine => format!("M{} 0 L{} 0", n(-h), n(h)),
    }
}

/// Markers at `pts` (points): one `<defs>` shape, a `<use>` each.
#[allow(clippy::too_many_arguments)]
fn markers(
    svg: &mut Svg,
    pts: &[(f64, f64)],
    m: Marker,
    size: f64,
    face: Rgba,
    edge: Rgba,
    ew: f64,
    alpha: Option<f64>,
) {
    let id = svg.id("m");
    let face = if m.unfilled() { Rgba::NONE } else { face };
    let _ = write!(
        svg.out,
        "<defs><path id=\"{id}\" d=\"{}\"{}{}/></defs>",
        marker_path(m, size),
        Svg::paint(face, alpha, "fill"),
        Svg::stroke(edge, alpha, ew, LineStyle::Solid, "butt")
    );
    for (x, y) in pts {
        if x.is_finite() && y.is_finite() {
            let _ = write!(
                svg.out,
                "<use href=\"#{id}\" x=\"{}\" y=\"{}\"/>",
                n(svg.x(*x)),
                n(svg.y(*y))
            );
        }
    }
}

// ------------------------------------------------------------ artists

fn draw_line(svg: &mut Svg, l: &AxesLayout, line: &Line) {
    let pts: Vec<(f64, f64)> = line
        .x
        .iter()
        .zip(&line.y)
        .map(|(x, y)| l.point(*x, *y, line.xcoords, line.ycoords))
        .collect();
    if line.ls != LineStyle::None && line.lw > 0.0 {
        let d = svg.path(&pts);
        let _ = write!(
            svg.out,
            "<path d=\"{d}\" fill=\"none\"{}/>",
            Svg::stroke(line.color, line.alpha, line.lw, line.ls, "square")
        );
    }
    if let Some(m) = line.marker {
        markers(
            svg, &pts, m, line.ms, line.mfc, line.mec, line.mew, line.alpha,
        );
    }
}

fn draw_scatter(svg: &mut Svg, l: &AxesLayout, s: &Scatter) {
    for (i, (x, y)) in s.x.iter().zip(&s.y).enumerate() {
        if x.is_nan() {
            continue;
        }
        let size = s.sizes[i.min(s.sizes.len() - 1)].max(0.0).sqrt();
        let face = s.colors[i.min(s.colors.len() - 1)];
        let edge = s.edge.unwrap_or(face);
        let p = l.point(*x, *y, Coords::Data, Coords::Data);
        let _ = write!(
            svg.out,
            "<path transform=\"translate({} {})\" d=\"{}\"{}{}/>",
            n(svg.x(p.0)),
            n(svg.y(p.1)),
            marker_path(s.marker, size),
            Svg::paint(
                if s.marker.unfilled() {
                    Rgba::NONE
                } else {
                    face
                },
                s.alpha,
                "fill"
            ),
            Svg::stroke(edge, s.alpha, s.lw, LineStyle::Solid, "butt")
        );
    }
}

fn draw_artist(svg: &mut Svg, l: &AxesLayout, a: &Artist) {
    match a {
        Artist::Line(line) => draw_line(svg, l, line),
        Artist::Scatter(s) => draw_scatter(svg, l, s),
        Artist::Rect(r) => {
            let p0 = l.point(r.x, r.y, Coords::Data, Coords::Data);
            let p1 = l.point(r.x + r.w, r.y + r.h, Coords::Data, Coords::Data);
            let b = Bbox {
                x0: p0.0.min(p1.0),
                y0: p0.1.min(p1.1),
                x1: p0.0.max(p1.0),
                y1: p0.1.max(p1.1),
            };
            svg.rect(b, r.face, r.alpha, r.edge.map(|e| (e, r.lw)));
        }
        Artist::Poly(p) => {
            let pts: Vec<(f64, f64)> = p
                .points
                .iter()
                .map(|(x, y)| l.point(*x, *y, Coords::Data, Coords::Data))
                .collect();
            let mut d = svg.path(&pts);
            if p.closed {
                d.push('Z');
            }
            let stroke = match p.edge {
                Some((c, lw)) if lw > 0.0 => Svg::stroke(c, p.alpha, lw, LineStyle::Solid, "butt"),
                _ => String::new(),
            };
            let _ = write!(
                svg.out,
                "<path d=\"{d}\"{}{stroke}/>",
                Svg::paint(p.face, p.alpha, "fill")
            );
        }
        Artist::Segments(s) => {
            let mut d = String::new();
            for [a, b] in &s.segs {
                let pa = l.point(a.0, a.1, Coords::Data, Coords::Data);
                let pb = l.point(b.0, b.1, Coords::Data, Coords::Data);
                d.push_str(&svg.path(&[pa, pb]));
            }
            let _ = write!(
                svg.out,
                "<path d=\"{d}\" fill=\"none\"{}/>",
                Svg::stroke(s.color, s.alpha, s.lw, LineStyle::Solid, "butt")
            );
        }
        Artist::Text(t) => {
            let (x, y) = l.point(t.x, t.y, t.coords, t.coords);
            let p = place(&block(&t.text, t.size), x, y, t.ha, t.va, t.rotation);
            svg.text(&p, &t.text, t.size, t.color, t.rotation);
        }
    }
}

// ------------------------------------------------------------ axis

fn draw_axis(svg: &mut Svg, ax: &AxesData, l: &AxesLayout, d: &Decorations, clip: &str) {
    let r = l.rect;
    let grid = Rgba::hex(0xb0b0b0);
    if ax.x.grid || ax.y.grid {
        let _ = write!(svg.out, "<g clip-path=\"url(#{clip})\">");
        if ax.x.grid {
            for (v, _) in &l.x.major {
                let x = r.x0 + l.x.frac(*v) * r.w();
                svg.line(x, r.y0, x, r.y1, grid, 0.8, "square");
            }
        }
        if ax.y.grid {
            for (v, _) in &l.y.major {
                let y = r.y0 + l.y.frac(*v) * r.h();
                svg.line(r.x0, y, r.x1, y, grid, 0.8, "square");
            }
        }
        svg.out.push_str("</g>");
    }
    for (v, _) in &l.x.major {
        let x = r.x0 + l.x.frac(*v) * r.w();
        svg.line(x, r.y0, x, r.y0 - TICK_LEN, Rgba::BLACK, 0.8, "butt");
    }
    for v in &l.x.minor {
        let x = r.x0 + l.x.frac(*v) * r.w();
        svg.line(x, r.y0, x, r.y0 - 2.0, Rgba::BLACK, 0.6, "butt");
    }
    for (v, _) in &l.y.major {
        let y = r.y0 + l.y.frac(*v) * r.h();
        svg.line(r.x0, y, r.x0 - TICK_LEN, y, Rgba::BLACK, 0.8, "butt");
    }
    for v in &l.y.minor {
        let y = r.y0 + l.y.frac(*v) * r.h();
        svg.line(r.x0, y, r.x0 - 2.0, y, Rgba::BLACK, 0.6, "butt");
    }
    for (p, lab) in &d.xticks {
        svg.tick_label(p, lab, l.x.label_size, l.x.rotation);
    }
    for (p, lab) in &d.yticks {
        svg.tick_label(p, lab, l.y.label_size, l.y.rotation);
    }
    if let Some((p, t)) = &d.xend {
        svg.text(p, t, l.x.label_size, Rgba::BLACK, 0.0);
    }
    if let Some((p, t)) = &d.yend {
        svg.text(p, t, l.y.label_size, Rgba::BLACK, 0.0);
    }
    if let Some((p, t, s)) = &d.xlabel {
        svg.text(p, t, *s, Rgba::BLACK, 0.0);
    }
    if let Some((p, t, s)) = &d.ylabel {
        svg.text(p, t, *s, Rgba::BLACK, 90.0);
    }
}

// ------------------------------------------------------------ legend

/// One legend row: handle and label.
pub(crate) fn legend_entries(ax: &AxesData) -> Vec<(String, Handle)> {
    let mut out: Vec<(String, Handle)> = ax
        .entries
        .iter()
        .map(|(_, l, h)| (l.clone(), h.clone()))
        .collect();
    out.extend(ax.containers.iter().cloned());
    if let Some(Some(labels)) = ax.legend.as_ref().map(|l| &l.labels) {
        // legend(["a", "b"]): the labels go to the artists in order.
        let handles: Vec<Handle> = ax.artists.iter().filter_map(handle_of).collect();
        return handles
            .into_iter()
            .zip(labels.iter().cloned())
            .map(|(h, l)| (l, h))
            .collect();
    }
    out
}

fn handle_of(a: &Artist) -> Option<Handle> {
    Some(match a {
        Artist::Line(l) => Handle::Line(l.clone()),
        Artist::Scatter(s) => Handle::Scatter(s.clone()),
        Artist::Rect(r) => Handle::Patch(r.face, r.edge, r.alpha),
        Artist::Poly(p) => Handle::Patch(p.face, None, p.alpha),
        _ => return None,
    })
}

struct LegendBox {
    bbox: Bbox,
    rows: Vec<(f64, f64, String, Handle)>,
    title: Option<(f64, f64, String)>,
    size: f64,
    frame: bool,
}

/// matplotlib's places in `best`'s order: upper right, upper left, lower
/// left, lower right, right, center left, center right, lower center,
/// upper center, center.
fn anchor(loc: u8, r: Bbox, w: f64, h: f64, pad: f64) -> (f64, f64) {
    let (left, right) = (r.x0 + pad, r.x1 - pad - w);
    let (bottom, top) = (r.y0 + pad, r.y1 - pad - h);
    let cx = (r.x0 + r.x1 - w) / 2.0;
    let cy = (r.y0 + r.y1 - h) / 2.0;
    match loc {
        2 => (left, top),
        3 => (left, bottom),
        4 => (right, bottom),
        5 | 7 => (right, cy),
        6 => (left, cy),
        8 => (cx, bottom),
        9 => (cx, top),
        10 => (cx, cy),
        _ => (right, top),
    }
}

fn layout_legend(
    ax: &AxesData,
    l: &AxesLayout,
    spec: &LegendSpec,
    rc: &RcParams,
) -> Option<LegendBox> {
    let entries = legend_entries(ax);
    if entries.is_empty() {
        return None;
    }
    let fs = spec.size.unwrap_or_else(|| rc.legend_size.pt(rc.font_size));
    let (border, spacing, hlen, hpad, axpad, colspace) =
        (0.4 * fs, 0.5 * fs, 2.0 * fs, 0.8 * fs, 0.5 * fs, 2.0 * fs);
    let ncols = spec.ncols.max(1);
    let nrows = entries.len().div_ceil(ncols);
    let row_h = extent("lp", fs).h.max(0.7 * fs);
    let mut col_w = vec![0.0f64; ncols];
    for (i, (label, _)) in entries.iter().enumerate() {
        let c = i / nrows;
        col_w[c] = col_w[c].max(hlen + hpad + extent(label, fs).w);
    }
    let content_w: f64 = col_w.iter().sum::<f64>() + colspace * (ncols as f64 - 1.0);
    let title_e = spec.title.as_ref().map(|t| extent(t, fs));
    let title_h = title_e.as_ref().map_or(0.0, |e| e.h + spacing);
    let content_w = content_w.max(title_e.as_ref().map_or(0.0, |e| e.w));
    let content_h = nrows as f64 * row_h + (nrows as f64 - 1.0) * spacing + title_h;
    let (w, h) = (content_w + 2.0 * border, content_h + 2.0 * border);
    let loc = if spec.loc == 0 {
        best_loc(ax, l, w, h, axpad)
    } else {
        spec.loc
    };
    let (x0, y0) = anchor(loc, l.rect, w, h, axpad);
    let bbox = Bbox {
        x0,
        y0,
        x1: x0 + w,
        y1: y0 + h,
    };
    let mut rows = Vec::new();
    for (i, (label, handle)) in entries.into_iter().enumerate() {
        let (c, r) = (i / nrows, i % nrows);
        let x = x0 + border + col_w[..c].iter().sum::<f64>() + colspace * c as f64;
        let y = y0 + h - border - title_h - (r as f64 + 0.5) * row_h - r as f64 * spacing;
        rows.push((x, y, label, handle));
    }
    let title = spec.title.as_ref().map(|t| {
        let e = extent(t, fs);
        (x0 + (w - e.w) / 2.0, y0 + h - border - e.h + e.d, t.clone())
    });
    Some(LegendBox {
        bbox,
        rows,
        title,
        size: fs,
        frame: spec.frame,
    })
}

/// `loc="best"`: the first place covering the fewest data points, bars
/// and line segments.
fn best_loc(ax: &AxesData, l: &AxesLayout, w: f64, h: f64, pad: f64) -> u8 {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut segs: Vec<((f64, f64), (f64, f64))> = Vec::new();
    let mut boxes: Vec<Bbox> = Vec::new();
    for a in &ax.artists {
        match a {
            Artist::Line(line) => {
                let p: Vec<(f64, f64)> = line
                    .x
                    .iter()
                    .zip(&line.y)
                    .map(|(x, y)| l.point(*x, *y, line.xcoords, line.ycoords))
                    .collect();
                pts.extend(p.iter().copied());
                segs.extend(p.windows(2).map(|w| (w[0], w[1])));
            }
            Artist::Scatter(s) => pts.extend(
                s.x.iter()
                    .zip(&s.y)
                    .map(|(x, y)| l.point(*x, *y, Coords::Data, Coords::Data)),
            ),
            Artist::Rect(r) => {
                let p0 = l.point(r.x, r.y, Coords::Data, Coords::Data);
                let p1 = l.point(r.x + r.w, r.y + r.h, Coords::Data, Coords::Data);
                boxes.push(Bbox {
                    x0: p0.0.min(p1.0),
                    y0: p0.1.min(p1.1),
                    x1: p0.0.max(p1.0),
                    y1: p0.1.max(p1.1),
                });
            }
            Artist::Poly(p) => pts.extend(
                p.points
                    .iter()
                    .map(|(x, y)| l.point(*x, *y, Coords::Data, Coords::Data)),
            ),
            _ => {}
        }
    }
    let mut best = (usize::MAX, 1u8);
    for loc in 1..=10u8 {
        let (x0, y0) = anchor(loc, l.rect, w, h, pad);
        let b = Bbox {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        };
        let mut bad = pts.iter().filter(|(x, y)| b.contains(*x, *y)).count();
        bad += boxes
            .iter()
            .filter(|o| o.x0 < b.x1 && o.x1 > b.x0 && o.y0 < b.y1 && o.y1 > b.y0)
            .count();
        bad += segs.iter().filter(|(p, q)| segment_hits(b, *p, *q)).count();
        if bad == 0 {
            return loc;
        }
        if bad < best.0 {
            best = (bad, loc);
        }
    }
    best.1
}

fn segment_hits(b: Bbox, p: (f64, f64), q: (f64, f64)) -> bool {
    if b.contains(p.0, p.1) || b.contains(q.0, q.1) {
        return true;
    }
    let edges = [
        ((b.x0, b.y0), (b.x1, b.y0)),
        ((b.x1, b.y0), (b.x1, b.y1)),
        ((b.x1, b.y1), (b.x0, b.y1)),
        ((b.x0, b.y1), (b.x0, b.y0)),
    ];
    let cross = |a: (f64, f64), c: (f64, f64), d: (f64, f64)| {
        (c.0 - a.0) * (d.1 - a.1) - (c.1 - a.1) * (d.0 - a.0)
    };
    edges.iter().any(|(e0, e1)| {
        let d1 = cross(*e0, *e1, p);
        let d2 = cross(*e0, *e1, q);
        let d3 = cross(p, q, *e0);
        let d4 = cross(p, q, *e1);
        (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
    })
}

fn draw_legend(svg: &mut Svg, lb: &LegendBox) {
    let fs = lb.size;
    if lb.frame {
        let b = lb.bbox;
        let r = 0.2 * fs;
        let _ = write!(
            svg.out,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{r}\" ry=\"{r}\" fill=\"#ffffff\" fill-opacity=\"0.8\" stroke=\"#cccccc\" stroke-opacity=\"0.8\" stroke-width=\"1\"/>",
            n(svg.x(b.x0)),
            n(svg.y(b.y1)),
            n(b.w()),
            n(b.h()),
            r = n(r)
        );
    }
    if let Some((x, y, t)) = &lb.title {
        let p = Placed {
            bbox: lb.bbox,
            origin: (*x, *y),
        };
        svg.text(&p, t, fs, Rgba::BLACK, 0.0);
    }
    let hlen = 2.0 * fs;
    for (x, y, label, handle) in &lb.rows {
        let (x, y) = (*x, *y);
        match handle {
            Handle::Line(line) | Handle::ErrorBar(line) => {
                if line.ls != LineStyle::None && line.lw > 0.0 {
                    let d = svg.path(&[(x, y), (x + hlen, y)]);
                    let _ = write!(
                        svg.out,
                        "<path d=\"{d}\" fill=\"none\"{}/>",
                        Svg::stroke(line.color, line.alpha, line.lw, line.ls, "square")
                    );
                }
                if let Handle::ErrorBar(_) = handle {
                    let h = 0.35 * fs;
                    svg.line(
                        x + hlen / 2.0,
                        y - h,
                        x + hlen / 2.0,
                        y + h,
                        line.color,
                        line.lw,
                        "butt",
                    );
                }
                if let Some(m) = line.marker {
                    markers(
                        svg,
                        &[(x + hlen / 2.0, y)],
                        m,
                        line.ms,
                        line.mfc,
                        line.mec,
                        line.mew,
                        line.alpha,
                    );
                }
            }
            Handle::Scatter(s) => {
                let size = s.sizes.first().copied().unwrap_or(36.0).sqrt();
                let face = s.colors.first().copied().unwrap_or(Rgba::BLACK);
                let p = (svg.x(x + hlen / 2.0), svg.y(y));
                let _ = write!(
                    svg.out,
                    "<path transform=\"translate({} {})\" d=\"{}\"{}{}/>",
                    n(p.0),
                    n(p.1),
                    marker_path(s.marker, size),
                    Svg::paint(face, s.alpha, "fill"),
                    Svg::stroke(
                        s.edge.unwrap_or(face),
                        s.alpha,
                        s.lw,
                        LineStyle::Solid,
                        "butt"
                    )
                );
            }
            Handle::Patch(face, edge, alpha) => {
                let hh = 0.7 * fs;
                let b = Bbox {
                    x0: x,
                    y0: y - hh / 2.0,
                    x1: x + hlen,
                    y1: y + hh / 2.0,
                };
                svg.rect(b, *face, *alpha, edge.map(|e| (e, 1.0)));
            }
        }
        let e = extent(label, fs);
        let p = place(
            &e,
            x + hlen + 0.8 * fs,
            y,
            HAlign::Left,
            VAlign::Center,
            0.0,
        );
        svg.text(&p, label, fs, Rgba::BLACK, 0.0);
    }
}

// ------------------------------------------------------------ figure

/// The figure as an SVG document and its size in points; `tight`: cropped
/// to what is drawn (`bbox_inches="tight"`).
pub(crate) fn figure_svg(
    fig: &FigureData,
    rc: &RcParams,
    tight: bool,
    transparent: bool,
) -> (String, f64, f64) {
    let fl: FigureLayout = layout(fig, rc);
    let axes: Vec<std::cell::Ref<'_, AxesData>> = fig.axes.iter().map(|a| a.borrow()).collect();
    let legends: Vec<Option<LegendBox>> = axes
        .iter()
        .zip(&fl.axes)
        .map(|(ax, (l, _))| {
            ax.legend
                .as_ref()
                .and_then(|spec| layout_legend(ax, l, spec, rc))
        })
        .collect();
    let (fw, fh) = (fig.size.0 * 72.0, fig.size.1 * 72.0);
    let crop = if tight {
        let lb: Vec<Bbox> = legends.iter().flatten().map(|l| l.bbox).collect();
        tight_figure_bbox(fig, &fl, &lb, rc)
    } else {
        Bbox {
            x0: 0.0,
            y0: 0.0,
            x1: fw,
            y1: fh,
        }
    };
    let (w, h) = (crop.w(), crop.h());
    let mut svg = Svg {
        out: String::with_capacity(32 * 1024),
        h,
        dx: crop.x0,
        dy: crop.y0,
        ids: 0,
    };
    let _ = write!(
        svg.out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}pt\" height=\"{h}pt\" viewBox=\"0 0 {w} {h}\" version=\"1.1\">",
        w = n(w),
        h = n(h)
    );
    if !transparent {
        let _ = write!(
            svg.out,
            "<rect width=\"{}\" height=\"{}\" fill=\"#ffffff\"/>",
            n(w),
            n(h)
        );
    }
    for ((ax, (l, d)), legend) in axes.iter().zip(&fl.axes).zip(&legends) {
        draw_axes(&mut svg, ax, l, d, legend.as_ref(), rc, transparent);
    }
    if let Some((p, t, s)) = suptitle_place(fig, rc) {
        svg.text(&p, &t, s, Rgba::BLACK, 0.0);
    }
    svg.out.push_str("</svg>");
    (svg.out, w, h)
}

fn draw_axes(
    svg: &mut Svg,
    ax: &AxesData,
    l: &AxesLayout,
    d: &Decorations,
    legend: Option<&LegendBox>,
    rc: &RcParams,
    transparent: bool,
) {
    let r = l.rect;
    let clip = svg.id("clip");
    let _ = write!(
        svg.out,
        "<defs><clipPath id=\"{clip}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs>",
        n(svg.x(r.x0)),
        n(svg.y(r.y1)),
        n(r.w()),
        n(r.h())
    );
    if !ax.axis_off && !transparent {
        svg.rect(r, Rgba::WHITE, None, None);
    }
    // Drawing order by z-order (stable): the axis sits at 1.5.
    let mut order: Vec<(f64, usize)> = ax
        .artists
        .iter()
        .enumerate()
        .map(|(i, a)| (a.zorder(), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut axis_drawn = ax.axis_off;
    let mut spines_drawn = ax.axis_off;
    for (z, i) in order {
        if !axis_drawn && z > 1.5 {
            draw_axis(svg, ax, l, d, &clip);
            axis_drawn = true;
        }
        if !spines_drawn && z > 2.5 {
            draw_spines(svg, r, rc);
            spines_drawn = true;
        }
        let a = &ax.artists[i];
        if let Artist::Text(_) = a {
            draw_artist(svg, l, a);
        } else {
            let _ = write!(svg.out, "<g clip-path=\"url(#{clip})\">");
            draw_artist(svg, l, a);
            svg.out.push_str("</g>");
        }
    }
    if !axis_drawn {
        draw_axis(svg, ax, l, d, &clip);
    }
    if !spines_drawn {
        draw_spines(svg, r, rc);
    }
    if let Some((p, t, s)) = &d.title {
        svg.text(p, t, *s, Rgba::BLACK, 0.0);
    }
    if let Some(lb) = legend {
        draw_legend(svg, lb);
    }
}

fn draw_spines(svg: &mut Svg, r: Bbox, rc: &RcParams) {
    svg.line(r.x0, r.y0, r.x1, r.y0, Rgba::BLACK, 0.8, "square");
    svg.line(r.x0, r.y0, r.x0, r.y1, Rgba::BLACK, 0.8, "square");
    if rc.spine_top {
        svg.line(r.x0, r.y1, r.x1, r.y1, Rgba::BLACK, 0.8, "square");
    }
    if rc.spine_right {
        svg.line(r.x1, r.y0, r.x1, r.y1, Rgba::BLACK, 0.8, "square");
    }
}
