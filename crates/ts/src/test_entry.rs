//! Finding the tests in a file for the run gutter: the `describe` / `suite`
//! blocks and `test` / `it` calls of Jest, Vitest, Bun and `node:test`, which
//! share one shape, `test("name", () => { ... })`.
//!
//! Syntactic, like [`crate::main_guard`], so the markers are there the instant
//! the file opens. The entry point is `<file>::<outer>::<inner>`: the file, then
//! the names of the blocks the test sits in, then its own.

use std::path::Path;

use fg_extension::{RunKind, RunTarget};
use tree_sitter::{Node, Tree};

/// Calls that open a group of tests.
const GROUPS: [&str; 2] = ["describe", "suite"];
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
    visit(tree.root_node(), source, &file.display().to_string(), &mut Vec::new(), &mut out);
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

fn visit(node: Node, source: &str, path: &str, groups: &mut Vec<String>, out: &mut Vec<RunTarget>) {
    let mut opened = false;
    if node.kind() == "call_expression"
        && let Some((kind, name)) = test_call(node, source)
    {
        let mut parts = groups.clone();
        parts.push(name.clone());
        out.push(RunTarget {
            line: node.start_position().row,
            kind,
            entry_point: format!("{path}{SEPARATOR}{}", parts.join(SEPARATOR)),
            label: name.clone(),
        });
        if kind == RunKind::Test {
            groups.push(name);
            opened = true;
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if can_hold_tests(child.kind()) {
            visit(child, source, path, groups, out);
        }
    }
    if opened {
        groups.pop();
    }
}

/// What `call` is, when it is a group or a test with a literal name:
/// `describe("a", ...)`, `it.only("a", ...)`.
fn test_call(call: Node, source: &str) -> Option<(RunKind, String)> {
    let function = call.child_by_field_name("function")?;
    let callee = match function.kind() {
        "identifier" => &source[function.byte_range()],
        // `test.only(...)` runs, `test.skip(...)` and `test.each(...)` are not worth a ▶.
        "member_expression" => {
            let property = &source[function.child_by_field_name("property")?.byte_range()];
            if property != "only" {
                return None;
            }
            &source[function.child_by_field_name("object")?.byte_range()]
        }
        _ => return None,
    };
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
fn is_test_file(file: &Path) -> bool {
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
