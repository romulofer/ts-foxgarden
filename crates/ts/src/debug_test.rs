use super::*;
use fg_extension::RunSpec;

fn variable<'a>(spec: &'a CommandSpec, name: &str) -> &'a str {
    spec.env.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value.as_str()).unwrap_or_default()
}

#[test]
fn each_node_a_run_starts_is_told_to_wait_for_the_debugger() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), r#"{ "scripts": { "dev": "node a.js" } }"#).unwrap();
    let run = RunSpec { entry_point: "a.js".to_string(), ..Default::default() };
    let arguments = ["run".to_string(), "dev".to_string()];
    for (target, program) in [(DebugTarget::Program(&run), "node"), (DebugTarget::Task(&arguments), "npm"), (DebugTarget::Tests("a.test.js"), "node")] {
        let spec = command(dir.path(), target, 4711).unwrap().unwrap();
        assert_eq!(spec.program.file_stem().unwrap(), program);
        assert_eq!(variable(&spec, PORT_VARIABLE), "4711");
        let options = variable(&spec, "NODE_OPTIONS");
        assert!(options.contains("--require ") && options.contains("--inspect-publish-uid=http"), "{options}");
    }
    assert_eq!(command(dir.path(), DebugTarget::AllTests, 4711), None);
}

#[test]
fn bun_is_refused_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), "{}").unwrap();
    std::fs::write(dir.path().join("bun.lock"), "").unwrap();
    let refused = command(dir.path(), DebugTarget::Task(&["run".to_string()]), 1).unwrap();
    assert!(refused.unwrap_err().starts_with("Bun has"));
}

#[test]
fn a_debugged_test_has_all_the_time_it_takes() {
    let dir = tempfile::tempdir().unwrap();
    for (package, limit) in [("vitest", "--testTimeout=0"), ("jest", "--testTimeout=2147483647")] {
        std::fs::write(dir.path().join("package.json"), format!(r#"{{ "devDependencies": {{ "{package}": "1" }} }}"#)).unwrap();
        let spec = command(dir.path(), DebugTarget::Tests("a.test.ts"), 1).unwrap().unwrap();
        assert_eq!(spec.args.last().map(String::as_str), Some(limit));
    }
}

#[test]
fn the_adapter_says_where_it_listens() {
    assert_eq!(address("Debug server listening at 127.0.0.1:43211\n").map(|address| address.port), Some(43211));
    assert_eq!(address("Debug server listening at ::1:80").map(|address| address.port), Some(80));
    assert_eq!(address("listening"), None);
    let spec = adapter_command(Path::new("/p"), Path::new("/cache/dapDebugServer.js"));
    assert_eq!(spec.args, ["/cache/dapDebugServer.js", "0", "127.0.0.1"]);
}

/// A program runs as it would by itself where no editor listens (any more), and a
/// package manager never waits for one.
#[test]
fn the_preload_lets_a_program_run_without_an_editor() {
    if std::process::Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let someone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    for (name, port) in [("app.js", nobody), ("npm-cli.js", someone.local_addr().unwrap().port())] {
        std::fs::write(dir.path().join(name), "console.log('ran')").unwrap();
        let output = std::process::Command::new("node")
            .arg("--require")
            .arg(preload().unwrap())
            .arg(dir.path().join(name))
            .env(PORT_VARIABLE, port.to_string())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "ran\n", "{name}: {}", String::from_utf8_lossy(&output.stderr));
    }
}
