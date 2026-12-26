use super::*;

#[test]
fn a_new_component_is_named_after_its_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), r#"{ "dependencies": { "react": "^19.0.0" } }"#).unwrap();
    let of = |name: &str| react(&dir.path().join("src/new").join(name));
    assert_eq!(of("OrderList.tsx").unwrap(), "export default function OrderList() {\n  return (\n    <div></div>\n  )\n}\n");
    assert!(of("Order.jsx").is_some());
    for other in ["main.tsx", "Order.test.tsx", "Order.ts", "[id].tsx"] {
        assert_eq!(of(other), None, "{other}");
    }
}

#[test]
fn a_project_without_react_gets_an_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), r#"{ "dependencies": { "preact": "^10.0.0" } }"#).unwrap();
    assert_eq!(react(&dir.path().join("App.tsx")), None);
}
