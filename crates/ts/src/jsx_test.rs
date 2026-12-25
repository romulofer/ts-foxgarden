use super::*;
use crate::{JAVASCRIPT, TSX, TYPESCRIPT, markup};

const LANGUAGES: [&str; 2] = [JAVASCRIPT, TSX];

/// The source without its `|` caret marker, the marker's byte, and the parse.
fn parsed(language_id: &str, marked: &str) -> (String, usize, Tree) {
    let byte = marked.find('|').expect("a caret marker");
    let source = marked.replacen('|', "", 1);
    let grammar = if language_id == JAVASCRIPT { tree_sitter_javascript::LANGUAGE } else { tree_sitter_typescript::LANGUAGE_TSX };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&grammar.into()).unwrap();
    let tree = parser.parse(&source, None).unwrap();
    (source, byte, tree)
}

/// `body` as what a component returns, among other code.
fn component(body: &str) -> String {
    format!("import a from 'a';\n\nexport function A({{ b }}) {{\n  const c = b < 1;\n  return (\n    {body}\n  );\n}}\n\nconst d = [1].map((e) => e > 2);\n")
}

/// What a tag is closed with, the caret marked, in each language with JSX.
fn closed(marked: &str) -> Option<String> {
    let [javascript, tsx] = LANGUAGES.map(|language_id| {
        let (mut source, byte, tree) = parsed(language_id, marked);
        let close = markup::closing_tag(language_id, &tree, &source, byte)?;
        source.replace_range(close.range, &close.text);
        source.insert(close.caret, '|');
        Some(source)
    });
    assert_eq!(javascript, tsx, "{marked}");
    tsx
}

fn site_at(marked: &str) -> Option<(String, bool)> {
    let [javascript, tsx] = LANGUAGES.map(|language_id| {
        let (source, byte, tree) = parsed(language_id, marked);
        markup::completion_site(language_id, &tree, &source, byte)
            .map(|site| (source[site.word_start..byte].to_string(), site.server_only))
    });
    assert_eq!(javascript, tsx, "{marked}");
    tsx
}

#[test]
fn a_start_tag_gets_its_end_tag() {
    for (marked, expected) in [
        ("<div>|", "<div>|</div>"),
        ("<>|", "<>|</>"),
        ("<Menu.Item>|", "<Menu.Item>|</Menu.Item>"),
        ("<br>|", "<br>|</br>"),
        ("<div>\n<p>|\n</div>", "<div>\n<p>|</p>\n</div>"),
        ("<div><div>|</div>", "<div><div>|</div></div>"),
        ("<a><div><div>|</div></a>", "<a><div><div>|</div></div></a>"),
        ("<p>x <b>|</p>", "<p>x <b>|</b></p>"),
        ("<ul>{b.map((c) => <li key={c}>|)}</ul>", "<ul>{b.map((c) => <li key={c}>|</li>)}</ul>"),
        ("<button onClick={() => b > 1}>|", "<button onClick={() => b > 1}>|</button>"),
        ("<div>{b && <p>|}</div>", "<div>{b && <p>|</p>}</div>"),
    ] {
        assert_eq!(closed(&component(marked)), Some(component(expected)), "{marked}");
    }
}

#[test]
fn a_tag_already_closed_and_what_is_no_tag_get_nothing() {
    for marked in [
        "<div>|</div>",
        "<><>|</></>",
        "<div><div>|</div></div>",
        "<br />|",
        "<div></div>|",
        "<p title=\"a >|\"></p>",
        "<p>{/* <b>| */}</p>",
        "<p>{'<b>|'}</p>",
        "<p>{b >| 1}</p>",
        "<p onClick={() =>|}></p>",
    ] {
        assert_eq!(closed(&component(marked)), None, "{marked}");
    }
    for marked in ["const a = b >| c;", "const a = () =>|", "`<b>|`"] {
        assert_eq!(closed(marked), None, "{marked}");
    }
    let (source, byte, tree) = parsed(TSX, "const [a] = useState<Order>|(null);");
    assert_eq!(closing_tag(&tree, &source, byte), None);
}

#[test]
fn an_end_tag_being_typed_is_named_after_the_innermost_open_element() {
    for (marked, expected) in [
        ("<div><p>x</|></div>", "<div><p>x</p>|</div>"),
        ("<div><p>x</|</div>", "<div><p>x</p>|</div>"),
        ("<div>\n<p>x</|\n</div>", "<div>\n<p>x</p>|\n</div>"),
        ("<div><p>x</p></|>", "<div><p>x</p></div>|"),
        ("<div><br />x</|", "<div><br />x</div>|"),
        ("<><p>x</p></|>", "<><p>x</p></>|"),
        ("<p>x</|></p>", "<p>x</p>|"),
        ("<ul>{b.map(() => <li>x</|>)}</ul>", "<ul>{b.map(() => <li>x</li>|)}</ul>"),
        ("<a icon={<b />}>x</|>", "<a icon={<b />}>x</a>|"),
    ] {
        assert_eq!(closed(&component(marked)), Some(component(expected)), "{marked}");
    }
    for marked in ["<p></p></|>", "<p>{'</|'}</p>"] {
        assert_eq!(closed(&component(marked)), None, "{marked}");
    }
}

#[test]
fn a_tag_name_and_an_attribute_are_the_servers() {
    for (marked, typed) in [
        ("<Menu.|>", ""),
        ("<Bu|>", "Bu"),
        ("<Bu|", "Bu"),
        ("<Menu.It|>", "It"),
        ("<div><sp|></div>", "sp"),
        ("<div>\n<sp|\n</div>", "sp"),
        ("<div>{b && <sp|}</div>", "sp"),
        ("<div |>", ""),
        ("<div |>x</div>", ""),
        ("<div aria-la|>x</div>", "aria-la"),
        ("<div\n  id=\"a\"\n  cl|>x</div>", "cl"),
        ("<div onClick={() => b > 1} cl|>x</div>", "cl"),
        ("<input type=\"|\" />", ""),
    ] {
        assert_eq!(site_at(&component(marked)), Some((typed.to_string(), true)), "{marked}");
    }
}

#[test]
fn a_value_being_typed_keeps_its_dashes_and_the_files_words() {
    assert_eq!(site_at(&component("<p className=\"a [&>p]:b bg-re|\">x</p>")), Some(("bg-re".to_string(), false)));
}

#[test]
fn code_and_text_are_no_tag() {
    for marked in [
        "<|>",
        "<p>he|</p>",
        "<p>{fo|}</p>",
        "<p onClick={() => fo|}>x</p>",
        "<p {...fo|}>x</p>",
        "<p title=|>x</p>",
        "<p>x</p|>",
        "<p>{'<b|'}</p>",
        "<p>{b < fo|}</p>",
        "<p>x</p>; fo|",
    ] {
        assert_eq!(site_at(&component(marked)), None, "{marked}");
    }
    for marked in ["const a = b < fo|;", "if (a <b|) {}", "const a = b <fo|", "// <di|"] {
        assert_eq!(site_at(marked), None, "{marked}");
    }
    for marked in ["const [a] = useState<Or|>(null);", "function f<Or|>(a: T) {}", "let a: Array<|>;", "let a: Array<Or|"] {
        let (source, byte, tree) = parsed(TSX, marked);
        assert_eq!(completion_site(&tree, &source[..byte]), None, "{marked}");
    }
}

#[test]
fn a_file_without_jsx_is_left_alone() {
    let (source, byte, tree) = parsed(TSX, "<div>|");
    assert_eq!(markup::closing_tag(TYPESCRIPT, &tree, &source, byte), None);
    assert_eq!(markup::completion_site(TYPESCRIPT, &tree, &source, 3), None);
}
