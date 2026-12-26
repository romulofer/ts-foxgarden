//! Finding the tests in a file for the run gutter: the `describe` / `suite`
//! blocks and `test` / `it` calls of Jest, Vitest, Bun and `node:test`, and
//! Playwright's `test.describe` / `test`, which share one shape,
//! `test("name", () => { ... })`. A table of tests (`test.each(rows)("name %s", ...)`)
//! gets one marker that runs every row: its name is a pattern, which
//! [`crate::run`] turns into one that matches each row's name.
//!
//! Syntactic, like [`crate::main_guard`], so the markers are there the instant
//! the file opens. The entry point is `<file>::<outer>::<inner>`: the file, then
//! the names of the blocks the test sits in, then its own.

use std::path::Path;

use fg_extension::{RunKind, RunTarget, Walk, walk_tree};
use tree_sitter::{Node, Tree};

/// Calls that open a group of tests: Jest, Vitest, Bun and `node:test`'s
/// `describe` / `suite`, and Playwright's `test.describe` (also run in order,
/// `serial`, or at once, `parallel`).
const GROUPS: [&str; 5] = ["describe", "suite", "test.describe", "test.describe.serial", "test.describe.parallel"];
/// Calls that are one test.
const TESTS: [&str; 2] = ["test", "it"];
/// What separates the parts of an entry point's name.
pub(crate) const SEPARATOR: &str = "::";

/// The markers for `file`, in source order, when it is a test file: a marker on
/// each group and each test. Tests nested in a `describe` carry its name.
pub(crate) fn test_targets(tree: &Tree, source: &str, file: &Path) -> Vec<RunTarget> {
    if !is_test_file(file) {
        return Vec::new();
    }
    let mut out = Vec::new();
    visit(tree.root_node(), source, &file.display().to_string(), &mut out);
    out
}

/// Kinds a test call can sit under: statements of the file, and the body of
/// the callback of another call. Anything else (a class, an object literal)
/// is not looked into, so the walk follows the file's test structure rather
/// than its size.
fn can_hold_tests(kind: &str) -> bool {
    matches!(
        kind,
        "program" | "expression_statement" | "statement_block" | "call_expression" | "arguments" | "arrow_function" | "function_expression" | "function"
    )
}

/// Walks `root` for test calls, each named under the groups enclosing it.
/// `groups` holds each open group with its depth: a node at or above a
/// group's depth is past that group's callback.
fn visit(root: Node, source: &str, path: &str, out: &mut Vec<RunTarget>) {
    let mut groups: Vec<(usize, String)> = Vec::new();
    walk_tree(root, |node, depth| {
        if depth > 0 && (!node.is_named() || !can_hold_tests(node.kind())) {
            return Walk::Skip;
        }
        while groups.last().is_some_and(|(open_at, _)| *open_at >= depth) {
            groups.pop();
        }
        if node.kind() == "call_expression"
            && let Some((kind, name)) = test_call(node, source)
        {
            let mut parts: Vec<&str> = groups.iter().map(|(_, group)| group.as_str()).collect();
            parts.push(&name);
            out.push(RunTarget {
                line: node.start_position().row,
                kind,
                entry_point: format!("{path}{SEPARATOR}{}", parts.join(SEPARATOR)),
                label: name.clone(),
            });
            if kind == RunKind::Test {
                groups.push((depth, name));
            }
        }
        Walk::Descend
    });
}

/// What `call` is, when it is a group or a test with a literal name:
/// `describe("a", ...)`, `it.only("a", ...)`, `test.describe("a", ...)`, or a
/// table of them, `test.each(rows)("adds %i", ...)`, whose name is the pattern
/// each row's name is made from.
fn test_call(call: Node, source: &str) -> Option<(RunKind, String)> {
    let function = call.child_by_field_name("function")?;
    let callee = if function.kind() == "call_expression" {
        // `test.each(rows)(...)`, or with a tagged template, ``test.each`a | b`(...)``.
        let path = dotted(function.child_by_field_name("function")?, source)?;
        path.strip_suffix(".each")?.to_string()
    } else {
        dotted(function, source)?
    };
    // `test.only(...)` runs; `test.skip(...)`, `test.todo(...)` and the rest are not worth a ▶.
    let callee = callee.strip_suffix(".only").unwrap_or(&callee);
    let kind = if GROUPS.contains(&callee) {
        RunKind::Test
    } else if TESTS.contains(&callee) {
        RunKind::SingleTest
    } else {
        return None;
    };
    let name = literal(call.child_by_field_name("arguments")?.named_child(0)?, source)?;
    Some((kind, name))
}

/// `node` as `a.b.c` when it is a name or a chain of plain property accesses.
/// Walks the chain in a loop, not by recursion: a chain can be as long as a
/// file is (`TECHNICAL_DEBT.md` #31).
fn dotted(node: Node, source: &str) -> Option<String> {
    let mut properties = Vec::new();
    let mut current = node;
    while current.kind() == "member_expression" {
        let property = current.child_by_field_name("property")?;
        if property.kind() != "property_identifier" {
            return None;
        }
        properties.push(&source[property.byte_range()]);
        current = current.child_by_field_name("object")?;
    }
    if current.kind() != "identifier" {
        return None;
    }
    let mut out = source[current.byte_range()].to_string();
    for property in properties.iter().rev() {
        out.push('.');
        out.push_str(property);
    }
    Some(out)
}

/// The text of a string or a template without substitutions, when it has no
/// escapes to interpret (a name with one is not worth guessing at).
fn literal(node: Node, source: &str) -> Option<String> {
    if !matches!(node.kind(), "string" | "template_string") {
        return None;
    }
    let text = &source[node.byte_range()];
    let inner = text.get(1..text.len().checked_sub(1)?)?;
    let plain = !inner.is_empty() && !inner.contains('\\') && !inner.contains("${") && !inner.contains(SEPARATOR);
    plain.then(|| inner.to_string())
}

/// Whether `file` is named or placed the way test files are: `*.test.*`,
/// `*.spec.*`, `*_test.*`, or anything under a `test`, `tests` or `__tests__`
/// directory.
pub(crate) fn is_test_file(file: &Path) -> bool {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let named = stem.ends_with(".test") || stem.ends_with(".spec") || stem.ends_with("_test") || stem == "test";
    named
        || file
            .parent()
            .into_iter()
            .flat_map(|dir| dir.components())
            .any(|part| matches!(part.as_os_str().to_str(), Some("test" | "tests" | "__tests__")))
}

#[cfg(test)]
#[path = "test_entry_test.rs"]
mod test_entry_test;
