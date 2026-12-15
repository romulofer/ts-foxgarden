//! What HTML and stylesheets need from completion that a plain word does not:
//! where a tag, an attribute or its value is being typed, names spelled with
//! `-`, and the end tag a just-typed `>` or `</` calls for.

use fg_extension::{CompletionSite, TagClose, Walk, walk_tree};
use tree_sitter::{Node, Tree};

use crate::{CSS, HTML, SCSS};

/// Elements with no end tag.
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];

pub(crate) fn completion_site(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
    let before = source.get(..byte)?;
    match language_id {
        CSS | SCSS => Some(stylesheet_site(before)),
        HTML => match embedded_in(tree, byte) {
            Some("style_element") => Some(stylesheet_site(before)),
            Some(_) => None,
            None => tag_site(before),
        },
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
    let tag_start = before.rfind('<')? + 1;
    let tag = &before[tag_start..];
    if !tag.is_empty() && !tag.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut quote: Option<char> = None;
    // Where the part being typed starts, within `tag`.
    let mut start = 0;
    for (at, c) in tag.char_indices() {
        let next = at + c.len_utf8();
        match quote {
            Some(open) if c == open => quote = None,
            // A class list, or a path: what is typed is its last part.
            Some(_) if c.is_whitespace() || c == '/' => start = next,
            Some(_) => {}
            None if c == '>' => return None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                start = next;
            }
            None if c.is_whitespace() || c == '=' => start = next,
            None => {}
        }
    }
    // Right after a closing quote or the `/` of `<br/` there is no name.
    if quote.is_none() && tag.ends_with(['"', '\'', '/']) {
        return None;
    }
    Some(CompletionSite { word_start: tag_start + start, server_only: true })
}

pub(crate) fn closing_tag(language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<TagClose> {
    if language_id != HTML || embedded_in(tree, byte).is_some() {
        return None;
    }
    let before = source.get(..byte)?;
    if before.ends_with("</") {
        let name = innermost_open_tag(tree, source, byte - 2)?;
        // The `>` the editor paired with the `<` is already there.
        let paired = usize::from(source[byte..].starts_with('>'));
        let end_tag = format!("</{name}>");
        // An end tag right after the caret, the one written when the start
        // tag was typed say, is typed over rather than doubled.
        let rest = &source[byte + paired..];
        let repeated = rest.get(..end_tag.len()).is_some_and(|next| next.eq_ignore_ascii_case(&end_tag));
        let end = byte + paired + if repeated { end_tag.len() } else { 0 };
        let caret = byte - 2 + end_tag.len();
        return Some(TagClose { range: byte - 2..end, text: end_tag, caret });
    }
    if !before.ends_with('>') {
        return None;
    }
    let start_tag = tree.root_node().descendant_for_byte_range(byte - 1, byte)?.parent()?;
    if start_tag.kind() != "start_tag" || start_tag.end_byte() != byte {
        return None;
    }
    let name = tag_name(start_tag, source)?;
    (!is_void(name) && lacks_an_end_tag(start_tag, name, source))
        .then(|| TagClose { range: byte..byte, text: format!("</{name}>"), caret: byte })
}

/// Whether the element `start_tag` opens, or one of the same name around it,
/// has no end tag: in `<div><div></div>` the parser gives the end tag to the
/// inner element, so it is the outer one that shows something is missing.
fn lacks_an_end_tag(start_tag: Node, name: &str, source: &str) -> bool {
    let Some(element) = start_tag.parent().filter(|parent| !parent.is_error()) else {
        return true;
    };
    std::iter::successors(Some(element), Node::parent).any(|element| {
        let mut cursor = element.walk();
        let mut opens_it = false;
        for child in element.children(&mut cursor) {
            match child.kind() {
                "start_tag" => opens_it = tag_name(child, source).is_some_and(|other| other.eq_ignore_ascii_case(name)),
                "end_tag" if !child.is_missing() && child.start_byte() < child.end_byte() => return false,
                _ => {}
            }
            // Only an element's first child can be its start tag.
            if !opens_it {
                return false;
            }
        }
        opens_it
    })
}

/// The name of the last tag before `byte` still waiting for its end tag.
/// Counted from the tags themselves rather than from the elements, since the
/// `</` being typed leaves the parser's elements unreliable.
fn innermost_open_tag<'s>(tree: &Tree, source: &'s str, byte: usize) -> Option<&'s str> {
    let mut open: Vec<&str> = Vec::new();
    walk_tree(tree.root_node(), |node, _| {
        if node.start_byte() >= byte {
            return Walk::Stop;
        }
        match node.kind() {
            "start_tag" => open.extend(tag_name(node, source).filter(|name| !is_void(name))),
            "end_tag" => {
                let name = tag_name(node, source);
                if let Some(at) = name.and_then(|name| open.iter().rposition(|other| other.eq_ignore_ascii_case(name))) {
                    open.truncate(at);
                }
            }
            _ => return Walk::Descend,
        }
        Walk::Skip
    });
    open.pop()
}

fn tag_name<'s>(tag: Node, source: &'s str) -> Option<&'s str> {
    let name = tag.named_child(0).filter(|child| child.kind() == "tag_name")?;
    source.get(name.byte_range())
}

fn is_void(name: &str) -> bool {
    VOID_ELEMENTS.iter().any(|void| void.eq_ignore_ascii_case(name))
}

#[cfg(test)]
#[path = "markup_test.rs"]
mod markup_test;
