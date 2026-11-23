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
    assert_eq!(line(&spec)[1..], ["--test", "--test-name-pattern=adds", "/p/calc.test.js"]);
    assert_eq!(spec.cwd, dir.path());
}

#[test]
fn a_file_alone_runs_all_of_its_tests() {
    let dir = project_with("{}", &[]);
    assert_eq!(line(&test_command(dir.path(), "/p/calc.test.js"))[1..], ["--test", "/p/calc.test.js"]);
}

#[test]
fn vitest_runs_once_and_matches_the_groups_and_the_test_by_name() {
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::Calc::adds (int)"));
    assert_eq!(line[1..], ["--no-install", "vitest", "run", "/p/calc.test.ts", "-t", "Calc adds \\(int\\)"]);
}

#[test]
fn jest_takes_the_file_then_the_name_pattern() {
    let dir = project_with(r#"{"dependencies":{"jest":"^29"}}"#, &[]);
    let line = line(&test_command(dir.path(), "/p/calc.test.js::Calc::adds"));
    assert_eq!(line[1..], ["--no-install", "jest", "/p/calc.test.js", "-t", "Calc adds"]);
}

#[test]
fn a_projects_own_binary_is_used_when_it_is_installed() {
    let bin = if cfg!(windows) { "vitest.cmd" } else { "vitest" };
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &[&format!("node_modules/.bin/{bin}")]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::adds"));
    assert_eq!(PathBuf::from(&line[0]), dir.path().join("node_modules/.bin").join(bin));
    assert_eq!(line[1..], ["run", "/p/calc.test.ts", "-t", "adds"]);
}

#[test]
fn a_bun_project_without_another_runner_tests_with_bun() {
    let dir = project_with("{}", &["bun.lock"]);
    let line = line(&test_command(dir.path(), "/p/calc.test.ts::Calc::adds"));
    assert_eq!(line[1..], ["test", "/p/calc.test.ts", "-t", "Calc adds"]);
}

#[test]
fn vitest_wins_over_a_bun_lockfile() {
    let dir = project_with(r#"{"devDependencies":{"vitest":"^2"}}"#, &["bun.lock"]);
    assert!(line(&test_command(dir.path(), "/p/a.test.ts::a")).iter().any(|a| a == "vitest"));
}

#[test]
fn a_name_is_matched_literally() {
    assert_eq!(escape_regex("a.b (c) [d] $e ^f* g+ h? |i| {j} \\k /l"), "a\\.b \\(c\\) \\[d\\] \\$e \\^f\\* g\\+ h\\? \\|i\\| \\{j\\} \\\\k \\/l");
}
