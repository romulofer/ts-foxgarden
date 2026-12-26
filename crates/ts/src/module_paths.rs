//! Where a path to another file is being typed: an `import`/`export ... from`
//! specifier, a `require('...')` or `import('...')` call, TypeScript's
//! `import x = require('...')`, and a stylesheet's `@import`, `@use`,
//! `@forward` or `url(...)`. The editor lists the folder the typed part
//! points to; this only says where the string is and how its paths are
//! spelled.

use std::path::Path;

use fg_extension::{ModulePathSite, ModulePathTargets};
use tree_sitter::{Node, Tree};

use crate::{config_aliases, module_aliases, node_builtins, packages};
use crate::{CSS, JAVASCRIPT, LESS, SCSS, TSX, TYPESCRIPT};

/// Script extensions an import leaves out unless the file already spells
/// them. Longer first, so `types.d.ts` is offered as `types`.
const TS_IMPLIED: &[&str] = &[".d.ts", ".ts", ".tsx", ".js", ".jsx"];
const JS_IMPLIED: &[&str] = &[".js", ".jsx"];
/// An extension written at the end of a relative import, which tells that
/// this file's imports spell theirs out (Node's ES modules require it).
const SPELLED_OUT: &[&str] = &[".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts"];

pub(crate) fn site(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<ModulePathSite> {
    let script = [JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id);
    let stylesheet = [CSS, SCSS, LESS].contains(&language_id);
    if !script && !stylesheet {
        return None;
    }
    let string_kind = if script { "string" } else { "string_value" };
    let leaf = tree.root_node().descendant_for_byte_range(byte, byte)?;
    let string = std::iter::successors(Some(leaf), Node::parent)
        .take(3)
        .find(|node| node.kind() == string_kind)?;
    let content = quoted_content(string, source)?;
    if byte < content.start || byte > content.end {
        return None;
    }

    if script {
        if !names_a_script_module(string, source) {
            return None;
        }
        let implied = if spells_out_extensions(tree, source, string) {
            &[][..]
        } else if language_id == JAVASCRIPT {
            JS_IMPLIED
        } else {
            TS_IMPLIED
        };
        return Some(ModulePathSite {
            content,
            implied_extensions: implied.iter().map(|e| e.to_string()).collect(),
            bare_names_are_packages: true,
        });
    }

    let parent = string.parent()?;
    let (in_rule, in_url) = match parent.kind() {
        "import_statement" | "use_statement" | "forward_statement" => (true, false),
        "arguments" => (false, is_call_to(parent.parent()?, "function_name", "url", source)),
        _ => (false, false),
    };
    if !in_rule && !in_url {
        return None;
    }
    let implied: &[&str] = match language_id {
        SCSS if in_rule => &[".scss"],
        LESS if in_rule => &[".less"],
        _ => &[],
    };
    Some(ModulePathSite {
        content,
        implied_extensions: implied.iter().map(|e| e.to_string()).collect(),
        bare_names_are_packages: false,
    })
}

/// What a path in a script that is not relative to it may go on with after
/// `typed`: what the project's configuration has a name for, then its packages.
pub(crate) fn targets(language_id: &str, file: &Path, typed: &str) -> ModulePathTargets {
    let mut targets = ModulePathTargets::default();
    if [JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id) && !typed.starts_with('.') {
        module_aliases::add_targets(file, typed, &mut targets);
        config_aliases::add_targets(file, typed, &mut targets);
        packages::add_targets(file, typed, &mut targets);
        node_builtins::add_targets(language_id, file, typed, &mut targets);
    }
    targets
}

/// The text between a string's quotes, `None` for a string the parser closed
/// without its closing quote.
fn quoted_content(string: Node, source: &str) -> Option<std::ops::Range<usize>> {
    let text = source.get(string.byte_range())?;
    let quote = text.chars().next()?;
    if !matches!(quote, '\'' | '"') || text.len() < 2 || !text.ends_with(quote) {
        return None;
    }
    Some(string.start_byte() + 1..string.end_byte() - 1)
}

fn names_a_script_module(string: Node, source: &str) -> bool {
    let Some(parent) = string.parent() else { return false };
    match parent.kind() {
        "import_statement" | "export_statement" | "import_require_clause" => {
            parent.child_by_field_name("source") == Some(string)
        }
        "arguments" => {
            parent.named_child(0) == Some(string)
                && parent.parent().is_some_and(|call| {
                    call.kind() == "call_expression"
                        && call.child_by_field_name("function").is_some_and(|function| {
                            function.kind() == "import"
                                || (function.kind() == "identifier"
                                    && source.get(function.byte_range()) == Some("require"))
                        })
                })
        }
        _ => false,
    }
}

fn is_call_to(call: Node, name_kind: &str, name: &str, source: &str) -> bool {
    call.kind() == "call_expression"
        && call
            .named_children(&mut call.walk())
            .any(|child| child.kind() == name_kind && source.get(child.byte_range()) == Some(name))
}

/// Whether another relative import of the file already ends in a script
/// extension. The one being typed does not count.
fn spells_out_extensions(tree: &Tree, source: &str, typing: Node) -> bool {
    let root = tree.root_node();
    root.named_children(&mut root.walk())
        .filter(|statement| matches!(statement.kind(), "import_statement" | "export_statement"))
        .filter_map(|statement| statement.child_by_field_name("source"))
        .filter(|specifier| *specifier != typing)
        .filter_map(|specifier| quoted_content(specifier, source).and_then(|range| source.get(range)))
        .any(|path| path.starts_with('.') && SPELLED_OUT.iter().any(|extension| path.ends_with(extension)))
}

#[cfg(test)]
#[path = "module_paths_test.rs"]
mod module_paths_test;
