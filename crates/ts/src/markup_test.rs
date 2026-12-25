use super::*;

/// The source without its `|` caret marker, the marker's byte, and the parse.
fn parsed(language_id: &str, marked: &str) -> (String, usize, Tree) {
    let byte = marked.find('|').expect("a caret marker");
    let source = marked.replacen('|', "", 1);
    let mut parser = tree_sitter::Parser::new();
    let grammar = if language_id == HTML { tree_sitter_html::LANGUAGE } else { tree_sitter_css::LANGUAGE };
    parser.set_language(&grammar.into()).unwrap();
    let tree = parser.parse(&source, None).unwrap();
    (source, byte, tree)
}

/// What is typed of the name at the caret, and whether only the server knows.
fn site_at(language_id: &str, marked: &str) -> Option<(String, bool)> {
    let (source, byte, tree) = parsed(language_id, marked);
    completion_site(language_id, &tree, &source, byte)
        .map(|site| (source[site.word_start..byte].to_string(), site.server_only))
}

/// The source after the tag is closed, with the caret marked.
fn closed(marked: &str) -> Option<String> {
    let (mut source, byte, tree) = parsed(HTML, marked);
    let close = closing_tag(HTML, &tree, &source, byte)?;
    source.replace_range(close.range, &close.text);
    source.insert(close.caret, '|');
    Some(source)
}

#[test]
fn a_tag_name_an_attribute_and_its_value_are_the_servers() {
    for (marked, typed) in [
        ("<|>", ""),
        ("<di|>", "di"),
        ("<my-el|>", "my-el"),
        ("<p>a</p><d|", "d"),
        ("<div |>", ""),
        ("<div aria-la|>", "aria-la"),
        ("<div\n  id=\"a\"\n  cl|>", "cl"),
        ("<input type=|>", ""),
        ("<input type=\"|\">", ""),
        ("<input type='te|'>", "te"),
        ("<p class=\"a > b-c|\">", "b-c"),
        ("<img src=\"img/lo|\">", "lo"),
    ] {
        assert_eq!(site_at(HTML, marked), Some((typed.to_string(), true)), "{marked}");
    }
}

#[test]
fn text_end_tags_and_closing_quotes_are_not_completion_sites() {
    for marked in ["hello|", "<p>he|</p>", "<p>a < b|</p>", "<p></p|>", "<a id=\"x\"|>", "<br/|>", "<!-- <di| -->", "<script>a <b|</script>"] {
        assert_eq!(site_at(HTML, marked), None, "{marked}");
    }
}

#[test]
fn a_stylesheet_name_keeps_its_dashes_and_the_buffers_words() {
    assert_eq!(site_at(CSS, "a { font-si| }"), Some(("font-si".to_string(), false)));
    assert_eq!(site_at(HTML, "<style>a { font-si| }</style>"), Some(("font-si".to_string(), false)));
}

#[test]
fn a_start_tag_gets_its_end_tag() {
    assert_eq!(closed("<div>|").as_deref(), Some("<div>|</div>"));
    assert_eq!(closed("<DIV class=\"a\">|").as_deref(), Some("<DIV class=\"a\">|</DIV>"));
    assert_eq!(closed("<my-el>|").as_deref(), Some("<my-el>|</my-el>"));
    assert_eq!(closed("<ul><li>|</ul>").as_deref(), Some("<ul><li>|</li></ul>"));
    assert_eq!(closed("<script>|").as_deref(), Some("<script>|</script>"));
    assert_eq!(closed("<body>\n<p>|\n<p>b</p>\n</body>").as_deref(), Some("<body>\n<p>|</p>\n<p>b</p>\n</body>"));
}

#[test]
fn an_end_tag_taken_from_an_outer_element_is_given_back() {
    assert_eq!(closed("<div><div>|</div>").as_deref(), Some("<div><div>|</div></div>"));
}

#[test]
fn a_tag_already_closed_void_or_self_closed_gets_nothing() {
    for marked in [
        "<div>|</div>",
        "<div><div>|</div></div>",
        "<br>|",
        "<INPUT type=\"text\">|",
        "<circle />|",
        "<div></div>|",
        "a >|",
        "<!-- <div>| -->",
        "<script>a>|</script>",
        "<script>|let a;</script>",
    ] {
        assert_eq!(closed(marked), None, "{marked}");
    }
}

#[test]
fn an_end_tag_being_typed_is_named_after_the_innermost_open_element() {
    assert_eq!(closed("<div><p>x</|></div>").as_deref(), Some("<div><p>x</p>|</div>"));
    assert_eq!(closed("<div><p>x</p></|>").as_deref(), Some("<div><p>x</p></div>|"));
    assert_eq!(closed("<div><br>x</|").as_deref(), Some("<div><br>x</div>|"));
    // One already there is typed over.
    assert_eq!(closed("<p>x</|></p></div>").as_deref(), Some("<p>x</p>|</div>"));
    assert_eq!(closed("<p>x</|</p>").as_deref(), Some("<p>x</p>|"));
    assert_eq!(closed("<p>x</|>\u{1F98A}").as_deref(), Some("<p>x</p>|\u{1F98A}"));
    assert_eq!(closed("x</|>"), None);
    assert_eq!(closed("<p></p></|>"), None);
    assert_eq!(closed("<script>let a = '</|';</script>"), None);
}

#[test]
fn other_languages_are_left_alone() {
    let (source, byte, tree) = parsed(CSS, "a >| b {}");
    assert_eq!(closing_tag(CSS, &tree, &source, byte), None);
    assert_eq!(completion_site(crate::TYPESCRIPT, &tree, &source, byte), None);
}

#[test]
fn html_has_names_without_a_server() {
    let names = |marked: &str| {
        let (source, byte, tree) = parsed(HTML, marked);
        let found = markup_names(HTML, &tree, &source, byte)?;
        Some(found.names.into_iter().map(|name| name.written.unwrap_or(name.label)).collect::<Vec<_>>())
    };
    let has = |marked: &str, name: &str| names(marked).is_some_and(|names| names.iter().any(|known| known == name));
    assert!(has("<di|", "div"));
    assert!(has("<a |>", "href=\"${cursor}\"") && has("<a |>", "class=\"${cursor}\""));
    assert!(has("<input |>", "disabled"));
    assert!(has("<input type=\"|\">", "email") && !has("<button type=\"|\">", "email"));
    assert!(has("<p>a &nb|</p>", "&nbsp;"));
    assert_eq!(names("<script>a &nb|</script>"), None);
    assert_eq!(names("<p>word|</p>"), None);
}

#[test]
fn an_abbreviation_is_expanded_in_markup_alone() {
    let expanded = |marked: &str| {
        let (mut source, byte, tree) = parsed(HTML, marked);
        let found = abbreviation(HTML, &tree, &source, byte)?;
        source.replace_range(found.start..byte, &found.text);
        Some(source)
    };
    for (marked, expected) in [
        ("ul>li|", "<ul>\n\t<li>${cursor}</li>\n</ul>"),
        ("<ul>\n  .a|\n</ul>", "<ul>\n  <li class=\"a\">${cursor}</li>\n</ul>"),
        ("<p>b|</p>", "<p><b>${cursor}</b></p>"),
        ("<br>\nhr|", "<br>\n<hr>${cursor}"),
    ] {
        assert_eq!(expanded(marked).as_deref(), Some(expected), "{marked}");
    }
    for marked in [
        "<div\n  title|>", "<!--\nul>li| -->", "<script>\na.b|\n</script>", "<style>\na.b|\n</style>", "<p>the b|</p>", "b|old",
        "title| of it", "<p>\nWord|</p>",
    ] {
        assert_eq!(expanded(marked), None, "{marked}");
    }
}

#[test]
fn an_attribute_gets_quotes() {
    let quotes = |marked: &str| {
        let (source, byte, tree) = parsed(HTML, marked);
        attribute_quotes(HTML, &tree, &source, byte)
    };
    assert_eq!(quotes("<a class=|>"), Some(AttributeQuotes { or_braces: false }));
    assert_eq!(quotes("<my-el data-x=|"), Some(AttributeQuotes { or_braces: false }));
    for marked in ["a=|", "<a href=\"?a=|\">", "<a =|>", "<script>a=|</script>", "<a>b=|</a>", "<a href=?a=|>"] {
        assert_eq!(quotes(marked), None, "{marked}");
    }
}
