//! Debugging with `vscode-js-debug`: the process that runs a script, a task or
//! tests, and the adapter, which is downloaded (`ADAPTER_VERSION`) and run by Node.
//!
//! Each `node` of a program loads `debug_preload.js` first, which opens Node's
//! inspector and tells the editor where; the adapter then connects to it. TypeScript
//! and bundled code are found by their source maps, which the adapter reads.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use fg_extension::{
    ArchiveInstall, ArchiveKind, ArchivedTool, CommandSpec, DebugAdapterAddress, DebugAdapterContribution, DebugAdapterStart, DebugAttach, DebugTarget,
    ExceptionFilter, LocalizedText,
};
use serde_json::json;

use crate::{JAVASCRIPT, TSX, TYPESCRIPT, run, scripts};

/// The type its sessions have, which it goes by.
pub const ADAPTER: &str = "pwa-node";
const ADAPTER_VERSION: &str = "1.151.0";
const ADAPTER_SHA256: &str = "e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4";

const PRELOAD: &str = include_str!("debug_preload.js");
const PORT_VARIABLE: &str = "FOXGARDEN_DEBUG_PORT";

pub(crate) fn contribution() -> DebugAdapterContribution {
    let filter = |id: &str, pt: &str, en: &str, is_default| ExceptionFilter {
        id: id.to_string(),
        labels: vec![LocalizedText::new("pt-BR", pt), LocalizedText::new("en-US", en)],
        is_default,
    };
    DebugAdapterContribution {
        language_id: TYPESCRIPT.to_string(),
        adapter_id: ADAPTER.to_string(),
        start: DebugAdapterStart::Server { tool: tool() },
        also_debugs: Vec::new(),
        also_reads: vec![JAVASCRIPT.to_string(), TSX.to_string()],
        exception_filters: vec![
            filter("uncaught", "Não capturadas", "Uncaught", true),
            filter("all", "Todas, também as capturadas", "All, the caught ones too", false),
        ],
        pauses_by_class: false,
        known_exceptions: Vec::new(),
    }
}

fn tool() -> ArchivedTool {
    ArchivedTool {
        id: "js-debug".to_string(),
        display_name: "vscode-js-debug".to_string(),
        install: Some(ArchiveInstall {
            version: ADAPTER_VERSION.to_string(),
            download_url: format!("https://github.com/microsoft/vscode-js-debug/releases/download/v{ADAPTER_VERSION}/js-debug-dap-v{ADAPTER_VERSION}.tar.gz"),
            sha256: ADAPTER_SHA256.to_string(),
            archive: ArchiveKind::TarGz,
            top_folder: "js-debug".to_string(),
            dir_name: format!("js-debug-{ADAPTER_VERSION}"),
            launcher: "src/dapDebugServer.js".to_string(),
        }),
    }
}

/// The adapter, listening on a port of its choice.
pub(crate) fn adapter_command(project_root: &Path, launcher: &Path) -> CommandSpec {
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    CommandSpec::new(node, project_root.to_path_buf()).arg(launcher.display().to_string()).args(["0", "127.0.0.1"])
}

/// Where the adapter listens, by `Debug server listening at 127.0.0.1:43211`.
pub(crate) fn address(line: &str) -> Option<DebugAdapterAddress> {
    let port = line.trim().strip_prefix("Debug server listening at ")?.rsplit(':').next()?.parse().ok()?;
    Some(DebugAdapterAddress { port, greeting: String::new() })
}

/// What the adapter is to do: go on with the program, which waits, stay out of
/// Node's own code, and leave to the editor the processes that the program starts
/// and what it prints, both of which it has already.
pub(crate) fn attach_arguments(attach: &DebugAttach) -> String {
    json!({
        "type": ADAPTER,
        "request": "attach",
        "name": "FoxGarden",
        "address": attach.host,
        "port": attach.port,
        "continueOnAttach": true,
        "autoAttachChildProcesses": false,
        "outputCapture": "std",
        "skipFiles": ["<node_internals>/**"],
    })
    .to_string()
}

/// The process that runs `target`, each `node` of which tells the editor on `port`
/// where to debug it.
pub(crate) fn command(project_root: &Path, target: DebugTarget<'_>, port: u16) -> Option<Result<CommandSpec, String>> {
    let spec = match target {
        DebugTarget::Program(run) => run::command(project_root, run),
        DebugTarget::Tests(filter) => run::unhurried_test_command(project_root, filter),
        DebugTarget::Task(arguments) => scripts::command(project_root, arguments),
        // Nor are they run: `npm test` is a task.
        DebugTarget::AllTests => return None,
    };
    if spec.program.file_stem().is_some_and(|program| program == "bun") {
        return Some(Err("Bun has a debugger of its own, which FoxGarden does not speak to".to_string()));
    }
    let preload = match preload() {
        Ok(preload) => preload,
        Err(error) => return Some(Err(error.to_string())),
    };
    // The second keeps Node from printing where its inspector listens.
    let options = ["--require".to_string(), preload.display().to_string(), "--inspect-publish-uid=http".to_string()];
    Some(Ok(run::with_node_options(spec, &options).env(PORT_VARIABLE, port.to_string())))
}

/// `debug_preload.js` in the user's cache folder, where no one else can change it.
/// Its name goes by its text, so another version of FoxGarden has its own.
fn preload() -> std::io::Result<PathBuf> {
    let mut hasher = std::hash::DefaultHasher::new();
    PRELOAD.hash(&mut hasher);
    let folder = cache_folder().ok_or_else(|| std::io::Error::other("there is no cache folder for the debugger's files"))?;
    let path = folder.join("node-debug").join(format!("preload-{:016x}.js", hasher.finish()));
    if std::fs::read(&path).is_ok_and(|text| text == PRELOAD.as_bytes()) {
        return Ok(path);
    }
    std::fs::create_dir_all(path.parent().expect("it is in a folder"))?;
    // Another program may be reading it: it is there whole or not at all.
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&partial, PRELOAD)?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

/// The editor's folder in the user's cache.
fn cache_folder() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let caches = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Caches"))
    } else {
        var("XDG_CACHE_HOME").filter(|folder| folder.is_absolute()).or_else(|| var("HOME").map(|home| home.join(".cache")))
    };
    Some(caches?.join("foxgarden"))
}

#[cfg(test)]
#[path = "debug_test.rs"]
mod debug_test;
