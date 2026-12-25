use std::path::PathBuf;

use fg_extension::TestOutcome;

use super::*;

fn case(classname: &str, name: &str) -> TestCase {
    TestCase { classname: classname.into(), name: name.into(), outcome: TestOutcome::Failed, detail: Some(String::new()) }
}

/// A project that declares `package`, with a test file of `source`.
fn project(package: &str, source: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), format!(r#"{{"devDependencies":{{{package}}}}}"#)).unwrap();
    let file = dir.path().join("a.test.js");
    std::fs::write(&file, source).unwrap();
    let file = file.display().to_string();
    (dir, file)
}

/// The expression for `cases`, failed in a run of the project's test file.
fn expression(package: &str, source: &str, cases: &[TestCase]) -> Option<String> {
    let (dir, file) = project(package, source);
    let filter = failed_filter(dir.path(), &cases.iter().collect::<Vec<_>>(), &format!("{file}::calc::")).unwrap();
    assert_eq!(file_of(&filter), file);
    pattern_of(&filter).map(str::to_string)
}

const VITEST: &str = r#""vitest":"^5""#;
const JEST: &str = r#""jest":"^30""#;

#[test]
fn a_vitest_name_matches_with_and_without_the_sign_between_its_groups() {
    let cases = [case("a.test.js", "calc > a::b"), case("a.test.js", "adds (1)"), case("a.test.js", "adds (1)")];
    assert_eq!(expression(VITEST, "", &cases).unwrap(), r"^\s*calc(?:\s>)?\sa::b$|^\s*adds\s\(1\)$");
}

#[test]
fn a_jest_test_outside_of_any_group_is_told_from_a_group_named_as_the_file() {
    let cases = [case("calc > deep", "adds"), case("a.test.js", "adds")];
    assert_eq!(expression(JEST, "", &cases).unwrap(), r"^\s*calc(?:\s>)?\sdeep\sadds$|^(?:a\.test\.js\s)?adds$");
}

#[test]
fn a_file_that_could_not_be_loaded_is_run_whole() {
    assert_eq!(expression(VITEST, "", &[case("a.test.js", "x"), case("a.test.js", "a.test.js")]), None);
    assert_eq!(expression(JEST, "", &[case("a.test.js", FILE_FAILED)]), None);
    assert_eq!(expression("", "", &[case("", "a.test.js")]), None);
}

const NODE: &str = "describe('calc', () => { describe('a > b', () => { it('adds', () => {}) }) })
test('outer', async (t) => { await t.test('sub > one', async (t) => { await t.test('bad', () => {}) }) })
";

#[test]
fn a_node_test_is_named_with_its_groups_or_alone() {
    let cases = [case("calc > a > b", "adds"), case("", "adds")];
    assert_eq!(expression("", NODE, &cases).unwrap(), r"^(?:calc(?:\s>)?\sa(?:\s>)?\sb\s)?(?:adds)$|^(?:adds)$");
}

#[test]
fn a_node_test_inside_another_test_is_run_by_the_outer_one() {
    assert_eq!(expression("", NODE, &[case("outer", "sub")]).unwrap(), "^(?:outer)$");
    assert_eq!(
        expression("", NODE, &[case("calc > sub > one", "bad")]).unwrap(),
        r"^(?:calc\s)?(?:sub|sub\s>\sone)$",
        "the report does not tell where the outer test's name ends"
    );
}

#[test]
fn too_many_failed_tests_for_a_command_line_run_the_whole_file() {
    let cases: Vec<TestCase> = (0..300).map(|n| case("a.test.js", &format!("a test with a longer name {n}"))).collect();
    assert_eq!(expression(VITEST, "", &cases), None);
}

#[test]
fn there_is_no_filter_without_failed_tests() {
    let (dir, file) = project(VITEST, "");
    assert_eq!(failed_filter(dir.path(), &[], &file), None);
}

/// Runs what the filter of the first run's failures gives, with real runners:
/// `FOXGARDEN_TEST_RUNNERS=<dir> cargo test real_runner -- --ignored`, where
/// the folder holds one for each of `vitest`, `jest` and `playwright` with its
/// `node_modules`; other Vitest versions in folders whose names start with
/// `vitest`. Bun and Node are found on `PATH`.
#[test]
#[ignore]
fn real_runners_run_only_the_failed_tests_again() {
    let runners = PathBuf::from(std::env::var("FOXGARDEN_TEST_RUNNERS").expect("FOXGARDEN_TEST_RUNNERS"));
    let mut names: Vec<String> = std::fs::read_dir(&runners).unwrap().flatten().filter(|entry| entry.path().join("node_modules").is_dir()).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.extend(["bun".to_string(), "node".to_string()]);
    let tables = "  test.each([[1], [2], [3]])('row %i', (n) => { check(n, 2) })\n";
    let body = |test: &str, group: &str, rows: &str| {
        format!(
            "{group}('calc (a|b)', () => {{
  {test}('adds', () => {{ check(1, 1) }})
  {test}('adds 100%% of $x', () => {{ check(1, 2) }})
  {group}('inner::deep', () => {{ {test}('bad > one', () => {{ check(1, 2) }}) }})
{rows}}})
{test}('adds', () => {{ check(1, 3) }})
{test}('adds more', () => {{ check(1, 1) }})
"
        )
    };
    std::thread::scope(|scope| {
        for name in &names {
            let (runners, body) = (&runners, &body);
            scope.spawn(move || {
                let expect = "const check = (a, b) => expect(a).toBe(b)\n";
                let (package, file, source) = match name.as_str() {
                    vitest if vitest.starts_with("vitest") => ("\"vitest\":\"*\"", "a.test.js", format!("import {{describe, test, expect}} from 'vitest'\n{expect}{}", body("test", "describe", tables))),
                    "jest" => ("\"jest\":\"*\"", "a.test.js", format!("{expect}{}", body("test", "describe", tables))),
                    "playwright" => (
                        "\"@playwright/test\":\"*\"",
                        "a.spec.js",
                        format!("const {{test, expect}} = require('@playwright/test')\n{expect}{}test('tagged', {{ tag: '@slow' }}, () => {{ check(1, 2) }})\n", body("test", "test.describe", "")),
                    ),
                    "bun" => ("", "a.test.js", format!("import {{describe, test, expect}} from 'bun:test'\n{expect}{}", body("test", "describe", tables))),
                    "node" => (
                        "",
                        "a.test.mjs",
                        format!(
                            "import {{describe, test}} from 'node:test'\nimport assert from 'node:assert'\nconst check = (a, b) => assert.equal(a, b)\n{}test('outer', async (t) => {{ await t.test('sub bad', () => {{ check(1, 2) }}) }})\n",
                            body("test", "describe", "")
                        ),
                    ),
                    other => panic!("no such runner: {other}"),
                };
                let (dir, _) = project(package, "");
                let root = dir.path();
                std::fs::remove_file(root.join("a.test.js")).unwrap();
                std::fs::write(root.join(file), source).unwrap();
                if name == "bun" {
                    std::fs::write(root.join("bun.lock"), "").unwrap();
                }
                #[cfg(unix)]
                if runners.join(name).is_dir() && !["bun", "node"].contains(&name.as_str()) {
                    std::os::unix::fs::symlink(runners.join(name).join("node_modules"), root.join("node_modules")).unwrap();
                }
                let run = |filter: &str| {
                    let spec = crate::run::test_command(root, filter);
                    let output = std::process::Command::new(&spec.program).args(&spec.args).current_dir(&spec.cwd).envs(spec.env.iter().cloned()).output().unwrap();
                    let cases = crate::report::results(root);
                    assert!(!cases.is_empty(), "{name}: {}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
                    cases
                };
                let ran = |cases: &[TestCase]| {
                    let mut names: Vec<String> = cases.iter().filter(|case| case.outcome != TestOutcome::Skipped).map(|case| format!("{} | {} {:?}", case.classname, case.name, case.outcome)).collect();
                    names.sort();
                    names
                };
                let path = root.join(file).display().to_string();
                let first = run(&path);
                let failed: Vec<&TestCase> = first.iter().filter(|case| case.detail.is_some()).collect();
                assert!(failed.len() >= 4, "{name}: {:?}", ran(&first));
                let filter = failed_filter(root, &failed, &path).unwrap();
                let mut again = run(&filter);
                assert!(again.iter().filter(|case| case.outcome != TestOutcome::Skipped).count() < first.len(), "{name}: {filter}");
                if name == "node" {
                    // Node goes by a test's own name too, so the `adds` of `calc` runs with the one that failed.
                    again.retain(|case| case.detail.is_some());
                }
                assert_eq!(ran(&again), ran(&failed.iter().map(|case| (*case).clone()).collect::<Vec<_>>()), "{name}: {filter}");
                // One alone, the last run being that of the filter.
                let alone = failed.iter().find(|case| case.name.contains("100%")).unwrap();
                let filter = failed_filter(root, &[alone], &filter).unwrap();
                assert_eq!(ran(&run(&filter)), ran(&[(*alone).clone()]), "{name}: {filter}");
            });
        }
    });
}
