//! The packages a file may import by name, and what can be imported from inside
//! one: those the `package.json`s from the file up to the repository's root
//! declare, and each one's `exports`, or else its files. The names of the
//! nearest `package.json`'s own `imports` (`#lib/*`) are here too.

use std::path::Path;

use fg_extension::{ModulePathFolder, ModulePathName, ModulePathTargets};
use serde_json::Value;

use crate::module_aliases::{Pattern, follow};

pub(crate) const DECLARED_IN: &[&str] = &["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"];

/// Adds what `typed`, a path up to its last `/`, may go on with.
pub(crate) fn add_targets(file: &Path, typed: &str, into: &mut ModulePathTargets) {
    let mut is_nearest = true;
    for folder in file.ancestors().skip(1) {
        if let Some(manifest) = manifest(folder) {
            if std::mem::take(&mut is_nearest) {
                follow(&patterns(manifest.get("imports")), folder, typed, into);
            }
            add_declared(&manifest, typed, into);
        }
        if folder.join(".git").exists() {
            break;
        }
    }
    add_inside(file, typed, into);
}

pub(crate) fn manifest(folder: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(folder.join("package.json")).ok()?).ok()
}

fn add_declared(manifest: &Value, typed: &str, into: &mut ModulePathTargets) {
    let declared = DECLARED_IN.iter().filter_map(|kind| manifest.get(kind)?.as_object()).flatten();
    let is_declared = |name: &str| DECLARED_IN.iter().any(|kind| manifest.get(kind).is_some_and(|names| names.get(name).is_some()));
    for (name, version) in declared {
        // `@types/react` is what `react` is checked with, never imported itself.
        // Where that package is not there, its types can be: `mdast`.
        let name = match name.strip_prefix("@types/") {
            Some("node" | "bun") => continue,
            Some(typed) => {
                let name = typed.split_once("__").map_or(typed.to_string(), |(scope, name)| format!("@{scope}/{name}"));
                if is_declared(&name) {
                    continue;
                }
                name
            }
            None => name.clone(),
        };
        if let Some(rest) = name.strip_prefix(typed).filter(|rest| !rest.is_empty()) {
            into.names.push(ModulePathName { text: rest.to_string(), detail: version.as_str().map(str::to_string) });
        }
    }
}

/// What is in the package `typed` starts with: `react/`, `@scope/name/deep/`.
fn add_inside(file: &Path, typed: &str, into: &mut ModulePathTargets) {
    let slashes = if typed.starts_with('@') { 2 } else { 1 };
    let Some((end, _)) = typed.match_indices('/').nth(slashes - 1) else { return };
    let (name, inside) = (&typed[..end], &typed[end + 1..]);
    let installed = file.ancestors().skip(1).map(|folder| folder.join("node_modules").join(name)).find(|path| path.is_dir());
    let Some(package) = installed else { return };
    match manifest(&package).as_ref().and_then(|manifest| manifest.get("exports")) {
        // Nothing but what it exports can be imported.
        Some(exports) => {
            let mut patterns = patterns(Some(exports));
            patterns.retain_mut(|pattern| match pattern.key.strip_prefix("./") {
                Some(key) if key != "package.json" => {
                    pattern.key = key.to_string();
                    true
                }
                _ => false,
            });
            follow(&patterns, &package, inside, into);
        }
        None => into.folders.push(ModulePathFolder { path: package.join(inside), ending: None }),
    }
}

/// The names of an `exports` or `imports`, each with the first file or folder
/// of the package its conditions lead to. One that is `null` leads nowhere.
fn patterns(declared: Option<&Value>) -> Vec<Pattern> {
    let declared = declared.and_then(Value::as_object).into_iter().flatten();
    declared.map(|(key, target)| Pattern { key: key.clone(), targets: first_path(target).into_iter().collect() }).collect()
}

fn first_path(target: &Value) -> Option<String> {
    match target {
        Value::String(path) => Some(path.clone()),
        Value::Array(paths) => paths.iter().find_map(first_path),
        Value::Object(conditions) => conditions.values().find_map(first_path),
        _ => None,
    }
}

#[cfg(test)]
#[path = "packages_test.rs"]
mod packages_test;
