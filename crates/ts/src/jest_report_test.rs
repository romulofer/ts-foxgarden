use fg_extension::TestOutcome;

use super::*;

const REPORT: &str = r#"{
  "numTotalTests": 4,
  "testResults": [
    {"name": "/p/src/calc.test.js", "status": "failed", "assertionResults": [
      {"ancestorTitles": ["Calc"], "title": "adds", "status": "passed", "failureMessages": []},
      {"ancestorTitles": ["Calc", "inner"], "title": "bad", "status": "failed",
       "failureMessages": ["\u001b[31mError: expected 2\u001b[39m\n    at Object.<anonymous> (/p/src/calc.test.js:4:21)"]},
      {"ancestorTitles": [], "title": "later", "status": "pending", "failureMessages": []},
      {"ancestorTitles": ["Calc"], "title": "todo", "status": "todo", "failureMessages": []}
    ]},
    {"name": "/p/src/broken.test.js", "status": "failed", "message": "\u001b[1mSyntaxError\u001b[22m: Unexpected token", "assertionResults": []}
  ]
}"#;

#[test]
fn each_test_of_each_file_is_read_with_its_outcome_and_group_path() {
    let cases = parse(REPORT).unwrap();
    let rows: Vec<_> = cases.iter().map(|c| (c.classname.as_str(), c.name.as_str(), c.outcome)).collect();
    assert_eq!(
        rows,
        [
            ("Calc", "adds", TestOutcome::Passed),
            ("Calc > inner", "bad", TestOutcome::Failed),
            ("calc.test.js", "later", TestOutcome::Skipped),
            ("Calc", "todo", TestOutcome::Skipped),
            ("broken.test.js", "(the file could not run)", TestOutcome::Errored),
        ]
    );
}

#[test]
fn colour_codes_are_taken_out_of_the_messages() {
    let cases = parse(REPORT).unwrap();
    assert_eq!(cases[1].detail.as_deref(), Some("Error: expected 2\n    at Object.<anonymous> (/p/src/calc.test.js:4:21)"));
    assert_eq!(cases[4].detail.as_deref(), Some("SyntaxError: Unexpected token"));
}

#[test]
fn a_report_that_is_not_jests_is_an_error() {
    assert!(parse("{}").is_err());
    assert!(parse("not json").is_err());
}
