//! # csv_reader
//!
//! The records of a CSV file one after the other, as pandas' C parser cuts
//! them: quoted fields may span lines, blank lines are skipped, `\r` is
//! dropped. Read piece by piece - neither the file nor its cells are held
//! in memory, only the current record.
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-14
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::io::{BufRead, BufReader, Read};

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Before a field's first character: a `"` quotes it.
    Start,
    Field,
    Quoted,
    /// After a `"` in a quoted field: a second one is the character,
    /// anything else goes on behind the field's end.
    Quote,
}

pub(super) struct CsvReader<'a> {
    input: BufReader<Box<dyn Read + 'a>>,
    sep: Vec<u8>,
    /// The current record's fields one after the other, where each ends.
    text: Vec<u8>,
    ends: Vec<usize>,
    /// The line the reader is on and the one the record started on, from 1.
    line: usize,
    start_line: usize,
}

impl<'a> CsvReader<'a> {
    pub(super) fn new(input: Box<dyn Read + 'a>, sep: char) -> Self {
        CsvReader {
            input: BufReader::with_capacity(1 << 16, input),
            sep: sep.to_string().into_bytes(),
            text: Vec::new(),
            ends: Vec::new(),
            line: 1,
            start_line: 1,
        }
    }

    /// The line the current record starts on, from 1.
    pub(super) fn record_line(&self) -> usize {
        self.start_line
    }

    pub(super) fn len(&self) -> usize {
        self.ends.len()
    }

    /// Field `i` of the current record (`None`: the record is shorter);
    /// an error if it isn't UTF-8.
    pub(super) fn field(&self, i: usize) -> Option<Result<&str, std::str::Utf8Error>> {
        let end = *self.ends.get(i)?;
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        Some(std::str::from_utf8(&self.text[start..end]))
    }

    fn end_field(&mut self) {
        self.ends.push(self.text.len());
    }

    /// Reads the next record; `false` at the end of the file.
    pub(super) fn next(&mut self) -> std::io::Result<bool> {
        self.text.clear();
        self.ends.clear();
        self.start_line = self.line;
        let mut state = State::Start;
        // Anything in this line: else it is blank.
        let mut any = false;
        let sep_last = self.sep.last().copied().unwrap_or(b',');
        let sep_before = self.sep.len().saturating_sub(1);
        loop {
            let chunk = self.input.fill_buf()?;
            if chunk.is_empty() {
                if any {
                    self.end_field();
                }
                return Ok(any);
            }
            let mut at = 0;
            let mut ended = false;
            while at < chunk.len() {
                let rest = &chunk[at..];
                if state == State::Quoted {
                    let n = rest.iter().position(|b| *b == b'"');
                    let part = &rest[..n.unwrap_or(rest.len())];
                    self.text.extend_from_slice(part);
                    self.line += part.iter().filter(|b| **b == b'\n').count();
                    at += part.len();
                    if n.is_some() {
                        state = State::Quote;
                        at += 1;
                    }
                    continue;
                }
                // Characters without a meaning at once.
                let n = rest
                    .iter()
                    .position(|b| *b == sep_last || matches!(b, b'\n' | b'\r' | b'"'))
                    .unwrap_or(rest.len());
                if n > 0 {
                    self.text.extend_from_slice(&rest[..n]);
                    at += n;
                    state = State::Field;
                    any = true;
                    continue;
                }
                at += 1;
                match rest[0] {
                    b'"' if state == State::Quote => {
                        self.text.push(b'"');
                        state = State::Quoted;
                    }
                    b'"' if state == State::Start => {
                        state = State::Quoted;
                        any = true;
                    }
                    b'\r' => {
                        if state == State::Quote {
                            state = State::Field;
                        }
                    }
                    b'\n' => {
                        self.line += 1;
                        if any {
                            ended = true;
                            break;
                        }
                        self.start_line = self.line;
                        state = State::Start;
                    }
                    b => {
                        let field = self.ends.last().copied().unwrap_or(0);
                        let before = self.text.len() - sep_before.min(self.text.len());
                        any = true;
                        if b == sep_last
                            && before >= field
                            && self.text[before..] == self.sep[..sep_before]
                        {
                            self.text.truncate(before);
                            self.ends.push(before);
                            state = State::Start;
                        } else {
                            self.text.push(b);
                            state = State::Field;
                        }
                    }
                }
            }
            self.input.consume(at);
            if ended {
                self.end_field();
                return Ok(true);
            }
        }
    }
}
