//! # memory
//!
//! What a run's values take, against [`Limits::max_memory`]. Every string,
//! list, tuple, dict and set counts when it is created or grows, also one
//! dropped again since: that costs next to nothing, and the same script is
//! refused on every computer. The interpreter asks [`exceeded`] with every
//! operation; what one operation alone could blow up (a huge text) asks
//! [`would_exceed`] first.
//!
//! [`Limits::max_memory`]: crate::Limits::max_memory
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-13
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use std::cell::Cell;

/// About what a container or string takes besides its content.
const OVERHEAD: usize = 32;
/// An item of a list or tuple.
const ITEM: usize = std::mem::size_of::<crate::value::Value>();
/// An entry of a dict or set: its key, value(s), hash and place.
const ENTRY: usize = 80;

thread_local! {
    /// Created by the run on this thread, and its limit, in bytes.
    static CREATED: Cell<usize> = const { Cell::new(0) };
    static LIMIT: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Counts for one run; the run around it (if any) goes on as before.
pub(crate) struct Run {
    created: usize,
    limit: usize,
}

pub(crate) fn start(limit: Option<usize>) -> Run {
    Run {
        created: CREATED.replace(0),
        limit: LIMIT.replace(limit.unwrap_or(usize::MAX)),
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        CREATED.set(self.created);
        LIMIT.set(self.limit);
    }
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

/// The run created more than its limit.
#[inline]
pub(crate) fn exceeded() -> bool {
    CREATED.get() > LIMIT.get()
}

/// `bytes` more would: the run ends with its next operation, so what asks
/// can give up at once.
pub(crate) fn would_exceed(bytes: usize) -> bool {
    let over = CREATED.get().saturating_add(bytes) > LIMIT.get();
    if over {
        CREATED.set(usize::MAX);
    }
    over
}
