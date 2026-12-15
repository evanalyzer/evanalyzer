//! # api
//!
//! The plotting calls shared by `plt.*` (on the current axes) and
//! `ax.*`: their signatures (one per call, so the static check and the
//! run refuse the same unknown keywords) and what each records.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::colors::{self, Rgba};
use super::model::{
    Artist, AxesData, AxisSpec, Coords, HAlign, Handle, LegendSpec, Line, LineStyle, Marker, Poly,
    RcParams, Rect, Scale, Scatter, Segments, Text, VAlign,
};
use crate::host::{Args, CallCtx, NativeError, ParamKind, ParamSpec, Signature};
use crate::pandas::{Col, ndarray_value, series_of};
use crate::stdlib::str_value;
use crate::value::{ExcKind, Value};

// ------------------------------------------------------------ binding

#[derive(Clone, Copy)]
pub(crate) enum P {
    /// Positional or keyword, required.
    Req,
    /// Positional or keyword, optional.
    Opt,
    /// `*args`.
    Var,
}

const LINE_KW: &[&str] = &[
    "color",
    "c",
    "linewidth",
    "lw",
    "linestyle",
    "ls",
    "marker",
    "markersize",
    "ms",
    "markerfacecolor",
    "mfc",
    "markeredgecolor",
    "mec",
    "markeredgewidth",
    "mew",
    "alpha",
    "label",
    "zorder",
];

/// A call's parameters: its own and groups of keyword-only ones.
pub(crate) fn signature(own: &[(&str, P)], groups: &[&[&str]]) -> Signature {
    let mut params: Vec<ParamSpec> = own
        .iter()
        .map(|(n, k)| match k {
            P::Req => ParamSpec::required(n),
            P::Opt => ParamSpec::optional(n, "None"),
            P::Var => ParamSpec {
                kind: ParamKind::VarArgs,
                ..ParamSpec::required(n)
            },
        })
        .collect();
    for g in groups {
        for n in *g {
            if !params.iter().any(|p| &*p.name == *n) {
                params.push(ParamSpec::keyword(n, "None"));
            }
        }
    }
    Signature::new(params)
}

/// The arguments of a call by name (`None` given counts as not given).
pub(crate) struct Bound {
    names: Vec<String>,
    vals: Vec<Option<Value>>,
}

impl Bound {
    pub(crate) fn new(args: Args, sig: &Signature, fname: &str) -> Result<Bound, NativeError> {
        let vals = args.bind(sig, fname)?;
        Ok(Bound {
            names: sig.params.iter().map(|p| p.name.to_string()).collect(),
            vals,
        })
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        let i = self.names.iter().position(|n| n == name)?;
        self.vals[i].as_ref().filter(|v| !matches!(v, Value::None))
    }

    /// The first of `names` given (aliases like `linewidth` / `lw`).
    pub(crate) fn any(&self, names: &[&str]) -> Option<&Value> {
        names.iter().find_map(|n| self.get(n))
    }

    pub(crate) fn f64(&self, names: &[&str]) -> Result<Option<f64>, NativeError> {
        match self.any(names) {
            None => Ok(None),
            Some(v) => v.as_f64().map(Some).ok_or_else(|| {
                NativeError::type_error(format!(
                    "{} must be a number, not {}",
                    names[0],
                    v.type_name()
                ))
            }),
        }
    }

    pub(crate) fn text(&self, names: &[&str]) -> Result<Option<String>, NativeError> {
        match self.any(names) {
            None => Ok(None),
            Some(v) => Ok(Some(crate::format::to_str(v))),
        }
    }

    pub(crate) fn color(&self, names: &[&str]) -> Result<Option<Rgba>, NativeError> {
        self.any(names).map(colors::parse).transpose()
    }

    pub(crate) fn flag(&self, name: &str, default: bool) -> bool {
        self.get(name).map_or(default, Value::truthy)
    }

    /// `*args` as a list.
    pub(crate) fn rest(&self, name: &str) -> Vec<Value> {
        match self.get(name) {
            Some(Value::Tuple(t)) => t.to_vec(),
            _ => Vec::new(),
        }
    }
}

fn refuse(what: &str) -> NativeError {
    NativeError::new(
        ExcKind::NotImplementedError,
        format!("{what} is not in the matplotlib subset of internal scripts"),
    )
}

// ------------------------------------------------------------ data

/// The values of a data argument.
pub(crate) fn values(ctx: &mut CallCtx<'_>, v: &Value) -> Result<Vec<Value>, NativeError> {
    if crate::pandas::frame_of(v).is_some() {
        return Err(NativeError::type_error(
            "a DataFrame cannot be plotted directly - pass its columns (df[\"x\"])",
        ));
    }
    match v {
        Value::Int(_) | Value::Float(_) | Value::Bool(_) => Ok(vec![v.clone()]),
        Value::Str(_) => Err(NativeError::type_error(
            "expected numbers, got a single text",
        )),
        other => ctx.collect(other),
    }
}

/// Numbers of a data argument on `axis` (texts become categories).
pub(crate) fn numbers(
    ctx: &mut CallCtx<'_>,
    v: &Value,
    axis: &mut AxisSpec,
) -> Result<Vec<f64>, NativeError> {
    let vals = values(ctx, v)?;
    convert(vals, axis)
}

fn convert(vals: Vec<Value>, axis: &mut AxisSpec) -> Result<Vec<f64>, NativeError> {
    if !vals.is_empty() && vals.iter().all(|x| matches!(x, Value::Str(_))) {
        return Ok(vals
            .iter()
            .map(|x| {
                let s = x.as_str().unwrap_or("").to_string();
                match axis.categories.iter().position(|c| *c == s) {
                    Some(i) => i as f64,
                    None => {
                        axis.categories.push(s);
                        (axis.categories.len() - 1) as f64
                    }
                }
            })
            .collect());
    }
    vals.iter()
        .map(|x| match x {
            Value::None => Ok(f64::NAN),
            Value::Bool(b) => Ok(f64::from(u8::from(*b))),
            other => other.as_f64().ok_or_else(|| {
                NativeError::type_error(format!(
                    "cannot plot a value of type '{}'",
                    other.type_name()
                ))
            }),
        })
        .collect()
}

/// Plain numbers (no categories).
fn floats(ctx: &mut CallCtx<'_>, v: &Value) -> Result<Vec<f64>, NativeError> {
    let mut dummy = AxisSpec::new_plain();
    let out = numbers(ctx, v, &mut dummy)?;
    if !dummy.categories.is_empty() {
        return Err(NativeError::type_error("expected numbers, got texts"));
    }
    Ok(out)
}

impl AxisSpec {
    fn new_plain() -> AxisSpec {
        AxesData::new(super::model::Place::Rect([0.0; 4]), &RcParams::default()).x
    }
}

fn broadcast(v: Vec<f64>, n: usize, what: &str) -> Result<Vec<f64>, NativeError> {
    match v.len() {
        1 => Ok(vec![v[0]; n]),
        m if m == n => Ok(v),
        m => Err(NativeError::value_error(format!(
            "{what} has {m} values, but there are {n} data points"
        ))),
    }
}

// ------------------------------------------------------------ style

struct Fmt {
    color: Option<Rgba>,
    ls: Option<LineStyle>,
    marker: Option<Marker>,
}

/// A format string like `"ro--"`.
fn parse_fmt(s: &str) -> Result<Fmt, NativeError> {
    let mut f = Fmt {
        color: None,
        ls: None,
        marker: None,
    };
    let mut rest = s;
    let bad = || NativeError::value_error(format!("'{s}' is not a valid format string"));
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("--").or_else(|| rest.strip_prefix("-.")) {
            f.ls = Some(LineStyle::parse(&rest[..2]).ok_or_else(bad)?);
            rest = r;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        if c == 'C' && rest.len() > 1 && rest.as_bytes()[1].is_ascii_digit() {
            f.color = colors::parse_text(&rest[..2]);
            rest = &rest[2..];
            continue;
        }
        let one = &rest[..c.len_utf8()];
        if c == '-' || c == ':' {
            f.ls = Some(LineStyle::parse(one).ok_or_else(bad)?);
        } else if let Some(col) = colors::letter(c) {
            if f.color.is_some() {
                return Err(bad());
            }
            f.color = Some(col);
        } else if let Some(m) = Marker::parse(one) {
            f.marker = Some(m);
        } else {
            return Err(bad());
        }
        rest = &rest[c.len_utf8()..];
    }
    Ok(f)
}

/// A line's style from a format string and the keywords; the colour
/// cycle moves on only when no colour is given.
fn line_style(
    ax: &mut AxesData,
    rc: &RcParams,
    fmt: Option<&str>,
    b: &Bound,
) -> Result<Line, NativeError> {
    let f = match fmt {
        Some(s) => parse_fmt(s)?,
        None => Fmt {
            color: None,
            ls: None,
            marker: None,
        },
    };
    let color = match b.color(&["color", "c"])?.or(f.color) {
        Some(c) => c,
        None => ax.next_line_color(),
    };
    let marker =
        match b.text(&["marker"])? {
            Some(m) if m.is_empty() || m == "None" || m == "none" => None,
            Some(m) => Some(Marker::parse(&m).ok_or_else(|| {
                NativeError::value_error(format!("Unrecognized marker style '{m}'"))
            })?),
            None => f.marker,
        };
    let ls = match b.text(&["linestyle", "ls"])? {
        Some(s) => LineStyle::parse(&s).ok_or_else(|| {
            NativeError::value_error(format!("'{s}' is not a valid value for ls"))
        })?,
        None => f.ls.unwrap_or(if f.marker.is_some() && fmt.is_some() {
            LineStyle::None
        } else {
            LineStyle::Solid
        }),
    };
    Ok(Line {
        x: Vec::new(),
        y: Vec::new(),
        xcoords: Coords::Data,
        ycoords: Coords::Data,
        color,
        lw: b.f64(&["linewidth", "lw"])?.unwrap_or(rc.line_width),
        ls,
        marker,
        ms: b.f64(&["markersize", "ms"])?.unwrap_or(rc.marker_size),
        mfc: b.color(&["markerfacecolor", "mfc"])?.unwrap_or(color),
        mec: b.color(&["markeredgecolor", "mec"])?.unwrap_or(color),
        mew: b.f64(&["markeredgewidth", "mew"])?.unwrap_or(1.0),
        alpha: b.f64(&["alpha"])?,
        label: b.text(&["label"])?,
        zorder: b.f64(&["zorder"])?.unwrap_or(2.0),
    })
}

fn add_line(ax: &mut AxesData, line: Line) {
    let entry = line.label.clone().map(|l| (l, Handle::Line(line.clone())));
    ax.add(Artist::Line(line), entry);
}

/// What drawing calls return: an artist the subset does not edit.
pub(crate) fn artist_value(kind: &str) -> Value {
    Value::Object(std::rc::Rc::new(super::objects::ArtistObj(
        kind.to_string(),
    )))
}

// ------------------------------------------------------------ calls

pub(crate) fn plot_sig() -> Signature {
    signature(&[("args", P::Var)], &[LINE_KW])
}

/// `plot(y)`, `plot(x, y)`, `plot(x, y, fmt)`, several groups.
pub(crate) fn plot(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let args = b.rest("args");
    let mut i = 0;
    let mut out = Vec::new();
    while i < args.len() {
        let mut group: Vec<&Value> = Vec::new();
        while i < args.len() && !matches!(args[i], Value::Str(_)) && group.len() < 2 {
            group.push(&args[i]);
            i += 1;
        }
        let fmt = match args.get(i) {
            Some(Value::Str(s)) => {
                i += 1;
                Some(s.to_string())
            }
            _ => None,
        };
        let (x, y) = match group.as_slice() {
            [y] => {
                let yv = numbers(ctx, y, &mut ax.y)?;
                let x = match series_of(y) {
                    Some(s) => convert(s.index.all(), &mut ax.x)?,
                    None => (0..yv.len()).map(|k| k as f64).collect(),
                };
                (x, yv)
            }
            [x, y] => (numbers(ctx, x, &mut ax.x)?, numbers(ctx, y, &mut ax.y)?),
            _ => {
                return Err(NativeError::type_error(
                    "plot() needs data: plot(y) or plot(x, y[, fmt])",
                ));
            }
        };
        if x.len() != y.len() {
            return Err(NativeError::value_error(format!(
                "x and y must have same first dimension, but have shapes ({},) and ({},)",
                x.len(),
                y.len()
            )));
        }
        let mut line = line_style(ax, rc, fmt.as_deref(), b)?;
        line.x = x;
        line.y = y;
        add_line(ax, line);
        out.push(artist_value("Line2D"));
    }
    Ok(Value::list(out))
}

pub(crate) fn scatter_sig() -> Signature {
    signature(
        &[
            ("x", P::Req),
            ("y", P::Req),
            ("s", P::Opt),
            ("c", P::Opt),
            ("marker", P::Opt),
        ],
        &[&[
            "color",
            "alpha",
            "linewidths",
            "edgecolors",
            "edgecolor",
            "label",
            "zorder",
            "cmap",
        ]],
    )
}

pub(crate) fn scatter(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let mut x = numbers(ctx, b.get("x").unwrap_or(&Value::None), &mut ax.x)?;
    let mut y = numbers(ctx, b.get("y").unwrap_or(&Value::None), &mut ax.y)?;
    if x.len() != y.len() {
        return Err(NativeError::value_error("x and y must be the same size"));
    }
    // A point without one of its values isn't there at all - its other value
    // doesn't widen the axes.
    for (x, y) in x.iter_mut().zip(&mut y) {
        if !x.is_finite() || !y.is_finite() {
            (*x, *y) = (f64::NAN, f64::NAN);
        }
    }
    let n = x.len();
    let sizes = match b.get("s") {
        Some(s) => broadcast(floats(ctx, s)?, n.max(1), "s")?,
        None => vec![rc.marker_size * rc.marker_size],
    };
    if b.get("cmap").is_some() {
        return Err(refuse("Coloured by value (cmap)"));
    }
    let colors: Vec<Rgba> = match b.any(&["c", "color"]) {
        None => vec![ax.next_patch_color()],
        Some(v) if colors::is_color(v) => vec![colors::parse(v)?],
        Some(v) => {
            let vals = values(ctx, v)?;
            if vals
                .iter()
                .all(|x| matches!(x, Value::Str(_)) || matches!(x, Value::Tuple(_)))
            {
                vals.iter().map(colors::parse).collect::<Result<_, _>>()?
            } else {
                return Err(refuse("Coloured by value (c with numbers, a colormap)"));
            }
        }
    };
    if colors.len() != 1 && colors.len() != n {
        return Err(NativeError::value_error(format!(
            "'c' has {} colours for {n} points",
            colors.len()
        )));
    }
    let marker = match b.text(&["marker"])? {
        Some(m) => Marker::parse(&m)
            .ok_or_else(|| NativeError::value_error(format!("Unrecognized marker style '{m}'")))?,
        None => Marker::Circle,
    };
    let edge = match b.any(&["edgecolors", "edgecolor"]) {
        None => None,
        Some(Value::Str(s)) if &**s == "face" => None,
        Some(v) => Some(colors::parse(v)?),
    };
    let s = Scatter {
        x,
        y,
        sizes,
        colors,
        edge,
        lw: b.f64(&["linewidths"])?.unwrap_or(rc.line_width),
        marker,
        alpha: b.f64(&["alpha"])?,
        label: b.text(&["label"])?,
        zorder: b.f64(&["zorder"])?.unwrap_or(1.0),
    };
    let entry = s.label.clone().map(|l| (l, Handle::Scatter(s.clone())));
    ax.add(Artist::Scatter(s), entry);
    Ok(artist_value("PathCollection"))
}

pub(crate) fn bar_sig(horizontal: bool) -> Signature {
    let own: &[(&str, P)] = if horizontal {
        &[
            ("y", P::Req),
            ("width", P::Req),
            ("height", P::Opt),
            ("left", P::Opt),
        ]
    } else {
        &[
            ("x", P::Req),
            ("height", P::Req),
            ("width", P::Opt),
            ("bottom", P::Opt),
        ]
    };
    signature(
        own,
        &[&[
            "align",
            "color",
            "edgecolor",
            "linewidth",
            "tick_label",
            "label",
            "alpha",
            "yerr",
            "xerr",
            "ecolor",
            "capsize",
            "zorder",
        ]],
    )
}

pub(crate) fn bar(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
    horizontal: bool,
) -> Result<Value, NativeError> {
    let (pos_name, len_name, thick_name, base_name) = if horizontal {
        ("y", "width", "height", "left")
    } else {
        ("x", "height", "width", "bottom")
    };
    let (pos_axis, len_axis) = if horizontal {
        (&mut ax.y, &mut ax.x)
    } else {
        (&mut ax.x, &mut ax.y)
    };
    let pos = numbers(ctx, b.get(pos_name).unwrap_or(&Value::None), pos_axis)?;
    let n = pos.len();
    let lens = broadcast(
        numbers(ctx, b.get(len_name).unwrap_or(&Value::None), len_axis)?,
        n,
        len_name,
    )?;
    let thick = match b.get(thick_name) {
        Some(v) => broadcast(floats(ctx, v)?, n, thick_name)?,
        None => vec![0.8; n],
    };
    let base = match b.get(base_name) {
        Some(v) => broadcast(floats(ctx, v)?, n, base_name)?,
        None => vec![0.0; n],
    };
    let align_edge = match b.text(&["align"])?.as_deref() {
        None | Some("center") => false,
        Some("edge") => true,
        Some(o) => {
            return Err(NativeError::value_error(format!(
                "align must be 'center' or 'edge', not '{o}'"
            )));
        }
    };
    let colors: Vec<Rgba> = match b.get("color") {
        None => vec![ax.next_patch_color()],
        Some(v) if colors::is_color(v) => vec![colors::parse(v)?],
        Some(v) => values(ctx, v)?
            .iter()
            .map(colors::parse)
            .collect::<Result<_, _>>()?,
    };
    let edge = b.color(&["edgecolor"])?;
    let lw = b
        .f64(&["linewidth"])?
        .unwrap_or(if edge.is_some() { 1.0 } else { 0.0 });
    let alpha = b.f64(&["alpha"])?;
    let zorder = b.f64(&["zorder"])?.unwrap_or(1.0);
    for (k, p) in pos.iter().enumerate() {
        let start = if align_edge { *p } else { p - thick[k] / 2.0 };
        let (x, y, w, h) = if horizontal {
            (base[k], start, lens[k], thick[k])
        } else {
            (start, base[k], thick[k], lens[k])
        };
        let r = Rect {
            x,
            y,
            w,
            h,
            face: colors[k % colors.len()],
            edge,
            lw,
            alpha,
            zorder,
        };
        ax.add(Artist::Rect(r), None);
    }
    let sticky = if horizontal {
        &mut ax.x.sticky
    } else {
        &mut ax.y.sticky
    };
    sticky.extend(base.iter().copied());
    if let Some(labels) = b.get("tick_label") {
        let labels: Vec<String> = values(ctx, labels)?
            .iter()
            .map(crate::format::to_str)
            .collect();
        let axis = if horizontal { &mut ax.y } else { &mut ax.x };
        axis.ticks = Some(pos.clone());
        axis.ticklabels = Some(broadcast_text(labels, n)?);
    }
    if let Some(label) = b.text(&["label"])?
        && !label.starts_with('_')
    {
        ax.containers.push((
            label,
            Handle::Patch(colors[0], edge.filter(|_| lw > 0.0), alpha),
        ));
    }
    // Error bars (black, like matplotlib's bar).
    for (err_name, along_x) in [("xerr", true), ("yerr", false)] {
        let Some(err) = b.get(err_name) else {
            continue;
        };
        let ends: Vec<f64> = base.iter().zip(&lens).map(|(b0, l)| b0 + l).collect();
        // In the middle of the bar, also with align="edge".
        let mid: Vec<f64> = pos
            .iter()
            .zip(&thick)
            .map(|(p, t)| if align_edge { p + t / 2.0 } else { *p })
            .collect();
        let (lo, hi) = err_pairs(ctx, err, n)?;
        let color = b.color(&["ecolor"])?.unwrap_or(Rgba::BLACK);
        let capsize = b.f64(&["capsize"])?.unwrap_or(0.0);
        let (xs, ys) = if horizontal { (ends, mid) } else { (mid, ends) };
        add_error_bars(
            ax,
            &xs,
            &ys,
            &lo,
            &hi,
            along_x,
            color,
            rc.line_width,
            capsize,
            1.0,
            2.0,
        );
    }
    Ok(artist_value("BarContainer"))
}

fn broadcast_text(v: Vec<String>, n: usize) -> Result<Vec<String>, NativeError> {
    match v.len() {
        1 => Ok(vec![v[0].clone(); n]),
        m if m == n => Ok(v),
        m => Err(NativeError::value_error(format!(
            "tick_label has {m} labels for {n} bars"
        ))),
    }
}

/// Error sizes: one value, one per point, or `[lower, upper]` lists.
fn err_pairs(
    ctx: &mut CallCtx<'_>,
    v: &Value,
    n: usize,
) -> Result<(Vec<f64>, Vec<f64>), NativeError> {
    let vals = values(ctx, v)?;
    let nested = vals.len() == 2
        && vals
            .iter()
            .all(|x| matches!(x, Value::List(_) | Value::Tuple(_)) || series_of(x).is_some());
    let (lo, hi) = if nested {
        (
            broadcast(floats(ctx, &vals[0])?, n, "error")?,
            broadcast(floats(ctx, &vals[1])?, n, "error")?,
        )
    } else {
        let e = broadcast(convert(vals, &mut AxisSpec::new_plain())?, n, "error")?;
        (e.clone(), e)
    };
    if lo.iter().chain(&hi).any(|x| *x < 0.0) {
        return Err(NativeError::value_error(
            "'yerr' must not contain negative values",
        ));
    }
    Ok((lo, hi))
}

#[allow(clippy::too_many_arguments)]
fn add_error_bars(
    ax: &mut AxesData,
    xs: &[f64],
    ys: &[f64],
    lo: &[f64],
    hi: &[f64],
    horizontal: bool,
    color: Rgba,
    lw: f64,
    capsize: f64,
    cap_width: f64,
    zorder: f64,
) {
    let segs: Vec<[(f64, f64); 2]> = xs
        .iter()
        .zip(ys)
        .enumerate()
        .map(|(k, (x, y))| {
            if horizontal {
                [(x - lo[k], *y), (x + hi[k], *y)]
            } else {
                [(*x, y - lo[k]), (*x, y + hi[k])]
            }
        })
        .collect();
    ax.add(
        Artist::Segments(Segments {
            segs: segs.clone(),
            color,
            lw,
            alpha: None,
            zorder,
        }),
        None,
    );
    if capsize > 0.0 {
        let marker = if horizontal {
            Marker::VLine
        } else {
            Marker::HLine
        };
        for end in 0..2 {
            let (cx, cy): (Vec<f64>, Vec<f64>) = segs.iter().map(|s| s[end]).unzip();
            let cap = Line {
                x: cx,
                y: cy,
                xcoords: Coords::Data,
                ycoords: Coords::Data,
                color,
                lw,
                ls: LineStyle::None,
                marker: Some(marker),
                ms: 2.0 * capsize,
                mfc: color,
                mec: color,
                mew: cap_width,
                alpha: None,
                label: None,
                zorder,
            };
            ax.add(Artist::Line(cap), None);
        }
    }
}

pub(crate) fn errorbar_sig() -> Signature {
    signature(
        &[
            ("x", P::Req),
            ("y", P::Req),
            ("yerr", P::Opt),
            ("xerr", P::Opt),
            ("fmt", P::Opt),
        ],
        &[&["ecolor", "elinewidth", "capsize", "capthick"], LINE_KW],
    )
}

pub(crate) fn errorbar(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let x = numbers(ctx, b.get("x").unwrap_or(&Value::None), &mut ax.x)?;
    let y = numbers(ctx, b.get("y").unwrap_or(&Value::None), &mut ax.y)?;
    if x.len() != y.len() {
        return Err(NativeError::value_error(
            "x and y must have the same length",
        ));
    }
    let fmt = b.text(&["fmt"])?.unwrap_or_default();
    let none = fmt.eq_ignore_ascii_case("none");
    let cycle = ax.line_cycle;
    let mut line = line_style(
        ax,
        rc,
        if none || fmt.is_empty() {
            None
        } else {
            Some(&fmt)
        },
        b,
    )?;
    if none {
        // No line drawn: the next one gets this colour.
        ax.line_cycle = cycle;
    }
    line.x = x.clone();
    line.y = y.clone();
    line.zorder = b.f64(&["zorder"])?.unwrap_or(2.0) + 0.1;
    let label = line.label.take();
    let ecolor = b.color(&["ecolor"])?.unwrap_or(line.color);
    let elw = b.f64(&["elinewidth"])?.unwrap_or(line.lw);
    let capsize = b.f64(&["capsize"])?.unwrap_or(0.0);
    let capthick = b.f64(&["capthick"])?.unwrap_or(1.0);
    let n = x.len();
    let line_z = line.zorder;
    if !none {
        ax.add(Artist::Line(line.clone()), None);
    }
    for (err_name, along_x) in [("xerr", true), ("yerr", false)] {
        let Some(e) = b.get(err_name) else {
            continue;
        };
        let (lo, hi) = err_pairs(ctx, e, n)?;
        add_error_bars(
            ax,
            &x,
            &y,
            &lo,
            &hi,
            along_x,
            ecolor,
            elw,
            capsize,
            capthick,
            line_z - 0.1,
        );
    }
    if let Some(l) = label
        && !l.starts_with('_')
    {
        let mut h = line.clone();
        if none {
            h.ls = LineStyle::None;
            h.marker = None;
        }
        h.color = ecolor;
        ax.containers.push((l, Handle::ErrorBar(h)));
    }
    Ok(artist_value("ErrorbarContainer"))
}

pub(crate) fn hist_sig() -> Signature {
    signature(
        &[
            ("x", P::Req),
            ("bins", P::Opt),
            ("range", P::Opt),
            ("density", P::Opt),
        ],
        &[&[
            "histtype",
            "alpha",
            "color",
            "label",
            "edgecolor",
            "linewidth",
            "zorder",
            "rwidth",
        ]],
    )
}

/// numpy's `histogram`: equal bins from the range (last bin closed).
pub(crate) fn histogram(
    data: &[f64],
    bins: &Value,
    range: Option<(f64, f64)>,
    ctx: &mut CallCtx<'_>,
) -> Result<(Vec<f64>, Vec<f64>), NativeError> {
    let finite: Vec<f64> = data.iter().copied().filter(|v| v.is_finite()).collect();
    let edges: Vec<f64> = match bins {
        Value::None | Value::Int(_) => {
            let k = bins.as_int().unwrap_or(10);
            if k < 1 {
                return Err(NativeError::value_error(
                    "`bins` must be positive, when an integer",
                ));
            }
            if k > 100_000 {
                return Err(NativeError::value_error("too many `bins` (at most 100000)"));
            }
            let (mut lo, mut hi) = range.unwrap_or_else(|| {
                if finite.is_empty() {
                    (0.0, 1.0)
                } else {
                    (
                        finite.iter().copied().fold(f64::INFINITY, f64::min),
                        finite.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    )
                }
            });
            if lo == hi {
                lo -= 0.5;
                hi += 0.5;
            }
            let step = (hi - lo) / k as f64;
            let mut e: Vec<f64> = (0..=k).map(|i| i as f64 * step + lo).collect();
            e[k as usize] = hi;
            e
        }
        v => floats(ctx, v)?,
    };
    if edges.len() < 2 || edges.windows(2).any(|w| w[1] < w[0]) {
        return Err(NativeError::value_error(
            "`bins` must increase monotonically, when an array",
        ));
    }
    let nb = edges.len() - 1;
    let mut counts = vec![0.0; nb];
    let (lo, hi) = (edges[0], edges[nb]);
    for v in &finite {
        if *v < lo || *v > hi {
            continue;
        }
        // The bin by search (numpy's searchsorted 'right', last edge in the last bin).
        let mut i = edges.partition_point(|e| e <= v).saturating_sub(1);
        if i >= nb {
            i = nb - 1;
        }
        counts[i] += 1.0;
    }
    Ok((counts, edges))
}

/// matplotlib's step outline of a histogram: up and down every bin edge
/// from 0, then back along 0; "step" keeps the first `2 * edges` points
/// (open), "stepfilled" all but the last (closed).
fn step_outline(edges: &[f64], counts: &[f64], fill: bool) -> Vec<(f64, f64)> {
    let nb = edges.len();
    let len = 4 * nb - 3;
    let (mut x, mut y) = (vec![0.0; len], vec![0.0; len]);
    for k in 0..nb {
        x[2 * k] = edges[k];
    }
    for k in 0..nb - 1 {
        x[2 * k + 1] = edges[k];
    }
    for k in 0..2 * nb - 2 {
        x[2 * nb - 1 + k] = x[2 * nb - 2 - k];
    }
    for (k, c) in counts.iter().enumerate() {
        y[2 * k + 1] = *c;
        y[2 * k + 2] = *c;
    }
    let keep = if fill { len - 1 } else { 2 * nb };
    x.into_iter().zip(y).take(keep).collect()
}

pub(crate) fn hist(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    _rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let x = b.get("x").cloned().unwrap_or(Value::None);
    let items = values(ctx, &x)?;
    if items
        .iter()
        .any(|v| matches!(v, Value::List(_) | Value::Tuple(_)) || series_of(v).is_some())
    {
        return Err(refuse("Several datasets in one hist() call"));
    }
    let data = floats(ctx, &x)?;
    let range = match b.get("range") {
        Some(r) => {
            let v = floats(ctx, r)?;
            if v.len() != 2 {
                return Err(NativeError::value_error("range must be (min, max)"));
            }
            Some((v[0], v[1]))
        }
        None => None,
    };
    let bins = b.get("bins").cloned().unwrap_or(Value::None);
    let (mut counts, edges) = histogram(&data, &bins, range, ctx)?;
    if b.flag("density", false) {
        let total: f64 = counts.iter().sum();
        for (c, w) in counts.iter_mut().zip(edges.windows(2)) {
            *c /= total * (w[1] - w[0]);
        }
    }
    // hist takes its colour from the line cycle, as matplotlib does.
    let color = match b.get("color") {
        Some(c) => colors::parse(c)?,
        None => ax.next_line_color(),
    };
    let alpha = b.f64(&["alpha"])?;
    let edge = b.color(&["edgecolor"])?;
    let lw = b
        .f64(&["linewidth"])?
        .unwrap_or(if edge.is_some() { 1.0 } else { 0.0 });
    let zorder = b.f64(&["zorder"])?.unwrap_or(1.0);
    let rwidth = b.f64(&["rwidth"])?.unwrap_or(1.0);
    let label = b.text(&["label"])?;
    let histtype = b.text(&["histtype"])?;
    match histtype.as_deref() {
        None | Some("bar") => {
            for (k, c) in counts.iter().enumerate() {
                let w = (edges[k + 1] - edges[k]) * rwidth;
                let x = edges[k] + (edges[k + 1] - edges[k] - w) / 2.0;
                let r = Rect {
                    x,
                    y: 0.0,
                    w,
                    h: *c,
                    face: color,
                    edge,
                    lw,
                    alpha,
                    zorder,
                };
                let entry = if k == 0 {
                    label
                        .clone()
                        .map(|l| (l, Handle::Patch(color, edge.filter(|_| lw > 0.0), alpha)))
                } else {
                    None
                };
                ax.add(Artist::Rect(r), entry);
            }
        }
        Some(t @ ("step" | "stepfilled")) => {
            let fill = t == "stepfilled";
            let p = Poly {
                patch: true,
                points: step_outline(&edges, &counts, fill),
                face: if fill { color } else { Rgba::NONE },
                edge: if fill {
                    edge.map(|e| (e, lw))
                } else {
                    Some((edge.unwrap_or(color), b.f64(&["linewidth"])?.unwrap_or(1.0)))
                },
                closed: fill,
                alpha,
                label: label.clone(),
                // matplotlib draws the outline at a line's zorder.
                zorder: b.f64(&["zorder"])?.unwrap_or(if fill { 1.0 } else { 2.0 }),
            };
            let handle = if fill {
                Handle::Patch(color, edge.filter(|_| lw > 0.0), alpha)
            } else {
                Handle::Patch(Rgba::NONE, Some(color), alpha)
            };
            ax.add(Artist::Poly(p), label.map(|l| (l, handle)));
        }
        Some(o) => {
            return Err(NativeError::value_error(format!(
                "histtype '{o}' is not one of bar, step, stepfilled"
            )));
        }
    }
    ax.y.sticky.push(0.0);
    Ok(Value::tuple(vec![
        ndarray_value(Col::Float(counts)),
        ndarray_value(Col::Float(edges)),
        artist_value("BarContainer"),
    ]))
}

pub(crate) fn boxplot_sig() -> Signature {
    signature(
        &[("x", P::Req)],
        &[&[
            "labels",
            "tick_labels",
            "widths",
            "positions",
            "showfliers",
            "vert",
            "whis",
            "patch_artist",
        ]],
    )
}

/// numpy's linear percentile.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return f64::NAN;
    }
    let pos = q / 100.0 * (n - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    let t = pos - lo as f64;
    let (a, b) = (sorted[lo], sorted[hi]);
    if t >= 0.5 {
        b - (b - a) * (1.0 - t)
    } else {
        a + (b - a) * t
    }
}

pub(crate) fn boxplot(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    _rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    if b.flag("patch_artist", false) {
        return Err(refuse("boxplot(patch_artist=True)"));
    }
    let x = b.get("x").cloned().unwrap_or(Value::None);
    let items = values(ctx, &x)?;
    let nested = items.iter().any(|v| {
        matches!(v, Value::List(_) | Value::Tuple(_) | Value::Range(_))
            || series_of(v).is_some()
            || matches!(v, Value::Object(_))
    });
    let datasets: Vec<Vec<f64>> = if nested {
        items
            .iter()
            .map(|v| floats(ctx, v))
            .collect::<Result<_, _>>()?
    } else {
        vec![floats(ctx, &x)?]
    };
    let n = datasets.len();
    let vert = b.get("vert").is_none_or(Value::truthy);
    let positions = match b.get("positions") {
        Some(p) => broadcast(floats(ctx, p)?, n, "positions")?,
        None => (1..=n).map(|i| i as f64).collect(),
    };
    let widths = match b.get("widths") {
        Some(w) => broadcast(floats(ctx, w)?, n, "widths")?,
        None => {
            let span = positions.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - positions.iter().copied().fold(f64::INFINITY, f64::min);
            vec![(0.15 * span).clamp(0.15, 0.5); n]
        }
    };
    let whis = b.f64(&["whis"])?.unwrap_or(1.5);
    let showfliers = b.flag("showfliers", true);
    let mk = |xs: Vec<f64>, ys: Vec<f64>, color: Rgba, marker: Option<Marker>| -> Line {
        let (x, y) = if vert { (xs, ys) } else { (ys, xs) };
        Line {
            x,
            y,
            xcoords: Coords::Data,
            ycoords: Coords::Data,
            color,
            lw: 1.0,
            ls: if marker.is_some() {
                LineStyle::None
            } else {
                LineStyle::Solid
            },
            marker,
            ms: 6.0,
            mfc: Rgba::NONE,
            mec: Rgba::BLACK,
            mew: 1.0,
            alpha: None,
            label: None,
            zorder: 2.0,
        }
    };
    for (k, d) in datasets.iter().enumerate() {
        let mut v: Vec<f64> = d.iter().copied().filter(|x| x.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        let (q1, med, q3) = (
            percentile(&v, 25.0),
            percentile(&v, 50.0),
            percentile(&v, 75.0),
        );
        let iqr = q3 - q1;
        let (lo_lim, hi_lim) = (q1 - whis * iqr, q3 + whis * iqr);
        let whislo = v
            .iter()
            .copied()
            .filter(|x| *x >= lo_lim)
            .fold(f64::INFINITY, f64::min);
        let whislo = if whislo.is_finite() {
            whislo.min(q1)
        } else {
            q1
        };
        let whishi = v
            .iter()
            .copied()
            .filter(|x| *x <= hi_lim)
            .fold(f64::NEG_INFINITY, f64::max);
        let whishi = if whishi.is_finite() {
            whishi.max(q3)
        } else {
            q3
        };
        // In the data's order, first those below the box.
        let given = || d.iter().copied().filter(|x| x.is_finite());
        let fliers: Vec<f64> = given()
            .filter(|x| *x < whislo)
            .chain(given().filter(|x| *x > whishi))
            .collect();
        let (pos, w) = (positions[k], widths[k]);
        let (bl, br) = (pos - w * 0.5, pos + w * 0.5);
        let cap = 0.5 * w;
        let (cl, cr) = (pos - cap * 0.5, pos + cap * 0.5);
        let black = Rgba::BLACK;
        // matplotlib's order: box, whiskers, caps, median, fliers.
        ax.add(
            Artist::Line(mk(
                vec![bl, br, br, bl, bl],
                vec![q1, q1, q3, q3, q1],
                black,
                None,
            )),
            None,
        );
        ax.add(
            Artist::Line(mk(vec![pos, pos], vec![q1, whislo], black, None)),
            None,
        );
        ax.add(
            Artist::Line(mk(vec![pos, pos], vec![q3, whishi], black, None)),
            None,
        );
        ax.add(
            Artist::Line(mk(vec![cl, cr], vec![whislo, whislo], black, None)),
            None,
        );
        ax.add(
            Artist::Line(mk(vec![cl, cr], vec![whishi, whishi], black, None)),
            None,
        );
        ax.add(
            Artist::Line(mk(vec![bl, br], vec![med, med], colors::cycle(1), None)),
            None,
        );
        if showfliers {
            ax.add(
                Artist::Line(mk(
                    vec![pos; fliers.len()],
                    fliers,
                    black,
                    Some(Marker::Circle),
                )),
                None,
            );
        }
    }
    let lo = positions.iter().copied().fold(f64::INFINITY, f64::min) - 0.5;
    let hi = positions.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 0.5;
    let labels: Vec<String> = match b.any(&["tick_labels", "labels"]) {
        Some(l) => values(ctx, l)?.iter().map(crate::format::to_str).collect(),
        None => positions
            .iter()
            .map(|p| {
                if p.fract() == 0.0 {
                    format!("{}", *p as i64)
                } else {
                    format!("{p}")
                }
            })
            .collect(),
    };
    let axis = if vert { &mut ax.x } else { &mut ax.y };
    axis.extra = Some(match axis.extra {
        Some((a, b0)) => (a.min(lo), b0.max(hi)),
        None => (lo, hi),
    });
    axis.sticky
        .extend(positions.iter().flat_map(|p| [p - 0.5, p + 0.5]));
    axis.ticks = Some(positions);
    axis.ticklabels = Some(broadcast_text(labels, n)?);
    let mut d = crate::value::Dict::default();
    for key in ["whiskers", "caps", "boxes", "medians", "fliers", "means"] {
        d.insert(
            crate::value::Key::Str(key.into()),
            str_value(key),
            Value::list(Vec::new()),
        );
    }
    Ok(Value::dict(d))
}

pub(crate) fn fill_between_sig() -> Signature {
    signature(
        &[("x", P::Req), ("y1", P::Req), ("y2", P::Opt)],
        &[&["alpha", "color", "facecolor", "label", "zorder"]],
    )
}

pub(crate) fn fill_between(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    _rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let x = numbers(ctx, b.get("x").unwrap_or(&Value::None), &mut ax.x)?;
    let n = x.len();
    let y1 = broadcast(floats(ctx, b.get("y1").unwrap_or(&Value::None))?, n, "y1")?;
    let y2 = match b.get("y2") {
        Some(v) => broadcast(floats(ctx, v)?, n, "y2")?,
        None => vec![0.0; n],
    };
    let face = match b.color(&["color", "facecolor"])? {
        Some(c) => c,
        None => ax.next_patch_color(),
    };
    // matplotlib's polygon: start on y2, along y1, end on y2, back along y2.
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(2 * n + 2);
    if n > 0 {
        pts.push((x[0], y2[0]));
        pts.extend(x.iter().zip(&y1).map(|(a, b)| (*a, *b)));
        pts.push((x[n - 1], y2[n - 1]));
        pts.extend(x.iter().zip(&y2).rev().map(|(a, b)| (*a, *b)));
    }
    let p = Poly {
        patch: false,
        points: pts,
        face,
        edge: None,
        closed: true,
        alpha: b.f64(&["alpha"])?,
        label: b.text(&["label"])?,
        zorder: b.f64(&["zorder"])?.unwrap_or(1.0),
    };
    let entry = p
        .label
        .clone()
        .map(|l| (l, Handle::Patch(face, None, p.alpha)));
    ax.add(Artist::Poly(p), entry);
    Ok(artist_value("PolyCollection"))
}

pub(crate) fn axline_sig(vertical: bool) -> Signature {
    let own: &[(&str, P)] = if vertical {
        &[("x", P::Opt), ("ymin", P::Opt), ("ymax", P::Opt)]
    } else {
        &[("y", P::Opt), ("xmin", P::Opt), ("xmax", P::Opt)]
    };
    signature(own, &[LINE_KW])
}

pub(crate) fn axline(
    _ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
    vertical: bool,
) -> Result<Value, NativeError> {
    let (v, a, z) = if vertical {
        ("x", "ymin", "ymax")
    } else {
        ("y", "xmin", "xmax")
    };
    let at = b.f64(&[v])?.unwrap_or(0.0);
    let from = b.f64(&[a])?.unwrap_or(0.0);
    let to = b.f64(&[z])?.unwrap_or(1.0);
    let mut line = line_style(ax, rc, None, b)?;
    if b.color(&["color", "c"])?.is_none() {
        // axhline does not take the next cycle colour: it is 'C0'.
        ax.line_cycle -= 1;
        line.color = colors::cycle(0);
        line.mfc = line.color;
        line.mec = line.color;
    }
    if vertical {
        line.x = vec![at, at];
        line.y = vec![from, to];
        line.ycoords = Coords::Axes;
    } else {
        line.x = vec![from, to];
        line.y = vec![at, at];
        line.xcoords = Coords::Axes;
    }
    add_line(ax, line);
    Ok(artist_value("Line2D"))
}

pub(crate) fn text_sig() -> Signature {
    signature(
        &[("x", P::Req), ("y", P::Req), ("s", P::Req)],
        &[&[
            "fontsize",
            "size",
            "color",
            "c",
            "ha",
            "va",
            "horizontalalignment",
            "verticalalignment",
            "transform",
            "rotation",
            "zorder",
        ]],
    )
}

pub(crate) fn halign(s: &str) -> Result<HAlign, NativeError> {
    Ok(match s {
        "left" => HAlign::Left,
        "center" | "centre" => HAlign::Center,
        "right" => HAlign::Right,
        o => {
            return Err(NativeError::value_error(format!(
                "'{o}' is not a valid value for horizontalalignment"
            )));
        }
    })
}

pub(crate) fn valign(s: &str) -> Result<VAlign, NativeError> {
    Ok(match s {
        "top" => VAlign::Top,
        "center" | "centre" => VAlign::Center,
        "bottom" => VAlign::Bottom,
        "baseline" => VAlign::Baseline,
        "center_baseline" => VAlign::CenterBaseline,
        o => {
            return Err(NativeError::value_error(format!(
                "'{o}' is not a valid value for verticalalignment"
            )));
        }
    })
}

pub(crate) fn font_size(v: Option<&Value>, rc: &RcParams) -> Result<Option<f64>, NativeError> {
    match v {
        None => Ok(None),
        Some(Value::Str(s)) => super::model::size_name(s)
            .map(|f| Some(f * rc.font_size))
            .ok_or_else(|| NativeError::value_error(format!("'{s}' is not a valid font size"))),
        Some(v) => v
            .as_f64()
            .map(Some)
            .ok_or_else(|| NativeError::type_error("fontsize must be a number or a size name")),
    }
}

pub(crate) fn text(
    _ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let coords = match b.get("transform") {
        None => Coords::Data,
        Some(Value::Object(o)) if o.type_name() == "Transform" => Coords::Axes,
        Some(_) => return Err(refuse("This transform")),
    };
    let t = Text {
        x: b.f64(&["x"])?.unwrap_or(0.0),
        y: b.f64(&["y"])?.unwrap_or(0.0),
        coords,
        text: b.text(&["s"])?.unwrap_or_default(),
        size: font_size(b.any(&["fontsize", "size"]), rc)?.unwrap_or(rc.font_size),
        color: b.color(&["color", "c"])?.unwrap_or(Rgba::BLACK),
        ha: halign(
            &b.text(&["ha", "horizontalalignment"])?
                .unwrap_or_else(|| "left".into()),
        )?,
        va: valign(
            &b.text(&["va", "verticalalignment"])?
                .unwrap_or_else(|| "baseline".into()),
        )?,
        rotation: b.f64(&["rotation"])?.unwrap_or(0.0),
        zorder: b.f64(&["zorder"])?.unwrap_or(3.0),
    };
    ax.add(Artist::Text(t), None);
    Ok(artist_value("Text"))
}

pub(crate) fn legend_sig() -> Signature {
    signature(
        &[("args", P::Var)],
        &[&["loc", "title", "fontsize", "frameon", "ncol", "ncols"]],
    )
}

const LOCS: [&str; 11] = [
    "best",
    "upper right",
    "upper left",
    "lower left",
    "lower right",
    "right",
    "center left",
    "center right",
    "lower center",
    "upper center",
    "center",
];

pub(crate) fn legend(
    ctx: &mut CallCtx<'_>,
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let args = b.rest("args");
    let labels = match args.as_slice() {
        [] => None,
        [l] => Some(values(ctx, l)?.iter().map(crate::format::to_str).collect()),
        _ => return Err(refuse("legend(handles, labels)")),
    };
    let loc = match b.get("loc") {
        None => 0,
        Some(Value::Int(i)) if (0..=10).contains(i) => *i as u8,
        Some(Value::Str(s)) => LOCS.iter().position(|l| *l == &**s).ok_or_else(|| {
            NativeError::value_error(format!(
                "'{s}' is not a valid value for loc; supported values are {}",
                LOCS.map(|l| format!("'{l}'")).join(", ")
            ))
        })? as u8,
        Some(_) => return Err(refuse("A legend placed by coordinates")),
    };
    ax.legend = Some(LegendSpec {
        loc,
        title: b.text(&["title"])?,
        size: font_size(b.get("fontsize"), rc)?,
        frame: b.flag("frameon", true),
        ncols: b
            .f64(&["ncols", "ncol"])?
            .map_or(1, |v| v.max(1.0) as usize),
        labels,
    });
    if super::render::legend_entries(ax).is_empty() {
        // matplotlib warns "No artists with labels found to put in legend."
        let line = ctx.line();
        ctx.host_dyn().warn("No artists with labels found to put in legend.  Note that artists whose label start with an underscore are ignored when legend() is called with no argument.", line);
    }
    Ok(artist_value("Legend"))
}

// ------------------------------------------------------------ setters

pub(crate) fn lim_sig(a: &str, b: &str) -> Signature {
    signature(&[(a, P::Opt), (b, P::Opt)], &[])
}

/// `set_xlim(1, 5)`, `set_xlim((1, 5))`, `set_xlim(left=1)`.
pub(crate) fn set_lim(
    ctx: &mut CallCtx<'_>,
    axis: &mut AxisSpec,
    b: &Bound,
    a: &str,
    z: &str,
) -> Result<Value, NativeError> {
    let (lo, hi) = match b.get(a) {
        Some(v @ (Value::Tuple(_) | Value::List(_))) => {
            let v = floats(ctx, v)?;
            if v.len() != 2 {
                return Err(NativeError::value_error("limits must be (low, high)"));
            }
            (Some(v[0]), Some(v[1]))
        }
        _ => (b.f64(&[a])?, b.f64(&[z])?),
    };
    if lo.is_some() {
        axis.lim.0 = lo;
    }
    if hi.is_some() {
        axis.lim.1 = hi;
    }
    if let (Some(l), Some(h)) = (axis.lim.0, axis.lim.1)
        && l > h
    {
        // set_xlim(5, 1) shows the axis turned round.
        axis.lim = (Some(h), Some(l));
        axis.inverted = !axis.inverted;
    }
    Ok(Value::tuple(vec![
        Value::Float(axis.lim.0.unwrap_or(f64::NAN)),
        Value::Float(axis.lim.1.unwrap_or(f64::NAN)),
    ]))
}

pub(crate) fn scale_sig() -> Signature {
    signature(&[("value", P::Req)], &[])
}

pub(crate) fn set_scale(axis: &mut AxisSpec, b: &Bound) -> Result<Value, NativeError> {
    axis.scale = match b.text(&["value"])?.as_deref() {
        Some("linear") => Scale::Linear,
        Some("log") => Scale::Log,
        Some(o) => return Err(refuse(&format!("The '{o}' scale"))),
        None => Scale::Linear,
    };
    Ok(Value::None)
}

pub(crate) fn ticks_sig() -> Signature {
    signature(
        &[("ticks", P::Opt), ("labels", P::Opt)],
        &[&["rotation", "fontsize", "minor"]],
    )
}

pub(crate) fn set_ticks(
    ctx: &mut CallCtx<'_>,
    axis: &mut AxisSpec,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    if b.flag("minor", false) {
        return Err(refuse("Minor ticks"));
    }
    if let Some(t) = b.get("ticks") {
        axis.ticks = Some(floats(ctx, t)?);
        axis.ticklabels = None;
    }
    if let Some(l) = b.get("labels") {
        let labels: Vec<String> = values(ctx, l)?.iter().map(crate::format::to_str).collect();
        if let Some(t) = &axis.ticks
            && t.len() != labels.len()
        {
            return Err(NativeError::value_error(format!(
                "The number of FixedLocator locations ({}), usually from a call to set_ticks, does not match the number of labels ({}).",
                t.len(),
                labels.len()
            )));
        }
        axis.ticklabels = Some(labels);
    }
    if let Some(r) = b.f64(&["rotation"])? {
        axis.label_rotation = r;
    }
    if let Some(s) = font_size(b.get("fontsize"), rc)? {
        axis.label_size = Some(s);
    }
    Ok(Value::None)
}

pub(crate) fn ticklabels_sig() -> Signature {
    signature(&[("labels", P::Req)], &[&["rotation", "fontsize"]])
}

pub(crate) fn grid_sig() -> Signature {
    signature(&[("visible", P::Opt)], &[&["axis", "which"]])
}

pub(crate) fn grid(ax: &mut AxesData, b: &Bound) -> Result<Value, NativeError> {
    let on = b.get("visible").is_none_or(Value::truthy);
    match b.text(&["axis"])?.as_deref() {
        None | Some("both") => {
            ax.x.grid = on;
            ax.y.grid = on;
        }
        Some("x") => ax.x.grid = on,
        Some("y") => ax.y.grid = on,
        Some(o) => {
            return Err(NativeError::value_error(format!(
                "axis must be 'x', 'y' or 'both', not '{o}'"
            )));
        }
    }
    if let Some(w) = b.text(&["which"])?
        && w != "major"
    {
        return Err(refuse("A grid on minor ticks"));
    }
    Ok(Value::None)
}

pub(crate) fn tick_params_sig() -> Signature {
    signature(&[], &[&["axis", "labelsize", "labelrotation", "rotation"]])
}

pub(crate) fn tick_params(
    ax: &mut AxesData,
    rc: &RcParams,
    b: &Bound,
) -> Result<Value, NativeError> {
    let size = font_size(b.get("labelsize"), rc)?;
    let rot = b.f64(&["labelrotation", "rotation"])?;
    let which = b.text(&["axis"])?.unwrap_or_else(|| "both".into());
    for (name, axis) in [("x", &mut ax.x), ("y", &mut ax.y)] {
        if which == "both" || which == name {
            if let Some(s) = size {
                axis.label_size = Some(s);
            }
            if let Some(r) = rot {
                axis.label_rotation = r;
            }
        }
    }
    Ok(Value::None)
}
