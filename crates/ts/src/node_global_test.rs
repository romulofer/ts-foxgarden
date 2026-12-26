use super::*;

fn touch(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
    // With one separator throughout, as the paths looked up have.
    path.components().collect()
}

fn env_with_home(home: &Path) -> NodeEnv {
    NodeEnv { home: Some(home.to_path_buf()), ..NodeEnv::default() }
}

#[test]
fn a_program_in_nvm_runs_through_the_newest_versions_own_node() {
    let home = tempfile::tempdir().unwrap();
    let nvm = home.path().join(".nvm/versions/node");
    touch(&nvm.join("v9.11.2/bin/node"));
    touch(&nvm.join("v9.11.2/bin/typescript-language-server"));
    let node = touch(&nvm.join("v22.14.0/bin/node"));
    let server = touch(&nvm.join("v22.14.0/bin/typescript-language-server"));
    touch(&nvm.join("v24.1.0/bin/node"));

    let found = find("typescript-language-server", &env_with_home(home.path())).unwrap();

    assert_eq!(found, GlobalProgram { binary: node, leading_args: vec![server.display().to_string()] });
}

#[test]
fn nvm_dir_overrides_the_default_folder() {
    let home = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let node = touch(&elsewhere.path().join("versions/node/v20.0.0/bin/node"));
    touch(&elsewhere.path().join("versions/node/v20.0.0/bin/svelteserver"));

    let env = NodeEnv { nvm_dir: Some(elsewhere.path().to_path_buf()), ..env_with_home(home.path()) };

    assert_eq!(find("svelteserver", &env).unwrap().binary, node);
}

#[test]
fn a_program_on_the_path_is_left_to_the_path() {
    let home = tempfile::tempdir().unwrap();
    touch(&home.path().join(".nvm/versions/node/v22.0.0/bin/node"));
    touch(&home.path().join(".nvm/versions/node/v22.0.0/bin/tsserver-thing"));
    let on_path = tempfile::tempdir().unwrap();
    touch(&on_path.path().join("tsserver-thing"));

    let env = NodeEnv { path: Some(on_path.path().as_os_str().to_owned()), ..env_with_home(home.path()) };

    assert_eq!(find("tsserver-thing", &env), None);
}

#[test]
fn a_volta_shim_with_no_node_beside_it_runs_directly() {
    let home = tempfile::tempdir().unwrap();
    let shim = touch(&home.path().join(".volta/bin/vscode-css-language-server"));

    let found = find("vscode-css-language-server", &env_with_home(home.path())).unwrap();

    assert_eq!(found, GlobalProgram { binary: shim, leading_args: Vec::new() });
}

#[test]
fn the_npmrc_prefix_is_searched_with_its_tilde_expanded() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".npmrc"), "registry=https://registry.npmjs.org/\nprefix = ~/tools/npm\n").unwrap();
    let server = touch(&home.path().join("tools/npm/bin/vscode-html-language-server"));

    assert_eq!(find("vscode-html-language-server", &env_with_home(home.path())).unwrap().binary, server);
}

#[test]
fn a_windows_shim_is_run_directly_even_beside_node() {
    let data = tempfile::tempdir().unwrap();
    touch(&data.path().join("npm/node.exe"));
    let shim = touch(&data.path().join("npm/svelteserver.cmd"));

    let env = NodeEnv { app_data: Some(data.path().to_path_buf()), ..NodeEnv::default() };

    assert_eq!(find("svelteserver", &env), Some(GlobalProgram { binary: shim, leading_args: Vec::new() }));
}

#[test]
fn nothing_installed_finds_nothing() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(find("typescript-language-server", &env_with_home(home.path())), None);
}
