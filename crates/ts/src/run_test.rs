use std::path::PathBuf;

use super::*;

#[test]
fn the_file_runs_with_flags_before_it_and_arguments_after() {
    let run = RunSpec {
        entry_point: "/p/app.js".to_string(),
        vm_args: "--inspect --no-warnings".to_string(),
        program_args: "--port 80".to_string(),
        env: vec![("MODE".to_string(), "test".to_string())],
        working_dir: None,
        file: None,
    };
    let command = command(Path::new("/p"), &run);
    assert_eq!(command.args, ["--inspect", "--no-warnings", "/p/app.js", "--port", "80"]);
    assert_eq!(command.cwd, PathBuf::from("/p"));
    assert!(command.env.contains(&("MODE".to_string(), "test".to_string())));
}

#[test]
fn a_working_directory_of_the_run_is_honoured() {
    let run = RunSpec { entry_point: "app.js".to_string(), working_dir: Some(PathBuf::from("/elsewhere")), ..RunSpec::default() };
    assert_eq!(command(Path::new("/p"), &run).cwd, PathBuf::from("/elsewhere"));
}

#[test]
fn a_bun_project_runs_its_files_with_bun() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bun.lock"), "").unwrap();
    let run = RunSpec { entry_point: "/p/app.ts".to_string(), ..RunSpec::default() };
    let program = command(dir.path(), &run).to_command().get_program().to_string_lossy().into_owned();
    assert_eq!(program, if cfg!(windows) { "bun.exe" } else { "bun" });
}

#[test]
fn a_yarn_or_plain_project_runs_its_files_with_node() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("yarn.lock"), "").unwrap();
    let run = RunSpec { entry_point: "/p/app.js".to_string(), ..RunSpec::default() };
    let program = command(dir.path(), &run).to_command().get_program().to_string_lossy().into_owned();
    assert_eq!(program, if cfg!(windows) { "node.exe" } else { "node" });
}

fn project_with(package_json: &str, files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), package_json).unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    dir
}

fn line(spec: &CommandSpec) -> Vec<String> {
    let command = spec.to_command();
    std::iter::once(command.get_program()).chain(command.get_args()).map(|a| a.to_string_lossy().into_owned()).collect()
}

#[test]
fn a_project_with_no_runner_uses_nodes_and_matches_the_tests_own_name() {
    let dir = project_with("{}", &[]);
    let spec = test_command(dir.path(), "/p/calc.test.js::Calc::adds");
    let line = line(&spec);
    assert_eq!(line[1..4], ["--test", "--test-name-pattern=adds", "--test-reporter=spec"]);
    assert_eq!(line.last().unwrap(), "/p/calc.test.js");
    assert_eq!(spec.cwd, dir.path());
}

#[test]
fn a_file_alone_runs_all_of_its_tests() {
    let dir = project_with("{}", &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.js"));
    assert_eq!(line[1], "--test");
    assert_eq!(line.last().unwrap(), "/p/calc.test.js");
    assert!(!line.iter().any(|a| a.starts_with("--test-name-pattern")));
}

#[test]
fn vitest_runs_once_and_matches_the_groups_and_the_test_by_name() {
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::Calc::adds (int)"));
    assert_eq!(line[1..7], ["--no-install", "vitest", "run", "/p/calc.test.ts", "-t", "Calc adds \\(int\\)"]);
}

#[test]
fn jest_takes_the_file_then_the_name_pattern() {
    let dir = project_with(r#"{"dependencies":{"jest":"^29"}}"#, &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.js::Calc::adds"));
    assert_eq!(line[1..6], ["--no-install", "jest", "/p/calc.test.js", "-t", "Calc adds"]);
}

#[test]
fn a_projects_own_binary_is_used_when_it_is_installed() {
    let bin = if cfg!(windows) { "vitest.cmd" } else { "vitest" };
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[&format!("node_modules/.bin/{bin}")]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::adds"));
    assert_eq!(PathBuf::from(&line[0]), dir.path().join("node_modules/.bin").join(bin));
    assert_eq!(line[1..5], ["run", "/p/calc.test.ts", "-t", "adds"]);
}

#[test]
fn a_bun_project_without_another_runner_tests_with_bun() {
    let dir = project_with("{}", &["bun.lock"]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::Calc::adds"));
    assert_eq!(line[1..5], ["test", "/p/calc.test.ts", "-t", "Calc adds"]);
}

#[test]
fn vitest_wins_over_a_bun_lockfile() {
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &["bun.lock"]);
    assert!(line(&test_command(dir.path(), "/p/a.test.ts::a")).iter().any(|a| a == "vitest"));
}

#[test]
fn a_tables_placeholders_match_any_rows_name() {
    assert_eq!(name_pattern("adds %i to %s (%#)"), "adds .* to .* \\(.*\\)");
    assert_eq!(name_pattern("$a plus $row.b is $expected."), ".* plus .* is .*\\.");
    assert_eq!(name_pattern("100%% of $5 at $"), "100%%? of \\$5 at \\$");
}

#[test]
fn a_table_run_matches_every_row_with_vitest() {
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::Calc::adds %i"));
    assert_eq!(line[5..7], ["-t", "Calc adds .*"]);
}

fn playwright_project(spec: &str) -> tempfile::TempDir {
    let dir = project_with(r#"{"devDependencies":{"@playwright/test":"^1","vitest":"^2"}}"#, &[]);
    std::fs::create_dir_all(dir.path().join("e2e")).unwrap();
    std::fs::write(dir.path().join("e2e/login.spec.ts"), spec).unwrap();
    std::fs::write(dir.path().join("e2e/unit.test.ts"), "import { test } from 'vitest';\n").unwrap();
    dir
}

#[test]
fn a_file_that_imports_playwright_runs_with_playwright_and_its_junit_report() {
    let dir = playwright_project("import { test, expect } from '@playwright/test';\n");
    let file = dir.path().join("e2e").join("login.spec.ts");
    let spec = test_command(dir.path(), &format!("{}::login::works", file.display()));
    let line = line(&spec);
    let relative = if cfg!(windows) { "e2e\\\\login\\.spec\\.ts" } else { "e2e\\/login\\.spec\\.ts" };
    assert_eq!(line[1..7], ["--no-install", "playwright", "test", relative, "-g", "login works"]);
    assert_eq!(line[7], "--reporter=list,junit");
    let report = crate::report::report_path(dir.path(), Runner::Playwright);
    assert!(spec.env.contains(&("PLAYWRIGHT_JUNIT_OUTPUT_FILE".to_string(), report.display().to_string())));
    assert_eq!(report.extension().unwrap(), "xml");
}

#[test]
fn playwright_runs_in_the_projects_chosen_in_the_settings() {
    let dir = playwright_project("import { test, expect } from '@playwright/test';\n");
    std::fs::create_dir_all(dir.path().join(".foxgarden")).unwrap();
    std::fs::write(dir.path().join(".foxgarden/project.json"), r#"{"settings":{"ts.playwright-projects":"chromium, Mobile Safari,"}}"#).unwrap();
    let file = dir.path().join("e2e/login.spec.ts");
    let line = line(&test_command(dir.path(), &file.display().to_string()));
    let projects: Vec<_> = line.iter().filter(|argument| argument.starts_with("--project")).collect();
    assert_eq!(projects, ["--project=chromium", "--project=Mobile Safari"]);
}

#[test]
fn a_unit_test_beside_playwright_ones_keeps_the_projects_runner() {
    let dir = playwright_project("import { test } from '@playwright/test';\n");
    let file = dir.path().join("e2e/unit.test.ts");
    assert!(line(&test_command(dir.path(), &file.display().to_string())).iter().any(|a| a == "vitest"));
}

#[test]
fn an_import_of_playwright_without_the_dependency_is_not_a_playwright_run() {
    let dir = project_with("{}", &[]);
    std::fs::write(dir.path().join("a.spec.ts"), "import { test } from '@playwright/test';\n").unwrap();
    let file = dir.path().join("a.spec.ts");
    assert_eq!(line(&test_command(dir.path(), &file.display().to_string()))[1], "--test");
}

#[test]
fn a_name_is_matched_literally() {
    assert_eq!(escape_regex("a.b (c) [d] $e ^f* g+ h? |i| {j} \\k /l"), "a\\.b \\(c\\) \\[d\\] \\$e \\^f\\* g\\+ h\\? \\|i\\| \\{j\\} \\\\k \\/l");
}

/// The path a run is asked to write its report to, from its own arguments.
fn report_of(line: &[String], flag: &str) -> PathBuf {
    PathBuf::from(line.iter().find_map(|a| a.strip_prefix(flag)).expect("the run names a report"))
}

#[test]
fn each_runner_is_asked_for_a_report_at_the_projects_path_beside_its_console_output() {
    let node = project_with("{}", &[]);
    let line_node = line(&test_command(node.path(), "/p/a.test.js"));
    assert_eq!(line_node[2..5], ["--test-reporter=spec", "--test-reporter-destination=stdout", "--test-reporter=junit"]);
    let destination = report_of(&line_node[5..], "--test-reporter-destination=");
    assert_eq!(destination, crate::report::report_path(node.path(), Runner::Node));
    assert_eq!(destination.extension().unwrap(), "xml");

    let vitest = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[]);
    let line_vitest = line(&test_command(vitest.path(), "/p/a.test.ts"));
    assert!(line_vitest.iter().any(|a| a == "--reporter=default") && line_vitest.iter().any(|a| a == "--reporter=junit"));
    assert_eq!(report_of(&line_vitest, "--outputFile.junit="), crate::report::report_path(vitest.path(), Runner::Vitest));

    let bun = project_with("{}", &["bun.lock"]);
    let line_bun = line(&test_command(bun.path(), "/p/a.test.ts"));
    assert!(line_bun.iter().any(|a| a == "--reporter=junit"));
    assert_eq!(report_of(&line_bun, "--reporter-outfile="), crate::report::report_path(bun.path(), Runner::Bun));

    let jest = project_with(r#"{"devDependencies":{"jest":"^29"}}"#, &[]);
    let line_jest = line(&test_command(jest.path(), "/p/a.test.js"));
    assert!(line_jest.iter().any(|a| a == "--json"));
    assert_eq!(report_of(&line_jest, "--outputFile="), crate::report::report_path(jest.path(), Runner::Jest));
}

#[test]
fn a_report_an_earlier_run_left_is_removed_before_the_next_whichever_runner_wrote_it() {
    let dir = project_with("{}", &[]);
    let xml = crate::report::report_path(dir.path(), Runner::Node);
    let json = crate::report::report_path(dir.path(), Runner::Jest);
    std::fs::write(&xml, "stale").unwrap();
    std::fs::write(&json, "stale").unwrap();
    test_command(dir.path(), "/p/a.test.js");
    assert!(!xml.exists() && !json.exists());
}

/// A workspace whose root declares Vitest and whose `packages/api` member
/// declares Jest; `packages/web` declares nothing.
fn workspace() -> tempfile::TempDir {
    let dir = project_with(r#"{"workspaces":["packages/*"],"devDependencies":{"vitest":"^2"}}"#, &[]);
    for (member, package) in [("api", r#"{"name":"api","devDependencies":{"jest":"^29"}}"#), ("web", r#"{"name":"web"}"#)] {
        let root = dir.path().join("packages").join(member);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("package.json"), package).unwrap();
    }
    dir
}

#[test]
fn a_members_test_runs_in_the_member_with_the_runner_it_declares() {
    let dir = workspace();
    let file = dir.path().join("packages/api/src/calc.test.js");
    let spec = test_command(dir.path(), &format!("{}::adds", file.display()));
    assert_eq!(spec.cwd, dir.path().join("packages/api"));
    assert_eq!(line(&spec)[1..3], ["--no-install", "jest"]);
}

#[test]
fn a_member_that_declares_no_runner_uses_the_roots() {
    let dir = workspace();
    let file = dir.path().join("packages/web/src/view.test.ts");
    let spec = test_command(dir.path(), &file.display().to_string());
    assert_eq!(spec.cwd, dir.path().join("packages/web"));
    assert_eq!(line(&spec)[1..4], ["--no-install", "vitest", "run"]);
}

#[test]
fn a_members_runner_comes_from_its_own_binaries_else_the_hoisted_ones() {
    let dir = workspace();
    let bin = if cfg!(windows) { "vitest.cmd" } else { "vitest" };
    let file = dir.path().join("packages/web/src/view.test.ts").display().to_string();
    std::fs::create_dir_all(dir.path().join("node_modules/.bin")).unwrap();
    std::fs::write(dir.path().join("node_modules/.bin").join(bin), "").unwrap();
    assert_eq!(PathBuf::from(&line(&test_command(dir.path(), &file))[0]), dir.path().join("node_modules/.bin").join(bin));

    let own = dir.path().join("packages/web/node_modules/.bin");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join(bin), "").unwrap();
    assert_eq!(PathBuf::from(&line(&test_command(dir.path(), &file))[0]), own.join(bin));
}

#[test]
fn a_file_outside_any_package_runs_from_the_root() {
    let dir = workspace();
    let file = dir.path().join("scripts/tool.test.js");
    assert_eq!(package_dir(dir.path(), &file), dir.path());
    assert_eq!(package_dir(dir.path(), Path::new("/elsewhere/a.test.js")), dir.path(), "never above the project");
}

#[test]
fn a_members_playwright_file_is_named_relative_to_the_member() {
    let dir = workspace();
    let root: PathBuf = dir.path().join("packages/web").components().collect();
    std::fs::write(root.join("package.json"), r#"{"devDependencies":{"@playwright/test":"^1"}}"#).unwrap();
    std::fs::write(root.join("src/login.spec.ts"), "import { test } from '@playwright/test';\n").unwrap();
    let spec = test_command(dir.path(), &root.join("src").join("login.spec.ts").display().to_string());
    let relative = if cfg!(windows) { "src\\\\login\\.spec\\.ts" } else { "src\\/login\\.spec\\.ts" };
    assert_eq!(line(&spec)[1..5], ["--no-install", "playwright", "test", relative]);
    assert_eq!(spec.cwd, root);
}

#[test]
fn a_members_script_runs_in_the_member_unless_the_run_names_a_directory() {
    let dir = workspace();
    let run = RunSpec { entry_point: dir.path().join("packages/api/src/server.js").display().to_string(), ..RunSpec::default() };
    assert_eq!(command(dir.path(), &run).cwd, dir.path().join("packages/api"));
    let elsewhere = RunSpec { working_dir: Some(PathBuf::from("/elsewhere")), ..run };
    assert_eq!(command(dir.path(), &elsewhere).cwd, PathBuf::from("/elsewhere"));
}

#[test]
fn a_file_node_runs_as_it_is_runs_in_any_folder() {
    let dir = tempfile::tempdir().unwrap();
    for entry in ["/p/app.js", "/p/app.mts", "/p/a.test.ts::group::reads a.json"] {
        assert!(is_script(dir.path(), entry), "{entry}");
    }
    for entry in ["/p/types.d.ts", "/p/page.html", "/p/App.tsx", "com.example.App", ""] {
        assert!(!is_script(dir.path(), entry), "{entry}");
    }
    std::fs::write(dir.path().join("bun.lock"), "").unwrap();
    assert!(is_script(dir.path(), "/p/App.tsx"), "Bun runs JSX");
}

#[test]
fn options_for_the_runtime_reach_it_through_any_runner() {
    let options = ["--conditions=dev".to_string(), "--require=./my setup.js".to_string()];
    let node = with_runtime_options(CommandSpec::new("node", "/p").arg("--test"), &options);
    assert_eq!(node.args, ["--conditions=dev", "--require=./my setup.js", "--test"]);
    assert!(node.env.is_empty());

    let vitest = CommandSpec::new("/p/node_modules/.bin/vitest", "/p").arg("run").env("NODE_OPTIONS", "--no-warnings");
    let vitest = with_runtime_options(vitest, &options);
    assert_eq!(vitest.args, ["run"]);
    let value = "--no-warnings --conditions=dev \"--require=./my setup.js\"";
    assert_eq!(vitest.env.last().unwrap(), &("NODE_OPTIONS".to_string(), value.to_string()));
}

/// What `node` makes of a quoted option.
#[test]
#[ignore = "runs a real node"]
fn a_real_node_reads_the_options_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("my \"setup\".js"), "globalThis.ready = 'yes';").unwrap();
    let options = [format!("--require={}", dir.path().join("my \"setup\".js").display())];
    let shell = CommandSpec::new("sh", dir.path()).args(["-c", "node -p globalThis.ready"]);
    let output = with_runtime_options(shell, &options).to_command().output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "yes", "{}", String::from_utf8_lossy(&output.stderr));
}

/// The program's name and what it is given, without the arguments of the report.
fn all_tests(package_json: &str, files: &[&str]) -> (String, Vec<String>) {
    let dir = project_with(package_json, files);
    let (spec, _) = all_tests_command(dir.path());
    let program = spec.program.file_stem().unwrap().to_string_lossy().into_owned();
    let is_reports = |arg: &String| ["--reporter", "--outputFile", "--test-reporter", "--json"].iter().any(|flag| arg.starts_with(flag));
    (program, spec.args.into_iter().filter(|arg| !is_reports(arg)).collect())
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

#[test]
fn all_tests_run_with_the_runner_the_test_script_calls_and_its_arguments() {
    let script = |script: &str| all_tests(&format!(r#"{{ "scripts": {{ "test": "{script}" }} }}"#), &[]);
    assert_eq!(script("vitest --config unit.ts"), ("npx".to_string(), words("--no-install vitest run --config unit.ts")));
    assert_eq!(script("vitest watch"), ("npx".to_string(), words("--no-install vitest run")));
    assert_eq!(script("jest --watch -i"), ("npx".to_string(), words("--no-install jest -i")));
    assert_eq!(script("node --import tsx --test 'test/*.ts'"), ("node".to_string(), words("--test --import tsx --test test/*.ts")));
    assert_eq!(script("bun test src"), ("bun".to_string(), words("test src")));
}

#[test]
fn a_test_script_that_does_more_is_run_as_it_is() {
    for script in ["tsc && vitest", "NODE_ENV=test jest", "mocha", "jest src/*.js"] {
        let package = format!(r#"{{ "scripts": {{ "test": "{script}" }}, "devDependencies": {{ "vitest": "1" }} }}"#);
        assert_eq!(all_tests(&package, &["pnpm-lock.yaml"]), ("pnpm".to_string(), words("run test")), "{script}");
    }
}

#[test]
fn without_a_test_script_all_tests_run_with_the_runner_the_project_declares() {
    let npm_inits = r#"{ "scripts": { "test": "echo \"Error: no test specified\" && exit 1" } }"#;
    assert_eq!(all_tests(npm_inits, &[]), ("node".to_string(), words("--test")));
    assert_eq!(all_tests("{}", &["bun.lock"]), ("bun".to_string(), words("test")));
    assert_eq!(all_tests(r#"{ "devDependencies": { "jest": "1" } }"#, &[]).1, words("--no-install jest"));
    assert_eq!(all_tests(r#"{ "devDependencies": { "@playwright/test": "1" } }"#, &[]).1, words("--no-install playwright test"));
}

#[test]
fn all_tests_being_debugged_have_no_time_limit() {
    let dir = project_with(r#"{ "scripts": { "test": "vitest" } }"#, &[]);
    assert!(unhurried_all_tests_command(dir.path()).args.iter().any(|arg| arg == "--testTimeout=0"));
}
