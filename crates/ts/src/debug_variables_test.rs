use super::*;

const SOURCE: &str = r#"import { a as total } from './a';

let order = null;

class Order {
    constructor(id, { note = 'n', lines: [first, ...others] }, rate = order) {
        this.id = id;
        console.log(note, first, others, rate);
    }
}

export function outer(order, unused) {
    const count = 1;
    var found = 0;
    for (const item of order.items) {
        const count = item.count;
        found += count;
    }
    const inner = step => {
        return count + step + this.size;
    };
    try {
        inner(order?.customer.name);
    } catch (error) {
        console.log(error);
    }
    return { order, sum: total(found) };
}

function other(order) {
    return order.id + total;
}
"#;

/// What the last character of `at`, first found in the source, names while the
/// program is paused at `paused`.
fn path(at: &str, paused: &str) -> Option<DebugVariablePath> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()).unwrap();
    let tree = parser.parse(SOURCE, None).unwrap();
    assert!(!tree.root_node().has_error());
    let byte = SOURCE.find(at).unwrap_or_else(|| panic!("no {at}")) + at.len() - 1;
    variable_path(&tree, SOURCE, byte, SOURCE.find(paused).unwrap_or_else(|| panic!("no {paused}")))
}

#[track_caller]
fn is(at: &str, paused: &str, names: &[&str]) {
    assert_eq!(path(at, paused), Some(DebugVariablePath::listed(names.iter().copied())), "{at}");
}

#[test]
fn a_name_is_that_of_the_paused_frame() {
    is("of order", "return { order", &["order"]);
    is("of order.items", "return { order", &["order", "items"]);
    is("inner(order?.customer.name", "return { order", &["order", "customer", "name"]);
    is("return { order", "return { order", &["order"]);
    is("total(found", "return { order", &["found"]);
    is("sum: total", "return { order", &["total"]);
    is("this", "console.log(note", &["this"]);
    is("this.id", "console.log(note", &["this", "id"]);
    for name in ["note, first", "log(note", "note, first, others", "others, rate"] {
        is(name, "console.log(note", &[name.rsplit([' ', '(']).next().unwrap()]);
    }
}

#[test]
fn another_functions_variable_or_another_blocks_is_not() {
    assert_eq!(path("return order.id", "return { order"), None);
    assert_eq!(path("let order", "return { order"), None);
    // The loop's own `count`, and the one around it.
    assert_eq!(path("found += count", "return { order"), None);
    assert_eq!(path("const count", "found += count"), None);
    is("found += count", "found += count", &["count"]);
    is("const count", "return { order", &["count"]);
    is("for (const item", "found += count", &["item"]);
    assert_eq!(path("for (const item", "return { order"), None);
    assert_eq!(path("log(error", "return { order"), None);
    is("log(error", "console.log(error", &["error"]);
}

#[test]
fn a_function_has_those_around_it_that_it_uses() {
    is("const count", "return count + step", &["count"]);
    is("+ step", "return count + step", &["step"]);
    assert_eq!(path("var found", "return count + step"), None);
    // `this` is that of the function around an arrow.
    is("this.size", "return { order", &["this", "size"]);
    assert_eq!(path("this.id", "return { order"), None);
}

#[test]
fn what_names_no_variable_has_none() {
    for at in ["export function outer", "class Order", "{ a", "'n", "lines"] {
        assert_eq!(path(at, "console.log(note"), None, "{at}");
    }
}
