use super::*;
use std::path::PathBuf;

fn write(file: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    file.to_path_buf()
}

/// An environment with `node` on the path, wherever the test runs.
fn command(root: &Path, language_id: &str, file: &Path) -> Option<CommandSpec> {
    let bin = root.join("bin-with-node");
    write(&bin.join("node"), "");
    let env = NodeEnv { path: Some(bin.into_os_string()), ..NodeEnv::default() };
    linter_in(language_id, root, file, &env).map(|linter| linter.command)
}

/// The folder ESLint runs in for `packages/web/src/app.ts` in a project of
/// `files`, with ESLint installed at its root.
fn runs_in(files: &[(&str, &str)]) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let program = write(&root.join("node_modules/.bin/eslint"), "");
    for (name, text) in files {
        write(&root.join(name), text);
    }
    let command = command(root, TYPESCRIPT, &root.join("packages/web/src/app.ts"))?;
    assert_eq!(command.program, program);
    Some(command.cwd.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
}

#[test]
fn a_flat_configuration_is_run_where_it_is() {
    assert_eq!(runs_in(&[("eslint.config.mjs", "")]).as_deref(), Some(""));
    assert_eq!(runs_in(&[("eslint.config.js", ""), ("packages/web/eslint.config.ts", "")]).as_deref(), Some("packages/web"));
}

#[test]
fn the_older_configuration_is_run_from_its_package() {
    let package = ("packages/web/package.json", "{}");
    assert_eq!(runs_in(&[package, ("packages/web/src/.eslintrc.json", "{}")]).as_deref(), Some("packages/web"));
    assert_eq!(runs_in(&[("packages/web/package.json", r#"{ "eslintConfig": {} }"#)]).as_deref(), Some("packages/web"));
    assert_eq!(runs_in(&[package, (".eslintrc.cjs", "")]).as_deref(), Some(""));
}

#[test]
fn a_project_that_is_not_set_up_for_eslint_is_not_checked() {
    assert_eq!(runs_in(&[("package.json", r#"{ "devDependencies": { "eslint": "9" } }"#)]), None);

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("eslint.config.js"), "");
    let file = root.join("a.js");
    assert_eq!(command(root, JAVASCRIPT, &file), None, "not installed");
    write(&root.join("node_modules/.bin/eslint"), "");
    let args = command(root, JAVASCRIPT, &file).unwrap().args;
    assert_eq!(args, ["--format", "json", "--stdin", "--stdin-filename", file.to_str().unwrap()]);
    assert_eq!(command(root, "java", &root.join("A.java")), None);
}

/// What ESLint 10.7.0 answered for this text.
const SOURCE: &str = "const s = \"é😀\"; let total = 1;\nif (s == total) { console.log(!!s ? 1 : 2) }\n";
const REPORT: &str = r#"[{"filePath":"/p/a.js","messages":[
    {"ruleId":"prefer-const","severity":2,"message":"'total' is never reassigned. Use 'const' instead.","line":1,"column":22,"messageId":"useConst","endLine":1,"endColumn":27,"fix":{"range":[17,31],"text":"const total = 1;"}},
    {"ruleId":"eqeqeq","severity":1,"message":"Expected '===' and instead saw '=='.","line":2,"column":7,"messageId":"unexpected","endLine":2,"endColumn":9,"suggestions":[{"messageId":"replaceOperator","fix":{"range":[38,40],"text":"==="},"desc":"Use '===' instead of '=='."}]}
],"errorCount":1}]"#;

#[test]
fn a_report_is_read_with_its_fixes() {
    let found = findings(SOURCE, REPORT, "").unwrap();
    let [total, equals] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(&SOURCE[total.range.clone()], "total");
    assert_eq!((total.severity, total.rule.as_deref()), (ProblemSeverity::Error, Some("prefer-const")));
    let [fix] = total.fixes.as_slice() else { panic!("{total:?}") };
    assert_eq!((fix.is_automatic, &fix.title), (true, &None));
    assert_eq!(&SOURCE[fix.edits[0].start..fix.edits[0].end], "let total = 1;");

    assert_eq!((&SOURCE[equals.range.clone()], equals.severity), ("==", ProblemSeverity::Warning));
    let [fix] = equals.fixes.as_slice() else { panic!("{equals:?}") };
    assert_eq!((fix.is_automatic, fix.title.as_deref()), (false, Some("Use '===' instead of '=='.")));
    assert_eq!(&SOURCE[fix.edits[0].start..fix.edits[0].end], "==");
}

fn messages(source: &str, messages: &str) -> Vec<LintFinding> {
    findings(source, &format!(r#"[{{"messages":[{messages}]}}]"#), "").unwrap()
}

#[test]
fn what_is_no_problem_of_the_code_is_left_out() {
    let ignored = r#"{"ruleId":null,"fatal":false,"severity":1,"message":"File ignored because no matching configuration was supplied."}"#;
    let syntax = r#"{"ruleId":null,"fatal":true,"severity":2,"message":"Parsing error: Unexpected token :","line":1,"column":1}"#;
    let project = r#"{"ruleId":null,"fatal":true,"severity":2,"message":"Parsing error: a.ts was not found by the project service.","line":1,"column":1}"#;
    let directive = r#"{"ruleId":null,"severity":1,"message":"Unused eslint-disable directive","line":1,"column":1,"fix":{"range":[0,1],"text":" "}}"#;
    assert!(messages("a: b", &[ignored, syntax].join(",")).is_empty());
    let told = messages("a: b", &[project, directive].join(","));
    assert_eq!(told.iter().map(|finding| finding.fixes.len()).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn lines_end_as_they_do_in_javascript_and_a_byte_order_mark_does_not_count() {
    let source = "\u{feff}a\r\nb\u{2028}c\n";
    let at = |line: usize, column: usize, unit: usize| {
        let text = format!(r#"{{"severity":2,"message":"m","line":{line},"column":{column},"fix":{{"range":[{unit},{unit}],"text":""}}}}"#);
        let found = messages(source, &text);
        (found[0].range.start, found[0].fixes[0].edits[0].start)
    };
    let byte = |of: char| source.find(of).unwrap();
    assert_eq!(at(1, 1, 0), (byte('a'), byte('a')));
    assert_eq!(at(2, 1, 3), (byte('b'), byte('b')));
    assert_eq!(at(3, 1, 5), (byte('c'), byte('c')));
    assert_eq!(at(9, 1, 7), (source.len(), source.len()));
}

#[test]
fn an_eslint_that_could_not_check_the_file_says_why() {
    let stderr = "\nOops! Something went wrong! :(\n\nESLint: 10.7.0\n\nESLint couldn't find an eslint.config.(js|mjs|cjs) file.\n\nFrom ESLint v9.0.0, ...\n";
    assert_eq!(findings("", "", stderr), Err("ESLint couldn't find an eslint.config.(js|mjs|cjs) file.".to_string()));
    assert_eq!(findings("", "", ""), Err("it gave no report".to_string()));
    assert_eq!(findings("", "[]", ""), Ok(Vec::new()));
}
