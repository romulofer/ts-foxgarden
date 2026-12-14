//! Settings > "Add missing semicolons on save (JavaScript/TypeScript)": the `;`
//! that automatic semicolon insertion lets a file leave out, written in at
//! save, as Prettier's default style does.
//!
//! Syntactic: the grammars mark where the language would insert a semicolon
//! (a statement or member that ends without its `;`), so no server is needed
//! and only the missing ones change. A statement or member with a syntax error
//! inside is left alone: where it really ends is a guess.

use fg_extension::{LocalizedText, SaveActionContribution, SaveEdit, Walk, walk_tree};
use tree_sitter::{Node, Tree};

use crate::{JAVASCRIPT, TSX, TYPESCRIPT};

pub const SEMICOLONS_ACTION: &str = "ts.semicolons";

/// Statements that end with an optional `;` of their own (the grammars'
/// `_semicolon`).
const STATEMENTS: [&str; 14] = [
    "expression_statement",
    "lexical_declaration",
    "variable_declaration",
    "return_statement",
    "throw_statement",
    "break_statement",
    "continue_statement",
    "debugger_statement",
    "do_statement",
    "import_statement",
    "export_statement",
    "type_alias_declaration",
    "import_alias",
    "function_signature",
];

/// Class, interface and object-type members whose `;` (or `,`) is a sibling
/// that follows them in their body.
const MEMBERS: [&str; 8] = [
    "field_definition",
    "public_field_definition",
    "abstract_method_signature",
    "index_signature",
    "method_signature",
    "property_signature",
    "call_signature",
    "construct_signature",
];

const MEMBER_BODIES: [&str; 3] = ["class_body", "interface_body", "object_type"];

/// What `export default` may be followed by without a `;`, as a declaration
/// would be.
const UNTERMINATED_DEFAULTS: [&str; 3] = ["function_expression", "generator_function", "class"];

pub(crate) fn contribution() -> SaveActionContribution {
    SaveActionContribution {
        id: SEMICOLONS_ACTION.to_string(),
        language_ids: vec![JAVASCRIPT.to_string(), TYPESCRIPT.to_string(), TSX.to_string()],
        label: vec![
            LocalizedText {
                language_tag: "en-US".to_string(),
                text: "Add Missing Semicolons on Save (JavaScript/TypeScript)".to_string(),
            },
            LocalizedText {
                language_tag: "pt-BR".to_string(),
                text: "Adicionar Ponto e Vírgula Faltante ao Salvar (JavaScript/TypeScript)".to_string(),
            },
        ],
        enabled_by_default: false,
    }
}

/// An insert of `;` after each statement or member of `tree` that ends without
/// one.
pub(crate) fn missing_semicolons(tree: &Tree, source: &str) -> Vec<SaveEdit> {
    let mut edits = Vec::new();
    walk_tree(tree.root_node(), |node, _| {
        if node.is_error() {
            return Walk::Skip;
        }
        if let Some(byte) = missing_semicolon(node, source) {
            edits.push(SaveEdit::insert(byte, ";"));
        }
        Walk::Descend
    });
    edits
}

/// Where `node` lacks its `;`, if it is a statement or member that should
/// have one.
fn missing_semicolon(node: Node, source: &str) -> Option<usize> {
    let kind = node.kind();
    let statement = STATEMENTS.contains(&kind);
    let member = MEMBERS.contains(&kind) && node.parent().is_some_and(|p| MEMBER_BODIES.contains(&p.kind()));
    if !(statement || member) || node.has_error() {
        return None;
    }
    if kind == "export_statement" && !export_needs_semicolon(node) {
        return None;
    }
    let last = last_token_child(node)?;
    if statement && last.kind() == ";" {
        return None;
    }
    let end = last.end_byte();
    if member {
        if node.next_sibling().is_some_and(|next| matches!(next.kind(), ";" | ",")) {
            return None;
        }
        // `{ a: string }` written on one line keeps its single member bare,
        // as Prettier writes it; a member ending its line gets its `;`.
        if !ends_its_line(source, end) {
            return None;
        }
    }
    Some(end)
}

/// `export { a }`, `export * from "m"` and `export default <expression>`
/// end with a `;`; an exported declaration carries its own, and `export
/// default function () {}` takes none.
fn export_needs_semicolon(node: Node) -> bool {
    if node.child_by_field_name("declaration").is_some() {
        return false;
    }
    !node
        .child_by_field_name("value")
        .is_some_and(|value| UNTERMINATED_DEFAULTS.contains(&value.kind()))
}

/// `node`'s last child that is not a comment: the statement's text ends
/// there, a trailing comment inside it notwithstanding.
fn last_token_child(node: Node) -> Option<Node> {
    (0..node.child_count())
        .rev()
        .filter_map(|i| node.child(i as u32))
        .find(|child| !child.is_extra())
}

/// Whether only spaces or a comment follow `byte` on its line.
fn ends_its_line(source: &str, byte: usize) -> bool {
    let rest = source[byte..].split('\n').next().unwrap_or_default().trim();
    rest.is_empty() || rest.starts_with("//") || rest.starts_with("/*")
}

#[cfg(test)]
#[path = "semicolons_test.rs"]
mod semicolons_test;
