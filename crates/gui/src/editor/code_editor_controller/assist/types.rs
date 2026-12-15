//! # types
//!
//! What the names of a script hold, as far as its text says: `fig, ax =
//! plt.subplots()` makes `ax` an `Axes`, `for name, rows in
//! df.groupby("class")` makes `rows` a `DataFrame`. Nothing runs; the
//! statements before the cursor are read from top to bottom, the last
//! assignment counts. What is not clear has no type, and the editor then
//! suggests nothing.
//!
//! A table's column names are followed too, from the chart's table (or the
//! code that makes the table) to where they are used.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::{Code, Imports, TableColumns, find_function, imported_function};
use crate::editor::code_editor_controller::editing::string_closed;
use crate::editor::code_editor_controller::lexer::TokenKind;
use evanalyzer_app::modules::{ScriptFunctionDoc, ScriptType};
use std::collections::HashMap;
use std::rc::Rc;

/// What an expression gives.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Type {
    /// An object whose members are known.
    Object(ScriptType),
    Frame(Frame),
    /// `df.groupby(...)`, with the table it groups.
    Groups {
        table: Frame,
        /// One column was picked: `g["area"]`.
        single: bool,
        /// `as_index=False`: the results are tables.
        flat: bool,
    },
    /// `df.columns`
    Names,
    /// `df.loc`, `df.iloc`
    FrameRows(Frame),
    /// `s.loc`, `s.iloc`
    SeriesRows,
    /// Several axes: 1 in a row, 2 in rows and columns, `None` unclear.
    AxesArray(Option<u8>),
    Tuple(Vec<Option<Type>>),
    /// A list or what a loop goes through; what is in it.
    Many(Option<Box<Type>>),
    /// A text, its characters when the code has them.
    Text(Option<String>),
}

/// A table and its columns, when they are known.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Frame {
    pub columns: Option<Rc<Vec<String>>>,
}

impl Frame {
    fn with(columns: Vec<String>) -> Self {
        Frame {
            columns: Some(Rc::new(columns)),
        }
    }

    /// With `names` too.
    fn and(&self, names: impl IntoIterator<Item = String>) -> Self {
        let Some(columns) = &self.columns else {
            return Frame::default();
        };
        let mut all = columns.as_ref().clone();
        for name in names {
            if !all.contains(&name) {
                all.push(name);
            }
        }
        Frame::with(all)
    }
}

const FRAME: Type = Type::Frame(Frame { columns: None });
const SERIES: Type = Type::Object(ScriptType::Series);
const AXES: Type = Type::Object(ScriptType::Axes);

impl Type {
    /// The type whose members it has.
    pub(super) fn members(&self) -> Option<ScriptType> {
        match self {
            Type::Object(t) => Some(*t),
            Type::Frame(_) => Some(ScriptType::DataFrame),
            Type::Groups { single: true, .. } => Some(ScriptType::SeriesGroupBy),
            Type::Groups { .. } => Some(ScriptType::DataFrameGroupBy),
            Type::Names => Some(ScriptType::Index),
            Type::AxesArray(_) => Some(ScriptType::AxesArray),
            _ => None,
        }
    }

    fn of(t: ScriptType) -> Type {
        match t {
            ScriptType::DataFrame => FRAME,
            ScriptType::AxesArray => Type::AxesArray(None),
            t => Type::Object(t),
        }
    }

    fn many(item: Option<Type>) -> Type {
        Type::Many(item.map(Box::new))
    }

    /// What a loop over it gives.
    fn item(&self) -> Option<Type> {
        match self {
            Type::Many(item) => item.as_deref().cloned(),
            Type::Tuple(items) => common(items),
            Type::AxesArray(Some(1)) => Some(AXES),
            Type::AxesArray(Some(2)) => Some(Type::AxesArray(Some(1))),
            Type::Groups { table, single, .. } => {
                let rows = if *single {
                    SERIES
                } else {
                    Type::Frame(table.clone())
                };
                Some(Type::Tuple(vec![None, Some(rows)]))
            }
            Type::Frame(_) | Type::Names => Some(Type::Text(None)),
            _ => None,
        }
    }
}

/// The type all of `items` have.
fn common(items: &[Option<Type>]) -> Option<Type> {
    let (first, rest) = items.split_first()?;
    let first = first.clone()?;
    if rest.iter().all(|t| t.as_ref() == Some(&first)) {
        return Some(first);
    }
    let texts = items.iter().all(|t| matches!(t, Some(Type::Text(_))));
    let frames = items.iter().all(|t| matches!(t, Some(Type::Frame(_))));
    match (texts, frames) {
        (true, _) => Some(Type::Text(None)),
        (_, true) => Some(FRAME),
        _ => None,
    }
}

/// The names known at a place in the script.
#[derive(Debug, Clone, Default)]
struct Env {
    names: HashMap<String, Type>,
}

impl Env {
    fn set(&mut self, name: &str, value: Option<Type>) {
        match value {
            Some(t) => {
                self.names.insert(name.to_string(), t);
            }
            None => {
                self.names.remove(name);
            }
        }
    }
}

/// An argument of a call: its name (`by=`) and the tokens of its value.
struct Arg<'a> {
    name: Option<&'a str>,
    from: usize,
    to: usize,
}

/// Where a column's name is being written.
pub(super) struct ColumnPlace {
    pub columns: Option<Rc<Vec<String>>>,
}

/// Methods of a table and their arguments that name columns: (method,
/// argument, its place, whether the name is a key of a dict).
const COLUMN_ARGUMENTS: &[(&str, &str, usize, bool)] = &[
    ("groupby", "by", 0, false),
    ("sort_values", "by", 0, false),
    ("set_index", "keys", 0, false),
    ("drop_duplicates", "subset", 0, false),
    ("merge", "on", 2, false),
    ("merge", "left_on", 3, false),
    ("pivot_table", "values", 0, false),
    ("pivot_table", "index", 1, false),
    ("pivot_table", "columns", 2, false),
    ("to_csv", "columns", usize::MAX, false),
    ("dropna", "subset", usize::MAX, false),
    ("drop", "columns", usize::MAX, false),
    ("rename", "columns", usize::MAX, true),
    ("fillna", "value", 0, true),
    ("astype", "dtype", 0, true),
    ("round", "decimals", 0, true),
    ("agg", "func", 0, true),
    ("aggregate", "func", 0, true),
];

/// Reads the types off a script's tokens. `to` is always the end of a range
/// of tokens, not in it.
pub(super) struct Reader<'a, 'f> {
    code: &'a Code<'a>,
    imports: &'a Imports,
    functions: &'f [ScriptFunctionDoc],
    table: Option<&'a TableColumns>,
    /// Per token its closing (or opening) bracket.
    pairs: Vec<Option<usize>>,
}

impl<'a, 'f> Reader<'a, 'f> {
    /// `None`: the script can't import anything with known members.
    pub(super) fn new(
        code: &'a Code<'a>,
        imports: &'a Imports,
        functions: &'f [ScriptFunctionDoc],
        table: Option<&'a TableColumns>,
    ) -> Option<Self> {
        if !functions.iter().any(|f| f.of.is_some()) {
            return None;
        }
        let mut pairs = vec![None; code.tokens.len()];
        let mut open: Vec<usize> = Vec::new();
        for i in 0..code.tokens.len() {
            let close = match code.text(i) {
                "(" | "[" | "{" => {
                    open.push(i);
                    continue;
                }
                ")" => "(",
                "]" => "[",
                "}" => "{",
                _ => continue,
            };
            if open.last().is_some_and(|o| code.is(*o, close)) {
                let o = open.pop().unwrap_or_default();
                pairs[o] = Some(i);
                pairs[i] = Some(o);
            }
        }
        Some(Reader {
            code,
            imports,
            functions,
            table,
            pairs,
        })
    }

    /// The member `name` of type `of`.
    pub(super) fn member(&self, of: ScriptType, name: &str) -> Option<&'f ScriptFunctionDoc> {
        self.functions
            .iter()
            .find(|f| f.of == Some(of) && f.name == name)
    }

    /// The type of what stands before the `.` at token `dot`.
    pub(super) fn before_dot(&self, dot: usize) -> Option<Type> {
        let from = self.chain_start(dot)?;
        let env = self.env_at(dot);
        self.value(&env, from, dot)
    }

    /// Where the expression that ends before token `to` starts: `df` of
    /// `print(df["a"].`.
    fn chain_start(&self, to: usize) -> Option<usize> {
        let code = self.code;
        let mut i = to.checked_sub(1)?;
        loop {
            if code.is(i, ")") || code.is(i, "]") {
                let open = self.pairs[i]?;
                let follows = open > 0
                    && !code.new_line_before(open)
                    && (code.is_name(open - 1) || code.is(open - 1, ")") || code.is(open - 1, "]"));
                if !follows {
                    return Some(open);
                }
                i = open - 1;
            } else if code.is_name(i) {
                if i < 2 || !code.is(i - 1, ".") {
                    return Some(i);
                }
                i -= 2;
            } else {
                return None;
            }
        }
    }

    /// The column names possible in the string `at`: `df["..."]`,
    /// `df.groupby("...")`. `None`: no column's name stands there.
    pub(super) fn column_place(&self, at: usize) -> Option<ColumnPlace> {
        let code = self.code;
        let mut inner = at;
        let mut open = self.enclosing(at)?;
        let mut key = false;
        // `[["a", "b"]]`, `by=["a"]`, `columns={"a": ...}`
        let subscript = |o: usize| {
            o > 0
                && code.is(o, "[")
                && !code.new_line_before(o)
                && (code.is_name(o - 1) || code.is(o - 1, ")") || code.is(o - 1, "]"))
        };
        if (code.is(open, "[") && !subscript(open)) || code.is(open, "{") {
            key = code.is(open, "{");
            if key && !(code.is(at - 1, "{") || code.is(at - 1, ",")) {
                return None;
            }
            inner = open;
            open = self.enclosing(open)?;
        }
        if subscript(open) {
            if key {
                return None;
            }
            let after_comma = (open..inner).any(|i| code.is(i, ",") && self.encloses(open, i));
            // The name is the whole index, not part of a comparison.
            let alone = code.is(inner - 1, "[") || code.is(inner - 1, ",");
            return match self.before_dot(open)? {
                Type::Frame(f) | Type::Groups { table: f, .. } if alone => {
                    Some(ColumnPlace { columns: f.columns })
                }
                Type::FrameRows(f) if after_comma && alone => {
                    Some(ColumnPlace { columns: f.columns })
                }
                _ => None,
            };
        }
        if !code.is(open, "(") || open == 0 {
            return None;
        }
        // `agg(mean=("area", "mean"))`
        if code.is_assign(open - 1) && open + 1 == at {
            let call = self.enclosing(open)?;
            return match self.called_on(call)? {
                (Type::Groups { table, .. }, "agg" | "aggregate") => Some(ColumnPlace {
                    columns: table.columns,
                }),
                _ => None,
            };
        }
        let (object, method) = self.called_on(open)?;
        let table = match object {
            Type::Frame(f) if method != "agg" && method != "aggregate" => f,
            Type::Groups { table, .. } if method == "agg" || method == "aggregate" => table,
            _ => return None,
        };
        let commas = (open..inner)
            .filter(|i| code.is(*i, ",") && self.encloses(open, *i))
            .count();
        let named = (inner >= 2 && code.is_assign(inner - 1)).then(|| code.text(inner - 2));
        if named.is_none() && !code.is(inner - 1, "(") && !code.is(inner - 1, ",") {
            return None;
        }
        COLUMN_ARGUMENTS
            .iter()
            .any(|(m, argument, place, dict)| {
                *m == method
                    && *dict == key
                    && named.map_or(*place == commas, |name| name == *argument)
            })
            .then_some(ColumnPlace {
                columns: table.columns,
            })
    }

    /// The object and the method the call at bracket `open` goes to.
    fn called_on(&self, open: usize) -> Option<(Type, &'a str)> {
        let code = self.code;
        (open >= 3 && code.is(open, "(") && code.is_name(open - 1) && code.is(open - 2, "."))
            .then(|| self.before_dot(open - 2))
            .flatten()
            .map(|t| (t, code.text(open - 1)))
    }

    /// The innermost bracket token `i` is in.
    fn enclosing(&self, i: usize) -> Option<usize> {
        let mut at = i;
        while at > 0 {
            at -= 1;
            match self.code.text(at) {
                "(" | "[" | "{" => return Some(at),
                ")" | "]" | "}" => at = self.pairs[at]?,
                _ => {}
            }
        }
        None
    }

    fn encloses(&self, open: usize, i: usize) -> bool {
        self.enclosing(i) == Some(open)
    }

    // ---------------------------------------------------- statements

    /// The column on its line token `i`'s line starts at.
    fn indent(&self, i: usize) -> usize {
        let start = self.code.tokens[i].start;
        let line = self.code.src[..start].rfind('\n').map_or(0, |n| n + 1);
        start - line
    }

    /// The end of the statement that starts at token `from`.
    fn statement_end(&self, from: usize) -> usize {
        let code = self.code;
        let mut i = from;
        while i < code.tokens.len() {
            if i > from && code.new_line_before(i) && !code.is(i - 1, "\\") {
                return i;
            }
            if code.is(i, ";") {
                return i;
            }
            i = self.pairs[i].filter(|close| *close > i).unwrap_or(i) + 1;
        }
        code.tokens.len()
    }

    /// What the names hold where token `at` stands.
    fn env_at(&self, at: usize) -> Env {
        let code = self.code;
        let mut env = Env::default();
        // The functions around: their indentation, the names outside.
        let mut outside: Vec<(usize, Env)> = Vec::new();
        let mut from = 0;
        while from <= at && from < code.tokens.len() {
            if code.is(from, ";") {
                from += 1;
                continue;
            }
            if code.new_line_before(from) {
                while let Some((indent, _)) = outside.last()
                    && self.indent(from) <= *indent
                {
                    if let Some((_, saved)) = outside.pop() {
                        env = saved;
                    }
                }
            }
            let to = self.statement_end(from);
            if code.is(from, "def") {
                outside.push((self.indent(from), env.clone()));
            }
            if (from..to).contains(&at) {
                // `for ax in axs: ax.`: the head of its own line counts.
                if let Some(colon) = self.find(from, to, ":")
                    && colon < at
                    && code.tokens[from].kind == TokenKind::Keyword
                {
                    self.head(&mut env, from, colon);
                }
                self.inner_names(&mut env, from, to, at);
                return env;
            }
            self.statement(&mut env, from, to);
            from = to.max(from + 1);
        }
        env
    }

    /// Names bound inside the statement the cursor is in: `for` in
    /// brackets, `lambda`.
    fn inner_names(&self, env: &mut Env, from: usize, to: usize, at: usize) {
        for i in from..to {
            if self.code.is(i, "lambda") && i < at {
                let mut k = i + 1;
                while k < at && !self.code.is(k, ":") {
                    if self.code.is_name(k) {
                        env.set(self.code.text(k), None);
                    }
                    k += 1;
                }
            }
            if self.code.is(i, "for")
                && let Some(open) = self.enclosing(i)
                && let Some(close) = self.pairs[open]
                && open < at
                && at < close
            {
                self.comprehension(env, i, close);
            }
        }
    }

    /// Binds the names of the `for ... in ...` at token `at`, in brackets
    /// that close at `close`.
    fn comprehension(&self, env: &mut Env, at: usize, close: usize) {
        let Some(within) = self.find(at, close, "in") else {
            return;
        };
        let end = ["for", "if"]
            .iter()
            .filter_map(|word| self.find(within, close, word))
            .min()
            .unwrap_or(close);
        let item = self.value(env, within + 1, end).and_then(|t| t.item());
        self.bind(env, at + 1, within, item);
    }

    fn statement(&self, env: &mut Env, from: usize, to: usize) {
        let code = self.code;
        if from >= to {
            return;
        }
        if code.tokens[from].kind == TokenKind::Keyword {
            let Some(colon) = self.find(from, to, ":") else {
                return;
            };
            self.head(env, from, colon);
            if !code.is(from, "def") {
                self.statement(env, colon + 1, to);
            }
            return;
        }
        let assigns: Vec<usize> = self.top(from, to).filter(|i| code.is_assign(*i)).collect();
        let Some(last) = assigns.last() else {
            self.append(env, from, to);
            return;
        };
        let value = self.value(env, last + 1, to);
        let mut start = from;
        for assign in &assigns {
            // `df: pd.DataFrame = ...`
            let end = self.find(start, *assign, ":").unwrap_or(*assign);
            self.bind(env, start, end, value.clone());
            start = assign + 1;
        }
    }

    /// `rows.append(x)`: what an empty list gets first is what it holds.
    fn append(&self, env: &mut Env, from: usize, to: usize) {
        let code = self.code;
        let is = from + 4 < to
            && code.is_name(from)
            && code.is(from + 1, ".")
            && code.is(from + 2, "append")
            && code.is(from + 3, "(");
        if is
            && env.names.get(code.text(from)) == Some(&Type::Many(None))
            && let Some(close) = self.pairs[from + 3]
        {
            let item = self.value(env, from + 4, close);
            env.set(code.text(from), Some(Type::many(item)));
        }
    }

    /// The names the head of a block binds, up to its colon.
    fn head(&self, env: &mut Env, from: usize, colon: usize) {
        let code = self.code;
        match code.text(from) {
            "for" => {
                if let Some(within) = self.find(from, colon, "in") {
                    let item = self.value(env, within + 1, colon).and_then(|t| t.item());
                    self.bind(env, from + 1, within, item);
                }
            }
            "def" => {
                // Its parameters: anything.
                for i in from + 1..colon {
                    let is = ["def", "(", ",", "*"].iter().any(|b| code.is(i - 1, b));
                    if is && code.is_name(i) {
                        env.set(code.text(i), None);
                    }
                }
            }
            _ => {
                for i in from..colon {
                    if code.is(i, "as") && code.is_name(i + 1) {
                        env.set(code.text(i + 1), None);
                    }
                }
            }
        }
    }

    /// Gives `value` to the target at `from..to`: a name, several, or
    /// `df["new"]`.
    fn bind(&self, env: &mut Env, from: usize, to: usize, value: Option<Type>) {
        let code = self.code;
        if from >= to {
            return;
        }
        let parts = self.split(from, to, ",");
        if parts.len() > 1 {
            for (i, (a, b)) in parts.into_iter().enumerate() {
                let part = match &value {
                    Some(Type::Tuple(items)) => items.get(i).cloned().flatten(),
                    Some(t) => t.item(),
                    None => None,
                };
                self.bind(env, a, b, part);
            }
            return;
        }
        if (code.is(from, "(") || code.is(from, "[")) && self.pairs[from] == Some(to - 1) {
            self.bind(env, from + 1, to - 1, value);
            return;
        }
        if !code.is_name(from) {
            return;
        }
        let name = code.text(from);
        if to == from + 1 {
            env.set(name, value);
        } else if code.is(from + 1, "[")
            && self.pairs[from + 1] == Some(to - 1)
            && let Some(column) = self.literal(from + 2, to - 1)
            && let Some(Type::Frame(f)) = env.names.get(name)
        {
            let f = f.and([column]);
            env.set(name, Some(Type::Frame(f)));
        }
    }

    // --------------------------------------------------- expressions

    /// The tokens of `from..to` that are in no bracket inside it.
    fn top(&self, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
        let mut next = from;
        std::iter::from_fn(move || {
            (next < to).then(|| {
                let i = next;
                next = self.pairs[i].filter(|close| *close > i).unwrap_or(i) + 1;
                i
            })
        })
    }

    fn find(&self, from: usize, to: usize, text: &str) -> Option<usize> {
        self.top(from, to).find(|i| self.code.is(*i, text))
    }

    /// `from..to` split at the `separator`s; a last empty part is dropped.
    fn split(&self, from: usize, to: usize, separator: &str) -> Vec<(usize, usize)> {
        let mut parts = Vec::new();
        let mut start = from;
        for i in self.top(from, to).filter(|i| self.code.is(*i, separator)) {
            parts.push((start, i));
            start = i + 1;
        }
        if start < to {
            parts.push((start, to));
            // `(a,)` and `a, = ...` are several too.
        } else if !parts.is_empty() {
            parts.push((to, to));
        }
        parts
    }

    fn args(&self, open: usize) -> Option<Vec<Arg<'a>>> {
        let close = self.pairs[open]?;
        Some(
            self.split(open + 1, close, ",")
                .into_iter()
                .filter(|(a, b)| a < b)
                .map(|(a, b)| {
                    let named = self.code.is_name(a) && self.code.is_assign(a + 1);
                    Arg {
                        name: named.then(|| self.code.text(a)),
                        from: if named { a + 2 } else { a },
                        to: b,
                    }
                })
                .collect(),
        )
    }

    /// The text of the plain string at `from..to`.
    fn literal(&self, from: usize, to: usize) -> Option<String> {
        if to != from + 1 || self.code.tokens[from].kind != TokenKind::String {
            return None;
        }
        let text = self.code.text(from);
        let plain = text.starts_with(['"', '\'']) && string_closed(text) && !text.contains('\\');
        let quotes = if text.starts_with("\"\"\"") || text.starts_with("'''") {
            3
        } else {
            1
        };
        plain
            .then(|| text.get(quotes..text.len().checked_sub(quotes)?))
            .flatten()
            .map(str::to_string)
    }

    /// The texts of `"a"`, `["a", "b"]` or `("a", "b")`.
    fn literals(&self, from: usize, to: usize) -> Option<Vec<String>> {
        if let Some(one) = self.literal(from, to) {
            return Some(vec![one]);
        }
        let list = from < to
            && (self.code.is(from, "[") || self.code.is(from, "("))
            && self.pairs[from] == Some(to - 1);
        if !list {
            return None;
        }
        self.split(from + 1, to - 1, ",")
            .into_iter()
            .filter(|(a, b)| a < b)
            .map(|(a, b)| self.literal(a, b))
            .collect()
    }

    /// The key and value tokens of the dict literal at `from..to`, the keys
    /// plain texts.
    fn dict(&self, from: usize, to: usize) -> Option<Vec<(String, usize, usize)>> {
        if from >= to || !self.code.is(from, "{") || self.pairs[from] != Some(to - 1) {
            return None;
        }
        self.split(from + 1, to - 1, ",")
            .into_iter()
            .filter(|(a, b)| a < b)
            .map(|(a, b)| {
                let colon = self.find(a, b, ":")?;
                Some((self.literal(a, colon)?, colon + 1, b))
            })
            .collect()
    }

    /// The type of the expression `from..to`.
    fn value(&self, env: &Env, from: usize, to: usize) -> Option<Type> {
        let code = self.code;
        if from >= to {
            return None;
        }
        let (mut comma, mut operator) = (false, false);
        for i in self.top(from, to) {
            match code.tokens[i].kind {
                // `a if b else c`, `lambda`, `not`, `in`: not followed.
                TokenKind::Keyword => return None,
                TokenKind::Punct => match code.text(i) {
                    "," => comma = true,
                    ":" | ";" => return None,
                    t if "+-*/%&|^~<>=!@".contains(t) => operator = true,
                    _ => {}
                },
                _ => {}
            }
        }
        if comma {
            return Some(Type::Tuple(
                self.split(from, to, ",")
                    .into_iter()
                    .filter(|(a, b)| a < b)
                    .map(|(a, b)| self.value(env, a, b))
                    .collect(),
            ));
        }
        if operator {
            return self.calculated(env, from, to);
        }
        self.chain(env, from, to)
    }

    /// `df["a"] > 3`, `a + b`: a column with anything is a column, a table
    /// with anything is a table.
    fn calculated(&self, env: &Env, from: usize, to: usize) -> Option<Type> {
        let mut out = None;
        let mut start = from;
        let ends = self
            .top(from, to)
            .filter(|i| {
                self.code.tokens[*i].kind == TokenKind::Punct
                    && "+-*/%&|^~<>=!@".contains(self.code.text(*i))
            })
            .chain([to]);
        for end in ends {
            match self.chain(env, start, end) {
                Some(Type::Frame(f)) => return Some(Type::Frame(f)),
                Some(SERIES) => out = Some(SERIES),
                _ => {}
            }
            start = end + 1;
        }
        out
    }

    /// `plt.subplots(2)[1].flat`: a name, call or bracket and what follows.
    fn chain(&self, env: &Env, from: usize, to: usize) -> Option<Type> {
        let code = self.code;
        if from >= to {
            return None;
        }
        let mut i = from;
        let mut t: Type;
        if code.tokens[i].kind == TokenKind::String {
            t = Type::Text(self.literal(i, i + 1));
            i += 1;
        } else if code.is(i, "(") {
            let close = self.pairs[i]?;
            t = match self.comprehended(env, i, close) {
                Some(list) => list,
                None => self.value(env, i + 1, close)?,
            };
            i = close + 1;
        } else if code.is(i, "[") {
            let close = self.pairs[i]?;
            t = self.comprehended(env, i, close).unwrap_or_else(|| {
                let items: Vec<Option<Type>> = self
                    .split(i + 1, close, ",")
                    .into_iter()
                    .filter(|(a, b)| a < b)
                    .map(|(a, b)| self.value(env, a, b))
                    .collect();
                Type::many(common(&items))
            });
            i = close + 1;
        } else if code.is_name(i) {
            let name = code.text(i);
            if let Some(known) = env.names.get(name) {
                t = known.clone();
                i += 1;
            } else if let Some(module) = self.imports.module_of(name) {
                // `plt.subplots(...)`
                if i + 3 >= to || !code.is(i + 1, ".") || !code.is(i + 3, "(") {
                    return None;
                }
                let f = find_function(self.functions, module, code.text(i + 2))?;
                t = self.module_call(env, f, &self.args(i + 3)?)?;
                i = self.pairs[i + 3]? + 1;
            } else if i + 1 < to && code.is(i + 1, "(") {
                let args = self.args(i + 1)?;
                t = match imported_function(self.imports, self.functions, name) {
                    Some(f) => self.module_call(env, f, &args)?,
                    None => self.builtin_call(env, name, &args)?,
                };
                i = self.pairs[i + 1]? + 1;
            } else {
                return None;
            }
        } else {
            return None;
        }
        while i < to {
            if code.is(i, ".") && i + 1 < to && code.is_name(i + 1) {
                let name = code.text(i + 1);
                if i + 2 < to && code.is(i + 2, "(") {
                    t = self.method(env, &t, name, &self.args(i + 2)?)?;
                    i = self.pairs[i + 2]? + 1;
                } else {
                    t = self.attribute(&t, name)?;
                    i += 2;
                }
            } else if code.is(i, "[") {
                let close = self.pairs[i]?;
                t = self.picked(env, &t, i + 1, close)?;
                i = close + 1;
            } else {
                return None;
            }
        }
        Some(t)
    }

    /// `[x for x in y]`, as a list of what `x` is.
    fn comprehended(&self, env: &Env, open: usize, close: usize) -> Option<Type> {
        let first = self.find(open + 1, close, "for")?;
        let mut env = env.clone();
        let loops: Vec<usize> = self
            .top(open + 1, close)
            .filter(|i| self.code.is(*i, "for"))
            .collect();
        for at in loops {
            self.comprehension(&mut env, at, close);
        }
        Some(Type::many(self.value(&env, open + 1, first)))
    }

    fn arg<'b, 'c>(args: &'b [Arg<'c>], place: usize, name: &str) -> Option<&'b Arg<'c>> {
        args.iter()
            .find(|a| a.name == Some(name))
            .or_else(|| args.iter().take_while(|a| a.name.is_none()).nth(place))
    }

    fn module_call(&self, env: &Env, f: &ScriptFunctionDoc, args: &[Arg]) -> Option<Type> {
        let first = || {
            args.first()
                .filter(|a| a.name.is_none())
                .and_then(|a| self.value(env, a.from, a.to))
        };
        match (f.module.as_str(), f.name.as_str()) {
            ("matplotlib.pyplot", "subplots") => {
                let axes = self.subplots(args)?;
                Some(Type::Tuple(vec![
                    Some(Type::Object(ScriptType::Figure)),
                    Some(axes),
                ]))
            }
            ("pandas", "read_csv") => Some(Type::Frame(self.read_csv(args))),
            ("pandas", "DataFrame") => {
                let named = args.iter().find(|a| a.name == Some("columns"));
                let columns = match (named, args.first()) {
                    (Some(a), _) => self.literals(a.from, a.to),
                    (None, Some(a)) if a.name.is_none() || a.name == Some("data") => self
                        .dict(a.from, a.to)
                        .map(|d| d.into_iter().map(|(k, ..)| k).collect()),
                    _ => None,
                };
                Some(columns.map_or(FRAME, |c| Type::Frame(Frame::with(c))))
            }
            ("pandas", "concat") => match first()?.item()? {
                // axis=1 puts the columns side by side.
                Type::Frame(f) if args.len() == 1 => Some(Type::Frame(f)),
                Type::Frame(_) => Some(FRAME),
                SERIES if !args.iter().any(|a| a.name == Some("axis")) => Some(SERIES),
                _ => None,
            },
            ("pandas", "merge") => match first() {
                Some(Type::Frame(left)) => {
                    Some(Type::Frame(self.merged(env, &left, args.get(1..)?)))
                }
                _ => Some(FRAME),
            },
            ("pandas", "to_numeric" | "isna" | "isnull" | "notna" | "notnull") => {
                first().filter(|t| matches!(t, Type::Frame(_)) || *t == SERIES)
            }
            _ => f.gives.map(Type::of),
        }
    }

    /// The chart's columns when it is the chart's table.
    fn read_csv(&self, args: &[Arg]) -> Frame {
        let other = ["usecols", "index_col"];
        let Some(table) = self.table else {
            return Frame::default();
        };
        let path = args
            .first()
            .filter(|a| a.name.is_none() || a.name == Some("filepath_or_buffer"))
            .and_then(|a| self.literal(a.from, a.to));
        let is = path.is_some_and(|p| p.strip_prefix("./").unwrap_or(&p) == table.file);
        if !is
            || args
                .iter()
                .any(|a| a.name.is_some_and(|n| other.contains(&n)))
        {
            return Frame::default();
        }
        Frame::with(table.columns.clone())
    }

    /// The axes of `plt.subplots(rows, columns)`.
    fn subplots(&self, args: &[Arg]) -> Option<Type> {
        if args.iter().any(|a| a.name == Some("squeeze")) {
            return Some(Type::AxesArray(None));
        }
        // How many: `None` only the run knows.
        let count = |place, name| match Self::arg(args, place, name) {
            None => Some(1),
            Some(a) if a.to == a.from + 1 => self.code.text(a.from).parse::<u32>().ok(),
            Some(_) => None,
        };
        Some(match (count(0, "nrows"), count(1, "ncols")) {
            (Some(1), Some(1)) => AXES,
            (Some(1), _) | (_, Some(1)) => Type::AxesArray(Some(1)),
            (Some(_), Some(_)) => Type::AxesArray(Some(2)),
            _ => Type::AxesArray(None),
        })
    }

    fn builtin_call(&self, env: &Env, name: &str, args: &[Arg]) -> Option<Type> {
        let items = |a: &Arg| self.value(env, a.from, a.to).and_then(|t| t.item());
        match name {
            "enumerate" => Some(Type::many(Some(Type::Tuple(vec![
                None,
                items(args.first()?),
            ])))),
            "zip" => Some(Type::many(Some(Type::Tuple(
                args.iter()
                    .filter(|a| a.name.is_none())
                    .map(items)
                    .collect(),
            )))),
            "list" | "sorted" | "reversed" | "tuple" => {
                Some(Type::many(args.first().and_then(items)))
            }
            "str" => Some(Type::Text(None)),
            _ => None,
        }
    }

    /// The columns of `left` joined with the table of the first argument.
    fn merged(&self, env: &Env, left: &Frame, args: &[Arg]) -> Frame {
        let right = args
            .first()
            .and_then(|a| match self.value(env, a.from, a.to) {
                Some(Type::Frame(f)) => f.columns,
                _ => None,
            });
        let (Some(mine), Some(other)) = (&left.columns, right) else {
            return left.clone();
        };
        let on: Vec<String> = Self::arg(args, 2, "on")
            .and_then(|a| self.literals(a.from, a.to))
            .unwrap_or_default();
        // In both tables and not joined on: they get `_x` and `_y`.
        let twice = |c: &String, others: &[String]| others.contains(c) && !on.contains(c);
        let mut all: Vec<String> = mine.iter().filter(|c| !twice(c, &other)).cloned().collect();
        all.extend(
            other
                .iter()
                .filter(|c| !mine.contains(c))
                .cloned()
                .collect::<Vec<_>>(),
        );
        Frame::with(all)
    }

    fn method(&self, env: &Env, t: &Type, name: &str, args: &[Arg]) -> Option<Type> {
        // Refused and unknown methods give nothing.
        let doc = self.member(t.members()?, name)?;
        let first = args.first();
        let starts_with = |a: Option<&Arg>, brackets: &[&str]| {
            a.is_some_and(|a| brackets.iter().any(|b| self.code.is(a.from, b)))
        };
        let given = |name: &str| args.iter().find(|a| a.name == Some(name));
        let texts = |a: Option<&Arg>| a.and_then(|a| self.literals(a.from, a.to));
        match t {
            Type::Frame(f) => {
                let same = || Some(Type::Frame(f.clone()));
                match name {
                    "iterrows" | "items" => {
                        Some(Type::many(Some(Type::Tuple(vec![None, Some(SERIES)]))))
                    }
                    "groupby" => Some(Type::Groups {
                        table: f.clone(),
                        single: false,
                        flat: given("as_index").is_some(),
                    }),
                    "merge" => Some(Type::Frame(self.merged(env, f, args))),
                    "head" | "tail" | "copy" | "dropna" | "drop_duplicates" | "sort_values"
                    | "sort_index" | "fillna" | "astype" | "round" | "isna" | "isnull"
                    | "notna" | "notnull" | "reset_index" => same(),
                    "assign" => Some(Type::Frame(
                        f.and(args.iter().filter_map(|a| a.name).map(str::to_string)),
                    )),
                    "drop" | "set_index" => {
                        let gone = if name == "drop" {
                            given("columns")
                        } else {
                            first
                        };
                        let Some(gone) = gone else {
                            // Rows, or columns with axis=1.
                            return if given("axis").is_some() {
                                Some(FRAME)
                            } else {
                                same()
                            };
                        };
                        let (Some(columns), Some(gone)) = (&f.columns, texts(Some(gone))) else {
                            return Some(FRAME);
                        };
                        Some(Type::Frame(Frame::with(
                            columns
                                .iter()
                                .filter(|c| !gone.contains(c))
                                .cloned()
                                .collect(),
                        )))
                    }
                    "rename" => {
                        let Some(new) = given("columns") else {
                            return same();
                        };
                        let (Some(columns), Some(new)) = (&f.columns, self.dict(new.from, new.to))
                        else {
                            return Some(FRAME);
                        };
                        let renamed: Option<Vec<String>> = columns
                            .iter()
                            .map(|c| match new.iter().find(|(old, ..)| old == c) {
                                Some((_, from, to)) => self.literal(*from, *to),
                                None => Some(c.clone()),
                            })
                            .collect();
                        Some(renamed.map_or(FRAME, |c| Type::Frame(Frame::with(c))))
                    }
                    _ => doc.gives.map(Type::of),
                }
            }
            Type::Object(ScriptType::Series) => match name {
                "agg" | "aggregate" | "quantile" => {
                    starts_with(first, &["[", "("]).then_some(SERIES)
                }
                "reset_index" => match given("drop") {
                    None => Some(FRAME),
                    Some(a) if self.code.is(a.from, "True") => Some(SERIES),
                    Some(_) => None,
                },
                _ => doc.gives.map(Type::of),
            },
            Type::Groups {
                table,
                single,
                flat,
            } => match name {
                "get_group" => (!single).then(|| Type::Frame(table.clone())),
                "transform" => Some(if *single { SERIES } else { FRAME }),
                "agg" | "aggregate" if *single && !flat => {
                    if first?.name.is_some() || starts_with(first, &["[", "(", "{"]) {
                        Some(FRAME)
                    } else {
                        (self.code.tokens[first?.from].kind == TokenKind::String).then_some(SERIES)
                    }
                }
                "agg" | "aggregate" => Some(FRAME),
                _ if *flat => Some(FRAME),
                _ => doc.gives.map(Type::of),
            },
            Type::AxesArray(dims) => match name {
                "flatten" | "ravel" => Some(Type::AxesArray(Some(1))),
                "tolist" => (*dims == Some(1)).then(|| Type::many(Some(AXES))),
                _ => None,
            },
            _ => doc.gives.map(Type::of),
        }
    }

    fn attribute(&self, t: &Type, name: &str) -> Option<Type> {
        let doc = self.member(t.members()?, name);
        match (t, name) {
            (Type::Frame(f), "loc" | "iloc") => Some(Type::FrameRows(f.clone())),
            (Type::Frame(_), "columns") => Some(Type::Names),
            (Type::Object(ScriptType::Series), "loc" | "iloc") => Some(Type::SeriesRows),
            (Type::AxesArray(_), "flat") => Some(Type::AxesArray(Some(1))),
            (Type::Object(ScriptType::Figure), "axes") => Some(Type::many(Some(AXES))),
            // `df.area_px`: no member, so a column.
            (Type::Frame(_), _) if doc.is_none() => Some(SERIES),
            (
                Type::Groups {
                    table,
                    single: false,
                    flat,
                },
                _,
            ) if doc.is_none() => Some(Type::Groups {
                table: table.clone(),
                single: true,
                flat: *flat,
            }),
            // A method that is not called has no members here.
            _ => doc
                .filter(|d| !d.signature.contains('('))
                .and_then(|d| d.gives)
                .map(Type::of),
        }
    }

    /// Whether the index `from..to` picks several rows or columns (a slice,
    /// a list, a condition) or one; `None` unclear.
    fn several(&self, env: &Env, from: usize, to: usize) -> Option<bool> {
        if self.find(from, to, ":").is_some() {
            return Some(true);
        }
        let digits = to
            .checked_sub(1)
            .filter(|last| *last >= from)
            .is_some_and(|last| {
                self.code.tokens[last].kind == TokenKind::Number
                    && (last == from || (last == from + 1 && self.code.is(from, "-")))
            });
        if digits {
            return Some(false);
        }
        match self.value(env, from, to)? {
            SERIES | Type::Many(_) | Type::Names => Some(true),
            Type::Text(_) => Some(false),
            _ => None,
        }
    }

    /// `t[from..to]`
    fn picked(&self, env: &Env, t: &Type, from: usize, to: usize) -> Option<Type> {
        let slice = self.find(from, to, ":").is_some();
        let parts = self.split(from, to, ",");
        match t {
            Type::Frame(f) => {
                if slice {
                    return Some(Type::Frame(f.clone()));
                }
                match self.value(env, from, to)? {
                    Type::Text(_) => Some(SERIES),
                    // A condition keeps the columns, a list picks them.
                    SERIES => Some(Type::Frame(f.clone())),
                    Type::Many(_) | Type::Names => Some(Type::Frame(Frame {
                        columns: self.literals(from, to).map(Rc::new),
                    })),
                    _ => None,
                }
            }
            Type::Object(ScriptType::Series) | Type::SeriesRows => {
                self.several(env, from, to)?.then_some(SERIES)
            }
            Type::FrameRows(f) => {
                let rows = self.several(env, parts.first()?.0, parts.first()?.1);
                let Some((a, b)) = parts.get(1).copied() else {
                    return Some(if rows? {
                        Type::Frame(f.clone())
                    } else {
                        SERIES
                    });
                };
                match (rows?, self.several(env, a, b)?) {
                    (true, true) => Some(Type::Frame(Frame {
                        columns: self.literals(a, b).map(Rc::new),
                    })),
                    (false, false) => None,
                    _ => Some(SERIES),
                }
            }
            Type::Groups {
                table,
                single: false,
                flat,
            } => {
                let single = match self.value(env, from, to)? {
                    Type::Text(_) => true,
                    Type::Many(_) => false,
                    _ => return None,
                };
                Some(Type::Groups {
                    table: table.clone(),
                    single,
                    flat: *flat,
                })
            }
            Type::Object(ScriptType::StringMethods) => Some(SERIES),
            // Axes have no slices.
            Type::AxesArray(_) if slice => None,
            Type::AxesArray(Some(1)) => Some(AXES),
            Type::AxesArray(dims) if parts.len() == 1 => dims.map(|_| Type::AxesArray(Some(1))),
            Type::AxesArray(_) => Some(AXES),
            Type::Many(_) if slice => Some(t.clone()),
            Type::Many(item) => item.as_deref().cloned(),
            Type::Tuple(items) => {
                let i: usize = (to == from + 1)
                    .then(|| self.code.text(from).parse().ok())
                    .flatten()?;
                items.get(i).cloned().flatten()
            }
            _ => None,
        }
    }
}
