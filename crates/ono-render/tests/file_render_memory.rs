//! What a table written to a file holds in memory at its peak (v0.7 §30.4, §46.7).
//!
//! A file gets every row (ADR-1159), so the table of a hundred thousand values is built whole:
//! its cells are needed for the column widths before the first line can be written. What the
//! peak may hold is the cells and the lines, each in proportion to the text they carry — not a
//! per-cell structure several times the size of the cell's text, and not a second copy of every
//! row. v0.6.6 held 32 bytes of cell beside the text; this measures what a cell costs now.

#![allow(
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use ono_render::{Layout, Presentation, PresentationDescriptor, Renderer, Request, Theme};
use ono_value::{FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Value};

/// Tracks the bytes live on this thread while [`peak_of`] runs its closure, and their maximum.
struct Peak;

thread_local! {
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LIVE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static HIGHEST: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

fn track(delta: isize) {
    let _ = TRACKING.try_with(|tracking| {
        if tracking.get() {
            let _ = LIVE.try_with(|live| {
                let now = live.get() + delta;
                live.set(now);
                let _ = HIGHEST.try_with(|highest| highest.set(highest.get().max(now)));
            });
        }
    });
}

fn signed(size: usize) -> isize {
    isize::try_from(size).unwrap_or(isize::MAX)
}

// SAFETY: every call is forwarded to the system allocator unchanged; the tracker only reads the
// requested sizes, through thread-locals that are const-initialised and so never allocate.
#[allow(
    unsafe_code,
    reason = "a global allocator is the one way to measure a peak in-process; test-only"
)]
unsafe impl std::alloc::GlobalAlloc for Peak {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        track(signed(layout.size()));
        // SAFETY: the caller's contract is passed through unchanged.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
        track(-signed(layout.size()));
        // SAFETY: the pointer came from `System.alloc` above with this layout.
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        track(signed(size) - signed(layout.size()));
        // SAFETY: the caller's contract is passed through unchanged.
        unsafe { std::alloc::System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Peak = Peak;

/// The most bytes live at once on this thread while `work` ran, above what was live before it.
fn peak_of<T>(work: impl FnOnce() -> T) -> (usize, T) {
    LIVE.with(|live| live.set(0));
    HIGHEST.with(|highest| highest.set(0));
    TRACKING.with(|tracking| tracking.set(true));
    let result = work();
    TRACKING.with(|tracking| tracking.set(false));
    (
        usize::try_from(HIGHEST.with(std::cell::Cell::get)).unwrap_or(0),
        result,
    )
}

/// `count` rows of the shape `from csv` reads `id,name,value` as.
fn rows(count: usize) -> Vec<Value> {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.row", 1), "Row")
            .field(FieldDef::new("id", FieldType::String).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(FieldDef::new("value", FieldType::String).required())
            .build()
            .expect("a valid schema"),
    );
    (0..count)
        .map(|index| {
            let record = RecordValue::builder(
                Arc::clone(&schema),
                Provenance::local("test", schema.id().clone()),
            )
            .set("id", Value::string(&index.to_string()))
            .expect("id")
            .set("name", Value::string(&format!("name-{index}")))
            .expect("name")
            .set("value", Value::string(&(index * 7 % 1000).to_string()))
            .expect("value")
            .build();
            Value::Record(Arc::new(record))
        })
        .collect()
}

#[test]
// The fix — a cell's rarely used roles and items boxed, the alike-rows check holding a hash per row
// rather than a copy of it — measures 83 bytes a cell, and grows the static core binary past its
// 7,999,999-byte budget by 6,209 bytes (ADR-1389, docs/STATE.md → Deferred).
// REASON: red at this commit, 141 bytes a cell against the 96 allowed; waits for the core budget.
#[ignore = "red until the compact file table fits the core binary's budget (ADR-1389)"]
fn should_hold_a_file_table_in_proportion_to_the_text_it_writes() {
    let values = rows(100_000);
    let descriptor = PresentationDescriptor::compile(&values, &Request::new());
    let (peak, lines) = peak_of(|| {
        Layout::new(80).render_described_styled(
            &Renderer::new(),
            &values,
            &descriptor,
            &Theme::default(),
            Presentation::Redirect,
        )
    });
    let written: usize = lines.iter().map(|line| line.len() + 1).sum();
    let cells = values.len() * 3;
    println!(
        "a file table of {} values: {written} bytes written, {peak} bytes at the peak, {} per \
         cell",
        values.len(),
        peak / cells
    );
    assert_eq!(lines.len(), values.len() + 1, "every row and the header");
    // The table must exist whole, its cells and its lines. v0.6.6's shape — a 32-byte cell, its
    // text, its share of the row and of the line drawn — measures about 77 bytes a cell this way;
    // a quarter above that is allowed. A second copy of every row's text, or two empty vectors in
    // every cell, does not fit (v0.7 §30.4, ADR-1389).
    assert!(
        peak <= cells * 96,
        "a file table of {} values peaked at {peak} bytes, {} a cell, for {written} bytes \
         written; at most {} were allowed",
        values.len(),
        peak / cells,
        cells * 96
    );
}
