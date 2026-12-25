use super::*;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn names(targets: &ModulePathTargets) -> Vec<&str> {
    targets.names.iter().map(|name| name.text.as_str()).collect()
}

fn targets(root: &Path, file: &str, typed: &str) -> ModulePathTargets {
    let mut targets = ModulePathTargets::default();
    add_targets(&root.join(file), typed, &mut targets);
    targets
}

#[test]
fn the_packages_declared_from_the_file_up_to_the_repository_are_offered() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("package.json", r#"{"dependencies": {"outside": "1"}}"#),
            ("repo/.git/HEAD", ""),
            ("repo/package.json", r#"{"devDependencies": {"vitest": "^4.0.0"}}"#),
            (
                "repo/apps/web/package.json",
                r#"{"dependencies": {"@tanstack/react-query": "5.1.0", "react": "19"}, "devDependencies": {"@types/react": "19"}}"#,
            ),
        ],
    );
    let all = targets(dir.path(), "repo/apps/web/src/a.ts", "");
    assert_eq!(names(&all), ["@tanstack/react-query", "react", "vitest"]);
    assert_eq!(all.names[2].detail.as_deref(), Some("^4.0.0"));
    assert_eq!(names(&targets(dir.path(), "repo/apps/web/src/a.ts", "@tanstack/")), ["react-query"]);
    assert_eq!(names(&targets(dir.path(), "repo/a.ts", "")), ["vitest"]);
}

#[test]
fn types_whose_package_is_not_declared_are_imported_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = r#"{"dependencies": {"react": "19"}, "devDependencies": {"@types/babel__core": "7", "@types/mdast": "4", "@types/node": "24", "@types/react": "19"}}"#;
    write(dir.path(), &[("package.json", manifest)]);
    assert_eq!(names(&targets(dir.path(), "a.ts", "")), ["react", "@babel/core", "mdast"]);
}

#[test]
fn a_package_offers_what_it_exports() {
    let dir = tempfile::tempdir().unwrap();
    let exports = r#"{"exports": {
        ".": "./index.js",
        "./package.json": "./package.json",
        "./server": {"types": "./server.d.ts", "default": "./server.js"},
        "./internal": null,
        "./locale/*": {"import": ["./dist/locale/*.js"]}
    }}"#;
    write(dir.path(), &[("node_modules/@acme/ui/package.json", exports)]);
    let inside = targets(dir.path(), "src/a.ts", "@acme/ui/");
    assert_eq!(names(&inside), ["locale/", "server"]);
    assert!(inside.folders.is_empty(), "nothing else of it can be imported");
    let locale = targets(dir.path(), "src/a.ts", "@acme/ui/locale/");
    assert_eq!(locale.folders.len(), 1);
    assert!(locale.folders[0].path.ends_with("@acme/ui/dist/locale"));
    assert_eq!(locale.folders[0].ending.as_deref(), Some(".js"));
}

#[test]
fn a_package_that_exports_nothing_in_particular_offers_its_files() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("node_modules/lodash/package.json", "{}"), ("node_modules/lodash/fp/map.js", "")]);
    let expected = |path: &str| ModulePathFolder { path: dir.path().join("node_modules/lodash").join(path), ending: None };
    assert_eq!(targets(dir.path(), "src/a.ts", "lodash/").folders, [expected("")]);
    assert_eq!(targets(dir.path(), "src/a.ts", "lodash/fp/").folders, [expected("fp/")]);
    assert_eq!(targets(dir.path(), "src/a.ts", "missing/"), ModulePathTargets::default());
    assert_eq!(targets(dir.path(), "src/a.ts", "@acme/"), ModulePathTargets::default());
}

#[test]
fn the_imports_of_the_nearest_package_are_names_too() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("package.json", r##"{"imports": {"#lib/*": "./src/lib/*", "#db": {"node": "./db.js"}}}"##)]);
    assert_eq!(names(&targets(dir.path(), "src/a.ts", "")), ["#db", "#lib/"]);
    let lib = targets(dir.path(), "src/a.ts", "#lib/");
    assert_eq!(lib.folders, [ModulePathFolder { path: dir.path().join("./src/lib/"), ending: None }]);
}
