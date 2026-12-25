use super::*;

fn project(package_json: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), package_json).unwrap();
    dir
}

fn labels(tasks: &[ProjectTask]) -> Vec<&str> {
    tasks.iter().map(|task| task.label.as_str()).collect()
}

#[test]
fn every_script_is_a_task_by_name() {
    let dir = project(r#"{"name":"demo","scripts":{"test":"vitest","build":"tsc","dev":"vite"}}"#);
    assert_eq!(labels(&tasks(dir.path())), ["npm: build", "npm: dev", "npm: test"]);
}

#[test]
fn a_task_runs_the_script_through_the_package_manager_in_the_project_root() {
    let dir = project(r#"{"scripts":{"build":"tsc"}}"#);
    let task = tasks(dir.path()).remove(0);
    let command = task.command.to_command();
    let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["run", "build"]);
    assert_eq!(command.get_current_dir(), Some(dir.path()));
    assert!(task.report_dirs.is_empty());
}

#[test]
fn the_lockfile_names_the_package_manager() {
    for (lockfile, manager) in [("pnpm-lock.yaml", "pnpm"), ("yarn.lock", "yarn"), ("bun.lock", "bun"), ("bun.lockb", "bun")] {
        let dir = project(r#"{"scripts":{"dev":"x"}}"#);
        std::fs::write(dir.path().join(lockfile), "").unwrap();
        assert_eq!(labels(&tasks(dir.path())), [format!("{manager}: dev")], "{lockfile}");
    }
}

#[test]
fn without_a_lockfile_it_is_npm() {
    let dir = project("{}");
    assert_eq!(package_manager(dir.path()), "npm");
}

#[test]
fn no_scripts_no_file_or_a_broken_file_offer_nothing() {
    assert!(tasks(project(r#"{"name":"demo"}"#).path()).is_empty());
    assert!(tasks(project(r#"{"scripts":["a"]}"#).path()).is_empty());
    assert!(tasks(project("{ not json").path()).is_empty());
    assert!(tasks(tempfile::tempdir().unwrap().path()).is_empty());
}

#[test]
fn a_script_that_is_not_a_string_is_left_out() {
    let dir = project(r#"{"scripts":{"ok":"x","bad":1}}"#);
    assert_eq!(labels(&tasks(dir.path())), ["npm: ok"]);
}

#[test]
fn without_a_lockfile_the_pinned_package_manager_is_used() {
    for (pinned, manager) in [("yarn@4.1.0", "yarn"), ("pnpm@9.0.0+sha512.abc", "pnpm"), ("bun@1.1.0", "bun"), ("npm@10.2.0", "npm")] {
        let dir = project(&format!(r#"{{"packageManager":"{pinned}","scripts":{{"dev":"x"}}}}"#));
        assert_eq!(labels(&tasks(dir.path())), [format!("{manager}: dev")], "{pinned}");
    }
}

#[test]
fn a_lockfile_wins_over_the_pinned_package_manager() {
    let dir = project(r#"{"packageManager":"yarn@4.1.0"}"#);
    std::fs::write(dir.path().join("bun.lock"), "").unwrap();
    assert_eq!(package_manager(dir.path()), "bun");
}

#[test]
fn an_unknown_pinned_package_manager_is_npm() {
    assert_eq!(package_manager(project(r#"{"packageManager":"deno@2.0.0"}"#).path()), "npm");
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_workspace_members_scripts_are_tasks_named_by_its_package_and_run_in_its_directory() {
    let dir = project(r#"{"workspaces":["packages/*"],"scripts":{"lint":"x"}}"#);
    write(dir.path(), "packages/web/package.json", r#"{"name":"@acme/web","scripts":{"dev":"vite"}}"#);
    write(dir.path(), "packages/api/package.json", r#"{"scripts":{"start":"node ."}}"#);
    let tasks = tasks(dir.path());
    assert_eq!(labels(&tasks), ["npm: lint", "npm: packages/api \u{203a} start", "npm: @acme/web \u{203a} dev"]);
    let command = tasks[2].command.to_command();
    let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["run", "dev"]);
    assert_eq!(command.get_current_dir(), Some(dir.path().join("packages/web").as_path()));
}

#[test]
fn a_pnpm_workspaces_members_run_through_pnpm() {
    let dir = project("{}");
    std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
    std::fs::write(dir.path().join("pnpm-workspace.yaml"), "packages:\n  - 'apps/*'\n").unwrap();
    write(dir.path(), "apps/site/package.json", r#"{"name":"site","scripts":{"build":"astro build"}}"#);
    assert_eq!(labels(&tasks(dir.path())), ["pnpm: site \u{203a} build"]);
}

#[test]
fn a_task_is_what_follows_the_package_managers_name() {
    let dir = project(r#"{"packageManager":"pnpm@9.0.0"}"#);
    let spec = command(dir.path(), &["run".to_string(), "build".to_string()]);
    assert_eq!(spec.program, std::path::PathBuf::from(program("pnpm")));
    assert_eq!((spec.args, spec.cwd), (vec!["run".to_string(), "build".to_string()], dir.path().to_path_buf()));
}

fn run_task(label: &str, task: &str, dir: Option<&str>) -> RunTask {
    RunTask { label: label.to_string(), task: task.to_string(), dir: dir.map(Into::into) }
}

#[test]
fn a_project_is_run_by_its_development_script_else_the_one_that_starts_it() {
    let dir = project(r#"{"scripts":{"build":"vite build","start":"node .","dev":"vite"}}"#);
    assert_eq!(run_tasks(dir.path()), [run_task("dev", "run dev", None)]);
    let dir = project(r#"{"scripts":{"serve":"http-server","start":"node .","dev":1}}"#);
    assert_eq!(run_tasks(dir.path()), [run_task("start", "run start", None)]);
    assert!(run_tasks(project(r#"{"scripts":{"build":"tsc","dev:css":"sass"}}"#).path()).is_empty());
    assert!(run_tasks(project("{ not json").path()).is_empty());
}

#[test]
fn a_workspace_whose_root_runs_nothing_is_run_by_its_members_each_in_its_directory() {
    let members = |root: &str| {
        let dir = project(root);
        write(dir.path(), "apps/web/package.json", r#"{"name":"@acme/web","scripts":{"dev":"vite"}}"#);
        write(dir.path(), "apps/api/package.json", r#"{"scripts":{"start":"node ."}}"#);
        write(dir.path(), "apps/lib/package.json", r#"{"scripts":{"build":"tsc"}}"#);
        run_tasks(dir.path())
    };
    assert_eq!(
        members(r#"{"workspaces":["apps/*"]}"#),
        [run_task("apps/api \u{203a} start", "run start", Some("apps/api")), run_task("@acme/web \u{203a} dev", "run dev", Some("apps/web"))]
    );
    assert_eq!(members(r#"{"workspaces":["apps/*"],"scripts":{"dev":"turbo dev"}}"#), [run_task("dev", "run dev", None)]);
}
