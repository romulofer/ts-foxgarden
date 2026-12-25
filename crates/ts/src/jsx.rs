//! The tags of JSX, which JavaScript and TSX files hold: what `markup` tells
//! of HTML's, where a `<` may as well be a less-than or open a type's
//! arguments.

use fg_extension::{CompletionSite, TagBraces, TagClose, TagKinds, TagPartKind, tag_part_at};
use tree_sitter::Tree;

const TAGS: TagKinds = TagKinds {
    start: "jsx_opening_element",
    end: &["jsx_closing_element"],
    // `<br>` needs an end like any other: `<br />` has it.
    void_elements: &[],
    ignores_case: false,
    has_fragments: true,
};

pub(crate) fn completion_site(tree: &Tree, before: &str) -> Option<CompletionSite> {
    let part = tag_part_at(before, TagBraces::Code, |at| opens_tag(tree, before, at))?;
    let typed = &before[part.start..];
    match part.kind {
        // Right after the `<` the TypeScript server lists everything but the
        // elements: a list asked for there would lack them for good.
        TagPartKind::TagName if typed.is_empty() => None,
        // The members of what is before a `.`: `<Menu.Item`.
        TagPartKind::TagName => {
            Some(CompletionSite { word_start: part.start + typed.rfind('.').map_or(0, |dot| dot + 1), server_only: true })
        }
        TagPartKind::Attribute => Some(CompletionSite { word_start: part.start, server_only: true }),
        // The values the server knows, asked for at the quote. It knows none
        // for a class list, where the file's own words are of use.
        TagPartKind::QuotedValue => {
            Some(CompletionSite { word_start: part.start, server_only: before.ends_with(['"', '\'']) })
        }
        TagPartKind::BareValue => None,
    }
}

pub(crate) fn closing_tag(tree: &Tree, source: &str, byte: usize) -> Option<TagClose> {
    (!is_text(tree, byte.checked_sub(1)?)).then(|| TAGS.closing_tag(tree, source, byte)).flatten()
}

/// Whether the character at `at` is part of a comment, a string or the like.
fn is_text(tree: &Tree, at: usize) -> bool {
    tree.root_node().descendant_for_byte_range(at, at + 1).is_some_and(|leaf| {
        matches!(
            leaf.kind(),
            "comment" | "html_comment" | "string" | "string_fragment" | "template_string" | "regex_pattern" | "escape_sequence"
        )
    })
}

/// Whether the `<` at `at` opens a tag. The parser knows, unless what is typed
/// makes no sense yet; what comes before the `<` tells then.
fn opens_tag(tree: &Tree, before: &str, at: usize) -> bool {
    if is_text(tree, at) {
        return false;
    }
    let holder = tree.root_node().descendant_for_byte_range(at, at + 1).and_then(|leaf| leaf.parent());
    match holder.map(|holder| holder.kind()) {
        Some("jsx_opening_element" | "jsx_self_closing_element") => return true,
        Some("type_arguments" | "type_parameters" | "binary_expression") => return false,
        _ => {}
    }
    let before = before[..at].trim_end();
    let word = &before[before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '$').len()..];
    if word.is_empty() {
        before.is_empty() || before.ends_with(['(', '{', '}', '[', ',', '=', '?', ':', ';', '>', '&', '|'])
    } else {
        matches!(word, "return" | "default" | "yield")
    }
}

#[cfg(test)]
#[path = "jsx_test.rs"]
mod jsx_test;
