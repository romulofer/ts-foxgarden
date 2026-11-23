//! Finding where a script can be run from: the guard a Node program puts around
//! what only runs when the file itself is started, the line a ▶ goes beside.
//!
//! Syntactic, from the tree the editor already parsed, so the marker is there
//! the instant the file opens.

use std::path::Path;

use fg_extension::{RunKind, RunTarget};
use tree_sitter::Tree;

/// What a top-level `if` asks to mean "this file was started": CommonJS'
/// `require.main === module`, and `import.meta.main` of ES modules (Node 24.2+).
const GUARDS: [&str; 3] = ["require.main===module", "module===require.main", "import.meta.main"];

/// The marker for `file`, when it has such a guard at the top level. One nested
/// in a function never runs on its own.
pub(crate) fn main_guard(tree: &Tree, source: &str, file: &Path) -> Vec<RunTarget> {
    let root = tree.root_node();
    let mut cursor = root.walk();
    root.named_children(&mut cursor)
        .filter(|node| node.kind() == "if_statement")
        .filter(|node| node.child_by_field_name("condition").is_some_and(|c| is_guard(&source[c.byte_range()])))
        .map(|node| RunTarget {
            line: node.start_position().row,
            kind: RunKind::Main,
            entry_point: file.display().to_string(),
            label: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        })
        .take(1)
        .collect()
}

/// Whether a condition's text is one of the guards, with or without its
/// parentheses, and with `==` as well as `===`.
fn is_guard(condition: &str) -> bool {
    let text: String = condition.chars().filter(|c| !c.is_whitespace()).collect();
    let text = text.trim_start_matches('(').trim_end_matches(')').replace("===", "==").replace("==", "===");
    GUARDS.contains(&text.as_str())
}

#[cfg(test)]
#[path = "main_guard_test.rs"]
mod main_guard_test;
