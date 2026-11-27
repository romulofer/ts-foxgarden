use super::*;

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn names(root: &Path) -> Vec<String> {
    members(root).iter().map(|dir| dir.strip_prefix(root).unwrap().display().to_string()).collect()
}

fn workspace(package_json: &str, packages: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", package_json);
    for package in packages {
        write(dir.path(), &format!("{package}/package.json"), "{}");
    }
    dir
}

#[test]
fn a_glob_names_every_package_one_level_down() {
    let dir = workspace(r#"{"workspaces":["packages/*"]}"#, &["packages/a", "packages/b", "packages/b/deep"]);
    std::fs::create_dir_all(dir.path().join("packages/no-package")).unwrap();
    assert_eq!(names(dir.path()), ["packages/a", "packages/b"]);
}

#[test]
fn a_literal_path_and_yarns_object_form_are_read() {
    let dir = workspace(r#"{"workspaces":{"packages":["tools/cli","./site"],"nohoist":["**"]}}"#, &["tools/cli", "site", "tools/other"]);
    assert_eq!(names(dir.path()), ["site", "tools/cli"]);
}

#[test]
fn a_double_star_matches_any_depth_but_not_dependencies_or_hidden_directories() {
    let dir = workspace(r#"{"workspaces":["libs/**"]}"#, &["libs/a", "libs/group/b", "libs/node_modules/dep", "libs/.cache/c"]);
    assert_eq!(names(dir.path()), ["libs/a", "libs/group/b"]);
}

#[test]
fn a_negated_pattern_takes_its_matches_out() {
    let dir = workspace(r#"{"workspaces":["packages/*","!packages/legacy"]}"#, &["packages/a", "packages/legacy"]);
    assert_eq!(names(dir.path()), ["packages/a"]);
}

#[test]
fn a_wildcard_inside_a_name_matches_its_prefix_and_suffix() {
    let dir = workspace(r#"{"workspaces":["plugin-*-js"]}"#, &["plugin-a-js", "plugin-js", "plugin-b-ts", "plugin-x-y-js"]);
    assert_eq!(names(dir.path()), ["plugin-a-js", "plugin-x-y-js"]);
}

#[test]
fn pnpm_workspace_yaml_lists_packages_in_block_or_flow_form() {
    assert_eq!(pnpm_packages("# repo\npackages:\n  - 'apps/*'\n  # libs\n  - \"libs/**\"\n  - '!**/test/**'\ncatalog:\n  react: ^19\n"), ["apps/*", "libs/**", "!**/test/**"]);
    assert_eq!(pnpm_packages("packages: [apps/*, 'libs/*']\n"), ["apps/*", "libs/*"]);
    assert!(pnpm_packages("catalog:\n  - x\n").is_empty());
}

#[test]
fn pnpm_workspace_yaml_names_members() {
    let dir = workspace("{}", &["apps/web"]);
    write(dir.path(), "pnpm-workspace.yaml", "packages:\n  - apps/*\n");
    assert_eq!(names(dir.path()), ["apps/web"]);
}

#[test]
fn no_workspace_no_members() {
    let dir = workspace(r#"{"name":"single"}"#, &["packages/a"]);
    assert!(members(dir.path()).is_empty());
}

#[test]
fn the_root_itself_is_not_a_member() {
    let dir = workspace(r#"{"workspaces":["."]}"#, &[]);
    assert!(members(dir.path()).is_empty());
}
