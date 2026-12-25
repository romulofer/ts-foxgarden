//! What HTML and stylesheets need from completion that a plain word does not:
//! where a tag, an attribute or its value is being typed, names spelled with
//! `-`, and the end tag a just-typed `>` or `</` calls for.

use fg_extension::{CompletionSite, TagBraces, TagClose, TagKinds, tag_part_at};
use tree_sitter::Tree;

use crate::{CSS, HTML, JAVASCRIPT, SCSS, TSX, jsx};

const TAGS: TagKinds = TagKinds {
    start: "start_tag",
    end: &["end_tag"],
    void_elements: &[
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
    ],
    ignores_case: true,
    has_fragments: false,
};

pub(crate) fn completion_site(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
    let before = source.get(..byte)?;
    match language_id {
        CSS | SCSS => Some(stylesheet_site(before)),
        HTML => match embedded_in(tree, byte) {
            Some("style_element") => Some(stylesheet_site(before)),
            Some(_) => None,
            None => tag_site(before),
        },
        JAVASCRIPT | TSX => jsx::completion_site(tree, before),
        _ => None,
    }
}

/// The kind of what holds the text at `byte` when that text is not markup: a
/// `script_element`, a `style_element` or a `comment`.
fn embedded_in(tree: &Tree, byte: usize) -> Option<&'static str> {
    let leaf = tree.root_node().descendant_for_byte_range(byte.checked_sub(1)?, byte)?;
    match leaf.kind() {
        "comment" => Some("comment"),
        "raw_text" => leaf.parent().map(|element| element.kind()),
        _ => None,
    }
}

fn stylesheet_site(before: &str) -> CompletionSite {
    let word = before.trim_end_matches(is_name_char);
    CompletionSite { word_start: word.len(), server_only: false }
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// The tag name, attribute or attribute value being typed at the end of
/// `before`, `None` outside a start tag.
fn tag_site(before: &str) -> Option<CompletionSite> {
    let part = tag_part_at(before, TagBraces::Text, |_| true)?;
    Some(CompletionSite { word_start: part.start, server_only: true })
}

pub(crate) fn closing_tag(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<TagClose> {
    match language_id {
        HTML if embedded_in(tree, byte).is_none() => TAGS.closing_tag(tree, source, byte),
        JAVASCRIPT | TSX => jsx::closing_tag(tree, source, byte),
        _ => None,
    }
}

#[cfg(test)]
#[path = "markup_test.rs"]
mod markup_test;
