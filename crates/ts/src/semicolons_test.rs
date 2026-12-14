use super::*;

fn with_semicolons(language: tree_sitter::Language, source: &str) -> String {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    fg_extension::apply_save_edits(source, &missing_semicolons(&tree, source)).unwrap()
}

fn ts(source: &str) -> String {
    with_semicolons(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), source)
}

fn js(source: &str) -> String {
    with_semicolons(tree_sitter_javascript::LANGUAGE.into(), source)
}

#[test]
fn statements_left_to_automatic_insertion_get_their_semicolon() {
    let source = "import { a } from './a'\nconst API_URL = 'x'\nlet n\nn = 1\nfoo()\nexport { a }\nexport default n\n";
    let expected = "import { a } from './a';\nconst API_URL = 'x';\nlet n;\nn = 1;\nfoo();\nexport { a };\nexport default n;\n";
    assert_eq!(ts(source), expected);
    assert_eq!(js(source), expected);
}

#[test]
fn statements_that_already_have_one_are_left_alone() {
    let source = "const a = 1;\nfoo();\nfor (let i = 0; i < 3; i++) {}\n";
    assert_eq!(ts(source), source);
}

#[test]
fn statements_inside_functions_and_callbacks_get_theirs() {
    let source = "function f() {\n  if (x) return 1\n  throw new Error('e')\n}\nitems.forEach((i) => {\n  log(i)\n})\n";
    let expected = "function f() {\n  if (x) return 1;\n  throw new Error('e');\n}\nitems.forEach((i) => {\n  log(i);\n});\n";
    assert_eq!(ts(source), expected);
}

#[test]
fn declarations_and_blocks_take_none() {
    let source = "function f() {}\nclass A {}\nexport function g() {}\nexport default function () {}\nexport class B {}\nif (a) {}\ninterface I {}\nenum E { A }\n";
    assert_eq!(ts(source), source);
}

#[test]
fn the_semicolon_goes_before_a_trailing_comment() {
    assert_eq!(ts("foo() // call\nbar() /* b */\n"), "foo(); // call\nbar(); /* b */\n");
}

#[test]
fn typescript_type_aliases_overloads_and_members_get_theirs() {
    let source = "type Id = string\nfunction f(a: string): void\nfunction f(a: any) {}\ninterface Task {\n  id: Id\n  done(): boolean\n}\nclass C {\n  name = 'c'\n  count: number\n  run() {}\n}\n";
    let expected = "type Id = string;\nfunction f(a: string): void;\nfunction f(a: any) {}\ninterface Task {\n  id: Id;\n  done(): boolean;\n}\nclass C {\n  name = 'c';\n  count: number;\n  run() {}\n}\n";
    assert_eq!(ts(source), expected);
}

#[test]
fn members_on_one_line_or_separated_by_commas_are_left_alone() {
    let source = "type P = { x: number }\ninterface Q {\n  a: string,\n  b: string;\n}\n";
    assert_eq!(ts(source), "type P = { x: number };\ninterface Q {\n  a: string,\n  b: string;\n}\n");
}

#[test]
fn javascript_class_fields_get_theirs() {
    assert_eq!(js("class A {\n  x = 1\n  static y\n}\n"), "class A {\n  x = 1;\n  static y;\n}\n");
}

#[test]
fn a_statement_with_a_syntax_error_is_left_alone() {
    let source = "const a = (\nfoo()\n";
    let edited = ts(source);
    assert!(!edited.starts_with("const a = (;"), "{edited:?}");
}

#[test]
fn the_action_answers_only_for_its_own_id_and_languages() {
    let extension = crate::TsExtension;
    let source = "foo()\n";
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    use fg_extension::Extension;
    assert_eq!(extension.save_action_edits(SEMICOLONS_ACTION, TYPESCRIPT, &tree, source).len(), 1);
    assert!(extension.save_action_edits("other", TYPESCRIPT, &tree, source).is_empty());
    assert!(extension.save_action_edits(SEMICOLONS_ACTION, crate::CSS, &tree, source).is_empty());
    assert!(!contribution().enabled_by_default);
}
