//! What HTML and stylesheets need from completion that a plain word does not:
//! where a tag, an attribute or its value is being typed, names spelled with
//! `-`, and the end tag a just-typed `>` or `</` calls for.

use fg_extension::emmet::{Abbreviation, MarkupStyle};
use fg_extension::{
    AttributeQuotes, CompletionSite, MarkupNames, TagBraces, TagClose, TagKinds, TagPartKind, abbreviation_at, entity_names,
    entity_start, html_names, is_in_tag, names_of_part, tag_part_at,
};
use tree_sitter::Tree;

use crate::{CSS, HTML, JAVASCRIPT, LESS, SCSS, TSX, jsx};

const TAGS: TagKinds = TagKinds {
    start: "start_tag",
    end: &["end_tag"],
    void_elements: html_names::VOID_TAGS,
    ignores_case: true,
    has_fragments: false,
};

pub(crate) fn completion_site(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
    let before = source.get(..byte)?;
    match language_id {
        CSS | SCSS | LESS => Some(stylesheet_site(before)),
        HTML => match embedded_in(tree, byte) {
            Some("style_element") => Some(stylesheet_site(before)),
            Some(_) => None,
            None => tag_site(before).or_else(|| entity_site(before)),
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

/// An entity being typed in an element's text: `&nb`.
fn entity_site(before: &str) -> Option<CompletionSite> {
    let word_start = entity_start(before)?;
    (!is_in_tag(before, TagBraces::Text, |_| true)).then_some(CompletionSite { word_start, server_only: true })
}

pub(crate) fn markup_names(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<MarkupNames> {
    let before = source.get(..byte)?;
    match language_id {
        HTML if embedded_in(tree, byte).is_none() => {
            let names = match tag_part_at(before, TagBraces::Text, |_| true) {
                Some(part) => names_of_part(before, part, MarkupStyle::Html),
                None => entity_site(before).map(|_| entity_names())?,
            };
            Some(MarkupNames { names, beside_server: false })
        }
        JAVASCRIPT | TSX => jsx::markup_names(tree, source, before),
        _ => None,
    }
}

pub(crate) fn abbreviation(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<Abbreviation> {
    match language_id {
        HTML => abbreviation_at(source, byte, MarkupStyle::Html, |start| {
            let is_markup =
                embedded_in(tree, start + 1).is_none() && !is_in_tag(&source[..start], TagBraces::Text, |_| true);
            is_markup.then(|| TAGS.innermost_open(tree, source, start).map(|(name, _)| name))
        }),
        JAVASCRIPT | TSX => jsx::abbreviation(tree, source, byte),
        _ => None,
    }
}

pub(crate) fn attribute_quotes(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<AttributeQuotes> {
    let before = source.get(..byte)?.strip_suffix('=')?;
    match language_id {
        HTML if embedded_in(tree, byte).is_none() => {
            let part = tag_part_at(before, TagBraces::Text, |_| true)?;
            (part.kind == TagPartKind::Attribute && part.start < before.len()).then_some(AttributeQuotes { or_braces: false })
        }
        JAVASCRIPT | TSX => jsx::attribute_quotes(tree, before),
        _ => None,
    }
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
