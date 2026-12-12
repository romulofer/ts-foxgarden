use super::*;

fn targets_in(file: &str, source: &str) -> Vec<(usize, RunKind, String)> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    test_targets(&tree, source, Path::new(file)).into_iter().map(|t| (t.line, t.kind, t.entry_point)).collect()
}

fn targets(source: &str) -> Vec<(usize, RunKind, String)> {
    targets_in("/p/calc.test.js", source)
}

#[test]
fn a_test_gets_a_marker_that_names_the_file_and_the_test() {
    let found = targets("test('adds', () => {\n  expect(1 + 1).toBe(2);\n});\n");
    assert_eq!(found, [(0, RunKind::SingleTest, "/p/calc.test.js::adds".to_string())]);
}

#[test]
fn a_group_and_its_tests_are_marked_and_the_tests_carry_the_groups_name() {
    let found = targets("describe(\"Calc\", () => {\n  it(\"adds\", () => {});\n  it('subtracts', () => {});\n});\n");
    assert_eq!(
        found,
        [
            (0, RunKind::Test, "/p/calc.test.js::Calc".to_string()),
            (1, RunKind::SingleTest, "/p/calc.test.js::Calc::adds".to_string()),
            (2, RunKind::SingleTest, "/p/calc.test.js::Calc::subtracts".to_string()),
        ]
    );
}

#[test]
fn groups_nest() {
    let found = targets("describe('a', () => {\n  describe('b', () => {\n    test('c', () => {});\n  });\n});\n");
    assert_eq!(found[2], (2, RunKind::SingleTest, "/p/calc.test.js::a::b::c".to_string()));
}

#[test]
fn a_test_in_a_function_callback_and_a_template_name_count() {
    let found = targets("suite('s', function () {\n  test(`t`, async function () {});\n});\n");
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].2, "/p/calc.test.js::s::t");
}

#[test]
fn only_is_marked_and_skip_and_todo_are_not() {
    assert_eq!(targets("it.only('a', () => {});\n").len(), 1);
    assert!(targets("it.skip('a', () => {});\n").is_empty());
    assert!(targets("test.todo('a');\n").is_empty());
    assert!(targets("test.skip.each([1])('a %s', () => {});\n").is_empty());
}

#[test]
fn a_table_of_tests_gets_one_marker_named_by_its_pattern() {
    let found = targets("describe.each([[1]])('with %i', () => {\n  it.each([2, 3])('adds $a', () => {});\n});\n");
    assert_eq!(
        found,
        [
            (0, RunKind::Test, "/p/calc.test.js::with %i".to_string()),
            (1, RunKind::SingleTest, "/p/calc.test.js::with %i::adds $a".to_string()),
        ]
    );
}

#[test]
fn a_table_in_a_tagged_template_and_an_only_table_count() {
    assert_eq!(targets("test.each`\n  a | b\n  ${1} | ${2}\n`('$a and $b', () => {});\n")[0].2, "/p/calc.test.js::$a and $b");
    assert_eq!(targets("test.only.each([1])('one %s', () => {});\n").len(), 1);
}

#[test]
fn playwrights_groups_are_groups_in_any_mode() {
    let source = "import { test } from '@playwright/test';\ntest.describe('login', () => {\n  test('works', async ({ page }) => {});\n});\n\
                  test.describe.serial('s', () => {});\ntest.describe.parallel.only('p', () => {});\n";
    let found = targets_in("/p/e2e/login.spec.ts", source);
    assert_eq!(
        found,
        [
            (1, RunKind::Test, "/p/e2e/login.spec.ts::login".to_string()),
            (2, RunKind::SingleTest, "/p/e2e/login.spec.ts::login::works".to_string()),
            (4, RunKind::Test, "/p/e2e/login.spec.ts::s".to_string()),
            (5, RunKind::Test, "/p/e2e/login.spec.ts::p".to_string()),
        ]
    );
}

#[test]
fn playwrights_hooks_and_configuration_are_not_tests() {
    assert!(targets("test.describe.configure({ mode: 'serial' });\ntest.beforeEach(async () => {});\ntest.use({ locale: 'en' });\n").is_empty());
}

#[test]
fn a_name_that_is_not_a_plain_literal_is_not_marked() {
    assert!(targets("test(name, () => {});\n").is_empty());
    assert!(targets("test(`a ${x}`, () => {});\n").is_empty());
    assert!(targets("test('it\\'s', () => {});\n").is_empty());
    assert!(targets("test('', () => {});\n").is_empty());
}

#[test]
fn other_calls_are_not_tests() {
    assert!(targets("expect(1).toBe(1);\nconsole.log('x');\nrun('a', () => {});\n").is_empty());
}

#[test]
fn a_file_that_is_not_a_test_file_has_no_markers() {
    assert!(targets_in("/p/calc.js", "test('adds', () => {});\n").is_empty());
}

#[test]
fn spec_files_underscore_names_and_test_directories_count() {
    for file in ["/p/calc.spec.ts", "/p/calc_test.js", "/p/test.js", "/p/__tests__/calc.js", "/p/test/calc.js", "/p/src/tests/calc.js"] {
        assert_eq!(targets_in(file, "test('a', () => {});\n").len(), 1, "{file}");
    }
}

/// A callee's name is read off its property chain, which used to recurse once
/// per `.` until the stack overflowed (`TECHNICAL_DEBT.md` #31).
#[test]
fn a_callee_chained_far_deeper_than_the_stack_allows_is_read_without_overflowing() {
    let chain = format!("test{}", ".x".repeat(200_000));
    assert!(targets(&format!("{chain}('a', () => {{}});\n")).is_empty());
    assert_eq!(targets("test.only('a', () => {});\n").len(), 1, "a short chain still names the callee");
}
