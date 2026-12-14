use super::*;

fn grammar(language_id: &str) -> tree_sitter::Language {
    match language_id {
        JAVASCRIPT => tree_sitter_javascript::LANGUAGE.into(),
        TYPESCRIPT => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        TSX => tree_sitter_typescript::LANGUAGE_TSX.into(),
        CSS => tree_sitter_css::LANGUAGE.into(),
        SCSS => crate::SCSS_LANGUAGE.into(),
        other => panic!("no grammar for {other}"),
    }
}

/// The site at the `|` in `marked`, with the `|` taken out.
fn site_at(language_id: &str, marked: &str) -> Option<(String, ModulePathSite)> {
    let byte = marked.find('|').expect("a caret marker");
    let source = marked.replacen('|', "", 1);
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&grammar(language_id)).unwrap();
    let tree = parser.parse(&source, None).unwrap();
    site(language_id, &tree, &source, byte).map(|site| (source[site.content.clone()].to_string(), site))
}

fn content_at(language_id: &str, marked: &str) -> Option<String> {
    site_at(language_id, marked).map(|(content, _)| content)
}

#[test]
fn an_import_or_export_specifier_is_a_path_site() {
    assert_eq!(content_at(TYPESCRIPT, "import type { Task } from '../|'\n").as_deref(), Some("../"));
    assert_eq!(content_at(TYPESCRIPT, "import './st|yles.css'\n").as_deref(), Some("./styles.css"));
    assert_eq!(content_at(JAVASCRIPT, "export * from \"|./a\"\n").as_deref(), Some("./a"));
    assert_eq!(content_at(TSX, "import App from '|'\n").as_deref(), Some(""));
}

#[test]
fn require_dynamic_import_and_import_equals_are_path_sites() {
    assert_eq!(content_at(JAVASCRIPT, "const a = require('./|b')\n").as_deref(), Some("./b"));
    assert_eq!(content_at(TYPESCRIPT, "const c = await import('./c|')\n").as_deref(), Some("./c"));
    assert_eq!(content_at(TYPESCRIPT, "import d = require('./d|')\n").as_deref(), Some("./d"));
}

#[test]
fn other_strings_and_the_outside_of_the_quotes_are_not() {
    assert_eq!(content_at(TYPESCRIPT, "const s = '../|'\n"), None);
    assert_eq!(content_at(TYPESCRIPT, "log('./|a')\n"), None);
    assert_eq!(content_at(TYPESCRIPT, "require('a', './|b')\n"), None);
    assert_eq!(content_at(TYPESCRIPT, "import x from |'./a'\n"), None);
    assert_eq!(content_at(TYPESCRIPT, "import x from './a'|\n"), None);
    assert_eq!(content_at(TYPESCRIPT, "import x from '../|\nconst a = 1\n"), None);
}

#[test]
fn script_extensions_are_implied_unless_the_file_spells_them_out() {
    let (_, ts) = site_at(TYPESCRIPT, "import { a } from './|'\n").unwrap();
    assert_eq!(ts.implied_extensions, [".d.ts", ".ts", ".tsx", ".js", ".jsx"]);
    assert!(ts.bare_names_are_packages);

    let (_, js) = site_at(JAVASCRIPT, "import { a } from './|'\n").unwrap();
    assert_eq!(js.implied_extensions, [".js", ".jsx"]);

    let (_, spelled) = site_at(TYPESCRIPT, "import { b } from './b.js'\nimport { a } from './|'\n").unwrap();
    assert!(spelled.implied_extensions.is_empty());

    let (_, typing_one) = site_at(TYPESCRIPT, "import { a } from './a.js|'\n").unwrap();
    assert!(!typing_one.implied_extensions.is_empty(), "the path being typed does not decide");
}

#[test]
fn stylesheet_imports_and_urls_are_relative_path_sites() {
    let (content, css) = site_at(CSS, "@import \"./ba|se.css\";\n").unwrap();
    assert_eq!(content, "./base.css");
    assert!(!css.bare_names_are_packages);
    assert!(css.implied_extensions.is_empty());

    assert_eq!(content_at(CSS, "a { background: url('img/|x.png'); }\n").as_deref(), Some("img/x.png"));
    assert_eq!(content_at(CSS, "a { content: 'x|'; }\n"), None);

    let (content, scss) = site_at(SCSS, "@use \"variab|les\";\n").unwrap();
    assert_eq!(content, "variables");
    assert_eq!(scss.implied_extensions, [".scss"]);
}
