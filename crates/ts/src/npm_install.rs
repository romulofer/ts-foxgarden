//! Installing a language server from npm, into a folder of FoxGarden's own.
//!
//! A `package.json` and its `package-lock.json` travel with the extension
//! (`servers/`), so `npm ci` fetches exactly the packages they were made with:
//! each has its version and hash in the lock file, and one that differs is
//! refused. Their install scripts are not run. To raise a version, edit the
//! `package.json` and run `npm install --package-lock-only` beside it.

use std::path::{Path, PathBuf};

use fg_extension::{CommandSpec, InstallFile};

use crate::node_global::{self, NodeEnv};
use crate::server::with_node;

/// The files `npm ci` reads.
pub(crate) fn files(manifest: &str, lock: &str) -> Vec<InstallFile> {
    [("package.json", manifest), ("package-lock.json", lock)]
        .map(|(name, contents)| InstallFile { name: name.to_string(), contents: contents.to_string() })
        .to_vec()
}

/// `npm ci` in `folder`.
pub(crate) fn command(folder: &Path, env: &NodeEnv) -> CommandSpec {
    let command = match node_global::find("npm", env) {
        Some(npm) => CommandSpec::new(npm.binary, folder).args(npm.leading_args),
        // On Windows it is a `.cmd`, which the bare name does not find.
        None => CommandSpec::new(if cfg!(windows) { "npm.cmd" } else { "npm" }, folder),
    };
    let command = command.args(["ci", "--ignore-scripts", "--no-audit", "--no-fund"]);
    with_node(command, env)
}

/// The Node a server's script runs on: the one on `PATH`, else a version
/// manager's.
pub(crate) fn node(env: &NodeEnv) -> PathBuf {
    node_global::find("node", env).map_or_else(|| PathBuf::from("node"), |node| node.binary)
}

/// Whether there is a Node of at least `minimum` here.
pub(crate) fn check_node(server: &str, minimum: (u32, u32, u32), env: &NodeEnv) -> Result<(), String> {
    let (major, minor, patch) = minimum;
    let needed = format!("{server} needs Node.js {major}.{minor}.{patch} or newer");
    let said = std::process::Command::new(node(env)).arg("--version").output();
    let Ok(said) = said else { return Err(format!("{needed}, and no Node.js was found: https://nodejs.org")) };
    let version = String::from_utf8_lossy(&said.stdout).trim().to_string();
    if node_global::parse_version(&version).is_some_and(|found| found >= minimum) {
        Ok(())
    } else {
        Err(format!("{needed}; the one found is {version}"))
    }
}

#[cfg(test)]
#[path = "npm_install_test.rs"]
mod npm_install_test;
