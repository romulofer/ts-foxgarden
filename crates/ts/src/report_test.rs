use fg_extension::TestOutcome;

use super::*;

fn failed(detail: &str) -> TestCase {
    TestCase { classname: "Calc".into(), name: "bad".into(), outcome: TestOutcome::Failed, detail: Some(detail.into()) }
}

fn project(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    dir
}

#[test]
fn a_frame_in_parentheses_with_an_absolute_path_is_found() {
    let dir = project(&["a.test.js"]);
    let path = dir.path().join("a.test.js");
    let detail = format!("Error: 1 == 2\n    at TestContext.<anonymous> ({}:4:37)\n    at node:internal/x:1:1", path.display());
    let location = failure_location(dir.path(), &failed(&detail)).unwrap();
    assert_eq!((location.path, location.line), (path, 4));
}

#[test]
fn a_relative_frame_after_a_marker_is_found() {
    let dir = project(&["src/a.test.ts"]);
    let location = failure_location(dir.path(), &failed("AssertionError: x\n ❯ src/a.test.ts:12:20")).unwrap();
    assert_eq!((location.path, location.line), (dir.path().join("src/a.test.ts"), 12));
}

#[test]
fn a_playwright_failure_points_at_its_assertion_not_its_title() {
    let dir = project(&["e2e/login.spec.ts"]);
    let path = dir.path().join("e2e/login.spec.ts");
    // What Playwright 1.61 writes into its JUnit report's `<failure>`.
    let detail = format!(
        "  e2e/login.spec.ts:4:7 \u{203a} login (form) \u{203a} fails \u{2500}\u{2500}\u{2500}\n\n    Error: expect(received).toBe(expected)\n\n    > 9 |   test('fails', async () => {{ expect(1).toBe(2); }});\n        at {}:9:41\n\n    Error Context: test-results/x/error-context.md",
        path.display()
    );
    let location = failure_location(dir.path(), &failed(&detail)).unwrap();
    assert_eq!((location.path, location.line), (path, 9));
}

#[test]
fn a_frame_without_a_column_is_found() {
    let dir = project(&["a.test.js"]);
    assert_eq!(failure_location(dir.path(), &failed("at a.test.js:9")).unwrap().line, 9);
}

#[test]
fn a_dependencys_frame_is_skipped_for_the_tests_own() {
    let dir = project(&["node_modules/lib/index.js", "a.test.js"]);
    let detail = "at node_modules/lib/index.js:3:1\nat a.test.js:7:5";
    assert_eq!(failure_location(dir.path(), &failed(detail)).unwrap().line, 7);
}

#[test]
fn a_frame_into_a_file_that_is_not_there_is_not_a_location() {
    let dir = project(&[]);
    assert_eq!(failure_location(dir.path(), &failed("at gone.test.js:7:5")), None);
    assert_eq!(failure_location(dir.path(), &failed("no frames at all")), None);
}

#[test]
fn a_passing_case_has_no_location() {
    let dir = project(&["a.test.js"]);
    let case = TestCase { detail: None, outcome: TestOutcome::Passed, ..failed("") };
    assert_eq!(failure_location(dir.path(), &case), None);
}

#[test]
fn results_read_a_junit_report_in_a_jest_project_that_a_playwright_run_wrote() {
    let dir = project(&[]);
    std::fs::write(dir.path().join("package.json"), r#"{"devDependencies":{"jest":"^29","@playwright/test":"^1"}}"#).unwrap();
    let path = report_path(dir.path(), Runner::Playwright);
    std::fs::write(&path, r#"<testsuites><testsuite><testcase classname="login.spec.ts" name="login › works"/></testsuite></testsuites>"#).unwrap();
    let cases = results(dir.path());
    std::fs::remove_file(&path).unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].name, "login › works");
}

#[test]
fn results_read_the_report_of_the_runner_the_project_uses() {
    let dir = project(&[]);
    std::fs::write(dir.path().join("package.json"), r#"{"devDependencies":{"jest":"^29"}}"#).unwrap();
    let path = report_path(dir.path(), Runner::Jest);
    assert_eq!(path.extension().unwrap(), "json");
    std::fs::write(&path, r#"{"testResults":[{"name":"/p/a.js","assertionResults":[{"title":"t","status":"passed","ancestorTitles":[]}]}]}"#).unwrap();
    let cases = results(dir.path());
    std::fs::remove_file(&path).unwrap();
    assert_eq!(cases.len(), 1);
}

#[test]
fn no_report_is_no_results() {
    let dir = project(&[]);
    let _ = std::fs::remove_file(report_path(dir.path(), Runner::Node));
    assert!(results(dir.path()).is_empty());
}

#[test]
fn a_frame_relative_to_a_workspace_member_is_found() {
    let dir = project(&["packages/web/package.json", "packages/web/src/a.test.ts"]);
    std::fs::write(dir.path().join("package.json"), r#"{"workspaces":["packages/*"]}"#).unwrap();
    let location = failure_location(dir.path(), &failed("AssertionError: x\n ❯ src/a.test.ts:3:9")).unwrap();
    assert_eq!((location.path, location.line), (dir.path().join("packages/web/src/a.test.ts"), 3));
}
