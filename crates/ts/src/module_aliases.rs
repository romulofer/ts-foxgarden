//! The names a project's configuration gives its own folders and files, for
//! imports: `compilerOptions.paths` and `baseUrl` of the `tsconfig.json` or
//! `jsconfig.json` nearest to the file, with what it `extends`.
//!
//! A project split the way Vite does it (`"files": []` and references to
//! `tsconfig.app.json` and `tsconfig.node.json` beside it) has them in those.

use std::path::{Path, PathBuf};

use fg_extension::{ModulePathFolder, ModulePathName, ModulePathTargets, strip_json_comments};
use serde_json::Value;

/// How many configurations may extend one another; what goes on longer goes
/// round in circles.
const MAX_EXTENDS: usize = 8;

/// A name for paths, as `paths` and a `package.json`'s `exports` and `imports`
/// spell it: with a `*` that stands for the same text in `key` and `targets`,
/// or as it is.
pub(crate) struct Pattern {
    pub key: String,
    /// Relative to the folder the patterns are read against.
    pub targets: Vec<String>,
}

/// Adds what `typed`, a path up to its last `/`, may go on with.
pub(crate) fn add_targets(file: &Path, typed: &str, into: &mut ModulePathTargets) {
    let nearest = file.ancestors().skip(1).find_map(|folder| {
        ["tsconfig.json", "jsconfig.json"].iter().map(|name| folder.join(name)).find(|path| path.is_file())
    });
    let Some(nearest) = nearest else { return };
    let Some((config, json)) = Config::read(&nearest, 0) else { return };
    config.add_targets(typed, into);
    let references = json.get("references").and_then(Value::as_array).into_iter().flatten();
    for reference in references.filter_map(|reference| reference.get("path")?.as_str()) {
        // One in another folder is another project, with names of its own.
        let path = nearest.with_file_name(reference.trim_start_matches("./"));
        if path.parent() == nearest.parent()
            && path.is_file()
            && let Some((config, _)) = Config::read(&path, 0)
        {
            config.add_targets(typed, into);
        }
    }
}

/// What of a configuration names paths, its `extends` taken in.
#[derive(Default)]
struct Config {
    /// The folder paths without a dot may start in.
    base_url: Option<PathBuf>,
    /// With the folder of the file they are written in.
    paths: Option<(PathBuf, Vec<Pattern>)>,
}

impl Config {
    /// The configuration in `path`, and its own JSON.
    fn read(path: &Path, extended: usize) -> Option<(Config, Value)> {
        let text = std::fs::read_to_string(path).ok()?;
        let json: Value = serde_json::from_str(&strip_json_comments(text.trim_start_matches('\u{feff}'))).ok()?;
        let folder = path.parent()?;

        let mut config = Config::default();
        let bases = match json.get("extends") {
            Some(Value::Array(bases)) => bases.iter().filter_map(Value::as_str).collect(),
            Some(Value::String(base)) => vec![base.as_str()],
            _ => Vec::new(),
        };
        // The later ones win over the earlier, and the file over them all.
        for base in bases {
            if extended < MAX_EXTENDS
                && let Some((base, _)) = extended_file(folder, base).and_then(|path| Config::read(&path, extended + 1))
            {
                config.base_url = base.base_url.or(config.base_url);
                config.paths = base.paths.or(config.paths);
            }
        }
        let options = json.get("compilerOptions");
        if let Some(base_url) = options.and_then(|options| options.get("baseUrl")?.as_str()) {
            config.base_url = Some(folder.join(base_url));
        }
        if let Some(paths) = options.and_then(|options| options.get("paths")?.as_object()) {
            let patterns = paths.iter().map(|(key, targets)| Pattern {
                key: key.clone(),
                targets: targets.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
            });
            config.paths = Some((folder.to_path_buf(), patterns.collect()));
        }
        Some((config, json))
    }

    fn add_targets(&self, typed: &str, into: &mut ModulePathTargets) {
        if let Some((written_in, patterns)) = &self.paths {
            follow(patterns, self.base_url.as_deref().unwrap_or(written_in), typed, into);
        }
        if let Some(base_url) = &self.base_url {
            into.folders.push(ModulePathFolder { path: base_url.join(typed), ending: None });
        }
    }
}

/// The file `"extends": "base"` in `folder` means: a path, or a package's.
fn extended_file(folder: &Path, base: &str) -> Option<PathBuf> {
    let as_written = |path: PathBuf| {
        let with_ending = PathBuf::from(format!("{}.json", path.display()));
        [with_ending, path.join("tsconfig.json"), path].into_iter().find(|path| path.is_file())
    };
    if base.starts_with('.') || Path::new(base).is_absolute() {
        return as_written(folder.join(base));
    }
    folder.ancestors().find_map(|folder| as_written(folder.join("node_modules").join(base)))
}

/// Adds what the patterns that start as `typed` does go on with: the rest of
/// their names, and the folders those typed in full stand for, in `folder`.
pub(crate) fn follow(patterns: &[Pattern], folder: &Path, typed: &str, into: &mut ModulePathTargets) {
    for Pattern { key, targets } in patterns {
        let (start, is_whole) = key.split_once('*').map_or((key.as_str(), true), |(start, _)| (start, false));
        if let Some(rest) = start.strip_prefix(typed).filter(|rest| !rest.is_empty()) {
            // `~*` could go on with anything: no name to offer.
            if !targets.is_empty() && (is_whole || rest.ends_with('/')) {
                into.names.push(ModulePathName { text: rest.to_string(), detail: targets.first().cloned() });
            }
            continue;
        }
        let Some(rest) = typed.strip_prefix(start).filter(|_| !is_whole) else { continue };
        for (before, after) in targets.iter().filter_map(|target| target.split_once('*')) {
            if (before.is_empty() || before.ends_with('/')) && !after.contains('/') {
                let path = folder.join(before).join(rest);
                into.folders.push(ModulePathFolder { path, ending: (!after.is_empty()).then(|| after.to_string()) });
            }
        }
    }
}

#[cfg(test)]
#[path = "module_aliases_test.rs"]
mod module_aliases_test;
