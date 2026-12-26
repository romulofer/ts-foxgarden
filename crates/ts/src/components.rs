//! What a new file starts with in a project that uses React: the component its
//! name stands for.

use std::path::Path;

use crate::packages;

pub(crate) fn react(file: &Path) -> Option<String> {
    let extension = file.extension()?.to_str()?;
    let name = file.file_stem()?.to_str()?;
    if !matches!(extension, "tsx" | "jsx") || !is_component_name(name) || !uses_react(file) {
        return None;
    }
    Some(format!("export default function {name}() {{\n  return (\n    <div></div>\n  )\n}}\n"))
}

/// `App.tsx`, but not `main.tsx`, `App.test.tsx` or `[id].tsx`.
fn is_component_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn uses_react(file: &Path) -> bool {
    let manifest = file.ancestors().skip(1).find_map(packages::manifest);
    manifest.is_some_and(|manifest| {
        ["dependencies", "devDependencies", "peerDependencies"].iter().any(|kind| manifest.pointer(&format!("/{kind}/react")).is_some())
    })
}

#[cfg(test)]
#[path = "components_test.rs"]
mod components_test;
