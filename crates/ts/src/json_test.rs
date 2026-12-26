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

#[test]
fn the_projects_own_schemas_come_first() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".vscode")).unwrap();
    let own = r#"{
        // Ours.
        "json.schemas": [
            { "fileMatch": ["/data/*.json"], "url": "./schemas/my data.json" },
            { "fileMatch": ["x.json"], "url": "https://example.com/x.json" },
            { "fileMatch": ["y.json"], "schema": { "type": "object" } },
        ],
    }"#;
    std::fs::write(dir.path().join(".vscode/settings.json"), own).unwrap();
    let told: serde_json::Value = serde_json::from_str(&settings(dir.path())).unwrap();
    let schemas = told["json"]["schemas"].as_array().unwrap();
    assert_eq!(schemas.len(), SCHEMAS.len() + 3);
    let url = schemas[0]["url"].as_str().unwrap();
    assert!(url.starts_with("file:///") && url.ends_with("/schemas/my%20data.json"), "{url}");
    assert_eq!(schemas[1]["url"], "https://example.com/x.json");
    assert_eq!(schemas[2]["schema"]["type"], "object");
    assert!(schemas[2]["url"].is_string());
}

#[test]
fn an_accepted_key_takes_a_colon_where_it_has_none() {
    let tail = |marked: &str| {
        let byte = marked.find('|').unwrap();
        JsonExtension.completion_tail("json", &marked.replacen('|', "", 1), byte)
    };
    for marked in ["{ \"module\"| }", "{\n  \"a\": [1, {}],\n  \"b\"|\n}", "{ // \"x\n \"b\"|}", "{ \"a\": { \"b\"|", "{ /* { */ \"say \\\"\"|}"] {
        assert_eq!(tail(marked), Some(": "), "{marked}");
    }
    for marked in ["{ \"module\"|: 1 }", "{ \"a\": \"b\"| }", "[\"a\"|]", "[\"a\", \"b\"|]", "{ \"a\": \"\"| }", "{ a| }", "\"a\"|", "{ \"a\"  |}"] {
        assert_eq!(tail(marked), None, "{marked}");
    }
    assert_eq!(JsonExtension.completion_tail("css", "{ \"a\"", 5), None);
}

#[test]
fn only_a_schema_that_could_not_be_downloaded_is_not_the_files_problem() {
    let is_spurious = |file: &str, message: &str| JsonExtension.is_spurious_server_diagnostic(Path::new("/p"), Path::new(file), "768", message);
    assert!(is_spurious("/p/package.json", "Unable to load schema from 'https://www.schemastore.org/package.json': getaddrinfo ENOTFOUND."));
    assert!(!is_spurious("/p/a.json", "Unable to load schema from '/p/schema.json': No content."));
    assert!(!is_spurious("/p/a.json", "Incorrect type. Expected \"number\"."));
}
