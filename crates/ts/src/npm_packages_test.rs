use super::*;

fn project(manifest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("package.json"), manifest).unwrap();
    dir
}

fn searched(root: &Path, file: &str, line: &str) -> Option<String> {
    let byte = line.find(['\'', '"']).unwrap();
    search(TYPESCRIPT, &root.join(file), line, byte).map(|search| search.name)
}

#[test]
fn only_a_package_nothing_declares_is_searched_for() {
    let dir = project(r#"{ "dependencies": { "react": "^19" } }"#);
    let of = |path: &str| searched(dir.path(), "src/a.ts", &format!("import x from '{path}';"));
    assert_eq!(of("lodash").as_deref(), Some("lodash"));
    assert_eq!(of("date-fns/format").as_deref(), Some("date-fns"));
    assert_eq!(of("@tanstack/react-query/deep").as_deref(), Some("@tanstack/react-query"));
    for path in ["react", "react/jsx-runtime", "./own", "../own", "@/own", "~/own", "$lib/own", "#own", "fs", "node:fs", "/own", "@scope", "My Own"] {
        assert_eq!(of(path), None, "{path}");
    }
    assert_eq!(search(crate::CSS, &dir.path().join("a.css"), "@import 'x';", 8), None);
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(searched(empty.path(), "a.ts", "import 'x';"), None, "no package.json to add it to");
}

fn answers(url: &str) -> Result<String, String> {
    match url.strip_prefix("https://registry.npmjs.org/").unwrap() {
        "lodash/latest" => Ok(r#"{"version":"4.17.21"}"#.to_string()),
        "@types%2Flodash/latest" => Ok(r#"{"version":"4.17.20","types":"index.d.ts"}"#.to_string()),
        "zod/latest" => Ok(r#"{"version":"4.1.0","types":"index.d.ts"}"#.to_string()),
        other => Err(format!("404: {other}")),
    }
}

#[test]
fn a_package_found_is_added_with_the_types_it_lacks() {
    let dir = project("{}");
    let found_for = |name: &str, file: &str| {
        found(&LibrarySearch { title: Vec::new(), name: name.to_string(), file: dir.path().join(file) }, &answers)
    };
    let title = |name: &str, file: &str| found_for(name, file).unwrap()[0].title[0].text.clone();
    assert_eq!(title("lodash", "src/a.ts"), "Add lodash ^4.17.21 and @types/lodash ^4.17.20 to package.json");
    assert_eq!(title("lodash", "src/a.js"), "Add lodash ^4.17.21 to package.json");
    assert_eq!(title("zod", "src/a.ts"), "Add zod ^4.1.0 to package.json");
    assert!(found_for("nothing", "src/a.ts").is_err());
    assert_eq!(found_for("zod", "src/A.java"), Ok(Vec::new()), "another extension's search");

    let fix = &found_for("lodash", "src/a.ts").unwrap()[0];
    let changed = apply(fix, "{}").unwrap();
    let changed: Value = serde_json::from_str(&changed).unwrap();
    assert_eq!(changed["dependencies"]["lodash"], "^4.17.21");
    assert_eq!(changed["devDependencies"]["@types/lodash"], "^4.17.20");
    assert_eq!(apply(&found_for("zod", "src/a.test.ts").unwrap()[0], "{}").unwrap(), "{\n  \"devDependencies\": {\n    \"zod\": \"^4.1.0\"\n  }\n}");
}

#[test]
fn a_package_goes_among_the_others_by_its_name() {
    let text = "{\n\t\"name\": \"a\",\n\t\"dependencies\": {\n\t\t\"alpha\": \"^1\",\n\t\t\"react\": \"^19\"\n\t}\n}\n";
    let with = |name: &str| with_package(text, "dependencies", name, "1.0.0").unwrap();
    assert_eq!(with("lodash"), text.replace("\t\t\"react\"", "\t\t\"lodash\": \"^1.0.0\",\n\t\t\"react\""));
    assert_eq!(with("zod"), text.replace("\"^19\"\n", "\"^19\",\n\t\t\"zod\": \"^1.0.0\"\n"));
    assert_eq!(with_package(text, "dependencies", "react", "1.0.0"), None);
    let dev = with_package(text, "devDependencies", "zod", "1.0.0").unwrap();
    assert_eq!(dev, text.replace("\t}\n}\n", "\t},\n\t\"devDependencies\": {\n\t\t\"zod\": \"^1.0.0\"\n\t}\n}\n"));
    assert_eq!(with_package("{\"dependencies\": {\"a\": \"1\"}}", "dependencies", "b", "2.0.0").unwrap(), "{\"dependencies\": {\"a\": \"1\", \"b\": \"^2.0.0\"}}");
    assert_eq!(with_package("{ broken", "dependencies", "b", "2.0.0"), None);
}

/// What the registry answers for real.
#[test]
#[ignore = "needs the network and curl"]
fn a_real_registry_names_the_newest_version() {
    let dir = project("{}");
    let fetch = |url: &str| {
        let told = std::process::Command::new("curl").args(["-sSfL", url]).output().map_err(|error| error.to_string())?;
        told.status.success().then(|| String::from_utf8_lossy(&told.stdout).into_owned()).ok_or("not found".to_string())
    };
    let title = |name: &str| found(&LibrarySearch { title: Vec::new(), name: name.to_string(), file: dir.path().join("a.ts") }, &fetch).unwrap()[0].title[0].text.clone();
    assert!(title("lodash").contains("@types/lodash ^4"), "{}", title("lodash"));
    assert!(!title("zod").contains("@types"), "{}", title("zod"));
    assert!(title("@tanstack/react-query").starts_with("Add @tanstack/react-query ^"));
}
