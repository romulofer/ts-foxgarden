use super::*;
use std::path::PathBuf;

/// An environment with `node` on the path, wherever the test runs.
fn with_node_on_path(dir: &Path) -> NodeEnv {
    let bin = dir.join("bin-with-node");
    write(&bin.join("node"), "");
    NodeEnv { path: Some(bin.into_os_string()), ..NodeEnv::default() }
}

fn write(file: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    file.components().collect()
}

fn command(language_id: &str, root: &Path, file: &Path) -> Option<Result<CommandSpec, String>> {
    formatter_in(language_id, root, file, &with_node_on_path(root))
}

#[test]
fn a_project_that_uses_prettier_is_formatted_by_its_own() {
    for (config, text) in [
        ("package.json", r#"{ "devDependencies": { "prettier": "^3" } }"#),
        ("package.json", r#"{ "prettier": { "semi": false } }"#),
        (".prettierrc", ""),
        ("prettier.config.mjs", ""),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(&root.join(config), text);
        let program = write(&root.join("node_modules/.bin/prettier"), "");
        let file = root.join("src/app.ts");

        let command = command(TYPESCRIPT, root, &file).unwrap().unwrap();
        assert_eq!((&command.program, command.cwd.as_path()), (&program, root), "{config}");
        assert_eq!(command.args, ["--stdin-filepath", file.to_str().unwrap()]);
        assert!(command.env.is_empty());
    }
}

#[test]
fn a_project_that_does_not_ask_for_prettier_is_left_to_the_language_server() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("package.json"), r#"{ "devDependencies": { "typescript": "^5" } }"#);
    // Brought along by another package.
    write(&root.join("node_modules/.bin/prettier"), "");
    assert_eq!(command(TYPESCRIPT, root, &root.join("a.ts")), None);
}

#[test]
fn a_prettier_that_is_not_installed_is_told_rather_than_replaced() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join(".prettierrc.json"), "{}");
    let answer = command(CSS, dir.path(), &dir.path().join("a.css")).unwrap();
    assert!(answer.unwrap_err().contains("not installed"));
}

#[test]
fn a_workspace_member_is_formatted_by_the_prettier_nearest_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join(".prettierrc"), "");
    write(&root.join("node_modules/.bin/prettier"), "");
    let member = root.join("packages/web");
    let file = member.join("src/a.ts");
    assert_eq!(command(TYPESCRIPT, root, &file).unwrap().unwrap().cwd, root);

    write(&member.join("node_modules/.bin/prettier"), "");
    assert_eq!(command(TYPESCRIPT, root, &file).unwrap().unwrap().cwd, member);
}

#[test]
fn it_formats_what_it_knows_and_svelte_with_its_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join(".prettierrc"), "");
    write(&root.join("node_modules/.bin/prettier"), "");
    assert!(command("yaml", root, &root.join("a.yaml")).is_some());
    assert_eq!(command("java", root, &root.join("A.java")), None);

    let component = root.join("App.svelte");
    assert_eq!(command("svelte", root, &component), None);
    std::fs::create_dir_all(root.join("node_modules/prettier-plugin-svelte")).unwrap();
    assert!(command("svelte", root, &component).is_some());
}

#[test]
fn an_editor_started_from_the_desktop_gives_prettier_the_node_of_a_version_manager() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join(".prettierrc"), "");
    write(&root.join("node_modules/.bin/prettier"), "");
    let node = write(&root.join("nvm/versions/node/v24.0.0/bin/node"), "");
    let env = NodeEnv { path: Some("/nowhere".into()), nvm_dir: Some(root.join("nvm")), ..NodeEnv::default() };

    let command = formatter_in(JAVASCRIPT, root, &root.join("a.js"), &env).unwrap().unwrap();
    let path = std::env::join_paths([node.parent().unwrap(), Path::new("/nowhere")]).unwrap();
    assert_eq!(command.env, [("PATH".to_string(), path.to_string_lossy().into_owned())]);
}
