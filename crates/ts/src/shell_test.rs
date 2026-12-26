use super::*;

#[test]
fn an_error_of_each_shell_is_a_problem() {
    let read = |line: &str| parse_error_line(line).map(|problem| (problem.path.display().to_string(), problem.line, problem.message));
    let found = |path: &str, line: usize, message: &str| Some((path.to_string(), line, message.to_string()));
    if cfg!(unix) {
        assert_eq!(read("/p/a.sh: line 3: foo: command not found"), found("/p/a.sh", 3, "foo: command not found"));
        assert_eq!(read("/p/a.sh: linha 3: foo: comando não encontrado"), found("/p/a.sh", 3, "foo: comando não encontrado"));
        assert_eq!(read("/p/a.sh: 5: Syntax error: \"fi\" unexpected"), found("/p/a.sh", 5, "Syntax error: \"fi\" unexpected"));
        assert_eq!(read("/p/a.zsh:3: command not found: foo"), found("/p/a.zsh", 3, "command not found: foo"));
        assert_eq!(read("/p/a.ksh[3]: foo: not found"), found("/p/a.ksh", 3, "foo: not found"));
    }
    for line in ["/p/a.sh: line 5: `fi'", "ls: cannot access 'a': No such file", "/p/a.txt: a file", "12:30: done", "", ":", "é: 3: a"] {
        assert_eq!(read(line), None, "{line}");
    }
}

#[test]
fn only_a_script_with_its_shell_has_a_marker() {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).unwrap();
    let tree = parser.parse("", None).unwrap();
    let targets = |source: &str| ShellExtension.run_targets(SHELL, &tree, source, Path::new("/p/deploy")).len();
    assert_eq!(targets("#!/usr/bin/env bash\nls\n"), 1);
    assert_eq!(targets("ls\n"), 0);
    assert_eq!(targets("#!/usr/bin/env python3\n"), 0);
}

#[test]
fn any_script_is_run_in_any_project() {
    let dir = tempfile::tempdir().unwrap();
    let is_run = |name: &str, text: &str| {
        let file = dir.path().join(name);
        std::fs::write(&file, text).unwrap();
        ShellExtension.run_tool(dir.path(), file.to_str().unwrap()).is_some()
    };
    assert!(is_run("a.sh", "ls") && is_run("deploy", "#!/bin/sh\n"));
    assert!(!is_run("notes", "text") && !is_run("tool", "#!/usr/bin/env node\n") && !is_run(".env", "A=1") && !is_run("a.env", "A=1"));
}

#[cfg(unix)]
#[test]
fn a_script_runs_with_its_shell_and_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a");
    std::fs::write(&file, "#!/bin/sh -e\necho \"$1 $NAME\"\nfalse\necho no\n").unwrap();
    let run = RunSpec {
        entry_point: file.display().to_string(),
        program_args: "'a b'".to_string(),
        env: vec![("NAME".to_string(), "c".to_string())],
        ..RunSpec::default()
    };
    let output = command(dir.path(), &run).to_command().output().unwrap();
    assert_eq!((String::from_utf8_lossy(&output.stdout).as_ref(), output.status.code()), ("a b c\n", Some(1)));

    assert_eq!(shell_of(Path::new("/none/a.zsh")).0, Path::new("zsh"));
    assert_eq!(shell_of(Path::new("/none/a.sh")).0, Path::new("bash"));
}
