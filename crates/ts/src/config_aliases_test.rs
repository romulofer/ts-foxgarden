use super::*;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn targets(root: &Path, typed: &str) -> ModulePathTargets {
    let mut targets = ModulePathTargets::default();
    add_targets(&root.join("src/app.ts"), typed, &mut targets);
    targets
}

fn names(root: &Path, typed: &str) -> Vec<String> {
    targets(root, typed).names.into_iter().map(|name| name.text).collect()
}

fn folders(root: &Path, typed: &str) -> Vec<PathBuf> {
    let root = root.canonicalize().unwrap();
    targets(root.as_path(), typed).folders.iter().map(|folder| folder.path.canonicalize().unwrap().strip_prefix(&root).unwrap().to_path_buf()).collect()
}

#[test]
fn vites_aliases_are_read_however_their_paths_are_written() {
    let config = r#"
        import path from 'node:path';
        export default defineConfig({
            resolve: {
                alias: {
                    '@': path.resolve(__dirname, './src'),
                    "~ui": fileURLToPath(new URL('./src/ui', import.meta.url)),
                    models: '/src/models',
                    config: path.join(__dirname, 'src', 'config.ts'),
                    gone: './gone',
                    computed: `${root}/src`,
                },
            },
        });
    "#;
    let dir = project(&[("vite.config.ts", config), ("src/ui/a.ts", ""), ("src/models/b.ts", ""), ("src/config.ts", "")]);
    assert_eq!(names(dir.path(), ""), ["@/", "~ui/", "models/", "config"]);
    assert_eq!(folders(dir.path(), "@/"), [PathBuf::from("src")]);
    assert_eq!(folders(dir.path(), "@/ui/"), [PathBuf::from("src/ui")]);
    assert_eq!(folders(dir.path(), "~ui/"), [PathBuf::from("src/ui")]);
    assert_eq!(folders(dir.path(), "models/"), [PathBuf::from("src/models")]);
    assert!(folders(dir.path(), "config/").is_empty());
}

#[test]
fn a_list_of_aliases_counts_but_for_its_patterns() {
    let config = "export default { resolve: { alias: [{ find: '@', replacement: '/src' }, { find: /^x/, replacement: '/src' }] } }";
    let dir = project(&[("vite.config.js", config), ("src/a.ts", "")]);
    assert_eq!(names(dir.path(), ""), ["@/"]);
}

#[test]
fn svelte_kits_aliases_are_not_told_twice() {
    let config = "export default { kit: { alias: { $ui: 'src/ui', '$ui/*': 'src/ui/*', $one: 'src/one.ts' } } };";
    let dir = project(&[("svelte.config.js", config), ("src/ui/a.ts", ""), ("src/one.ts", "")]);
    assert_eq!(names(dir.path(), ""), ["$ui/", "$one"]);
    assert_eq!(folders(dir.path(), "$ui/"), [PathBuf::from("src/ui")]);
}

#[test]
fn a_project_without_a_configuration_has_none() {
    let dir = project(&[("src/a.ts", "")]);
    assert_eq!(targets(dir.path(), ""), ModulePathTargets::default());
}
