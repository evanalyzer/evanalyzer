//! # members
//!
//! What the objects of the pandas and matplotlib subsets offer: every
//! method and attribute of a `DataFrame`, an `Axes`, ... with its
//! parameters, one line of help and the type it gives. The script editor
//! reads its suggestions from here; the run never does.
//!
//! Only what works is listed. An argument the engine accepts but does not
//! look at is left out, and a `*` stands where the engine's order of
//! arguments differs from pandas'. `tests/members.rs` compares the list with the
//! engine, in both directions.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::matplotlib::{axes_signature, figure_signature};

/// A type of object whose members are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScriptType {
    Figure,
    Axes,
    /// The grid of axes of `plt.subplots(2, 2)`.
    AxesArray,
    DataFrame,
    Series,
    /// `df.groupby("class")`
    DataFrameGroupBy,
    /// `df.groupby("class")["area"]`
    SeriesGroupBy,
    /// `df["name"].str`
    StringMethods,
    /// `df.columns`, `df.index`
    Index,
    /// `df["area"].values`
    Array,
}

impl ScriptType {
    pub const ALL: [ScriptType; 10] = [
        ScriptType::Figure,
        ScriptType::Axes,
        ScriptType::AxesArray,
        ScriptType::DataFrame,
        ScriptType::Series,
        ScriptType::DataFrameGroupBy,
        ScriptType::SeriesGroupBy,
        ScriptType::StringMethods,
        ScriptType::Index,
        ScriptType::Array,
    ];

    /// How help texts name an object of it: `DataFrame`, `Series.str`.
    pub fn label(self) -> &'static str {
        match self {
            ScriptType::Figure => "Figure",
            ScriptType::Axes => "Axes",
            ScriptType::AxesArray => "Axes array",
            ScriptType::DataFrame => "DataFrame",
            ScriptType::Series => "Series",
            ScriptType::DataFrameGroupBy => "DataFrameGroupBy",
            ScriptType::SeriesGroupBy => "SeriesGroupBy",
            ScriptType::StringMethods => "Series.str",
            ScriptType::Index => "Index",
            ScriptType::Array => "Array",
        }
    }
}

/// One method or attribute of a type.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeMember {
    pub of: ScriptType,
    pub name: String,
    /// `head(n=5)`; an attribute is its name alone.
    pub signature: String,
    pub summary: &'static str,
    /// The type of what it gives, when that does not depend on the
    /// arguments (a group's: unless `as_index=False`).
    pub gives: Option<ScriptType>,
}

/// What a module's function gives, when that never depends on the
/// arguments.
pub fn function_gives(module: &str, name: &str) -> Option<ScriptType> {
    Some(match (module, name) {
        ("pandas", "DataFrame" | "read_csv" | "merge" | "pivot_table") => ScriptType::DataFrame,
        ("pandas", "Series") => ScriptType::Series,
        ("matplotlib.pyplot", "figure" | "gcf") => ScriptType::Figure,
        ("matplotlib.pyplot", "subplot" | "gca") => ScriptType::Axes,
        _ => return None,
    })
}

/// (signature, what it does, what it gives)
type Row = (&'static str, &'static str, Option<ScriptType>);

const FRAME: Option<ScriptType> = Some(ScriptType::DataFrame);
const SERIES: Option<ScriptType> = Some(ScriptType::Series);
const INDEX: Option<ScriptType> = Some(ScriptType::Index);
const ARRAY: Option<ScriptType> = Some(ScriptType::Array);

#[rustfmt::skip]
const DATA_FRAME: &[Row] = &[
    // Looking at and choosing rows.
    ("head(n=5)", "The first n rows.", FRAME),
    ("tail(n=5)", "The last n rows.", FRAME),
    ("dropna(axis=0, how='any', subset=None)", "The rows without missing values (of the subset columns); axis=1: the columns without.", FRAME),
    ("drop_duplicates(subset=None, *, keep='first', ignore_index=False)", "The rows without repeats; keep=False: without any repeated row.", FRAME),
    ("drop(labels=None, *, axis=0, index=None, columns=None, errors='raise')", "Without these columns (columns=) or rows (index=).", FRAME),
    ("sort_values(by, *, ascending=True, na_position='last', ignore_index=False)", "The rows sorted by one or several columns.", FRAME),
    ("sort_index(*, ascending=True)", "The rows sorted by their labels.", FRAME),
    ("loc", "Rows and columns by label or condition: df.loc[rows, \"column\"].", None),
    ("iloc", "Rows and columns by position: df.iloc[0, 2].", None),
    // Changing.
    ("assign(**columns)", "With new or replaced columns: assign(ratio=df[\"a\"] / df[\"b\"]).", FRAME),
    ("rename(*, index=None, columns=None)", "With other names: rename(columns={\"old\": \"new\"}).", FRAME),
    ("set_index(keys, *, drop=True)", "With the values of columns as row labels.", FRAME),
    ("reset_index(*, drop=False)", "The row labels become columns (drop=True: they go away).", FRAME),
    ("fillna(value)", "Missing values filled with a value (a dict: per column).", FRAME),
    ("astype(dtype)", "The columns as another type (a dict: per column).", FRAME),
    ("round(decimals=0)", "The numbers rounded.", FRAME),
    ("copy()", "A copy, so changes do not reach the original.", FRAME),
    ("isna()", "Whether each value is missing.", FRAME),
    ("isnull()", "Whether each value is missing.", FRAME),
    ("notna()", "Whether each value is there.", FRAME),
    ("notnull()", "Whether each value is there.", FRAME),
    // Groups and joins.
    ("groupby(by, *, as_index=True, sort=True, dropna=True)", "The rows in groups of equal values in by.", Some(ScriptType::DataFrameGroupBy)),
    ("merge(right, how='inner', on=None, left_on=None, right_on=None, *, suffixes=('_x', '_y'))", "The rows joined with another table's on key columns.", FRAME),
    ("pivot_table(values=None, index=None, columns=None, aggfunc='mean', fill_value=None)", "A value aggregated per index key (rows) and column key (columns).", FRAME),
    // Statistics per column.
    ("describe()", "Count, mean, std, min, quartiles and max of each number column.", FRAME),
    ("sum(axis=0, *, skipna=True, numeric_only=False)", "The sum of each column (axis=1: of each row).", SERIES),
    ("mean(axis=0, *, skipna=True, numeric_only=False)", "The mean of each column (axis=1: of each row).", SERIES),
    ("median(axis=0, *, skipna=True, numeric_only=False)", "The median of each column (axis=1: of each row).", SERIES),
    ("min(axis=0, *, skipna=True, numeric_only=False)", "The smallest value of each column (axis=1: of each row).", SERIES),
    ("max(axis=0, *, skipna=True, numeric_only=False)", "The largest value of each column (axis=1: of each row).", SERIES),
    ("count(axis=0, *, numeric_only=False)", "How many values each column (axis=1: row) has, without the missing ones.", SERIES),
    ("std(axis=0, *, skipna=True, ddof=1, numeric_only=False)", "The standard deviation of each column (axis=1: of each row).", SERIES),
    ("var(axis=0, *, skipna=True, ddof=1, numeric_only=False)", "The variance of each column (axis=1: of each row).", SERIES),
    ("nunique(axis=0)", "How many different values each column (axis=1: row) has.", SERIES),
    // Loops and other forms.
    ("iterrows()", "Each row for a loop: for label, row in df.iterrows().", None),
    ("items()", "Each column for a loop: for name, values in df.items().", None),
    ("to_dict(orient='dict')", "As a dict ('dict', 'list') or a list of dicts ('records').", None),
    ("to_csv(path_or_buf=None, *, sep=',', index=True, header=True, float_format=None, na_rep='', columns=None)", "Writes a CSV file; without a path the text.", None),
    ("to_string()", "The whole table as text.", None),
    ("columns", "The column names.", INDEX),
    ("index", "The row labels.", INDEX),
    ("shape", "(rows, columns)", None),
    ("size", "How many values the table has.", None),
    ("empty", "Whether the table has no values.", None),
    ("dtypes", "The type of each column.", SERIES),
];

#[rustfmt::skip]
const SERIES_ROWS: &[Row] = &[
    // Statistics.
    ("sum(*, skipna=True)", "The sum of the values.", None),
    ("mean(*, skipna=True)", "The mean of the values.", None),
    ("median(*, skipna=True)", "The median of the values.", None),
    ("min(*, skipna=True)", "The smallest value.", None),
    ("max(*, skipna=True)", "The largest value.", None),
    ("count()", "How many values there are, without the missing ones.", None),
    ("std(*, skipna=True, ddof=1)", "The standard deviation.", None),
    ("var(*, skipna=True, ddof=1)", "The variance.", None),
    ("prod()", "The product of the values.", None),
    ("quantile(q=0.5)", "The value below which the part q lies (a list: several).", None),
    ("nunique(dropna=True)", "How many different values there are.", None),
    ("unique()", "The different values, in the order found.", ARRAY),
    ("value_counts(normalize=False, sort=True, ascending=False, *, dropna=True)", "How often each value is there.", SERIES),
    ("describe()", "Count, mean, std, min, quartiles and max.", SERIES),
    ("idxmax()", "The row label of the largest value.", None),
    ("idxmin()", "The row label of the smallest value.", None),
    ("any()", "Whether any value is true.", None),
    ("all()", "Whether all values are true.", None),
    ("agg(func)", "One or several statistics: agg([\"mean\", \"std\"]).", None),
    ("aggregate(func)", "One or several statistics: aggregate([\"mean\", \"std\"]).", None),
    // Choosing.
    ("head(n=5)", "The first n values.", SERIES),
    ("tail(n=5)", "The last n values.", SERIES),
    ("dropna()", "The values without the missing ones.", SERIES),
    ("isin(values)", "Whether each value is one of these: df[df[\"class\"].isin([\"a\"])].", SERIES),
    ("between(left, right, inclusive='both')", "Whether each value lies between two others.", SERIES),
    ("isna()", "Whether each value is missing.", SERIES),
    ("isnull()", "Whether each value is missing.", SERIES),
    ("notna()", "Whether each value is there.", SERIES),
    ("notnull()", "Whether each value is there.", SERIES),
    ("loc", "Values by label or condition.", None),
    ("iloc", "Values by position.", None),
    // Changing.
    ("sort_values(*, ascending=True, na_position='last')", "The values sorted.", SERIES),
    ("sort_index(*, ascending=True)", "The values sorted by their labels.", SERIES),
    ("reset_index(*, drop=False, name=None)", "The labels become a column (drop=True: they go away).", None),
    ("rename(index)", "With another name.", SERIES),
    ("fillna(value)", "Missing values filled with a value.", SERIES),
    ("astype(dtype)", "The values as another type: float, int, str, bool.", SERIES),
    ("round(decimals=0)", "The values rounded.", SERIES),
    ("abs()", "The values without their sign.", SERIES),
    ("clip(lower=None, upper=None)", "Values outside the limits set to the limit.", SERIES),
    ("apply(func)", "A function's result for each value.", SERIES),
    ("map(func, na_action=None)", "Each value replaced through a dict or a function.", SERIES),
    ("rank(*, method='average', ascending=True, pct=False)", "The place of each value in the order.", SERIES),
    ("diff(periods=1)", "The difference to the value before.", SERIES),
    ("shift(periods=1, *, fill_value=None)", "The values moved down by periods rows.", SERIES),
    ("cumsum()", "The running sum.", SERIES),
    ("cummax()", "The largest value so far.", SERIES),
    ("cummin()", "The smallest value so far.", SERIES),
    ("copy()", "A copy, so changes do not reach the original.", SERIES),
    // Other forms.
    ("str", "Methods for text: df[\"name\"].str.upper().", Some(ScriptType::StringMethods)),
    ("to_list()", "The values as a list.", None),
    ("tolist()", "The values as a list.", None),
    ("to_numpy()", "The values as an array.", ARRAY),
    ("to_dict()", "A dict from label to value.", None),
    ("to_frame(name=None)", "A table with this one column.", FRAME),
    ("to_csv(path_or_buf=None, *, sep=',', index=True, header=True, float_format=None, na_rep='')", "Writes a CSV file; without a path the text.", None),
    ("items()", "Each label and value for a loop.", None),
    ("keys()", "The row labels.", INDEX),
    ("name", "The column's name.", None),
    ("index", "The row labels.", INDEX),
    ("values", "The values as an array.", ARRAY),
    ("dtype", "The type of the values.", None),
    ("size", "How many values there are, with the missing ones.", None),
    ("shape", "(values,)", None),
    ("empty", "Whether there are no values.", None),
    ("is_unique", "Whether no value is there twice.", None),
];

/// The members of both kinds of groups: (signature, what it does). Each
/// gives a row per group; [`GROUP_OTHER`] are the others.
#[rustfmt::skip]
const GROUP: &[(&str, &str)] = &[
    ("sum(*, numeric_only=False)", "The sum of each group."),
    ("mean(*, numeric_only=False)", "The mean of each group."),
    ("median(*, numeric_only=False)", "The median of each group."),
    ("min(*, numeric_only=False)", "The smallest value of each group."),
    ("max(*, numeric_only=False)", "The largest value of each group."),
    ("count()", "How many values each group has, without the missing ones."),
    ("std(ddof=1)", "The standard deviation of each group."),
    ("var(ddof=1)", "The variance of each group."),
    ("prod(*, numeric_only=False)", "The product of each group."),
    ("nunique()", "How many different values each group has."),
    ("first()", "The first value of each group."),
    ("last()", "The last value of each group."),
    ("quantile(q=0.5)", "The value below which the part q of each group lies."),
    ("transform(func)", "The group's statistic on each of its rows: transform(\"mean\")."),
];

/// Of both kinds too, but what they give is not the group's own kind.
#[rustfmt::skip]
const GROUP_OTHER: &[Row] = &[
    ("size()", "How many rows each group has.", SERIES),
    ("agg(func=None, **columns)", "Statistics per group: agg(mean=(\"area\", \"mean\")).", None),
    ("aggregate(func=None, **columns)", "Statistics per group: aggregate(mean=(\"area\", \"mean\")).", None),
    ("get_group(name)", "The rows of one group.", FRAME),
];

#[rustfmt::skip]
const STRINGS: &[Row] = &[
    ("contains(pat, case=True, *, na=None, regex=True)", "Whether each text contains a pattern.", SERIES),
    ("startswith(pat, na=None)", "Whether each text starts with pat.", SERIES),
    ("endswith(pat, na=None)", "Whether each text ends with pat.", SERIES),
    ("replace(pat, repl, n=-1, *, regex=False)", "Each text with pat replaced by repl.", SERIES),
    ("split(pat=None, *, n=-1)", "Each text split into parts: .str.split(\"_\").str[0].", SERIES),
    ("get(i)", "The character or part i of each text.", SERIES),
    ("slice(start=None, stop=None, step=None)", "The characters start to stop of each text.", SERIES),
    ("strip(to_strip=None)", "Each text without blanks at both ends.", SERIES),
    ("lstrip(to_strip=None)", "Each text without blanks at the start.", SERIES),
    ("rstrip(to_strip=None)", "Each text without blanks at the end.", SERIES),
    ("lower()", "Each text in lower case.", SERIES),
    ("upper()", "Each text in upper case.", SERIES),
    ("title()", "Each word with a capital letter.", SERIES),
    ("len()", "The length of each text.", SERIES),
];

#[rustfmt::skip]
const INDEX_ROWS: &[Row] = &[
    ("tolist()", "The labels as a list.", None),
    ("to_list()", "The labels as a list.", None),
    ("name", "The name of the labels.", None),
    ("names", "The names of the levels.", None),
    ("size", "How many labels there are.", None),
    ("dtype", "The type of the labels.", None),
];

#[rustfmt::skip]
const ARRAY_ROWS: &[Row] = &[
    ("tolist()", "The values as a list.", None),
    ("size", "How many values there are.", None),
    ("shape", "(values,)", None),
    ("dtype", "The type of the values.", None),
];

#[rustfmt::skip]
const AXES_ARRAY: &[Row] = &[
    ("flat", "All axes one after the other: for ax in axs.flat.", None),
    ("flatten()", "All axes in one row.", None),
    ("ravel()", "All axes in one row.", None),
    ("tolist()", "The axes as a list.", None),
    ("shape", "(rows, columns)", None),
    ("size", "How many axes there are.", None),
];

/// The methods of an axes or a figure: their parameters are the engine's
/// own.
type Call = (&'static str, &'static str, Option<ScriptType>);

#[rustfmt::skip]
const AXES_CALLS: &[Call] = &[
    ("plot", "Lines and/or markers: plot(y), plot(x, y, 'ro--').", None),
    ("scatter", "Points with sizes (s, in points²) and colours (c).", None),
    ("bar", "Vertical bars at x with heights.", None),
    ("barh", "Horizontal bars at y with widths.", None),
    ("hist", "A histogram (bins, range, density).", None),
    ("boxplot", "Box plots of one or several datasets.", None),
    ("errorbar", "Points or a line with error bars (yerr, xerr, capsize).", None),
    ("fill_between", "The area between two curves (or a curve and 0).", None),
    ("axhline", "A horizontal line across the axes at y.", None),
    ("axvline", "A vertical line across the axes at x.", None),
    ("text", "Text at x, y (data, or transform=ax.transAxes for 0…1).", None),
    ("legend", "The legend of the labelled artists (loc, title, ncols).", None),
    ("set_title", "The title above the axes.", None),
    ("set_xlabel", "The x axis label.", None),
    ("set_ylabel", "The y axis label.", None),
    ("set_xlim", "The limits of the x axis: set_xlim(left, right).", None),
    ("set_ylim", "The limits of the y axis: set_ylim(bottom, top).", None),
    ("set_xscale", "A 'linear' or 'log' x axis.", None),
    ("set_yscale", "A 'linear' or 'log' y axis.", None),
    ("set_xticks", "Fixed x ticks (and labels, rotation, fontsize).", None),
    ("set_yticks", "Fixed y ticks (and labels, rotation, fontsize).", None),
    ("set_xticklabels", "The texts at the ticks set with set_xticks.", None),
    ("set_yticklabels", "The texts at the ticks set with set_yticks.", None),
    ("grid", "Grid lines on the major ticks (axis='x', 'y', 'both').", None),
    ("tick_params", "Tick label size and rotation.", None),
    ("set", "Several at once: set(title=..., xlabel=..., ylim=...).", None),
    ("axis", "axis('off') hides the axes, axis('on') shows them.", None),
    ("invert_xaxis", "The x axis from right to left.", None),
    ("invert_yaxis", "The y axis from top to bottom.", None),
    ("set_axis_off", "Hides the axes, their ticks and labels.", None),
    ("set_axis_on", "Shows the axes again.", None),
    ("get_xlim", "The limits of the x axis: (left, right).", None),
    ("get_ylim", "The limits of the y axis: (bottom, top).", None),
    ("get_title", "The title's text.", None),
    ("get_xlabel", "The x axis label's text.", None),
    ("get_ylabel", "The y axis label's text.", None),
];

#[rustfmt::skip]
const AXES_ATTRIBUTES: &[Row] = &[
    ("transAxes", "Positions from 0 to 1 across the axes, for text(transform=).", None),
    ("figure", "The figure the axes are in.", Some(ScriptType::Figure)),
];

#[rustfmt::skip]
const FIGURE_CALLS: &[Call] = &[
    ("add_subplot", "Axes at a place of a grid: add_subplot(2, 1, 1).", Some(ScriptType::Axes)),
    ("add_axes", "Axes at [left, bottom, width, height], each 0 to 1.", Some(ScriptType::Axes)),
    ("suptitle", "A title above all axes.", None),
    ("tight_layout", "Moves the axes so that no labels overlap.", None),
    ("subplots_adjust", "The space around and between the axes, 0 to 1.", None),
    ("set_size_inches", "The size in inches: set_size_inches(6, 4).", None),
    ("savefig", "Writes the figure as a picture (.png, .svg).", None),
    ("gca", "The current axes.", Some(ScriptType::Axes)),
];

#[rustfmt::skip]
const FIGURE_ATTRIBUTES: &[Row] = &[
    ("axes", "The axes of the figure, a list.", None),
    ("dpi", "Dots per inch of a saved picture.", None),
    ("number", "The figure's number.", None),
];

/// Whether objects of a type have a member of this name - what
/// [`type_members`] lists, found without making the list.
pub(crate) fn has_member(of: ScriptType, name: &str) -> bool {
    let named = |signature: &str| signature.split('(').next() == Some(name);
    let rows = |rows: &[Row]| rows.iter().any(|(signature, ..)| named(signature));
    let calls = |calls: &[Call]| calls.iter().any(|(call, ..)| *call == name);
    match of {
        ScriptType::Figure => calls(FIGURE_CALLS) || rows(FIGURE_ATTRIBUTES),
        ScriptType::Axes => calls(AXES_CALLS) || rows(AXES_ATTRIBUTES),
        ScriptType::DataFrameGroupBy | ScriptType::SeriesGroupBy => {
            GROUP.iter().any(|(signature, _)| named(signature)) || rows(GROUP_OTHER)
        }
        ScriptType::AxesArray => rows(AXES_ARRAY),
        ScriptType::DataFrame => rows(DATA_FRAME),
        ScriptType::Series => rows(SERIES_ROWS),
        ScriptType::StringMethods => rows(STRINGS),
        ScriptType::Index => rows(INDEX_ROWS),
        ScriptType::Array => rows(ARRAY_ROWS),
    }
}

/// Every member of every type, in the order of [`ScriptType::ALL`]. Made
/// when asked for; nothing is kept.
pub fn type_members() -> Vec<TypeMember> {
    let mut out = Vec::new();
    for of in ScriptType::ALL {
        let mut add = |signature: String, summary, gives| {
            let name_end = signature.find('(').unwrap_or(signature.len());
            out.push((of, name_end, signature, summary, gives));
        };
        let rows: &[Row] = match of {
            ScriptType::Figure => {
                for (name, summary, gives) in FIGURE_CALLS {
                    if let Some(s) = figure_signature(name) {
                        add(s.render(name), *summary, *gives);
                    }
                }
                FIGURE_ATTRIBUTES
            }
            ScriptType::Axes => {
                for (name, summary, gives) in AXES_CALLS {
                    if let Some(s) = axes_signature(name) {
                        add(s.render(name), *summary, *gives);
                    }
                }
                AXES_ATTRIBUTES
            }
            ScriptType::DataFrameGroupBy | ScriptType::SeriesGroupBy => {
                let own = if of == ScriptType::SeriesGroupBy {
                    SERIES
                } else {
                    FRAME
                };
                for (signature, summary) in GROUP {
                    add(signature.to_string(), *summary, own);
                }
                GROUP_OTHER
            }
            ScriptType::AxesArray => AXES_ARRAY,
            ScriptType::DataFrame => DATA_FRAME,
            ScriptType::Series => SERIES_ROWS,
            ScriptType::StringMethods => STRINGS,
            ScriptType::Index => INDEX_ROWS,
            ScriptType::Array => ARRAY_ROWS,
        };
        for (signature, summary, gives) in rows {
            add(signature.to_string(), *summary, *gives);
        }
    }
    out.into_iter()
        .map(|(of, name_end, signature, summary, gives)| TypeMember {
            of,
            name: signature[..name_end].to_string(),
            signature,
            summary,
            gives,
        })
        .collect()
}
