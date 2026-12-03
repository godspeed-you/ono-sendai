//! One stable sort for the short, cold lists the shell orders (ADR-1390).
//!
//! `<[T]>::sort_by` with a closure is a fresh copy of the standard library's stable sort for every
//! call site — the closure is part of its type — at about four and a half kilobytes each in the
//! static core build, whose size has a budget (ADR-0863). [`sort_stable_by`] orders the indices
//! of a slice with the comparison behind a trait object, so every caller shares the one copy that
//! sorts `usize`, and then moves the elements into that order. The result is exactly
//! `sort_by`'s: a stable sort of the indices keeps equal elements in the order they came.
//!
//! A comparison costs an indirect call more than `sort_by`'s, so a hot sort of user data — the
//! `sort` transform — keeps its own.

use std::cmp::Ordering;

/// Sorts `items` stably by `compare`, as `items.sort_by(compare)` would.
pub fn sort_stable_by<T>(items: &mut [T], compare: &dyn Fn(&T, &T) -> Ordering) {
    let mut order = sorted_indices(items.len(), &|left, right| {
        compare(&items[left], &items[right])
    });
    // `order[i]` names the element that belongs at `i`. Each cycle of the permutation is walked
    // once, carrying the element that started it along by swaps; a visited place is marked.
    for start in 0..order.len() {
        let mut current = start;
        loop {
            let next = order[current];
            if next == usize::MAX {
                break;
            }
            order[current] = usize::MAX;
            if next == start {
                break;
            }
            items.swap(current, next);
            current = next;
        }
    }
}

/// The indices `0..len` in the stable order `compare` gives them: the one instantiation of the
/// standard sort every caller of [`sort_stable_by`] shares.
#[inline(never)]
fn sorted_indices(len: usize, compare: &dyn Fn(usize, usize) -> Ordering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..len).collect();
    order.sort_by(|left, right| compare(*left, *right));
    order
}
