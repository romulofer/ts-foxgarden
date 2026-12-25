use fg_extension::TestOutcome;

use super::*;

/// What `node --test --test-reporter=junit` writes.
const NODE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<testsuites>
	<testsuite name="Calc" tests="3" failures="1" skipped="1">
		<testcase name="adds" time="0.001" classname="Calc" file="/p/a.test.js"/>
		<testcase name="bad &lt;x>" time="0.001" classname="Calc" file="/p/a.test.js" failure="1 == 2">
			<failure type="testCodeFailure" message="1 == 2">
Error [ERR_TEST_FAILURE]: 1 == 2
      at TestContext.&lt;anonymous> (/p/a.test.js:4:37)
			</failure>
		</testcase>
		<testcase name="later" classname="Calc" file="/p/a.test.js">
			<skipped type="skipped" message="true"/>
		</testcase>
	</testsuite>
	<!-- tests 3 -->
</testsuites>
"#;

#[test]
fn every_test_case_of_nested_suites_is_read_with_its_outcome() {
    let cases = parse(NODE).unwrap();
    let outcomes: Vec<_> = cases.iter().map(|c| (c.classname.as_str(), c.name.as_str(), c.outcome)).collect();
    assert_eq!(
        outcomes,
        [("Calc", "adds", TestOutcome::Passed), ("Calc", "bad <x>", TestOutcome::Failed), ("Calc", "later", TestOutcome::Skipped)]
    );
}

#[test]
fn a_failure_keeps_its_message_and_its_stack_with_entities_resolved() {
    let cases = parse(NODE).unwrap();
    let detail = cases[1].detail.as_deref().unwrap();
    assert!(detail.starts_with("1 == 2\n"), "{detail:?}");
    assert!(detail.contains("at TestContext.<anonymous> (/p/a.test.js:4:37)"), "{detail:?}");
    assert_eq!(cases[0].detail, None);
    assert_eq!(cases[2].detail, None);
}

/// What `bun test --reporter=junit` writes: the stack in one line, with `&#10;` for each break.
#[test]
fn bun_nests_suites_and_escapes_line_breaks_as_character_references() {
    let xml = r#"<testsuites name="bun test"><testsuite name="b.test.js"><testsuite name="Calc"><testsuite name="deep">
      <testcase name="bad" classname="deep &gt; Calc" file="b.test.js" line="2">
        <failure type="AssertionError" message="expected&#10;2">AssertionError: expected&#10;2&#10;      at b.test.js:2:102&#10;</failure>
      </testcase></testsuite></testsuite></testsuite></testsuites>"#;
    let cases = parse(xml).unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].classname, "Calc > deep", "the outermost group first, without the file");
    assert_eq!(cases[0].outcome, TestOutcome::Failed);
    assert!(cases[0].detail.as_deref().unwrap().contains("\n      at b.test.js:2:102\n"));
}

/// Vitest names a case by its file and joins the groups with `>`.
#[test]
fn a_vitest_case_is_named_by_its_file_and_its_group_path() {
    let xml = r#"<testsuites><testsuite name="src/a.test.ts"><testcase classname="src/a.test.ts" name="Calc &gt; adds" time="0.1"><error message="boom" type="Error">Error: boom
 ❯ src/a.test.ts:4:20</error></testcase></testsuite></testsuites>"#;
    let cases = parse(xml).unwrap();
    assert_eq!((cases[0].classname.as_str(), cases[0].name.as_str(), cases[0].outcome), ("src/a.test.ts", "Calc > adds", TestOutcome::Errored));
    assert!(cases[0].detail.as_deref().unwrap().contains("❯ src/a.test.ts:4:20"));
}

#[test]
fn text_that_is_not_xml_is_an_error_not_a_pass() {
    assert!(parse("<testsuites><testcase name=\"a\"></testsuite>").is_err());
}

/// Before Node 24 every `classname` is `test`.
#[test]
fn a_node_case_is_named_by_the_suites_around_it() {
    let xml = r#"<testsuites><testsuite name="Calc"><testsuite name="deep"><testcase name="a" classname="test"/></testsuite><testcase name="b" classname="test"/></testsuite>
      <testcase name="c" classname="test"/></testsuites>"#;
    let named: Vec<_> = parse(xml).unwrap().into_iter().map(|case| (case.classname, case.name)).collect();
    assert_eq!(named, [("Calc > deep".into(), "a".into()), ("Calc".into(), "b".into()), (String::new(), "c".into())]);
}
