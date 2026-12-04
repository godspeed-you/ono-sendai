//! A point between an object's check and its use, for this crate's own unit tests (ADR-1401).
//!
//! A capture states an object and then opens it to read it, and nothing between the two waits on
//! anything a test controls. The race §43.5 is about therefore has no natural moment a test can
//! use. This module is that moment: the walk calls [`reached`] with the path it has just stated,
//! and a test that [`arrange`]d an action for that path changes the tree there, once. The module
//! and every call to it exist only in the unit-test build of this crate.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

type Arranged = (PathBuf, Box<dyn FnOnce()>);

thread_local! {
    static ARRANGED: RefCell<Option<Arranged>> = const { RefCell::new(None) };
}

/// Runs `action` once, on this thread, when the walk reaches `path`.
pub(crate) fn arrange(path: &Path, action: impl FnOnce() + 'static) {
    ARRANGED.with(|arranged| *arranged.borrow_mut() = Some((path.to_path_buf(), Box::new(action))));
}

/// Called by the walk between stating `path` and using it.
pub(crate) fn reached(path: &Path) {
    let due = ARRANGED.with(|arranged| {
        let mut arranged = arranged.borrow_mut();
        if arranged.as_ref().is_some_and(|(at, _)| at == path) {
            arranged.take()
        } else {
            None
        }
    });
    if let Some((_, action)) = due {
        action();
    }
}
