use fg_extension::{InstallMethod, LatestVersionSource};

use super::*;

/// Every package `npm ci` may fetch is pinned by hash, comes from npm's
/// registry, and the server among them is the version the contribution tells.
#[test]
fn every_package_is_pinned_by_its_hash() {
    for server in crate::server::contributions() {
        let install = server.install.expect("can be installed");
        let InstallMethod::Packages { files, .. } = install.method else { panic!("{} is a package", server.id) };
        let json = |name: &str| -> serde_json::Value {
            serde_json::from_str(&files.iter().find(|file| file.name == name).unwrap().contents).unwrap()
        };
        let (manifest, lock) = (json("package.json"), json("package-lock.json"));
        assert_eq!(lock["packages"][""]["dependencies"], manifest["dependencies"], "`npm ci` refuses files that differ");
        for (path, package) in lock["packages"].as_object().unwrap().iter().filter(|(path, _)| !path.is_empty()) {
            assert!(package["integrity"].as_str().is_some_and(|hash| hash.starts_with("sha512-")), "{path}");
            assert!(package["resolved"].as_str().is_some_and(|url| url.starts_with("https://registry.npmjs.org/")), "{path}");
        }
        let LatestVersionSource::Npm(package) = install.latest_version_source else { panic!("{} is on npm", server.id) };
        assert_eq!(lock["packages"][format!("node_modules/{package}")]["version"], install.version.as_str());
        assert_eq!(install.launcher[..2], ["node_modules".to_string(), package]);
    }
}

#[test]
fn npm_installs_what_the_lock_file_says_and_runs_no_script_of_the_packages() {
    let home = tempfile::tempdir().unwrap();
    let bin: PathBuf = home.path().join(".nvm/versions/node/v22.14.0/bin").components().collect();
    std::fs::create_dir_all(&bin).unwrap();
    for program in ["node", "npm"] {
        std::fs::write(bin.join(program), "").unwrap();
    }
    let env = NodeEnv { home: Some(home.path().to_path_buf()), ..NodeEnv::default() };

    let command = command(Path::new("/cache/server"), &env);

    assert_eq!(command.program, bin.join("node"), "the desktop's PATH has neither");
    assert_eq!(command.args[0], bin.join("npm").display().to_string());
    assert_eq!(command.args[1..3], ["ci", "--ignore-scripts"]);
    assert_eq!(command.cwd, Path::new("/cache/server"));
    assert_eq!(command.env, [("PATH".to_string(), bin.display().to_string())]);
}

#[cfg(unix)]
#[test]
fn a_node_that_is_too_old_or_missing_is_told() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let node = home.path().join(".volta/bin/node");
    std::fs::create_dir_all(node.parent().unwrap()).unwrap();
    std::fs::write(&node, "#!/bin/sh\necho v20.11.1\n").unwrap();
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = NodeEnv { home: Some(home.path().to_path_buf()), ..NodeEnv::default() };

    assert_eq!(check_node("a server", (20, 0, 0), &env), Ok(()));
    let error = check_node("a server", (22, 22, 2), &env).unwrap_err();
    assert!(error.contains("22.22.2") && error.contains("v20.11.1"), "{error}");
}
