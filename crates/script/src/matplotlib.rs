//! # matplotlib
//!
//! The matplotlib subset for export scripts: `matplotlib.pyplot`'s
//! state calls and the `Figure` / `Axes` objects - `plot` (format
//! strings), `scatter`, `bar` / `barh`, `hist`, `boxplot`, `errorbar`,
//! `fill_between`, `axhline` / `axvline`, `text`, `legend`, titles,
//! labels, limits, ticks, log scales, grid, `tight_layout` and
//! `savefig` (`.svg`, and `.png` through the host's renderer). A figure
//! is recorded and laid out only when it is saved, looking like real
//! matplotlib (Q5: its colour cycle, sizes, margins, tick placement and
//! DejaVu Sans). Keywords outside the subset are refused, never ignored.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

mod api;
mod colors;
#[cfg(test)]
mod dump;
mod glyphs;
mod layout;
mod model;
mod objects;
mod render;
mod text;
mod ticks;

use crate::host::{Args, CallCtx, Doc, ModuleDef, Modules, NativeError};
use crate::value::{ExcKind, Value};
use api::{Bound, P, signature};
use model::{AxesRef, FigureRef, State, subplot};
use objects::{AxesArray, RcObj, StateRef, axes_value, current_axes, figure_call, figure_value};
pub(crate) use objects::{axes_signature, figure_signature};
use std::cell::RefCell;
use std::rc::Rc;

/// Plots one `subplots` makes at most.
const MAX_SUBPLOTS: usize = 10_000;

fn doc(summary: &str) -> Doc {
    Doc {
        summary: summary.to_string(),
        category: "matplotlib".to_string(),
        snippet: None,
    }
}

/// Registers `matplotlib` and `matplotlib.pyplot` (with their own state:
/// one per registration, so one per run).
pub fn register_matplotlib(modules: &mut Modules) {
    let state: StateRef = Rc::new(RefCell::new(State::default()));
    let mut mpl = ModuleDef::new("matplotlib");
    mpl.doc = "Plots like matplotlib (the subset of internal scripts).".into();
    mpl.constant("rcParams", Value::Object(Rc::new(RcObj(state.clone()))));
    mpl.constant("__version__", crate::stdlib::str_value("3.10.0"));
    mpl.function(
        "use",
        signature(&[("backend", P::Req)], &[&["force"]]),
        doc("Chooses a backend - does nothing: internal scripts only save figures."),
        |_, _| Ok(Value::None),
    );
    modules.register(mpl);
    modules.register(pyplot(state));
}

/// The figure model of a `Figure` as text (the conformance suite).
#[cfg(test)]
pub(crate) fn dump_value(v: &Value) -> Option<String> {
    let Value::Object(o) = v else { return None };
    let f = o.as_any().downcast_ref::<objects::FigureObj>()?;
    let rc = f.state.borrow().rc.clone();
    Some(dump::dump(&f.fig.borrow(), &rc))
}

fn gcf(state: &StateRef) -> FigureRef {
    state.borrow_mut().gcf()
}

fn gca(state: &StateRef) -> (FigureRef, AxesRef) {
    let fig = gcf(state);
    let ax = current_axes(state, &fig);
    (fig, ax)
}

/// Axes calls offered as `plt.<name>` under their pyplot name.
const AXES_CALLS: [(&str, &str, &str); 24] = [
    (
        "plot",
        "plot",
        "Lines and/or markers: plot(y), plot(x, y, 'ro--'), several groups.",
    ),
    (
        "scatter",
        "scatter",
        "Points with sizes (s, in points²) and colours (c).",
    ),
    (
        "bar",
        "bar",
        "Vertical bars at x with heights (bottom, width, yerr).",
    ),
    (
        "barh",
        "barh",
        "Horizontal bars at y with widths (left, height, xerr).",
    ),
    (
        "hist",
        "hist",
        "A histogram (bins, range, density); returns (counts, edges, bars).",
    ),
    (
        "boxplot",
        "boxplot",
        "Box plots (quartiles, 1.5 IQR whiskers, outliers) of one or several datasets.",
    ),
    (
        "errorbar",
        "errorbar",
        "Points or a line with error bars (yerr, xerr, capsize).",
    ),
    (
        "fill_between",
        "fill_between",
        "The area between two curves (or a curve and 0).",
    ),
    (
        "axhline",
        "axhline",
        "A horizontal line across the axes at y.",
    ),
    (
        "axvline",
        "axvline",
        "A vertical line across the axes at x.",
    ),
    (
        "text",
        "text",
        "Text at x, y (data, or transform=ax.transAxes for 0…1).",
    ),
    (
        "legend",
        "legend",
        "The legend of the labelled artists (loc, title, ncols).",
    ),
    ("title", "set_title", "The title of the current axes."),
    ("xlabel", "set_xlabel", "The x axis label."),
    ("ylabel", "set_ylabel", "The y axis label."),
    ("xscale", "set_xscale", "'linear' or 'log' x axis."),
    ("yscale", "set_yscale", "'linear' or 'log' y axis."),
    (
        "xticks",
        "set_xticks",
        "Fixed x ticks (and labels, rotation, fontsize).",
    ),
    (
        "yticks",
        "set_yticks",
        "Fixed y ticks (and labels, rotation, fontsize).",
    ),
    (
        "grid",
        "grid",
        "Grid lines on the major ticks (axis='x', 'y', 'both').",
    ),
    (
        "tick_params",
        "tick_params",
        "Tick label size and rotation.",
    ),
    (
        "axis",
        "axis",
        "axis('off') hides the axes, axis('on') shows them.",
    ),
    (
        "xlim",
        "set_xlim",
        "The x limits: xlim(left, right); xlim() gives them.",
    ),
    (
        "ylim",
        "set_ylim",
        "The y limits: ylim(bottom, top); ylim() gives them.",
    ),
];

fn pyplot(state: StateRef) -> ModuleDef {
    let mut m = ModuleDef::new("matplotlib.pyplot");
    m.doc = "Plots like matplotlib's pyplot (the subset of internal scripts).".into();
    for (py, method, summary) in AXES_CALLS {
        let st = state.clone();
        let sig = axes_signature(method).unwrap_or_else(|| signature(&[], &[]));
        m.function(py, sig, doc(summary), move |ctx, args| {
            let (fig, ax) = gca(&st);
            // xlim() / ylim() without arguments give the limits.
            if (py == "xlim" || py == "ylim")
                && args.positional.is_empty()
                && args.keywords.is_empty()
            {
                let getter = if py == "xlim" { "get_xlim" } else { "get_ylim" };
                return objects::axes_call(ctx, &st, &fig, &ax, getter, Args::default());
            }
            objects::axes_call(ctx, &st, &fig, &ax, method, args)
        });
    }
    m.constant("rcParams", Value::Object(Rc::new(RcObj(state.clone()))));
    let st = state.clone();
    m.function(
        "figure",
        signature(
            &[("num", P::Opt), ("figsize", P::Opt), ("dpi", P::Opt)],
            &[],
        ),
        doc("A new figure (figsize in inches, dpi) - or figure number num again."),
        move |ctx, args| {
            let b = Bound::new(
                args,
                &signature(
                    &[("num", P::Opt), ("figsize", P::Opt), ("dpi", P::Opt)],
                    &[],
                ),
                "figure",
            )?;
            let size = figsize(ctx, &b)?;
            let num = b.f64(&["num"])?.map(|v| v as i64);
            let fig = st.borrow_mut().new_figure(num, size, b.f64(&["dpi"])?);
            Ok(figure_value(&st, &fig))
        },
    );
    let st = state.clone();
    let sub_sig = || {
        signature(
            &[("nrows", P::Opt), ("ncols", P::Opt)],
            &[&["figsize", "dpi", "sharex", "sharey", "squeeze"]],
        )
    };
    m.function("subplots", sub_sig(), doc("A new figure and a grid of axes: fig, ax = plt.subplots() / fig, axs = plt.subplots(2, 2)."), move |ctx, args| {
        let b = Bound::new(args, &sub_sig(), "subplots")?;
        let rows = b.f64(&["nrows"])?.map_or(1, |v| v as usize).max(1);
        let cols = b.f64(&["ncols"])?.map_or(1, |v| v as usize).max(1);
        if rows.saturating_mul(cols) > MAX_SUBPLOTS {
            return Err(NativeError::value_error(format!(
                "at most {MAX_SUBPLOTS} plots fit in one figure"
            )));
        }
        let size = figsize(ctx, &b)?;
        let fig = st.borrow_mut().new_figure(None, size, b.f64(&["dpi"])?);
        let rc = st.borrow().rc.clone();
        let share = |name: &str| -> Result<u8, NativeError> {
            Ok(match b.get(name) {
                None | Some(Value::Bool(false)) => 0,
                Some(Value::Bool(true)) => 1,
                Some(Value::Str(s)) => match &**s {
                    "all" => 1,
                    "none" => 0,
                    "row" => 2,
                    "col" => 3,
                    o => return Err(NativeError::value_error(format!("sharex/sharey must be True, False, 'all', 'none', 'row' or 'col', not '{o}'"))),
                },
                Some(v) => return Err(NativeError::type_error(format!("sharex/sharey must be a bool or a text, not {}", v.type_name()))),
            })
        };
        let (sx, sy) = (share("sharex")?, share("sharey")?);
        let mut items = Vec::new();
        for i in 0..rows * cols {
            let ax = subplot(&fig, &rc, rows, cols, i, false);
            {
                let mut a = ax.borrow_mut();
                let (r, c) = (i / cols, i % cols);
                let group = |mode: u8| match mode {
                    1 => Some(0),
                    2 => Some(r),
                    3 => Some(c),
                    _ => None,
                };
                a.x.share = group(sx);
                a.y.share = group(sy);
                // Only the outer axes keep their tick labels.
                a.x.hide_labels = matches!(sx, 1 | 3) && r + 1 < rows;
                a.y.hide_labels = matches!(sy, 1 | 2) && c > 0;
            }
            items.push(axes_value(&st, &fig, &ax));
        }
        fig.borrow_mut().current = Some(0);
        let squeeze = b.flag("squeeze", true);
        let axes = if squeeze && rows * cols == 1 {
            items.remove(0)
        } else {
            let flat = squeeze && (rows == 1 || cols == 1);
            Value::Object(Rc::new(AxesArray { rows, cols, flat_shape: flat, items }))
        };
        Ok(Value::tuple(vec![figure_value(&st, &fig), axes]))
    });
    let st = state.clone();
    m.function("subplot", signature(&[("args", P::Var)], &[]), doc("The axes at (nrows, ncols, index) of the current figure: subplot(2, 1, 1) or subplot(211)."), move |_, args| {
        let b = Bound::new(args, &signature(&[("args", P::Var)], &[]), "subplot")?;
        let (r, c, i) = objects::subplot_spec(&b.rest("args"))?;
        let fig = gcf(&st);
        let rc = st.borrow().rc.clone();
        let ax = subplot(&fig, &rc, r, c, i, true);
        Ok(axes_value(&st, &fig, &ax))
    });
    let st = state.clone();
    m.function(
        "gca",
        signature(&[], &[]),
        doc("The current axes (made if there is none)."),
        move |_, _| {
            let (fig, ax) = gca(&st);
            Ok(axes_value(&st, &fig, &ax))
        },
    );
    let st = state.clone();
    m.function(
        "gcf",
        signature(&[], &[]),
        doc("The current figure (made if there is none)."),
        move |_, _| {
            let fig = gcf(&st);
            Ok(figure_value(&st, &fig))
        },
    );
    for (name, summary) in [
        (
            "savefig",
            "Saves the current figure: .png (dpi) or .svg; bbox_inches='tight' crops to what is drawn.",
        ),
        ("suptitle", "A title over all axes of the current figure."),
        (
            "tight_layout",
            "Lays the axes out so labels fit and do not overlap.",
        ),
        (
            "subplots_adjust",
            "The axes' margins and gaps (figure fractions).",
        ),
    ] {
        let st = state.clone();
        let sig = figure_signature(name).unwrap_or_else(|| signature(&[], &[]));
        m.function(name, sig, doc(summary), move |ctx, args| {
            let fig = gcf(&st);
            figure_call(ctx, &st, &fig, name, args)
        });
    }
    let st = state.clone();
    m.function(
        "close",
        signature(&[("fig", P::Opt)], &[]),
        doc("Closes the current figure, a figure, or 'all'."),
        move |_, args| {
            let b = Bound::new(args, &signature(&[("fig", P::Opt)], &[]), "close")?;
            let mut s = st.borrow_mut();
            match b.get("fig") {
                None => {
                    if let Some(f) = s.current.clone() {
                        s.close(&f);
                    }
                }
                Some(Value::Str(t)) if &**t == "all" => {
                    s.figures.clear();
                    s.current = None;
                }
                Some(Value::Object(o)) => {
                    if let Some(f) = o.as_any().downcast_ref::<objects::FigureObj>() {
                        let fig = f.fig.clone();
                        s.close(&fig);
                    }
                }
                Some(v) => {
                    let n = v.as_int().ok_or_else(|| {
                        NativeError::type_error("close() takes a figure, its number or 'all'")
                    })?;
                    if let Some(f) = s.figures.iter().find(|f| f.borrow().num == n).cloned() {
                        s.close(&f);
                    }
                }
            }
            Ok(Value::None)
        },
    );
    m.function(
        "show",
        signature(&[], &[&["block"]]),
        doc(
            "Shows the open figures in a Script chart and closes them. Does nothing in an \
             export script: save figures there with savefig().",
        ),
        move |ctx, _| {
            show(ctx, &state)?;
            Ok(Value::None)
        },
    );
    m
}

fn figsize(ctx: &mut CallCtx<'_>, b: &Bound) -> Result<Option<(f64, f64)>, NativeError> {
    match b.get("figsize") {
        None => Ok(None),
        Some(v) => {
            let v: Vec<f64> = api::values(ctx, v)?
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            if v.len() != 2 || v.iter().any(|x| *x <= 0.0) {
                return Err(NativeError::value_error(
                    "figsize must be (width, height) in inches",
                ));
            }
            Ok(Some((v[0], v[1])))
        }
    }
}

/// The most markers the figures of one `show()` may have: each is an element
/// of the SVG, the app would take seconds and gigabytes to draw them.
const MAX_SHOWN_MARKERS: usize = 200_000;

/// `plt.show()`: the open figures, by number, to the host and closed - if it
/// shows figures.
fn show(ctx: &mut CallCtx<'_>, state: &StateRef) -> Result<(), NativeError> {
    if !ctx.host_dyn().shows_figures() {
        return Ok(());
    }
    let mut figures = state.borrow().figures.clone();
    figures.sort_by_key(|f| f.borrow().num);
    let markers: usize = figures.iter().map(|f| f.borrow().markers()).sum();
    if markers > MAX_SHOWN_MARKERS {
        return Err(NativeError::value_error(format!(
            "{markers} points are too many to show (at most {MAX_SHOWN_MARKERS}): \
             draw a part of them, for example every 100th row (df.iloc[::100]), a box plot with showfliers=False"
        )));
    }
    let rc = state.borrow().rc.clone();
    for figure in figures {
        let shown = {
            let f = figure.borrow();
            let (svg, width, height) = render::figure_svg(&f, &rc, false, false);
            crate::host::Figure {
                svg,
                width,
                height,
                dpi: f.dpi,
            }
        };
        crate::memory::text(shown.svg.len());
        state.borrow_mut().close(&figure);
        ctx.host_dyn().show_figure(shown);
    }
    Ok(())
}

/// The most pixels a saved PNG may have (like the app's chart export).
const MAX_PNG_PIXELS: f64 = 64.0 * 1024.0 * 1024.0;

/// `savefig(fname, dpi, format, bbox_inches, pad_inches, transparent)`.
pub(crate) fn savefig(
    ctx: &mut CallCtx<'_>,
    rc: &model::RcParams,
    fig: &FigureRef,
    b: &Bound,
) -> Result<Value, NativeError> {
    let path = crate::stdlib::path::path_text(b.get("fname").unwrap_or(&Value::None))?;
    let format = match b.text(&["format"])? {
        Some(f) => f.to_ascii_lowercase(),
        None => path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_else(|| "png".into()),
    };
    let tight = match b.text(&["bbox_inches"])?.as_deref() {
        None => false,
        Some("tight") => true,
        Some(o) => {
            return Err(NativeError::value_error(format!(
                "bbox_inches must be None or 'tight' in internal scripts, not '{o}'"
            )));
        }
    };
    if b.get("pad_inches").is_some() {
        return Err(NativeError::new(
            ExcKind::NotImplementedError,
            "pad_inches is not in the matplotlib subset of internal scripts (the pad is 0.1 inch)",
        ));
    }
    let transparent = b.flag("transparent", false);
    let f = fig.borrow();
    let (svg, w_pt, h_pt) = render::figure_svg(&f, rc, tight, transparent);
    match format.as_str() {
        "svg" => ctx.host_dyn().write_file(&path, svg.as_bytes())?,
        "png" => {
            let dpi = match b.get("dpi") {
                Some(Value::Str(s)) if &**s == "figure" => f.dpi,
                Some(v) => v
                    .as_f64()
                    .ok_or_else(|| NativeError::type_error("dpi must be a number or 'figure'"))?,
                None => rc.savefig_dpi.unwrap_or(f.dpi),
            };
            let (w, h) = (
                (w_pt / 72.0 * dpi).round().max(1.0),
                (h_pt / 72.0 * dpi).round().max(1.0),
            );
            if w * h > MAX_PNG_PIXELS {
                return Err(NativeError::value_error(format!(
                    "{w} × {h} pixels is too large a picture: lower the dpi or the size"
                )));
            }
            let png = ctx.host_dyn().render_png(&svg, w as u32, h as u32, dpi)?;
            ctx.host_dyn().write_file(&path, &png)?;
        }
        other => {
            return Err(NativeError::value_error(format!(
                "Format '{other}' is not supported in internal scripts (supported formats: png, svg)"
            )));
        }
    }
    Ok(Value::None)
}
