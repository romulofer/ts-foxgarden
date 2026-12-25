use super::*;

/// What is typed at the `|` that only the server completes.
fn typed_at(marked: &str) -> Option<String> {
    let byte = marked.find('|').expect("a caret marker");
    let source = marked.replacen('|', "", 1);
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_json::LANGUAGE.into()).unwrap();
    let tree = parser.parse(&source, None).unwrap();
    let site = completion_site(&tree, &source, byte)?;
    assert!(site.server_only, "{marked}");
    Some(source[site.word_start..byte].to_string())
}

#[test]
fn a_string_is_typed_from_its_quote_whatever_it_holds() {
    for (marked, typed) in [
        ("{ \"|\" }", ""),
        ("{ \"@types/no|\" }", "@types/no"),
        ("{\n  \"name\": \"a\",\n  \"dev-dep|\"\n}", "dev-dep"),
        ("{ \"module\": \"es20|22\" }", "es20"),
        ("[\"dom\", \"dom.it|\"]", "dom.it"),
        ("{ \"a\": \"say \\\"hi\\\" t|\" }", "say \\\"hi\\\" t"),
        ("{ \"depend|", "depend"),
        ("{ \"private\": tr| }", "tr"),
        ("{ depen| }", "depen"),
    ] {
        assert_eq!(typed_at(marked).as_deref(), Some(typed), "{marked}");
    }
}

/// An Enter right after a `{` is a new line, not the first key there is.
#[test]
fn nothing_is_completed_unasked_where_nothing_is_typed() {
    for marked in ["|", "{|}", "{ \"a\"|: 1 }", "{ \"a\":| }", "{ \"a\": 1,| }", "[|]", "{ \"a\": \"b\"| }", "// a wo|rd\n{}"] {
        assert_eq!(typed_at(marked), None, "{marked}");
    }
}

#[test]
fn only_the_json_server_is_told_the_schemas() {
    let root = Path::new("/project");
    let told = JsonExtension.server_settings(server::JSON_SERVER, root).expect("settings");
    let told: serde_json::Value = serde_json::from_str(&told).unwrap();
    // Without it the server marks nothing.
    assert_eq!(told["json"]["validate"]["enable"], true);
    let schemas = told["json"]["schemas"].as_array().unwrap();
    let of = |file: &str| schemas.iter().find(|schema| schema["fileMatch"].as_array().unwrap().iter().any(|name| name == file)).unwrap();
    assert_eq!(of("package.json")["url"], "https://www.schemastore.org/package.json");
    assert_eq!(of("tsconfig.*.json")["url"], "https://www.schemastore.org/tsconfig.json");
    assert_eq!(JsonExtension.server_settings(server::HTML_SERVER, root), None);
}

/// The languages are the common file types': only their server is declared here.
#[test]
fn the_extension_brings_the_server_alone() {
    let brought = JsonExtension.contributions();
    assert_eq!(brought.language_servers.iter().map(|server| server.id.as_str()).collect::<Vec<_>>(), [server::JSON_SERVER]);
    assert!(brought.languages.is_empty());
}
