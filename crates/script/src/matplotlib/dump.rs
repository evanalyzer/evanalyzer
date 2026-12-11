//! # dump
//!
//! The recorded figure as text for the conformance suite (R23: plots are
//! compared by their figure model, not by pixels): per axes the title,
//! labels, limits, scales, visible ticks with their labels, the lines,
//! patches and collections in matplotlib's order and the legend. The
//! script `tests/conformance_matplotlib/figdump.py` prints the same from
//! a real matplotlib figure.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::layout::layout;
use super::model::{Artist, FigureData, Handle, RcParams};
use super::render::legend_entries;
use crate::value::Value;
use std::fmt::Write;

/// Python's `'%.6g' % v`.
fn g(v: f64) -> String {
    crate::format::percent_format("%.6g", &Value::Float(v)).unwrap_or_else(|_| v.to_string())
}

fn list(v: &[f64]) -> String {
    format!(
        "[{}]",
        v.iter().map(|x| g(*x)).collect::<Vec<_>>().join(", ")
    )
}

fn label(l: &Option<String>) -> String {
    match l {
        Some(t) if !t.starts_with('_') => crate::format::repr(&Value::Str(t.as_str().into())),
        _ => "None".into(),
    }
}

pub(crate) fn dump(fig: &FigureData, rc: &RcParams) -> String {
    let fl = layout(fig, rc);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "figure {}x{} dpi={} axes={}",
        g(fig.size.0),
        g(fig.size.1),
        g(fig.dpi),
        fig.axes.len()
    );
    if let Some((t, _)) = &fig.suptitle {
        let _ = writeln!(
            out,
            "suptitle {}",
            crate::format::repr(&Value::Str(t.as_str().into()))
        );
    }
    for (i, (a, (l, _))) in fig.axes.iter().zip(&fl.axes).enumerate() {
        let ax = a.borrow();
        let s = |t: &Option<(String, Option<f64>)>| {
            crate::format::repr(&Value::Str(t.as_ref().map_or("", |t| t.0.as_str()).into()))
        };
        let _ = writeln!(out, "axes {i}");
        // Position as figure fractions, to 3 decimals (text extents differ by
        // hinting in the last digits).
        let (fw, fh) = (fig.size.0 * 72.0, fig.size.1 * 72.0);
        let _ = writeln!(
            out,
            "  pos {:.3} {:.3} {:.3} {:.3}",
            l.rect.x0 / fw,
            l.rect.y0 / fh,
            l.rect.w() / fw,
            l.rect.h() / fh
        );
        let _ = writeln!(out, "  title {}", s(&ax.title));
        let _ = writeln!(out, "  xlabel {} ylabel {}", s(&ax.x.label), s(&ax.y.label));
        let _ = writeln!(
            out,
            "  xlim {} {} {}",
            g(l.x.lim.0),
            g(l.x.lim.1),
            if ax.x.scale == super::model::Scale::Log {
                "log"
            } else {
                "linear"
            }
        );
        let _ = writeln!(
            out,
            "  ylim {} {} {}",
            g(l.y.lim.0),
            g(l.y.lim.1),
            if ax.y.scale == super::model::Scale::Log {
                "log"
            } else {
                "linear"
            }
        );
        for (name, axis) in [("xticks", &l.x), ("yticks", &l.y)] {
            let ticks: Vec<String> = axis
                .major
                .iter()
                .map(|(v, t)| {
                    format!(
                        "{}:{}",
                        g(*v),
                        crate::format::repr(&Value::Str(t.as_text().as_str().into()))
                    )
                })
                .collect();
            let _ = writeln!(out, "  {name} {}", ticks.join(" "));
        }
        // matplotlib's lists: lines, patches, collections, texts.
        for a in &ax.artists {
            if let Artist::Line(line) = a {
                let _ = writeln!(
                    out,
                    "  line color={} ls={} marker={} lw={} label={} x={} y={}",
                    line.color.to_hex(),
                    line.ls.code(),
                    line.marker.map_or("None", |m| m.code()),
                    g(line.lw),
                    label(&line.label),
                    list(&line.x),
                    list(&line.y)
                );
            }
        }
        for a in &ax.artists {
            match a {
                Artist::Rect(r) => {
                    let _ = writeln!(
                        out,
                        "  rect color={} x={} y={} w={} h={}",
                        r.face.with_alpha(r.alpha).to_hex(),
                        g(r.x),
                        g(r.y),
                        g(r.w),
                        g(r.h)
                    );
                }
                Artist::Poly(p) if p.patch => {
                    let _ = writeln!(
                        out,
                        "  polygon color={} n={}",
                        p.face.or_else(p.edge.map(|e| e.0)).to_hex(),
                        p.points.len() + usize::from(p.closed)
                    );
                }
                _ => {}
            }
        }
        for a in &ax.artists {
            match a {
                Artist::Scatter(sc) => {
                    let pts: Vec<String> =
                        sc.x.iter()
                            .zip(&sc.y)
                            .map(|(x, y)| format!("({}, {})", g(*x), g(*y)))
                            .collect();
                    let _ = writeln!(
                        out,
                        "  scatter color={} label={} offsets=[{}]",
                        sc.colors[0].to_hex(),
                        label(&sc.label),
                        pts.join(", ")
                    );
                }
                // n counts the closing vertex, as matplotlib's path does.
                Artist::Poly(p) if !p.patch => {
                    let _ = writeln!(
                        out,
                        "  fill color={} label={} n={}",
                        p.face.to_hex(),
                        label(&p.label),
                        p.points.len() + 1
                    );
                }
                Artist::Segments(sg) => {
                    let _ = writeln!(
                        out,
                        "  segments color={} n={}",
                        sg.color.to_hex(),
                        sg.segs.len()
                    );
                }
                _ => {}
            }
        }
        for a in &ax.artists {
            if let Artist::Text(t) = a {
                let _ = writeln!(
                    out,
                    "  text {} at {} {}",
                    crate::format::repr(&Value::Str(t.text.as_str().into())),
                    g(t.x),
                    g(t.y)
                );
            }
        }
        if ax.legend.is_some() {
            let labels: Vec<String> = legend_entries(&ax)
                .iter()
                .map(|(l, h)| {
                    let kind = match h {
                        Handle::Line(_) => "line",
                        Handle::Scatter(_) => "scatter",
                        Handle::Patch(..) => "patch",
                        Handle::ErrorBar(_) => "errorbar",
                    };
                    format!(
                        "{}:{kind}",
                        crate::format::repr(&Value::Str(l.as_str().into()))
                    )
                })
                .collect();
            let _ = writeln!(out, "  legend {}", labels.join(" "));
        }
    }
    out
}
