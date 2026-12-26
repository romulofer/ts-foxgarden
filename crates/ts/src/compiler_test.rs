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

#[test]
fn a_line_of_the_compilers_is_a_finding() {
    let found = finding("src/app(1).ts(3,14): error TS2322: Type 'number' is not assignable to type 'string'.", Path::new("/p")).unwrap();
    assert_eq!((found.file, found.line, found.column), (PathBuf::from("/p/src/app(1).ts"), 3, Some(14)));
    assert_eq!(found.message, "TS2322: Type 'number' is not assignable to type 'string'.");
    assert_eq!(finding("  The expected type comes from property 'a'", Path::new("/p")), None);
    assert_eq!(finding("error TS18003: No inputs were found.", Path::new("/p")), None);
}

#[test]
fn a_configuration_that_only_refers_to_others_is_built() {
    let split = project(&[("tsconfig.json", r#"{ "files": [], /* two */ "references": [{ "path": "./tsconfig.app.json" }] }"#)]);
    let whole = project(&[("tsconfig.json", r#"{ "include": ["src"] }"#)]);
    let of = |dir: &Path| command(Path::new("tsc"), dir).args;
    assert_eq!(of(split.path()), ["-b", "--noEmit", "--pretty", "false"]);
    assert_eq!(of(whole.path()), ["--noEmit", "--pretty", "false"]);
}

#[test]
fn a_project_without_a_configuration_is_told_so() {
    let dir = project(&[("package.json", "{}")]);
    let asked = AnalyzerRun { binary: PathBuf::from("tsc"), config: String::new(), project_root: dir.path().to_path_buf(), classes_dir: None };
    assert_eq!(run(&asked), Err("no tsconfig.json in the project".to_string()));
    assert_eq!(program(dir.path()), None);
}

#[test]
#[ignore = "needs an npm install of TypeScript; set FOXGARDEN_TYPESCRIPT to the folder that has its node_modules"]
#[cfg(unix)]
fn a_real_compiler_checks_the_files_that_are_not_open() {
    let bad = "import { a } from './a';\nexport const s: string = a;\n";
    let split = r#"{ "files": [], "references": [{ "path": "./tsconfig.app.json" }] }"#;
    let whole = r#"{ "compilerOptions": { "strict": true }, "include": ["src"] }"#;
    let app = r#"{ "compilerOptions": { "strict": true, "composite": true, "tsBuildInfoFile": "./node_modules/.tmp/app.tsbuildinfo" }, "include": ["src"] }"#;
    for config in [split, whole] {
        let dir = project(&[("tsconfig.json", config), ("tsconfig.app.json", app), ("src/a.ts", "export const a: number = 1;\n"), ("src/b.ts", bad)]);
        let modules = PathBuf::from(std::env::var("FOXGARDEN_TYPESCRIPT").unwrap()).join("node_modules");
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        for name in ["typescript", "@typescript", ".bin"] {
            if modules.join(name).exists() {
                std::os::unix::fs::symlink(modules.join(name), dir.path().join("node_modules").join(name)).unwrap();
            }
        }
        let binary = program(dir.path()).expect("the project's tsc");
        let found = run(&AnalyzerRun { binary, config: String::new(), project_root: dir.path().to_path_buf(), classes_dir: None }).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((&found[0].file, found[0].line, found[0].column), (&dir.path().join("src/b.ts"), 2, Some(14)));
    }
}
