//! # matplotlib tests
//!
//! The matplotlib subset: the recorded figure model (limits, ticks and
//! labels where matplotlib puts them), the refusals, and that `savefig`
//! writes SVG itself and hands PNG to the host.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-11
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::host::{Doc, ModuleDef, ParamSpec, Signature};
use crate::{
    Host, Modules, NativeError, RunOptions, StdlibOptions, compile, register_matplotlib,
    register_pandas, register_stdlib,
};
use std::any::Any;
use std::collections::BTreeMap;

#[derive(Default)]
struct PlotHost {
    out: String,
    files: BTreeMap<String, Vec<u8>>,
    /// (width, height, dpi) of every PNG asked for.
    pngs: Vec<(u32, u32, f64)>,
    warnings: Vec<String>,
}

impl Host for PlotHost {
    fn print(&mut self, text: &str, _line: u32) {
        self.out.push_str(text);
    }

    fn warn(&mut self, text: &str, _line: u32) {
        self.warnings.push(text.to_string());
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), NativeError> {
        self.files.insert(path.to_string(), data.to_vec());
        Ok(())
    }

    fn render_png(
        &mut self,
        _svg: &str,
        width: u32,
        height: u32,
        dpi: f64,
    ) -> Result<Vec<u8>, NativeError> {
        self.pngs.push((width, height, dpi));
        Ok(b"PNG".to_vec())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The modules with `figdump.dump(fig)` (the figure model as text).
pub(super) fn modules() -> Modules {
    let mut m = Modules::new();
    register_stdlib(
        &mut m,
        &StdlibOptions {
            argv: vec!["t.py".into()],
        },
    );
    register_pandas(&mut m);
    register_matplotlib(&mut m);
    let mut d = ModuleDef::new("figdump");
    d.function(
        "dump",
        Signature::new(vec![ParamSpec::required("fig")]),
        Doc::default(),
        |ctx, args| {
            let text = crate::matplotlib::dump_value(&args.positional[0])
                .ok_or_else(|| NativeError::type_error("dump() needs a Figure"))?;
            let line = ctx.line();
            ctx.host_dyn().print(&text, line);
            Ok(crate::Value::None)
        },
    );
    m.register(d);
    m
}

fn run_host(src: &str) -> PlotHost {
    let m = modules();
    let src = format!("import matplotlib.pyplot as plt\nimport figdump\n{src}");
    let p = compile(&src, &m).unwrap_or_else(|d| panic!("{d:?}"));
    let mut h = PlotHost::default();
    if let Err(e) = p.run(&mut h, &m, &RunOptions::default()) {
        panic!("{e}\noutput so far:\n{}", h.out);
    }
    h
}

fn run(src: &str) -> String {
    run_host(src).out
}

fn run_err(src: &str) -> String {
    let m = modules();
    let src = format!("import matplotlib.pyplot as plt\n{src}");
    match compile(&src, &m) {
        Ok(p) => {
            let mut h = PlotHost::default();
            p.run(&mut h, &m, &RunOptions::default())
                .expect_err("the script fails")
                .to_string()
        }
        Err(d) => d
            .iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join("; "),
    }
}

fn has(out: &str, lines: &[&str]) {
    for l in lines {
        assert!(
            out.lines().any(|x| x.trim() == *l),
            "missing line {l:?} in\n{out}"
        );
    }
}

#[test]
fn a_line_and_bars_get_matplotlib_margins_ticks_and_legend() {
    let out = run(r#"
fig, ax = plt.subplots()
ax.plot([1, 2, 3, 4], [1, 4, 9, 16], "o-", label="squares")
ax.bar([1, 2, 3], [3, 5, 2], label="bars")
ax.set_title("A title")
ax.set_xlabel("x")
ax.legend()
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "figure 6.4x4.8 dpi=100 axes=1",
            "title 'A title'",
            "xlim 0.43 4.17 linear",
            // Bars stick to 0: no margin below.
            "ylim 0 16.8 linear",
            "xticks 0.5:'0.5' 1:'1.0' 1.5:'1.5' 2:'2.0' 2.5:'2.5' 3:'3.0' 3.5:'3.5' 4:'4.0'",
            "yticks 0:'0' 2:'2' 4:'4' 6:'6' 8:'8' 10:'10' 12:'12' 14:'14' 16:'16'",
            "line color=#1f77b4 ls=- marker=o lw=1.5 label='squares' x=[1, 2, 3, 4] y=[1, 4, 9, 16]",
            // Bars have their own colour cycle, so they start at C0 too.
            "rect color=#1f77b4 x=0.6 y=0 w=0.8 h=3",
            "legend 'squares':line 'bars':patch",
        ],
    );
}

#[test]
fn log_axes_offsets_histograms_and_boxes_are_laid_out_like_matplotlib() {
    let out = run(r#"
fig, axs = plt.subplots(2, 2)
axs[0, 1].scatter([0.001, 0.002], [100000, 2000000])
axs[1, 0].hist([1, 2, 2, 3, 3, 3, 4], bins=3)
axs[1, 1].boxplot([[1, 2, 3, 4, 10], [2, 3, 4]])
axs[0, 0].set_yscale("log")
axs[0, 0].plot([1, 10, 100, 1000])
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "figure 6.4x4.8 dpi=100 axes=4",
            "ylim 0.707946 1412.54 log",
            "yticks 1:'$\\\\mathdefault{10^{0}}$' 10:'$\\\\mathdefault{10^{1}}$' 100:'$\\\\mathdefault{10^{2}}$' 1000:'$\\\\mathdefault{10^{3}}$'",
            "xticks 0.001:'0.00100' 0.00125:'0.00125' 0.0015:'0.00150' 0.00175:'0.00175' 0.002:'0.00200'",
            // The 1e6 goes into the offset text, the labels keep one digit.
            "yticks 500000:'0.5' 1e+06:'1.0' 1.5e+06:'1.5' 2e+06:'2.0'",
            "rect color=#1f77b4 x=3 y=0 w=1 h=4",
            "xlim 0.5 2.5 linear",
            // Box 0.15 wide, caps half of that, the whisker ends at the last value within 1.5 IQR.
            "line color=#000000 ls=- marker=None lw=1 label=None x=[0.925, 1.075, 1.075, 0.925, 0.925] y=[2, 2, 4, 4, 2]",
            "line color=#000000 ls=- marker=None lw=1 label=None x=[0.9625, 1.0375] y=[4, 4]",
            "line color=#ff7f0e ls=- marker=None lw=1 label=None x=[0.925, 1.075] y=[3, 3]",
            "line color=#000000 ls=None marker=o lw=1 label=None x=[1] y=[10]",
        ],
    );
}

#[test]
fn savefig_writes_svg_itself_and_asks_the_host_for_png() {
    let h = run_host(
        r#"
plt.plot([1, 2, 3])
plt.title("t")
plt.savefig("a.svg")
plt.savefig("b.png")
plt.savefig("c.png", dpi=200)
fig = plt.figure(figsize=(3, 2))
fig.savefig("d.png", dpi=50)
"#,
    );
    let svg = String::from_utf8(h.files["a.svg"].clone()).unwrap();
    assert!(
        svg.contains("<svg") && svg.contains("viewBox=\"0 0 460.8 345.6\""),
        "{}",
        &svg[..svg.len().min(300)]
    );
    assert_eq!(
        h.pngs,
        vec![(640, 480, 100.0), (1280, 960, 200.0), (150, 100, 50.0)]
    );
    assert_eq!(h.files["b.png"], b"PNG");
    assert!(h.files.contains_key("d.png"));
}

#[test]
fn shared_axes_hide_inner_labels_and_rc_params_change_the_defaults() {
    let out = run(r#"
import matplotlib
matplotlib.rcParams["lines.linewidth"] = 3
fig, axs = plt.subplots(1, 2, sharey=True)
axs[0].plot([0, 1], [0, 1])
axs[1].plot([0, 1], [0, 5])
print(axs[0].get_ylim() == axs[1].get_ylim(), matplotlib.rcParams["lines.linewidth"])
figdump.dump(fig)
"#);
    has(
        &out,
        &[
            "True 3.0",
            "ylim -0.25 5.25 linear",
            "line color=#1f77b4 ls=- marker=None lw=3 label=None x=[0, 1] y=[0, 1]",
        ],
    );
}

#[test]
fn what_is_not_supported_is_refused_with_a_clear_error() {
    for (src, want) in [
        ("plt.plot([1], [2], bogus=1)", "bogus"),
        ("plt.scatter([1], [2], c=[0.5], cmap='viridis')", "cmap"),
        ("plt.plot([1])\nplt.savefig('a.pdf')", "pdf"),
        (
            "plt.plot([1])\nplt.savefig('a.png', bbox_inches='tight', pad_inches=0.5)",
            "pad_inches",
        ),
    ] {
        let e = run_err(src);
        assert!(e.contains(want), "{src}: {e}");
    }
}

#[test]
fn matplotlib_conformance_scripts_dump_what_matplotlib_draws() {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance_matplotlib");
    let mut scripts: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/conformance_matplotlib exists")
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "py")
                && p.file_name().is_some_and(|n| n != "figdump.py")
        })
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty());
    let mut failures = Vec::new();
    for script in scripts {
        let name = script.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&script).unwrap();
        let m = modules();
        let mut h = PlotHost::default();
        let result = match compile(&src, &m) {
            Ok(p) => p
                .run(&mut h, &m, &RunOptions::default())
                .map_err(|e| e.to_string()),
            Err(d) => Err(d
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join("; ")),
        };
        if let Err(e) = result {
            failures.push(format!("{name}: {e}"));
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(script.with_extension("out")) else {
            eprintln!(
                "{name}: no .out yet (needs CPython with matplotlib 3.10) - only run, not compared"
            );
            continue;
        };
        if !same_dump(&h.out, &expected) {
            failures.push(format!("{name}:\n{}", line_diff(&h.out, &expected)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every line that differs (by position), for the conformance runner.
fn line_diff(got: &str, want: &str) -> String {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    let mut out = format!("  {} lines, want {}\n", g.len(), w.len());
    for i in 0..g.len().max(w.len()) {
        let (a, b) = (
            g.get(i).copied().unwrap_or("<none>"),
            w.get(i).copied().unwrap_or("<none>"),
        );
        if a != b {
            out += &format!("  {:>4} got:  {a}\n       want: {b}\n", i + 1);
        }
    }
    out
}

/// Equal dumps; `pos` lines within 0.01 of the figure size, since
/// matplotlib measures text in hinted whole pixels (its heights jump by a
/// pixel between font sizes), the script crate in unhinted points.
fn same_dump(got: &str, want: &str) -> bool {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    g.len() == w.len()
        && g.iter().zip(&w).all(|(a, b)| {
            a == b
                || match (a.trim().strip_prefix("pos "), b.trim().strip_prefix("pos ")) {
                    (Some(x), Some(y)) => {
                        let n = |t: &str| {
                            t.split(' ')
                                .map(|v| v.parse::<f64>().unwrap_or(f64::NAN))
                                .collect::<Vec<_>>()
                        };
                        let (x, y) = (n(x), n(y));
                        x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| (p - q).abs() <= 0.01)
                    }
                    _ => false,
                }
        })
}
