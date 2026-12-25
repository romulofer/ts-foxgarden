//! The tags of JSX, which JavaScript and TSX files hold: what `markup` tells
//! of HTML's, where a `<` may as well be a less-than or open a type's
//! arguments.

use fg_extension::emmet::{Abbreviation, MarkupStyle};
use fg_extension::{
    AttributeQuotes, CompletionSite, MarkupName, MarkupNames, TagBraces, TagClose, TagKinds, TagPartKind, abbreviation_at,
    entity_names, entity_start, is_in_tag, names_of_part, tag_part_at,
};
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
    let Some(part) = tag_part_at(before, TagBraces::Code, |at| opens_tag(tree, before, at)) else {
        let word_start = entity_start(before)?;
        return element_around(tree, before, word_start).map(|_| CompletionSite { word_start, server_only: true });
    };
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

pub(crate) fn markup_names(tree: &Tree, source: &str, before: &str) -> Option<MarkupNames> {
    let Some(part) = tag_part_at(before, TagBraces::Code, |at| opens_tag(tree, before, at)) else {
        element_around(tree, before, entity_start(before)?)?;
        // TypeScript's server lists none.
        return Some(MarkupNames { names: entity_names(), beside_server: true });
    };
    let typed = &before[part.start..];
    // The members of a component, which only a server knows.
    if part.kind == TagPartKind::TagName && typed.contains('.') {
        return None;
    }
    let mut names = names_of_part(before, part, MarkupStyle::Jsx);
    if part.kind == TagPartKind::TagName {
        names.extend(components(source, typed));
    }
    Some(MarkupNames { names, beside_server: false })
}

/// The capitalized names in `source`, but for the one being `typed`: components
/// are among them.
fn components(source: &str, typed: &str) -> impl Iterator<Item = MarkupName> {
    let words = source.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$');
    let names: std::collections::BTreeSet<&str> =
        words.filter(|word| word.starts_with(|c: char| c.is_ascii_uppercase()) && *word != typed).collect();
    names.into_iter().map(|name| MarkupName { label: name.to_string(), detail: None, written: None })
}

/// The name of the element whose text the byte `at` is in. `None` outside of
/// one, in another tag, and in the code within its braces.
fn element_around<'s>(tree: &Tree, source: &'s str, at: usize) -> Option<&'s str> {
    let (name, end) = TAGS.innermost_open(tree, source, at)?;
    let depth = source[end..at].chars().fold(0, |depth, c| match c {
        '{' => depth + 1,
        '}' => depth - 1,
        _ => depth,
    });
    let before = &source[..at];
    (depth == 0 && !is_in_tag(before, TagBraces::Code, |open| opens_tag(tree, before, open))).then_some(name)
}

pub(crate) fn abbreviation(tree: &Tree, source: &str, byte: usize) -> Option<Abbreviation> {
    abbreviation_at(source, byte, MarkupStyle::Jsx, |start| element_around(tree, source, start).map(Some))
}

/// `before` ends right before the `=`.
pub(crate) fn attribute_quotes(tree: &Tree, before: &str) -> Option<AttributeQuotes> {
    let part = tag_part_at(before, TagBraces::Code, |at| opens_tag(tree, before, at))?;
    (part.kind == TagPartKind::Attribute && part.start < before.len()).then_some(AttributeQuotes { or_braces: true })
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
