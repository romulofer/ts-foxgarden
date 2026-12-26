//! The member packages of a workspace (a monorepo): the directories the root
//! `package.json`'s `workspaces` (npm, Yarn, Bun) or `pnpm-workspace.yaml`'s
//! `packages` name, each by a path or a glob.
//!
//! A glob segment may hold `*` (any name, one level) and a whole `**` segment
//! matches any depth; a pattern starting with `!` takes what it matches back
//! out. `node_modules` and hidden directories are never entered. Only a
//! directory with a `package.json` of its own is a member.

use std::path::{Path, PathBuf};

/// The member directories of the workspace at `project_root`, sorted, without
/// the root itself. None when the project declares no workspace.
pub(crate) fn members(project_root: &Path) -> Vec<PathBuf> {
    let patterns = patterns(project_root);
    let (excluded, included): (Vec<&str>, Vec<&str>) = patterns.iter().map(String::as_str).partition(|pattern| pattern.starts_with('!'));
    let excluded: Vec<PathBuf> = excluded.iter().flat_map(|pattern| expand(project_root, &pattern[1..])).collect();
    let mut members: Vec<PathBuf> = included
        .iter()
        .flat_map(|pattern| expand(project_root, pattern))
        .filter(|dir| dir != project_root && !excluded.contains(dir) && dir.join("package.json").is_file())
        .collect();
    members.sort();
    members.dedup();
    members
}

/// `member` below `project_root` with `/` on every system, as `package.json`
/// names it and the project's shared run configurations keep it.
pub(crate) fn relative(project_root: &Path, member: &Path) -> String {
    let below = member.strip_prefix(project_root).unwrap_or(member);
    let names: Vec<_> = below.components().map(|name| name.as_os_str().to_string_lossy()).collect();
    names.join("/")
}

/// The patterns `package.json` (an array, or Yarn's `{"packages": [...]}`) and
/// `pnpm-workspace.yaml` declare.
fn patterns(project_root: &Path) -> Vec<String> {
    let mut patterns = Vec::new();
    if let Some(package) = std::fs::read_to_string(project_root.join("package.json")).ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
        let declared = package.get("workspaces").map(|workspaces| workspaces.get("packages").unwrap_or(workspaces));
        if let Some(list) = declared.and_then(|list| list.as_array()) {
            patterns.extend(list.iter().filter_map(|pattern| pattern.as_str()).map(str::to_string));
        }
    }
    if let Ok(yaml) = std::fs::read_to_string(project_root.join("pnpm-workspace.yaml")) {
        patterns.extend(pnpm_packages(&yaml));
    }
    patterns
}

/// The `packages` list of a `pnpm-workspace.yaml`, as a block (`- 'apps/*'`
/// lines under it) or a flow sequence (`packages: [apps/*, libs/*]`). Only
/// this one key is read, so no YAML parser is needed for it.
pub(crate) fn pnpm_packages(yaml: &str) -> Vec<String> {
    let unquote = |item: &str| item.trim().trim_matches(['\'', '"']).to_string();
    let mut lines = yaml.lines();
    let Some(rest) = lines.by_ref().find_map(|line| line.strip_prefix("packages:")) else { return Vec::new() };
    let rest = rest.split(" #").next().unwrap_or_default().trim();
    if let Some(flow) = rest.strip_prefix('[') {
        return flow.trim_end_matches(']').split(',').map(unquote).filter(|item| !item.is_empty()).collect();
    }
    lines
        .map(|line| line.split(" #").next().unwrap_or_default())
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .take_while(|line| line.starts_with([' ', '\t', '-']))
        .filter_map(|line| line.trim_start().strip_prefix('-').map(unquote))
        .collect()
}

/// The directories under `root` that `pattern` matches.
fn expand(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let segments: Vec<&str> = pattern.trim_start_matches("./").split('/').filter(|segment| !segment.is_empty() && *segment != ".").collect();
    let mut matched = Vec::new();
    walk(root.to_path_buf(), &segments, &mut matched);
    matched
}

fn walk(dir: PathBuf, segments: &[&str], matched: &mut Vec<PathBuf>) {
    let Some((segment, rest)) = segments.split_first() else {
        matched.push(dir);
        return;
    };
    if !segment.contains('*') {
        let next = dir.join(segment);
        if next.is_dir() {
            walk(next, rest, matched);
        }
        return;
    }
    if *segment == "**" {
        walk(dir.clone(), rest, matched);
    }
    for child in subdirectories(&dir) {
        let name = child.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if *segment == "**" {
            walk(child, segments, matched);
        } else if matches(segment, &name) {
            walk(child, rest, matched);
        }
    }
}

fn subdirectories(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name != "node_modules" && !name.starts_with('.')
        })
        .map(|entry| entry.path())
        .collect()
}

/// Whether `name` matches `glob`, whose only wildcard is `*`.
fn matches(glob: &str, name: &str) -> bool {
    let mut parts = glob.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

#[cfg(test)]
#[path = "workspaces_test.rs"]
mod workspaces_test;
