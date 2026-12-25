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

/// The folders of `targets` that are there, from `root`.
fn folders(root: &Path, targets: &ModulePathTargets) -> Vec<String> {
    let root = root.canonicalize().unwrap();
    let found = targets.folders.iter().filter_map(|folder| folder.path.canonicalize().ok());
    found.map(|path| path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")).collect()
}

#[test]
fn a_name_is_offered_until_it_is_typed_and_then_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let config = r#"{
        // Names for folders.
        "compilerOptions": { "paths": { "@/*": ["./src/*"], "@/ui/*": ["./design/*"], "config": ["./config.ts"], "~*": ["./src/*"], }, }
    }"#;
    write(dir.path(), &[("tsconfig.json", config), ("src/models/a.ts", ""), ("design/b.ts", "")]);

    let first = targets(dir.path(), "src/app.ts", "");
    assert_eq!(names(&first), ["@/", "@/ui/", "config"]);
    assert_eq!(first.names[0].detail.as_deref(), Some("./src/*"));
    assert!(first.folders.is_empty());

    let inside = targets(dir.path(), "src/app.ts", "@/");
    assert_eq!(names(&inside), ["ui/"]);
    assert_eq!(folders(dir.path(), &inside), ["src"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.ts", "@/models/")), ["src/models"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.ts", "@/ui/")), ["design"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.ts", "~models/")), ["src/models"]);
    assert_eq!(targets(dir.path(), "src/app.ts", "config/"), ModulePathTargets::default());
}

#[test]
fn what_a_configuration_extends_counts_from_its_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("tsconfig.json", r#"{"extends": "./.svelte-kit/tsconfig.json"}"#),
            (
                ".svelte-kit/tsconfig.json",
                r#"{"compilerOptions": {"paths": {"$lib": ["../src/lib"], "$lib/*": ["../src/lib/*"]}}}"#,
            ),
            ("src/lib/a.ts", ""),
        ],
    );
    assert_eq!(names(&targets(dir.path(), "src/routes/page.ts", "")), ["$lib", "$lib/"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/routes/page.ts", "$lib/")), ["src/lib"]);
}

#[test]
fn a_file_wins_over_what_it_extends_and_a_later_base_over_an_earlier() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("one.json", r#"{"compilerOptions": {"paths": {"one/*": ["./one/*"]}}}"#),
            ("node_modules/@acme/config/tsconfig.json", r#"{"compilerOptions": {"paths": {"two/*": ["./two/*"]}}}"#),
            ("tsconfig.json", r#"{"extends": ["./one", "@acme/config"]}"#),
            ("own/tsconfig.json", r#"{"extends": "../one.json", "compilerOptions": {"paths": {"own/*": ["./*"]}}}"#),
        ],
    );
    assert_eq!(names(&targets(dir.path(), "a.ts", "")), ["two/"]);
    assert_eq!(names(&targets(dir.path(), "own/a.ts", "")), ["own/"]);
}

#[test]
fn a_configuration_that_extends_itself_ends() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("tsconfig.json", r#"{"extends": "./tsconfig.json"}"#)]);
    assert_eq!(targets(dir.path(), "a.ts", ""), ModulePathTargets::default());
}

#[test]
fn names_count_from_the_base_url_whose_own_folders_need_none() {
    let dir = tempfile::tempdir().unwrap();
    let config = r#"{"compilerOptions": {"baseUrl": "./src", "paths": {"@ui/*": ["ui/*"]}}}"#;
    write(dir.path(), &[("jsconfig.json", config), ("src/ui/a.js", ""), ("src/models/b.js", "")]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.js", "@ui/")), ["src/ui"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.js", "")), ["src"]);
    assert_eq!(folders(dir.path(), &targets(dir.path(), "src/app.js", "models/")), ["src/models"]);
}

#[test]
fn a_project_split_in_references_beside_it_has_the_names_of_those() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("tsconfig.json", r#"{"files": [], "references": [{"path": "./tsconfig.app.json"}, {"path": "./packages/other"}]}"#),
            ("tsconfig.app.json", r#"{"compilerOptions": {"paths": {"@/*": ["src/*"]}}}"#),
            ("packages/other/tsconfig.json", r#"{"compilerOptions": {"paths": {"other/*": ["src/*"]}}}"#),
        ],
    );
    assert_eq!(names(&targets(dir.path(), "src/a.ts", "")), ["@/"]);
}

#[test]
fn a_target_with_an_ending_tells_which_files_count() {
    let patterns = [Pattern { key: "locale/*".to_string(), targets: vec!["./dist/*.js".to_string()] }];
    let mut targets = ModulePathTargets::default();
    follow(&patterns, Path::new("pkg"), "locale/", &mut targets);
    assert_eq!(targets.folders, [ModulePathFolder { path: Path::new("pkg").join("./dist/"), ending: Some(".js".to_string()) }]);
}

#[test]
fn a_target_that_goes_on_after_the_name_offers_the_folders_that_have_it() {
    let dir = tempfile::tempdir().unwrap();
    let config = r#"{"compilerOptions": {"paths": {"@acme/*": ["packages/*/src"], "@app/*": ["apps/*-app/src/main"]}}}"#;
    write(
        dir.path(),
        &[
            ("tsconfig.json", config),
            ("packages/ui/src/index.ts", ""),
            ("packages/core/src/index.ts", ""),
            ("packages/docs/readme.md", ""),
            ("packages/notes.md", ""),
            ("apps/web-app/src/main.ts", ""),
            ("apps/web-e2e/src/main.ts", ""),
        ],
    );
    let packages = targets(dir.path(), "apps/web-app/src/main.ts", "@acme/");
    assert_eq!(names(&packages), ["core", "ui"]);
    assert_eq!(packages.names[0].detail.as_deref(), Some("core/src"));
    assert_eq!(names(&targets(dir.path(), "a.ts", "@app/")), ["web"]);
}

#[test]
fn a_base_may_name_the_folder_of_the_configuration_that_extends_it() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("config/base.json", r#"{"compilerOptions": {"paths": {"@/*": ["${configDir}/src/*"]}}}"#),
            ("web/tsconfig.json", r#"{"extends": "../config/base.json"}"#),
            ("web/src/a.ts", ""),
        ],
    );
    let all = targets(dir.path(), "web/src/a.ts", "");
    assert_eq!(names(&all), ["@/"]);
    assert_eq!(all.names[0].detail.as_deref().map(|path| path.replace('\\', "/")).as_deref(), Some("src/*"));
    assert_eq!(folders(dir.path(), &targets(dir.path(), "web/src/a.ts", "@/")), ["web/src"]);
}
