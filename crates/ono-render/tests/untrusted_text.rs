//! No path from value text to the terminal bypasses the sanitisation boundary, painted or not
//! (v0.7 §32.1, §32.2; ADR-1149). The unpainted layout is what `format table` and plugin views
//! draw with, and map keys and plugin column names are data like any cell (audit S6, S7, S8).

use ono_render::{Cell, Column, Layout, Renderer, Table, TreeNode, View};
use ono_value::{MapValue, Value};

const HOSTILE: &str = "x\u{1b}]52;c;cm0gLXJm\u{7}\u{1b}[2J\u{9b}31m\u{202e}y";

fn raw_control(lines: &[String]) -> Option<String> {
    lines
        .iter()
        .find(|line| {
            line.chars()
                .any(|character| character.is_control() || character == '\u{202e}')
        })
        .cloned()
}

#[test]
fn should_draw_a_hostile_column_header_inert_when_the_table_is_not_painted() {
    let table = Table::new(vec![Column::new(HOSTILE)]).with_row(vec![Cell::new("nginx")]);
    let lines = Layout::new(120).render(&table);
    assert_eq!(
        raw_control(&lines),
        None,
        "a header drove the terminal: {lines:?}"
    );
    assert!(
        lines[0].contains("\\u{1b}"),
        "and stayed visible: {lines:?}"
    );
}

#[test]
fn should_draw_a_hostile_cell_inert_when_the_table_is_not_painted() {
    let table = Table::new(vec![Column::new("NAME")]).with_row(vec![Cell::new(HOSTILE)]);
    let lines = Layout::new(120).render(&table);
    assert_eq!(
        raw_control(&lines),
        None,
        "a cell drove the terminal: {lines:?}"
    );
}

#[test]
fn should_draw_hostile_map_keys_inert_when_a_map_stream_is_laid_out_unpainted() {
    // `from json` of untrusted data, then `format table`: the keys become the header.
    let mut map = MapValue::new();
    map.insert(HOSTILE.into(), Value::string("v"));
    let values = vec![Value::Map(std::sync::Arc::new(map))];
    for view in [View::Table, View::List, View::Tree, View::Raw] {
        let lines = Layout::new(120).render_view(&Renderer::new(), &values, view);
        assert_eq!(
            raw_control(&lines),
            None,
            "{view:?} drew a raw control: {lines:?}"
        );
    }
}

#[test]
fn should_draw_a_hostile_tree_label_inert_when_the_tree_is_not_painted() {
    let tree = TreeNode::new(HOSTILE)
        .with_child(TreeNode::new(HOSTILE).with_key(HOSTILE).relation(HOSTILE));
    let lines = Layout::new(120).render_tree(&tree);
    assert_eq!(
        raw_control(&lines),
        None,
        "a label drove the terminal: {lines:?}"
    );
}
