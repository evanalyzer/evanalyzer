//! # memory
//!
//! What a run's values take, against [`Limits::max_memory`]. Every string,
//! list, tuple, dict and set counts when it is created or grows, also one
//! dropped again since: that costs next to nothing, and the same script is
//! refused on every computer. The interpreter asks [`exceeded`] with every
//! operation; what one operation alone could blow up (a huge text) asks
//! [`would_exceed`] first.
//!
//! Values nested in each other without end (`a = [a]` in a loop) must not
//! overflow the stack either: what walks into them asks [`nested`], and
//! [`crate::value::Value`] drops them piece by piece ([`drop_nested`]).
//!
//! [`Limits::max_memory`]: crate::Limits::max_memory
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use crate::value::Value;
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;

/// How deep values may nest where they are printed, compared or used as a
/// key (CPython: about 1000, then a `RecursionError`).
const MAX_VALUE_NESTING: u32 = 200;
/// Values dropped inside each other before the rest waits its turn.
const MAX_DROP_NESTING: u32 = 50;
/// The flags in [`DROPPING`].
const FINAL: u32 = 1 << 31;
const WAIT: u32 = 1 << 30;
/// The most one operation may add where the host is asked for more memory.
const MAX_AT_ONCE: usize = 512 << 20;
/// [`CREATED`] once the run has to end whatever the host says.
const ENDED: usize = usize::MAX;

/// About what a container or string takes besides its content.
const OVERHEAD: usize = 32;
/// An item of a list or tuple.
const ITEM: usize = std::mem::size_of::<crate::value::Value>();
/// An entry of a dict or set: its key, value(s), hash and place.
const ENTRY: usize = 80;

thread_local! {
    /// Created by the run on this thread, and its limit, in bytes.
    static CREATED: Cell<usize> = const { Cell::new(0) };
    static LIMIT: Cell<usize> = const { Cell::new(ENDED) };
    /// Past the limit the host is asked (`Limits::memory_from_host`).
    static FROM_HOST: Cell<bool> = const { Cell::new(false) };
    /// The run ends because its values are nested too deeply.
    static TOO_DEEP: Cell<bool> = const { Cell::new(false) };
    /// Open [`nested`] guards.
    static NESTING: Cell<u32> = const { Cell::new(0) };

    /// How many values are being dropped inside each other; with [`FINAL`]
    /// the next one dropped goes for real, with [`WAIT`] some are waiting.
    static DROPPING: Cell<u32> = const { Cell::new(0) };
    /// Never dropped itself (empty after each use): a value can still be
    /// dropped while its thread ends.
    static WAITING: ManuallyDrop<RefCell<Vec<Value>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// A value inside another one, until it is dropped.
pub(crate) struct Nested(());

impl Drop for Nested {
    fn drop(&mut self) {
        NESTING.set(NESTING.get() - 1);
    }
}

/// Asked before walking into a value's items. `None`: nested too deeply -
/// give up with any answer, the run ends with its next operation.
pub(crate) fn nested() -> Option<Nested> {
    let depth = NESTING.get();
    if depth >= MAX_VALUE_NESTING {
        TOO_DEEP.set(true);
        CREATED.set(ENDED);
        return None;
    }
    NESTING.set(depth + 1);
    Some(Nested(()))
}

pub(crate) fn too_deep() -> bool {
    TOO_DEEP.get()
}

/// Drops the last reference to a value holding others, without a stack
/// frame per level: from [`MAX_DROP_NESTING`] on they wait until the ones
/// around them are gone.
#[inline(never)]
pub(crate) fn drop_nested(v: &mut Value) {
    let depth = DROPPING.get();
    if depth & FINAL != 0 {
        // The caller's drop goes on with what is in it.
        DROPPING.set(depth & !FINAL);
        return;
    }
    let v = std::mem::take(v);
    let level = depth & !WAIT;
    if level >= MAX_DROP_NESTING {
        WAITING.with(|w| w.borrow_mut().push(v));
        DROPPING.set(depth | WAIT);
        return;
    }
    DROPPING.set((depth + 1) | FINAL);
    drop(v);
    let waiting = DROPPING.get() & WAIT;
    if level == 0 && waiting != 0 {
        drop_waiting();
        DROPPING.set(0);
    } else {
        DROPPING.set(level | waiting);
    }
}

fn drop_waiting() {
    while let Some(v) = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        let v = w.pop();
        if w.is_empty() && w.capacity() > 0 {
            *w = Vec::new();
        }
        v
    }) {
        DROPPING.set(1 | FINAL);
        drop(v);
    }
}

/// Counts for one run; the run around it (if any) goes on as before.
pub(crate) struct Run {
    created: usize,
    limit: usize,
    from_host: bool,
    too_deep: bool,
}

pub(crate) fn start(limit: Option<usize>, from_host: bool) -> Run {
    Run {
        from_host: FROM_HOST.replace(from_host),
        too_deep: TOO_DEEP.replace(false),
        created: CREATED.replace(0),
        limit: LIMIT.replace(limit.unwrap_or(ENDED - 1)),
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        CREATED.set(self.created);
        LIMIT.set(self.limit);
        FROM_HOST.set(self.from_host);
        TOO_DEEP.set(self.too_deep);
    }
}

/// Bytes created so far; `None` when the run has to end in any case.
pub(crate) fn created() -> Option<usize> {
    Some(CREATED.get()).filter(|c| *c != ENDED)
}

/// The run may create up to `limit` bytes now.
pub(crate) fn raise_limit(limit: usize) {
    LIMIT.set(limit.min(ENDED - 1));
}

/// Counts `bytes` a host keeps of a script's values (a recorded setting).
#[inline]
pub fn charge_memory(bytes: usize) {
    CREATED.set(CREATED.get().saturating_add(bytes));
}

#[inline]
pub(crate) fn text(len: usize) {
    charge_memory(len + OVERHEAD);
}

#[inline]
pub(crate) fn items(n: usize) {
    charge_memory(n * ITEM + OVERHEAD);
}

#[inline]
pub(crate) fn entries(n: usize) {
    charge_memory(n * ENTRY + OVERHEAD);
}

/// A table, column or array of `items` values.
#[inline]
pub(crate) fn cells(n: usize) {
    charge_memory(n * size_of::<f64>() + OVERHEAD);
}

/// The run created more than its limit.
#[inline]
pub(crate) fn exceeded() -> bool {
    CREATED.get() > LIMIT.get()
}

/// `bytes` more would: the run ends with its next operation, so what asks
/// can give up at once.
pub(crate) fn would_exceed(bytes: usize) -> bool {
    let over = if FROM_HOST.get() {
        bytes > MAX_AT_ONCE
    } else {
        CREATED.get().saturating_add(bytes) > LIMIT.get()
    };
    if over {
        CREATED.set(ENDED);
    }
    over
}
