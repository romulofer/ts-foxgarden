//! Programs installed globally (`npm install -g`) under a Node version
//! manager or npm's global prefix.
//!
//! FoxGarden started from the desktop inherits the session's `PATH`, which has
//! none of the folders a shell profile adds (nvm, fnm, Volta, a custom npm
//! prefix), so a server installed globally there is not found by its name.
//! These folders are searched only when the name is not on `PATH`. A program
//! found next to a `node` (nvm, fnm) is a script whose `#!/usr/bin/env node`
//! line the desktop's `PATH` cannot satisfy either, so it is started through
//! that `node`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The environment the search reads, captured once so tests can supply their own.
#[derive(Debug, Default)]
pub(crate) struct NodeEnv {
    pub path: Option<OsString>,
    pub home: Option<PathBuf>,
    pub nvm_dir: Option<PathBuf>,
    pub fnm_dir: Option<PathBuf>,
    pub npm_prefix: Option<PathBuf>,
    /// `%APPDATA%` on Windows, where npm and fnm keep their global folders.
    pub app_data: Option<PathBuf>,
}

impl NodeEnv {
    pub fn current() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        NodeEnv {
            path: var("PATH"),
            home: var("HOME").or_else(|| var("USERPROFILE")).map(PathBuf::from),
            nvm_dir: var("NVM_DIR").map(PathBuf::from),
            fnm_dir: var("FNM_DIR").map(PathBuf::from),
            npm_prefix: var("NPM_CONFIG_PREFIX").or_else(|| var("npm_config_prefix")).map(PathBuf::from),
            app_data: var("APPDATA").map(PathBuf::from),
        }
    }
}

/// How to start a globally installed program: `binary`, then `leading_args`
/// ahead of the program's own arguments.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GlobalProgram {
    pub binary: PathBuf,
    pub leading_args: Vec<String>,
}

/// `name` installed in a Node version manager's or npm's global folder, or
/// `None` when it is on `PATH` (started by name, as before) or not installed.
pub(crate) fn find(name: &str, env: &NodeEnv) -> Option<GlobalProgram> {
    if on_path(name, env) {
        return None;
    }
    bin_dirs(env).iter().find_map(|dir| program_in(dir, name))
}

/// The file names a program may have: the bare script, and the `.cmd` shim or
/// `.exe` on Windows.
fn file_names(name: &str) -> [String; 3] {
    [name.to_string(), format!("{name}.cmd"), format!("{name}.exe")]
}

fn on_path(name: &str, env: &NodeEnv) -> bool {
    let Some(path) = &env.path else { return false };
    std::env::split_paths(path).any(|dir| file_names(name).iter().any(|file| dir.join(file).is_file()))
}

fn program_in(dir: &Path, name: &str) -> Option<GlobalProgram> {
    let program = file_names(name).into_iter().map(|file| dir.join(file)).find(|candidate| candidate.is_file())?;
    let is_script = program.extension().is_none();
    let node = ["node", "node.exe"].into_iter().map(|file| dir.join(file)).find(|candidate| candidate.is_file());
    Some(match node {
        Some(node) if is_script => GlobalProgram { binary: node, leading_args: vec![program.display().to_string()] },
        _ => GlobalProgram { binary: program, leading_args: Vec::new() },
    })
}

/// Global program folders, most likely first: nvm's and fnm's versions (newest
/// first), Volta's shims, npm's global prefix, Bun's global folder.
fn bin_dirs(env: &NodeEnv) -> Vec<PathBuf> {
    let home = env.home.as_deref();
    let mut dirs = Vec::new();

    let nvm = env.nvm_dir.clone().or_else(|| home.map(|home| home.join(".nvm")));
    if let Some(nvm) = nvm {
        dirs.extend(newest_first(&nvm.join("versions").join("node")).into_iter().map(|version| version.join("bin")));
    }

    let fnm = env.fnm_dir.clone().into_iter().chain(home.map(|home| home.join(".local/share/fnm"))).chain(home.map(|home| home.join("Library/Application Support/fnm"))).chain(env.app_data.as_deref().map(|data| data.join("fnm")));
    for fnm in fnm {
        for version in newest_first(&fnm.join("node-versions")) {
            let installation = version.join("installation");
            // Unix keeps the programs in `bin`; Windows in the installation folder itself.
            dirs.push(installation.join("bin"));
            dirs.push(installation);
        }
    }

    if let Some(home) = home {
        dirs.push(home.join(".volta").join("bin"));
    }

    let npmrc_prefix = home.and_then(|home| npmrc_prefix(&home.join(".npmrc")));
    for prefix in env.npm_prefix.iter().chain(npmrc_prefix.iter()) {
        dirs.push(prefix.join("bin"));
        dirs.push(prefix.clone());
    }
    if let Some(home) = home {
        dirs.push(home.join(".npm-global").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
    }
    if let Some(data) = &env.app_data {
        dirs.push(data.join("npm"));
    }
    dirs
}

/// The `prefix=` an `.npmrc` sets, with a leading `~` expanded.
fn npmrc_prefix(npmrc: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(npmrc).ok()?;
    let value = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "prefix").then(|| value.trim().trim_matches('"').to_string())
    })?;
    match value.strip_prefix("~/") {
        Some(rest) => Some(npmrc.parent()?.join(rest)),
        None => Some(PathBuf::from(value)),
    }
}

/// The version folders (`v22.14.0`) in `dir`, newest first; a folder not named
/// like a version sorts last.
fn newest_first(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut versions: Vec<PathBuf> = entries.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    versions.sort_by_key(|path| std::cmp::Reverse(path.file_name().and_then(|name| name.to_str()).and_then(parse_version)));
    versions
}

pub(crate) fn parse_version(name: &str) -> Option<(u32, u32, u32)> {
    let mut parts = name.strip_prefix('v').unwrap_or(name).split('.').map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

#[cfg(test)]
#[path = "node_global_test.rs"]
mod node_global_test;
