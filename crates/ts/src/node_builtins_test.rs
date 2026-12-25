use super::*;
use crate::TYPESCRIPT;

fn names(language_id: &str, file: &Path, typed: &str) -> Vec<String> {
    let mut targets = ModulePathTargets::default();
    add_targets(language_id, file, typed, &mut targets);
    targets.names.into_iter().map(|name| name.text).collect()
}

#[test]
fn typescript_has_the_modules_where_their_types_are_declared() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("src/a.ts");
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("package.json"), r#"{"devDependencies": {"typescript": "7"}}"#).unwrap();
    assert!(names(TYPESCRIPT, &file, "").is_empty());
    assert_eq!(names(JAVASCRIPT, &file, "").len(), MODULES.len());

    std::fs::write(dir.path().join("package.json"), r#"{"devDependencies": {"@types/node": "24"}}"#).unwrap();
    let all = names(TYPESCRIPT, &file, "");
    for module in ["node:fs", "node:fs/promises"] {
        assert!(all.iter().any(|name| name == module), "{all:?}");
    }
}

#[test]
fn what_is_typed_of_a_name_is_left_out() {
    let file = Path::new("a.js");
    assert_eq!(names(JAVASCRIPT, file, "node:fs/"), ["promises"]);
    assert_eq!(names(JAVASCRIPT, file, "node:stream/"), ["consumers", "promises", "web"]);
    assert!(names(JAVASCRIPT, file, "react/").is_empty());
    assert!(names(JAVASCRIPT, file, "fs/").is_empty());
}
