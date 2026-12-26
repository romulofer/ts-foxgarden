//! Node's own modules, by their `node:` names, for the scripts Node may run:
//! those of a project that has Node's types, and any JavaScript.

use std::path::Path;

use fg_extension::{ModulePathName, ModulePathTargets};

use crate::JAVASCRIPT;
use crate::packages::{DECLARED_IN, manifest};

/// The packages that declare the modules to TypeScript.
const TYPES: &[&str] = &["@types/node", "@types/bun", "bun-types"];

/// Those of Node 24, but for the deprecated ones and the parts of `test` and
/// `inspector` that few need.
const MODULES: &[&str] = &[
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "sea",
    "sqlite",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "test",
    "timers",
    "timers/promises",
    "tls",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// Whether `name`, without a `node:` before it, is one of them.
pub(crate) fn is_builtin(name: &str) -> bool {
    name != "test" && name != "sea" && name != "sqlite" && MODULES.contains(&name)
}

/// Adds what `typed`, a path up to its last `/`, may go on with.
pub(crate) fn add_targets(language_id: &str, file: &Path, typed: &str, into: &mut ModulePathTargets) {
    let inside = match typed.strip_prefix("node:") {
        Some(inside) => inside,
        None if typed.is_empty() => "",
        None => return,
    };
    if language_id != JAVASCRIPT && !has_types(file) {
        return;
    }
    let start = if typed.is_empty() { "node:" } else { "" };
    let rest = MODULES.iter().filter_map(|module| module.strip_prefix(inside).filter(|rest| !rest.is_empty()));
    into.names.extend(rest.map(|rest| ModulePathName { text: format!("{start}{rest}"), detail: Some("Node.js".to_string()) }));
}

/// Whether Node's types are installed, or a `package.json` from the file up to
/// the repository's root declares them.
fn has_types(file: &Path) -> bool {
    for folder in file.ancestors().skip(1) {
        // Often there because another package needs them, which is enough.
        if TYPES.iter().any(|types| folder.join("node_modules").join(types).is_dir()) {
            return true;
        }
        if let Some(manifest) = manifest(folder)
            && DECLARED_IN.iter().filter_map(|kind| manifest.get(kind)).any(|kind| TYPES.iter().any(|types| kind.get(types).is_some()))
        {
            return true;
        }
        if folder.join(".git").exists() {
            break;
        }
    }
    false
}

#[cfg(test)]
#[path = "node_builtins_test.rs"]
mod node_builtins_test;
