use super::*;

fn spec(template: &str, name: &str) -> ScaffoldSpec {
    ScaffoldSpec {
        build_tool_id: NODE_TOOL.to_string(),
        language_id: TYPESCRIPT.to_string(),
        template_id: template.to_string(),
        name: name.to_string(),
        ..Default::default()
    }
}

fn file(files: &[(PathBuf, String)], path: &str) -> String {
    files.iter().find(|(own, _)| own.as_os_str() == path).unwrap_or_else(|| panic!("no {path}")).1.clone()
}

#[test]
fn every_template_offered_has_its_files() {
    for offered in contributions() {
        let files = files(&spec(&offered.template_id, "My App")).unwrap();
        let package: serde_json::Value = serde_json::from_str(&file(&files, "package.json")).unwrap();
        assert_eq!(package["name"], "my-app");
        serde_json::from_str::<serde_json::Value>(&file(&files, "tsconfig.json")).unwrap();
        assert!(files.iter().all(|(_, text)| !text.contains("%NAME%") && !text.contains("%MAIN%")), "{}", offered.template_id);
    }
    assert_eq!(files(&spec("angular", "a")), None);
}

#[test]
fn a_page_loads_the_script_of_its_template() {
    let react = files(&spec(REACT, "Shop")).unwrap();
    assert!(file(&react, "index.html").contains("src=\"/src/main.tsx\""));
    assert!(file(&react, "index.html").contains("<title>Shop</title>"));
    let svelte = files(&spec(SVELTE, "a {b} <c>")).unwrap();
    assert!(file(&svelte, "index.html").contains("src=\"/src/main.ts\""));
    assert!(file(&svelte, "src/App.svelte").contains("<h1>a b c</h1>"));
}

#[test]
fn a_packages_name_is_one_npm_takes() {
    assert_eq!(package_name(" My Shop_2 "), "my-shop_2");
    assert_eq!(package_name("_caf\u{e9}"), "caf");
    assert_eq!(package_name("\u{65e5}\u{672c}"), "app");
}

/// Installs from npm, checks the types and builds, all in a folder of its own.
#[test]
#[ignore = "installs packages from npm"]
#[cfg(unix)]
fn each_new_project_installs_checks_and_builds() {
    for (template, scripts) in [("", vec!["start", "test", "check"]), (REACT, vec!["build"]), (SVELTE, vec!["check", "build"])] {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files(&spec(template, "My App")).unwrap() {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let npm = |arguments: &[&str]| {
            let output = std::process::Command::new("npm").args(arguments).current_dir(dir.path()).output().unwrap();
            let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            assert!(output.status.success(), "{template} {arguments:?}: {said}");
        };
        npm(&["install", "--ignore-scripts", "--no-audit", "--no-fund"]);
        scripts.iter().for_each(|script| npm(&["run", script]));
    }
}
