use super::*;

fn targets(source: &str) -> Vec<RunTarget> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    main_guard(&tree, source, Path::new("/p/app.js"))
}

#[test]
fn a_commonjs_guard_gets_a_marker_naming_the_file() {
    let found = targets("function main() {}\n\nif (require.main === module) {\n  main();\n}\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].line, 2);
    assert_eq!(found[0].kind, RunKind::Main);
    assert_eq!(found[0].entry_point, "/p/app.js");
    assert_eq!(found[0].label, "app.js");
}

#[test]
fn the_reverse_order_and_loose_equality_count_too() {
    assert_eq!(targets("if (module === require.main) {}\n").len(), 1);
    assert_eq!(targets("if (require.main == module) {}\n").len(), 1);
}

#[test]
fn an_es_module_guard_counts() {
    assert_eq!(targets("if (import.meta.main) {\n  run();\n}\n").len(), 1);
}

#[test]
fn a_file_without_a_guard_has_no_marker() {
    assert!(targets("const x = 1;\nmodule.exports = x;\n").is_empty());
    assert!(targets("if (require.main === other) {}\n").is_empty());
}

#[test]
fn a_guard_inside_a_function_is_not_a_way_to_run_the_file() {
    assert!(targets("function f() {\n  if (require.main === module) {}\n}\n").is_empty());
}
