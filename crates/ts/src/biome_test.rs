use super::*;

fn write(file: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    file.to_path_buf()
}

/// A project of `files`, with Biome `version` installed at its root.
struct Project {
    dir: tempfile::TempDir,
    env: NodeEnv,
}

impl Project {
    fn new(version: &str, files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bin = root.join("bin-with-node");
        write(&bin.join("node"), "");
        write(&root.join("node_modules/.bin/biome"), "");
        write(&root.join("node_modules/@biomejs/biome/package.json"), &format!(r#"{{ "version": "{version}" }}"#));
        for (name, text) in files {
            write(&root.join(name), text);
        }
        Self { env: NodeEnv { path: Some(bin.into_os_string()), ..NodeEnv::default() }, dir }
    }

    fn formatter(&self, language_id: &str, file: &str) -> Option<Result<CommandSpec, String>> {
        formatter_in(language_id, self.dir.path(), &self.dir.path().join(file), &self.env)
    }

    fn linter(&self, language_id: &str, file: &str) -> Option<Linter> {
        linter_in(language_id, self.dir.path(), &self.dir.path().join(file), &self.env)
    }
}

const LATEST: &str = "2.6.12";

#[test]
fn a_project_set_up_for_biome_is_formatted_and_checked_by_its_own() {
    for config in CONFIG_FILES {
        let project = Project::new(LATEST, &[(config, "{ // ours\n}")]);
        let root = project.dir.path();
        let file = root.join("src/app.ts");

        let command = project.formatter(TYPESCRIPT, "src/app.ts").unwrap().unwrap();
        assert_eq!((command.program.as_path(), command.cwd.as_path()), (root.join("node_modules/.bin/biome").as_path(), root), "{config}");
        assert_eq!(command.args, ["format", "--colors=off", &format!("--stdin-file-path={}", file.display())]);

        let linter = project.linter(TYPESCRIPT, "src/app.ts").unwrap();
        assert!(linter.reads_saved_file);
        assert_eq!(linter.command.args.last().unwrap(), file.to_str().unwrap());
    }
}

#[test]
fn a_project_that_is_not_set_up_for_biome_is_left_to_others() {
    let project = Project::new(LATEST, &[("package.json", r#"{ "devDependencies": { "@biomejs/biome": "2" } }"#)]);
    assert!(project.formatter(TYPESCRIPT, "a.ts").is_none() && project.linter(TYPESCRIPT, "a.ts").is_none());
    let project = Project::new(LATEST, &[("biome.json", "{}")]);
    assert!(project.formatter("java", "A.java").is_none() && project.linter("java", "A.java").is_none());
}

#[test]
fn a_biome_that_is_not_installed_is_told_when_formatting() {
    let project = Project::new(LATEST, &[("biome.json", "{}")]);
    std::fs::remove_file(project.dir.path().join("node_modules/.bin/biome")).unwrap();
    assert!(project.formatter(CSS, "a.css").unwrap().unwrap_err().contains("neither in its node_modules"));
    assert_eq!(project.linter(CSS, "a.css"), None);
}

#[test]
fn what_the_project_turned_off_is_left_to_others() {
    let formats = |config: &str, language: &str| Project::new(LATEST, &[("biome.json", config)]).formatter(language, "a").is_some();
    let checks = |config: &str| Project::new(LATEST, &[("biome.json", config)]).linter(TYPESCRIPT, "a.ts").is_some();

    let only_checks = r#"{ "formatter": { "enabled": false } }"#;
    assert!(!formats(only_checks, TYPESCRIPT) && checks(only_checks));
    let only_formats = r#"{ "linter": { "enabled": false } }"#;
    assert!(formats(only_formats, TYPESCRIPT) && !checks(only_formats));
    let not_css = r#"{ "css": { "formatter": { "enabled": false } } }"#;
    assert!(formats(not_css, TYPESCRIPT) && !formats(not_css, CSS));

    assert!(!formats("{}", HTML) && !formats("{}", "svelte"));
    assert!(formats(r#"{ "html": { "formatter": { "enabled": true } } }"#, "svelte"));
}

#[test]
fn a_workspace_member_goes_by_its_own_configuration_first() {
    let off = r#"{ "formatter": { "enabled": false } }"#;
    let project = Project::new(LATEST, &[("biome.json", off), ("packages/web/biome.json", r#"{ "root": false, "extends": "//" }"#)]);
    assert!(project.formatter(TYPESCRIPT, "packages/web/src/a.ts").is_none(), "turned off above");
    assert_eq!(project.linter(TYPESCRIPT, "packages/web/src/a.ts").unwrap().command.cwd, project.dir.path().join("packages/web"));

    let project = Project::new(LATEST, &[("biome.json", off), ("packages/web/biome.json", r#"{ "formatter": { "enabled": true } }"#)]);
    assert!(project.formatter(TYPESCRIPT, "packages/web/src/a.ts").is_some());
}

#[test]
fn an_older_biome_is_not_asked_for_what_it_does_not_format() {
    let formats = |version: &str, language: &str| Project::new(version, &[("biome.json", "{}")]).formatter(language, "a").is_some();
    assert!(formats("2.6.0", SCSS) && formats("2.10.0", "yaml"));
    assert!(!formats("2.5.15", SCSS) && !formats("1.9.4", "yaml") && formats("1.9.4", CSS));
}

const SOURCE: &str = "const s = \"é😀\"; let total = 1;\r\nif (s == total) {}\n";

/// What Biome 2.6.12 answered for this text, shortened.
const REPORT: &str = r#"{ "source": { "name": "Biome" }, "diagnostics": [
    { "code": { "value": "lint/style/useConst" }, "message": "This let declares a variable that is only assigned once.", "severity": "WARNING",
      "location": { "path": "a.js", "range": { "start": { "line": 1, "column": 17 }, "end": { "line": 1, "column": 20 } } },
      "suggestions": [{ "range": { "start": { "line": 1, "column": 17 }, "end": { "line": 1, "column": 20 } }, "text": "const" }] },
    { "code": { "value": "lint/suspicious/noDoubleEquals" }, "message": "Using == may be unsafe.", "severity": "ERROR",
      "location": { "path": "a.js", "range": { "start": { "line": 2, "column": 7 }, "end": { "line": 2, "column": 9 } } },
      "suggestions": [{ "range": { "start": { "line": 2, "column": 9 }, "end": { "line": 2, "column": 9 } }, "text": "=" }] },
    { "code": { "value": "parse" }, "message": "Expected a type.", "severity": "ERROR",
      "location": { "path": "a.js", "range": { "start": { "line": 9, "column": 1 }, "end": { "line": 9, "column": 2 } } } }
] }"#;

fn read(version: &str, file: &str) -> Vec<LintFinding> {
    let project = Project::new(version, &[("biome.json", "{}")]);
    findings(&project.linter(JAVASCRIPT, file).unwrap(), SOURCE, REPORT, "").unwrap()
}

#[test]
fn a_report_is_read_with_its_fixes() {
    let found = read(LATEST, "a.js");
    let [total, equals, syntax] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(&SOURCE[total.range.clone()], "let");
    assert_eq!((total.severity, total.rule.as_deref()), (ProblemSeverity::Warning, Some("lint/style/useConst")));
    assert_eq!((&SOURCE[equals.range.clone()], equals.severity), ("==", ProblemSeverity::Error));
    assert_eq!((syntax.range.clone(), syntax.is_syntax, &syntax.rule), (SOURCE.len()..SOURCE.len(), true, &None));

    let edits: Vec<SaveEdit> = found.iter().flat_map(|finding| &finding.fixes).flat_map(|fix| fix.edits.clone()).collect();
    assert_eq!(fg_extension::apply_save_edits(SOURCE, &edits).unwrap(), SOURCE.replace("let", "const").replace("==", "==="));
    assert!(found.iter().flat_map(|finding| &finding.fixes).all(|fix| !fix.is_automatic));
}

/// Up to 2.4 the text of a fix is a sentence about it.
#[test]
fn fixes_that_are_no_code_are_left_out() {
    let fixes = |version: &str, file: &str| read(version, file).iter().map(|finding| finding.fixes.len()).sum::<usize>();
    assert_eq!(fixes("2.5.0", "a.js"), 2);
    assert_eq!(fixes("2.4.16", "a.js"), 0);
    assert_eq!(fixes("unknown", "a.js"), 0);
    assert_eq!(fixes(LATEST, "App.svelte"), 0, "of a problem outside of any script");
}

/// What Biome 2.6.12 answered for this text, shortened: the fixes are placed in
/// the script, by the lines of the file.
#[test]
fn a_fix_in_a_script_of_markup_is_found_from_where_the_script_begins() {
    let source = "<h1>\u{e9} title</h1>\n\n<script>\n  let count = 0;\n  if (count == 1) {\n    debugger;\n  }\n</script>\n\n<p>{count == 2}</p>\n";
    let range = |from: (u32, u32), to: (u32, u32)| {
        format!(r#"{{ "start": {{ "line": {}, "column": {} }}, "end": {{ "line": {}, "column": {} }} }}"#, from.0, from.1, to.0, to.1)
    };
    let problem = |at: String, fix: String, text: &str| {
        format!(r#"{{ "code": {{ "value": "lint" }}, "message": "m", "location": {{ "range": {at} }}, "suggestions": [{{ "range": {fix}, "text": "{text}" }}] }}"#)
    };
    let problems = [
        problem(range((4, 3), (4, 6)), range((1, 4), (1, 6)), "const"),
        problem(range((5, 13), (5, 15)), range((4, 5), (4, 5)), "="),
        problem(range((6, 5), (6, 14)), range((4, 10), (5, 7)), ""),
        problem(range((10, 11), (10, 13)), range((1, 8), (1, 8)), "="),
    ];
    let report = format!(r#"{{ "diagnostics": [{}] }}"#, problems.join(","));
    let project = Project::new(LATEST, &[("biome.json", "{}")]);
    let found = findings(&project.linter("svelte", "A.svelte").unwrap(), source, &report, "").unwrap();
    let mended = |index: usize| found[index].fixes.first().map(|fix| fg_extension::apply_save_edits(source, &fix.edits).unwrap());
    assert_eq!(mended(0).unwrap(), source.replace("let", "const"));
    assert_eq!(mended(1).unwrap(), source.replace("count == 1", "count === 1"));
    assert_eq!(mended(2).unwrap(), source.replace("\n    debugger;", ""));
    assert_eq!(mended(3), None, "it is in no script");
}

#[test]
fn a_biome_on_the_path_serves_a_project_that_has_none() {
    let project = Project::new(LATEST, &[("biome.json", "{}")]);
    std::fs::remove_file(project.dir.path().join("node_modules/.bin/biome")).unwrap();
    let on_path = write(&project.dir.path().join("bin-with-node").join(format!("biome{}", std::env::consts::EXE_SUFFIX)), "");
    assert_eq!(project.linter(CSS, "a.css").unwrap().command.program, on_path);
}

#[test]
fn a_biome_that_could_not_check_the_file_says_why() {
    let project = Project::new(LATEST, &[("biome.json", "{}")]);
    let linter = project.linter(JAVASCRIPT, "a.js").unwrap();
    let says = |stderr: &str| findings(&linter, "", "", stderr).unwrap_err();
    assert_eq!(says("/p/biome.json:1:3 deserialize ━━━━━\n\n  × Found an unknown key `nonsense`.\n"), "Found an unknown key `nonsense`.");
    assert!(says("Error: couldn't parse `rdjson`: value \"rdjson\" is not valid").contains("too old"));
    assert_eq!(says(""), "it gave no report");
}

/// `FOXGARDEN_NODE_MODULES`: a `node_modules` holding Biome 2.6 or newer.
#[cfg(unix)]
#[test]
#[ignore = "needs a real Biome"]
fn a_real_biome_formats_and_checks_a_file() {
    use std::io::Write;
    use std::process::Stdio;
    let modules = std::env::var("FOXGARDEN_NODE_MODULES").expect("FOXGARDEN_NODE_MODULES");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::os::unix::fs::symlink(modules, root.join("node_modules")).unwrap();
    write(&root.join("biome.jsonc"), "{ \"formatter\": { \"indentStyle\": \"space\" }, /* ours */ }");
    let file = write(&root.join("src/a.js"), "\u{feff}const s = \"é😀\"; let total = 1;\nif (s == total) { s }\n");
    let source = std::fs::read_to_string(&file).unwrap();
    let run = |command: CommandSpec| {
        let mut child = command.to_command().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(source.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        (String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
    };

    let (formatted, errors) = run(formatter(JAVASCRIPT, root, &file).unwrap().unwrap());
    assert!(formatted.contains("if (s == total) {\n  s;\n}\n"), "{formatted}{errors}");

    let linter = linter(JAVASCRIPT, root, &file).unwrap();
    let (report, errors) = run(linter.command.clone());
    let found = findings(&linter, &source, &report, &errors).unwrap();
    let equals = found.iter().find(|finding| finding.rule.as_deref() == Some("lint/suspicious/noDoubleEquals")).unwrap();
    assert_eq!(&source[equals.range.clone()], "==");
    assert_eq!(fg_extension::apply_save_edits(&source, &equals.fixes[0].edits).unwrap(), source.replace("==", "==="));

    let (mended, errors) = run(linter.fix_all.unwrap());
    assert_eq!(mended, source.replace("let", "const"), "{errors}");
}
